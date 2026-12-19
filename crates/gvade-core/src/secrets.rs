//! API keys and tokens (T13): in the system keyring, or, where there is none (Steam Deck game mode has no Secret
//! Service on D-Bus), in a `0600` file with a visible warning. Values are never logged or printed.

use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;

/// The keyring service name every entry is stored under.
pub const SERVICE: &str = "gvade";

/// Where the secrets are kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Backend {
    /// The system keyring.
    Keyring,
    /// A plain file, readable only by the person.
    File {
        /// The file's path.
        path: PathBuf,
    },
}

/// Why a secret could not be read or written.
#[derive(Debug)]
pub enum SecretError {
    /// The system has no data folder, so there is nowhere to put the fallback file.
    NoDataDir,
    /// The keyring refused or failed.
    Keyring(String),
    /// The fallback file could not be read or written.
    Io(io::Error),
    /// The fallback file is not the JSON object it should be.
    Corrupt(String),
}

impl fmt::Display for SecretError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoDataDir => write!(f, "no data folder on this system for the secrets file"),
            Self::Keyring(e) => write!(f, "keyring error: {e}"),
            Self::Io(e) => write!(f, "secrets file error: {e}"),
            Self::Corrupt(e) => write!(f, "secrets file is not valid: {e}"),
        }
    }
}

impl std::error::Error for SecretError {}

/// The outcome of one keyring call, reduced to what the store decides on.
#[derive(Debug)]
pub enum KeyringFailure {
    /// There is no entry under that name.
    NoEntry,
    /// There is no usable keyring on this system (no platform store, no Secret Service).
    Unavailable(String),
    /// Anything else.
    Other(String),
}

/// A keyring, injectable so tests run without a real one.
pub trait Keyring: Send + Sync {
    /// Stores `value` under `name`.
    fn set(&self, name: &str, value: &str) -> Result<(), KeyringFailure>;
    /// Reads `name`.
    fn get(&self, name: &str) -> Result<String, KeyringFailure>;
    /// Deletes `name`.
    fn delete(&self, name: &str) -> Result<(), KeyringFailure>;
}

/// The real system keyring, through the `keyring` crate.
pub struct SystemKeyring;

fn reduce(e: keyring::Error) -> KeyringFailure {
    match e {
        keyring::Error::NoEntry => KeyringFailure::NoEntry,
        keyring::Error::NoStorageAccess(e) => KeyringFailure::Unavailable(e.to_string()),
        keyring::Error::PlatformFailure(e) => KeyringFailure::Unavailable(e.to_string()),
        other => KeyringFailure::Other(other.to_string()),
    }
}

impl SystemKeyring {
    fn entry(name: &str) -> Result<keyring::Entry, KeyringFailure> {
        keyring::Entry::new(SERVICE, name).map_err(reduce)
    }
}

impl Keyring for SystemKeyring {
    fn set(&self, name: &str, value: &str) -> Result<(), KeyringFailure> {
        Self::entry(name)?.set_password(value).map_err(reduce)
    }
    fn get(&self, name: &str) -> Result<String, KeyringFailure> {
        Self::entry(name)?.get_password().map_err(reduce)
    }
    fn delete(&self, name: &str) -> Result<(), KeyringFailure> {
        Self::entry(name)?.delete_credential().map_err(reduce)
    }
}

/// The secret store: the keyring when there is one, else a `0600` file.
pub struct SecretStore {
    keyring: Box<dyn Keyring>,
    file: Option<PathBuf>,
    backend: Backend,
}

impl fmt::Debug for SecretStore {
    // No value is ever held in the struct, but the output is fixed all the same.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SecretStore")
            .field("backend", &self.backend)
            .field("values", &"<redacted>")
            .finish()
    }
}

/// `<data folder>/gvade/secrets.json`, `None` when the system has no data folder.
pub fn default_file() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join("gvade").join("secrets.json"))
}

impl SecretStore {
    /// Opens the store on the system keyring, falling back to the default file.
    pub fn open() -> Result<Self, SecretError> {
        Self::with(Box::new(SystemKeyring), default_file())
    }

    /// Opens the store on `keyring`, falling back to `file`. The keyring is probed once with a read of a name that
    /// does not exist: "no entry" means it works; "unavailable" selects the file.
    pub fn with(keyring: Box<dyn Keyring>, file: Option<PathBuf>) -> Result<Self, SecretError> {
        let backend = match keyring.get("probe") {
            Ok(_) | Err(KeyringFailure::NoEntry) => Backend::Keyring,
            Err(KeyringFailure::Unavailable(_)) => Backend::File {
                path: file.clone().ok_or(SecretError::NoDataDir)?,
            },
            Err(KeyringFailure::Other(e)) => return Err(SecretError::Keyring(e)),
        };
        Ok(Self {
            keyring,
            file,
            backend,
        })
    }

    /// Which backend is in use.
    pub fn backend(&self) -> &Backend {
        &self.backend
    }

    /// The visible warning when the file backend is in use.
    pub fn warning(&self) -> Option<String> {
        match &self.backend {
            Backend::Keyring => None,
            Backend::File { path } => Some(format!(
                "No system keyring found: secrets are kept in {} (readable only by you, but not encrypted).",
                path.display()
            )),
        }
    }

    /// Stores `value` under `name`.
    pub fn set(&self, name: &str, value: &str) -> Result<(), SecretError> {
        match &self.backend {
            Backend::Keyring => self.keyring.set(name, value).map_err(keyring_error),
            Backend::File { path } => {
                let mut map = read_file(path)?;
                map.insert(
                    name.to_string(),
                    serde_json::Value::String(value.to_string()),
                );
                write_file(path, &map)
            }
        }
    }

    /// Reads `name`; `None` when it is not stored.
    pub fn get(&self, name: &str) -> Result<Option<String>, SecretError> {
        match &self.backend {
            Backend::Keyring => match self.keyring.get(name) {
                Ok(v) => Ok(Some(v)),
                Err(KeyringFailure::NoEntry) => Ok(None),
                Err(e) => Err(keyring_error(e)),
            },
            Backend::File { path } => Ok(read_file(path)?
                .get(name)
                .and_then(|v| v.as_str())
                .map(str::to_string)),
        }
    }

    /// Deletes `name`; a name that is not stored is not an error.
    pub fn delete(&self, name: &str) -> Result<(), SecretError> {
        match &self.backend {
            Backend::Keyring => match self.keyring.delete(name) {
                Ok(()) | Err(KeyringFailure::NoEntry) => Ok(()),
                Err(e) => Err(keyring_error(e)),
            },
            Backend::File { path } => {
                let mut map = read_file(path)?;
                if map.remove(name).is_some() {
                    write_file(path, &map)?;
                }
                Ok(())
            }
        }
    }

    /// The configured fallback file, used or not.
    pub fn file_path(&self) -> Option<&PathBuf> {
        self.file.as_ref()
    }
}

fn keyring_error(e: KeyringFailure) -> SecretError {
    match e {
        KeyringFailure::NoEntry => SecretError::Keyring("no entry".into()),
        KeyringFailure::Unavailable(m) | KeyringFailure::Other(m) => SecretError::Keyring(m),
    }
}

type Map = serde_json::Map<String, serde_json::Value>;

fn read_file(path: &PathBuf) -> Result<Map, SecretError> {
    match fs::read_to_string(path) {
        Ok(s) if s.trim().is_empty() => Ok(Map::new()),
        // The parse error names a position, never the text.
        Ok(s) => serde_json::from_str(&s).map_err(|e| SecretError::Corrupt(e.to_string())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Map::new()),
        Err(e) => Err(SecretError::Io(e)),
    }
}

fn write_file(path: &PathBuf, map: &Map) -> Result<(), SecretError> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(SecretError::Io)?;
    }
    // Written beside the target and renamed over it, so the mode is set at creation and a crash leaves no half file.
    let tmp = path.with_extension("json.tmp");
    let _ = fs::remove_file(&tmp);
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(&tmp).map_err(SecretError::Io)?;
    let text =
        serde_json::to_string_pretty(map).map_err(|e| SecretError::Corrupt(e.to_string()))?;
    f.write_all(text.as_bytes()).map_err(SecretError::Io)?;
    f.sync_all().map_err(SecretError::Io)?;
    drop(f);
    fs::rename(&tmp, path).map_err(SecretError::Io)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    /// A keyring that fails every call the same way.
    struct Failing(fn() -> KeyringFailure);
    impl Keyring for Failing {
        fn set(&self, _: &str, _: &str) -> Result<(), KeyringFailure> {
            Err((self.0)())
        }
        fn get(&self, _: &str) -> Result<String, KeyringFailure> {
            Err((self.0)())
        }
        fn delete(&self, _: &str) -> Result<(), KeyringFailure> {
            Err((self.0)())
        }
    }

    #[derive(Default)]
    struct Memory(Mutex<HashMap<String, String>>);
    impl Keyring for Memory {
        fn set(&self, n: &str, v: &str) -> Result<(), KeyringFailure> {
            self.0.lock().unwrap().insert(n.into(), v.into());
            Ok(())
        }
        fn get(&self, n: &str) -> Result<String, KeyringFailure> {
            self.0
                .lock()
                .unwrap()
                .get(n)
                .cloned()
                .ok_or(KeyringFailure::NoEntry)
        }
        fn delete(&self, n: &str) -> Result<(), KeyringFailure> {
            self.0
                .lock()
                .unwrap()
                .remove(n)
                .map(|_| ())
                .ok_or(KeyringFailure::NoEntry)
        }
    }

    fn file_store(dir: &tempfile::TempDir) -> SecretStore {
        let path = dir.path().join("gvade").join("secrets.json");
        SecretStore::with(
            Box::new(Failing(|| {
                KeyringFailure::Unavailable("no secret service".into())
            })),
            Some(path),
        )
        .unwrap()
    }

    #[test]
    fn file_backend_round_trip_and_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let s = file_store(&dir);
        assert_eq!(s.get("openai").unwrap(), None);
        s.set("openai", "sk-1").unwrap();
        s.set("other", "x").unwrap();
        s.set("openai", "sk-2").unwrap();
        assert_eq!(s.get("openai").unwrap().as_deref(), Some("sk-2"));
        assert_eq!(s.get("other").unwrap().as_deref(), Some("x"));
        s.delete("openai").unwrap();
        assert_eq!(s.get("openai").unwrap(), None);
    }

    #[cfg(unix)]
    #[test]
    fn file_is_created_0600() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let s = file_store(&dir);
        s.set("k", "v").unwrap();
        let Backend::File { path } = s.backend() else {
            panic!("expected the file backend")
        };
        assert_eq!(
            fs::metadata(path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        s.set("k2", "v2").unwrap();
        assert_eq!(
            fs::metadata(path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    #[test]
    fn delete_of_a_missing_key_is_ok() {
        let dir = tempfile::tempdir().unwrap();
        file_store(&dir).delete("nope").unwrap();
        SecretStore::with(Box::new(Memory::default()), None)
            .unwrap()
            .delete("nope")
            .unwrap();
    }

    #[test]
    fn keyring_is_used_when_it_answers() {
        let s = SecretStore::with(Box::new(Memory::default()), None).unwrap();
        assert_eq!(s.backend(), &Backend::Keyring);
        assert!(s.warning().is_none());
        s.set("a", "1").unwrap();
        assert_eq!(s.get("a").unwrap().as_deref(), Some("1"));
        s.delete("a").unwrap();
        assert_eq!(s.get("a").unwrap(), None);
    }

    #[test]
    fn unavailable_keyring_selects_the_file_with_a_warning() {
        let dir = tempfile::tempdir().unwrap();
        let s = file_store(&dir);
        assert!(matches!(s.backend(), Backend::File { .. }));
        let w = s.warning().unwrap();
        assert!(
            w.contains("No system keyring") && w.contains("secrets.json"),
            "{w}"
        );
    }

    #[test]
    fn keyring_crate_errors_map_to_unavailable() {
        let boxed = || -> Box<dyn std::error::Error + Send + Sync> { "boom".into() };
        assert!(matches!(
            reduce(keyring::Error::NoStorageAccess(boxed())),
            KeyringFailure::Unavailable(_)
        ));
        assert!(matches!(
            reduce(keyring::Error::PlatformFailure(boxed())),
            KeyringFailure::Unavailable(_)
        ));
        assert!(matches!(
            reduce(keyring::Error::NoEntry),
            KeyringFailure::NoEntry
        ));
    }

    #[test]
    fn other_keyring_failure_is_an_error_not_a_fallback() {
        let err = SecretStore::with(
            Box::new(Failing(|| KeyringFailure::Other("locked".into()))),
            None,
        )
        .unwrap_err();
        assert!(
            matches!(&err, SecretError::Keyring(m) if m == "locked"),
            "{err}"
        );
    }

    #[test]
    fn no_data_dir_with_no_keyring_is_refused_with_its_reason() {
        let err = SecretStore::with(
            Box::new(Failing(|| KeyringFailure::Unavailable("x".into()))),
            None,
        )
        .unwrap_err();
        assert!(matches!(err, SecretError::NoDataDir), "{err}");
    }

    #[test]
    fn corrupt_file_is_reported_without_its_text() {
        let dir = tempfile::tempdir().unwrap();
        let s = file_store(&dir);
        s.set("k", "v").unwrap();
        let Backend::File { path } = s.backend() else {
            panic!()
        };
        fs::write(path, "sk-LEAK not json").unwrap();
        let err = s.get("k").unwrap_err();
        assert!(matches!(err, SecretError::Corrupt(_)), "{err}");
        assert!(!err.to_string().contains("sk-LEAK"));
    }

    #[test]
    fn values_never_appear_in_debug_output() {
        let dir = tempfile::tempdir().unwrap();
        let s = file_store(&dir);
        s.set("k", "sk-SECRET-VALUE").unwrap();
        let out = format!("{s:?} {:?}", s.backend());
        assert!(!out.contains("sk-SECRET-VALUE"), "{out}");
        assert!(out.contains("redacted"));
    }
}

//! Reading a file of a workspace for the read-only view (Q-86).

use std::error::Error;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// How far into a file a NUL byte makes it binary.
pub const BINARY_PROBE: usize = 8 * 1024;

/// How much of a file is read as text.
pub const TEXT_LIMIT: usize = 2 * 1024 * 1024;

const BYTE_ORDER_MARK: &[u8] = "\u{feff}".as_bytes();

/// What a file holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    Text(Text),
    /// A NUL byte in the first [`BINARY_PROBE`] bytes; `size` is that of the whole file.
    Binary {
        size: u64,
    },
}

/// A file read as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    /// The lines without their endings (`\n` or `\r\n`).
    pub lines: Vec<String>,
    /// The file is longer than [`TEXT_LIMIT`] and only its start is here.
    pub truncated: bool,
    /// Some bytes were not UTF-8 and show as U+FFFD.
    pub lossy: bool,
}

/// Why a file cannot be read.
#[derive(Debug)]
pub enum ReadError {
    /// Nothing exists at the path, or it is a link to nothing.
    NotFound { path: PathBuf },
    /// The path is a folder.
    IsFolder { path: PathBuf },
    /// A pipe, socket or device.
    NotARegularFile { path: PathBuf },
    /// The path resolves, through a symlink or `..`, to somewhere outside the workspace.
    OutsideWorkspace { path: PathBuf },
    /// The file exists but cannot be read.
    Unreadable { path: PathBuf, source: io::Error },
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound { path } => write!(f, "`{}` does not exist", path.display()),
            Self::IsFolder { path } => write!(f, "`{}` is a folder", path.display()),
            Self::NotARegularFile { path } => {
                write!(f, "`{}` is not a regular file", path.display())
            }
            Self::OutsideWorkspace { path } => write!(
                f,
                "`{}` points outside the workspace and is not read",
                path.display()
            ),
            Self::Unreadable { path, source } => {
                write!(f, "could not read `{}`: {source}", path.display())
            }
        }
    }
}

impl Error for ReadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Unreadable { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Reads the file at `relative` in the workspace at `root`. A symlink is followed only while it stays inside the
/// workspace: a repository must not get a file elsewhere on the machine shown as its own.
pub fn read(root: &Path, relative: &Path) -> Result<Content, ReadError> {
    let path = root.join(relative);
    let failed = |source: io::Error| match source.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => {
            ReadError::NotFound { path: path.clone() }
        }
        _ => ReadError::Unreadable {
            path: path.clone(),
            source,
        },
    };
    let inside = fs::canonicalize(root).map_err(failed)?;
    let real = fs::canonicalize(&path).map_err(failed)?;
    if !real.starts_with(&inside) {
        return Err(ReadError::OutsideWorkspace { path });
    }
    // Asked before opening: opening a pipe waits for someone to write to it.
    let kind = fs::metadata(&real).map_err(failed)?;
    if kind.is_dir() {
        return Err(ReadError::IsFolder { path });
    }
    if !kind.is_file() {
        return Err(ReadError::NotARegularFile { path });
    }
    let file = File::open(&real).map_err(failed)?;
    let size = file.metadata().map_err(failed)?.len();
    let mut bytes = Vec::new();
    // One byte past the limit tells whether there is more.
    file.take(TEXT_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    if bytes[..bytes.len().min(BINARY_PROBE)].contains(&0) {
        return Ok(Content::Binary { size });
    }
    Ok(Content::Text(decode(bytes)))
}

/// The text of the start of a file, read up to one byte past [`TEXT_LIMIT`].
fn decode(mut bytes: Vec<u8>) -> Text {
    let truncated = bytes.len() > TEXT_LIMIT;
    if truncated {
        bytes.truncate(TEXT_LIMIT);
        let whole = without_cut_character(&bytes).len();
        bytes.truncate(whole);
    }
    if bytes.starts_with(BYTE_ORDER_MARK) {
        bytes.drain(..BYTE_ORDER_MARK.len());
    }
    let (text, lossy) = match String::from_utf8(bytes) {
        Ok(text) => (text, false),
        Err(error) => (String::from_utf8_lossy(error.as_bytes()).into_owned(), true),
    };
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    // The cut may fall between the two bytes of a CRLF.
    if truncated
        && !text.ends_with('\n')
        && let Some(last) = lines.last_mut()
        && last.ends_with('\r')
    {
        last.pop();
    }
    Text {
        lines,
        truncated,
        lossy,
    }
}

/// `bytes` without a final UTF-8 character that is only partly there.
fn without_cut_character(bytes: &[u8]) -> &[u8] {
    // A character takes at most four bytes, so a partial one starts in the last three.
    for start in (bytes.len().saturating_sub(3)..bytes.len()).rev() {
        if let Err(error) = std::str::from_utf8(&bytes[start..])
            && error.valid_up_to() == 0
            && error.error_len().is_none()
        {
            return &bytes[..start];
        }
    }
    bytes
}

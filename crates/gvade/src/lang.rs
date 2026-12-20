//! The interface language, chosen once at start and read by `strings`.
use std::sync::atomic::{AtomicU8, Ordering};

/// A language the interface is written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Es,
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// Sets the language of the whole process.
pub fn set(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

/// The language of the process; English until `set` is called.
pub fn current() -> Lang {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Lang::Es,
        _ => Lang::En,
    }
}

/// The language a locale value such as `es_ES.UTF-8` names; anything else is English.
pub fn parse(locale: &str) -> Lang {
    if locale.trim().to_ascii_lowercase().starts_with("es") {
        Lang::Es
    } else {
        Lang::En
    }
}

/// The language of the system: the first non-empty of `LC_ALL`, `LC_MESSAGES`, `LANG` (the system locale on Windows).
pub fn detect() -> Lang {
    #[cfg(windows)]
    {
        parse(&sys_locale::get_locale().unwrap_or_default())
    }
    #[cfg(not(windows))]
    {
        for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(value) = std::env::var(key)
                && !value.trim().is_empty()
            {
                return parse(&value);
            }
        }
        Lang::En
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_locales() {
        assert_eq!(parse("es_ES.UTF-8"), Lang::Es);
        assert_eq!(parse("es"), Lang::Es);
        assert_eq!(parse("en_US"), Lang::En);
        assert_eq!(parse("C"), Lang::En);
        assert_eq!(parse(""), Lang::En);
    }
}

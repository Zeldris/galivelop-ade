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

/// The language a locale value such as `es_ES.UTF-8` names: its code, up to the first `_ - . @`, is `es`; anything else is English.
pub fn parse(locale: &str) -> Lang {
    let code = locale
        .trim()
        .split(['_', '-', '.', '@'])
        .next()
        .unwrap_or_default();
    if code.eq_ignore_ascii_case("es") {
        Lang::Es
    } else {
        Lang::En
    }
}

/// The language of the first non-empty of `LC_ALL`, `LC_MESSAGES`, `LANG`, read through `get`.
pub fn detect_from(get: &dyn Fn(&str) -> Option<String>) -> Lang {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Some(value) = get(key)
            && !value.trim().is_empty()
        {
            return parse(&value);
        }
    }
    Lang::En
}

/// The language of the system: the environment (the system locale on Windows).
pub fn detect() -> Lang {
    #[cfg(windows)]
    {
        parse(&sys_locale::get_locale().unwrap_or_default())
    }
    #[cfg(not(windows))]
    {
        detect_from(&|key| std::env::var(key).ok())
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

    #[test]
    fn parses_the_language_code_only() {
        assert_eq!(parse("est_EE"), Lang::En);
        assert_eq!(parse("ES-es"), Lang::Es);
        assert_eq!(parse("es@euro"), Lang::Es);
    }

    fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |key| {
            pairs
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| (*v).to_owned())
        }
    }

    #[test]
    fn detects_by_the_first_non_empty_variable() {
        assert_eq!(
            detect_from(&env(&[("LC_ALL", "es_ES"), ("LANG", "en_US")])),
            Lang::Es
        );
        assert_eq!(
            detect_from(&env(&[("LC_ALL", ""), ("LANG", "es_ES")])),
            Lang::Es
        );
        assert_eq!(
            detect_from(&env(&[("LC_ALL", "C"), ("LANG", "es_ES")])),
            Lang::En
        );
        assert_eq!(detect_from(&env(&[])), Lang::En);
    }
}

//! Domain core of Galivelop ADE. It has no UI dependency and is tested without a display.

/// The product name shown in the window title and the headline.
pub fn app_name() -> &'static str {
    "Galivelop ADE"
}

/// The version of this build, as set in the workspace manifest.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// The one-line banner the UI shows: name and version.
pub fn banner() -> String {
    format!("{} {}", app_name(), version())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_name_is_the_product_name() {
        assert_eq!(app_name(), "Galivelop ADE");
    }

    #[test]
    fn banner_joins_name_and_version() {
        let banner = banner();
        assert!(banner.starts_with("Galivelop ADE "));
        assert!(banner.ends_with(version()));
        assert!(!version().is_empty());
    }
}

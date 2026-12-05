//! Language tags as the models' lists keep them: BCP 47 primary subtags (`en`, `ru`, `haw`).

/// A tag's primary subtag in lower case, 2 or 3 letters (`en-GB` → `en`); None when it is not one.
pub fn normalize(tag: &str) -> Option<String> {
    let base = tag.trim().split(['-', '_']).next()?.to_ascii_lowercase();
    ((2..=3).contains(&base.len()) && base.chars().all(|c| c.is_ascii_lowercase())).then_some(base)
}

/// The language to recognise in: the configured one when it is set (blank: none, the model hears which for itself),
/// else the fallback (the household's, the system's), else none.
pub fn wanted(configured: Option<&str>, fallback: Option<String>) -> Option<String> {
    match configured.map(str::trim) {
        Some("") => None,
        Some(code) => Some(normalize(code).unwrap_or_else(|| code.to_string())),
        None => fallback,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_comes_down_to_its_primary_subtag() {
        assert_eq!(normalize(" en-GB ").as_deref(), Some("en"));
        assert_eq!(normalize("pt_BR").as_deref(), Some("pt"));
        assert_eq!(normalize("HAW").as_deref(), Some("haw"));
        assert_eq!(normalize("english"), None);
        assert_eq!(normalize("1"), None);
    }

    #[test]
    fn the_configured_language_comes_first_a_blank_one_is_none_and_unset_is_the_fallback() {
        assert_eq!(wanted(None, Some("en".into())).as_deref(), Some("en"));
        assert_eq!(wanted(None, None), None);
        assert_eq!(wanted(Some("ru"), Some("en".into())).as_deref(), Some("ru"));
        assert_eq!(wanted(Some(" en-GB "), Some("ru".into())).as_deref(), Some("en"));
        assert_eq!(wanted(Some(""), Some("en".into())), None);
    }
}

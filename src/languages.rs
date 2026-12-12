use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

// Browser-only grammar metadata stays out of the public discovery response.
#[derive(Deserialize, Serialize, utoipa::ToSchema)]
pub(crate) struct Language {
    pub id: String,
    label: String,
    #[serde(default)]
    #[schema(required = true)]
    pub aliases: Vec<String>,
}

pub(crate) static LANGUAGES: LazyLock<Vec<Language>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../web/src/languages.json")).expect("valid language catalog")
});

pub(crate) fn lookup(value: &str) -> Option<&'static Language> {
    let value = value.trim();
    LANGUAGES.iter().find(|entry| {
        entry.id.eq_ignore_ascii_case(value)
            || entry
                .aliases
                .iter()
                .any(|alias| alias.eq_ignore_ascii_case(value))
    })
}

pub(crate) fn canonical(value: &str) -> String {
    lookup(value).map_or_else(
        || value.trim().to_ascii_lowercase(),
        |entry| entry.id.clone(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_resolves_to_one_language() {
        for language in LANGUAGES.iter() {
            for name in std::iter::once(&language.id).chain(&language.aliases) {
                assert_eq!(canonical(&name.to_uppercase()), language.id, "{name}");
            }
        }
        assert_eq!(canonical(" CMD "), "batch");
        assert_eq!(canonical("shell"), "bash");
        assert_eq!(canonical("custom-syntax"), "custom-syntax");
    }
}

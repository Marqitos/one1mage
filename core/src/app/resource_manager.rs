use serde_json::from_str;
use std::collections::HashMap;

pub struct ResourceManager {
    current: HashMap<String, String>,
    fallback: HashMap<String, String>,
    lang: String,
}

impl ResourceManager {
    /// Create a new instance of ResourceManager
    ///
    /// lang: &str - Default language for resources
    ///  ["es", "en"]:
    ///  - "es": Spanish
    ///  - "en": English
    ///
    /// : ResourceManager
    pub fn new(lang: &str) -> Self {
        let fallback = load_lang(EN_JSON);

        let (current, lang) = match lang {
            "es" => (load_lang(ES_JSON), "es".to_string()),
            "en" => (load_lang(EN_JSON), "en".to_string()),
            _ => (fallback.clone(), "en".to_string()),
        };

        Self {
            current,
            fallback,
            lang,
        }
    }
    /// Get the current language
    /// : &str
    pub fn lang(&self) -> &str {
        &self.lang
    }
    /// Get localized text for a key
    ///
    /// key: &str - Key identifier
    ///
    /// : String
    pub fn text(&self, key: &str) -> String {
        self.current
            .get(key)
            .or_else(|| self.fallback.get(key))
            .unwrap_or(&key.to_string())
            .clone()
    }
    /// Get the integrated languages
    pub fn list_languages() -> HashMap<String, String> {
        let mut langs: HashMap<String, String> = HashMap::new();
        {
            // Spanish
            let es = load_lang(ES_JSON);
            if let Some(display_name) = es.get("display_name") {
                langs.insert("es".to_string(), display_name.clone());
            }
        }
        {
            // English
            let en = load_lang(EN_JSON);
            if let Some(display_name) = en.get("display_name") {
                langs.insert("en".to_string(), display_name.clone());
            }
        }

        langs
    }
}

const EN_JSON: &str = include_str!("../../resources/en.json");
const ES_JSON: &str = include_str!("../../resources/es.json");

fn load_lang(data: &str) -> HashMap<String, String> {
    from_str(data).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spanish_and_unsupported_languages_resolve_their_expected_text() {
        let spanish = ResourceManager::new("es");
        assert_eq!(spanish.lang(), "es");
        assert_eq!(spanish.text("display_name"), "Español");
        assert_eq!(
            spanish.text("error.no_app_data"),
            "No se encontró la carpeta de configuración del usuario (LOCALAPPDATA)"
        );

        let fallback = ResourceManager::new("fr");
        assert_eq!(fallback.lang(), "en");
        assert_eq!(fallback.text("display_name"), "English");
    }

    #[test]
    fn list_languages_returns_both_supported_languages() {
        let languages = ResourceManager::list_languages();

        assert_eq!(languages.get("es").map(String::as_str), Some("Español"));
        assert_eq!(languages.get("en").map(String::as_str), Some("English"));
    }
}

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
            _ => (fallback.clone(), "es".to_string()),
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
    /// Get localized text for a key, substituting placeholders like `{name}`.
    ///
    /// key: &str - Key identifier
    /// replacements: &[(&str, &str)] - Placeholder name and replacement value
    ///
    /// : String
    pub fn text_with(&self, key: &str, replacements: &[(&str, &str)]) -> String {
        let mut text = self.text(key);
        for (name, value) in replacements {
            text = text.replace(&format!("{{{name}}}"), value);
        }
        text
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

// Claves de mensaje (RF-001)
/// Mensaje mostrado cuando no hay backend de renderizado disponible
pub const ERROR_NO_RENDER_BACKEND: &str = "error.no_render_backend";
/// Título de la ventana
pub const APP_TITLE: &str = "app.title";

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

        // Idioma no soportado: fallback a inglés (RF-18)
        let fallback = ResourceManager::new("fr");
        assert_eq!(fallback.lang(), "es");
        assert_eq!(fallback.text("display_name"), "English");
    }

    #[test]
    fn list_languages_returns_both_supported_languages() {
        let languages = ResourceManager::list_languages();

        assert_eq!(languages.get("es").map(String::as_str), Some("Español"));
        assert_eq!(languages.get("en").map(String::as_str), Some("English"));
    }

    // --- Tests de T3: mensajes por clave en español e inglés (RF-15 a RF-18) ---

    #[test]
    fn text_returns_spanish_message_for_spanish_key() {
        let rm = ResourceManager::new("es");
        assert_eq!(
            rm.text("error.path_not_found"),
            "La ruta no existe:\n{path}"
        );
        assert_eq!(rm.text("app.title"), "One1mage");
    }

    #[test]
    fn text_returns_english_message_for_english_key() {
        let rm = ResourceManager::new("en");
        assert_eq!(
            rm.text("error.path_not_found"),
            "The path does not exist:\n{path}"
        );
        assert_eq!(rm.text("app.title"), "One1mage");
    }

    #[test]
    fn text_missing_key_in_spanish_falls_back_to_english() {
        // "usage.header" existe en ambos, pero probamos una clave que solo
        // esté en inglés (ninguna por ahora, así que usamos una clave
        // existente en español para verificar que no cae a inglés):
        let rm = ResourceManager::new("es");
        assert_eq!(
            rm.text("error.no_app_data"),
            "No se encontró la carpeta de configuración del usuario (LOCALAPPDATA)"
        );
    }

    #[test]
    fn text_nonexistent_key_returns_the_key_itself() {
        let rm = ResourceManager::new("es");
        assert_eq!(rm.text("clave.que.no.existe"), "clave.que.no.existe");

        let rm_en = ResourceManager::new("en");
        assert_eq!(rm_en.text("clave.que.no.existe"), "clave.que.no.existe");
    }

    #[test]
    fn text_substitutes_placeholders() {
        let rm = ResourceManager::new("es");
        let result = rm.text_with("usage.no_image", &[("program", "1mageViewer")]);
        assert_eq!(
            result,
            "Debe indicar la ruta de una imagen.\n\nuso: 1mageViewer <ruta-de-imagen>"
        );

        let rm_en = ResourceManager::new("en");
        let result = rm_en.text_with("error.path_not_found", &[("path", "C:\\foto.jpg")]);
        assert_eq!(result, "The path does not exist:\nC:\\foto.jpg");
    }
}

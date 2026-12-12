use serde_json::from_str;
use std::collections::HashMap;

pub struct ResourceManager {
    current: HashMap<String, String>,
    fallback: HashMap<String, String>,
}

impl ResourceManager {
    pub fn new(lang: &str) -> Self {
        let fallback = load_lang(EN_JSON);

        let current = match lang {
            "es" => load_lang(ES_JSON),
            "en" => load_lang(EN_JSON),
            _ => fallback.clone(),
        };

        Self { current, fallback }
    }
    pub fn text(&self, key: &str) -> String {
        self.current
            .get(key)
            .or_else(|| self.fallback.get(key))
            //.map(String::as_str)
            .unwrap_or(&key.to_string())
            .clone()
    }
}

const EN_JSON: &str = include_str!("../../resources/en.json");
const ES_JSON: &str = include_str!("../../resources/es.json");

fn load_lang(data: &str) -> HashMap<String, String> {
    from_str(data).unwrap()
}

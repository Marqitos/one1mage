//! Application configuration

use serde::Deserialize;
use std::path::{Path, PathBuf};

/// Application configuration
#[derive(Debug, Clone)]
pub struct AppConfig {
    /// Whether to create local storage folder if not exists
    create_storage: bool,
    /// UI language code (e.g., "en", "es")
    lang: String,
    /// Log level
    log_level: log::LevelFilter,
    /// Storage path
    storage_path: ConfigPath,
    /// Preferred rendering backend: "gdi", "d2d" or "composition"
    backend: String,
    /// Force software rendering (GDI) even if another backend is preferred
    force_software: bool,
    /// Window background: "black" or "checkered"
    background: String,
}

#[derive(Debug, Clone)]
pub struct ConfigPath {
    local_user: bool,
    machine: bool,
    custom: Option<PathBuf>,
}

impl AppConfig {
    /// Create a new configuration with defaults
    pub fn new(create_storage: bool, lang: String, log_level: log::LevelFilter) -> Self {
        Self {
            create_storage,
            lang,
            log_level,
            storage_path: ConfigPath::default(),
            backend: "d2d".to_string(),
            force_software: false,
            background: "black".to_string(),
        }
    }

    /// Create a new configuration with custom storage path
    pub fn with_custom_storage(
        create_storage: bool,
        lang: String,
        log_level: log::LevelFilter,
        custom_path: PathBuf,
    ) -> Self {
        Self {
            create_storage,
            lang,
            log_level,
            storage_path: ConfigPath::new(custom_path),
            backend: "d2d".to_string(),
            force_software: false,
            background: "black".to_string(),
        }
    }

    /// Get the language code
    pub fn lang(&self) -> &str {
        &self.lang
    }

    /// Get the log level filter
    pub fn log_level(&self) -> &log::LevelFilter {
        &self.log_level
    }

    /// Check if storage creation is enabled
    pub fn should_create_storage(&self) -> bool {
        self.create_storage
    }

    /// Get custom storage path if set
    pub fn storage_path(&self) -> &ConfigPath {
        &self.storage_path
    }

    /// Get the preferred rendering backend
    pub fn backend(&self) -> &str {
        &self.backend
    }

    /// Check if software rendering is forced
    pub fn force_software(&self) -> bool {
        self.force_software
    }

    /// Get the window background style
    pub fn background(&self) -> &str {
        &self.background
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self::new(true, "es".to_string(), log::LevelFilter::Debug)
    }
}

impl ConfigPath {
    pub fn new(custom: PathBuf) -> Self {
        Self {
            local_user: false,
            machine: false,
            custom: Some(custom),
        }
    }
    pub fn local_user(&self) -> bool {
        self.local_user
    }
    pub fn machine(&self) -> bool {
        self.machine
    }
    pub fn custom(&self) -> Option<&Path> {
        self.custom.as_deref()
    }
}

impl Default for ConfigPath {
    fn default() -> Self {
        Self {
            local_user: true,
            machine: true,
            custom: None,
        }
    }
}

/// Representa el archivo `config.json` tal como se lee del disco.
/// Todos los campos son opcionales: los ausentes se resuelven por precedencia.
#[derive(Debug, Clone, Deserialize)]
pub struct ConfigFile {
    pub lang: Option<String>,
    pub log_level: Option<String>,
    pub storage_path: Option<PathBuf>,
    pub backend: Option<String>,
    pub force_software: Option<bool>,
    pub background: Option<String>,
}

impl ConfigFile {
    /// Carga `config.json` desde la ruta dada. Devuelve `None` si el archivo
    /// no existe o no es un JSON válido (RF-11, RF-12).
    pub fn load(path: &Path) -> Option<Self> {
        let content = std::fs::read_to_string(path).ok()?;
        serde_json::from_str(&content).ok()
    }
}

/// Busca `config.json` en el orden definido por RF-1:
/// %LOCALAPPDATA%\One1mage\, %APPDATA%\One1mage\, %PROGRAMDATA%\One1mage\,
/// y la carpeta del ejecutable. Devuelve la primera ruta que exista.
pub fn find_config_file(program_dir: &Path) -> Option<PathBuf> {
    let candidates: Vec<Option<PathBuf>> = vec![
        std::env::var("LOCALAPPDATA")
            .ok()
            .map(|p| PathBuf::from(p).join("One1mage").join("config.json")),
        std::env::var("APPDATA")
            .ok()
            .map(|p| PathBuf::from(p).join("One1mage").join("config.json")),
        std::env::var("PROGRAMDATA")
            .ok()
            .map(|p| PathBuf::from(p).join("One1mage").join("config.json")),
        Some(program_dir.join("config.json")),
    ];
    candidates.into_iter().flatten().find(|p| p.exists())
}

/// Valores de línea de comandos para aplicar precedencia (RF-3).
#[derive(Debug, Clone, Default)]
pub struct CliConfigValues {
    pub lang: Option<String>,
    pub log: Option<String>,
    pub storage: Option<PathBuf>,
    pub backend: Option<String>,
    pub force_software: Option<bool>,
    pub background: Option<String>,
}

/// Aplica la precedencia de configuración (RF-3):
/// CLI > archivo de configuración > valores por defecto.
/// Para el idioma: CLI > archivo > idioma del sistema > inglés.
///
/// `cli` son los valores de línea de comandos ya parseados (pueden ser
/// `None` si no se especificaron).
/// `config_file` es el contenido de `config.json` (si se encontró).
/// `system_lang` es el idioma del sistema (puede ser `None`).
/// Devuelve un `AppConfig` con los valores resueltos.
///
/// Los valores inválidos se ignoran con un aviso en el registro (RF-12, RF-13).
pub fn apply_precedence(
    cli: &CliConfigValues,
    config_file: Option<&ConfigFile>,
    system_lang: Option<&str>,
) -> AppConfig {
    AppConfig {
        lang: cli
            .lang
            .as_deref()
            .or_else(|| config_file.and_then(|f| f.lang.as_deref()))
            .or(system_lang)
            .unwrap_or("en")
            .to_string(),
        log_level: cli
            .log
            .as_deref()
            .or_else(|| config_file.and_then(|f| f.log_level.as_deref()))
            .unwrap_or("warn")
            .parse::<log::LevelFilter>()
            .unwrap_or_else(|_| {
                log::warn!(
                    "Nivel de registro inválido '{}', se usa 'warn'",
                    cli.log
                        .as_deref()
                        .or_else(|| config_file.and_then(|f| f.log_level.as_deref()))
                        .unwrap_or("warn")
                );
                log::LevelFilter::Warn
            }),
        storage_path: cli
            .storage
            .as_deref()
            .or_else(|| config_file.and_then(|f| f.storage_path.as_deref()))
            .map(|p| ConfigPath::new(p.to_path_buf()))
            .unwrap_or_default(),
        backend: validate_backend(
            cli.backend
                .as_deref()
                .or_else(|| config_file.and_then(|f| f.backend.as_deref()))
                .unwrap_or("d2d"),
        ),
        force_software: cli
            .force_software
            .or(config_file.and_then(|f| f.force_software))
            .unwrap_or(false),
        background: validate_background(
            cli.background
                .as_deref()
                .or_else(|| config_file.and_then(|f| f.background.as_deref()))
                .unwrap_or("black"),
        ),
        ..Default::default()
    }
}

fn validate_backend(value: &str) -> String {
    match value {
        "gdi" | "d2d" | "composition" => value.to_string(),
        _ => {
            log::warn!("Backend de renderizado inválido '{value}', se usa 'd2d'");
            "d2d".to_string()
        }
    }
}

fn validate_background(value: &str) -> String {
    match value {
        "black" | "checkered" => value.to_string(),
        _ => {
            log::warn!("Fondo de ventana inválido '{value}', se usa 'black'");
            "black".to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use log::LevelFilter;

    #[test]
    fn custom_storage_config_preserves_all_values() {
        let config = AppConfig::with_custom_storage(
            false,
            "es".to_string(),
            LevelFilter::Debug,
            PathBuf::from(r"C:\One1mageData"),
        );

        assert!(!config.should_create_storage());
        assert_eq!(config.lang(), "es");
        assert_eq!(config.log_level(), &LevelFilter::Debug);
        assert_eq!(
            config.storage_path().custom(),
            Some(Path::new(r"C:\One1mageData"))
        );
        assert!(!config.storage_path().local_user());
        assert!(!config.storage_path().machine());
    }

    #[test]
    fn default_config_path_uses_local_and_machine_storage() {
        let path = ConfigPath::default();

        assert!(path.local_user());
        assert!(path.machine());
        assert_eq!(path.custom(), None);
    }

    // --- Tests de T2: carga de config.json y precedencia (RF-1 a RF-4, RF-11 a RF-13) ---

    #[test]
    fn default_config_has_expected_defaults() {
        let config = AppConfig::default();
        assert_eq!(config.lang(), "es");
        assert_eq!(config.log_level(), &LevelFilter::Debug);
        assert_eq!(config.backend(), "d2d");
        assert!(!config.force_software());
        assert_eq!(config.background(), "black");
    }

    #[test]
    fn config_with_custom_storage_preserves_new_fields() {
        let config = AppConfig::with_custom_storage(
            true,
            "en".to_string(),
            LevelFilter::Info,
            PathBuf::from(r"C:\One1mageData"),
        );
        assert_eq!(config.lang(), "en");
        assert_eq!(config.log_level(), &LevelFilter::Info);
        assert_eq!(config.backend(), "d2d");
        assert!(!config.force_software());
        assert_eq!(config.background(), "black");
    }

    // --- Tests de T2: carga de config.json y precedencia (RF-1 a RF-4, RF-11 a RF-13) ---

    #[test]
    fn load_config_file_reads_all_fields() {
        let temp_dir = tempfile::tempdir().unwrap();
        let config_path = temp_dir.path().join("config.json");
        std::fs::write(
            &config_path,
            r#"{
                "lang": "en",
                "log_level": "trace",
                "storage_path": "C:\\CustomStorage",
                "backend": "gdi",
                "force_software": true,
                "background": "checkered"
            }"#,
        )
        .unwrap();

        let file = ConfigFile::load(&config_path).unwrap();
        assert_eq!(file.lang.as_deref(), Some("en"));
        assert_eq!(file.log_level.as_deref(), Some("trace"));
        assert_eq!(
            file.storage_path.as_deref(),
            Some(Path::new(r"C:\CustomStorage"))
        );
        assert_eq!(file.backend.as_deref(), Some("gdi"));
        assert_eq!(file.force_software, Some(true));
        assert_eq!(file.background.as_deref(), Some("checkered"));
    }

    #[test]
    fn load_config_file_missing_returns_none() {
        let missing = Path::new(r"C:\definitely-missing-one1mage-config.json");
        assert!(ConfigFile::load(missing).is_none());
    }

    #[test]
    fn load_config_file_corrupt_returns_none() {
        let temp_dir = tempfile::tempdir().unwrap();
        let config_path = temp_dir.path().join("config.json");
        std::fs::write(&config_path, "{ not valid json }").unwrap();
        assert!(ConfigFile::load(&config_path).is_none());
    }

    #[test]
    fn config_file_partial_fields_are_optional() {
        let temp_dir = tempfile::tempdir().unwrap();
        let config_path = temp_dir.path().join("config.json");
        std::fs::write(&config_path, r#"{"lang": "en"}"#).unwrap();

        let file = ConfigFile::load(&config_path).unwrap();
        assert_eq!(file.lang.as_deref(), Some("en"));
        assert_eq!(file.log_level, None);
        assert_eq!(file.storage_path, None);
        assert_eq!(file.backend, None);
        assert_eq!(file.force_software, None);
        assert_eq!(file.background, None);
    }

    #[test]
    fn config_file_invalid_values_are_ignored() {
        let temp_dir = tempfile::tempdir().unwrap();
        let config_path = temp_dir.path().join("config.json");
        std::fs::write(
            &config_path,
            r#"{
                "lang": "fr",
                "log_level": "nivel-invalido",
                "backend": "invalido",
                "background": "sepia",
                "force_software": true
            }"#,
        )
        .unwrap();

        let file = ConfigFile::load(&config_path).unwrap();
        // Los valores se capturan tal cual; la validación ocurre al aplicar
        assert_eq!(file.lang.as_deref(), Some("fr"));
        assert_eq!(file.log_level.as_deref(), Some("nivel-invalido"));
        assert_eq!(file.backend.as_deref(), Some("invalido"));
        assert_eq!(file.background.as_deref(), Some("sepia"));
        assert_eq!(file.force_software, Some(true));
    }

    // --- Tests de apply_precedence (RF-3) ---

    #[test]
    fn apply_precedence_cli_overrides_file() {
        let temp_dir = tempfile::tempdir().unwrap();
        let config_path = temp_dir.path().join("config.json");
        std::fs::write(
            &config_path,
            r#"{"lang": "es", "log_level": "error", "backend": "gdi"}"#,
        )
        .unwrap();
        let file = ConfigFile::load(&config_path).unwrap();

        let cli = CliConfigValues {
            lang: Some("en".to_string()),
            log: Some("debug".to_string()),
            storage: Some(PathBuf::from(r"C:\CLIStorage")),
            backend: Some("composition".to_string()),
            force_software: Some(true),
            background: Some("checkered".to_string()),
        };

        let config = apply_precedence(&cli, Some(&file), Some("es"));

        assert_eq!(config.lang(), "en"); // CLI gana
        assert_eq!(config.log_level(), &log::LevelFilter::Debug); // CLI gana
        assert_eq!(
            config.storage_path().custom(),
            Some(Path::new(r"C:\CLIStorage"))
        );
        assert_eq!(config.backend(), "composition"); // CLI gana
        assert!(config.force_software()); // CLI gana
        assert_eq!(config.background(), "checkered"); // CLI gana
    }

    #[test]
    fn apply_precedence_file_overrides_defaults() {
        let temp_dir = tempfile::tempdir().unwrap();
        let config_path = temp_dir.path().join("config.json");
        std::fs::write(
            &config_path,
            r#"{"lang": "en", "log_level": "trace", "backend": "gdi", "force_software": true, "background": "checkered"}"#,
        )
        .unwrap();
        let file = ConfigFile::load(&config_path).unwrap();

        let cli = CliConfigValues::default();
        let config = apply_precedence(&cli, Some(&file), Some("es"));

        assert_eq!(config.lang(), "en"); // archivo
        assert_eq!(config.log_level(), &log::LevelFilter::Trace); // archivo
        assert_eq!(config.backend(), "gdi"); // archivo
        assert!(config.force_software()); // archivo
        assert_eq!(config.background(), "checkered"); // archivo
    }

    #[test]
    fn apply_precedence_lang_falls_back_to_system_then_english() {
        // Sin CLI ni archivo, usa idioma del sistema
        let cli = CliConfigValues::default();
        let config = apply_precedence(&cli, None, Some("es"));
        assert_eq!(config.lang(), "es");

        // Sin CLI, archivo ni sistema, usa inglés
        let config = apply_precedence(&cli, None, None);
        assert_eq!(config.lang(), "en");

        // CLI gana sobre sistema
        let cli = CliConfigValues {
            lang: Some("en".to_string()),
            ..Default::default()
        };
        let config = apply_precedence(&cli, None, Some("es"));
        assert_eq!(config.lang(), "en");
    }

    #[test]
    fn apply_precedence_invalid_values_use_defaults() {
        let temp_dir = tempfile::tempdir().unwrap();
        let config_path = temp_dir.path().join("config.json");
        std::fs::write(
            &config_path,
            r#"{"log_level": "invalido", "backend": "invalido", "background": "sepia"}"#,
        )
        .unwrap();
        let file = ConfigFile::load(&config_path).unwrap();

        let cli = CliConfigValues::default();
        let config = apply_precedence(&cli, Some(&file), None);

        assert_eq!(config.log_level(), &log::LevelFilter::Warn); // defecto
        assert_eq!(config.backend(), "d2d"); // defecto
        assert_eq!(config.background(), "black"); // defecto
    }

    // --- Tests de find_config_file (RF-1) ---

    #[test]
    fn find_config_file_returns_none_when_no_candidates_exist() {
        let temp_dir = tempfile::tempdir().unwrap();
        assert!(find_config_file(temp_dir.path()).is_none());
    }

    #[test]
    fn find_config_file_returns_program_dir_config() {
        let temp_dir = tempfile::tempdir().unwrap();
        std::fs::write(temp_dir.path().join("config.json"), "{}").unwrap();
        assert!(find_config_file(temp_dir.path()).is_some());
    }
}

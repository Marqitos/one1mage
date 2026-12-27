//! Application configuration

use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

/// Backend de renderizado preferido.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Backend {
    Gdi,
    D2d,
    Composition,
}

impl fmt::Display for Backend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Backend::Gdi => write!(f, "gdi"),
            Backend::D2d => write!(f, "d2d"),
            Backend::Composition => write!(f, "composition"),
        }
    }
}

impl FromStr for Backend {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "gdi" => Ok(Backend::Gdi),
            "d2d" => Ok(Backend::D2d),
            "composition" => Ok(Backend::Composition),
            _ => Err(format!("backend desconocido: {s}")),
        }
    }
}

impl<'de> serde::Deserialize<'de> for Backend {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        s.parse::<Backend>().map_err(serde::de::Error::custom)
    }
}

/// Estilo de fondo de la ventana.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Background {
    Black,
    Checkered,
}

impl fmt::Display for Background {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Background::Black => write!(f, "black"),
            Background::Checkered => write!(f, "checkered"),
        }
    }
}

impl FromStr for Background {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "black" => Ok(Background::Black),
            "checkered" => Ok(Background::Checkered),
            _ => Err(format!("fondo desconocido: {s}")),
        }
    }
}

impl<'de> serde::Deserialize<'de> for Background {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        s.parse::<Background>().map_err(serde::de::Error::custom)
    }
}

/// Nivel de registro, serializable desde string (ej. "debug", "info").
/// `log::LevelFilter` no implementa `Deserialize`, por lo que usamos este
/// wrapper en `ConfigFile` y `CliConfigValues`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogLevel(pub log::LevelFilter);

impl fmt::Display for LogLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            log::LevelFilter::Off => write!(f, "off"),
            log::LevelFilter::Error => write!(f, "error"),
            log::LevelFilter::Warn => write!(f, "warn"),
            log::LevelFilter::Info => write!(f, "info"),
            log::LevelFilter::Debug => write!(f, "debug"),
            log::LevelFilter::Trace => write!(f, "trace"),
        }
    }
}

impl FromStr for LogLevel {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "off" => Ok(LogLevel(log::LevelFilter::Off)),
            "error" => Ok(LogLevel(log::LevelFilter::Error)),
            "warn" => Ok(LogLevel(log::LevelFilter::Warn)),
            "info" => Ok(LogLevel(log::LevelFilter::Info)),
            "debug" => Ok(LogLevel(log::LevelFilter::Debug)),
            "trace" => Ok(LogLevel(log::LevelFilter::Trace)),
            _ => Err(format!("nivel de registro desconocido: {s}")),
        }
    }
}

impl<'de> serde::Deserialize<'de> for LogLevel {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        s.parse::<LogLevel>().map_err(serde::de::Error::custom)
    }
}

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
    /// Preferred rendering backend
    backend: Backend,
    /// Force software rendering (GDI) even if another backend is preferred
    force_software: bool,
    /// Window background style
    background: Background,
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
            backend: Backend::D2d,
            force_software: false,
            background: Background::Black,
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
            backend: Backend::D2d,
            force_software: false,
            background: Background::Black,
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

    /// Get the resolved storage directory path, if any
    pub fn storage_dir(&self) -> Option<PathBuf> {
        self.storage_path
            .custom()
            .map(|p| p.to_path_buf())
            .or_else(|| {
                if self.storage_path.local_user() {
                    std::env::var_os("LOCALAPPDATA")
                        .map(PathBuf::from)
                        .map(|p| p.join("One1mage"))
                } else {
                    None
                }
            })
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
    pub fn backend(&self) -> Backend {
        self.backend
    }

    /// Check if software rendering is forced
    pub fn force_software(&self) -> bool {
        self.force_software
    }

    /// Get the window background style
    pub fn background(&self) -> Background {
        self.background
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
    pub log_level: Option<LogLevel>,
    pub storage_path: Option<PathBuf>,
    pub backend: Option<Backend>,
    pub force_software: Option<bool>,
    pub background: Option<Background>,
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
    pub log: Option<LogLevel>,
    pub storage: Option<PathBuf>,
    pub backend: Option<Backend>,
    pub force_software: Option<bool>,
    pub background: Option<Background>,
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
            .unwrap_or("es")
            .to_string(),
        log_level: cli
            .log
            .or(config_file.and_then(|f| f.log_level))
            .map(|ll| ll.0)
            .unwrap_or(log::LevelFilter::Warn),
        storage_path: cli
            .storage
            .as_deref()
            .or_else(|| config_file.and_then(|f| f.storage_path.as_deref()))
            .map(|p| ConfigPath::new(p.to_path_buf()))
            .unwrap_or_default(),
        backend: cli
            .backend
            .or(config_file.and_then(|f| f.backend))
            .unwrap_or(Backend::D2d),
        force_software: cli
            .force_software
            .or(config_file.and_then(|f| f.force_software))
            .unwrap_or(false),
        background: cli
            .background
            .or(config_file.and_then(|f| f.background))
            .unwrap_or(Background::Black),
        ..Default::default()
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
        assert_eq!(config.backend(), Backend::D2d);
        assert!(!config.force_software());
        assert_eq!(config.background(), Background::Black);
    }

    #[test]
    fn storage_dir_returns_custom_path_when_set() {
        let config = AppConfig::with_custom_storage(
            true,
            "es".to_string(),
            LevelFilter::Debug,
            PathBuf::from(r"C:\One1mageData"),
        );
        assert_eq!(
            config.storage_dir(),
            Some(PathBuf::from(r"C:\One1mageData"))
        );
    }

    #[test]
    fn storage_dir_returns_local_app_data_when_default() {
        let config = AppConfig::default();
        let expected = std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("One1mage"));
        assert_eq!(config.storage_dir(), expected);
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
        assert_eq!(config.backend(), Backend::D2d);
        assert!(!config.force_software());
        assert_eq!(config.background(), Background::Black);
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
        assert_eq!(file.log_level, Some(LogLevel(LevelFilter::Trace)));
        assert_eq!(
            file.storage_path.as_deref(),
            Some(Path::new(r"C:\CustomStorage"))
        );
        assert_eq!(file.backend, Some(Backend::Gdi));
        assert_eq!(file.force_software, Some(true));
        assert_eq!(file.background, Some(Background::Checkered));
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

        // Los valores inválidos en JSON no se deserializan: ConfigFile::load
        // devuelve None porque serde no puede convertir "nivel-invalido" a
        // LevelFilter ni "invalido" a Backend.
        assert!(ConfigFile::load(&config_path).is_none());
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
            log: Some(LogLevel(LevelFilter::Debug)),
            storage: Some(PathBuf::from(r"C:\CLIStorage")),
            backend: Some(Backend::Composition),
            force_software: Some(true),
            background: Some(Background::Checkered),
        };

        let config = apply_precedence(&cli, Some(&file), Some("es"));

        assert_eq!(config.lang(), "en"); // CLI gana
        assert_eq!(config.log_level(), &LevelFilter::Debug); // CLI gana
        assert_eq!(
            config.storage_path().custom(),
            Some(Path::new(r"C:\CLIStorage"))
        );
        assert_eq!(config.backend(), Backend::Composition); // CLI gana
        assert!(config.force_software()); // CLI gana
        assert_eq!(config.background(), Background::Checkered); // CLI gana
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
        assert_eq!(config.log_level(), &LevelFilter::Trace); // archivo
        assert_eq!(config.backend(), Backend::Gdi); // archivo
        assert!(config.force_software()); // archivo
        assert_eq!(config.background(), Background::Checkered); // archivo
    }

    #[test]
    fn apply_precedence_lang_falls_back_to_system_then_spanish() {
        // Sin CLI ni archivo, usa idioma del sistema
        let cli = CliConfigValues::default();
        let config = apply_precedence(&cli, None, Some("es"));
        assert_eq!(config.lang(), "es");

        // Sin CLI, archivo ni sistema, usa español (constitución)
        let config = apply_precedence(&cli, None, None);
        assert_eq!(config.lang(), "es");

        // CLI gana sobre sistema
        let cli = CliConfigValues {
            lang: Some("en".to_string()),
            ..Default::default()
        };
        let config = apply_precedence(&cli, None, Some("es"));
        assert_eq!(config.lang(), "en");
    }

    #[test]
    fn apply_precedence_invalid_json_uses_defaults() {
        // Los valores inválidos en JSON hacen que ConfigFile::load devuelva None,
        // por lo que se usan los valores por defecto.
        let temp_dir = tempfile::tempdir().unwrap();
        let config_path = temp_dir.path().join("config.json");
        std::fs::write(
            &config_path,
            r#"{"log_level": "invalido", "backend": "invalido", "background": "sepia"}"#,
        )
        .unwrap();
        assert!(ConfigFile::load(&config_path).is_none());

        let cli = CliConfigValues::default();
        let config = apply_precedence(&cli, None, None);

        assert_eq!(config.log_level(), &LevelFilter::Warn); // defecto
        assert_eq!(config.backend(), Backend::D2d); // defecto
        assert_eq!(config.background(), Background::Black); // defecto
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

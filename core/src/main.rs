//! One1mage - Native Windows Image Viewer
//!
//! Entry point for the application.

use log::error;
use one1mage::app::app_config::AppConfig;
use one1mage::cli::parse;
use simplelog::{
    ColorChoice, CombinedLogger, Config, SharedLogger, TermLogger, TerminalMode, WriteLogger,
};
use std::env::ArgsOs;
use std::{env, fs, process::ExitCode};

fn main() -> ExitCode {
    let mut args: ArgsOs = env::args_os();

    let app = parse(&mut args);

    let logs = create_logs(app.config());

    if let Err(error) = CombinedLogger::init(logs) {
        eprintln!("No se ha podido inicializar los logs: {}", error);
    }

    match app.run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            error!("{error}");
            ExitCode::FAILURE
        }
    }
}

/// Crea los destinos de registro: consola y archivo diario `AAAAMMDD.log`
/// en la ruta de almacenamiento configurada (RF-19).
pub(crate) fn create_logs(config: &AppConfig) -> Vec<Box<dyn SharedLogger>> {
    let term_logger = TermLogger::new(
        *config.log_level(),
        Config::default(),
        TerminalMode::Mixed,
        ColorChoice::Auto,
    );

    let mut loggers: Vec<Box<dyn SharedLogger>> = vec![term_logger];

    if let Some(storage_dir) = config.storage_dir() {
        let today = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .map(|d| {
                // Fecha local aproximada: segundos desde epoch -> días
                let days = d.as_secs() / 86400;
                // 1970-01-01 + days
                let year = 1970 + (days / 365) as u32;
                let month = 1 + ((days % 365) / 30) as u32;
                let day = 1 + (days % 30) as u32;
                format!("{year:04}{month:02}{day:02}")
            })
            .unwrap_or_else(|| "00000000".to_string());
        let log_path = storage_dir.join(format!("{today}.log"));
        if let Ok(file) = fs::File::create(&log_path) {
            let file_logger = WriteLogger::new(*config.log_level(), Config::default(), file);
            loggers.push(file_logger);
        }
    }

    loggers
}

#[cfg(test)]
mod tests {
    use super::*;
    use log::LevelFilter;
    use one1mage::app::app_config::AppConfig;
    use tempfile::tempdir;

    #[test]
    fn create_logs_includes_term_logger() {
        let config = AppConfig::default();
        let loggers = create_logs(&config);
        assert!(!loggers.is_empty());
    }

    #[test]
    fn create_logs_creates_daily_log_file() {
        let temp_dir = tempdir().unwrap();
        let config = AppConfig::with_custom_storage(
            false,
            "es".to_string(),
            LevelFilter::Debug,
            temp_dir.path().to_path_buf(),
        );
        let loggers = create_logs(&config);
        assert_eq!(loggers.len(), 2); // term + file

        // Debe existir al menos un archivo .log en el directorio de storage
        let log_files: Vec<_> = temp_dir
            .path()
            .read_dir()
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().map_or(false, |ext| ext == "log"))
            .collect();
        assert!(
            !log_files.is_empty(),
            "se esperaba al menos un archivo .log en {:?}",
            temp_dir.path()
        );
    }
}

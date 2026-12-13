//! One1mage - Native Windows Image Viewer
//!
//! Entry point for the application.

use log::error;
use simplelog::{
    ColorChoice, CombinedLogger, Config, SharedLogger, TermLogger, TerminalMode,
};
use std::env::ArgsOs;
use std::{env, process::ExitCode};
use one1mage::app::app_config::AppConfig;
use one1mage::cli::parse;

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

fn create_logs(config: &AppConfig) -> Vec<Box<dyn SharedLogger>> {
    let term_logger = TermLogger::new(
        config.log_level().clone(),
        Config::default(),
        TerminalMode::Mixed,
        ColorChoice::Auto,
    );

    vec![term_logger]
}

//! One1mage - Native Windows Image Viewer
//!
//! Entry point for the application.

use log::LevelFilter;
use one1mage::app;
use simplelog::{ColorChoice, CombinedLogger, Config, SharedLogger, TermLogger, TerminalMode};
use std::env::ArgsOs;
use std::{env, ffi::OsString, path::PathBuf, process::ExitCode};

fn main() -> ExitCode {
    let logs: Vec<Box<dyn SharedLogger>> = vec![TermLogger::new(
        LevelFilter::Info,
        Config::default(),
        TerminalMode::Mixed,
        ColorChoice::Auto,
    )];
    match CombinedLogger::init(logs) {
        Ok(_) => {}
        Err(error) => {
            println!("No se ha podido inicializar los logs: {}", error);
        }
    };

    let mut args: ArgsOs = env::args_os();
    let program: OsString = args.next().unwrap_or_else(|| OsString::from("One1mage"));
    let Some(image_path) = args.next() else {
        println!(
            "uso: {} <ruta-de-imagen>",
            PathBuf::from(&program).display()
        );
        return ExitCode::FAILURE;
    };

    let path = PathBuf::from(image_path);

    match app::AppService::run(&path) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

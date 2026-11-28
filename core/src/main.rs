//! One1mage - Native Windows Image Viewer
//!
//! Entry point for the application.

use one1mage::app;
use std::{env, ffi::OsString, path::PathBuf, process::ExitCode};

fn main() -> ExitCode {
    let mut args = env::args_os();
    let program = args.next().unwrap_or_else(|| OsString::from("One1mage"));
    let Some(image_path) = args.next() else {
        eprintln!("uso: {} <ruta-de-imagen>", PathBuf::from(&program).display());
        return ExitCode::FAILURE;
    };

    let path = PathBuf::from(image_path);
    
    match app::run(&path) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

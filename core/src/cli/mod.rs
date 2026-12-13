use std::env::ArgsOs;
use std::ffi::OsString;
use std::path::PathBuf;
use crate::app::app_config::AppConfig;
use crate::app::AppRunner;
use crate::app::viewer::Viewer;

pub fn parse(args: &mut ArgsOs) -> Box<dyn AppRunner>{
    let program: OsString = args.next()
        .unwrap_or_else(|| OsString::from("1mageViewer"));

    // TODO: Ruta de prueba, eliminar !!
    let image_path = args.next()
        .unwrap_or_else(|| OsString::from(
            "C:\\Users\\marco\\Repositorios\\One1mage\\core\\tests\\fixtures\\blueberries-scattered-silver-cup-wooden-Depositphotos_595837880_XL.jpg"));
    /*
    let Some(image_path) = args.next() else {
        println!(
            "uso: {} <ruta-de-imagen>",
            PathBuf::from(&program).display()
        );
        return ExitCode::FAILURE;
    };
    */

    let path = PathBuf::from(image_path);

    let config = AppConfig::default();

    // TODO: Escoger tipo de AppRunner
    Box::new(
        Viewer::new(program, config, path)
    )
}
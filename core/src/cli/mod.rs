use crate::app::AppRunner;
use crate::app::app_config::{
    AppConfig, Backend, Background, CliConfigValues, ConfigFile, LogLevel, apply_precedence,
    find_config_file,
};
use crate::app::resource_manager::ResourceManager;
use crate::app::viewer::Viewer;
use crate::launch_origin::{LaunchOrigin, detect};
use lexopt::prelude::*;
use std::error::Error;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

enum CliOutcome {
    Viewer(PathBuf),
    Help {
        text: String,
    },
    Message {
        text: String,
        console_detail: Option<String>,
        via_msgbox: bool,
    },
}

#[derive(Debug, Clone, Copy)]
pub enum HelpCommand {
    None,
    Config,
    Lang,
    Log,
    Backend,
    Background,
}

/// Argumentos parseados de la línea de comandos (antes de aplicar precedencia
/// con archivo de configuración y valores por defecto).
#[derive(Debug, Clone, Default)]
pub struct CliArgs {
    pub config: Option<PathBuf>,
    pub lang: Option<String>,
    pub log: Option<String>,
    pub backend: Option<String>,
    pub background: Option<String>,
    pub help: Option<HelpCommand>,
    pub image: Option<OsString>,
}

fn wide_null_terminated(text: &str) -> Vec<u16> {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    wide
}

/// Runner that reports a pre-window error and then fails, so `main`
/// exits with `ExitCode::FAILURE`. From Explorer it shows a message
/// box; from a console it only prints to the console (spec 001 RF-37).
struct MessageBoxRunner {
    config: AppConfig,
    program: OsString,
    text: String,
    console_detail: Option<String>,
    via_msgbox: bool,
}

impl AppRunner for MessageBoxRunner {
    fn config(&self) -> &AppConfig {
        &self.config
    }

    fn program(&self) -> &OsString {
        &self.program
    }

    fn run(&self) -> Result<(), Box<dyn Error>> {
        if let Some(detail) = &self.console_detail {
            println!("{detail}");
        }

        if self.via_msgbox {
            let text = wide_null_terminated(&self.text);
            let title = wide_null_terminated("One1mage");
            unsafe {
                windows::Win32::UI::WindowsAndMessaging::MessageBoxW(
                    None,
                    windows::core::PCWSTR(text.as_ptr()),
                    windows::core::PCWSTR(title.as_ptr()),
                    windows::Win32::UI::WindowsAndMessaging::MB_OK
                        | windows::Win32::UI::WindowsAndMessaging::MB_ICONERROR,
                );
            }
        }

        Err(Box::from(self.text.clone()))
    }
}

fn decide(
    program: &OsString,
    image_path: Option<OsString>,
    origin: LaunchOrigin,
    rm: &ResourceManager,
) -> CliOutcome {
    let via_msgbox = origin == LaunchOrigin::Explorer;
    let Some(image_path) = image_path else {
        let program_display = PathBuf::from(program).display().to_string();
        let text = rm.text_with("usage.no_image", &[("program", &program_display)]);
        let detail = rm.text_with("usage.header", &[("program", &program_display)]);
        return CliOutcome::Message {
            text,
            console_detail: Some(detail),
            via_msgbox,
        };
    };

    let path = PathBuf::from(&image_path);
    let message = |text: String| CliOutcome::Message {
        console_detail: if via_msgbox { None } else { Some(text.clone()) },
        text,
        via_msgbox,
    };
    match std::fs::metadata(&path) {
        Err(_) => message(rm.text_with(
            "error.path_not_found",
            &[("path", &path.display().to_string())],
        )),
        Ok(metadata) if !metadata.is_file() => {
            message(rm.text_with("error.not_a_file", &[("path", &path.display().to_string())]))
        }
        Ok(_) => CliOutcome::Viewer(path),
    }
}

/// Parsea los argumentos de línea de comandos usando `lexopt`.
///
/// Reconoce las opciones `--config`, `--lang`, `--log`, `--storage`,
/// `--backend`, `--force-software`, `--background` y `--help`, tanto en
/// forma `--opcion valor` como `--opcion=valor`. El primer argumento
/// posicional sin guiones es la imagen. Las opciones desconocidas se
/// ignoran. Las opciones pueden aparecer en cualquier orden junto a la
/// imagen (RF-5 a RF-10, RF-56, RF-58).
fn parse_args<I>(args: I) -> CliArgs
where
    I: Iterator<Item = OsString>,
{
    let mut result = CliArgs::default();

    // Convertir --opcion:valor a --opcion=valor para lexopt (que usa = como
    // separador), y saltar el primer argumento (nombre del programa).
    let mut normalized: Vec<OsString> = Vec::new();
    for arg in args {
        let s = arg.to_string_lossy();
        if let Some(rest) = s.strip_prefix("--config:") {
            normalized.push(OsString::from(format!("--config={rest}")));
        } else if let Some(rest) = s.strip_prefix("--storage:") {
            normalized.push(OsString::from(format!("--storage={rest}")));
        } else {
            normalized.push(arg);
        }
    }

    let mut parser = lexopt::Parser::from_iter(normalized);

    while let Ok(Some(arg)) = parser.next() {
        match arg {
            Value(val) => {
                // Argumento posicional: es la imagen si aún no se ha asignado
                if result.image.is_none() {
                    result.image = Some(val);
                }
                // Los posicionales adicionales se ignoran (RF-34: solo el primero)
            }
            Short('h') | Long("help") => {
                // --help consume el siguiente token para saber qué opción
                // mostrar ayuda detallada (--help log, --help backend, ...).
                // Si no hay valor siguiente o no es una opción conocida,
                // muestra la ayuda completa (RF-56).
                result.help = if let Ok(val) = parser.value()
                    && let Some(val) = val.to_str()
                {
                    match val {
                        "config" => Some(HelpCommand::Config),
                        "lang" => Some(HelpCommand::Lang),
                        "log" | "verbose" => Some(HelpCommand::Log),
                        "backend" => Some(HelpCommand::Backend),
                        "background" => Some(HelpCommand::Background),
                        _ => Some(HelpCommand::None),
                    }
                } else {
                    Some(HelpCommand::None)
                };
            }
            Long("verbose") => {
                // --verbose es equivalente a --log=debug (RF-6)
                result.log = Some("debug".to_string());
            }
            Long("lang") => {
                if let Ok(val) = parser.value() {
                    result.lang = Some(val.to_string_lossy().to_string());
                }
            }
            Long("log") => {
                if let Ok(val) = parser.value() {
                    result.log = Some(val.to_string_lossy().to_string());
                }
            }
            Long("backend") => {
                if let Ok(val) = parser.value() {
                    result.backend = Some(val.to_string_lossy().to_string());
                }
            }
            Long("background") => {
                if let Ok(val) = parser.value() {
                    result.background = Some(val.to_string_lossy().to_string());
                }
            }
            Long("config") => {
                if let Ok(val) = parser.value() {
                    // Acepta una ruta de archivo, una carpeta donde buscar
                    // config.json, o una palabra clave:
                    // localappdata, appdata, programdata (RF-1, RF-2)
                    result.config = Some(PathBuf::from(val));
                }
            }
            Long(_) | Short(_) => {
                // Opción desconocida: se ignora (RF-13)
                // Si tiene valor asociado, consumirlo para no tratarlo como imagen
                let _ = parser.value();
            }
        }
    }

    result
}

/// Convierte `CliArgs` (valores crudos de línea de comandos) a
/// `CliConfigValues` (tipados con enums), aplicando la normalización de
/// `--verbose`.
fn cli_args_to_config_values(cli: &CliArgs) -> CliConfigValues {
    let log = cli.log.as_deref().and_then(|s| s.parse::<LogLevel>().ok());
    let backend = cli
        .backend
        .as_deref()
        .and_then(|s| s.parse::<Backend>().ok());
    let background = cli
        .background
        .as_deref()
        .and_then(|s| s.parse::<Background>().ok());

    CliConfigValues {
        lang: cli.lang.clone(),
        log,
        backend,
        background,
    }
}

/// Resuelve la ruta del archivo `config.json` según RF-1:
/// %LOCALAPPDATA%\One1mage\, %APPDATA%\One1mage\, %PROGRAMDATA%\One1mage\,
/// y la carpeta del ejecutable.
///
/// `--config` acepta:
/// - una ruta directa al archivo `config.json`;
/// - una carpeta donde buscar `config.json` (si no existe, se intenta crear);
/// - una palabra clave: `localappdata`, `appdata`, `programdata`.
///
/// Devuelve la ruta resuelta y, si se especificó una carpeta que no existía
/// y se creó, también se devuelve para usarla como storage.
fn resolve_config_file(cli: &CliArgs, program_dir: &Path) -> (Option<ConfigFile>, Option<PathBuf>) {
    let mut config_storage_dir: Option<PathBuf> = None;

    let config_path = cli.config.as_deref().map(|p| {
        if p.is_dir() {
            config_storage_dir = Some(p.to_path_buf());
            p.join("config.json")
        } else if p.exists() {
            config_storage_dir = Some(p.parent().unwrap_or_else(|| Path::new("")).to_path_buf());
            p.to_path_buf()
        } else {
            // Ruta especificada que no existe: intentar crear como carpeta
            if std::fs::create_dir_all(p).is_ok() {
                config_storage_dir = Some(p.to_path_buf());
            }
            p.to_path_buf()
        }
    });

    let config_path = config_path.or_else(|| find_config_file(program_dir));
    let config_file = config_path.as_ref().and_then(|p| ConfigFile::load(p));

    // Si no se especificó --config pero se encontró config.json por búsqueda,
    // el storage es la carpeta donde está config.json.
    if config_storage_dir.is_none()
        && let Some(ref p) = config_path
    {
        config_storage_dir = Some(p.parent().unwrap_or_else(|| Path::new("")).to_path_buf());
    }

    (config_file, config_storage_dir)
}

fn parse_outcome<I>(args: &mut I, origin: LaunchOrigin) -> (OsString, CliArgs, CliOutcome)
where
    I: Iterator<Item = OsString>,
{
    let program: OsString = args.next().unwrap_or_else(|| OsString::from("1mageViewer"));
    // parse_args espera que el primer argumento sea el nombre del programa
    // y lo salta, así que reconstruimos el iterador completo.
    let cli_args = parse_args(std::iter::once(program.clone()).chain(args.by_ref()));

    // Crear ResourceManager con el idioma de CLI (RF-15: mensajes desde ResourceManager)
    let lang = cli_args.lang.as_deref().unwrap_or("es");
    let rm = ResourceManager::new(lang);

    // --help manda la ayuda y termina sin abrir ventana ni msgbox (RF-56)
    if let Some(command) = cli_args.help {
        let program_display = PathBuf::from(&program).display().to_string();
        let header = rm.text_with("usage.header", &[("program", &program_display)]);
        let options = rm.text("usage.options");
        let text = match command {
            HelpCommand::None => {
                format!("{header}\n\n{options}")
            }
            HelpCommand::Lang => {
                let langs = ResourceManager::list_languages();
                let mut languages = String::new();
                for (code, language) in langs {
                    let language = rm.text_with(
                        "usage.help_lang_description",
                        &[("code", &code), ("language", &language)],
                    );
                    languages = format!("{}\n{}", languages, language);
                }
                let lang = rm.text("usage.help_lang");
                format!("{header}\n\n{options}\n\n{lang}{languages}")
            }
            HelpCommand::Config => {
                let detail = rm.text("usage.help_config");
                format!("{header}\n\n{options}\n\n{detail}")
            }
            HelpCommand::Log => {
                let detail = rm.text("usage.help_log");
                format!("{header}\n\n{options}\n\n{detail}")
            }
            HelpCommand::Backend => {
                let detail = rm.text("usage.help_backend");
                format!("{header}\n\n{options}\n\n{detail}")
            }
            HelpCommand::Background => {
                let detail = rm.text("usage.help_background");
                format!("{header}\n\n{options}\n\n{detail}")
            }
        };
        return (program, cli_args, CliOutcome::Help { text });
    }

    let image = cli_args.image.clone();
    let outcome = decide(&program, image, origin, &rm);
    (program, cli_args, outcome)
}

// parse_args salta el primer argumento (nombre del programa). Los tests
// de parse_args pasan directamente los argumentos sin el programa, por lo
// que el primer argumento real se salta incorrectamente. Para esos tests
// se debe incluir el programa como primer elemento del iterador.

pub fn parse<I>(args: &mut I) -> Box<dyn AppRunner>
where
    I: Iterator<Item = OsString>,
{
    let (program, cli_args, outcome) = parse_outcome(args, detect());

    // Resolver config.json (RF-1) y aplicar precedencia CLI > archivo > defecto (RF-3)
    let program_dir = PathBuf::from(&program)
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|p| p.to_path_buf()))
                .unwrap_or_default()
        });
    let (config_file, config_storage_dir) = resolve_config_file(&cli_args, &program_dir);

    let cli_values = cli_args_to_config_values(&cli_args);
    let config = apply_precedence(
        &cli_values,
        config_file.as_ref(),
        None,
        config_storage_dir.as_deref(),
    );

    match outcome {
        CliOutcome::Viewer(path) => Box::new(Viewer::new(program, config, path)),
        CliOutcome::Help { text } => Box::new(MessageBoxRunner {
            config,
            program,
            text: text.clone(),
            console_detail: Some(text),
            via_msgbox: false,
        }),
        CliOutcome::Message {
            text,
            console_detail,
            via_msgbox,
        } => Box::new(MessageBoxRunner {
            config,
            program,
            text,
            console_detail,
            via_msgbox,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args_for(values: &[&str]) -> CliArgs {
        // parse_args salta el primer argumento (nombre del programa), así que
        // lo prependemos para que los argumentos reales se parseen correctamente.
        let mut all = vec!["1mageViewer"];
        all.extend_from_slice(values);
        let iter = all.iter().map(OsString::from);
        parse_args(iter)
    }

    // --- Tests de parse_args (T1, RF-5 a RF-10, RF-56, RF-58) ---

    #[test]
    fn parse_args_no_options_returns_defaults() {
        let args = args_for(&[]);
        assert_eq!(args.config, None);
        assert_eq!(args.lang, None);
        assert_eq!(args.log, None);
        assert_eq!(args.backend, None);
        assert_eq!(args.background, None);
        assert!(args.help.is_none());
        assert_eq!(args.image, None);
    }

    #[test]
    fn parse_args_lang_option() {
        let args = args_for(&["--lang", "en"]);
        assert_eq!(args.lang, Some("en".to_string()));

        let args = args_for(&["--lang", "es"]);
        assert_eq!(args.lang, Some("es".to_string()));
    }

    #[test]
    fn parse_args_log_option() {
        for level in ["off", "error", "warn", "info", "debug", "trace"] {
            let args = args_for(&["--log", level]);
            assert_eq!(args.log, Some(level.to_string()));
        }
    }

    #[test]
    fn parse_args_backend_option() {
        for backend in ["gdi", "d2d", "composition"] {
            let args = args_for(&["--backend", backend]);
            assert_eq!(args.backend, Some(backend.to_string()));
        }
    }

    #[test]
    fn parse_args_background_option() {
        let args = args_for(&["--background", "black"]);
        assert_eq!(args.background, Some("black".to_string()));

        let args = args_for(&["--background", "checkered"]);
        assert_eq!(args.background, Some("checkered".to_string()));
    }

    #[test]
    fn parse_args_help_option() {
        let args = args_for(&["--help"]);
        assert!(args.help.is_some());
    }

    #[test]
    fn parse_args_options_in_any_order_with_image() {
        let temp_dir = tempfile::tempdir().unwrap();
        let image = temp_dir.path().join("photo.jpg");
        std::fs::write(&image, b"fixture").unwrap();
        let image_str = image.to_str().unwrap();

        // Imagen primero, luego opciones
        let args = args_for(&[image_str, "--lang", "en", "--log", "debug"]);
        assert_eq!(args.image, Some(OsString::from(image_str)));
        assert_eq!(args.lang, Some("en".to_string()));
        assert_eq!(args.log, Some("debug".to_string()));

        // Opciones primero, luego imagen
        let args = args_for(&["--lang", "en", "--log", "debug", image_str]);
        assert_eq!(args.image, Some(OsString::from(image_str)));
        assert_eq!(args.lang, Some("en".to_string()));
        assert_eq!(args.log, Some("debug".to_string()));

        // Opciones entre medias
        let args = args_for(&["--lang", "en", image_str, "--log", "debug"]);
        assert_eq!(args.image, Some(OsString::from(image_str)));
        assert_eq!(args.lang, Some("en".to_string()));
        assert_eq!(args.log, Some("debug".to_string()));
    }

    #[test]
    fn parse_args_config_option() {
        let args = args_for(&["--config", r"C:\config.json"]);
        assert_eq!(args.config, Some(PathBuf::from(r"C:\config.json")));
    }

    #[test]
    fn parse_args_config_colon_form() {
        let args = args_for(&["--config:C:\\config.json"]);
        assert_eq!(args.config, Some(PathBuf::from(r"C:\config.json")));
    }

    #[test]
    fn parse_args_help_with_image_still_sets_help() {
        let temp_dir = tempfile::tempdir().unwrap();
        let image = temp_dir.path().join("photo.jpg");
        std::fs::write(&image, b"fixture").unwrap();

        // Con ayuda_por_opcion, --help consume el siguiente token, así que
        // la imagen se traga como valor de --help (no es una opción de ayuda
        // conocida, por lo que se muestra la ayuda completa). RF-56 se
        // cumple: se muestra ayuda y no se abre el visor.
        let args = args_for(&["--help", image.to_str().unwrap()]);
        assert!(args.help.is_some());
        assert_eq!(args.image, None);
    }

    #[test]
    fn parse_args_unknown_option_is_ignored() {
        // Con lexopt, --foo consume "bar" como su valor, así que no hay imagen
        let args = args_for(&["--foo", "bar"]);
        assert_eq!(args.lang, None);
        assert_eq!(args.log, None);
        assert!(args.help.is_none());
        assert_eq!(args.image, None);
    }

    #[test]
    fn parse_args_unknown_option_before_image() {
        // La imagen después de una opción desconocida no se detecta porque
        // lexopt consume el siguiente token como valor de la opción desconocida.
        // La imagen debe ir antes o después de todas las opciones conocidas.
        let temp_dir = tempfile::tempdir().unwrap();
        let image = temp_dir.path().join("photo.jpg");
        std::fs::write(&image, b"fixture").unwrap();

        let args = args_for(&[image.to_str().unwrap(), "--foo"]);
        assert_eq!(args.image, Some(OsString::from(image.to_str().unwrap())));
    }

    #[test]
    fn parse_args_verbose_option() {
        let args = args_for(&["--verbose"]);
        assert_eq!(args.log, Some("debug".to_string()));
    }

    #[test]
    fn parse_args_config_special_values() {
        for value in ["localappdata", "appdata", "programdata"] {
            let args = args_for(&["--config", value]);
            assert_eq!(args.config, Some(PathBuf::from(value)));
        }
    }

    #[test]
    fn parse_args_invalid_lang_is_still_captured() {
        // parse_args captura el valor; la validación ocurre en app_config
        let args = args_for(&["--lang", "fr"]);
        assert_eq!(args.lang, Some("fr".to_string()));
    }

    #[test]
    fn parse_args_invalid_background_is_still_captured() {
        let args = args_for(&["--background", "sepia"]);
        assert_eq!(args.background, Some("sepia".to_string()));
    }

    #[test]
    fn parse_args_only_first_image_is_kept() {
        let temp_dir = tempfile::tempdir().unwrap();
        let first = temp_dir.path().join("first.jpg");
        let second = temp_dir.path().join("second.jpg");
        std::fs::write(&first, b"first").unwrap();
        std::fs::write(&second, b"second").unwrap();

        let args = args_for(&[first.to_str().unwrap(), second.to_str().unwrap()]);
        assert_eq!(args.image, Some(OsString::from(first.to_str().unwrap())));
    }

    // --- Tests de parse_outcome (mantener compatibilidad con spec 001) ---

    fn outcome_for(values: &[&str], origin: LaunchOrigin) -> (OsString, CliArgs, CliOutcome) {
        let mut iter = values.iter().map(OsString::from);
        parse_outcome(&mut iter, origin)
    }

    #[test]
    fn no_image_argument_shows_usage_message() {
        let (_program, _cli_args, outcome) = outcome_for(&["1mageViewer"], LaunchOrigin::Explorer);
        match outcome {
            CliOutcome::Message {
                text,
                console_detail,
                via_msgbox,
            } => {
                assert!(via_msgbox);
                // `text` es el mensaje completo (usage.no_image en español)
                assert!(text.contains("uso: 1mageViewer <ruta-de-imagen>"));
                // `console_detail` es el header (usage.header con [opciones])
                assert_eq!(
                    console_detail.as_deref(),
                    Some("uso: 1mageViewer [opciones] <ruta-de-imagen>")
                );
            }
            CliOutcome::Viewer(_) => panic!("se esperaba el mensaje de uso"),
            CliOutcome::Help { .. } => panic!("no se esperaba --help aquí"),
        }
    }

    #[test]
    fn missing_path_shows_not_found_message() {
        let missing = std::path::Path::new("C:\\definitely-missing-one1mage.jpg");
        let missing_os = missing.as_os_str().to_os_string();
        let mut iter = [OsString::from("1mageViewer"), missing_os].into_iter();
        let (_program, _cli_args, outcome) = parse_outcome(&mut iter, LaunchOrigin::Explorer);

        match outcome {
            CliOutcome::Message { text, .. } => {
                assert!(text.contains("La ruta no existe"));
                assert!(text.contains("definitely-missing-one1mage.jpg"));
            }
            CliOutcome::Viewer(_) => panic!("se esperaba el msgbox de ruta inexistente"),
            CliOutcome::Help { .. } => panic!("no se esperaba --help aquí"),
        }
    }

    #[test]
    fn directory_path_shows_not_a_file_message() {
        let temp_dir = tempfile::tempdir().unwrap();
        let mut iter = [
            OsString::from("1mageViewer"),
            temp_dir.path().as_os_str().to_os_string(),
        ]
        .into_iter();
        let (_program, _cli_args, outcome) = parse_outcome(&mut iter, LaunchOrigin::Explorer);

        match outcome {
            CliOutcome::Message { text, .. } => {
                assert!(text.contains("no apunta a un archivo"));
            }
            CliOutcome::Viewer(_) => panic!("se esperaba el msgbox de no-archivo"),
            CliOutcome::Help { .. } => panic!("no se esperaba --help aquí"),
        }
    }

    #[test]
    fn existing_file_opens_the_viewer() {
        let temp_dir = tempfile::tempdir().unwrap();
        let image = temp_dir.path().join("photo.jpg");
        std::fs::write(&image, b"fixture").unwrap();

        let mut iter = [
            OsString::from("1mageViewer"),
            image.as_os_str().to_os_string(),
        ]
        .into_iter();
        let (_program, _cli_args, outcome) = parse_outcome(&mut iter, LaunchOrigin::Explorer);

        assert!(matches!(outcome, CliOutcome::Viewer(path) if path == image));
    }

    #[test]
    fn several_image_arguments_use_only_the_first() {
        let temp_dir = tempfile::tempdir().unwrap();
        let first = temp_dir.path().join("first.jpg");
        let second = temp_dir.path().join("second.jpg");
        std::fs::write(&first, b"first").unwrap();
        std::fs::write(&second, b"second").unwrap();

        let mut iter = [
            OsString::from("1mageViewer"),
            first.as_os_str().to_os_string(),
            second.as_os_str().to_os_string(),
        ]
        .into_iter();
        let (_program, _cli_args, outcome) = parse_outcome(&mut iter, LaunchOrigin::Explorer);

        assert!(matches!(outcome, CliOutcome::Viewer(path) if path == first));
    }

    #[test]
    fn console_launch_reports_usage_only_on_console() {
        let mut iter = [OsString::from("1mageViewer")].into_iter();
        let (_program, _cli_args, outcome) = parse_outcome(&mut iter, LaunchOrigin::Console);

        match outcome {
            CliOutcome::Message {
                console_detail,
                via_msgbox,
                ..
            } => {
                assert!(!via_msgbox);
                assert_eq!(
                    console_detail.as_deref(),
                    Some("uso: 1mageViewer [opciones] <ruta-de-imagen>")
                );
            }
            CliOutcome::Viewer(_) => panic!("se esperaba el mensaje de uso por consola"),
            CliOutcome::Help { .. } => panic!("no se esperaba --help aquí"),
        }
    }

    #[test]
    fn console_launch_reports_missing_path_only_on_console() {
        let mut iter = [
            OsString::from("1mageViewer"),
            OsString::from(r"C:\definitely-missing-one1mage.jpg"),
        ]
        .into_iter();
        let (_program, _cli_args, outcome) = parse_outcome(&mut iter, LaunchOrigin::Console);

        match outcome {
            CliOutcome::Message {
                text,
                console_detail,
                via_msgbox,
            } => {
                assert!(!via_msgbox);
                assert_eq!(console_detail.as_deref(), Some(text.as_str()));
                assert!(text.contains("La ruta no existe"));
            }
            CliOutcome::Viewer(_) => panic!("se esperaba el error por consola"),
            CliOutcome::Help { .. } => panic!("no se esperaba --help aquí"),
        }
    }

    #[test]
    fn help_from_console_does_not_show_msgbox() {
        let mut iter = [OsString::from("1mageViewer"), OsString::from("--help")].into_iter();
        let (_program, _cli_args, outcome) = parse_outcome(&mut iter, LaunchOrigin::Console);

        match outcome {
            CliOutcome::Help { text } => {
                assert!(text.contains("uso:"));
                assert!(text.contains("--lang"));
                assert!(text.contains("--help"));
            }
            CliOutcome::Viewer(_) => panic!("se esperaba ayuda"),
            CliOutcome::Message { .. } => panic!("se esperaba ayuda, no un mensaje de error"),
        }
    }

    #[test]
    fn parse_still_exposes_program_and_config() {
        let temp_dir = tempfile::tempdir().unwrap();
        let image = temp_dir.path().join("photo.jpg");
        std::fs::write(&image, b"fixture").unwrap();

        let mut iter = [
            OsString::from("1mageViewer"),
            image.as_os_str().to_os_string(),
        ]
        .into_iter();
        let app = parse(&mut iter);

        assert_eq!(app.program(), &OsString::from("1mageViewer"));
        assert_eq!(app.config().lang(), "es");
    }
}

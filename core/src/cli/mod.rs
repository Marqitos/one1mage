use crate::app::AppRunner;
use crate::app::app_config::AppConfig;
use crate::app::viewer::Viewer;
use crate::launch_origin::{LaunchOrigin, detect};
use std::error::Error;
use std::ffi::OsString;
use std::path::PathBuf;

enum CliOutcome {
    Viewer(PathBuf),
    Message {
        text: String,
        console_detail: Option<String>,
        via_msgbox: bool,
    },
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

fn decide(program: &OsString, image_path: Option<OsString>, origin: LaunchOrigin) -> CliOutcome {
    let via_msgbox = origin == LaunchOrigin::Explorer;
    let Some(image_path) = image_path else {
        let program_display = PathBuf::from(program).display().to_string();
        let detail = format!("uso: {program_display} <ruta-de-imagen>");
        return CliOutcome::Message {
            text: format!("Debe indicar la ruta de una imagen.\n\n{detail}"),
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
        Err(_) => message(format!("La ruta no existe:\n{}", path.display())),
        Ok(metadata) if !metadata.is_file() => message(format!(
            "La ruta no apunta a un archivo:\n{}",
            path.display()
        )),
        Ok(_) => CliOutcome::Viewer(path),
    }
}

fn parse_outcome<I>(args: &mut I, origin: LaunchOrigin) -> (OsString, CliOutcome)
where
    I: Iterator<Item = OsString>,
{
    let program: OsString = args.next().unwrap_or_else(|| OsString::from("1mageViewer"));
    // Only the first positional argument is the image (spec 001 RF-34);
    // any remaining arguments are ignored.
    let image_path = args.next();
    let outcome = decide(&program, image_path, origin);
    (program, outcome)
}

pub fn parse<I>(args: &mut I) -> Box<dyn AppRunner>
where
    I: Iterator<Item = OsString>,
{
    let (program, outcome) = parse_outcome(args, detect());
    let config = AppConfig::default();

    match outcome {
        CliOutcome::Viewer(path) => Box::new(Viewer::new(program, config, path)),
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

    fn outcome_for(values: &[&str]) -> (OsString, CliOutcome) {
        let mut iter = values.iter().map(OsString::from);
        parse_outcome(&mut iter, LaunchOrigin::Explorer)
    }

    #[test]
    fn no_image_argument_shows_usage_message() {
        let (_program, outcome) = outcome_for(&["1mageViewer"]);
        match outcome {
            CliOutcome::Message {
                text,
                console_detail,
                via_msgbox,
            } => {
                assert!(via_msgbox);
                assert!(text.contains("uso: 1mageViewer <ruta-de-imagen>"));
                assert_eq!(
                    console_detail.as_deref(),
                    Some("uso: 1mageViewer <ruta-de-imagen>")
                );
            }
            CliOutcome::Viewer(_) => panic!("se esperaba el mensaje de uso"),
        }
    }

    #[test]
    fn missing_path_shows_not_found_message() {
        let missing = std::path::Path::new("C:\\definitely-missing-one1mage.jpg");
        let missing_os = missing.as_os_str().to_os_string();
        let mut iter = [OsString::from("1mageViewer"), missing_os].into_iter();
        let (_program, outcome) = parse_outcome(&mut iter, LaunchOrigin::Explorer);

        match outcome {
            CliOutcome::Message { text, .. } => {
                assert!(text.contains("La ruta no existe"));
                assert!(text.contains("definitely-missing-one1mage.jpg"));
            }
            CliOutcome::Viewer(_) => panic!("se esperaba el msgbox de ruta inexistente"),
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
        let (_program, outcome) = parse_outcome(&mut iter, LaunchOrigin::Explorer);

        match outcome {
            CliOutcome::Message { text, .. } => {
                assert!(text.contains("no apunta a un archivo"));
            }
            CliOutcome::Viewer(_) => panic!("se esperaba el msgbox de no-archivo"),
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
        let (_program, outcome) = parse_outcome(&mut iter, LaunchOrigin::Explorer);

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
        let (_program, outcome) = parse_outcome(&mut iter, LaunchOrigin::Explorer);

        assert!(matches!(outcome, CliOutcome::Viewer(path) if path == first));
    }

    #[test]
    fn console_launch_reports_usage_only_on_console() {
        let mut iter = [OsString::from("1mageViewer")].into_iter();
        let (_program, outcome) = parse_outcome(&mut iter, LaunchOrigin::Console);

        match outcome {
            CliOutcome::Message {
                console_detail,
                via_msgbox,
                ..
            } => {
                assert!(!via_msgbox);
                assert_eq!(
                    console_detail.as_deref(),
                    Some("uso: 1mageViewer <ruta-de-imagen>")
                );
            }
            CliOutcome::Viewer(_) => panic!("se esperaba el mensaje de uso por consola"),
        }
    }

    #[test]
    fn console_launch_reports_missing_path_only_on_console() {
        let mut iter = [
            OsString::from("1mageViewer"),
            OsString::from(r"C:\definitely-missing-one1mage.jpg"),
        ]
        .into_iter();
        let (_program, outcome) = parse_outcome(&mut iter, LaunchOrigin::Console);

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
        assert_eq!(app.config().lang(), "en");
    }
}

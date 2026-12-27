use crate::app::AppRunner;
use crate::app::app_config::AppConfig;
use crate::app::viewer::Viewer;
use std::error::Error;
use std::ffi::OsString;
use std::path::PathBuf;

enum CliOutcome {
    Viewer(PathBuf),
    Message {
        text: String,
        console_detail: Option<String>,
    },
}

fn wide_null_terminated(text: &str) -> Vec<u16> {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    wide
}

/// Runner that shows a message box and then fails, so `main` exits with
/// `ExitCode::FAILURE` after the user closes it (spec 001 RF-10/RF-13/RF-14).
struct MessageBoxRunner {
    config: AppConfig,
    program: OsString,
    text: String,
    console_detail: Option<String>,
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

        Err(Box::from(self.text.clone()))
    }
}

fn decide(program: &OsString, image_path: Option<OsString>) -> CliOutcome {
    let Some(image_path) = image_path else {
        let program_display = PathBuf::from(program).display().to_string();
        let detail = format!("uso: {program_display} <ruta-de-imagen>");
        return CliOutcome::Message {
            text: format!("Debe indicar la ruta de una imagen.\n\n{detail}"),
            console_detail: Some(detail),
        };
    };

    let path = PathBuf::from(&image_path);
    match std::fs::metadata(&path) {
        Err(_) => CliOutcome::Message {
            text: format!("La ruta no existe:\n{}", path.display()),
            console_detail: None,
        },
        Ok(metadata) if !metadata.is_file() => CliOutcome::Message {
            text: format!("La ruta no apunta a un archivo:\n{}", path.display()),
            console_detail: None,
        },
        Ok(_) => CliOutcome::Viewer(path),
    }
}

fn parse_outcome<I>(args: &mut I) -> (OsString, CliOutcome)
where
    I: Iterator<Item = OsString>,
{
    let program: OsString = args.next().unwrap_or_else(|| OsString::from("1mageViewer"));
    // Only the first positional argument is the image (spec 001 RF-34);
    // any remaining arguments are ignored.
    let image_path = args.next();
    let outcome = decide(&program, image_path);
    (program, outcome)
}

pub fn parse<I>(args: &mut I) -> Box<dyn AppRunner>
where
    I: Iterator<Item = OsString>,
{
    let (program, outcome) = parse_outcome(args);
    let config = AppConfig::default();

    match outcome {
        CliOutcome::Viewer(path) => Box::new(Viewer::new(program, config, path)),
        CliOutcome::Message {
            text,
            console_detail,
        } => Box::new(MessageBoxRunner {
            config,
            program,
            text,
            console_detail,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome_for(values: &[&str]) -> (OsString, CliOutcome) {
        let mut iter = values.iter().map(OsString::from);
        parse_outcome(&mut iter)
    }

    #[test]
    fn no_image_argument_shows_usage_message() {
        let (_program, outcome) = outcome_for(&["1mageViewer"]);
        match outcome {
            CliOutcome::Message {
                text,
                console_detail,
            } => {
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
        let (_program, outcome) = parse_outcome(&mut iter);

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
        let (_program, outcome) = parse_outcome(&mut iter);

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
        let (_program, outcome) = parse_outcome(&mut iter);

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
        let (_program, outcome) = parse_outcome(&mut iter);

        assert!(matches!(outcome, CliOutcome::Viewer(path) if path == first));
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

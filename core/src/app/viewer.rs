use crate::FileInfo;
use crate::app::AppRunner;
use crate::app::app_config::AppConfig;
use crate::app::background_loader::BackgroundImageLoader;
use crate::display::Display;
use log::error;
use std::error::Error;
use std::ffi::OsString;
use std::path::PathBuf;

pub struct Viewer {
    config: AppConfig,
    path: PathBuf,
    program: OsString,
}

impl Viewer {
    pub fn new(program: OsString, config: AppConfig, path: PathBuf) -> Self {
        Self {
            config,
            path,
            program,
        }
    }
}

impl AppRunner for Viewer {
    fn config(&self) -> &AppConfig {
        &self.config
    }
    fn program(&self) -> &OsString {
        &self.program
    }
    /// Run de Viewer Application
    fn run(&self) -> Result<(), Box<dyn Error>> {
        // Get folder info first
        // - doesn't need database
        let file_info = FileInfo::from_path(&self.path).map_err(|error| {
            error!("no se pudo inspeccionar '{}': {error}", self.path.display());
            error
        })?;

        // Show window using Display (without image initially)
        // - UI appears immediately!
        let mut display = Display::default();
        let handle = display.show_window()?;
        let (preview_width, preview_height) = handle.preview_dimensions();

        // Get the sender for background thread to send data
        // - images, folder listing
        let image_sender = handle
            .image_sender()
            .expect("image sender should be available");

        // Create background image loader
        let background_loader = BackgroundImageLoader::new(&self.config);
        // Load image in background and send to UI thread
        background_loader.begin_load(&file_info, preview_width, preview_height, image_sender);

        // Run the message loop - UI is responsive immediately!
        handle.run()?;

        Ok(())
    }
}

//! Application runner for coordinating UI and business logic

use crate::app::app_config::AppConfig;
use crate::app::storage_service::StorageService;
use crate::app::background_loader::BackgroundImageLoader;
use crate::app::service_traits::{StorageService as StorageServiceTrait, ResourceService as ResourceServiceTrait, BackgroundImageLoader as BackgroundImageLoaderTrait};
use crate::display::Display;
use crate::files::FileInfo;
use log::error;
use std::path::Path;

/// Main application runner that coordinates all services
impl AppRunner {

    /// Run the application with the given image path
    pub fn run(&mut self, image_path: &Path) -> Result<(), Box<dyn std::error::Error>> {
        // Get folder info first (doesn't need database)
        let file_info = FileInfo::from_path(image_path).map_err(|error| {
            error!(
                "no se pudo inspeccionar '{}': {error}",
                image_path.display()
            );
            error
        })?;

        // Show window using Display (without image initially) - UI appears immediately!
        let mut display = Display::default();
        let handle = display.show_window()?;
        let (preview_width, preview_height) = handle.preview_dimensions();

        // Get the sender for background thread to send images
        let image_sender = handle.image_sender().expect("image sender should be available");

        // Create background image loader
        let cache = self.storage_service.cache();
        let database = self.storage_service.database();
        let background_loader = BackgroundImageLoader::new(cache, database);

        // Load image in background and send to UI thread
        background_loader.load_and_send(&file_info, preview_width, preview_height, image_sender);

        // Run the message loop - UI is responsive immediately!
        handle.run()?;

        Ok(())
    }

}
//! Background image loading service

use image::RgbaImage;
use log::debug;
use std::sync::mpsc;

use crate::app::AppService;
use crate::app::app_config::AppConfig;
use crate::files::FileInfo;
use crate::models::image_info::ImageInfo;

/// Service for loading images in background thread
pub struct BackgroundImageLoader {
    config: AppConfig,
    //service: AppService,
}

impl BackgroundImageLoader {
    /// Create a new background image loader
    pub fn new(config: &AppConfig) -> Self {
        //let service = AppService::new(config);
        Self {
            config: config.clone(),
            //service,
        }
    }

    /// Load image in background and send to UI thread via channel
    pub fn begin_load(
        &self,
        file_info: &FileInfo,
        preview_width: u32,
        preview_height: u32,
        sender: mpsc::Sender<RgbaImage>,
    ) {
        let file_info = file_info.clone();
        let mut service = AppService::new(&self.config);

        std::thread::spawn(move || {
            // Get database and image info first
            let option_info = service.database().get_by_path(&file_info);

            let _image_info = match option_info {
                Some(image_info) => {
                    // Load preview from cache
                    debug!("Cargando imagen desde caché");
                    let image = service.storage().cache().preview(
                        &image_info,
                        preview_width,
                        preview_height,
                        None,
                    );
                    // Send image to UI thread via channel
                    let _ = sender.send(image);
                    image_info
                }
                None => {
                    // Load full image from file
                    debug!("Cargando imagen desde archivo");
                    let (image, bytes) = file_info.load_image().unwrap();
                    // Send image to UI thread via channel
                    let _ = sender.send(image);
                    let image_info = ImageInfo::from_file_n_data(file_info, &bytes).unwrap();
                    // TODO: Guardar información en BBDD
                    image_info
                }
            };

            //let folder_images = FolderListing::from_file_info(&file_info);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::app_config::AppConfig;
    use log::LevelFilter;
    use std::path::PathBuf;
    use std::time::Duration;

    #[test]
    fn begin_load_sends_a_decoded_image_for_a_valid_fixture() {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join("blueberries-scattered-silver-cup-wooden-Depositphotos_595837880_XL.jpg");
        let file_info = FileInfo::from_path(&fixture).unwrap();
        let temp_dir = tempfile::tempdir().unwrap();
        let config = AppConfig::with_custom_storage(
            false,
            "en".to_string(),
            LevelFilter::Off,
            temp_dir.path().to_path_buf(),
        );
        let loader = BackgroundImageLoader::new(&config);
        let (sender, receiver) = mpsc::channel();

        loader.begin_load(&file_info, 200, 200, sender);

        let image = receiver.recv_timeout(Duration::from_secs(30)).unwrap();
        assert!(image.width() > 0);
        assert!(image.height() > 0);
    }
}

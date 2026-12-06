use std::io;
use std::io::Cursor;
use image::{ImageReader, RgbaImage};
use crate::{FileInfo, SHA256};

/// Image file information
#[derive(Clone, Debug)]
pub struct ImageInfo {
    pub file: FileInfo,
    pub hash: SHA256,
    pub width: u32,
    pub height: u32,
    pub mime_type: String,
}

impl ImageInfo {
    pub fn from_file_n_data(file: FileInfo, bytes: Vec<u8>) -> Result<Self, io::Error> {
        // Compute hash
        let hash: SHA256;
        {
            let mut cursor = Cursor::new(&bytes);
            hash = SHA256::from_reader(&mut cursor)?;
        }

        // Read image info
        let mime_type: String;
        let width: u32;
        let height: u32;
        {
            let cursor = Cursor::new(&bytes);
            let image_reader = ImageReader::new(cursor)
                .with_guessed_format()?;
            mime_type = match image_reader.format() {
                Some(image::ImageFormat::Jpeg) => "image/jpeg".to_string(),
                Some(image::ImageFormat::Png) => "image/png".to_string(),
                _ => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "el contenido no es una imagen reconocida",
                    ));
                }
            };
            (width, height) = image_reader
                .into_dimensions()
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?;
        }

        Ok(ImageInfo {
            file,
            hash,
            width,
            height,
            mime_type
        })
    }

}
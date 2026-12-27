use crate::{FileInfo, SHA256};
use image::ImageReader;
use std::io;
use std::io::Cursor;

/// Image file information
#[derive(Clone, Debug)]
pub struct ImageInfo {
    pub file: FileInfo,
    pub hash: SHA256,
    /// SHA-256 of the first 64 KiB of the file, when known. Probable
    /// identity prefilter only; never a substitute for the full hash.
    pub hash64k: Option<SHA256>,
    pub width: u32,
    pub height: u32,
    pub mime_type: String,
}

impl ImageInfo {
    pub fn from_file_n_data(file: FileInfo, bytes: &Vec<u8>) -> Result<Self, io::Error> {
        // Compute hash
        let hash: SHA256;
        {
            let mut cursor = Cursor::new(bytes);
            hash = SHA256::from_reader(&mut cursor)?;
        }

        let hash64k = {
            let prefix_len = bytes.len().min(64 * 1024);
            Some(SHA256::from_slice(&bytes[..prefix_len]))
        };

        // Read image info
        let mime_type: String;
        let width: u32;
        let height: u32;
        {
            let cursor = Cursor::new(bytes);
            let image_reader = ImageReader::new(cursor).with_guessed_format()?;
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
            hash64k,
            width,
            height,
            mime_type,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    #[test]
    fn from_file_n_data_reads_dimensions_hash_and_mime_type() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join("blueberries-scattered-silver-cup-wooden-Depositphotos_595837880_XL.jpg");
        let file = FileInfo::from_path(&path).unwrap();
        let bytes = fs::read(&path).unwrap();

        let info = ImageInfo::from_file_n_data(file, &bytes).unwrap();

        assert_eq!(info.mime_type, "image/jpeg");
        assert!(info.width > 0);
        assert!(info.height > 0);
        assert!(info.hash64k.is_some());
    }

    #[test]
    fn from_file_n_data_rejects_corrupt_content() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join("blueberries-scattered-silver-cup-wooden-Depositphotos_595837880_XL.jpg");
        let file = FileInfo::from_path(&path).unwrap();
        let bytes = vec![0, 1, 2, 3];

        assert!(ImageInfo::from_file_n_data(file, &bytes).is_err());
    }
}

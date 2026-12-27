pub mod file_system;
pub mod null;

use crate::ImageDatabase;
use log::{error, warn};
use std::fs::File;
use std::path::{Path, PathBuf};

/// Cache directory structure
#[derive(Clone)]
pub struct Cache(pub PathBuf);

/// Application storage paths (database, cache)
pub trait AppStoragePaths: Send + Sync {
    /// Get database file path, if available
    fn database(&self) -> Box<dyn ImageDatabase>;
    /// Get cache directory
    fn cache(&self) -> Cache;
    /// Get app data directory, if available
    fn data_dir(&self) -> Option<&Path>;
}

fn bgra_bytes_to_rgba(bytes: &[u8], width: u32, height: u32) -> Option<image::RgbaImage> {
    if bytes.len() != (width as usize) * (height as usize) * 4 {
        return None;
    }
    let mut rgba = Vec::with_capacity(bytes.len());
    for pixel in bytes.as_chunks::<4>().0 {
        rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
    }
    image::RgbaImage::from_raw(width, height, rgba)
}

fn parse_preview_filename(name: &str) -> Option<(u32, u32)> {
    let stem = name
        .strip_suffix(".bgra")
        .or_else(|| name.strip_suffix(".png"))?;
    let (w, h) = stem.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

impl Cache {
    /// Get the cache root path
    pub fn path(&self) -> &PathBuf {
        &self.0
    }

    /// Get thumbnail path for a hash (uses sharding: first 2 chars / thumb / rest)
    pub fn thumbnail_path(cache_dir: &Path, hash: &crate::SHA256) -> PathBuf {
        cache_dir
            .join(hash.first())
            .join("thumb")
            .join(format!("{}.pbgra", hash.last()))
    }

    /// Root directory (by hash shard) holding every cached preview size.
    pub fn preview_root(cache_dir: &Path, hash: &crate::SHA256) -> PathBuf {
        cache_dir.join(hash.first())
    }

    /// Path of a cached preview: `<shard>/<W>x<H>/<hash rest>.bgra`.
    pub fn preview_path(
        cache_dir: &Path,
        hash: &crate::SHA256,
        width: u32,
        height: u32,
    ) -> PathBuf {
        Cache::preview_root(cache_dir, hash)
            .join(format!("{width}x{height}"))
            .join(format!("{}.bgra", hash.last()))
    }

    /// Get thumbnail for a hash
    pub fn thumbnail(&self, hash: &crate::SHA256) -> Option<File> {
        let path = Cache::thumbnail_path(&self.0, hash);
        if path.exists() && path.is_file() {
            match File::open(&path) {
                Ok(file) => Some(file),
                Err(error) => {
                    error!("Error al cargar la miniatura: {}", error);
                    None
                }
            }
        } else {
            if let Some(parent) = path.parent() {
                match std::fs::create_dir_all(parent) {
                    Ok(_) => (),
                    Err(error) => {
                        error!(
                            "Error al crear la estructura de cache de archivos: {}",
                            error
                        );
                    }
                };
            } else {
                warn!("no se pudo determinar la carpeta de la miniatura");
            }
            None
        }
    }

    /// Load a cached preview for `hash` covering the requested size:
    /// the smallest cached preview (by area) whose dimensions are at
    /// least the requested ones and whose area exceeds the requested
    /// area by at most 15 % (spec 001 RF-33). Supports the raw PBGRA8
    /// files (`<W>x<H>.bgra`) and legacy PNG previews (`<W>x<H>.png`).
    pub fn cached_preview(
        &self,
        hash: &crate::SHA256,
        request_width: u32,
        request_height: u32,
    ) -> Option<image::RgbaImage> {
        if request_width == 0 || request_height == 0 {
            return None;
        }
        let root = Cache::preview_root(&self.0, hash);
        let request_area = u64::from(request_width) * u64::from(request_height);

        // Candidates: (area, priority, path, width, height). Priority
        // breaks area ties: current .bgra layout > legacy preview/*.bgra
        // > legacy preview/*.png.
        let mut best: Option<(u64, u8, PathBuf, u32, u32)> = None;
        let mut consider = |path: PathBuf, w: u32, h: u32, priority: u8| {
            if w < request_width || h < request_height {
                return;
            }
            let area = u64::from(w) * u64::from(h);
            if area * 100 > request_area * 115 {
                return;
            }
            let replace = match &best {
                None => true,
                Some((best_area, best_priority, _, _, _)) => {
                    area < *best_area || (area == *best_area && priority > *best_priority)
                }
            };
            if replace {
                best = Some((area, priority, path, w, h));
            }
        };

        // Current layout: <shard>/<W>x<H>/<hash rest>.bgra
        if let Ok(entries) = std::fs::read_dir(&root) {
            for entry in entries.flatten() {
                let dir_path = entry.path();
                if !dir_path.is_dir() {
                    continue;
                }
                let Some(name) = dir_path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let Some((w, h)) = parse_preview_filename(&format!("{name}.bgra")) else {
                    continue;
                };
                let file = dir_path.join(format!("{}.bgra", hash.last()));
                if file.is_file() {
                    consider(file, w, h, 2);
                }
            }
        }

        // Legacy layout: <shard>/preview/<W>x<H>.png (or .bgra)
        if let Ok(entries) = std::fs::read_dir(root.join("preview")) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let Some((w, h)) = parse_preview_filename(name) else {
                    continue;
                };
                let priority = if path.extension().is_some_and(|e| e == "bgra") {
                    1
                } else {
                    0
                };
                consider(path, w, h, priority);
            }
        }

        let (_, _, path, width, height) = best?;
        if path.extension().is_some_and(|e| e == "png") {
            let image = image::open(&path).ok()?;
            return Some(image.into_rgba8());
        }
        let bytes = std::fs::read(&path).ok()?;
        bgra_bytes_to_rgba(&bytes, width, height)
    }

    /// Load the cached 64x64 thumbnail (raw PBGRA8) for a hash, if the
    /// file exists with exactly the expected length. Never creates dirs.
    pub fn cached_thumbnail(&self, hash: &crate::SHA256) -> Option<image::RgbaImage> {
        let path = Cache::thumbnail_path(&self.0, hash);
        let bytes = std::fs::read(&path).ok()?;
        bgra_bytes_to_rgba(&bytes, 64, 64)
    }

    /// Load or generate a preview image at the specified dimensions
    pub fn preview(
        &self,
        info: &crate::models::image_info::ImageInfo,
        preview_width: u32,
        preview_height: u32,
        _thumbnail: Option<image::RgbaImage>,
    ) -> image::RgbaImage {
        // Try to load from cache first
        let preview_path = self
            .0
            .join(info.hash.first())
            .join("preview")
            .join(format!("{}x{}.png", preview_width, preview_height));

        if preview_path.exists()
            && preview_path.is_file()
            && let Ok(image) = image::open(&preview_path)
        {
            return image.into_rgba8();
        }

        // Generate preview from original image
        let original_path = info.file.path();
        if let Ok(image) = image::open(&original_path) {
            let preview = image.resize(
                preview_width,
                preview_height,
                image::imageops::FilterType::Lanczos3,
            );

            // Save to cache for future use
            if let Some(parent) = preview_path.parent() {
                std::fs::create_dir_all(parent).ok();
            }
            let _ = preview.save(&preview_path);

            return preview.into_rgba8();
        }

        // Fallback: return a placeholder
        image::RgbaImage::new(preview_width.max(1), preview_height.max(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FileInfo;
    use crate::models::image_info::ImageInfo;
    use std::fs;
    use std::path::PathBuf;

    #[test]
    fn cache_paths_and_preview_generation_work() {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join("blueberries-scattered-silver-cup-wooden-Depositphotos_595837880_XL.jpg");
        let file = FileInfo::from_path(&fixture).unwrap();
        let bytes = fs::read(&fixture).unwrap();
        let info = ImageInfo::from_file_n_data(file, &bytes).unwrap();
        let temp_dir = tempfile::tempdir().unwrap();
        let cache = Cache(temp_dir.path().join("cache"));

        assert_eq!(
            Cache::thumbnail_path(cache.path(), &info.hash),
            cache
                .path()
                .join(info.hash.first())
                .join("thumb")
                .join(format!("{}.pbgra", info.hash.last()))
        );
        assert!(cache.thumbnail(&info.hash).is_none());

        let preview = cache.preview(&info, 200, 200, None);
        assert!(preview.width() <= 200);
        assert!(preview.height() <= 200);
        assert_eq!(
            cache.preview(&info, 200, 200, None).dimensions(),
            preview.dimensions()
        );
    }

    fn sample_hash() -> crate::SHA256 {
        crate::SHA256::new("ab".to_owned() + &"c".repeat(62)).unwrap()
    }

    fn write_bgra(path: &Path, width: u32, height: u32, bgra: [u8; 4]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut bytes = Vec::new();
        for _ in 0..(width * height) {
            bytes.extend_from_slice(&bgra);
        }
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn cached_preview_loads_pbgra_and_converts_to_rgba() {
        let temp_dir = tempfile::tempdir().unwrap();
        let cache = Cache(temp_dir.path().join("cache"));
        let hash = sample_hash();
        write_bgra(
            &Cache::preview_path(cache.path(), &hash, 4, 3),
            4,
            3,
            [10, 20, 30, 255],
        );

        let image = cache.cached_preview(&hash, 4, 3).expect("preview cacheada");
        assert_eq!(image.dimensions(), (4, 3));
        assert_eq!(image.get_pixel(0, 0).0, [30, 20, 10, 255]);
    }

    #[test]
    fn cached_preview_reuses_within_fifteen_percent_only() {
        let temp_dir = tempfile::tempdir().unwrap();
        let cache = Cache(temp_dir.path().join("cache"));
        let hash = sample_hash();
        write_bgra(
            &Cache::preview_path(cache.path(), &hash, 105, 100),
            105,
            100,
            [1, 2, 3, 255],
        );
        write_bgra(
            &Cache::preview_path(cache.path(), &hash, 120, 100),
            120,
            100,
            [1, 2, 3, 255],
        );

        let reused = cache.cached_preview(&hash, 100, 100).expect("reutilizada");
        assert_eq!(reused.dimensions(), (105, 100));

        let temp_dir = tempfile::tempdir().unwrap();
        let cache = Cache(temp_dir.path().join("cache"));
        write_bgra(
            &Cache::preview_path(cache.path(), &hash, 120, 100),
            120,
            100,
            [1, 2, 3, 255],
        );
        assert!(cache.cached_preview(&hash, 100, 100).is_none());
    }

    #[test]
    fn cached_thumbnail_requires_exactly_64x64_bytes() {
        let temp_dir = tempfile::tempdir().unwrap();
        let cache = Cache(temp_dir.path().join("cache"));
        let hash = sample_hash();

        assert!(cache.cached_thumbnail(&hash).is_none());
        assert!(
            !Cache::thumbnail_path(cache.path(), &hash)
                .parent()
                .unwrap()
                .exists()
        );

        write_bgra(
            &Cache::thumbnail_path(cache.path(), &hash),
            64,
            64,
            [10, 20, 30, 255],
        );
        let thumb = cache.cached_thumbnail(&hash).expect("miniatura");
        assert_eq!(thumb.dimensions(), (64, 64));
        assert_eq!(thumb.get_pixel(0, 0).0, [30, 20, 10, 255]);
    }
}

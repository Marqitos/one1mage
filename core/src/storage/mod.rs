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

/// A thumbnail obtained from Windows: raw PBGRA pixels (straight from
/// `GetDIBits` at 32bpp) with its real dimensions.
#[derive(Debug, Clone)]
pub struct WindowsThumbnail {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

impl WindowsThumbnail {
    pub fn to_rgba_image(&self) -> Option<image::RgbaImage> {
        bgra_bytes_to_rgba(&self.bgra, self.width, self.height)
    }
}

/// Ask Windows for its cached thumbnail of `path` at the requested
/// square size (64 for gallery boxes, 1024 for a transient first paint)
/// without asking it to generate one
/// (`SIIGBF_THUMBNAILONLY | SIIGBF_INCACHEONLY`).
/// Returns `None` quickly when Windows has no cached thumbnail.
pub fn request_windows_thumbnail(path: &Path, requested_size: u32) -> Option<WindowsThumbnail> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
        DeleteObject, GetDIBits, GetObjectW,
    };
    use windows::Win32::UI::Shell::{
        IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_INCACHEONLY,
        SIIGBF_THUMBNAILONLY,
    };

    let _apartment = crate::shell::com::ComApartment::new().ok()?;
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);
    let factory: IShellItemImageFactory =
        unsafe { SHCreateItemFromParsingName(windows::core::PCWSTR(wide.as_ptr()), None) }.ok()?;
    let bitmap = unsafe {
        factory.GetImage(
            SIZE {
                cx: requested_size as i32,
                cy: requested_size as i32,
            },
            SIIGBF_THUMBNAILONLY | SIIGBF_INCACHEONLY,
        )
    }
    .ok()?;

    let mut bmp = BITMAP::default();
    let got = unsafe {
        GetObjectW(
            bitmap,
            size_of::<BITMAP>() as i32,
            Some((&mut bmp as *mut BITMAP).cast()),
        )
    };
    if got == 0 || bmp.bmWidth <= 0 || bmp.bmHeight == 0 || bmp.bmBitsPixel != 32 {
        unsafe {
            let _ = DeleteObject(bitmap);
        }
        return None;
    }
    let width = bmp.bmWidth as u32;
    let height = bmp.bmHeight.unsigned_abs();

    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = width as i32;
    info.bmiHeader.biHeight = -(height as i32);
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB.0;

    let dc = unsafe { CreateCompatibleDC(windows::Win32::Graphics::Gdi::HDC::default()) };
    let mut buffer = vec![0u8; (width as usize) * (height as usize) * 4];
    let lines = unsafe {
        GetDIBits(
            dc,
            bitmap,
            0,
            height,
            Some(buffer.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        )
    };
    unsafe {
        let _ = DeleteDC(dc);
        let _ = DeleteObject(bitmap);
    }
    if lines == 0 {
        return None;
    }
    Some(WindowsThumbnail {
        width,
        height,
        bgra: buffer,
    })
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

    /// Find a cached preview for `hash` reusable at the requested
    /// bounding box: the smallest (by area) whose dimensions cover the
    /// fit-to-box destination size for its own aspect and exceed that
    /// destination area by at most 15 % (spec 001 RF-33). Supports the
    /// raw PBGRA8 layout and legacy PNG previews.
    pub fn find_cached_preview(
        &self,
        hash: &crate::SHA256,
        request_width: u32,
        request_height: u32,
    ) -> Option<(PathBuf, u32, u32)> {
        if request_width == 0 || request_height == 0 {
            return None;
        }
        let root = Cache::preview_root(&self.0, hash);

        // Candidates: (area, priority, path, width, height). Priority
        // breaks area ties: current .bgra layout > legacy preview/*.bgra
        // > legacy preview/*.png.
        let mut best: Option<(u64, u8, PathBuf, u32, u32)> = None;
        let mut consider = |path: PathBuf, w: u32, h: u32, priority: u8| {
            if w == 0 || h == 0 {
                return;
            }
            // Destination size of this candidate fitted into the
            // requested box, preserving its aspect.
            let scale = (f64::from(request_width) / f64::from(w))
                .min(f64::from(request_height) / f64::from(h));
            let dest_w = ((f64::from(w) * scale).round() as u32).max(1);
            let dest_h = ((f64::from(h) * scale).round() as u32).max(1);
            if w < dest_w || h < dest_h {
                return;
            }
            let area = u64::from(w) * u64::from(h);
            let dest_area = u64::from(dest_w) * u64::from(dest_h);
            if area * 100 > dest_area * 115 {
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
        Some((path, width, height))
    }

    /// Load the reusable cached preview for `hash`, if any (see
    /// `find_cached_preview` for the reuse rule).
    pub fn cached_preview(
        &self,
        hash: &crate::SHA256,
        request_width: u32,
        request_height: u32,
    ) -> Option<image::RgbaImage> {
        let (path, width, height) =
            self.find_cached_preview(hash, request_width, request_height)?;
        if path.extension().is_some_and(|e| e == "png") {
            let image = image::open(&path).ok()?;
            return Some(image.into_rgba8());
        }
        let bytes = std::fs::read(&path).ok()?;
        bgra_bytes_to_rgba(&bytes, width, height)
    }

    /// Whether a usable cached preview exists for `hash` (a candidate
    /// file is present and decodable). Used to skip regeneration.
    pub fn has_usable_cached_preview(
        &self,
        hash: &crate::SHA256,
        request_width: u32,
        request_height: u32,
    ) -> bool {
        self.cached_preview(hash, request_width, request_height)
            .is_some()
    }

    /// Una raíz vacía es la caché inaccesible de `NullStoragePaths`:
    /// escribir ahí crearía rutas relativas (`<shard>/…`) bajo el
    /// directorio de trabajo del proceso.
    fn ensure_available(&self) -> std::io::Result<()> {
        if self.0.as_os_str().is_empty() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "la ruta de la caché no está disponible",
            ));
        }
        Ok(())
    }

    /// Save a preview as raw PBGRA8 at
    /// `<shard>/<actual W>x<H>/<hash rest>.bgra` (atomically via a
    /// temporary file in the same directory).
    pub fn save_preview(
        &self,
        hash: &crate::SHA256,
        image: &image::RgbaImage,
    ) -> std::io::Result<()> {
        self.ensure_available()?;
        let path = Cache::preview_path(&self.0, hash, image.width(), image.height());
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut bgra = Vec::with_capacity(image.as_raw().len());
        for pixel in image.pixels() {
            bgra.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
        }
        let tmp = path.with_extension("bgra.tmp");
        std::fs::write(&tmp, &bgra)?;
        std::fs::rename(&tmp, &path)
    }

    /// Save a 64x64 thumbnail as raw PBGRA8. The caller must have
    /// verified the dimensions; anything else is not cached (RF-35).
    pub fn save_thumbnail(
        &self,
        hash: &crate::SHA256,
        thumbnail: &WindowsThumbnail,
    ) -> std::io::Result<()> {
        self.ensure_available()?;
        if thumbnail.width != 64 || thumbnail.height != 64 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "la miniatura debe medir exactamente 64x64 para guardarse",
            ));
        }
        let path = Cache::thumbnail_path(&self.0, hash);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("pbgra.tmp");
        std::fs::write(&tmp, &thumbnail.bgra)?;
        std::fs::rename(&tmp, &path)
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
        assert_eq!(preview.dimensions(), (200, 132));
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

    #[test]
    fn save_thumbnail_only_accepts_exactly_64x64() {
        let temp_dir = tempfile::tempdir().unwrap();
        let cache = Cache(temp_dir.path().join("cache"));
        let hash = sample_hash();

        let smaller = WindowsThumbnail {
            width: 32,
            height: 32,
            bgra: vec![0; 32 * 32 * 4],
        };
        assert!(cache.save_thumbnail(&hash, &smaller).is_err());
        assert!(cache.cached_thumbnail(&hash).is_none());

        let exact = WindowsThumbnail {
            width: 64,
            height: 64,
            bgra: vec![7; 64 * 64 * 4],
        };
        cache.save_thumbnail(&hash, &exact).unwrap();
        assert!(cache.cached_thumbnail(&hash).is_some());
    }

    #[test]
    fn save_preview_writes_pbgra_loadable_by_cached_preview() {
        let temp_dir = tempfile::tempdir().unwrap();
        let cache = Cache(temp_dir.path().join("cache"));
        let hash = sample_hash();
        let image = image::RgbaImage::from_pixel(8, 6, image::Rgba([30, 20, 10, 255]));

        cache.save_preview(&hash, &image).unwrap();

        let loaded = cache.cached_preview(&hash, 8, 6).expect("preview guardada");
        assert_eq!(loaded.dimensions(), (8, 6));
        assert_eq!(loaded.get_pixel(0, 0).0, [30, 20, 10, 255]);
    }

    #[test]
    fn save_with_empty_cache_root_fails_instead_of_writing_relative_paths() {
        // La caché de NullStoragePaths tiene raíz vacía: guardar debe
        // fallar sin escribir nada relativo al directorio de trabajo.
        let cache = Cache(std::path::PathBuf::new());
        let hash = sample_hash();
        let image = image::RgbaImage::from_pixel(8, 6, image::Rgba([30, 20, 10, 255]));
        let thumbnail = WindowsThumbnail {
            width: 64,
            height: 64,
            bgra: vec![7; 64 * 64 * 4],
        };

        assert!(cache.save_preview(&hash, &image).is_err());
        assert!(cache.save_thumbnail(&hash, &thumbnail).is_err());
    }
}

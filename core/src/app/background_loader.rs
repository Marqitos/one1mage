//! Background image loading service

use image::RgbaImage;
use log::{debug, info, warn};
use std::ffi::c_void;
use std::fs::File;
use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, LazyLock, Mutex, mpsc};
use std::time::Instant;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::app::AppService;
use crate::app::app_config::AppConfig;
use crate::files::FileInfo;
use crate::hash::SHA256;
use crate::models::image_info::ImageInfo;
use crate::wic::{decode_full, decode_scaled, fit_dimensions};
use crate::window::win32::WM_IMAGE_LOADED;

const PREFIX_LEN: usize = 64 * 1024;

/// Limitador de concurrencia para precargas (vecinas completas, previews y
/// galería). La carga de la imagen destino (`begin_load`) no pasa por aquí:
/// es prioritaria.
struct ConcurrencyLimiter {
    active: Mutex<usize>,
    freed: Condvar,
    max: usize,
}

struct ConcurrencyPermit<'a>(&'a ConcurrencyLimiter);

impl ConcurrencyLimiter {
    fn acquire(&self) -> ConcurrencyPermit<'_> {
        let mut active = self.active.lock().unwrap();
        while *active >= self.max {
            active = self.freed.wait(active).unwrap();
        }
        *active += 1;
        ConcurrencyPermit(self)
    }
}

impl Drop for ConcurrencyPermit<'_> {
    fn drop(&mut self) {
        let mut active = self.0.active.lock().unwrap();
        *active -= 1;
        self.0.freed.notify_one();
    }
}

static PRELOAD_LIMITER: LazyLock<ConcurrencyLimiter> = LazyLock::new(|| ConcurrencyLimiter {
    active: Mutex::new(0),
    freed: Condvar::new(),
    max: 4,
});

#[derive(Debug)]
pub enum LoadMessage {
    /// Preview escalada de la imagen de `PathBuf`. La ventana solo la
    /// pinta en el centro si es la imagen actual; si es de una vecina
    /// precargada, la guarda en su caché de previews sin pintarla.
    Scaled(RgbaImage, PathBuf),
    /// Imagen completa decodificada de la imagen de `PathBuf`.
    Complete(RgbaImage, PathBuf),
    GalleryThumb(RgbaImage, PathBuf),
    /// La imagen actual cambió (navegación): la ventana debe destacar su
    /// miniatura en la galería (T15b, RF-51).
    GalleryCurrent(PathBuf),
    /// La imagen de `PathBuf` no pudo cargarse/decodificarse.
    InvalidFormat(PathBuf),
}

fn read_file_prefix(file_info: &FileInfo) -> io::Result<(File, Vec<u8>, usize)> {
    let mut file = File::open(file_info.path())?;
    let mut prefix = [0; PREFIX_LEN];
    let mut prefix_len = 0;

    while prefix_len < prefix.len() {
        let bytes_read = file.read(&mut prefix[prefix_len..])?;
        if bytes_read == 0 {
            break;
        }
        prefix_len += bytes_read;
    }

    Ok((file, prefix[..prefix_len].to_vec(), prefix_len))
}

pub(crate) fn send_message(
    sender: &mpsc::Sender<LoadMessage>,
    hwnd: HWND,
    message: LoadMessage,
) -> bool {
    if sender.send(message).is_err() {
        return false;
    }
    // SAFETY: The HWND value is a valid window handle for the lifetime of the UI message loop.
    unsafe {
        let _ = PostMessageW(hwnd, WM_IMAGE_LOADED, WPARAM(0), LPARAM(0));
    }
    true
}

/// Escala una imagen (p. ej. la miniatura de Windows) para que encaje
/// en la caja de preview, conservando el aspecto.
fn scaled_to_preview(image: RgbaImage, max_width: u32, max_height: u32) -> RgbaImage {
    let (width, height) = fit_dimensions(image.width(), image.height(), max_width, max_height);
    if (width, height) == image.dimensions() {
        image
    } else {
        image::imageops::resize(&image, width, height, image::imageops::FilterType::Lanczos3)
    }
}

fn invalid_format(sender: &mpsc::Sender<LoadMessage>, hwnd: HWND, path: PathBuf) {
    send_message(sender, hwnd, LoadMessage::InvalidFormat(path));
}

/// Service for loading images in background thread
pub struct BackgroundImageLoader {
    config: AppConfig,
    //service: AppService,
}

#[derive(Clone, Copy)]
enum LoadMode {
    Current,
    NeighborComplete,
    OriginalOnly,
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
        hwnd: HWND,
        sender: mpsc::Sender<LoadMessage>,
    ) {
        self.begin_load_with_preload_limit(
            file_info,
            preview_width,
            preview_height,
            hwnd,
            sender,
            LoadMode::Current,
        );
    }

    pub fn begin_load_original(
        &self,
        file_info: &FileInfo,
        preview_width: u32,
        preview_height: u32,
        hwnd: HWND,
        sender: mpsc::Sender<LoadMessage>,
    ) {
        self.begin_load_with_preload_limit(
            file_info,
            preview_width,
            preview_height,
            hwnd,
            sender,
            LoadMode::OriginalOnly,
        );
    }

    /// Load a neighboring image in full while sharing the background preload limit.
    pub fn begin_load_neighbor_complete(
        &self,
        file_info: &FileInfo,
        preview_width: u32,
        preview_height: u32,
        hwnd: HWND,
        sender: mpsc::Sender<LoadMessage>,
    ) {
        self.begin_load_with_preload_limit(
            file_info,
            preview_width,
            preview_height,
            hwnd,
            sender,
            LoadMode::NeighborComplete,
        );
    }

    fn begin_load_with_preload_limit(
        &self,
        file_info: &FileInfo,
        preview_width: u32,
        preview_height: u32,
        hwnd: HWND,
        sender: mpsc::Sender<LoadMessage>,
        mode: LoadMode,
    ) {
        let file_info = file_info.clone();
        let mut service = AppService::new(&self.config);
        let hwnd_value = hwnd.0 as isize;

        std::thread::spawn(move || {
            let _preload_permit = if matches!(mode, LoadMode::NeighborComplete) {
                Some(PRELOAD_LIMITER.acquire())
            } else {
                None
            };
            // SAFETY: hwnd_value originated from a valid HWND and is reconstructed only for
            // posting the load-message notification to the owning UI thread.
            let hwnd = HWND(hwnd_value as *mut c_void);
            let load_start = Instant::now();
            let path_display = file_info.path().to_string_lossy().to_string();

            info!("Carga iniciada: '{}'", path_display);

            let read_start = Instant::now();
            let (mut file, prefix, prefix_len) = match read_file_prefix(&file_info) {
                Ok(result) => result,
                Err(error) => {
                    warn!("no se pudo leer '{}': {error}", path_display);
                    invalid_format(&sender, hwnd, file_info.path());
                    return;
                }
            };
            info!(
                "Lectura de prefijo ({} bytes) completada en {:?}",
                prefix_len,
                read_start.elapsed()
            );

            let hash64k_start = Instant::now();
            let hash64k = SHA256::from_slice(&prefix[..prefix_len]);
            info!("Hash 64K calculado en {:?}", hash64k_start.elapsed());

            let candidate = if matches!(mode, LoadMode::OriginalOnly) {
                None
            } else {
                service.database().get_by_partial(&file_info, &hash64k)
            };
            let mut sent_first_paint = matches!(mode, LoadMode::OriginalOnly);
            if let Some(candidate) = &candidate {
                debug!(
                    "Candidato probable encontrado para '{}': {}",
                    path_display, candidate.hash
                );

                // First paint from cache while the original is decoded
                // and the full hash is verified (spec 001 RF-26/RF-30).
                let cache = service.storage().cache();
                let (cached_width, cached_height) = fit_dimensions(
                    candidate.width,
                    candidate.height,
                    preview_width,
                    preview_height,
                );
                let cached = cache.cached_preview(&candidate.hash, cached_width, cached_height);
                if let Some(image) = cached {
                    debug!(
                        "Preview cacheada enviada como primer pintado para '{}'",
                        path_display
                    );
                    if !send_message(&sender, hwnd, LoadMessage::Scaled(image, file_info.path())) {
                        return;
                    }
                    sent_first_paint = true;
                }
            }

            if !sent_first_paint {
                // Transient Windows preview as first paint while the
                // original is decoded (spec 001 RF-30), requested at
                // 1024px (the shell returns whatever it has cached). The
                // 64x64 thumbnail is for gallery boxes (spec 002), not
                // for the main view. Cache-only, so this fails fast.
                if let Some(thumb) =
                    crate::storage::request_windows_thumbnail(&file_info.path(), 1024)
                    && let Some(image) = thumb.to_rgba_image()
                {
                    let image = scaled_to_preview(image, preview_width, preview_height);
                    if !send_message(&sender, hwnd, LoadMessage::Scaled(image, file_info.path())) {
                        return;
                    }
                    sent_first_paint = true;
                }
            }

            let read_full_start = Instant::now();
            let mut bytes = prefix;
            if let Err(error) = file.read_to_end(&mut bytes) {
                warn!("no se pudo leer '{}': {error}", path_display);
                invalid_format(&sender, hwnd, file_info.path());
                return;
            }
            info!(
                "Lectura completa completada en {:?}",
                read_full_start.elapsed()
            );

            let bytes = Arc::<[u8]>::from(bytes);
            let hash_bytes = Arc::clone(&bytes);
            let hash_full_start = Instant::now();
            let hash_thread = std::thread::spawn(move || SHA256::from_slice(hash_bytes.as_ref()));

            // La escalada decodificada del original solo hace falta como
            // primer pintado si no llegó ninguna preview (disco/Windows ya
            // en pantalla): la completa va después tal cual, sin escalar,
            // y el renderer la ajusta al rect del zoom al dibujar.
            if !sent_first_paint {
                let decode_scaled_start = Instant::now();
                let scaled = match decode_scaled(&bytes, preview_width, preview_height) {
                    Ok(image) => image,
                    Err(error) => {
                        warn!(
                            "no se pudo decodificar la vista previa de '{}': {error}",
                            path_display
                        );
                        let _ = hash_thread.join();
                        invalid_format(&sender, hwnd, file_info.path());
                        return;
                    }
                };
                info!(
                    "Vista previa escalada decodificada en {:?}",
                    decode_scaled_start.elapsed()
                );
                if !send_message(&sender, hwnd, LoadMessage::Scaled(scaled, file_info.path())) {
                    let _ = hash_thread.join();
                    return;
                }
            }

            let decode_full_start = Instant::now();
            let (complete, width, height) = match decode_full(&bytes) {
                Ok(decoded) => decoded,
                Err(error) => {
                    warn!("no se pudo decodificar '{}': {error}", path_display);
                    let _ = hash_thread.join();
                    invalid_format(&sender, hwnd, file_info.path());
                    return;
                }
            };
            info!(
                "Imagen completa decodificada en {:?}",
                decode_full_start.elapsed()
            );
            let full_hash = match hash_thread.join() {
                Ok(hash) => hash,
                Err(_) => {
                    invalid_format(&sender, hwnd, file_info.path());
                    return;
                }
            };
            info!("Hash completo calculado en {:?}", hash_full_start.elapsed());

            let image_info = ImageInfo {
                file: file_info.clone(),
                hash: full_hash.clone(),
                hash64k: Some(hash64k),
                width,
                height,
                mime_type: file_info.expected_mime_type().to_string(),
            };
            let mut database = service.database().clone_box();
            if let Err(error) = database.store_image_file(&image_info) {
                warn!(
                    "no se pudo guardar la asociación de '{}': {error}",
                    path_display
                );
            }

            let complete_for_preview = complete.clone();
            send_message(
                &sender,
                hwnd,
                LoadMessage::Complete(complete, file_info.path()),
            );

            // Generation after verification (spec 001 RF-27/RF-29): the
            // complete image is already visible, so this never delays it.
            let cache = service.storage().cache();
            let (preview_width, preview_height) = fit_dimensions(
                complete_for_preview.width(),
                complete_for_preview.height(),
                preview_width,
                preview_height,
            );
            let save_preview_start = Instant::now();
            if !cache.has_usable_cached_preview(&full_hash, preview_width, preview_height) {
                let preview = image::imageops::resize(
                    &complete_for_preview,
                    preview_width,
                    preview_height,
                    image::imageops::FilterType::Lanczos3,
                );
                if let Err(error) = cache.save_preview(&full_hash, &preview) {
                    warn!(
                        "no se pudo guardar la vista previa de '{}': {error}",
                        path_display
                    );
                }
            }
            info!("Preview guardada en {:?}", save_preview_start.elapsed());

            // Gallery thumbnail (64x64), requested fresh for saving:
            // the transient Windows preview above is never cached.
            let save_thumb_start = Instant::now();
            let thumbnail_to_save =
                crate::storage::request_windows_thumbnail(&file_info.path(), 64);
            if let Some(thumb) = thumbnail_to_save
                && thumb.width == 64
                && thumb.height == 64
                && let Err(error) = cache.save_thumbnail(&full_hash, &thumb)
            {
                warn!(
                    "no se pudo guardar la miniatura de '{}': {error}",
                    path_display
                );
            }
            info!("Miniatura guardada en {:?}", save_thumb_start.elapsed());

            info!(
                "Carga completada para '{}' en {:?}",
                path_display,
                load_start.elapsed()
            );
        });
    }

    /// Carga solo la vista previa escalada de un vecino (siguiente/anterior)
    /// en segundo plano, sin enviar la imagen completa.
    ///
    /// Se usa para precargar vecinas de navegación (RF-34). Si existe una
    /// preview cacheada válida se envía como primer mensaje; si no, se
    /// decodifica una versión escalada. Nunca se envía `LoadMessage::Complete`.
    #[allow(dead_code)]
    pub fn begin_load_neighbor(
        &self,
        file_info: &FileInfo,
        preview_width: u32,
        preview_height: u32,
        hwnd: HWND,
        sender: mpsc::Sender<LoadMessage>,
    ) {
        let file_info = file_info.clone();
        let mut service = AppService::new(&self.config);
        let hwnd_value = hwnd.0 as isize;

        std::thread::spawn(move || {
            // SAFETY: hwnd_value originated from a valid HWND and is reconstructed only for
            // posting the load-message notification to the owning UI thread.
            let hwnd = HWND(hwnd_value as *mut c_void);
            let path_display = file_info.path().to_string_lossy().to_string();

            let _permit = PRELOAD_LIMITER.acquire();
            info!("Precarga de vecino iniciada: '{}'", path_display);

            let read_start = Instant::now();
            let (mut file, prefix, prefix_len) = match read_file_prefix(&file_info) {
                Ok(result) => result,
                Err(error) => {
                    warn!("no se pudo leer vecino '{}': {error}", path_display);
                    return;
                }
            };
            info!(
                "Lectura de prefijo vecino ({} bytes) completada en {:?}",
                prefix_len,
                read_start.elapsed()
            );

            let hash64k_start = Instant::now();
            let hash64k = SHA256::from_slice(&prefix[..prefix_len]);
            info!("Hash 64K vecino calculado en {:?}", hash64k_start.elapsed());

            let candidate = service.database().get_by_partial(&file_info, &hash64k);
            if let Some(candidate) = &candidate {
                debug!(
                    "Candidato probable encontrado para vecino '{}': {}",
                    path_display, candidate.hash
                );

                // Preview cacheada como primer pintado del vecino
                let cache = service.storage().cache();
                let (cached_width, cached_height) = fit_dimensions(
                    candidate.width,
                    candidate.height,
                    preview_width,
                    preview_height,
                );
                let cached = cache.cached_preview(&candidate.hash, cached_width, cached_height);
                if let Some(image) = cached {
                    debug!(
                        "Preview cacheada enviada como precarga de vecino para '{}'",
                        path_display
                    );
                    let _ =
                        send_message(&sender, hwnd, LoadMessage::Scaled(image, file_info.path()));
                    return;
                }
            }

            // Miniatura transitoria de Windows como primer pintado del vecino
            if let Some(thumb) = crate::storage::request_windows_thumbnail(&file_info.path(), 1024)
                && let Some(image) = thumb.to_rgba_image()
            {
                let image = scaled_to_preview(image, preview_width, preview_height);
                let _ = send_message(&sender, hwnd, LoadMessage::Scaled(image, file_info.path()));
                return;
            }

            // Decodificación escalada del vecino sin caché previa
            let read_full_start = Instant::now();
            let mut bytes = prefix;
            if let Err(error) = file.read_to_end(&mut bytes) {
                warn!("no se pudo leer vecino '{}': {error}", path_display);
                return;
            }
            info!(
                "Lectura completa vecino completada en {:?}",
                read_full_start.elapsed()
            );

            let bytes = Arc::<[u8]>::from(bytes);
            let decode_scaled_start = Instant::now();
            let scaled = match decode_scaled(&bytes, preview_width, preview_height) {
                Ok(image) => image,
                Err(error) => {
                    warn!(
                        "no se pudo decodificar la vista previa del vecino '{}': {error}",
                        path_display
                    );
                    return;
                }
            };
            info!(
                "Vista previa escalada del vecino decodificada en {:?}",
                decode_scaled_start.elapsed()
            );
            let _ = send_message(&sender, hwnd, LoadMessage::Scaled(scaled, file_info.path()));

            info!("Precarga de vecino completada para '{}'", path_display);
        });
    }

    /// Carga una miniatura de galería en segundo plano, sin enviar la
    /// imagen completa. Se pide siempre a 64x64: el renderer dibuja las
    /// vecinas a 40 DIP, pero cualquiera puede pasar a destacarse a 64 DIP.
    ///
    /// Se usa para la tira de galería inferior (spec 002 T15). Si existe una
    /// miniatura cacheada válida se envía directamente; si no, se decodifica
    /// una versión escalada al tamaño solicitado. Nunca se envía
    /// `LoadMessage::Complete`.
    pub fn begin_load_gallery_thumb(
        &self,
        file_info: &FileInfo,
        thumb_width: u32,
        thumb_height: u32,
        hwnd: HWND,
        sender: mpsc::Sender<LoadMessage>,
    ) {
        let file_info = file_info.clone();
        let mut service = AppService::new(&self.config);
        let hwnd_value = hwnd.0 as isize;

        std::thread::spawn(move || {
            // SAFETY: hwnd_value originated from a valid HWND and is reconstructed only for
            // posting the load-message notification to the owning UI thread.
            let hwnd = HWND(hwnd_value as *mut c_void);
            let path_display = file_info.path().to_string_lossy().to_string();

            let _permit = PRELOAD_LIMITER.acquire();
            info!("Carga de miniatura de galería iniciada: '{}'", path_display);

            let read_start = Instant::now();
            let (mut file, prefix, prefix_len) = match read_file_prefix(&file_info) {
                Ok(result) => result,
                Err(error) => {
                    warn!("no se pudo leer miniatura de '{}': {error}", path_display);
                    return;
                }
            };
            info!(
                "Lectura de prefijo de miniatura ({} bytes) completada en {:?}",
                prefix_len,
                read_start.elapsed()
            );

            let hash64k_start = Instant::now();
            let hash64k = SHA256::from_slice(&prefix[..prefix_len]);
            info!(
                "Hash 64K de miniatura calculado en {:?}",
                hash64k_start.elapsed()
            );

            let candidate = service.database().get_by_partial(&file_info, &hash64k);
            if let Some(candidate) = &candidate {
                debug!(
                    "Candidato probable encontrado para miniatura de '{}': {}",
                    path_display, candidate.hash
                );

                // Miniatura cacheada como primer resultado
                let cache = service.storage().cache();
                let cached = cache.cached_thumbnail(&candidate.hash);
                if let Some(image) = cached {
                    debug!(
                        "Miniatura cacheada enviada como precarga de galería para '{}'",
                        path_display
                    );
                    let _ = send_message(
                        &sender,
                        hwnd,
                        LoadMessage::GalleryThumb(image, file_info.path()),
                    );
                    return;
                }
            }

            // Decodificación escalada de la miniatura sin caché previa
            let read_full_start = Instant::now();
            let mut bytes = prefix;
            if let Err(error) = file.read_to_end(&mut bytes) {
                warn!("no se pudo leer miniatura de '{}': {error}", path_display);
                return;
            }
            info!(
                "Lectura completa de miniatura completada en {:?}",
                read_full_start.elapsed()
            );

            let bytes = Arc::<[u8]>::from(bytes);
            let decode_scaled_start = Instant::now();
            let scaled = match decode_scaled(&bytes, thumb_width, thumb_height) {
                Ok(image) => image,
                Err(error) => {
                    warn!(
                        "no se pudo decodificar la miniatura de '{}': {error}",
                        path_display
                    );
                    return;
                }
            };
            info!(
                "Miniatura escalada decodificada en {:?}",
                decode_scaled_start.elapsed()
            );
            let _ = send_message(
                &sender,
                hwnd,
                LoadMessage::GalleryThumb(scaled, file_info.path()),
            );

            info!("Miniatura de galería completada para '{}'", path_display);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::app_config::AppConfig;
    use log::LevelFilter;
    use std::env;
    use std::path::{Path, PathBuf};
    use std::time::Duration;
    use tempfile::tempdir;

    #[test]
    fn read_prefix_leaves_the_remaining_file_bytes_unread() {
        let temp_dir = tempfile::tempdir().unwrap();
        let fixture = temp_dir.path().join("prefix.jpg");
        let mut bytes = vec![0x5a; PREFIX_LEN + 10];
        bytes[PREFIX_LEN..].copy_from_slice(b"remaining!");
        std::fs::write(&fixture, &bytes).unwrap();
        let file_info = FileInfo::from_path(&fixture).unwrap();

        let (mut file, prefix, prefix_len) = read_file_prefix(&file_info).unwrap();
        let mut remaining = Vec::new();
        file.read_to_end(&mut remaining).unwrap();

        assert_eq!(prefix_len, PREFIX_LEN);
        assert_eq!(prefix.len(), PREFIX_LEN);
        assert_eq!(remaining, b"remaining!");
    }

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

        loader.begin_load(&file_info, 200, 200, HWND::default(), sender);

        let message = receiver.recv_timeout(Duration::from_secs(30)).unwrap();
        let scaled = match message {
            LoadMessage::Scaled(image, _) => image,
            LoadMessage::Complete(..)
            | LoadMessage::GalleryThumb(_, _)
            | LoadMessage::GalleryCurrent(_)
            | LoadMessage::InvalidFormat(_) => {
                panic!("se esperaba la vista previa escalada")
            }
        };
        assert!(scaled.width() <= 200);
        assert!(scaled.height() <= 200);

        // A transient Windows thumbnail may arrive as an extra Scaled
        // message before the decoded scaled image; drain until Complete.
        loop {
            let message = receiver.recv_timeout(Duration::from_secs(30)).unwrap();
            match message {
                LoadMessage::Complete(image, _) => {
                    assert!(image.width() > 0);
                    assert!(image.height() > 0);
                    break;
                }
                LoadMessage::Scaled(..)
                | LoadMessage::GalleryThumb(_, _)
                | LoadMessage::GalleryCurrent(_) => continue,
                LoadMessage::InvalidFormat(_) => panic!("se esperaba la imagen completa"),
            }
        }
    }

    #[test]
    fn begin_load_sends_invalid_format_for_corrupt_image() {
        let temp_dir = tempfile::tempdir().unwrap();
        let fixture = temp_dir.path().join("corrupt.jpg");
        std::fs::write(&fixture, b"not an image").unwrap();
        let file_info = FileInfo::from_path(&fixture).unwrap();
        let config = AppConfig::with_custom_storage(
            false,
            "en".to_string(),
            LevelFilter::Off,
            temp_dir.path().to_path_buf(),
        );
        let loader = BackgroundImageLoader::new(&config);
        let (sender, receiver) = mpsc::channel();

        loader.begin_load(&file_info, 200, 200, HWND::default(), sender);

        let message = receiver.recv_timeout(Duration::from_secs(30)).unwrap();
        assert!(matches!(message, LoadMessage::InvalidFormat(_)));
    }

    fn fixture_info() -> (PathBuf, ImageInfo) {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join("blueberries-scattered-silver-cup-wooden-Depositphotos_595837880_XL.jpg");
        let file_info = FileInfo::from_path(&fixture).unwrap();
        let bytes = std::fs::read(&fixture).unwrap();
        let info = ImageInfo::from_file_n_data(file_info, &bytes).unwrap();
        (fixture, info)
    }

    fn persistent_config(root: &std::path::Path) -> AppConfig {
        AppConfig::with_custom_storage(true, "en".to_string(), LevelFilter::Off, root.to_path_buf())
    }

    fn store_candidate(config: &AppConfig, candidate: &ImageInfo) {
        let mut database = AppService::new(config).database().clone_box();
        database.store_image_file(candidate).unwrap();
    }

    /// Borra al terminar el test (también si entra en pánico) los restos
    /// que una caché con raíz vacía escribiría bajo el directorio de
    /// trabajo (`<shard>/<W>x<H>/<hash>.bgra`, `<shard>/thumb/<hash>.pbgra`),
    /// incluidos los directorios si quedan vacíos.
    struct StrayCacheCleanup {
        preview: PathBuf,
        thumbnail: PathBuf,
    }

    impl StrayCacheCleanup {
        fn new(hash: &SHA256) -> Self {
            Self {
                preview: crate::storage::Cache::preview_path(Path::new(""), hash, 200, 132),
                thumbnail: crate::storage::Cache::thumbnail_path(Path::new(""), hash),
            }
        }

        fn cleanup(&self) {
            for path in [&self.preview, &self.thumbnail] {
                let _ = std::fs::remove_file(path);
                if let Some(parent) = path.parent()
                    && let Ok(()) = std::fs::remove_dir(parent)
                    && let Some(grandparent) = parent.parent()
                {
                    let _ = std::fs::remove_dir(grandparent);
                }
            }
        }
    }

    impl Drop for StrayCacheCleanup {
        fn drop(&mut self) {
            self.cleanup();
        }
    }

    fn write_cached_preview(config: &AppConfig, hash: &SHA256, width: u32, height: u32) {
        let cache_path = AppService::new(config).storage().cache().path().clone();
        let path = crate::storage::Cache::preview_path(&cache_path, hash, width, height);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut bytes = Vec::new();
        for _ in 0..(width * height) {
            bytes.extend_from_slice(&[10, 20, 30, 255]);
        }
        std::fs::write(&path, bytes).unwrap();
    }

    #[test]
    fn cached_preview_is_the_first_paint_for_a_probable_candidate() {
        let (_fixture, info) = fixture_info();
        let temp_dir = tempfile::tempdir().unwrap();
        let config = persistent_config(temp_dir.path());
        store_candidate(&config, &info);
        write_cached_preview(&config, &info.hash, 200, 132);

        let file_info = info.file.clone();
        let loader = BackgroundImageLoader::new(&config);
        let (sender, receiver) = mpsc::channel();
        loader.begin_load(&file_info, 200, 200, HWND::default(), sender);

        let first = receiver.recv_timeout(Duration::from_secs(30)).unwrap();
        match first {
            LoadMessage::Scaled(image, _) => {
                assert_eq!(image.dimensions(), (200, 132));
                assert_eq!(image.get_pixel(0, 0).0, [30, 20, 10, 255]);
            }
            _ => panic!("se esperaba la preview cacheada como primer pintado"),
        }

        let mut saw_complete = false;
        while let Ok(message) = receiver.recv_timeout(Duration::from_secs(30)) {
            if matches!(message, LoadMessage::Complete(..)) {
                saw_complete = true;
                break;
            }
        }
        assert!(saw_complete);
    }

    #[test]
    fn hash_mismatch_replaces_the_cached_preview_with_the_decoded_image() {
        let (_fixture, info) = fixture_info();
        let temp_dir = tempfile::tempdir().unwrap();
        let config = persistent_config(temp_dir.path());

        let wrong_hash = SHA256::new("e".repeat(64)).unwrap();
        let mut candidate = info.clone();
        candidate.hash = wrong_hash.clone();
        store_candidate(&config, &candidate);
        write_cached_preview(&config, &wrong_hash, 200, 132);

        let file_info = info.file.clone();
        let loader = BackgroundImageLoader::new(&config);
        let (sender, receiver) = mpsc::channel();
        loader.begin_load(&file_info, 200, 200, HWND::default(), sender);

        let first = receiver.recv_timeout(Duration::from_secs(30)).unwrap();
        match &first {
            LoadMessage::Scaled(image, _) => assert_eq!(image.dimensions(), (200, 132)),
            _ => panic!("se esperaba la preview cacheada del candidato"),
        }

        let second = receiver.recv_timeout(Duration::from_secs(30)).unwrap();
        match second {
            LoadMessage::Scaled(image, _) => {
                assert_ne!(image.dimensions(), (200, 200));
            }
            _ => panic!("se esperaba la imagen escalada real tras el mismatch"),
        }

        let third = receiver.recv_timeout(Duration::from_secs(30)).unwrap();
        assert!(matches!(third, LoadMessage::Complete(..)));
    }

    #[test]
    fn stretched_cached_preview_is_not_reused() {
        let (_fixture, info) = fixture_info();
        let temp_dir = tempfile::tempdir().unwrap();
        let config = persistent_config(temp_dir.path());
        store_candidate(&config, &info);
        write_cached_preview(&config, &info.hash, 200, 200);

        let loader = BackgroundImageLoader::new(&config);
        let (sender, receiver) = mpsc::channel();
        loader.begin_load(&info.file, 200, 200, HWND::default(), sender);

        let first = receiver.recv_timeout(Duration::from_secs(30)).unwrap();
        match first {
            LoadMessage::Scaled(image, _) => assert_eq!(image.dimensions(), (200, 132)),
            _ => panic!("se esperaba la preview real con proporción preservada"),
        }
    }

    #[test]
    fn begin_load_original_skips_persisted_preview_when_memory_preview_is_available() {
        let (_fixture, info) = fixture_info();
        let temp_dir = tempfile::tempdir().unwrap();
        let config = persistent_config(temp_dir.path());
        store_candidate(&config, &info);
        write_cached_preview(&config, &info.hash, 200, 132);

        let loader = BackgroundImageLoader::new(&config);
        let (sender, receiver) = mpsc::channel();
        loader.begin_load_original(&info.file, 200, 200, HWND::default(), sender);

        let first = receiver.recv_timeout(Duration::from_secs(30)).unwrap();
        assert!(
            matches!(first, LoadMessage::Complete(..)),
            "con una preview residente debe cargarse el original sin emitir una preview de disco"
        );
    }

    #[test]
    fn corrupt_cached_preview_is_regenerated_automatically() {
        let (_fixture, info) = fixture_info();
        let temp_dir = tempfile::tempdir().unwrap();
        let config = persistent_config(temp_dir.path());
        store_candidate(&config, &info);

        // Escribir una preview cacheada corrupta (tamaño incorrecto para las
        // dimensiones declaradas, por lo que bgra_bytes_to_rgba devolverá None).
        let cache_path = AppService::new(&config).storage().cache().path().clone();
        let preview_path = crate::storage::Cache::preview_path(&cache_path, &info.hash, 200, 132);
        std::fs::create_dir_all(preview_path.parent().unwrap()).unwrap();
        std::fs::write(&preview_path, b"corrupt-preview-bytes-too-short").unwrap();

        let file_info = info.file.clone();
        let loader = BackgroundImageLoader::new(&config);
        let (sender, receiver) = mpsc::channel();
        loader.begin_load(&file_info, 200, 200, HWND::default(), sender);

        // La preview corrupta no debe usarse como primer pintado; se debe
        // regenerar y enviar una preview válida.
        let mut saw_valid_scaled = false;
        let mut saw_complete = false;
        while let Ok(message) = receiver.recv_timeout(Duration::from_secs(30)) {
            match message {
                LoadMessage::Scaled(image, _) => {
                    if image.dimensions() == (200, 132) {
                        saw_valid_scaled = true;
                    }
                }
                LoadMessage::Complete(..) => {
                    saw_complete = true;
                    break;
                }
                LoadMessage::GalleryThumb(_, _) | LoadMessage::GalleryCurrent(_) => continue,
                LoadMessage::InvalidFormat(_) => panic!("se esperaba una imagen válida"),
            }
        }
        assert!(
            saw_valid_scaled,
            "se esperaba una preview escalada válida tras regenerar la corrupta"
        );
        assert!(saw_complete, "se esperaba la imagen completa");
    }

    #[test]
    fn cache_write_failure_does_not_block_image() {
        let (_fixture, info) = fixture_info();
        // La caché inaccesible tiene raíz vacía: si el hilo de fondo
        // llegara a escribir, caería bajo el cwd; se limpia al salir.
        let stray_cleanup = StrayCacheCleanup::new(&info.hash);
        stray_cleanup.cleanup();
        let temp_dir = tempfile::tempdir().unwrap();

        // Forzar fallo de FileStoragePaths: la ruta de storage es un archivo,
        // no un directorio, así que create_dir_all fallará y se usará
        // NullStoragePaths (caché inaccesible).
        let storage_file = temp_dir.path().join("storage_file");
        std::fs::write(&storage_file, b"not a directory").unwrap();

        let config =
            AppConfig::with_custom_storage(true, "en".to_string(), LevelFilter::Off, storage_file);

        let loader = BackgroundImageLoader::new(&config);
        let (sender, receiver) = mpsc::channel();
        loader.begin_load(&info.file, 200, 200, HWND::default(), sender);

        // La imagen debe mostrarse a pesar del fallo de caché (RF-28).
        let mut saw_complete = false;
        while let Ok(message) = receiver.recv_timeout(Duration::from_secs(30)) {
            match message {
                LoadMessage::Complete(..) => {
                    saw_complete = true;
                    break;
                }
                LoadMessage::GalleryThumb(_, _) | LoadMessage::GalleryCurrent(_) => continue,
                LoadMessage::InvalidFormat(_) => panic!("se esperaba una imagen válida"),
                LoadMessage::Scaled(..) => continue,
            }
        }
        assert!(
            saw_complete,
            "se esperaba la imagen completa a pesar del fallo de caché"
        );
        stray_cleanup.cleanup();
    }

    #[test]
    fn missing_windows_thumbnail_does_not_block_image() {
        let temp_dir = tempdir().unwrap();
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join("blueberries-scattered-silver-cup-wooden-Depositphotos_595837880_XL.jpg");
        let copied = temp_dir.path().join("no-thumb.jpg");
        std::fs::copy(&fixture, &copied).unwrap();
        let file_info = FileInfo::from_path(&copied).unwrap();
        let config = AppConfig::with_custom_storage(
            false,
            "en".to_string(),
            LevelFilter::Off,
            temp_dir.path().to_path_buf(),
        );
        let loader = BackgroundImageLoader::new(&config);
        let (sender, receiver) = mpsc::channel();

        loader.begin_load(&file_info, 200, 200, HWND::default(), sender);

        // La imagen debe mostrarse aunque Windows no tenga miniatura en caché (RF-24, RF-31).
        let mut saw_complete = false;
        while let Ok(message) = receiver.recv_timeout(Duration::from_secs(30)) {
            match message {
                LoadMessage::Complete(..) => {
                    saw_complete = true;
                    break;
                }
                LoadMessage::GalleryThumb(_, _) | LoadMessage::GalleryCurrent(_) => continue,
                LoadMessage::InvalidFormat(_) => panic!("se esperaba una imagen válida"),
                LoadMessage::Scaled(..) => continue,
            }
        }
        assert!(
            saw_complete,
            "se esperaba la imagen completa aunque no haya miniatura de Windows"
        );
    }

    #[test]
    fn first_open_generates_a_loadable_cached_preview_after_verification() {
        let (_fixture, info) = fixture_info();
        let temp_dir = tempfile::tempdir().unwrap();
        let config = persistent_config(temp_dir.path());

        // 4928x3264 resized into a 200x200 box keeps aspect: 200x132.
        let cache_root = AppService::new(&config).storage().cache().path().clone();
        let preview_path = crate::storage::Cache::preview_path(&cache_root, &info.hash, 200, 132);
        assert!(!preview_path.exists());

        let loader = BackgroundImageLoader::new(&config);
        let (sender, receiver) = mpsc::channel();
        loader.begin_load(&info.file, 200, 200, HWND::default(), sender);

        let mut saw_complete = false;
        while let Ok(message) = receiver.recv_timeout(Duration::from_secs(30)) {
            if matches!(message, LoadMessage::Complete(..)) {
                saw_complete = true;
                break;
            }
        }
        assert!(saw_complete);

        // Generation runs after sending Complete; poll briefly for the
        // aspect-preserving preview path.
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while !preview_path.exists() && std::time::Instant::now() < deadline {
            if !preview_path.exists() {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        assert!(
            preview_path.exists(),
            "se generó la preview {preview_path:?}"
        );

        let bytes = std::fs::read(&preview_path).unwrap();
        assert!(!bytes.is_empty() && bytes.len().is_multiple_of(4));
    }

    // --- Tests de T10: precarga en segundo plano de vecinas (RF-34, RF-35) ---

    #[test]
    fn begin_load_neighbor_sends_scaled_preview_for_neighbor() {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join("blueberries-scattered-silver-cup-wooden-Depositphotos_595837880_XL.jpg");
        let temp_dir = tempfile::tempdir().unwrap();
        let neighbor = temp_dir.path().join("neighbor.jpg");
        std::fs::copy(&fixture, &neighbor).unwrap();
        let file_info = FileInfo::from_path(&neighbor).unwrap();
        let config = AppConfig::with_custom_storage(
            false,
            "en".to_string(),
            LevelFilter::Off,
            temp_dir.path().to_path_buf(),
        );
        let loader = BackgroundImageLoader::new(&config);
        let (sender, receiver) = mpsc::channel();

        loader.begin_load_neighbor(&file_info, 200, 200, HWND::default(), sender);

        let message = receiver.recv_timeout(Duration::from_secs(30)).unwrap();
        match message {
            LoadMessage::Scaled(image, _) => {
                assert!(image.width() > 0);
                assert!(image.height() > 0);
                assert!(image.width() <= 200);
                assert!(image.height() <= 200);
            }
            LoadMessage::Complete(..)
            | LoadMessage::GalleryThumb(_, _)
            | LoadMessage::GalleryCurrent(_)
            | LoadMessage::InvalidFormat(_) => {
                panic!("se esperaba una vista previa escalada del vecino")
            }
        }
    }

    #[test]
    fn begin_load_neighbor_uses_cached_preview_when_available() {
        let (_fixture, info) = fixture_info();
        let temp_dir = tempfile::tempdir().unwrap();
        let config = persistent_config(temp_dir.path());
        store_candidate(&config, &info);
        write_cached_preview(&config, &info.hash, 200, 132);

        let file_info = info.file.clone();
        let loader = BackgroundImageLoader::new(&config);
        let (sender, receiver) = mpsc::channel();

        loader.begin_load_neighbor(&file_info, 200, 200, HWND::default(), sender);

        let message = receiver.recv_timeout(Duration::from_secs(30)).unwrap();
        match message {
            LoadMessage::Scaled(image, _) => {
                assert_eq!(image.dimensions(), (200, 132));
            }
            LoadMessage::Complete(..)
            | LoadMessage::GalleryThumb(_, _)
            | LoadMessage::GalleryCurrent(_)
            | LoadMessage::InvalidFormat(_) => {
                panic!("se esperaba la preview cacheada del vecino como primer mensaje")
            }
        }
    }

    #[test]
    fn begin_load_neighbor_does_not_send_complete_for_neighbor() {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join("blueberries-scattered-silver-cup-wooden-Depositphotos_595837880_XL.jpg");
        let temp_dir = tempfile::tempdir().unwrap();
        let neighbor = temp_dir.path().join("neighbor.jpg");
        std::fs::copy(&fixture, &neighbor).unwrap();
        let file_info = FileInfo::from_path(&neighbor).unwrap();
        let config = AppConfig::with_custom_storage(
            false,
            "en".to_string(),
            LevelFilter::Off,
            temp_dir.path().to_path_buf(),
        );
        let loader = BackgroundImageLoader::new(&config);
        let (sender, receiver) = mpsc::channel();

        loader.begin_load_neighbor(&file_info, 200, 200, HWND::default(), sender);

        let mut saw_complete = false;
        let mut saw_scaled = false;
        while let Ok(message) = receiver.recv_timeout(Duration::from_secs(30)) {
            match message {
                LoadMessage::Scaled(..) => saw_scaled = true,
                LoadMessage::GalleryThumb(_, _) | LoadMessage::GalleryCurrent(_) => continue,
                LoadMessage::Complete(..) => saw_complete = true,
                LoadMessage::InvalidFormat(_) => panic!("se esperaba una imagen válida"),
            }
        }
        assert!(saw_scaled, "se esperaba al menos una vista previa escalada");
        assert!(
            !saw_complete,
            "no se esperaba imagen completa para un vecino"
        );
    }

    // --- Tests de T15: carga de miniaturas de galería (RF-36, RF-37) ---

    #[test]
    fn begin_load_gallery_thumb_sends_scaled_thumbnail_for_valid_image() {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join("blueberries-scattered-silver-cup-wooden-Depositphotos_595837880_XL.jpg");
        let temp_dir = tempfile::tempdir().unwrap();
        let copied = temp_dir.path().join("gallery-thumb.jpg");
        std::fs::copy(&fixture, &copied).unwrap();
        let file_info = FileInfo::from_path(&copied).unwrap();
        let config = AppConfig::with_custom_storage(
            false,
            "en".to_string(),
            LevelFilter::Off,
            temp_dir.path().to_path_buf(),
        );
        let loader = BackgroundImageLoader::new(&config);
        let (sender, receiver) = mpsc::channel();

        loader.begin_load_gallery_thumb(&file_info, 64, 64, HWND::default(), sender);

        let message = receiver.recv_timeout(Duration::from_secs(30)).unwrap();
        match message {
            LoadMessage::GalleryThumb(image, path) => {
                assert!(image.width() <= 64);
                assert!(image.height() <= 64);
                assert_eq!(path, copied);
            }
            LoadMessage::Scaled(..)
            | LoadMessage::Complete(..)
            | LoadMessage::GalleryCurrent(_)
            | LoadMessage::InvalidFormat(_) => {
                panic!("se esperaba una miniatura de galería")
            }
        }
    }

    #[test]
    fn begin_load_gallery_thumb_uses_cached_thumbnail_when_available() {
        let (_fixture, info) = fixture_info();
        let temp_dir = tempfile::tempdir().unwrap();
        let config = persistent_config(temp_dir.path());
        store_candidate(&config, &info);

        // Escribir una miniatura cacheada válida (64x64 RGBA).
        let cache_path = AppService::new(&config).storage().cache().path().clone();
        let thumb_path = crate::storage::Cache::thumbnail_path(&cache_path, &info.hash);
        std::fs::create_dir_all(thumb_path.parent().unwrap()).unwrap();
        let mut bytes = Vec::new();
        for _ in 0..(64 * 64) {
            bytes.extend_from_slice(&[10, 20, 30, 255]);
        }
        std::fs::write(&thumb_path, bytes).unwrap();

        let file_info = info.file.clone();
        let loader = BackgroundImageLoader::new(&config);
        let (sender, receiver) = mpsc::channel();

        loader.begin_load_gallery_thumb(&file_info, 64, 64, HWND::default(), sender);

        let message = receiver.recv_timeout(Duration::from_secs(30)).unwrap();
        match message {
            LoadMessage::GalleryThumb(image, path) => {
                assert_eq!(image.dimensions(), (64, 64));
                assert_eq!(image.get_pixel(0, 0).0, [30, 20, 10, 255]);
                assert_eq!(path, info.file.path());
            }
            LoadMessage::Scaled(..)
            | LoadMessage::Complete(..)
            | LoadMessage::GalleryCurrent(_)
            | LoadMessage::InvalidFormat(_) => {
                panic!("se esperaba la miniatura cacheada de galería")
            }
        }
    }

    #[test]
    fn begin_load_gallery_thumb_does_not_send_complete() {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join("blueberries-scattered-silver-cup-wooden-Depositphotos_595837880_XL.jpg");
        let temp_dir = tempfile::tempdir().unwrap();
        let copied = temp_dir.path().join("gallery-thumb-no-complete.jpg");
        std::fs::copy(&fixture, &copied).unwrap();
        let file_info = FileInfo::from_path(&copied).unwrap();
        let config = AppConfig::with_custom_storage(
            false,
            "en".to_string(),
            LevelFilter::Off,
            temp_dir.path().to_path_buf(),
        );
        let loader = BackgroundImageLoader::new(&config);
        let (sender, receiver) = mpsc::channel();

        loader.begin_load_gallery_thumb(&file_info, 64, 64, HWND::default(), sender);

        let mut saw_complete = false;
        let mut saw_gallery_thumb = false;
        while let Ok(message) = receiver.recv_timeout(Duration::from_secs(30)) {
            match message {
                LoadMessage::GalleryThumb(_, _) => saw_gallery_thumb = true,
                LoadMessage::Complete(..) => saw_complete = true,
                LoadMessage::Scaled(..) | LoadMessage::GalleryCurrent(_) => continue,
                LoadMessage::InvalidFormat(_) => panic!("se esperaba una imagen válida"),
            }
        }
        assert!(
            saw_gallery_thumb,
            "se esperaba al menos una miniatura de galería"
        );
        assert!(
            !saw_complete,
            "no se esperaba imagen completa para una miniatura de galería"
        );
    }
}

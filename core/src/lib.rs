//! One1mage - Visor de imágenes nativo para Windows
//!
//! Arquitectura modular:
//! - `app` - Ciclo de vida de la aplicación y lógica de negocio
//! - `database` - Capa de acceso a datos (SQLite)
//! - `display` - Gestión de visualización con fallback Direct2D/GDI
//! - `files` - Lectura de estructura de archivos y carpetas
//! - `hash` - SHA-256 hash type y utilidades
//! - `mime_type` - Detección de tipo MIME por extensión
//! - `renderer` - Renderizado Direct2D/Direct3D/DirectComposition
//! - `shell` - Integración con Windows Shell (orden del Explorador)
//! - `window` - Gestión de ventana Win32 con DPI awareness

pub mod app;
pub mod database;
pub mod display;
pub mod files;
pub mod hash;
pub mod mime_type;
pub mod renderer;
pub mod shell;
pub mod window;

// Re-export commonly used types
pub use app::config::AppStoragePaths;
pub use app::image_service::{ImageService, ResolvedImageInfo};
pub use database::ImageDatabase;
pub use display::{Display, DisplayBackend, DisplayConfig};
pub use files::{FileInfo, FolderInfo, FolderListing};
pub use hash::SHA256;
pub use mime_type::MimeType;
pub use renderer::d2d::Direct2DRenderer;
pub use renderer::{Renderer, RendererConfig, RendererFactory};
pub use shell::{compare_names_natural, get_explorer_folder_order, os_strs_equal_ignore_case};
pub use window::{Window, WindowConfig, hit_test, dpi};

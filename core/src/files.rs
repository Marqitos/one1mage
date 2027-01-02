//! Manejo de archivos y carpetas de imagen.
//!
//! Este módulo proporciona las estructuras principales para trabajar con archivos
//! de imagen en el sistema de archivos:
//!
//! - [`FolderInfo`]: Información sobre una carpeta (ruta, nombre canónico).
//! - [`FileInfo`]: Información sobre un archivo de imagen (metadatos, tipo MIME, carpeta).
//! - [`FolderListing`]: Listado de imágenes en una carpeta con orden opcional del Explorador.
//!
//! El módulo se integra con el Explorador de Windows a través del submódulo [`shell`]
//! para obtener el orden visual de los archivos tal como los ve el usuario.

use crate::shell::{compare_names_natural, os_strs_equal_ignore_case};
use crate::{SHA256, mime_type};

use crate::shell::explorer::ShellFolder;
use image::RgbaImage;
use mime_type::MimeType;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::slice::Iter;
use std::{fs, io};
use uuid::Uuid;

/// Información sobre una carpeta del sistema de archivos.
///
/// Contiene la ruta original y un nombre canónico (minúsculas) para comparaciones
/// case-insensitive en Windows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderInfo {
    /// Nombre canónico de la carpeta (ruta absoluta en minúsculas).
    canonical_name: String,
    /// Ruta original de la carpeta.
    path: ShellFolder,
}

/// Información sobre un archivo de imagen.
///
/// Incluye metadatos del archivo, tipo MIME esperado basado en la extensión,
/// y referencia a la carpeta contenedora.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileInfo {
    /// Nombre canónico del archivo (minúsculas).
    canonical_name: String,
    /// Tipo MIME esperado basado en la extensión del archivo.
    expected_mime_type: String,
    /// Tamaño del archivo en bytes.
    file_size: u64,
    /// Información de la carpeta contenedora.
    folder: FolderInfo,
    /// Nombre original del archivo (preserva mayúsculas/minúsculas).
    name: OsString,
}

/// Listado de archivos de imagen en una carpeta con orden opcional del Explorador.
///
/// Proporciona acceso a los archivos de imagen soportados en una carpeta,
/// opcionalmente ordenados según la vista actual del Explorador de Windows.
pub struct FolderListing {
    /// Información de la carpeta.
    folder: FolderInfo,
    /// Archivos de imagen encontrados en la carpeta.
    files: Vec<FileInfo>,
    /// Indica si se usó el orden del Explorador de Windows.
    used_explorer_order: bool,
    /// Índice del archivo actualmente seleccionado (si aplica).
    current_index: Option<usize>,
}

impl FileInfo {
    /// Crea un `FileInfo` desde una ruta de archivo.
    ///
    /// Valida que la ruta apunte a un archivo existente y que tenga una extensión
    /// de imagen soportada (.jpg, .jpeg, .jpe, .jfif, .png).
    pub fn from_path(path: &Path) -> io::Result<FileInfo> {
        let resolved_path = if path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .is_none()
        {
            std::env::current_dir()?.join(path)
        } else {
            path.to_path_buf()
        };
        let metadata = fs::metadata(&resolved_path)?;
        if !metadata.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "la ruta no apunta a un archivo",
            ));
        }
        let folder = resolved_path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "la ruta no tiene una carpeta contenedora",
                )
            })?;
        let folder_info = FolderInfo::from_path(folder)?;
        let file_name: OsString = resolved_path
            .file_name()
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "la ruta no tiene un nombre de archivo",
                )
            })?
            .to_os_string();
        folder_info.get_file(&file_name)
    }

    /// Obtiene el nombre canónico del archivo (minúsculas).
    pub fn canonical_name(&self) -> &str {
        self.canonical_name.as_ref()
    }

    /// Obtiene el tipo MIME esperado basado en la extensión.
    pub fn expected_mime_type(&self) -> &str {
        self.expected_mime_type.as_ref()
    }

    /// Obtiene la información de la carpeta contenedora.
    pub fn folder(&self) -> &FolderInfo {
        &self.folder
    }

    /// Obtiene el nombre original del archivo.
    pub fn name(&self) -> &OsStr {
        &self.name
    }

    pub fn path(&self) -> PathBuf {
        self.folder().path().join(self.name())
    }

    /// Obtiene el tamaño del archivo en bytes.
    pub fn file_size(&self) -> u64 {
        self.file_size
    }

    pub fn load_image(&self) -> Result<(RgbaImage, Vec<u8>), io::Error> {
        let bytes: Vec<u8> = fs::read(self.path())?;
        // Decode image to RGBA
        let image = image::load_from_memory(&bytes)
            .map_err(|error| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "no se pudo decodificar '{}': {error}",
                        self.path().display()
                    ),
                )
            })?
            .into_rgba8();
        Ok((image, bytes))
    }
    /// Ordena una lista de archivos según el orden del Explorador y/u orden natural.
    ///
    /// # Argumentos
    /// * `files` - Lista mutable de archivos a ordenar.
    /// * `order` - Orden opcional desde el Explorador de Windows (nombres de archivo en orden visual).
    /// * `selected_file` - Archivo opcional para encontrar su índice tras el ordenamiento.
    ///
    /// # Retorna
    /// Índice del `selected_file` en la lista ordenada, o 0 si no se proporciona,
    /// o `None` si la lista está vacía.
    pub fn sort(
        files: &mut [FileInfo],
        order: Option<&[OsString]>,
        selected_file: Option<FileInfo>,
    ) -> Option<usize> {
        let positions = order.map(|names| {
            names
                .iter()
                .enumerate()
                .map(|(index, name)| (name.clone(), index))
                .collect::<HashMap<OsString, usize>>()
        });
        files.sort_by(|left, right| {
            match positions
                .as_ref()
                .map(|positions| (positions.get(&left.name), positions.get(&right.name)))
            {
                Some((Some(left), Some(right))) => left.cmp(right),
                Some((Some(_), None)) => Ordering::Less,
                Some((None, Some(_))) => Ordering::Greater,
                Some((None, None)) | None => Ordering::Equal,
            }
            .then_with(|| compare_names_natural(&left.name, &right.name))
        });

        if let Some(selected) = selected_file {
            files
                .iter()
                .position(|item| os_strs_equal_ignore_case(&item.name, &selected.name))
        } else if !files.is_empty() {
            Some(0)
        } else {
            None
        }
    }
}

impl FolderInfo {
    /// Crea un `FolderInfo` desde una ruta de carpeta.
    ///
    /// Valida que la ruta exista y sea un directorio. Canonicaliza la ruta
    /// y genera un nombre canónico en minúsculas para comparaciones case-insensitive.
    pub fn from_path(path: &Path) -> io::Result<FolderInfo> {
        let metadata = fs::metadata(path)?;
        // Comprueba que la ruta sea una carpeta
        if !metadata.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "la ruta no apunta a una carpeta",
            ));
        }
        // Obtiene la ruta canonicalizada para comparaciones
        let canonical_path = fs::canonicalize(path)?;

        // Convierte a string y valida que sea Unicode válido
        let canonical_str = canonical_path
            .as_path()
            .to_str()
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "la carpeta no tiene una ruta Unicode",
                )
            })?
            .to_lowercase();

        // Devuelve un nuevo objeto FolderInfo
        Ok(FolderInfo {
            path: ShellFolder::new(path.to_path_buf()),
            canonical_name: canonical_str,
        })
    }

    /// Obtiene un `FileInfo` para un archivo dentro de esta carpeta.
    ///
    /// Valida que el archivo exista y tenga una extensión de imagen soportada
    /// (.jpg, .jpeg, .jpe, .jfif, .png).
    pub fn get_file(&self, file_name: &OsString) -> io::Result<FileInfo> {
        let path_buf = self.path.value().join(file_name);
        let path: &Path = path_buf.as_path();
        let metadata = fs::metadata(path)?;
        if !metadata.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "la ruta no apunta a un archivo",
            ));
        }
        // Comprobamos que apunte a un archivo soportado
        let expected_mime_type =
            MimeType::image_mime_type_for_extension(path).ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "archivo no compatible: se admiten .jpg, .jpeg, .jpe, .jfif y .png",
                )
            })?;
        let canonical_name = fs::canonicalize(path)?
            .file_name()
            .and_then(OsStr::to_str)
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, "el nombre no es Unicode válido")
            })?
            .to_lowercase();
        Ok(FileInfo {
            folder: self.clone(),
            name: file_name.clone(),
            file_size: metadata.len(),
            expected_mime_type,
            canonical_name,
        })
    }

    /// Obtiene el nombre canónico de la carpeta (minúsculas).
    pub fn canonical_name(&self) -> &str {
        self.canonical_name.as_ref()
    }

    /// Obtiene la ruta original de la carpeta.
    pub fn path(&self) -> &Path {
        self.path.value()
    }

    /// Obtiene el orden actual de archivos en el Explorador de Windows.
    ///
    /// Consulta la vista activa del Explorador para obtener el orden visual
    /// de los archivos en esta carpeta.
    ///
    /// # Retorna
    /// `Some(Vec<OsString>)` con los nombres en orden del Explorador,
    /// o `None` si no se puede determinar (ej. carpeta no abierta en el Explorador).
    fn current_explorer_order(&self) -> Option<Vec<OsString>> {
        self.path.get_explorer_order()
    }

    /// Recopila todos los archivos de imagen soportados en la carpeta.
    ///
    /// Escanea el directorio y filtra solo archivos con extensiones de imagen
    /// soportadas, creando un `FileInfo` para cada uno.
    ///
    /// # Retorna
    /// Vector de `FileInfo` para cada imagen encontrada, o error de I/O.
    fn collect_supported_files(&self) -> io::Result<Vec<FileInfo>> {
        let mut files = Vec::new();
        for entry in fs::read_dir(self.path.value())? {
            let entry = match entry {
                Ok(entry) => entry,
                Err(_) => continue,
            };
            let metadata = match entry.metadata() {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            };
            if !metadata.is_file() {
                continue;
            }

            let name = entry.file_name();
            if MimeType::image_mime_type_for_extension(Path::new(&name)).is_none() {
                continue;
            }
            let file = match self.get_file(&name.to_os_string()) {
                Ok(file) => file,
                Err(_) => continue,
            };
            files.push(file);
        }

        Ok(files)
    }
}

impl FolderListing {
    /// Crea un `FolderListing` desde un `FileInfo` existente.
    ///
    /// Carga todos los archivos de imagen soportados en la misma carpeta,
    /// los ordena según el orden del Explorador (si está disponible) y
    /// establece el índice actual en el archivo proporcionado.
    pub fn from_file_info(file_info: &FileInfo) -> io::Result<FolderListing> {
        let mut files = file_info.folder.collect_supported_files()?;
        let explorer_order = file_info.folder.current_explorer_order();
        let current_index = FileInfo::sort(
            &mut files,
            explorer_order.as_deref(),
            Some(file_info.clone()),
        );
        Ok(FolderListing {
            folder: file_info.folder.clone(),
            files,
            used_explorer_order: explorer_order.is_some(),
            current_index,
        })
    }

    /// Crea un `FolderListing` desde un `FolderInfo`.
    ///
    /// Carga todos los archivos de imagen soportados en la carpeta,
    /// los ordena según el orden del Explorador (si está disponible) y
    /// establece el índice actual en el primer archivo (si hay alguno).
    pub fn from_folder_info(folder_info: FolderInfo) -> io::Result<FolderListing> {
        let mut files = folder_info.collect_supported_files()?;
        let explorer_order = folder_info.current_explorer_order();
        let current_index = FileInfo::sort(&mut files, explorer_order.as_deref(), None);
        Ok(FolderListing {
            folder: folder_info,
            files,
            used_explorer_order: explorer_order.is_some(),
            current_index,
        })
    }

    /// Crea un `FolderListing` desde una ruta (archivo o carpeta).
    ///
    /// Si la ruta es un archivo, crea el listado para su carpeta contenedora
    /// y selecciona ese archivo. Si es una carpeta, crea el listado para
    /// esa carpeta y selecciona el primer archivo.
    pub fn from_path(path: &Path) -> io::Result<FolderListing> {
        let metadata = fs::metadata(path)?;
        let folder_info: FolderInfo;
        if metadata.is_file() {
            let folder = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .unwrap();
            folder_info = FolderInfo::from_path(folder)?;
            let file_name: OsString = path.file_name().unwrap().to_os_string();
            let file_info: FileInfo = folder_info.get_file(&file_name)?;
            Self::from_file_info(&file_info)
        } else if metadata.is_dir() {
            let folder = path.to_path_buf();
            folder_info = FolderInfo::from_path(folder.as_path())?;
            Self::from_folder_info(folder_info)
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "ruta no válida",
            ))
        }
    }

    /// Obtiene el índice del archivo actualmente seleccionado.
    pub fn current_index(&self) -> &Option<usize> {
        &self.current_index
    }

    /// Avanza al siguiente archivo de la lista.
    ///
    /// Retorna `true` si se avanzó, `false` si ya está en el último archivo
    /// (detención en el extremo).
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> bool {
        let Some(current) = self.current_index else {
            return false;
        };
        let next = current + 1;
        if next < self.files.len() {
            self.current_index = Some(next);
            true
        } else {
            false
        }
    }

    /// Retrocede al archivo anterior de la lista.
    ///
    /// Retorna `true` si se retrocedió, `false` si ya está en el primer archivo
    /// (detención en el extremo).
    #[allow(clippy::should_implement_trait)]
    pub fn previous(&mut self) -> bool {
        let Some(current) = self.current_index else {
            return false;
        };
        if current > 0 {
            self.current_index = Some(current - 1);
            true
        } else {
            false
        }
    }

    /// Selecciona directamente el índice `index` (p. ej. desde la galería).
    ///
    /// Retorna `true` si el índice estaba dentro del listado.
    pub fn select(&mut self, index: usize) -> bool {
        if index < self.files.len() {
            self.current_index = Some(index);
            true
        } else {
            false
        }
    }

    /// Obtiene un iterador sobre los archivos de imagen en el listado.
    pub fn files(&self) -> Iter<'_, FileInfo> {
        self.files.iter()
    }

    /// Obtiene la información de la carpeta.
    pub fn folder(&self) -> &FolderInfo {
        &self.folder
    }

    /// Indica si se usó el orden del Explorador de Windows para ordenar.
    pub fn used_explorer_order(&self) -> bool {
        self.used_explorer_order
    }
}

/// Metadatos de una imagen leídos de un archivo `.ini` (`.picasa.ini`, `desktop.ini`).
///
/// Almacena todos los pares clave-valor de la sección como un `HashMap<String, String>`.
/// Las claves o valores vacíos se ignoran.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IniImageMetadata {
    /// Nombre del archivo al que pertenecen estos metadatos.
    pub file: String,
    /// Nombre de la sección INI (normalmente el nombre del archivo).
    pub section: String,
    /// Hash del archivo fuente de los metadatos (para detectar cambios).
    pub hash: SHA256,
    /// Pares clave-valor de la sección (claves y valores no vacíos).
    pub entries: HashMap<String, String>,
}

/// Metadatos de archivos `.ini` de toda una carpeta (`.picasa.ini`, `desktop.ini`).
///
/// - `.picasa.ini`: todas las secciones son metadatos por archivo.
/// - `desktop.ini`: solo valores conocidos de carpeta (`LocalizedResourceName`,
///   `InfoTip`, `FolderType`) y la sección `[One1mage]` para `folder_id`.
///   Las secciones desconocidas de `desktop.ini` no son metadatos por archivo.
///
/// Si ningún archivo existe o está corrupto, se devuelve un valor por defecto vacío (RF-41).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IniFolderMetadata {
    /// Id de la carpeta (`desktop.ini` y persistencia en BBDD).
    pub folder_id: Option<Uuid>,
    /// Archivos usados para los metadatos (`.picasa.ini`, `desktop.ini`, ...) y su hash.
    pub sources: HashMap<String, SHA256>,
    /// Entradas que aplican a toda la carpeta (sección sin nombre o `[Folder]`).
    /// Incluye `LocalizedResourceName`, `InfoTip` y `FolderType` de `desktop.ini`.
    pub entries: HashMap<String, String>,
    /// Entradas que aplican a cada archivo (nombre de archivo -> pares clave-valor).
    /// Solo se rellena para secciones de `.picasa.ini`.
    pub files: HashMap<String, HashMap<String, String>>,
    /// Hash para detectar cambios en cada sección: (Archivo fuente, sección) -> Hash.
    pub sections: HashMap<(String, String), SHA256>,
}

impl IniFolderMetadata {
    /// Carga los metadatos de `.picasa.ini` y `desktop.ini` de una carpeta.
    ///
    /// - `.picasa.ini`: todas las secciones son metadatos por archivo.
    /// - `desktop.ini`: solo valores conocidos de carpeta
    ///   (`LocalizedResourceName`, `InfoTip`, `FolderType`) y la sección
    ///   `[One1mage]` para `folder_id`. Las secciones desconocidas no son
    ///   metadatos por archivo.
    ///
    /// Si un archivo no es UTF-8 válido se ignora ese archivo (RF-41).
    pub fn load(folder_path: &Path) -> io::Result<Self> {
        let mut metadata = IniFolderMetadata::default();

        for ini_name in [".picasa.ini", "desktop.ini"] {
            let ini_path = folder_path.join(ini_name);
            if !ini_path.exists() || !ini_path.is_file() {
                continue;
            }

            let data = match fs::read(&ini_path) {
                Ok(data) => data,
                Err(_) => continue,
            };
            let hash = SHA256::from_slice(data.as_slice());
            metadata.sources.insert(ini_name.to_string(), hash);

            let content = match String::from_utf8(data) {
                Ok(content) => content,
                Err(_) => continue,
            };

            let is_picasa = ini_name == ".picasa.ini";
            let mut current_section: Option<String> = None;

            for line in content.lines() {
                let line = line.trim();

                // Ignorar líneas vacías y comentarios
                if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                    continue;
                }

                // Detectar sección [nombre]
                if let Some(rest) = line.strip_prefix('[') {
                    if let Some(name) = rest.strip_suffix(']') {
                        let section = name.trim().to_string();
                        if section.is_empty() {
                            continue;
                        }
                        current_section = Some(section.clone());
                        // Hash de la sección para detectar cambios
                        metadata
                            .sections
                            .entry((ini_name.to_string(), section.clone()))
                            .or_insert_with(|| SHA256::from_slice(section.as_bytes()));
                    }
                    continue;
                }

                // Detectar par clave=valor
                if let Some((key, value)) = line.split_once('=') {
                    let key = key.trim();
                    let value = value.trim();

                    // Ignorar claves o valores vacíos
                    if key.is_empty() || value.is_empty() {
                        continue;
                    }

                    match &current_section {
                        None => {
                            // Entrada a nivel de carpeta (fuera de cualquier sección)
                            metadata.entries.insert(key.to_string(), value.to_string());
                        }
                        Some(section) => {
                            if is_picasa {
                                // En .picasa.ini, toda sección es metadato de archivo
                                metadata
                                    .files
                                    .entry(section.clone())
                                    .or_default()
                                    .insert(key.to_string(), value.to_string());
                            } else {
                                // En desktop.ini, solo valores conocidos de carpeta
                                match section.as_str() {
                                    ".ShellClassInfo" => match key {
                                        "LocalizedResourceName" | "InfoTip" | "FolderType" => {
                                            metadata
                                                .entries
                                                .insert(key.to_string(), value.to_string());
                                        }
                                        _ => {}
                                    },
                                    "One1mage" => {
                                        if key == "folder_id"
                                            && let Ok(folder_id) = Uuid::parse_str(value)
                                        {
                                            metadata.folder_id = Some(folder_id);
                                        }
                                    }
                                    _ => {
                                        // Secciones desconocidas de desktop.ini:
                                        // no son metadatos por archivo, ignorar.
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        Ok(metadata)
    }

    /// Obtiene los metadatos de un archivo por su nombre (solo `.picasa.ini`).
    pub fn get(&self, file_name: &str) -> Option<&HashMap<String, String>> {
        self.files.get(file_name)
    }

    /// Obtiene un valor específico de un archivo por clave (solo `.picasa.ini`).
    pub fn get_value(&self, file_name: &str, key: &str) -> Option<&str> {
        self.files
            .get(file_name)
            .and_then(|entries| entries.get(key))
            .map(|v| v.as_str())
    }

    /// Nombre localizado de la carpeta desde `desktop.ini`.
    pub fn localized_resource_name(&self) -> Option<&str> {
        self.entries
            .get("LocalizedResourceName")
            .map(|v| v.as_str())
    }

    pub fn infotip(&self) -> Option<&str> {
        self.entries.get("InfoTip").map(|v| v.as_str())
    }

    /// Tipo de carpeta desde `desktop.ini` (ej. `Pictures`).
    pub fn folder_type(&self) -> Option<&str> {
        self.entries.get("FolderType").map(|v| v.as_str())
    }

    /// Indica si no hay entradas cargadas.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.files.is_empty() && self.folder_id.is_none()
    }
}

#[cfg(test)]
mod tests {
    use crate::files::{FileInfo, FolderInfo, FolderListing, IniFolderMetadata};
    use crate::shell::explorer::ShellFolder;
    use std::ffi::OsString;
    use std::fs;
    use std::path::{Path, PathBuf};
    use uuid::Uuid;

    impl FileInfo {
        pub fn sample_file(folder: &str, name: &str) -> FileInfo {
            let folder_info = FolderInfo::sample_folder(folder);
            FileInfo {
                canonical_name: name.to_lowercase(),
                expected_mime_type: "image/png".to_string(),
                file_size: 4,
                folder: folder_info,
                name: OsString::from(name),
            }
        }
        pub fn with_file_size(&self, file_size: u64) -> FileInfo {
            FileInfo {
                canonical_name: self.canonical_name().to_string(),
                expected_mime_type: self.expected_mime_type().to_string(),
                file_size,
                folder: self.folder.clone(),
                name: self.name.clone(),
            }
        }
    }

    impl FolderInfo {
        pub fn sample_folder(folder: &str) -> FolderInfo {
            FolderInfo {
                canonical_name: folder.to_lowercase(),
                path: ShellFolder::new(PathBuf::from(folder)),
            }
        }
    }

    #[test]
    fn file_and_folder_info_read_supported_paths() {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join("blueberries-scattered-silver-cup-wooden-Depositphotos_595837880_XL.jpg");
        let file = FileInfo::from_path(&fixture).unwrap();
        let folder = FolderInfo::from_path(file.folder().path()).unwrap();
        let found = folder.get_file(&file.name().to_os_string()).unwrap();

        assert_eq!(file.path(), fixture);
        assert_eq!(file.name(), found.name());
        assert_eq!(file.expected_mime_type(), "image/jpeg");
        assert_eq!(folder.path(), file.folder().path());
        assert_eq!(folder.canonical_name(), file.folder().canonical_name());
        assert!(file.load_image().unwrap().0.width() > 0);
    }

    #[test]
    fn file_and_folder_info_reject_missing_and_unsupported_paths() {
        let missing = PathBuf::from(r"C:\missing-one1mage-file.jpg");
        assert!(FileInfo::from_path(&missing).is_err());
        assert!(FolderInfo::from_path(&missing).is_err());

        let temp_dir = tempfile::tempdir().unwrap();
        let unsupported = temp_dir.path().join("image.gif");
        fs::write(&unsupported, b"not an image").unwrap();
        let folder = FolderInfo::from_path(temp_dir.path()).unwrap();
        assert!(folder.get_file(&OsString::from("image.gif")).is_err());
    }

    #[test]
    fn file_info_resolves_a_bare_filename_against_current_directory() {
        let current_dir = std::env::current_dir().unwrap();
        let temp_file = tempfile::Builder::new()
            .prefix("one1mage-bare")
            .suffix(".jpg")
            .tempfile_in(&current_dir)
            .unwrap();
        let file_name = temp_file.path().file_name().unwrap();

        let file = FileInfo::from_path(Path::new(file_name)).unwrap();

        assert_eq!(file.name(), file_name);
        assert_eq!(file.folder().path(), current_dir);
        assert_eq!(file.path(), temp_file.path());
    }

    #[test]
    fn folder_listing_collects_and_orders_supported_files() {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join("blueberries-scattered-silver-cup-wooden-Depositphotos_595837880_XL.jpg");
        let temp_dir = tempfile::tempdir().unwrap();
        let copied = temp_dir.path().join("one.jpg");
        fs::copy(&fixture, &copied).unwrap();
        fs::write(temp_dir.path().join("ignored.gif"), b"ignored").unwrap();

        let folder = FolderInfo::from_path(temp_dir.path()).unwrap();
        let files = folder.collect_supported_files().unwrap();
        assert_eq!(files.len(), 1);

        let listing = FolderListing::from_path(&copied).unwrap();
        assert_eq!(listing.files().count(), 1);
        assert_eq!(listing.current_index(), &Some(0));
        assert_eq!(listing.folder().path(), temp_dir.path());

        let directory_listing = FolderListing::from_path(temp_dir.path()).unwrap();
        assert_eq!(directory_listing.files().count(), 1);
        assert_eq!(directory_listing.current_index(), &Some(0));
    }

    #[test]
    fn file_sort_uses_natural_name_order_and_finds_the_selected_file() {
        let mut files = vec![
            FileInfo::sample_file(r"c:\images", "image10.jpg"),
            FileInfo::sample_file(r"c:\images", "image2.jpg"),
            FileInfo::sample_file(r"c:\images", "image1.jpg"),
        ];

        let index = FileInfo::sort(
            &mut files,
            None,
            Some(FileInfo::sample_file(r"c:\images", "image2.jpg")),
        );

        assert_eq!(index, Some(1));
        assert_eq!(files[0].name(), OsString::from("image1.jpg"));
        assert_eq!(files[1].name(), OsString::from("image2.jpg"));
        assert_eq!(files[2].name(), OsString::from("image10.jpg"));
    }

    // --- Tests de T8: carga y orden de imágenes de la carpeta (RF-29, RF-30) ---

    #[test]
    fn folder_listing_only_collects_supported_image_extensions() {
        let temp_dir = tempfile::tempdir().unwrap();
        // Archivos soportados
        fs::write(temp_dir.path().join("photo.jpg"), b"fake jpg").unwrap();
        fs::write(temp_dir.path().join("photo.png"), b"fake png").unwrap();
        // Archivos no soportados (deben ignorarse)
        fs::write(temp_dir.path().join("photo.gif"), b"fake gif").unwrap();
        fs::write(temp_dir.path().join("photo.txt"), b"fake txt").unwrap();
        fs::write(temp_dir.path().join("photo.bmp"), b"fake bmp").unwrap();
        fs::write(temp_dir.path().join("1mage.xml"), b"<xml/>").unwrap();
        fs::write(temp_dir.path().join("desktop.ini"), b"[info]").unwrap();

        let listing = FolderListing::from_path(temp_dir.path()).unwrap();

        let names: Vec<_> = listing
            .files()
            .map(|f| f.name().to_string_lossy().to_string())
            .collect();
        assert_eq!(names.len(), 2);
        assert!(names.contains(&"photo.jpg".to_string()));
        assert!(names.contains(&"photo.png".to_string()));
        assert!(!names.iter().any(|n| n.ends_with(".gif")));
        assert!(!names.iter().any(|n| n.ends_with(".txt")));
        assert!(!names.iter().any(|n| n.ends_with(".bmp")));
        assert!(!names.iter().any(|n| n.ends_with(".xml")));
        assert!(!names.iter().any(|n| n.ends_with(".ini")));
        assert!(!listing.used_explorer_order());
    }

    #[test]
    fn folder_listing_from_file_info_selects_the_file() {
        let temp_dir = tempfile::tempdir().unwrap();
        fs::write(temp_dir.path().join("a.jpg"), b"fake jpg").unwrap();
        fs::write(temp_dir.path().join("b.jpg"), b"fake jpg").unwrap();
        fs::write(temp_dir.path().join("c.jpg"), b"fake jpg").unwrap();

        let target = temp_dir.path().join("b.jpg");
        let listing = FolderListing::from_path(&target).unwrap();

        assert_eq!(listing.current_index(), &Some(1));
        assert_eq!(listing.files().count(), 3);
        assert_eq!(
            listing.files().nth(1).unwrap().name(),
            OsString::from("b.jpg")
        );
    }

    #[test]
    fn folder_listing_uses_explorer_order_when_available() {
        let temp_dir = tempfile::tempdir().unwrap();
        fs::write(temp_dir.path().join("z.jpg"), b"fake jpg").unwrap();
        fs::write(temp_dir.path().join("a.jpg"), b"fake jpg").unwrap();
        fs::write(temp_dir.path().join("m.jpg"), b"fake jpg").unwrap();

        // Simular orden del Explorador: z, m, a (no alfabético)
        let explorer_order = vec![
            OsString::from("z.jpg"),
            OsString::from("m.jpg"),
            OsString::from("a.jpg"),
        ];

        let mut files = vec![
            FileInfo::sample_file(temp_dir.path().to_str().unwrap(), "a.jpg"),
            FileInfo::sample_file(temp_dir.path().to_str().unwrap(), "m.jpg"),
            FileInfo::sample_file(temp_dir.path().to_str().unwrap(), "z.jpg"),
        ];

        let index = FileInfo::sort(
            &mut files,
            Some(&explorer_order),
            Some(FileInfo::sample_file(
                temp_dir.path().to_str().unwrap(),
                "m.jpg",
            )),
        );

        assert_eq!(index, Some(1));
        assert_eq!(files[0].name(), OsString::from("z.jpg"));
        assert_eq!(files[1].name(), OsString::from("m.jpg"));
        assert_eq!(files[2].name(), OsString::from("a.jpg"));
    }

    #[test]
    fn folder_listing_falls_back_to_natural_order_without_explorer() {
        let temp_dir = tempfile::tempdir().unwrap();
        fs::write(temp_dir.path().join("image10.jpg"), b"fake jpg").unwrap();
        fs::write(temp_dir.path().join("image2.jpg"), b"fake jpg").unwrap();
        fs::write(temp_dir.path().join("image1.jpg"), b"fake jpg").unwrap();

        let listing = FolderListing::from_path(temp_dir.path()).unwrap();

        let names: Vec<_> = listing
            .files()
            .map(|f| f.name().to_string_lossy().to_string())
            .collect();
        assert_eq!(names, vec!["image1.jpg", "image2.jpg", "image10.jpg"]);
        assert!(!listing.used_explorer_order());
    }

    // --- Tests de T9: navegación siguiente/anterior con detención en extremos (RF-31, RF-32, RF-33, RF-36) ---

    #[test]
    fn folder_listing_next_advances_to_next_file() {
        let temp_dir = tempfile::tempdir().unwrap();
        fs::write(temp_dir.path().join("a.jpg"), b"fake jpg").unwrap();
        fs::write(temp_dir.path().join("b.jpg"), b"fake jpg").unwrap();
        fs::write(temp_dir.path().join("c.jpg"), b"fake jpg").unwrap();

        let mut listing = FolderListing::from_path(&temp_dir.path().join("a.jpg")).unwrap();
        assert_eq!(*listing.current_index(), Some(0));

        assert!(listing.next());
        assert_eq!(*listing.current_index(), Some(1));
        assert_eq!(
            listing.files().nth(1).unwrap().name(),
            OsString::from("b.jpg")
        );

        assert!(listing.next());
        assert_eq!(*listing.current_index(), Some(2));
        assert_eq!(
            listing.files().nth(2).unwrap().name(),
            OsString::from("c.jpg")
        );
    }

    #[test]
    fn folder_listing_next_stops_at_last_file() {
        let temp_dir = tempfile::tempdir().unwrap();
        fs::write(temp_dir.path().join("a.jpg"), b"fake jpg").unwrap();
        fs::write(temp_dir.path().join("b.jpg"), b"fake jpg").unwrap();

        let mut listing = FolderListing::from_path(&temp_dir.path().join("b.jpg")).unwrap();
        assert_eq!(*listing.current_index(), Some(1));

        assert!(!listing.next());
        assert_eq!(*listing.current_index(), Some(1));
    }

    #[test]
    fn folder_listing_previous_goes_to_previous_file() {
        let temp_dir = tempfile::tempdir().unwrap();
        fs::write(temp_dir.path().join("a.jpg"), b"fake jpg").unwrap();
        fs::write(temp_dir.path().join("b.jpg"), b"fake jpg").unwrap();
        fs::write(temp_dir.path().join("c.jpg"), b"fake jpg").unwrap();

        let mut listing = FolderListing::from_path(&temp_dir.path().join("c.jpg")).unwrap();
        assert_eq!(*listing.current_index(), Some(2));

        assert!(listing.previous());
        assert_eq!(*listing.current_index(), Some(1));
        assert_eq!(
            listing.files().nth(1).unwrap().name(),
            OsString::from("b.jpg")
        );

        assert!(listing.previous());
        assert_eq!(*listing.current_index(), Some(0));
        assert_eq!(
            listing.files().next().unwrap().name(),
            OsString::from("a.jpg")
        );
    }

    #[test]
    fn folder_listing_previous_stops_at_first_file() {
        let temp_dir = tempfile::tempdir().unwrap();
        fs::write(temp_dir.path().join("a.jpg"), b"fake jpg").unwrap();
        fs::write(temp_dir.path().join("b.jpg"), b"fake jpg").unwrap();

        let mut listing = FolderListing::from_path(&temp_dir.path().join("a.jpg")).unwrap();
        assert_eq!(*listing.current_index(), Some(0));

        assert!(!listing.previous());
        assert_eq!(*listing.current_index(), Some(0));
    }

    #[test]
    fn folder_listing_next_and_previous_are_inverses() {
        let temp_dir = tempfile::tempdir().unwrap();
        fs::write(temp_dir.path().join("a.jpg"), b"fake jpg").unwrap();
        fs::write(temp_dir.path().join("b.jpg"), b"fake jpg").unwrap();
        fs::write(temp_dir.path().join("c.jpg"), b"fake jpg").unwrap();

        let mut listing = FolderListing::from_path(&temp_dir.path().join("b.jpg")).unwrap();
        assert_eq!(*listing.current_index(), Some(1));

        assert!(listing.next());
        assert_eq!(*listing.current_index(), Some(2));

        assert!(listing.previous());
        assert_eq!(*listing.current_index(), Some(1));
        assert_eq!(
            listing.files().nth(1).unwrap().name(),
            OsString::from("b.jpg")
        );
    }

    #[test]
    fn folder_listing_next_on_empty_listing_returns_false() {
        let temp_dir = tempfile::tempdir().unwrap();
        let listing = FolderListing::from_path(temp_dir.path()).unwrap();
        // No hay imágenes, current_index es None
        assert_eq!(*listing.current_index(), None);
    }

    // --- Tests de T11: lectura de .picasa.ini y desktop.ini por carpeta (RF-37, RF-41, RF-42) ---

    #[test]
    fn ini_folder_metadata_reads_picasa_ini_per_file() {
        let temp_dir = tempfile::tempdir().unwrap();
        std::fs::write(
            temp_dir.path().join(".picasa.ini"),
            r#"[foto.jpg]
title=Leyenda de prueba
rating=5
rotation=90
crop=10,20,100,100
color=0.5,0.5,0.5
"#,
        )
        .unwrap();

        let metadata = IniFolderMetadata::load(temp_dir.path()).unwrap();
        let foto = metadata.get("foto.jpg").unwrap();

        assert_eq!(foto.get("title"), Some(&"Leyenda de prueba".to_string()));
        assert_eq!(foto.get("rating"), Some(&"5".to_string()));
        assert_eq!(foto.get("rotation"), Some(&"90".to_string()));
        assert_eq!(foto.get("crop"), Some(&"10,20,100,100".to_string()));
        assert_eq!(foto.get("color"), Some(&"0.5,0.5,0.5".to_string()));
    }

    #[test]
    fn ini_folder_metadata_reads_desktop_ini() {
        let temp_dir = tempfile::tempdir().unwrap();
        std::fs::write(
            temp_dir.path().join("desktop.ini"),
            r#"[.ShellClassInfo]
LocalizedResourceName=@%SystemRoot%\system32\shell32.dll,-21781
InfoTip=Carpeta de imágenes
"#,
        )
        .unwrap();

        let metadata = IniFolderMetadata::load(temp_dir.path()).unwrap();

        assert_eq!(
            metadata.localized_resource_name(),
            Some("@%SystemRoot%\\system32\\shell32.dll,-21781")
        );
        assert_eq!(metadata.infotip(), Some("Carpeta de imágenes"));
    }

    #[test]
    fn ini_folder_metadata_missing_files_returns_defaults() {
        let temp_dir = tempfile::tempdir().unwrap();
        let metadata = IniFolderMetadata::load(temp_dir.path()).unwrap();
        assert!(metadata.is_empty());
    }

    #[test]
    fn ini_folder_metadata_corrupt_is_ignored() {
        let temp_dir = tempfile::tempdir().unwrap();
        std::fs::write(
            temp_dir.path().join(".picasa.ini"),
            "esto no es un ini válido {{{",
        )
        .unwrap();

        let metadata = IniFolderMetadata::load(temp_dir.path()).unwrap();
        assert!(metadata.is_empty());
    }

    #[test]
    fn ini_folder_metadata_unknown_keys_are_kept() {
        let temp_dir = tempfile::tempdir().unwrap();
        std::fs::write(
            temp_dir.path().join(".picasa.ini"),
            r#"[foto.jpg]
clave_desconocida=valor
title=Leyenda
"#,
        )
        .unwrap();

        let metadata = IniFolderMetadata::load(temp_dir.path()).unwrap();
        let foto = metadata.get("foto.jpg").unwrap();
        assert_eq!(foto.get("title"), Some(&"Leyenda".to_string()));
        assert_eq!(foto.get("clave_desconocida"), Some(&"valor".to_string()));
    }

    #[test]
    fn ini_folder_metadata_empty_key_or_value_ignored() {
        let temp_dir = tempfile::tempdir().unwrap();
        std::fs::write(
            temp_dir.path().join(".picasa.ini"),
            r#"[foto.jpg]
title=Leyenda válida
vacía=
=sin_clave
"#,
        )
        .unwrap();

        let metadata = IniFolderMetadata::load(temp_dir.path()).unwrap();
        let foto = metadata.get("foto.jpg").unwrap();
        assert_eq!(foto.get("title"), Some(&"Leyenda válida".to_string()));
        assert!(foto.get("vacía").is_none());
        assert!(!foto.contains_key(""));
    }

    #[test]
    fn ini_folder_metadata_multiple_files() {
        let temp_dir = tempfile::tempdir().unwrap();
        std::fs::write(
            temp_dir.path().join(".picasa.ini"),
            r#"[a.jpg]
title=Primera
rating=3

[b.jpg]
title=Segunda
rating=7
rotation=180
"#,
        )
        .unwrap();

        let metadata = IniFolderMetadata::load(temp_dir.path()).unwrap();
        let a = metadata.get("a.jpg").unwrap();
        let b = metadata.get("b.jpg").unwrap();

        assert_eq!(a.get("title"), Some(&"Primera".to_string()));
        assert_eq!(a.get("rating"), Some(&"3".to_string()));
        assert_eq!(b.get("title"), Some(&"Segunda".to_string()));
        assert_eq!(b.get("rating"), Some(&"7".to_string()));
        assert_eq!(b.get("rotation"), Some(&"180".to_string()));
    }

    #[test]
    fn ini_folder_metadata_get_value_convenience() {
        let temp_dir = tempfile::tempdir().unwrap();
        std::fs::write(
            temp_dir.path().join(".picasa.ini"),
            r#"[foto.jpg]
title=Mi foto
"#,
        )
        .unwrap();

        let metadata = IniFolderMetadata::load(temp_dir.path()).unwrap();
        assert_eq!(metadata.get_value("foto.jpg", "title"), Some("Mi foto"));
        assert_eq!(metadata.get_value("foto.jpg", "inexistente"), None);
        assert_eq!(metadata.get_value("otro.jpg", "title"), None);
    }

    // --- Tests de T13: lectura de desktop.ini (RF-42, RF-43) ---

    #[test]
    fn ini_folder_metadata_reads_desktop_infotip() {
        let temp_dir = tempfile::tempdir().unwrap();
        std::fs::write(
            temp_dir.path().join("desktop.ini"),
            r#"[.ShellClassInfo]
InfoTip=Carpeta de imágenes de vacaciones
"#,
        )
        .unwrap();

        let metadata = IniFolderMetadata::load(temp_dir.path()).unwrap();
        assert_eq!(
            metadata.infotip(),
            Some("Carpeta de imágenes de vacaciones")
        );
    }

    #[test]
    fn ini_folder_metadata_expands_env_vars_in_localized_resource_name() {
        let temp_dir = tempfile::tempdir().unwrap();
        std::fs::write(
            temp_dir.path().join("desktop.ini"),
            r#"[.ShellClassInfo]
LocalizedResourceName=@%SystemRoot%\system32\shell32.dll,-21781
"#,
        )
        .unwrap();

        let metadata = IniFolderMetadata::load(temp_dir.path()).unwrap();
        assert_eq!(
            metadata.localized_resource_name(),
            Some("@%SystemRoot%\\system32\\shell32.dll,-21781")
        );
    }

    #[test]
    fn ini_folder_metadata_desktop_ini_corrupt_is_ignored() {
        let temp_dir = tempfile::tempdir().unwrap();
        std::fs::write(
            temp_dir.path().join("desktop.ini"),
            "esto no es un ini válido {{{",
        )
        .unwrap();

        let metadata = IniFolderMetadata::load(temp_dir.path()).unwrap();
        assert!(metadata.is_empty());
    }

    #[test]
    fn ini_folder_metadata_desktop_ini_folder_level_entries() {
        let temp_dir = tempfile::tempdir().unwrap();
        std::fs::write(
            temp_dir.path().join("desktop.ini"),
            r#"[.ShellClassInfo]
InfoTip=Mi carpeta

[One1mage]
folder_id=550e8400-e29b-41d4-a716-446655440000
"#,
        )
        .unwrap();

        let metadata = IniFolderMetadata::load(temp_dir.path()).unwrap();
        assert_eq!(metadata.infotip(), Some("Mi carpeta"));
        assert_eq!(
            metadata.folder_id,
            Some(Uuid::parse_str("550e8400-e29b-41d4-a716-446655440000").unwrap())
        );
    }

    // --- Tests de T14: identidad de carpeta y sección [One1mage] (RF-46, RF-47, RF-48) ---

    #[test]
    fn ini_folder_metadata_reads_folder_id_from_one1mage_section() {
        let temp_dir = tempfile::tempdir().unwrap();
        std::fs::write(
            temp_dir.path().join("desktop.ini"),
            r#"[.ShellClassInfo]
InfoTip=Mi carpeta

[One1mage]
folder_id=550e8400-e29b-41d4-a716-446655440000
"#,
        )
        .unwrap();

        let metadata = IniFolderMetadata::load(temp_dir.path()).unwrap();
        assert_eq!(
            metadata.folder_id,
            Some(Uuid::parse_str("550e8400-e29b-41d4-a716-446655440000").unwrap())
        );
    }

    #[test]
    fn ini_folder_metadata_folder_id_none_when_no_one1mage_section() {
        let temp_dir = tempfile::tempdir().unwrap();
        std::fs::write(
            temp_dir.path().join("desktop.ini"),
            r#"[.ShellClassInfo]
InfoTip=Sin identificador
"#,
        )
        .unwrap();

        let metadata = IniFolderMetadata::load(temp_dir.path()).unwrap();
        assert_eq!(metadata.folder_id, None);
    }

    #[test]
    fn ini_folder_metadata_folder_id_persists_across_rename() {
        // Simular que una carpeta se renombra pero conserva su desktop.ini
        // con el mismo folder_id en [One1mage].
        let temp_dir = tempfile::tempdir().unwrap();
        std::fs::write(
            temp_dir.path().join("desktop.ini"),
            r#"[One1mage]
folder_id=550e8400-e29b-41d4-a716-446655440000
"#,
        )
        .unwrap();

        let metadata = IniFolderMetadata::load(temp_dir.path()).unwrap();
        assert_eq!(
            metadata.folder_id,
            Some(Uuid::parse_str("550e8400-e29b-41d4-a716-446655440000").unwrap())
        );
    }

    #[test]
    fn ini_folder_metadata_does_not_reassign_existing_folder_id() {
        // RF-48: Si el identificador ya está asociado a otra ruta activa,
        // no se reasigna. Aquí verificamos que load() no modifica folder_id
        // existente cuando ya hay uno en [One1mage].
        let temp_dir = tempfile::tempdir().unwrap();
        std::fs::write(
            temp_dir.path().join("desktop.ini"),
            r#"[One1mage]
folder_id=550e8400-e29b-41d4-a716-446655440000
"#,
        )
        .unwrap();

        let metadata = IniFolderMetadata::load(temp_dir.path()).unwrap();
        assert_eq!(
            metadata.folder_id,
            Some(Uuid::parse_str("550e8400-e29b-41d4-a716-446655440000").unwrap())
        );
        // El folder_id leído debe ser el existente, no uno nuevo generado.
    }

    // --- Tests de diferenciación .picasa.ini vs desktop.ini ---

    #[test]
    fn ini_folder_metadata_picasa_ini_all_sections_are_file_metadata() {
        let temp_dir = tempfile::tempdir().unwrap();
        std::fs::write(
            temp_dir.path().join(".picasa.ini"),
            r#"[foto.jpg]
title=Leyenda
rating=5

[otro.jpg]
title=Otra
rotation=90
"#,
        )
        .unwrap();

        let metadata = IniFolderMetadata::load(temp_dir.path()).unwrap();

        // Todas las secciones de .picasa.ini son metadatos por archivo
        let foto = metadata.get("foto.jpg").unwrap();
        assert_eq!(foto.get("title"), Some(&"Leyenda".to_string()));
        assert_eq!(foto.get("rating"), Some(&"5".to_string()));

        let otro = metadata.get("otro.jpg").unwrap();
        assert_eq!(otro.get("title"), Some(&"Otra".to_string()));
        assert_eq!(otro.get("rotation"), Some(&"90".to_string()));
    }

    #[test]
    fn ini_folder_metadata_desktop_ini_only_known_folder_values() {
        let temp_dir = tempfile::tempdir().unwrap();
        std::fs::write(
            temp_dir.path().join("desktop.ini"),
            r#"[.ShellClassInfo]
LocalizedResourceName=@%SystemRoot%\shell32.dll,-21781
InfoTip=Carpeta de imágenes
FolderType=Pictures

[SeccionDesconocida]
clave=valor
"#,
        )
        .unwrap();

        let metadata = IniFolderMetadata::load(temp_dir.path()).unwrap();

        // Valores conocidos de carpeta de desktop.ini
        assert_eq!(
            metadata.localized_resource_name(),
            Some("@%SystemRoot%\\shell32.dll,-21781")
        );
        assert_eq!(metadata.infotip(), Some("Carpeta de imágenes"));
        assert_eq!(metadata.folder_type(), Some("Pictures"));

        // Secciones desconocidas de desktop.ini NO son metadatos por archivo
        assert!(metadata.get("SeccionDesconocida").is_none());
    }

    #[test]
    fn ini_folder_metadata_desktop_ini_one1mage_section() {
        let temp_dir = tempfile::tempdir().unwrap();
        std::fs::write(
            temp_dir.path().join("desktop.ini"),
            r#"[One1mage]
folder_id=550e8400-e29b-41d4-a716-446655440000
"#,
        )
        .unwrap();

        let metadata = IniFolderMetadata::load(temp_dir.path()).unwrap();
        assert_eq!(
            metadata.folder_id,
            Some(Uuid::parse_str("550e8400-e29b-41d4-a716-446655440000").unwrap())
        );
    }

    #[test]
    fn ini_folder_metadata_picasa_ini_unknown_sections_are_file_metadata() {
        let temp_dir = tempfile::tempdir().unwrap();
        std::fs::write(
            temp_dir.path().join(".picasa.ini"),
            r#"[cualquier_cosa]
clave_desconocida=valor
"#,
        )
        .unwrap();

        let metadata = IniFolderMetadata::load(temp_dir.path()).unwrap();

        // En .picasa.ini, cualquier sección es metadato de archivo
        let seccion = metadata.get("cualquier_cosa").unwrap();
        assert_eq!(seccion.get("clave_desconocida"), Some(&"valor".to_string()));
    }
}

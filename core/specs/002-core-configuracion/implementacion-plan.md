# Plan de Implementación: Caché, Navegación y Metadatos (Spec 002)

## Visión General

Implementar el flujo completo solicitado:

1. Cargar imagen actual (preview + completa + thumbnail) - YA IMPLEMENTADO en background_loader.rs
2. Cargar lista de archivos para navegar - PARCIAL en FolderInfo/FolderListing
3. Cargar thumbnail de todos los archivos - PARCIAL
4. Cargar picasa.ini, desktop.ini, 1mage.json - NUEVO
5. Cargar preview del anterior y siguiente - NUEVO
6. Cargar imagen completa del anterior y siguiente - NUEVO
7. Generar thumbnails necesarios - NUEVO
8. Cargar previews de 5 anteriores y siguientes - NUEVO
9. Mantener control de memoria para descargar lo que no hace falta - NUEVO

## Arquitectura

### 1. Estructuras de Estado en `Viewer`

Añadir campos al struct `Viewer` para tracking de navegación y caché:

```rust
pub struct Viewer {
    config: AppConfig,
    path: PathBuf,
    program: OsString,
    
    // Estado de navegación (RF-30 a RF-36)
    folder_listing: Option<FolderListing>,  // Lista ordenada de la carpeta actual
    current_index: Option<usize>,           // Índice de la imagen actual en el listado
    
    // Precargas RF-34: previews de vecinas
    preview_next_cached: Option<RgbaImage>, // Preview precargada de imagen siguiente
    preview_prev_cached: Option<RgbaImage>, // Preview precargada de imagen anterior
    thumbnail_next_cached: Option<RgbaImage>, // Thumbnail precargada de imagen siguiente
    thumbnail_prev_cached: Option<RgbaImage>, // Thumbnail precargada de imagen anterior
    
    // Control de memoria
    loaded_images: Vec<PathBuf>,              // Rutas de imágenes completamente cargadas
    max_cached_images: usize,                 // Límite de imágenes en memoria
}
```

### 2. Cargar lista de archivos (RF-29, RF-30)

En `Viewer::run`, después de inspeccionar el archivo inicial:

```rust
// 2. Cargar lista de archivos para navegar (RF-29/30)
let folder_listing = match FolderListing::from_path(&self.path) {
    Ok(listing) => {
        // RF-30: Orden natural tipo Explorador ya está implementado
        // RF-29: Solo archivos de imagen compatibles (ya hace esto)
        let current_idx = listing.current_index();
        Some(listing)
    }
    Err(error) => {
        error!("no se pudo listar la carpeta: {error}");
        None
    }
};

// 3. Determinar índice actual
let current_index = folder_listing.as_ref().and_then(|l| l.current_index().cloned());
```

### 3. Cargar picasa.ini, desktop.ini, 1mage.json

Nuevo módulo `metadata_loader.rs` o funciones en `files.rs`:

```rust
// Cargar .picasa.ini (RF-37/39/40/41)
fn load_picasa_ini(folder_path: &Path) -> Result<PicasaMetadata, io::Error> {
    let ini_path = folder_path.join(".picasa.ini");
    // Parsear archivo INI simple
    // Retornar leyenda, valoración, rotación, recorte, color por imagen
    // Si falla o no existe, retornar defaults
    Ok(PicasaMetadata::default())
}

// Cargar desktop.ini (RF-42/43/46/47)
fn load_desktop_ini(folder_path: &Path) -> Result<DesktopMetadata, io::Error> {
    let ini_path = folder_path.join("desktop.ini");
    // Leer LocalizedResourceName con expansión de variables %VAR%
    // Leer campo InfoTip
    // Si no existe o falla, retornar defaults
    Ok(DesktopMetadata::default())
}

// Cargar 1mage.json (RF-38/40/41)
fn load_1mage_json(folder_path: &Path) -> Result<1mageJson, io::Error> {
    let json_path = folder_path.join("1mage.json");
    // Leer JSON con ajustes por imagen (rotación, recorte, color, valoración, leyenda)
    // Si no existe, retornar defaults
    // Si está corrupto, ignorar y continuar (RF-41)
    Ok(1mageJson::default())
}
```

### 4. Cargar preview/thumbnail de vecinas (RF-34)

Después de tener `folder_listing` e `current_index`:

```rust
// 4. Cargar preview del anterior y siguiente (RF-34)
if let Some(listing) = &folder_listing {
    let total = listing.files().count();
    let current = current_index.unwrap_or(0);
    
    // Siguiente (RF-32)
    if current + 1 < total {
        let next_file = &listing.files()[current + 1];
        // Iniciar carga en background de preview/thumbnail
        load_neighbor_preview(next_file, /* es_next */ true, &config);
    }
    
    // Anterior (RF-33)
    if current > 0 {
        let prev_file = &listing.files()[current - 1];
        // Iniciar carga en background de preview/thumbnail
        load_neighbor_preview(prev_file, /* es_next */ false, &config);
    }
}
```

### 5. Cargar imágenes completas de vecinas (RF-34)

```rust
// 6. Cargar imagen completa del anterior y siguiente (RF-34)
fn load_neighbor_complete(file_info: &FileInfo, config: &AppConfig, image_sSender: Sender<LoadMessage>) {
    let config_clone = config.clone();
    let sender = image_sSender.clone();
    std::thread::spawn(move || {
        let loader = BackgroundImageLoader::new(&config_clone);
        // Usar begin_load pero solo para obtener la imagen completa
        // o decodificar directamente
        // El resultado se almacenará en estado temporario
    });
}
```

### 6. Generar thumbnails necesarios (RF-49/50/51)

```rust
// 7. Generar thumbnails necesarios para la galería (RF-49/50/51)
fn generate_folder_thumbnails(folder_path: &Path, config: &AppConfig) {
    // Solicitar thumbnails 64x64 de Windows para cada imagen
    // Guardarlos en caché para RF-49 (galería de miniaturas)
    // RF-51: Distinguir miniatura de imagen actual vs resto
}
```

### 7. Cargar previews de 5 anteriores y siguientes (RF-34 extensión)

```rust
// 8. Cargar previews de 5 anteriores y siguientes, en orden desde el actual
fn load_surrounding_previews(
    folder_listing: &FolderListing, 
    current_index: usize, 
    config: &AppConfig, 
    image_sSender: Sender<LoadMessage>
) {
    let total = folder_listing.files().count();
    
    // Cargar previews de hasta 5 imágenes siguientes
    let mut next_count = 0;
    for i in (current_index + 1)..std::cmp::min(current_index + 6, total) {
        let file = &folder_listing.files()[i];
        load_preview_in_background(file, &config, image_sSender.clone(), /* es_next */ true);
        next_count += 1;
        if next_count >= 5 { break; }
    }
    
    // Cargar previews de hasta 5 imágenes anteriores
    let mut prev_count = 0;
    for i (0..current_index).rev().take(5) {
        let file = &folder_listing.files()[i];
        load_preview_in_background(file, &config, image_sSender.clone(), /* es_next */ false);
        prev_count += 1;
        if prev_count >= 5 { break; }
    }
}
```

### 8. Control de memoria (RF-27, RF-28)

```rust
// 9. Mantener control de memoria utilizada para descargar lo que no hace falta
fn manage_memory(
    &mut self, 
    new_path: &Path, 
    max_cached: usize = 3
) {
    // RF-27: No hay límite automático de caché en esta spec
    // Pero sí controlamos qué mantenemos en memoria
    
    // Descargar imágenes que no son vecinas inmediatas
    // Mantener solo: imagen actual + vecinas inmediatas + máximo N otras
    
    let to_remove: Vec<&Path> = self.loaded_images
        .iter()
        .filter(|path| !es_vecina_inmediata(path, &new_path))
        .take(self.loaded_images.len() - max_cached)
        .collect();
    
    for path in to_remove {
        // Liberar memoria/decodificación costosa
        // Mantener solo thumbnail/preview en caché (RF-23/25/28)
        self.loaded_images.retain(|p| p != path);
    }
}
```

## Flujo Completo Ejecutado

```text
1. main.rs parse args → AppConfig + path imagen
2. Viewer::new(config, path)
3. Viewer::run():
   A. FileInfo::from_path(&path) - inspeccionar archivo
   B. Show window inmediatamente (UI responsive)
   C. FolderListing::from_path(&path) - listar imágenes carpeta (RF-29/30)
   D. current_index = posición actual en listado
   E. load_picasa_ini(folder) - metadatos por imagen (RF-37/39/40/41)
   F. load_desktop_ini(folder) - nombre localizado (RF-42/43/46/47)
   G. load_1mage_json(folder) - ajustes usuario (RF-38/40/41)
   H. background_loader.begin_load(&file_info, ...) - imagen actual (YA EXISTE)
   I. Iniciar precargas RF-34:
      - preview_next/prev en segundo plano
      - thumbnail_next/prev 64x64
      - imágenes completas vecinas en segundo plano
   J. load_surrounding_previews - 5 antes/después
   K. handle.run() - bucle de mensajes UI
   L. Al navegar (next/previous):
      - Usar preview_cached si existe (RF-35: desde caché primero)
      - Si no, cargar normal pero mostrar primer pintado rápido
      - RF-36: En extremos, mantener imagen actual
   M. manage_memory - control memoria (RF-27/28)
```

## Checklist de Validación

- [ ] `cargo test` pasa todos los tests
- [ ] `cargo clippy -- -D warnings` sin warnings nuevos
- [ ] `cargo fmt -- --check` formateo correcto
- [ ] Test manual: abrir carpeta con múltiples imágenes
  - [ ] Lista solo muestra archivos compatibles (RF-29)
  - [ ] Orden es nombre natural o explorer order (RF-30)
  - [ ] Navegar next/previous funciona correctamente (RF-32/33)
  - [ ] En primer/último elemento, se mantiene imagen actual (RF-36)
  - [ ] Precarga de next/prev es casi instantánea (RF-34)
  - [ ] Al navegar a imagen precargada, se muestra desde caché (RF-35)
- [ ] Test manual: .picasa.ini aplica leyenda/valoración/ajustes (RF-37/39/40/41)
- [ ] Test manual: desktop.ini muestra nombre localizado (RF-42/43)
- [ ] Test manual: 1mage.json tiene ajustes guardados (RF-38/40/41)
- [ ] Test manual: fallo de escritura en caché avisa pero no bloquea (RF-28)
- [ ] Test manual: memoria controlada, no se acumulan imágenes antiguas (RF-27)

## Orden de Prioridad de Implementación

1. **Fase 1 (esencial)**: FolderListing, current_index, navegación next/previous (RF-29/30/32/33/36)
2. **Fase 2 (crítico)**: Precargas RF-34 (preview/thumbnail vecinas en segundo plano)
3. **Fase 3 (metadatos)**: picasa.ini, desktop.ini, 1mage.json (RF-37 a RF-43)
4. **Fase 4 (experiencia)**: 5 previews vecinas, control memoria, galería thumbnails (RF-49-51, RF-34 extensión)

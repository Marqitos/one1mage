# Plan de Mejoras: Caché y Navegación (Spec 002)

## Objetivo

Alinear la implementación actual de caché y navegación con los requisitos de la spec 002, enfocándose en RF-23 a RF-36.

## Estado Actual vs. Objetivo

### RF-23: Caché totalmente funcional

- **Actual**: Preview regenerada solo al guardar, no proactivamente en uso
- **Objetivo**: Si la preview cacheada falta o está corrupta, regenerarla automáticamente en aperturas siguientes
- **Cambio**: Agregar verificación proactiva al inicio de `begin_load` - si `has_usable_cached_preview` falla, forzar regeneración

### RF-24: Miniatura cacheada

- **Actual**: Solicitud a caché Windows, pero sin manejo explícito de fallo
- **Objetivo**: Si Windows no proporciona miniatura, continuar sin ella (ya se hace, pero documentar)
- **Cambio**: Añadir logging explícito y fallback cuando `request_windows_thumbnail` retorna None

### RF-28: Fallo de escritura en caché

- **Actual**: Only warnings, sin flujo de control estructurado
- **Objetivo**: Si no se puede escribir en caché, mostrar aviso en registro y continuar sin caché
- **Cambio**: Estructurar el código para verificar resultado de `cache.save_preview/` `cache.save_thumbnail` y lanzar aviso consistente

### RF-30: Navegación por carpeta

- **Actual**: `FileInfo::sort` implementa orden natural, pero sin uso activo
- **Objetivo**: Cargar solo archivos de imagen compatibles, ordenarlos por nombre natural tipo Explorador
- **Cambio**: Verificar que `FolderInfo::get_images()` filtre y ordene correctamente; asegurar que RF-30 se cumpla en Viewer::run

### RF-32/33: Navegación siguiente/anterior

- **Actual**: Parcialmente soportada, sin lógica explícita de orden
- **Objetivo**: Botón siguiente mostrar siguiente imagen compatible; anterior mostrar anterior
- **Cambio**: Implementar lógica en el manejador de eventos que use el orden de `FolderInfo::get_images()` y mantenga posición actual en extremos (RF-36)

### RF-34: Precargado en segundo plano

- **Actual**: Lógica de cache existe pero no claramente atado a navegación
- **Objetivo**: Mientras visualiza imagen actual, precargar preview/miniatura de siguiente y anterior
- **Cambio**: En `Viewer::run`, al navegar, activar precarga en hilo separado de preview/minis de vecinas

### RF-35: Mostrar desde caché al navegar

- **Actual**: Mostrar desde caché primero, pero sin rastreo explícito
- **Objetivo**: Cuando navegue a imagen precargada, mostrar desde caché y luego sustituir con versión completa sin bloquear
- **Cambio**: El flujo `LoadMessage::Scaled` → `LoadMessage::Complete` ya soporta esto; asegurar que el UI maneje la transición suave

## Plan de Implementación

### Fase 1: Mejoras de Caché (RF-23, RF-24, RF-28)

#### 1.1 Verificación proactiva de preview cacheada (RF-23)

**Archivo**: `core/src/app/background_loader.rs`

Añadir al inicio del hilo de carga (después de calcular hash64k):

```rust
// Verificar si la preview cacheada es usable; si no, se regenerará
let cache = service.storage().cache();
let cache_usable = cache.has_usable_cached_preview(&hash64k, preview_width, preview_height);
if !cache_usable {
    debug!("Preview cacheada no usable, se regenerará automáticamente");
    // No se envía preview cacheada; el flujo continuará decodificando la original
}
```

#### 1.2 Manejo explícito de fallos en caché (RF-28)

**Archivo**: `core/src/app/background_loader.rs`

Rodear las operaciones de guardado con manejo estructurado:

```rust
// Guardar preview en caché
if let Err(error) = cache.save_preview(&full_hash, &preview) {
    warn!(
        "no se pudo guardar la vista previa de '{}': {error}",
        file_info.path().display()
    );
    // Continuar sin caché - la imagen se mostrará igualmente
}

// Guardar thumbnail
if let Some(thumb) = thumbnail_to_save
    && thumb.width == 64
    && thumb.height == 64
{
    if let Err(error) = cache.save_thumbnail(&full_hash, &thumb) {
        warn!(
            "no se pudo guardar la miniatura de '{}': {error}",
            file_info.path().display()
        );
        // Continuar sin miniatura - la imagen se mostrará igualmente
    }
}
```

### Fase 2: Mejoras de Navegación (RF-30, RF-32, RF-33, RF-34, RF-35)

#### 2.1 Orden natural de imágenes (RF-30)

**Archivo**: `core/src/app/background_loader.rs` y `core/src/app/viewer.rs`

Verificar que `FolderInfo::get_images()` filtre y ordene correctamente:

```rust
// En FolderInfo o models, asegurar que solo se carguen imágenes compatibles
// y estén ordenadas por nombre natural tipo Explorador
pub fn get_images(&self) -> Vec<PathBuf> {
    // Filtrar extensiones compatibles
    // Ordenar por nombre natural
    // Retornar solo rutas de archivo
}
```

#### 2.2 Lógica de navegación RF-32/33

**Archivo**: `core/src/app/viewer.rs` (eventos de botón)

Implementar Next/Previous usando el orden de `FolderInfo::get_images()`:

```rust
fn navigate_next(&mut self) {
    let images = self.folder_info.get_images();
    let current_idx = images.iter().position(|p| /* comparar con path actual */);
    match current_idx {
        Some(idx) if idx + 1 < images.len() => {
            // Cargar siguiente imagen: images[idx + 1]
        }
        _ => {
            // Mantener imagen actual (RF-36): en último elemento o sin vecinas
        }
    }
}

fn navigate_previous(&mut self) {
    let images = self.folder_info.get_images();
    let current_idx = images.iter().position(|p| /* comparar con path actual */);
    match current_idx {
        Some(idx) if idx > 0 => {
            // Cargar anterior imagen: images[idx - 1]
        }
        _ => {
            // Mantener imagen actual (RF-36): en primer elemento o sin vecinas
        }
    }
}
```

#### 2.3 Precargado en segundo plano (RF-34)

**Archivo**: `core/src/app/viewer.rs` y `core/src/app/background_loader.rs`

Al navegar a una imagen, activar precarga en hilo separado:

```rust
// En Viewer::run, después de cargar imagen actual:
// Precargar preview de siguiente imagen en segundo plano
let next_image_sender = handle.image_sender().clone();
let next_file_info = /* obtener siguiente de FolderInfo */;
let config = self.config.clone();
std::thread::spawn(move || {
    let loader = BackgroundImageLoader::new(&config);
    if let Some(file_info) = next_file_info {
        loader.begin_load(&file_info, preview_width, preview_height, hwnd, next_image_sender.clone());
    }
});

// Igual para imagen anterior
```

#### 2.4 Transición desde caché (RF-35)

**Archivo**: `core/src/app/background_loader.rs` (ya implementado en parte)

El flujo actual ya soporta RF-35:

1. Si hay candidate en BD con preview cacheada → enviarla como `LoadMessage::Scaled` (primer pintado)
2. Luego enviar `LoadMessage::Complete` con imagen decodificada completa
3. El UI muestra primero desde caché y sustituye después

**Verificar**: Asegurar que este flujo se active también cuando el usuario navega a una imagen ya vista (no solo primera apertura).

## Checklist de Validación

Después de implementar, verificar que:

- [ ] `cargo test` pasa todos los tests existentes
- [ ] `cargo clippy -- -D warnings` sin warnings
- [ ] `cargo fmt -- --check` formateo correcto
- [ ] Test manual: borrar caché y verificar que se regenera automáticamente al reabrir misma imagen (RF-23)
- [ ] Test manual: navegar next/previous entre imágenes de `tests/fixtures/` y verificar orden natural (RF-30)
- [ ] Test manual: verificar que al llegar al primer/último elemento, se mantiene imagen actual (RF-36)
- [ ] Test manual: navegar a imagen precargada y verificar que se muestra desde caché primero (RF-35)
- [ ] Verificar warnings en registro cuando falla escritura en caché (RF-28)

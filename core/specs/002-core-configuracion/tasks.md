# Tareas — Spec 002 (`002-core-configuracion`)

Tareas de <30 min, ordenadas por dependencia. Cada una con sus RF y una línea
"Hecho cuando:" verificable. Marcar con `[x]` al completar.

## Fase 1: CLI y configuración

- [x] T1. Parseo de argumentos de línea de comandos en `src/cli/mod.rs`:
  `--config`, `--lang`, `--log`, `--backend`, `--background`, `--verbose`,
  `--help` y el argumento posicional de imagen.
  `--config` acepta: ruta a archivo `config.json`, carpeta donde buscar
  `config.json` (se crea si no existe), o palabras clave
  `localappdata|appdata|programdata`. `--verbose` equivale a `--log=debug`.
  Usa `lexopt`. Eliminado `--force-software` (usar `--backend gdi`).
  Eliminado `--storage` (el storage deriva de la carpeta de config).
  (RF-1 a RF-10, RF-56, RF-58)
  Hecho cuando: tests de `cli::parse` con todas las opciones en cualquier
  orden, `--help` sin imagen, y argumento posicional primero en verde.

- [x] T1b. Resolución de storage desde carpeta de config en `src/cli/mod.rs`:
  `resolve_config_file` devuelve `(ConfigFile, Option<PathBuf>)` donde el
  segundo elemento es la carpeta de storage. Si `--config` es carpeta,
  esa carpeta es el storage; si es archivo, su carpeta contenedora;
  si búsqueda automática, carpeta donde está `config.json`; si no hay
  config, `LOCALAPPDATA\One1mage\`. Carpeta inexistente se intenta crear.
  (RF-1, RF-2, RF-7)
  Hecho cuando: tests de resolución de storage en verde.

- [x] T2. Carga de `config.json` y precedencia de valores en
  `src/app/app_config.rs`: CLI > archivo > defecto; resolución de idioma
  CLI > config > sistema > inglés; tolerancia a valores corruptos.
  `apply_precedence` recibe `config_storage_dir` como 4º parámetro.
  Eliminados `force_software` y `storage` de `CliConfigValues` y `ConfigFile`.
  (RF-1 a RF-4, RF-11 a RF-13)
  Hecho cuando: tests de carga de archivo, precedencia, valor corrupto
  ignorado con aviso en registro, y resolución de idioma en verde.

## Fase 2: Mensajes y registro

- [x] T3. ResourceManager con mensajes por clave en español e inglés en
  `src/app/resource_manager.rs`: fallback a inglés y a la propia clave.
  (RF-15 a RF-18)
  Hecho cuando: tests de obtención de mensaje por clave en es/en, clave
  ausente (fallback inglés), y clave inexistente (devuelve la clave) en verde.

- [x] T4. Registro: consola y log diario `AAAAMMDD.log` en la ruta de
  almacenamiento en `src/main.rs`; nivel `warn` por defecto.
  (RF-19 a RF-22)
  Hecho cuando: tests de escritura de log diario en verde.

- [x] T4-b. Log más exhaustivo de lo que va haciendo la aplicación:
  - Registro de configuración aplicada (idioma, backend, log_level, storage_path) en `AppService::new()`
  - Registro de backend seleccionado y sus fallbacks en `renderer_factory.rs` (reemplazando `println!` por `info!`/`warn!`)
  - Registro de fases de carga de imagen con duración en `background_loader.rs` (lectura, hash64K, hash completo, decodificación escalada/completa, preview, miniatura)
  - Registro de errores y avisos con su causa (ya existente, mejorado con contexto de ruta)
  - Registro de navegación entre imágenes (siguiente/anterior) — pendiente (T9)
  - Registro de lectura de metadatos de carpeta (.picasa.ini, 1mage.xml, desktop.ini) — pendiente (T11-T14)
  (RF-21)
  Hecho cuando: tests de cada tipo de log en verde.

## Fase 3: Caché

- [x] T5. Verificación proactiva de preview cacheada y regeneración si falta
  o está corrupta en `src/app/background_loader.rs`.
  (RF-23, RF-25, RF-26)
  Hecho cuando: test de preview cacheada corrupta se regenera automáticamente
  en verde.

- [x] T5b. Carga completa de imagen en segundo plano (`begin_load`) en
  `src/app/background_loader.rs`: lectura de prefijo (64K), hash 64K,
  búsqueda de candidato en BD, primer pintado desde caché o miniatura
  transitoria de Windows, decodificación escalada (preview), decodificación
  completa, hash completo, guardado en BD, guardado de preview y miniatura
  en caché. Todo en hilo separado con logging de tiempos por fase.
  (RF-23, RF-25, RF-26, RF-27, RF-28)
  Hecho cuando: test de carga completa con logging de fases en verde.

- [x] T6. Manejo explícito de fallos de escritura en caché: aviso en registro
  y continuar sin caché en `src/app/background_loader.rs` y
  `src/storage/file_system.rs`.
  (RF-28)
  Hecho cuando: test de fallo de escritura en caché no bloquea la imagen y
  deja aviso en registro en verde.

- [x] T7. Miniatura desde caché de Windows: continuar sin miniatura si Windows
  no la proporciona; logging explícito.
  (RF-24, RF-31)
  Hecho cuando: test de ausencia de miniatura de Windows no bloquea la imagen
  en verde.

## Fase 4: Navegación por carpeta

- [x] T8. Carga y orden de imágenes compatibles de la carpeta: solo extensiones
  soportadas, orden del Explorador si existe, fallback a nombre natural.
  (RF-29, RF-30)
  Hecho cuando: test de filtrado de imágenes y orden natural/Explorador en verde.

- [x] T8b. `FolderListing` en `src/files.rs`: `from_path` construye la lista
  ordenada, `current_index` posiciona la imagen actual, `next()`/`previous()`
  navegan con detención en extremos (RF-36). Tests de orden y navegación.
  (RF-29, RF-30, RF-31, RF-36)
  Hecho cuando: tests de `folder_listing_*` en verde.

- [x] T8c. **PLAN**: Estado de navegación en `src/app/viewer.rs` y
  presentación de galería en `src/window/win32.rs`. El listado/índice viven
  en el estado de navegación; las previews y completas residentes se
  administran en las capas de navegación/ventana, no como campos del
  `Viewer` propuesto en el borrador anterior.
  (RF-31, RF-34, RF-35, RF-49, RF-51)
  Hecho cuando: estado de navegación y galería integrados y compilan.

- [x] T9. Navegación siguiente/anterior con detención en extremos en
  `src/app/viewer.rs`.
  (RF-31 a RF-33, RF-36)
  Hecho cuando: test de next/previous, primera y última imagen se mantienen
  en verde.

- [x] T10. Precarga en segundo plano de preview y miniatura de vecinas
  (siguiente y anterior) en `src/app/viewer.rs` y
  `src/app/background_loader.rs`.
  - `begin_load_neighbor`: carga solo preview escalada (sin imagen completa),
    usa caché si existe, fallback a miniatura transitoria de Windows o
    decodificación escalada. Envía `LoadMessage::Scaled`.
  - `begin_load_gallery_thumb`: carga miniatura 64x64 (actual) o 40x40
    (vecinas), usa caché si existe, fallback a decodificación escalada.
    Envía `LoadMessage::GalleryThumb`.
  - Conectado en `Viewer::run`: al cargar imagen actual, lanza precargas
    de vecinas y galería.
  (RF-34, RF-35)
  Hecho cuando: test de precarga de vecinas y primer pintado desde caché en verde.

- [x] T10b. Precarga de imagen completa de vecinas (siguiente/anterior) en
  `src/app/viewer.rs`: cargar la completa de la imagen actual y mantener
  precargadas las completas de sus vecinas inmediatas, tanto al abrir como
  después de cada navegación. Al navegar, usar primero cualquier completa o
  preview residente en RAM; con completa no buscar el original de nuevo y con
  preview cargar el original omitiendo la preview persistida y miniatura de
  Windows. La completa conserva su resolución original; la muestra Direct2D
  según el zoom.
  Las cargas completas de vecinas comparten el limitador de precarga en
  segundo plano; la carga de la imagen actual conserva prioridad. La misma
  ruta de precarga se usa al abrir y al navegar con teclado o galería.
  (RF-34)
  Hecho cuando: test de navegación confirma mensajes `Complete` para la
  imagen destino y sus vecinas inmediatas. El límite/política de retención
  sigue en T10d.

- [x] T10c. **PLAN**: Precarga de previews en orden de navegación desde la
  imagen actual hacia afuera: prev, next, prev-1, next-1, prev-2, next-2...
  hasta precargar toda la carpeta o máximo 100 previews.
  (RF-34 extensión)
  Hecho cuando: test de precarga en orden de navegación en verde.

- [ ] T10d. Política de caché de imágenes completas residentes en RAM,
  implementada en `src/window/win32.rs`: máximo de 5 completas en total,
  incluyendo la actual y, cuando existan, las vecinas anterior y siguiente;
  los espacios restantes conservan imágenes vistas recientemente. Al
  navegar, priorizar actual > vecinas inmediatas > últimas vistas y desalojar
  primero las menos recientes que no sean actuales ni vecinas. Esta política
  es independiente de la caché persistente en disco, que RF-27 deja sin
  límite ni limpieza automática.
  Estado observado: `complete_cache` aún limita a 3 imágenes y 256 MiB y
  desaloja por distancia a la actual; no conserva explícitamente las últimas
  vistas.
  (RF-27, RF-28)
  Hecho cuando: tests verifican el máximo de 5, retención de actual/vecinas,
  selección de las últimas vistas y desalojo correcto.

- [x] T10e. **PLAN**: Manejo de navegación en `Viewer::run`: al recibir
  `navigate_receiver` (next/previous/gallery click), actualizar
  `current_index`, pintar primero completa o preview de `AppWindow` si
  reside en RAM; omitir toda carga actual si ya hay completa, y al haber solo
  preview cargar el original omitiendo fuentes de preview de disco/Windows.
  Sin acierto RAM, conservar el orden normal de búsqueda; lanzar nuevas
  precargas para nuevas vecinas.
  (RF-32, RF-33, RF-35, RF-36)
  Hecho cuando: test de navegación completa en verde.

## Fase 5: Metadatos de carpeta (.picasa.ini, 1mage.xml, desktop.ini)

- [x] T11. Lectura de `.picasa.ini` y `desktop.ini` por carpeta: metadatos
  por archivo como pares clave-valor genéricos (`HashMap<String, String>`),
  sin validación estricta de tipos. Claves/valores vacíos ignorados.
  (RF-37, RF-41, RF-42)
  Hecho cuando: test de lectura de `.picasa.ini` y `desktop.ini` en verde.

- [ ] T11b. **PLAN**: Lectura de `1mage.xml` por carpeta en `src/files.rs`:
  precedencia sobre `.picasa.ini`; guardado de cambios de usuario sin
  modificar el original. Formato XML con ajustes por imagen (rotación,
  recorte, color, valoración, leyenda). Si corrupto, ignorar y continuar
  (RF-41).
  (RF-38 a RF-41)
  Hecho cuando: test de `1mage.xml`, precedencia sobre `.picasa.ini`, y
  guardado de edición en verde.

- [x] T13. Lectura de `desktop.ini`: `LocalizedResourceName` con expansión de
  variables de entorno, `InfoTip`, nombre de carpeta en ventana.
  (RF-42, RF-43)
  Hecho cuando: test de lectura de `desktop.ini` y resolución de nombre
  localizado en verde.

- [x] T14. Identidad de carpeta y sección `[One1mage]` en `desktop.ini`:
  lectura de `folder_id` desde `[One1mage]`, persistencia al renombrar,
  no reasignar si el ID existe en otra ruta activa.
  (RF-46 a RF-48)
  Hecho cuando: test de lectura de `folder_id`, persistencia, y no
  reasignación en verde.

- [ ] T14b. **PLAN**: Optimización de carpeta para imágenes (RF-44, RF-45):
  si >50% archivos son imágenes compatibles y `FolderType` no es de
  imágenes, ofrecer opción; al aceptar, escribir `FolderType` en
  `desktop.ini` conservando resto. Si falla escritura, aviso en log.
  (RF-44, RF-45)
  Hecho cuando: test de optimización de carpeta en verde.

## Fase 6: Galería, zoom y fondo

- [x] T15. Galería de miniaturas (64×64) en el orden de navegación;
  distinguir imagen actual; carga en segundo plano sin bloquear.
  (RF-49 a RF-51)
  Hecho cuando: test de galería de miniaturas y distinción de imagen actual
  en verde.
  Progreso: carga de miniaturas en segundo plano implementada
  (begin_load_gallery_thumb en BackgroundImageLoader, conectado en
  Viewer::run, 3 tests nuevos). Renderizado de galería implementado
  (draw_gallery_strip en Direct2DRenderer, fondo #1D1D1D, imagen actual
  64×64 con borde, vecinas 40×40, todas las que caben). Clic en miniatura
  → navegación implementado (navigate_callback conectado en Viewer::run,
  gallery_current actualizado en WM_LBUTTONUP, renderer re-renderizado).

- [x] T15b. **PLAN**: Integración completa de galería en `Viewer::run`:
  - Al recibir `LoadMessage::GalleryThumb`, almacenar en `thumbnails`.
  - Renderizado ya implementado en `Direct2DRenderer::draw_gallery_strip`.
  - Clic en miniatura ya navega via `navigate_callback`.
  (RF-49, RF-50, RF-51)
  Hecho cuando: test de galería completa en verde.

- [x] T16. Zoom: aumento por pasos hasta 100 %, reducción hasta ajustar a
  ventana, restablecimiento a 100 %, desplazamiento al 100 %.
  (RF-52 a RF-55)
  Hecho cuando: test de zoom y desplazamiento en verde.
  Implementado: `ZoomState` (factor, offset_x, offset_y) en `Direct2DRenderer`;
  `image_destination_rect()` acepta zoom y offset; trait `Renderer` expone
  `set_zoom_factor()`, `zoom_in()`, `zoom_out()`, `reset_zoom()`, `pan()`,
  `zoom_factor()`. Constantes `ZOOM_STEP=1.14`, `MIN_ZOOM=0.1`, `MAX_ZOOM=10.0`.
  6 tests nuevos en `renderer/d2d.rs`.

- [x] T17. Fondo de ventana: negro semitransparente (defecto) o patrón de
  cuadros; parámetro `--background` y archivo de configuración.
  (RF-57, RF-58)
  Hecho cuando: test de fondo negro y cuadros en verde.
  Implementado: enum `Background { Black, Checkered }` en `renderer/mod.rs`;
  `draw_background()` en `d2d.rs` dibuja negro al 50 % opacidad o cuadros
  de 20 DIP al 50 % opacidad; trait `Renderer` expone `set_background()`
  y `background()`. `Direct2DRenderer` almacena `background: Background`.
  2 tests nuevos en `renderer/d2d.rs`.

## Fase 7: Ayuda y validación final

- [x] T18. Ayuda de línea de comandos `--help`: texto de uso del
  ResourceManager, termina sin abrir ventana ni msgbox.
  (RF-56)
  Hecho cuando: test de `--help` con y sin imagen en verde.
  Implementado: `HelpCommand` enum con variantes para cada opción
  (Config, Lang, Log, Backend, Background, None). `--help <opcion>`
  muestra ayuda detallada de esa opción; `--help` solo muestra la ayuda
  completa. Termina sin abrir ventana ni msgbox (RF-56). Claves
  `usage.help_*` añadidas a en.json y es.json. Eliminadas variantes
  `Storage` y `ForceSoftware` (opciones eliminadas).

- [ ] T19. Validación final: checklist RF a RF (1–58) con su test o
  comprobación manual registrada; `cargo test` + clippy + fmt en verde;
  demo manual (--lang en/es, --config válido y corrupto, log diario,
  navegación, .picasa.ini y 1mage.xml, desktop.ini, galería, zoom).
  (Todos)
  Hecho cuando: cada RF tiene evidencia registrada y la demo OK.

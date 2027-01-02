# Plan técnico — Spec 002 (Configuración, mensajes, registro, caché y navegación)

> Spec 002 aprobada. Las tareas están en `tasks.md`; no se escribe código hasta
> implementarlas una a una.

## Módulos afectados / nuevos

- `src/cli/mod.rs` — parseo de `--config`, `--lang`, `--log`, `--backend`,
  `--background`, `--help` y el argumento posicional de imagen; el storage
  deriva de la carpeta de configuración (RF-1 a RF-10, RF-56, RF-58).
- `src/app/app_config.rs` — carga de `config.json`, precedencia de valores
  (CLI > archivo > defecto), resolución de idioma (CLI > config > sistema >
  inglés), tolerancia a valores inválidos (RF-1 a RF-4, RF-11 a RF-13).
- `src/app/resource_manager.rs` — mensajes de usuario por clave en español
  e inglés, fallback a inglés y a la propia clave (RF-15 a RF-18).
- `src/app/background_loader.rs` — preview persistida, miniatura cacheada
  de Windows y carga completa original en segundo plano; logging y fallos de
  caché (RF-23 a RF-28, RF-34, RF-35).
- `src/app/viewer.rs` — navegación siguiente/anterior, galería de
  miniaturas, precarga de previews y estado de navegación (RF-29 a RF-36,
  RF-49 a RF-51).
- `src/window/win32.rs` — selección de completa/preview residente, gestión
  de la caché de completas y comunicación con el renderer.
- `src/storage/file_system.rs` — log diario `AAAAMMDD.log`, ruta de
  almacenamiento, lectura/escritura de caché (RF-19 a RF-22, RF-28).
- `src/database/mod.rs` y `src/database/sqlite.rs` — identidad de carpeta
  separada de sus archivos, actualización de ruta al mover/renombrar,
  sección `[One1mage]` en `desktop.ini` (RF-46 a RF-48).
- `src/files.rs` — lectura de `.picasa.ini` y `desktop.ini`; lectura,
  precedencia y escritura de `1mage.xml` siguen pendientes (RF-37 a RF-43).
- `src/shell/explorer.rs` — orden de la vista abierta del Explorador para
  la navegación (RF-30).
- `src/window/` — controles de navegación, galería y zoom especificados
  por comportamiento; fondo de ventana (RF-52 a RF-58).
- `src/display/` y `src/renderer/` — fondo negro semitransparente o patrón
  de cuadros (RF-57, RF-58).

## Modelo de datos

Migración de esquema v3 → v4:

- Tabla `folders` (nueva): identificador persistente (UUID v5 del SHA-256
  de la ruta física), ruta física actual, sección `[One1mage]` del
  `desktop.ini` asociado. Una carpeta es entidad propia separada de los
  archivos que contiene.
- Tabla `images`: gana columna `folder_id` (FK a `folders`) y mantiene
  `hash64k`, `file_size`, `mime_type`, `full_hash`, dimensiones y
  formato. Índice por `(folder_id, nombre)` para navegación ordenada.
- Tabla `folder_edits` (nueva): por carpeta e imagen, leyenda, valoración,
  rotación, recorte y color, leídos de `.picasa.ini` y sobrescritos por
  `1mage.xml` (RF-37 a RF-41).
- La información se calcula desde los bytes ya leídos y las dimensiones
  del frame WIC, sin releer el archivo.

## Decisiones técnicas

- **Precedencia CLI > archivo > defecto** en vez de un único origen: el
  usuario puede sobrescribir valor a valor sin duplicar toda la
  configuración (RF-3).
- **Idioma del sistema como tercer escalón** (entre archivo e inglés) en
  vez de ir directo a inglés: respeta el entorno del usuario sin tocar
  código (RF-3, RF-17).
- **Log diario por fecha local** en vez de rotación por tamaño: simple,
  sin dependencias adicionales, y el nombre `AAAAMMDD.log` es predecible
  (RF-19).
- **Preview en PBGRA8 crudo** (reutilizando la decisión de la spec 001):
  envolver el buffer crudo cuesta ~1 ms frente a 7–12 ms de PNG/JPEG.
- **Miniatura de 64×64 solo desde la caché de Windows** (`SIIGBF_THUMBNAILONLY | SIIGBF_INCACHEONLY`): no se pide generación, si no está se continúa sin ella (RF-24, RF-31).
- **Orden de origen al navegar**: completa residente en RAM, preview residente
  en RAM, preview persistida asociada a candidata por hash parcial, miniatura
  cacheada de Windows y, por último, original. La preview persistida puede
  pintarse provisionalmente: el hash completo se verifica después y un
  mismatch debe reemplazarla. La miniatura de Windows se solicita a 1024 px
  y se escala al tamaño de preview; la completa se mantiene a resolución
  original y Direct2D la ajusta al zoom vigente.
- **Caché de completas residente**: objetivo máximo de 5 imágenes en RAM,
  priorizando la actual y sus vecinas inmediatas; los espacios restantes se
  reservan para imágenes vistas recientemente. La caché persistente en disco
  sigue sin límite ni limpieza automática (RF-27). La implementación actual
  aún limita la caché residente a 3 imágenes y 256 MiB.
- **Identidad de carpeta separada de sus archivos** en vez de clave por
  ruta: renombrar o mover la carpeta actualiza una única ruta registrada
  (RF-47).
- **Precedencia `1mage.xml` sobre `.picasa.ini`** para el mismo dato: el
  usuario puede corregir lo que Picasa definió sin tocar el original
  (RF-39).
- **No se crea `desktop.ini` solo para guardar el identificador**: si no
  existe, no se añade la sección `[One1mage]` (RF-46).
- **Aspecto de UI definido en `core/docs/ui/`** por separado: esta spec
  especifica solo el comportamiento de controles de navegación, galería
  y zoom (duda abierta resuelta).

## Estrategia de tests

- Unitarios de `app_config`: carga de `config.json`, precedencia de
  valores, tolerancia a valores corruptos, resolución de idioma.
- Unitarios de `resource_manager`: mensajes por clave en es/en, fallback
  a inglés y a la propia clave.
- Unitarios de `storage/file_system`: log diario, escritura de caché,
  manejo de fallo de escritura.
- Integración de `background_loader`: preview cacheada corrupta se
  regenera, fallo de escritura no bloquea, precarga de vecinas.
- Integración de `window`: comprobar precedencia completa RAM > preview RAM >
  preview persistida > miniatura Windows > original, dimensiones originales
  de la completa y retención/evicción de un máximo de 5 completas.
- Integración de `viewer`: navegación next/previous con orden del
  Explorador, detención en extremos, galería de miniaturas, zoom.
- Integración de `files`: lectura de `.picasa.ini` y `1mage.xml`,
  precedencia de `1mage.xml`, valores corruptos ignorados.
- Integración de `database`: identidad de carpeta, actualización de ruta
  al mover/renombrar, sección `[One1mage]`.
- El resto de `cargo test`/`clippy`/`fmt` como puerta habitual; la
  validación final recorre RF a RF.

## Cobertura de requisitos

| Parte | RF |
| --- | --- |
| CLI y parseo de argumentos | RF-1 a RF-10, RF-56, RF-58 |
| Carga de config.json y precedencia | RF-1 a RF-4, RF-11 a RF-13 |
| Mensajes por clave (ResourceManager) | RF-15 a RF-18 |
| Registro (consola + log diario) | RF-19 a RF-22 |
| Caché de preview y miniatura | RF-23 a RF-28 |
| Navegación por carpeta | RF-29 a RF-36 |
| .picasa.ini y 1mage.xml | RF-37 a RF-41 |
| desktop.ini y metadatos de carpeta | RF-42 a RF-48 |
| Galería de miniaturas | RF-49 a RF-51 |
| Zoom y desplazamiento | RF-52 a RF-55 |
| Ayuda de línea de comandos | RF-56 |
| Fondo de ventana | RF-57, RF-58 |

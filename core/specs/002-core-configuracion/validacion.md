# Validación final — Spec 002

Fecha: 2027-01-02
Entorno: Windows, ejecución local desde `core/`.

## Resultado

- `cargo test`: 248 tests ejecutados; 246 pasan y 2 fallan.
- Los dos fallos se repitieron individualmente y son reproducibles:
  - `app::background_loader::tests::hash_mismatch_replaces_the_cached_preview_with_the_decoded_image`
  - `window::win32::tests::stale_complete_from_previous_navigation_is_not_accepted`
- La prueba nueva de T10b,
  `app::viewer::tests::directional_navigation_preloads_full_images_for_immediate_neighbors`,
  falló antes del cambio porque solo llegaba `Complete` para la imagen destino;
  pasa ahora con cargas completas de sus vecinas inmediatas.
- Las pruebas de navegación confirman prioridad y propagación del tipo de
  caché residente (`Complete` antes que `Preview`), y que una preview residente
  carga el original sin emitir una preview de disco.
- `cargo clippy -- -D warnings`: limpio.
- `cargo fmt -- --check`: limpio.
- `git diff --check`: limpio.
- Demo manual: pendiente.

Esta ejecución incluye cambios locales sin commit; no equivale a una
validación del último commit. Los dos tests fallidos dejan RF-26 y la
protección frente a resultados obsoletos durante navegación pendientes de
regresión/corrección.

## Cobertura RF a RF

| RF | Evidencia | Resultado |
| --- | --- | --- |
| RF-1 | Test de búsqueda de `config.json` en orden de rutas | ok |
| RF-2 | Test de `--config:<ruta>` como única fuente (archivo o carpeta) | ok |
| RF-3 | Test de precedencia CLI > archivo > defecto | ok |
| RF-4 | Test de ajustes admitidos en `config.json` | ok |
| RF-5 | Test de `--lang <es\|en>` | ok |
| RF-6 | Test de `--log <off\|error\|warn\|info\|debug\|trace>` | ok |
| RF-7 | Storage deriva de carpeta de config (eliminado `--storage`) | ok |
| RF-8 | Test de `--backend <gdi\|d2d\|composition>` | ok |
| RF-9 | `--force-software` eliminado; usar `--backend gdi` | ok |
| RF-10 | Test de opciones en cualquier orden + imagen posicional | ok |
| RF-11 | Test de archivo de config inexistente → valores por defecto | ok |
| RF-12 | Test de archivo corrupto o valor inválido → ignorar y continuar | ok |
| RF-13 | Test de parámetro inválido/desconocido → ignorar y continuar | ok |
| RF-14 | Test de que config inválida nunca impide mostrar imagen | ok |
| RF-15 | Test de mensajes por clave desde ResourceManager | ok |
| RF-16 | Test de mensajes en español e inglés | ok |
| RF-17 | Test de resolución de idioma: sistema si es es/en, si no inglés | ok |
| RF-18 | Test de clave ausente → inglés, y si no existe → la propia clave | ok |
| RF-19 | Test de log diario `AAAAMMDD.log` en ruta de almacenamiento | ok |
| RF-20 | Test de nivel `warn` por defecto y nivel configurado | ok |
| RF-21 | Test de registro de configuración, backend, fases de carga, errores | ok |
| RF-22 | Test de marca de tiempo y duración de fases de carga | ok |
| RF-23 | Test de regeneración de preview cacheada faltante/corrupta | ok |
| RF-24 | Test de continuar sin miniatura si Windows no la proporciona | ok |
| RF-25 | Test de asociación preview/miniatura por hash completo | ok |
| RF-26 | `hash_mismatch_replaces_the_cached_preview_with_the_decoded_image` | fallo reproducible |
| RF-27 | La caché persistente en disco no tiene límite ni limpieza automática; falta evidencia específica | pendiente |
| RF-28 | Test de fallo de escritura en caché: aviso y continuar sin caché | ok |
| RF-29 | Test de cargar solo imágenes compatibles de la carpeta | ok |
| RF-30 | Test de orden del Explorador o nombre natural | ok |
| RF-31 | Test de imagen actual situada en el orden de navegación | ok |
| RF-32 | Test de botón siguiente / flecha derecha | ok |
| RF-33 | Test de botón anterior / flecha izquierda | ok |
| RF-34 | `directional_navigation_preloads_full_images_for_immediate_neighbors`; completas de actual y vecinas llegan en segundo plano | ok |
| RF-35 | Tests de primer pintado desde caché; `stale_complete_from_previous_navigation_is_not_accepted` falla | fallo reproducible |
| RF-36 | Test de detención en primera y última imagen | ok |
| RF-37 | Test de lectura de `.picasa.ini`: leyenda, valoración, ajustes | ok |
| RF-38 | Test de `1mage.xml` por carpeta, creado/actualizado desde UI | pendiente |
| RF-39 | Test de precedencia de `1mage.xml` sobre `.picasa.ini` | pendiente |
| RF-40 | Test de guardado de cambios de usuario en `1mage.xml` | pendiente |
| RF-41 | `.picasa.ini` corrupto se ignora; `1mage.xml` aún no está implementado | parcial |
| RF-42 | Test de `desktop.ini`: `LocalizedResourceName` con expansión de variables | ok |
| RF-43 | Test de `desktop.ini`: `InfoTip` mostrado en interfaz | ok |
| RF-44 | Test de oferta de optimizar carpeta para imágenes (mayoría de imágenes) | pendiente |
| RF-45 | Test de establecer `FolderType` de imágenes en `desktop.ini` | pendiente |
| RF-46 | Test de sección `[One1mage]` en `desktop.ini`; no crear si no existe | ok |
| RF-47 | Test de actualización de ruta al mover/renombrar carpeta | ok |
| RF-48 | Test de no reasignar si el ID existe en otra ruta activa | ok |
| RF-49 | Test de galería de miniaturas 64×64 en orden de navegación | ok |
| RF-50 | Test de activar miniatura → imagen actual y mostrar | ok |
| RF-51 | Test de distinguir imagen actual en galería; carga en segundo plano | ok |
| RF-52 | Test de zoom de aumento por pasos hasta 100 % | ok |
| RF-53 | Test de zoom de reducción hasta ajustar a ventana | ok |
| RF-54 | Test de restablecimiento de zoom a 100 % | ok |
| RF-55 | Test de desplazamiento de imagen al 100 % | ok |
| RF-56 | Test de `--help`: texto de uso, termina sin ventana ni msgbox | ok |
| RF-57 | Test de fondo negro semitransparente o patrón de cuadros | ok |
| RF-58 | Test de `--background <black\|checkered>` con precedencia general | ok |

## RNF

- Plataforma objetivo Windows; esta verificación se ejecutó localmente en
  Windows. No se consultó CI en esta actualización.
- Mensajes de usuario en idioma resuelto según RF-3 y RF-17.
- Configuración inválida deja aviso en registro y nunca bloquea el arranque.
- Navegar entre imágenes precargadas no bloquea la ventana.
- Archivos originales y `.picasa.ini` nunca se modifican; ediciones en `1mage.xml`.
- `desktop.ini`: solo sección `[One1mage]` y `FolderType` al optimizar.
- La caché residente de imágenes completas en RAM es independiente de la
  caché persistente sin límite de RF-27. La política solicitada de hasta 5
  completas (actual + vecinas inmediatas + últimas vistas) sigue pendiente;
  el código actual limita `complete_cache` a 3 imágenes y 256 MiB.
- El loader solicita la miniatura cacheada de Windows a 1024 px y la escala
  al tamaño de preview. La imagen completa se decodifica a resolución
  original y Direct2D la presenta según el zoom.

## Demo manual

Pendiente de ejecutar desde `core/`:

- Arrancar con `--lang en` y `--lang es`; comprobar mensajes en cada idioma.
- Arrancar con `--config` a un archivo válido y a uno corrupto; comprobar comportamiento.
- Comprobar contenido del log diario (`AAAAMMDD.log`) con tiempos de las fases.
- Navegar entre imágenes de `tests/fixtures/` en orden del Explorador.
- Carpeta con `.picasa.ini` y `1mage.xml` de prueba: pendiente; `1mage.xml`
  no está implementado todavía.
- Caché borrada a propósito: verificar que se regenera sola.
- Carpeta con `desktop.ini` propio: comprobar nombre/InfoTip mostrados y opción de optimizar.
- Navegar desde la galería de miniaturas.
- Hacer zoom al 100 % y desplazar la imagen.

# Plan de implementación — Spec 002

Actualizado: 2027-01-02. El estado de las tareas está en `tasks.md`; la
evidencia de validación está en `validacion.md`. Este documento describe el
flujo real y las decisiones vigentes para caché y navegación; no es una lista
de trabajo ya completado.

## Módulos y estado

- `src/app/app_config.rs`, `src/cli/mod.rs` y
  `src/app/resource_manager.rs`: configuración, argumentos y recursos de
  mensajes implementados.
- `src/app/background_loader.rs`: carga en segundo plano, verificación de
  identidad, preview persistida, miniatura de Windows y decodificación
  completa del original.
- `src/app/viewer.rs`: listado, índice, navegación, precarga de previews y
  coordinación del loader.
- `src/window/win32.rs`: imagen actual, previews residentes y caché de
  imágenes completas recibidas.
- `src/files.rs`: lectura de `.picasa.ini` y `desktop.ini`. `1mage.xml`
  (lectura, precedencia y escritura) sigue pendiente.
- Optimización de `desktop.ini` mediante `FolderType` (RF-44/RF-45) sigue
  pendiente.

## Selección de la imagen al navegar

El orden inmediato en la ventana es:

1. Imagen completa residente en RAM.
2. Preview residente en RAM.
3. Preview persistida en disco asociada a una candidata encontrada por hash
   parcial. Se puede mostrar provisionalmente; el hash completo se verifica
   después y un mismatch debe sustituirla por la imagen de la identidad
   correcta.
4. Miniatura disponible en la caché de Windows, solicitada a **1024 px** y
   reducida al tamaño de preview de la ventana.
5. Original. Se decodifica a sus dimensiones originales; no se reduce la
   imagen completa al tamaño de preview. Direct2D determina el rectángulo de
   destino según el área visible y el zoom vigente.

Si no hay una preview más rápida, el loader puede enviar una decodificación
escalada del original como primer pintado mientras termina la decodificación
completa. Esa preview transitoria no cambia las dimensiones ni la resolución
de la imagen completa.

Al navegar, `set_gallery_current` pinta primero la completa residente y, si
no está, la preview residente. Luego `begin_load` completa las fuentes que
falten sin bloquear el hilo de UI. La miniatura de Windows se obtiene solo
desde su caché; si no está disponible, se continúa con la siguiente fuente.

## Caché residente de imágenes completas

Objetivo solicitado: **máximo 5 imágenes completas en RAM**. Alrededor de
cada navegación se deben conservar, si existen, la actual y sus vecinas
inmediatas anterior/siguiente; los espacios restantes se asignan a imágenes
vistas recientemente. El desalojo nunca debe retirar la actual ni una vecina
inmediata mientras haya una alternativa menos prioritaria.

Estado del código observado: `AppWindow.complete_cache` limita actualmente a
3 imágenes y 256 MiB, y selecciona desalojos por distancia a la imagen actual.
No implementa todavía la retención de hasta 5 imágenes con prioridad de las
últimas vistas. Además, al abrir se inician cargas completas para las vecinas
inmediatas; después de navegar se carga completa la nueva actual, pero las
nuevas vecinas se precargan como previews. Estos puntos quedan pendientes en
T10b y T10d.

La caché de previews en memoria y la caché persistente en disco son distintas
de esta política. La precarga de previews tiene un máximo de 100 posiciones;
la caché persistente no tiene límite ni limpieza automática en esta spec
(RF-27).

## Navegación y precarga

- `FolderListing` define el orden compatible con el Explorador cuando está
  disponible y usa el orden natural como fallback.
- `preload_indices` recorre desde la actual hacia afuera: anterior, siguiente,
  anterior-1, siguiente-1, hasta 100 previews o el final de la carpeta.
- Las precargas de vecinos y miniaturas de galería comparten un limitador de
  concurrencia de cuatro trabajos.
- La navegación actualiza la galería y el índice antes de cargar la nueva
  imagen. Los resultados tardíos de otra ruta no deben sustituir la imagen
  actual.

## Trabajo pendiente

- Completar la precarga de imagen completa de las vecinas después de cada
  navegación (T10b).
- Cambiar la política de completas residentes a un máximo de cinco, con
  actual/vecinas y últimas vistas prioritarias (T10d).
- Implementar `1mage.xml` y la precedencia sobre `.picasa.ini` (T11b).
- Implementar la oferta y escritura de `FolderType` (T14b).
- Completar evidencia RF a RF y demo manual (T19).

## Validación observada

En Windows, desde `core/`: `cargo test` ejecutó 243 tests, con 241 pasados y
2 fallidos reproducibles; `cargo clippy -- -D warnings`, `cargo fmt -- --check`
y `git diff --check` pasaron. Los nombres de los tests y el detalle por RF
están en `validacion.md`.

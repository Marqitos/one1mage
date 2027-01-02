# Caché y navegación — decisiones vigentes

Actualizado: 2027-01-02. El código vive en `src/app/background_loader.rs`,
`src/app/viewer.rs` y `src/window/win32.rs`. El avance por tarea y la
validación están en `tasks.md` y `validacion.md`.

## Orden de búsqueda para mostrar una imagen

Al navegar a una ruta, usar las fuentes en este orden:

1. Imagen completa ya residente en RAM.
2. Preview ya residente en RAM, si no hay completa.
3. Preview persistida en disco asociada a una candidata encontrada por hash
   parcial. Puede pintarse provisionalmente; el hash completo se verifica
   después y un mismatch debe reemplazarla por la identidad correcta.
4. Miniatura de Windows, si las fuentes anteriores no están disponibles.
   Solicitarla a **1024 px** para conservar detalle en ventanas grandes y
   reducirla al tamaño de preview de la ventana.
5. Original. Decodificarlo a resolución nativa; no escalar la imagen completa
   a las dimensiones de preview. Direct2D la presenta con el zoom vigente.

El loader puede enviar una preview escalada del original para el primer
pintado mientras termina la decodificación completa. La completa se mantiene
sin escalar y queda disponible para el zoom. La miniatura de Windows es
cache-only; si no existe, el flujo no debe fallar ni bloquear la imagen.

## Imágenes completas residentes

La caché de completas debe conservar como máximo **5 imágenes en total**:

- siempre la imagen actual;
- las vecinas inmediata anterior y siguiente, cuando existan;
- los espacios restantes para las imágenes vistas más recientemente.

Al cambiar la actual, ajustar las prioridades y desalojar primero las
completas menos recientes que no sean la actual ni una vecina inmediata. Esta
caché de RAM no es la caché persistente de disco de RF-27: el límite no debe
introducir limpieza ni límite de tamaño para la caché persistente.

## Estado actual y brecha

- La ventana consulta primero `complete_cache` y después `previews`.
- `begin_load` intenta una preview persistida antes de Windows; después
  solicita la miniatura de Windows a 1024 px y la escala a preview.
- La carga completa usa `decode_full`, conservando las dimensiones originales.
- La caché actual de completas está limitada a 3 imágenes y 256 MiB, con
  desalojo por distancia a la actual; la política de 5 y recencia aún no está
  implementada.
- En el arranque se lanzan cargas completas de las vecinas inmediatas. Tras
  navegar, se carga completa la nueva actual y se precargan previews de las
  vecinas; mantener sus completas en RAM queda pendiente.
- La precarga de previews llega hasta 100 posiciones desde la actual y los
  trabajos de vecino/galería se limitan a cuatro concurrentes.

## Tareas relacionadas

- **T10b:** cargar completa actual y completas de vecinas inmediatas tanto al
  abrir como después de cada navegación.
- **T10c:** previews en orden de navegación, hasta 100.
- **T10d:** límite de cinco completas, prioridad actual/vecinas y retención de
  las últimas vistas.
- **T10e:** cambiar imagen actual, mostrar caché residente y continuar carga
  sin bloquear UI.

El original conserva resolución completa; Direct2D calcula su tamaño de
destino a partir del zoom. No se debe escalar el original completo para
insertarlo en `complete_cache`.

# Caché y navegación — decisiones vigentes

Actualizado: 2027-01-02. El código vive en `src/app/background_loader.rs`,
`src/app/viewer.rs` y `src/window/win32.rs`. El avance por tarea y la
validación están en `tasks.md` y `validacion.md`.

## Orden de búsqueda para mostrar una imagen

Al navegar a una ruta, usar las fuentes en este orden:

1. Imagen completa ya residente en RAM.
2. Preview ya residente en RAM, si no hay completa.
3. Solo si no hay imagen residente, preview persistida en disco asociada a una
   candidata encontrada por hash parcial. Puede pintarse provisionalmente; el
   hash completo se verifica después y un mismatch debe reemplazarla por la
   identidad correcta.
4. Solo si no hay imagen residente ni preview persistida, miniatura de Windows.
   Solicitarla a **1024 px** para conservar detalle en ventanas grandes y
   reducirla al tamaño de preview de la ventana.
5. Original. Decodificarlo a resolución nativa; no escalar la imagen completa
   a las dimensiones de preview. Direct2D la presenta con el zoom vigente.

El loader puede enviar una preview escalada del original para el primer
pintado mientras termina la decodificación completa. La completa se mantiene
sin escalar y queda disponible para el zoom. La miniatura de Windows es
cache-only; si no existe, el flujo no debe fallar ni bloquear la imagen.

Al navegar, la ventana informa al coordinador si pintó una completa residente,
una preview residente o ninguna. Con completa residente no se carga de nuevo el
archivo actual; con preview residente se decodifica el original en segundo
plano sin consultar preview persistida ni miniatura transitoria. Solo sin
acierto RAM se sigue la búsqueda normal en disco y Windows. La precarga de
vecinas continúa en todos los casos.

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

- La ventana consulta primero `complete_cache` y después `previews`; el tipo de
  acierto se propaga al loader para evitar búsquedas de disco innecesarias.
- Con acierto RAM-preview, `begin_load_original` omite preview persistida y
  miniatura de Windows; sin acierto RAM, `begin_load` intenta preview
  persistida y luego miniatura Windows a 1024 px, escalada a preview.
- La carga completa usa `decode_full`, conservando las dimensiones originales.
- La caché actual de completas está limitada a 3 imágenes y 256 MiB, con
  desalojo por distancia a la actual; la política de 5 y recencia aún no está
  implementada.
- Al abrir y navegar con teclado o galería, se lanzan cargas completas para
  la actual y sus vecinas inmediatas. Las cargas completas de vecinas usan el
  limitador compartido de precargas; la actual conserva prioridad.
- La precarga de previews llega hasta 100 posiciones desde la actual y los
  trabajos de vecino/galería se limitan a cuatro concurrentes.

## Tareas relacionadas

- **T10b (completada):** cargar completa actual y completas de vecinas
  inmediatas al abrir y después de cada navegación; respetar primero el
  resultado de las cachés residentes al navegar.
- **T10c:** previews en orden de navegación, hasta 100.
- **T10d:** límite de cinco completas, prioridad actual/vecinas y retención de
  las últimas vistas.
- **T10e:** cambiar imagen actual, mostrar caché residente y continuar carga
  sin bloquear UI.

El original conserva resolución completa; Direct2D calcula su tamaño de
destino a partir del zoom. No se debe escalar el original completo para
insertarlo en `complete_cache`.

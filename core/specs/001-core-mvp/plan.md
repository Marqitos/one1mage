# Plan técnico — Spec 001 (Core MVP)

> Spec 001 aprobada el 2026-12-26. Las tareas están en `tasks.md`; no se
> escribe código hasta implementarlas una a una.

## Pipeline de carga adoptado (decisión)

**Principio rector de velocidad:** el tiempo hasta que el usuario ve la
imagen debe ser casi instantáneo. Cuando exista preview cacheada, se pinta
esa (PBGRA8, del tamaño del área visible) antes que nada —la decodificación
de la imagen completa y la verificación ocurren después, en segundo
plano—. Lectura del archivo en dos fases dentro de una sola pasada
(primeros 64 KB, lookup y resto después), sin releer ningún byte:

1. **Prefiltro por hash64K (~0,2 ms):** se calcula el SHA-256 de los
   primeros 64 KB y se buscan candidatos en la BD por
   `(tamaño, hash64K, formato)`. Sin candidato, el archivo es seguro
   distinto o nuevo. Con candidato, la identidad es solo probable:
   nunca se da por válida sin el paso 3, pero su vista previa cacheada
   —generada al tamaño del área visible, así que al mostrarla la imagen
   parece ya completamente abierta— se muestra ya como primer pintado
   mientras se decodifica el original y se verifica el hash (RF-26). Sin
   preview cacheada, una preview transitoria de 256×256 solicitada a
   Windows (solo su caché) ocupa ese primer pintado (RF-30); la
   miniatura de 64×64 no se usa en la vista principal, sino en las
   cajas de la galería de navegación (spec 002). La decodificación completa solo
   llega a notarse si el área visible crece más que la preview pintada.
   Tras el lookup se lee el resto del archivo hasta completar los bytes
   en memoria, sin volver a leer los primeros 64 KB.
2. **Decodificación + hash completo en paralelo:** un hilo decodifica con
   WIC (pasos 3 y 4) mientras otro calcula el SHA-256 completo. El
   resultado del paso 1 decide además si, existiendo preview cacheada del
   candidato, puede pintarse mientras se verifica.
3. **Primer pintado:** WIC decodifica desde un stream en memoria con
   `IWICBitmapSourceTransform` al tamaño de preview más cercano soportado;
   esa imagen escalada se envía a la UI y sustituye al indicador de carga.
4. **Imagen completa:** WIC decodifica el frame entero a RGBA a
   resolución original y la envía; la UI reemplaza el primer pintado sin
   reiniciar la aplicación y **retiene la imagen completa** (sin reducir)
   para poder mostrarla luego al 100 % sin releer ni redecodificar el
   archivo (RF-36). Coste a vigilar: 4 bytes/px retenidos (p. ej. ~96 MB
   en un 6000×4000), a medir en los benchmarks de la T11.
5. **Reconciliación y caché:** si el hash completo coincide con el
   candidato, la entrada se reutiliza y cualquier pintado cacheado queda
   confirmado; si no coincide, la imagen real decodificada sustituye a
   lo cacheado (RF-28) y no se toca la caché del candidato. Verificada
   la identidad (nueva o confirmada): se guarda la asociación
   `(tamaño, hash64K, formato)` → hash completo/dimensiones (RF-32), se
   genera la vista previa al tamaño del área disponible en
   `cache/<2 primeros del hash>/<W>x<H>/<resto del hash>.bgra` (PBGRA8
   crudo; las dimensiones van en el directorio) o se reutiliza una cacheada que la cubra sin superar su
   superficie en más del 15 % (RF-27/RF-33), y se solicita la miniatura
   a la API de Windows (`IShellItemImageFactory`, 64×64, flags
   `SIIGBF_THUMBNAILONLY | SIIGBF_INCACHEONLY`: solo si ya está en la
   caché de Windows, sin pedir que se genere) extrayendo sus bits con
   `GetDIBits` (32bpp): si mide 64×64 se guarda como PBGRA crudo en
   `cache/<hash>/thumb/<resto>.pbgra` (tamaño fijo: sin dimensiones en
   el nombre); si mide menos, no se guarda (podrá mostrarse en su caja
   de la galería, spec 002) (RF-29/RF-35). Si Windows no la
   proporciona, se continúa sin miniatura (RF-31).

Errores: si el decoder WIC no puede abrir el frame o copiar los píxeles
(extensión no soportada o contenido no decodificable), el loader emite el
mensaje de formato inválido y la UI muestra el texto correspondiente
(RF-11/RF-12), sin `unwrap()` en el hilo de carga.

## Módulos afectados / nuevos

- `src/wic.rs` (nuevo) — decodificación WIC desde memoria:
  `decode_scaled(bytes, max_w, max_h) -> Result<RgbaImage>` (transform),
  `decode_full(bytes) -> Result<(RgbaImage, width, height)>`; conversión
  del buffer nativo del transform (JPEG: BGR) a RGBA. Reutiliza las
  garantías ya medidas en `benches/wic_carga.rs`.
- `src/app/background_loader.rs` — lee el archivo una sola vez
  (`fs::read`), lanza el hash en paralelo, envía escalada y completa por
  el canal, y mapea errores a formato inválido. Antes de decodificar,
  consulta el candidato por hash64K y emite su preview o miniatura
  cacheada si existen (RF-26/RF-30).
- `src/app/viewer.rs` / `src/window/` — el canal pasa de `RgbaImage` a un
  mensaje con variantes (escalada / completa / formato inválido); la
  ventana muestra el indicador de carga hasta el primer pintado y el
  texto de formato inválido si llega ese mensaje.
- `src/renderer/d2d.rs` — sin cambios de pipeline: sigue recibiendo
  `RgbaImage` (primero la escalada, después la completa).
- `src/files.rs` — corrección de la ruta sin carpeta (RF-23): resolver
  contra el directorio actual en vez de `unwrap()` sobre el padre.
- `src/display/mod.rs` — el fallback GDI debe dibujar de verdad (hoy
  `render` solo imprime); RF-21 no se cumple con el stub actual.
- `src/display/renderer_factory.rs` — el paso «Direct2D sin
  DirectComposition» debe crear un renderer sin composición real (hoy
  repite la misma llamada que el paso con composición).
- `src/storage/mod.rs` — generación y carga de la preview como PBGRA8
  crudo (`<shard>/<W>x<H>/<resto del hash>.bgra`, dimensiones en el
  directorio)
  reutilizando el escalado WIC en vez de reabrir el original, búsqueda de
  preview reutilizable dentro del margen del 15 % (RF-33), y miniatura
  solicitada a la API de Windows (`IShellItemImageFactory`, 64×64),
  extraída del `HBITMAP` con `GetDIBits` y guardada como PBGRA crudo
  (el handle no es serializable a disco tal cual).

## Modelo de datos

Migración de esquema v2 → v3: la tabla `images` gana la columna
`hash64k` y un índice por `(file_size, hash64k, mime_type)` para el
lookup del paso 1. Solo se persiste la asociación mínima necesaria para
la caché (RF-32): tamaño, hash64K, hash completo, dimensiones y formato.
La información se calcula desde los bytes ya leídos y las dimensiones
del frame WIC.

## Decisiones técnicas

- **WIC desde memoria en dos pintados** en vez de mantener la decodificación
  con la crate `image`: medido en `benches/` (fixtures de 4.000–6.000 px),
  WIC completo decodifica ~18 % más rápido que `image`, su scaler integrado
  recorta ~46 % frente a decode+resize Lanczos3, y el transform escalado
  pinta primero en ~127 ms de mediana frente a ~237 ms del decode+hash
  secuencial actual.
- **Transform escalado + completa** en vez de una sola decodificación
  completa: primer pixel visible antes, a costa de decodificar dos veces en
  segundo plano; la ventana nunca se bloquea.
- **Preview en PBGRA8 crudo** en vez de PNG/JPEG/RGBA16F/BC7: medido en
  `benches/preview_formatos.rs`, cargar PNG cuesta 10,8–12,3 ms y JPEG
  6,9–11,9 ms, frente a ~1 ms de envolver el buffer crudo; RGBA16F
  (4,3–5,9 ms hasta RGBA8 y el doble de bytes) no aporta nada a una fuente
  JPEG de 8 bits. BC7 daría carga GPU sin descompresión en CPU, pero WIC
  no lo codifica ni decodifica y exigiría encoder propio y ruta D3D11;
  queda como optimización futura si el perfilado lo pide.
- **Progresivo por escaneos parciales descartado:** ninguna de las dos APIs
  (`image`, WIC) entrega frames parciales para dibujar; el doble pintado es
  el equivalente práctico, y el indicador de carga cubre la espera.
- **Hash en paralelo con la decodificación** en vez de secuencial:
  16–83 ms medidos sobre los fixtures; compartir los bytes leídos exige
  cero releecturas.
- **Scaler HQ de WIC descartado como primer pintado** (medido: 213 ms de
  mediana): se reserva para cuando se quiera calidad completa en un solo
  paso; el transform gana en tiempo al primer pixel.

## Estrategia de tests

- Unitarios del módulo WIC con fixtures pequeños de `tests/fixtures/`:
  decodificación completa y escalada de JPEG válido, error (sin panic) con
  contenido corrupto y con un archivo PNG válido renombrado, dimensiones
  correctas del frame.
- Integración: `FileInfo::from_path` con ruta sin carpeta y con ruta
  inexistente; migración v2 → v3 y lookup por
  `(tamaño, hash64K, formato)`; generación/carga de preview y miniatura
  (la miniatura vía API de Windows sobre un fixture, y su ausencia
  simulada no debe bloquear la imagen).
- Benchmarks ya presentes en `benches/` (`carga_actual`, `wic_carga`):
  repetir tras el cambio y comparar contra los valores de esta decisión.
- El resto de los `cargo test`/`clippy`/`fmt` como puerta habitual; la
  validación final recorre RF a RF.

## Cobertura de requisitos

| Parte | RF |
| --- | --- |
| Lectura única + prefiltro hash64K + hash en paralelo + WIC desde memoria | RNF, RF-3, RF-9 |
| Primer pintado escalado + imagen completa | RF-2, RF-7, RF-9, RF-25 |
| Formato inválido como texto en ventana (sin panic en el loader) | RF-11, RF-12 |
| Mensaje escalada/completa/inválido en el canal UI | RF-7, RF-8, RF-9, RF-13 |
| Ruta sin carpeta | RF-23 |
| GDI dibujando de verdad y Direct2D sin composición real | RF-20, RF-21, RF-22 |
| Ventana, botón, márgenes, consola (existente, verificar) | RF-2–RF-6, RF-15–RF-19 |
| Sin carpeta escribible / BD no disponible (existente, verificar) | RF-24 |
| Preview/miniatura cacheadas del candidato probable y su sustitución si el hash no coincide | RF-26, RF-28, RF-30 |
| Generación de preview y miniatura (API de Windows) tras verificar | RF-27, RF-29, RF-31 |
| Asociación tamaño+hash64K+formato guardada al verificar por primera vez | RF-32 |
| Msgbox previos (ruta inexistente, sin argumento) | RF-10, RF-13, RF-14 |
| Varios argumentos de imagen: se usa solo el primero (`cli::parse`) | RF-34 |

## Evolución posterior (fuera de esta spec)

Al añadir navegación entre imágenes de una carpeta (spec posterior), la
misma idea se aplica a las vecinas: mientras se visualiza la imagen
actual, se precargan en segundo plano la preview (y, si aplica, la
miniatura) de la anterior y la siguiente, para que navegar sea también
casi instantáneo del mismo modo que abrir. La detección del orden ya
está implementada —`FolderListing::from_file_info` (`src/files.rs`)
sobre la vista abierta del Explorador (`src/shell/explorer.rs`), con
fallback a orden natural y índice actual—; falta conectarla al loader
(hay una llamada comentada en `background_loader.rs`) y generar las
miniaturas de las vecinas desde ese listado.


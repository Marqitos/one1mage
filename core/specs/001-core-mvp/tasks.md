# Tareas — Spec 001 (`001-core-mvp`)

- [x] T1. Migración de esquema v2→v3: columna `hash64k` en `images` e
      índice `(file_size, hash64k, mime_type)`; lookup de candidatos por
      tamaño+hash64K+formato y guardado de la asociación al verificar.
      (RF-26, RF-32)
      Hecho cuando: tests de migración (datos v2 conservados) y de lookup
      por candidato en verde.
- [x] T2. Ruta sin carpeta: resolver nombres relativos contra el
      directorio actual en `FileInfo::from_path` (sin `unwrap()` sobre el
      padre vacío). (RF-23)
      Hecho cuando: test con nombre de archivo a secas en verde, sin panic.
- [x] T3. Módulo WIC de decodificación completa desde memoria: frame a
      RGBA a resolución original (retenida para zoom al 100 %) con
      dimensiones y formato desde el stream en memoria, errores como
      `Err` (sin panic). (RF-1, RF-2, RF-3, RF-9, RF-36)
      Hecho cuando: tests con fixtures JPEG válido y corrupto en verde;
      la imagen devuelta conserva las dimensiones originales.
- [x] T4. Decodificación escalada con `IWICBitmapSourceTransform` al
      tamaño soportado más cercano dentro del área disponible y
      conversión del buffer nativo (BGR) a RGBA. (RF-3, RF-4, RF-5)
      Hecho cuando: test de escalada (dimensiones ≤ área, sin ampliar)
      en verde.
- [x] T5. Loader por fases: lectura de los primeros 64 KB, cálculo del
      hash64K y lookup de candidato (con su primer pintado cacheado si
      existe); lectura del resto hasta completar los bytes en memoria;
      hash completo en paralelo a la decodificación WIC y emisión
      escalada → completa / formato inválido por el canal, sin unwrap.
      (RF-7, RF-9, RF-11, RF-12, RNF lectura en una sola pasada)
      Hecho cuando: tests del loader con fixture válido (llega escalada y
      completa) y corrupto (llega formato inválido) en verde, sin unwrap.
- [x] T6. Estados de ventana: indicador de carga visible, texto de
      formato no válido en la ventana principal, respuesta a
      redimensionado/DPI durante la carga y cierre en cualquier momento.
      (RF-7, RF-8, RF-11, RF-12, RF-25)
      Hecho cuando: comprobación manual registrada (abrir corrupta y
      redimensionar durante la carga no bloquean ni deforman).
- [x] T7. Msgboxes previos a la ventana: ruta inexistente/no-archivo y
      sin-argumento (con detalle de uso por consola, sin la ruta
      hardcodeada actual); al cerrarlos la app termina.
      (RF-10, RF-13, RF-14, RF-34)
      Hecho cuando: tests/manual: sin argumento y con ruta inexistente
      aparece el msgbox y no se abre el visor; con dos argumentos se usa
      solo el primero.
- [x] T7b. Origen de lanzamiento: detectar consola vs Explorador por la
      cadena de procesos padre; desde consola, los errores previos a la
      ventana van solo por consola y sin msgbox (desconocido → msgbox).
      (RF-37, RF-10, RF-14, RF-22)
      Hecho cuando: tests de clasificación de ancestros y de decisión
      por canal en verde; manual desde PowerShell sin msgbox.
- [x] T8. Primer pintado desde caché del candidato: si existe preview
      cacheada del tamaño visible se muestra al instante; si no, una
      preview transitoria de 256×256 solicitada a Windows (solo su
      caché); la miniatura de 64×64 es para la galería (spec 002), no
      para el visor. Si el hash completo no coincide, se sustituye por
      la imagen real. (RF-26, RF-28, RF-30)
      Hecho cuando: tests/manual: reapertura con caché pinta la preview
      antes de completar la decodificación, y un mismatch la reemplaza.
- [x] T9. Generación tras verificar: preview PBGRA8 al tamaño del área
      disponible (o reutilización de una cacheada dentro del +15 % de
      superficie) y miniatura vía API de Windows
      (`SIIGBF_THUMBNAILONLY | SIIGBF_INCACHEONLY`, 64×64: se guarda solo
      si mide 64×64; si mide menos, no se guarda (solo para su caja de
      la galería); si Windows no la tiene, se continúa sin ella).
      (RF-27, RF-29, RF-31, RF-33, RF-35)
      Hecho cuando: tests/manual: tras la primera apertura quedan preview
      y (si Windows la tenía) miniatura en caché, y la reapertura las usa.
- [x] T10. Fallback de render completo: Direct2D sin DirectComposition
      creado de verdad y renderer GDI que dibuja la imagen (no solo
      imprime); si ningún backend está disponible, msgbox de error.
      (RF-20, RF-21, RF-22)
      Hecho cuando: forzando cada backend por configuración se ve la
      imagen en los tres caminos, o el msgbox de RF-22.
- [x] T11. Benchmarks de regresión: repetir `carga_actual` y
      `wic_carga`, añadir la medida de carga de preview cacheada
      (primer pintado) y registrar la comparativa antes/después.
      (Criterios de finalización)
      Hecho cuando: `cargo bench` en verde y resultados anotados junto
      a esta spec o en la validación.
      Resultados actuales (`cargo bench`, perfil release, mediana de 15
      iteraciones, misma máquina):
      - `preview_cache`: caché PBGRA8 1884×1248 → `cached_preview`
        `6,777 ms`.
      - `carga_actual`, fixture blueberries: `load_image`
        `189,029 ms`; `SHA256::from_reader` `37,847 ms`.
      - `wic_carga`, fixture blueberries: WIC completo `159,245 ms`;
        transform escalado `120,496 ms`.
      - Comparativa: la caché es ~17,8× más rápida que el transform
        WIC actual y ~27,9× más rápida que `load_image` actual.
        Frente al baseline registrado en el plan (`237 ms` de
        decode+hash secuencial), la caché es ~35× más rápida.
- [x] T12. Validación final: checklist RF a RF (1–37) con su test o
      comprobación manual, `cargo test` + clippy + fmt en verde y demo
      manual (válida, inexistente, formato inválido, sin argumento).
      (Todos)
      Hecho cuando: cada RF tiene evidencia registrada y la demo OK.
      Evidencia registrada en `validacion.md`.

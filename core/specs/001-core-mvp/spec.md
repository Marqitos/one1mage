# Spec 001 — Core MVP

## Contexto y objetivo

One1mage es un visor de imágenes para Windows. Este MVP define el
comportamiento mínimo para abrir una imagen y verla correctamente: mostrarla
centrada sin deformarla, responder durante la carga y explicar con claridad
cualquier problema que impida mostrarla.

## Usuarios / actores

Usuario de Windows que inicia la aplicación pasándole la ruta de una imagen.

## Historias de usuario

- H1: Como usuario quiero abrir una imagen y verla correctamente para
  consultarla sin pasos adicionales.
- H2: Como usuario quiero entender por qué no se muestra una imagen cuando
  algo falla (ruta, formato o archivo dañado).
- H3: Como usuario que inicia la aplicación sin imagen quiero saber cómo
  pasarle una.

## Requisitos funcionales (criterios de aceptación en EARS)

### Abrir y ver la imagen (H1)

- RF-1: EL SISTEMA aceptará las extensiones `.jpg`, `.jpeg`, `.jpe`, `.jfif`
  y `.png`, sin distinguir mayúsculas y minúsculas.
- RF-2: CUANDO se inicie la aplicación con la ruta de un archivo existente
  con una extensión soportada, EL SISTEMA abrirá la ventana del visor
  maximizada.
- RF-3: EL SISTEMA mostrará la imagen centrada conservando su proporción.
- RF-4: EL SISTEMA no ampliará la imagen por encima de su tamaño original
  (100 %).
- RF-5: MIENTRAS la ventana esté abierta, EL SISTEMA mantendrá la imagen
  dentro de un área con márgenes de 80 DIPs por lado al crear la ventana y
  al cambiar su tamaño o DPI.
- RF-6: CUANDO el usuario active el botón de cerrar de la ventana,
  EL SISTEMA terminará la aplicación.

### Carga en curso (H1)

- RF-7: CUANDO la imagen aún no haya terminado de cargar, EL SISTEMA
  mostrará la ventana con un indicador de carga visible.
- RF-8: MIENTRAS la carga esté en curso, EL SISTEMA permitirá cerrar la
  ventana en cualquier momento.
- RF-9: CUANDO la carga termine, EL SISTEMA mostrará la imagen en la
  ventana ya abierta, sin reiniciar la aplicación.

### Errores al abrir (H2)

- RF-10: SI la ruta no existe o no apunta a un archivo, ENTONCES EL SISTEMA
  mostrará un msgbox indicando el problema y no abrirá la ventana del visor
  (en lanzamiento desde consola, solo mensajes de consola: RF-37).
- RF-11: SI la extensión del archivo no es soportada, ENTONCES EL SISTEMA
  mostrará en la ventana principal un texto indicando que el formato del
  archivo no es válido.
- RF-12: SI el contenido del archivo no puede decodificarse como imagen,
  ENTONCES EL SISTEMA mostrará en la ventana principal un texto indicando
  que el formato del archivo no es válido.
- RF-13: CUANDO el usuario cierre un msgbox de error o de uso, EL SISTEMA
  terminará la aplicación.

### Uso sin imagen (H3)

- RF-14: SI se inicia la aplicación sin argumento de imagen, ENTONCES
  EL SISTEMA mostrará un msgbox de uso correcto y el detalle del uso por
  consola (en lanzamiento desde consola, solo el detalle por consola:
  RF-37).

### Ventana y renderizado (H1)

- RF-15: EL SISTEMA mostrará la ventana maximizada con una barra de título
  personalizada.
- RF-16: EL SISTEMA mostrará un fondo negro semitransparente (50 % de
  opacidad) tras la imagen.
- RF-17: EL SISTEMA mostrará un único botón de cerrar en la esquina
  superior derecha, con forma de cuarto de círculo de 50 DIPs de radio
  y una X.
- RF-18: MIENTRAS el cursor esté sobre el botón de cerrar, EL SISTEMA
  cambiará su fondo a `#CC0000` y el cursor a una mano.
- RF-19: AL crear la ventana y al cambiar su tamaño o DPI, EL SISTEMA
  mostrará por consola el tamaño del área cliente y el área máxima para
  la imagen, en píxeles y DIPs.
- RF-20: SI DirectComposition no está disponible, ENTONCES EL SISTEMA
  mostrará la imagen mediante Direct2D sin DirectComposition.
- RF-21: SI Direct2D no está disponible, ENTONCES EL SISTEMA mostrará la
  imagen mediante un backend GDI.
- RF-22: SI ningún backend de render está disponible, ENTONCES EL SISTEMA
  mostrará un msgbox indicando que no se puede mostrar la imagen (en
  lanzamiento desde consola, solo mensajes de consola: RF-37).

### Resiliencia (H1)

- RF-23: CUANDO la ruta sea un nombre de archivo sin carpeta, EL SISTEMA lo
  resolverá contra el directorio actual.
- RF-24: SI no hay una carpeta de datos escribible o la base de datos no
  puede abrirse, ENTONCES EL SISTEMA mostrará la imagen igualmente sin
  persistir metadatos.
- RF-25: MIENTRAS la carga esté en curso, EL SISTEMA responderá a los
  cambios de tamaño y DPI de la ventana.

### Caché de vista previa y miniaturas (H1)

- RF-26: SI existe una entrada candidata con el mismo tamaño, hash64K y
  formato y tiene una vista previa cacheada del tamaño del área de
  visualización actual, EL SISTEMA la mostrará como primer pintado
  mientras decodifica la imagen completa y verifica el hash completo.
- RF-27: CUANDO el hash completo se haya verificado, EL SISTEMA generará
  la vista previa al tamaño del área disponible y la guardará en la caché
  asociada al hash completo.
- RF-28: SI el hash completo no coincide con el candidato, EL SISTEMA
  sustituirá cualquier imagen cacheada mostrada por la imagen real
  decodificada.
- RF-29: EL SISTEMA solicitará la miniatura del archivo a la API de
  Windows con tamaño 64×64 solo si Windows ya la tiene en su caché, sin
  pedirle que la genere; si la miniatura devuelta mide 64×64, la guardará
  en la caché asociada al hash completo.
- RF-30: SI no existe vista previa cacheada, EL SISTEMA podrá solicitar
  a Windows una preview transitoria de 256×256 (solo desde su caché, sin
  pedir que la genere) y mostrarla como primer pintado mientras
  decodifica la imagen completa. La miniatura de 64×64 no se usa como
  primer pintado del visor: es para las cajas de la galería de
  navegación (spec 002).
- RF-31: SI Windows no proporciona una miniatura para el archivo,
  EL SISTEMA continuará sin ella, sin bloquear la muestra de la imagen.
- RF-32: CUANDO el hash completo se haya verificado por primera vez,
  EL SISTEMA guardará la asociación de tamaño, hash64K y formato con el
  hash completo, las dimensiones y el formato de la imagen.
- RF-33: SI existe una vista previa cacheada cuyas dimensiones sean
  mayores o iguales al área de visualización actual sin superar su
  superficie en más del 15 %, EL SISTEMA la reutilizará en vez de
  generar una nueva al tamaño exacto.

### Argumentos (H1)

- RF-34: CUANDO se pasen varios archivos de imagen como argumento,
  EL SISTEMA usará solo el primero.
- RF-35: SI la miniatura devuelta por Windows mide menos de 64×64,
  EL SISTEMA podrá mostrarla en su caja de la galería de navegación sin
  guardarla en la caché.
- RF-36: CUANDO la decodificación de la imagen original termine,
  EL SISTEMA conservará la imagen completa a su resolución original,
  disponible para mostrarla al 100 % sin volver a leer ni decodificar
  el archivo.
- RF-37: EL SISTEMA detectará si fue lanzado desde la consola o desde
  el Explorador por su cadena de procesos padre; en lanzamiento desde
  consola comunicará los errores previos a la ventana (RF-10, RF-14,
  RF-22) solo por consola y sin msgbox, y en cualquier otro caso
  usará msgbox.

## Requisitos no funcionales

- Plataforma: Windows.
- Mensajes al usuario en español, claros y accionables.
- Idioma por defecto: español; un idioma configurado no soportado se
  resolverá en español.
- Cada imagen abierta se leerá del disco en una sola pasada (los
  primeros 64 KB para el prefiltro y el resto después); la imagen
  mostrada, su hash SHA-256 y sus dimensiones se obtendrán desde esa
  lectura en memoria, sin volver a leer el archivo.

## Casos límite

- Sin argumento → RF-13 y RF-14.
- Lanzamiento desde consola → RF-37 (errores previos solo por consola,
  sin msgbox).
- Varios archivos de imagen como argumento → RF-34 (solo el primero).
- Ruta inexistente o que no apunta a un archivo → RF-10.
- Nombre de archivo sin carpeta → RF-23.
- Extensión soportada en mayúsculas (p. ej. `.JPG`) → RF-1.
- Extensión no soportada (p. ej. `.gif`) → RF-11.
- Archivo con extensión válida pero contenido dañado → RF-12.
- Imagen menor que el área visible → RF-3 y RF-4 (se muestra a su tamaño
  original, sin ampliar).
- Imagen mayor que el área visible → RF-3 y RF-5 (se reduce conservando
  la proporción).
- Cerrar la ventana durante la carga → RF-8.
- Redimensionar la ventana durante la carga → RF-25.
- DirectComposition no disponible → RF-20.
- Direct2D no disponible → RF-21.
- Ningún backend de render disponible → RF-22.
- Cursor sobre el botón de cerrar → RF-18.
- Sin carpeta de datos escribible o base de datos no disponible → RF-24.
- Candidato probable con vista previa cacheada → RF-26.
- Sin vista previa cacheada → RF-30 (preview transitoria de 256×256
  desde la caché de Windows, si está disponible).
- Hash completo distinto del candidato → RF-28.
- Windows no proporciona miniatura → RF-31.
- Miniatura devuelta menor de 64×64 → RF-35 (transitoria, sin caché).
- Zoom al 100 % en el futuro → RF-36 (la completa ya está en memoria).
- Primera apertura verificada de una imagen → RF-27, RF-29 y RF-32.
- Vista previa cacheada ligeramente mayor que el área actual → RF-33.

## Fuera de alcance

- Persistir metadatos más allá de la asociación necesaria para la caché
  (RF-32).
- Navegar entre las imágenes de una carpeta (orden del Explorador,
  siguiente/anterior) y presentar una galería o lista de miniaturas; la
  precarga de las imágenes vecinas se especificará en una spec posterior.
- Edición no destructiva (objetivo futuro, no parte de este MVP).
- Formatos adicionales más allá de RF-1.
- Selector de archivos cuando no se pasa argumento (se muestra el uso).
- Opciones de línea de comandos adicionales (se definirán en specs
  posteriores).
- Controles de zoom y desplazamiento (la imagen completa queda retenida
  según RF-36; su interacción se especificará con el diseño de ventana).
- Reintentar tras un error: cerrar el msgbox termina la aplicación.
- Cualquier comportamiento no descrito en los requisitos anteriores.

## Criterios de finalización

- Cada RF verificado con un test automático o una comprobación manual
  registrada en la validación.
- `cargo test`, `cargo clippy -- -D warnings` y `cargo fmt -- --check`
  en verde.
- Demo manual: abrir una imagen válida, una ruta inexistente, una ruta
  con formato no soportado y la aplicación sin argumento.
- Toda mejora de rendimiento de la lectura, el hash, la decodificación o el
  redimensionado se verifica con benchmarks en `core/benches/` sobre las
  imágenes de `core/tests/fixtures/`, comparando antes y después en la
  misma máquina (`cargo bench`, perfil release) y registrando el resultado.

## Dudas abiertas

- Ninguna.

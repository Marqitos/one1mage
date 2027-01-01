# Spec 002 — Configuración, mensajes, registro, caché y navegación

## Contexto y objetivo

La configuración actual está fija por defecto en el código y los mensajes
al usuario están repartidos entre textos escritos directamente en el
programa. Esta spec define cómo se configura la aplicación (parámetros y
archivo), de dónde salen todos los mensajes al usuario, cómo se sigue su
ejecución por el registro (log), completa el funcionamiento de la caché
de vista previa/miniaturas definida en la spec 001, añade la navegación
entre imágenes de la carpeta y lee los archivos de modificaciones por
carpeta estilo Picasa (`.picasa.ini`) manteniendo el propio
`1mage.xml`, para controlar, diagnosticar y personalizar el visor sin
tocar código ni los archivos originales.

## Usuarios / actores

Usuario de Windows que inicia la aplicación con parámetros opcionales
y/o un archivo de configuración, y desarrollador que diagnostica la
ejecución desde el registro.

## Historias de usuario

- H1: Como usuario quiero ajustar idioma, nivel de registro, rutas y
  backend al arrancar para adaptar el visor a mi equipo.
- H2: Como usuario quiero ver todos los mensajes en mi idioma (al menos
  español o inglés) para entenderlos sin depender del código.
- H3: Como desarrollador quiero seguir el estado de la aplicación en el
  registro para saber qué está haciendo y dónde falla.
- H4: Como usuario quiero que una configuración inválida no impida ver
  imágenes: se avisa en el registro y se arranca con valores válidos.
- H5: Como usuario quiero pasar a la imagen siguiente/anterior de la
  carpeta al instante para recorrerla sin esperas.
- H6: Como usuario quiero que se apliquen la leyenda, la valoración y
  los ajustes guardados por carpeta (rotación, recorte, color) al
  mostrar cada imagen, sin modificar el archivo original.
- H7: Como usuario quiero ver el nombre y la información de la carpeta
  definidos en su `desktop.ini`, y poder optimizarla para imágenes
  cuando la mayoría de sus archivos lo son.
- H8: Como usuario quiero que la carpeta se reconozca aunque la
  renombre o la mueva, sin perder su asociación con las imágenes.

## Requisitos funcionales (criterios de aceptación en EARS)

### Configuración desde archivo (H1)

- RF-1: CUANDO se inicie sin `--config`, EL SISTEMA buscará el archivo
  `config.json` en este orden: `%LOCALAPPDATA%\One1mage\`, `%APPDATA%\One1mage\`,
  `%PROGRAMDATA%\One1mage\` y la carpeta del ejecutable, usando el primero
  que exista.
- RF-2: CUANDO se inicie con `--config:<ruta>`, EL SISTEMA usará ese
  archivo como única fuente de configuración en archivo.
- RF-3: EL SISTEMA aplicará la configuración con esta precedencia, valor
  a valor: parámetro de línea de comandos, archivo de configuración,
  valores por defecto (para el idioma: parámetro, configuración, idioma
  del sistema, inglés).
- RF-4: EL SISTEMA admitirá en el archivo, como mínimo, estos ajustes:
  idioma, nivel de registro, ruta de almacenamiento, backend de
  renderizado, forzar renderizado por software y fondo de la ventana.

### Parámetros de línea de comandos (H1)

- RF-5: CUANDO se inicie con `--lang <es|en>`, EL SISTEMA aplicará ese
  idioma a los mensajes al usuario.
- RF-6: CUANDO se inicie con `--log <off|error|warn|info|debug|trace>`,
  EL SISTEMA aplicará ese nivel al registro.
- RF-7: CUANDO se inicie con `--storage:<ruta>`, EL SISTEMA usará esa
  carpeta como ruta de almacenamiento (datos y caché).
- RF-8: CUANDO se inicie con `--backend <gdi|d2d|composition>`, EL SISTEMA
  usará ese backend de renderizado como preferido.
- RF-9: CUANDO se inicie con `--force-software`, EL SISTEMA renderizará
  por software (backend GDI) aunque se indique otro backend.
- RF-10: EL SISTEMA aceptará las opciones anteriores en cualquier orden
  junto al argumento de imagen, que seguirá siendo el primer argumento
  posicional sin guiones.

### Tolerancia a configuración inválida (H4)

- RF-11: SI el archivo de configuración no existe en la búsqueda,
  EL SISTEMA continuará con los valores por defecto.
- RF-12: SI el archivo de configuración está corrupto o un valor no es
  válido, EL SISTEMA ignorará ese valor, aplicará el siguiente en la
  cadena de precedencia, dejará un aviso en el registro y arrancará
  igualmente.
- RF-13: SI un parámetro de línea de comandos es inválido o desconocido,
  EL SISTEMA lo ignorará, dejará un aviso en el registro y arrancará
  igualmente.
- RF-14: EL SISTEMA nunca impedirá mostrar una imagen por una
  configuración inválida.

### Mensajes al usuario desde el ResourceManager (H2)

- RF-15: EL SISTEMA obtendrá todos los mensajes mostrados al usuario
  (msgboxes, textos de la ventana y detalle de uso por consola) desde el
  ResourceManager por clave, sin textos escritos directamente en el
  código.
- RF-16: EL SISTEMA proveerá los mensajes al usuario al menos en español
  e inglés.
- RF-17: CUANDO no se indique idioma por parámetro ni por configuración,
  EL SISTEMA usará el idioma del sistema si está soportado (español o
  inglés) y, en caso contrario, el inglés.
- RF-18: SI falta una clave en el idioma elegido, EL SISTEMA mostrará el
  texto en inglés de esa clave y, si tampoco existe, la propia clave.

### Registro de estado (H3)

- RF-19: EL SISTEMA escribirá los mensajes de estado en la consola y en
  un archivo diario `AAAAMMDD.log` (fecha local) en la ruta de
  almacenamiento configurada (por defecto `%LOCALAPPDATA%\One1mage\`).
- RF-20: EL SISTEMA tendrá el nivel `warn` por defecto y respetará el
  nivel configurado por parámetro o por archivo.
- RF-21: EL SISTEMA registrará, según el nivel configurado, la
  configuración aplicada, el backend en uso y sus fallbacks, las fases
  de carga de imágenes y los errores o avisos con su causa.
- RF-22: EL SISTEMA registrará en los mensajes de estado la marca de
  tiempo y la duración de las fases de carga (lectura/hash64K, hash
  completo, decodificación escalada y completa, preview y miniatura),
  para analizar los benchmarks de la aplicación.

### Caché totalmente funcional (H5)

- RF-23: SI la vista previa cacheada de una imagen falta o está
  corrupta, EL SISTEMA la regenerará automáticamente y la usará en las
  aperturas siguientes.
- RF-24: SI la miniatura cacheada falta o está corrupta, EL SISTEMA
  volverá a solicitarla a Windows (solo desde su caché, spec 001) y, si
  Windows no la proporciona, continuará sin miniatura.
- RF-25: EL SISTEMA asociará la vista previa y la miniatura a la
  identidad verificada por el hash completo del archivo.
- RF-26: SI el hash completo de un archivo ya no coincide con la entrada
  asociada a su ubicación, EL SISTEMA no usará la vista previa ni la
  miniatura de la identidad anterior para ese archivo y generará las
  de la nueva identidad.
- RF-27: EL SISTEMA no aplicará límite de tamaño ni limpieza automática
  a la caché en esta spec.
- RF-28: SI no se puede escribir en la caché, EL SISTEMA mostrará la
  imagen igualmente, dejará un aviso en el registro y continuará sin
  caché para esa imagen.

### Navegación por la carpeta (H5)

- RF-29: EL SISTEMA cargará únicamente los archivos de imagen
  compatibles de la carpeta contenedora e ignorará directamente el
  resto de archivos.
- RF-30: EL SISTEMA ordenará las imágenes compatibles como en la vista
  abierta del Explorador si existe una, y por nombre natural en caso
  contrario.
- RF-31: CUANDO se abra una imagen de la carpeta, EL SISTEMA la situará
  como imagen actual dentro de ese orden.
- RF-32: CUANDO el usuario active el botón siguiente o la flecha
  derecha, EL SISTEMA mostrará la siguiente imagen compatible en
  el orden.
- RF-33: CUANDO el usuario active el botón anterior o la flecha
  izquierda, EL SISTEMA mostrará la anterior imagen compatible en
  el orden.
- RF-34: MIENTRAS se visualiza la imagen actual, EL SISTEMA precargará
  en segundo plano la vista previa (y la miniatura, si aplica) de la
  imagen siguiente y de la anterior, para que navegar sea casi
  instantáneo.
- RF-35: CUANDO el usuario navegue a una imagen precargada, EL SISTEMA
  la mostrará primero desde la caché y después la sustituirá por la
  imagen completa decodificada, sin bloquear la ventana.
- RF-36: EL SISTEMA se detendrá en la primera y en la última imagen de
  la carpeta: al pedir la anterior en la primera o la siguiente en la
  última, mantendrá la imagen actual.

### Archivos de modificaciones por carpeta (H6)

- RF-37: SI existe un `.picasa.ini` en la carpeta, EL SISTEMA leerá sus
  cambios por imagen (leyenda, valoración y ajustes: rotación, recorte
  y color) y los aplicará al mostrar cada imagen, sin modificar el
  archivo de imagen original.
- RF-38: EL SISTEMA mantendrá un `1mage.xml` por carpeta que se
  creará o actualizará cuando el usuario haga un cambio desde la
  interfaz.
- RF-39: SI `.picasa.ini` y `1mage.xml` definen el mismo dato para una
  imagen, EL SISTEMA aplicará el valor de `1mage.xml`.
- RF-40: CUANDO el usuario edite la leyenda, la valoración o los ajustes
  de una imagen desde la interfaz, EL SISTEMA los guardará en el
  `1mage.xml` de su carpeta y los aplicará a la imagen mostrada, sin
  modificar el archivo de imagen original ni el `.picasa.ini`.
- RF-41: SI un `.picasa.ini` o un `1mage.xml` está corrupto o contiene
  valores no válidos, EL SISTEMA ignorará esos valores, dejará un aviso
  en el registro y mostrará la imagen con los valores válidos
  restantes.

### Metadatos de carpeta (`desktop.ini`) (H7)

- RF-42: SI existe un `desktop.ini` en la carpeta, EL SISTEMA leerá su
  nombre localizado (`LocalizedResourceName`, incluidas las referencias
  a recursos `@modulo,-id` con expansión de variables de entorno) y
  mostrará ese nombre en la ventana en lugar del nombre físico de la
  carpeta, conservando la ruta física en el registro.
- RF-43: SI el `desktop.ini` define un texto informativo (`InfoTip`),
  EL SISTEMA lo mostrará asociado a la carpeta en la interfaz.
- RF-44: SI más de la mitad de los archivos regulares de la carpeta
  (excluidos los archivos de metadatos conocidos) son imágenes
  compatibles y su `FolderType` no es ya de imágenes, EL SISTEMA
  ofrecerá la opción de optimizar la carpeta para imágenes.
- RF-45: CUANDO el usuario acepte optimizar la carpeta, EL SISTEMA
  establecerá `FolderType` de imágenes en su `desktop.ini` conservando
  el resto de su contenido; si no se puede escribir, dejará un aviso en
  el registro y continuará mostrando la imagen.
- RF-46: SI existe un `desktop.ini` en la carpeta sin identificador de
  One1mage, EL SISTEMA añadirá uno único y persistente en una sección
  propia (`[One1mage]`), conservando el resto del contenido; si no
  existe `desktop.ini`, no lo creará solo para guardar el identificador.
- RF-47: CUANDO se abra una carpeta cuyo identificador consta en la
  base de datos asociado a otra ruta que ya no existe, EL SISTEMA
  actualizará la ruta registrada a la actual conservando la asociación
  con sus imágenes.
- RF-48: SI el identificador consta asociado a otra ruta que aún
  existe, EL SISTEMA no reasignará la identidad: tratará la carpeta por
  su ruta física y dejará un aviso en el registro.

### Galería de miniaturas (H5)

- RF-49: EL SISTEMA mostrará una galería con una miniatura por cada
  imagen compatible de la carpeta, en el mismo orden de la navegación,
  en cajas de 64×64 del diseño de interfaz.
- RF-50: CUANDO el usuario active la miniatura de una imagen de la
  galería, EL SISTEMA la situará como imagen actual y la mostrará con
  el mismo primer pintado desde caché de la navegación.
- RF-51: EL SISTEMA distinguirá en la galería la miniatura de la imagen
  actual y cargará el resto de miniaturas en segundo plano sin bloquear
  la visualización de la imagen actual.

### Zoom sobre la imagen (H1)

- RF-52: CUANDO el usuario active el zoom de aumento, EL SISTEMA
  aumentará la escala de la imagen mostrada por pasos hasta su tamaño
  real (100 %).
- RF-53: CUANDO el usuario active el zoom de reducción, EL SISTEMA
  disminuirá la escala hasta dejar la imagen ajustada a la ventana.
- RF-54: CUANDO el usuario active el restablecimiento de zoom, EL
  SISTEMA mostrará la imagen a su tamaño real (100 %).
- RF-55: MIENTRAS la imagen a zoom 100 % supere el área visible, el
  usuario podrá desplazarla para ver cualquier parte de ella.

### Ayuda de línea de comandos (H1)

- RF-56: CUANDO se pase `--help` en cualquier posición, EL SISTEMA
  mostrará por consola el texto de uso (invocación, argumento de imagen
  y opciones disponibles, obtenido del ResourceManager) y terminará sin
  abrir la ventana del visor ni mostrar ningún msgbox, tenga o no
  argumento de imagen.

### Fondo de la ventana (H1)

- RF-57: EL SISTEMA mostrará tras la imagen el fondo configurado: negro
  semitransparente (el actual, por defecto) o un patrón de cuadros
  alternos claro/oscuros que deja ver las zonas transparentes de la
  imagen.
- RF-58: CUANDO se inicie con `--background <black|checkered>` o el
  archivo de configuración defina ese fondo, EL SISTEMA aplicará esa
  opción con la precedencia general (parámetro, archivo, defecto
  negro); un valor no válido se ignorará como cualquier otra
  configuración inválida (RF-12/RF-13).

## Requisitos no funcionales

- Plataforma: Windows.
- Los mensajes al usuario se muestran en el idioma resuelto según RF-3 y
  RF-17; los mensajes de registro son de diagnóstico para el desarrollador.
- Una configuración inválida deja aviso en el registro siempre que el
  nivel efectivo lo permita, y nunca bloquea el arranque (RF-12/RF-14).
- Navegar entre imágenes ya precargadas no bloquea la ventana ni exige
  esperar a la decodificación completa del original (primer pintado
  desde la caché, como en la spec 001).
- Los archivos originales de imagen y los `.picasa.ini` existentes nunca
  se modifican; las ediciones del usuario viven en `1mage.xml`.
- De `desktop.ini` solo se escriben la sección propia `[One1mage]` con
  el identificador (RF-46) y, al aceptar la optimización, `FolderType`
  (RF-45), conservando siempre el resto de su contenido.
- La carpeta se identificará en la base de datos como entidad propia,
  separada de los archivos que contiene, de modo que renombrarla o
  moverla actualice una única ruta registrada (RF-47).
- Dependencia `lexopt` para el parseo de argumentos de línea de comandos
  (RF-5 a RF-10, RF-56, RF-58).

## Casos límite

- Sin `--config` y sin archivo en ninguna ruta → valores por defecto
  (RF-1, RF-11).
- `--config` a una ruta inexistente o corrupta → RF-12 (se continúa).
- Archivo con un valor inválido y el resto válido → solo se ignora ese
  valor (RF-12).
- `--lang fr` (no soportado) → se ignora el parámetro y se resuelve el
  idioma por configuración/sistema/inglés (RF-12, RF-17).
- Parámetro desconocido (p. ej. `--foo`) → RF-13.
- `--help` junto a una imagen → RF-56 (manda la ayuda: no se abre
  el visor).
- Fondo no válido (p. ej. `--background sepia`) → RF-58 (se ignora).
- Opciones mezcladas con la imagen en cualquier orden → RF-10.
- Varios archivos de imagen como argumento → solo el primero (spec 001,
  RF-34).
- Sin carpeta de datos escribible para el log diario → el registro
  sigue por consola y la aplicación arranca igualmente (RF-19, RF-14).
- Clave ausente en el idioma elegido → RF-18.
- Carpeta con una sola imagen compatible → RF-29 (sin vecinas).
- Archivos no compatibles en la carpeta → RF-29 (ignorados).
- `.picasa.ini` corrupto o con claves desconocidas → RF-41.
- `1mage.xml` corrupto → RF-41.
- Mismo dato en `.picasa.ini` y `1mage.xml` → RF-39.
- Pedir siguiente/anterior en los extremos de la carpeta → RF-36.
- Vista previa/miniatura cacheada corrupta → RF-23/RF-24.
- El contenido cambia conservando ruta y tamaño → RF-26.
- Fallo de escritura en la caché → RF-28.
- `desktop.ini` corrupto o recurso localizado irresoluble → RF-42
  (se ignora y se muestra el nombre físico de la carpeta).
- Mayoría de imágenes y carpeta aún no optimizada → RF-44/RF-45.
- Sin mayoría de imágenes → no se ofrece la optimización (RF-44).
- Carpeta renombrada o movida con su `desktop.ini` → RF-47.
- Copia de una carpeta con el mismo identificador en ambas → RF-48.
- Activar una miniatura de la galería → RF-50.
- Zoom al 100 % con la imagen mayor que el área visible → RF-54/RF-55.

## Fuera de alcance

- Presentar la galería como rejilla con desplazamiento o varias
  filas/páginas más allá de mostrar las miniaturas para navegar
  (RF-49…RF-51); su aspecto concreto lo definirá la ventana diseñada.
- Modificar los archivos de imagen originales o los `.picasa.ini`
  existentes.
- Funciones sociales o en línea tipo Picasa (álbumes compartidos,
  sincronización, personas/reconocimiento facial).
- Límite de tamaño, limpieza o expiración de la caché.
- Refrescar en tiempo real la lista si los archivos de la carpeta
  cambian mientras se navega (el listado es el del momento de abrir).
- Mostrar archivos no compatibles en la interfaz (se ignoran, RF-29).
- Modificar en `desktop.ini` algo distinto de `FolderType` al optimizar
  la carpeta, o aplicar ajustes de vista del registro del Explorador
  (claves `Bags`), que no viven en `desktop.ini`.
- Pantalla de ajustes dentro de la interfaz (la configuración llega solo
  por parámetros y por archivo).
- Idiomas distintos de español e inglés (se resuelve a inglés).
- Cambiar el idioma o la configuración en caliente, sin reiniciar.
- Variables de entorno como fuente de configuración.
- Rotación o archivo de registro más allá del diario por fecha (la
  retención de días concretos es decisión de plan).

## Criterios de finalización

- Cada RF verificado con un test automático o una comprobación manual
  registrada en la validación.
- `cargo test`, `cargo clippy -- -D warnings` y
  `cargo fmt -- --check` en verde.
- Demo manual: arrancar con `--lang en`, con `--lang es`, con
  `--config` a un archivo válido y a uno corrupto, y comprobar el
  contenido del log diario (`AAAAMMDD.log`) con tiempos de las fases;
  navegar entre imágenes de `tests/fixtures/` en orden del Explorador,
  con una carpeta que contenga un `.picasa.ini` y un `1mage.xml` de
  prueba verificando los cambios aplicados, una caché borrada a
  propósito que se regenera sola, una carpeta con `desktop.ini`
  propio comprobando el nombre/InfoTip mostrados y la opción de
  optimizarla para imágenes, navegar desde la galería de miniaturas y
  hacer zoom al 100 % desplazando la imagen.

## Dudas abiertas

- [RESUELTO: los controles de edición, navegación, galería y zoom se
  especifican solo por comportamiento en esta spec; el aspecto visual
  se define en `core/docs/UI/ui.md` (basado en el prototipo
  `core/docs/UI/viewer.svg`), fuera de esta spec.]

## Documentos relacionados

- [`implementacion-plan.md`](implementacion-plan.md) — Plan de implementación detallado con arquitectura, estructuras de estado, fases y checklist de validación.

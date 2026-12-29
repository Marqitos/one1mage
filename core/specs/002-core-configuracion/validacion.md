# Validación final — Spec 002

Fecha: 2026-12-28

## Resultado

- `cargo test`: 213 tests pasan, 0 fallan.
- `cargo clippy -- -D warnings`: limpio.
- `cargo fmt -- --check`: limpio.
- Demo manual: pendiente.

## Cobertura RF a RF

| RF | Evidencia | Resultado |
| --- | --- | --- |
| RF-1 | Test de búsqueda de `config.json` en orden de rutas | ok |
| RF-2 | Test de `--config:<ruta>` como única fuente | ok |
| RF-3 | Test de precedencia CLI > archivo > defecto | ok |
| RF-4 | Test de ajustes admitidos en `config.json` | ok |
| RF-5 | Test de `--lang <es\|en>` | ok |
| RF-6 | Test de `--log <off\|error\|warn\|info\|debug\|trace>` | ok |
| RF-7 | Test de `--storage:<ruta>` | ok |
| RF-8 | Test de `--backend <gdi\|d2d\|composition>` | ok |
| RF-9 | Test de `--force-software` | ok |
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
| RF-26 | Test de no usar preview/miniatura de identidad anterior si hash no coincide | ok |
| RF-27 | Test de que no hay límite de tamaño ni limpieza de caché | pendiente |
| RF-28 | Test de fallo de escritura en caché: aviso y continuar sin caché | ok |
| RF-29 | Test de cargar solo imágenes compatibles de la carpeta | ok |
| RF-30 | Test de orden del Explorador o nombre natural | ok |
| RF-31 | Test de imagen actual situada en el orden de navegación | ok |
| RF-32 | Test de botón siguiente / flecha derecha | ok |
| RF-33 | Test de botón anterior / flecha izquierda | ok |
| RF-34 | Test de precarga en segundo plano de vecinas | ok |
| RF-35 | Test de primer pintado desde caché al navegar | ok |
| RF-36 | Test de detención en primera y última imagen | ok |
| RF-37 | Test de lectura de `.picasa.ini`: leyenda, valoración, ajustes | ok |
| RF-38 | Test de `1mage.xml` por carpeta, creado/actualizado desde UI | pendiente |
| RF-39 | Test de precedencia de `1mage.xml` sobre `.picasa.ini` | pendiente |
| RF-40 | Test de guardado de cambios de usuario en `1mage.xml` | pendiente |
| RF-41 | Test de `.picasa.ini` o `1mage.xml` corrupto: ignorar y continuar | ok |
| RF-42 | Test de `desktop.ini`: `LocalizedResourceName` con expansión de variables | pendiente |
| RF-43 | Test de `desktop.ini`: `InfoTip` mostrado en interfaz | pendiente |
| RF-44 | Test de oferta de optimizar carpeta para imágenes (mayoría de imágenes) | pendiente |
| RF-45 | Test de establecer `FolderType` de imágenes en `desktop.ini` | pendiente |
| RF-46 | Test de sección `[One1mage]` en `desktop.ini`; no crear si no existe | pendiente |
| RF-47 | Test de actualización de ruta al mover/renombrar carpeta | pendiente |
| RF-48 | Test de no reasignar si el ID existe en otra ruta activa | pendiente |
| RF-49 | Test de galería de miniaturas 64×64 en orden de navegación | parcial (carga en segundo plano implementada; renderizado pendiente) |
| RF-50 | Test de activar miniatura → imagen actual y mostrar | pendiente (clic en miniatura no implementado) |
| RF-51 | Test de distinguir imagen actual en galería; carga en segundo plano | parcial (carga en segundo plano implementada; indicador visual pendiente) |
| RF-52 | Test de zoom de aumento por pasos hasta 100 % | pendiente |
| RF-53 | Test de zoom de reducción hasta ajustar a ventana | pendiente |
| RF-54 | Test de restablecimiento de zoom a 100 % | pendiente |
| RF-55 | Test de desplazamiento de imagen al 100 % | pendiente |
| RF-56 | Test de `--help`: texto de uso, termina sin ventana ni msgbox | ok |
| RF-57 | Test de fondo negro semitransparente o patrón de cuadros | pendiente |
| RF-58 | Test de `--background <black\|checkered>` con precedencia general | ok |

## Cobertura RF a RF

| RF | Evidencia | Resultado |
| --- | --- | --- |
| RF-1 | Test de búsqueda de `config.json` en orden de rutas | pendiente |
| RF-2 | Test de `--config:<ruta>` como única fuente | pendiente |
| RF-3 | Test de precedencia CLI > archivo > defecto | pendiente |
| RF-4 | Test de ajustes admitidos en `config.json` | pendiente |
| RF-5 | Test de `--lang <es\|en>` | pendiente |
| RF-6 | Test de `--log <off\|error\|warn\|info\|debug\|trace>` | pendiente |
| RF-7 | Test de `--storage:<ruta>` | pendiente |
| RF-8 | Test de `--backend <gdi\|d2d\|composition>` | pendiente |
| RF-9 | Test de `--force-software` | pendiente |
| RF-10 | Test de opciones en cualquier orden + imagen posicional | pendiente |
| RF-11 | Test de archivo de config inexistente → valores por defecto | pendiente |
| RF-12 | Test de archivo corrupto o valor inválido → ignorar y continuar | pendiente |
| RF-13 | Test de parámetro inválido/desconocido → ignorar y continuar | pendiente |
| RF-14 | Test de que config inválida nunca impide mostrar imagen | pendiente |
| RF-15 | Test de mensajes por clave desde ResourceManager | pendiente |
| RF-16 | Test de mensajes en español e inglés | pendiente |
| RF-17 | Test de resolución de idioma: sistema si es es/en, si no inglés | pendiente |
| RF-18 | Test de clave ausente → inglés, y si no existe → la propia clave | pendiente |
| RF-19 | Test de log diario `AAAAMMDD.log` en ruta de almacenamiento | pendiente |
| RF-20 | Test de nivel `warn` por defecto y nivel configurado | pendiente |
| RF-21 | Test de registro de configuración, backend, fases de carga, errores | pendiente |
| RF-22 | Test de marca de tiempo y duración de fases de carga | pendiente |
| RF-23 | Test de regeneración de preview cacheada faltante/corrupta | pendiente |
| RF-24 | Test de continuar sin miniatura si Windows no la proporciona | pendiente |
| RF-25 | Test de asociación preview/miniatura por hash completo | ok |
| RF-26 | Test de no usar preview/miniatura de identidad anterior si hash no coincide | ok |
| RF-27 | Test de que no hay límite de tamaño ni limpieza de caché | pendiente |
| RF-28 | Test de fallo de escritura en caché: aviso y continuar sin caché | ok |
| RF-29 | Test de cargar solo imágenes compatibles de la carpeta | ok |
| RF-30 | Test de orden del Explorador o nombre natural | ok |
| RF-31 | Test de imagen actual situada en el orden de navegación | pendiente |
| RF-32 | Test de botón siguiente / flecha derecha | pendiente |
| RF-33 | Test de botón anterior / flecha izquierda | pendiente |
| RF-34 | Test de precarga en segundo plano de vecinas | pendiente |
| RF-35 | Test de primer pintado desde caché al navegar | pendiente |
| RF-36 | Test de detención en primera y última imagen | pendiente |
| RF-37 | Test de lectura de `.picasa.ini`: leyenda, valoración, ajustes | ok |
| RF-38 | Test de `1mage.xml` por carpeta, creado/actualizado desde UI | pendiente |
| RF-39 | Test de precedencia de `1mage.xml` sobre `.picasa.ini` | pendiente |
| RF-40 | Test de guardado de cambios de usuario en `1mage.xml` | pendiente |
| RF-41 | Test de `.picasa.ini` o `1mage.xml` corrupto: ignorar y continuar | ok |
| RF-42 | Test de `desktop.ini`: `LocalizedResourceName` con expansión de variables | ok |
| RF-43 | Test de `desktop.ini`: `InfoTip` mostrado en interfaz | ok |
| RF-44 | Test de oferta de optimizar carpeta para imágenes (mayoría de imágenes) | pendiente |
| RF-45 | Test de establecer `FolderType` de imágenes en `desktop.ini` | pendiente |
| RF-46 | Test de sección `[One1mage]` en `desktop.ini`; no crear si no existe | ok |
| RF-47 | Test de actualización de ruta al mover/renombrar carpeta | ok |
| RF-48 | Test de no reasignar si el ID existe en otra ruta activa | ok |
| RF-49 | Test de galería de miniaturas 64×64 en orden de navegación | parcial (carga en segundo plano implementada; renderizado pendiente) |
| RF-50 | Test de activar miniatura → imagen actual y mostrar | pendiente (clic en miniatura no implementado) |
| RF-51 | Test de distinguir imagen actual en galería; carga en segundo plano | parcial (carga en segundo plano implementada; indicador visual pendiente) |
| RF-52 | Test de zoom de aumento por pasos hasta 100 % | pendiente |
| RF-53 | Test de zoom de reducción hasta ajustar a ventana | pendiente |
| RF-54 | Test de restablecimiento de zoom a 100 % | pendiente |
| RF-55 | Test de desplazamiento de imagen al 100 % | pendiente |
| RF-56 | Test de `--help`: texto de uso, termina sin ventana ni msgbox | pendiente |
| RF-57 | Test de fondo negro semitransparente o patrón de cuadros | pendiente |
| RF-58 | Test de `--background <black\|checkered>` con precedencia general | pendiente |

## RNF

- Plataforma Windows: verificado en CI (windows-latest).
- Mensajes de usuario en idioma resuelto según RF-3 y RF-17.
- Configuración inválida deja aviso en registro y nunca bloquea el arranque.
- Navegar entre imágenes precargadas no bloquea la ventana.
- Archivos originales y `.picasa.ini` nunca se modifican; ediciones en `1mage.xml`.
- `desktop.ini`: solo sección `[One1mage]` y `FolderType` al optimizar.

## Demo manual

Pendiente de ejecutar desde `core/`:
- Arrancar con `--lang en` y `--lang es`; comprobar mensajes en cada idioma.
- Arrancar con `--config` a un archivo válido y a uno corrupto; comprobar comportamiento.
- Comprobar contenido del log diario (`AAAAMMDD.log`) con tiempos de las fases.
- Navegar entre imágenes de `tests/fixtures/` en orden del Explorador.
- Carpeta con `.picasa.ini` y `1mage.xml` de prueba: verificar cambios aplicados.
- Caché borrada a propósito: verificar que se regenera sola.
- Carpeta con `desktop.ini` propio: comprobar nombre/InfoTip mostrados y opción de optimizar.
- Navegar desde la galería de miniaturas.
- Hacer zoom al 100 % y desplazar la imagen.

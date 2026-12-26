# Interfaz de usuario — 1mageViewer

Descripción del aspecto y comportamiento vigente de la ventana principal.
Los cambios de comportamiento de UI se especifican antes en la spec activa
(`specs/NNN-<nombre>/spec.md`); este documento recoge el estado actual.

## Ventana

Si la ruta existe y es compatible, la aplicación abre una ventana Win32
maximizada, con marco y controles propios (barra de título personalizada).
Direct2D dibuja la imagen sobre una superficie DirectComposition.

## Fondo e imagen

El fondo es negro con un 50 % de opacidad. La imagen seleccionada se centra
y se limita a un área con márgenes de 80 DIPs por lado, aplicada al crear la
ventana y al cambiar su tamaño o DPI. Se conserva la proporción de la imagen
y no se amplía por encima del 100 %; el ajuste considera toda la ventana,
incluida la zona superior.

## Botón de cerrar

En la esquina superior derecha hay un único botón de cerrar, con forma de
cuarto de círculo de 50 DIPs de radio, fondo `#1D1D1D` y una X. Al pasar el
mouse, el cursor cambia a mano y el fondo del botón a `#CC0000`.

## Consola

Al crear la ventana y al cambiar su tamaño o DPI, la consola muestra el
tamaño del área cliente y el área máxima para la imagen, en píxeles y DIPs.

## Referencias en código

- `src/window/mod.rs` — configuración de la ventana (tamaño inicial,
  barra de título personalizada, radio del botón de cierre).
- `src/window/win32.rs` — creación de la ventana y salida por consola de
  las áreas cliente y de imagen.
- `src/window/hit_test.rs` — hit testing del marco personalizado y del
  botón de cerrar.
- `src/renderer/d2d.rs` — fondo, colores del botón (normal/hover) y
  rectángulo destino de la imagen.

# Interfaz de usuario — 1mageViewer (prototipo)

Descripción del aspecto y comportamiento de la ventana principal, basada en
el prototipo `core/docs/UI/viewer.svg` (1920×1080). Este documento especifica
el QUÉ (aspecto y disposición); el comportamiento funcional se especifica en
la spec activa (`specs/002-core-configuracion/spec.md`).

## Dimensiones y lienzo

- Ventana: 1920×1080 píxeles. (Tamaño del escritorio del prototipo)
- La ventana se muestra maximizada utilizando toda la ventana excepto la barra de inicio de Windows (área cliente completa: 0, 0 a 1920×1042).

## Área de imagen

- Posición: (168, 80).
- Tamaño: 1568×882 píxeles.
- Fondo: gris claro (`#D9D9D9`), representa el área donde se dibuja la imagen.
- Márgenes: 168 DIPs por la izquierda, 80 DIPs por la parte superior, y el
  resto hasta los bordes de la ventana (coherente con RF-5 de la spec 001:
  márgenes de 80 DIPs por lado).

## Fondo detrás de la imagen

- Rectángulo negro (`#000000`) con 50 % de opacidad (`fill-opacity="0.5"`).
- Cubre el área cliente completa (0, 0 a 1920×1042).
- Coherente con RF-16 de la spec 001 (fondo negro semitransparente 50 %).

## Barra inferior de controles

- Posición: (0, 978).
- Tamaño: 1920×64 píxeles.
- Fondo: `#1D1D1D` (gris muy oscuro).
- Contiene los controles de navegación y galería.

## Botón de cerrar

- Posición: esquina superior derecha, centrado en (1870, 50) con ajuste -50
  en Y (transform `matrix(1 0 0 1 1870 -50)`).
- Forma: círculo de radio 50 DIPs, relleno `#1D1D1D`.
- Coherente con RF-17 y RF-18 de la spec 001 (cuarto de círculo de 50 DIPs,
  fondo `#1D1D1D`, hover `#CC0000` y cursor de mano).

## Controles de navegación inferior

Desde la barra inferior (y=978), de izquierda a derecha:

### Botón anterior (flecha izquierda)

- Posición: (925, 967).
- Tamaño: 70×70 píxeles.
- Fondo: `#666666` (gris medio).
- Forma: cuadrado con borde redondeado.

### Barra de progreso / seek

- Posición: (928, 984).
- Tamaño: 64×36 píxeles.
- Fondo: `#D9D9D9` (gris claro).
- Representa el indicador de posición en la carpeta o el progreso de carga.

### Botón siguiente (flecha derecha)

- Posición: (856, 994).
- Tamaño: 40×40 píxeles.
- Fondo: `#D9D9D9` (gris claro).
- Forma: cuadrado.

### Galería de miniaturas

- Posición: (1000, 1005).
- Tamaño: 32×32 píxeles.
- Fondo: `#D9D9D9` (gris claro).
- Representa una miniatura en la galería de navegación (RF-49 a RF-51 de la
  spec 002).

## Controles de zoom

Dos botones de zoom en la parte superior, cerca del centro:

### Botón zoom reducir (-)

- Posición: (990, -5).
- Tamaño: 390×37 píxeles (rectángulo con esquinas redondeadas).
- Fondo: `#1D1D1D`.
- Icono: signo menos en `#D9D9D9` en (1000, 9).

### Botón zoom aumentar (+)

- Posición: (1420, -5).
- Tamaño: 390×37 píxeles (rectángulo con esquinas redondeadas).
- Fondo: `#1D1D1D`.
- Icono: signo más en `#D9D9D9` en (1431, 9).

## Botones de navegación lateral

Dos botones circulares en el centro vertical derecho de la ventana:

### Botón anterior (izquierda)

- Posición: (1848, 502).
- Forma: círculo de radio ~37.5 DIPs, relleno `#1D1D1D`.
- Icono: flecha izquierda en `#333333` en (1855, 510).

### Botón siguiente (derecha)

- Posición: (1885, 502).
- Forma: cuadrado de 35×75 píxeles, relleno `#1D1D1D`.
- Representa la flecha de navegación hacia la siguiente imagen.

## Paleta de colores

| Uso | Color | Notas |
| --- | --- | --- |
| Fondo general | `#FFFFFF` | Blanco |
| Fondo detrás de imagen | `#000000` @ 50 % | Negro semitransparente |
| Área de imagen | `#D9D9D9` | Gris claro |
| Barra inferior | `#1D1D1D` | Gris muy oscuro |
| Botón cerrar | `#1D1D1D` | Gris muy oscuro, hover `#CC0000` |
| Botón anterior (inactivo) | `#666666` | Gris medio |
| Controles (zoom, navegación) | `#1D1D1D` | Gris muy oscuro |
| Iconos de controles | `#D9D9D9` | Gris claro |
| Icono central de navegación | `#333333` | Gris oscuro |

## Comportamiento de UI especificado por comportamiento (no por aspecto)

Los controles de navegación (siguiente/anterior), galería de miniaturas y
zoom se especifican solo por comportamiento en la spec 002 (RF-29 a RF-36,
RF-49 a RF-55). El aspecto visual concreto de cada control se define en este
documento y en el prototipo SVG.

## Referencias en código

- `src/window/mod.rs` — configuración de la ventana (tamaño inicial, barra de
  título personalizada, radio del botón de cierre).
- `src/window/win32.rs` — creación de la ventana y salida por consola.
- `src/window/hit_test.rs` — hit testing del marco personalizado y del botón
  de cierre.
- `src/renderer/d2d.rs` — fondo, colores del botón (normal/hover) y
  rectángulo destino de la imagen.
- `src/app/viewer.rs` — controles de navegación, galería y zoom (spec 002).

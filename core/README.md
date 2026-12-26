# Core - Aplicación de Windows

Un visor de imágenes enfocado en una alta velocidad de carga. La edición no
destructiva es un objetivo futuro, aún no implementado.

## Estructura del Proyecto

Este crate es el visor completo (binario `1mageViewer`, lib `one1mage`,
edition 2024). Ver el `README.md` de la raíz del repositorio para la
arquitectura general y el resto de proyectos.

```text
core/
├── src/
│   ├── main.rs                    # Punto de entrada
│   ├── lib.rs                     # Declaración de módulos públicos
│   ├── files.rs                   # Información de archivos y carpetas
│   ├── hash.rs                    # Huella SHA-256
│   ├── mime_type.rs               # Tipo MIME por extensión
│   ├── cli/                       # Parseo de argumentos (ArgsOs)
│   ├── app/                       # Ciclo de vida y lógica de negocio
│   ├── models/                    # Modelos de datos
│   ├── database/                  # SQLite (rusqlite bundled) + impl. en memoria
│   ├── display/                   # Muestra de la ventana / backends
│   ├── renderer/                  # Direct2D/D3D11/DXGI/DirectComposition
│   ├── window/                    # Ventana Win32 y DPI awareness
│   ├── shell/                     # Orden del Explorador vía COM
│   ├── storage/                   # Rutas de datos/caché (+ fallback nulo)
│   └── tests inline #[cfg(test)]  # Los tests viven junto a cada módulo
├── docs/
│   └── constitution.md            # Principios innegociables del proyecto
├── resources/                     # Textos localizados (es/en)
├── skills/                        # Skills de Rust para asistir el desarrollo
└── tests/fixtures/                # Solo fixtures JPG (sin tests .rs separados)
```

## Principios de Desarrollo

- **SDD**: Lee `docs/constitution.md` y sigue el flujo por fases de `../ssd-template/prompts.md` antes de implementar nuevas funcionalidades
- **TDD**: Escribe tests primero, en módulos `#[cfg(test)]` junto al código en `src/`
- **SOLID**: Clases con una sola responsabilidad, inyección de dependencias
- **KISS**: Mantén el código simple y evolucionativo
- **DRY**: Extrae código repetitivo a funciones/módulos

## Uso

Pasa como primer argumento la ruta de un archivo existente:

```powershell
cargo run -- "C:\path\to\image.png"
```

La aplicación comprueba que la ruta sea un archivo compatible. Las rutas se
reciben como argumentos del sistema operativo, por lo que los nombres Unicode de Windows
no necesitan convertirse previamente a UTF-8. Por ahora acepta las extensiones `.jpg`,
`.jpeg`, `.jpe`, `.jfif` y `.png`, sin distinguir mayúsculas y minúsculas.

Si la ruta existe y es compatible, abre una ventana Win32 maximizada con marco y controles
propios, donde la imagen se centra con márgenes de 80 DIPs sin ampliarse más allá del
100 %. Detalle completo de la interfaz (fondo, botón de cerrar, ajuste de imagen y consola)
en [`docs/ui.md`](docs/ui.md).

## Datos locales

La aplicación guarda la base `1mage.sqlite3` y el caché bajo `%LOCALAPPDATA%\One1mage`
(o la ruta configurada/`ProgramData`, con un respaldo nulo si ninguna es utilizable).
La tabla `images` usa un UUID v5 determinista derivado del SHA-256 como ID
y mantiene el SHA-256 como valor único para evitar duplicados.
Se crea también la ruta de miniatura `cache\<2 primeros caracteres del hash>\thumb\<resto del hash>`;
la escritura y el formato de la miniatura se definirán al implementar el caché.
La tabla `image_files` conserva la carpeta absoluta y el nombre en minúsculas, con una
restricción única por ubicación y una clave foránea a `images.id`. Varias ubicaciones
pueden referirse a una misma imagen; la migración del esquema v1 al v2 conserva los datos
existentes.

Para mostrar una imagen, el loader en segundo plano consulta primero la base de datos
por ubicación (carpeta y nombre) y tamaño del archivo. Si hay coincidencia, reutiliza
sus metadatos y carga la vista previa desde la caché. Si no la hay, lee el archivo
directamente; todavía no se guarda la información en la base de datos (pendiente
según el TODO del loader).

# One1mage — notas para agentes

Visor de imágenes solo para Windows, con disposición de repo multiproyecto.
Documentación:

- `README.md` raíz (arquitectura general, mapa de proyectos)
- `core/README.md` (el proyecto `core`: el visor de imágenes)

Si la documentación contradice a `Cargo.toml` o a la CI, manda lo ejecutable.

## Alcance actual

- Por ahora se trabaja **solo en `core/`**: código, tests, dependencias y
  configuración se limitan a ese crate.
- Cada proyecto tiene sus skills, y siempre depende de los generales.
  Para implementar algo en `core/` usar `skills/` y `core/skills/`.
- No implementes nada en `winui/`, no crees crates nuevos sin que se pida
  expresamente.
  Si una tarea pareciera exigirlo, sigue solo con `core/` y avisa en
  vez de ampliar el alcance.
- Esta restricción se levanta al añadir el primer proyecto fuera de `core/`;
  en ese momento se actualiza este apartado y el mapa de proyectos del
  `README.md` raíz.

## Flujo de specs y código

`ssd-template/` es la plantilla de specs (SSD) **para todo el repositorio**:
define el formato común y cada proyecto crea las suyas en
`<proyecto>/specs/`. El flujo completo por fases (constitución → spec →
clarificación → plan → tareas → implementación → validación → cambio) está
definido en [`ssd-template/prompts.md`](ssd-template/prompts.md); el detalle
de uso y la muestra de referencia están en
[`ssd-template/README.md`](ssd-template/README.md). Para specs nuevas se
usa la skill [`skills/spec-generator/SKILL.md`](skills/spec-generator/SKILL.md),
y en `core/` mandan su `docs/constitution.md` y su `AGENTS.md`: sin spec
aprobada no se implementa nada, y cada tarea termina con los tests en verde.

## Skills según la tarea

Precarga fija al trabajar en `core/`: la constitución y el `AGENTS.md` de
`core/`, `ssd-template/prompts.md` y `skills/solid/SKILL.md` (sus `references/`,
a demanda). El resto se lee al entrar en la fase correspondiente —las
`references/` de cada skill, solo cuando su `SKILL.md` las remite—; la
carpeta de cada skill en este repo es la única fuente de verdad, sin copias:

| Cuándo | Skill a leer |
| --- | --- |
| Crear/revisar una spec | `skills/spec-generator/SKILL.md` + su plantilla |
| Escribir código/tests Rust | `core/skills/rust-tdd/SKILL.md` |
| `unsafe`, FFI, punteros | `core/skills/rust-unsafe/SKILL.md` y sus referencias de validez |
| Esquema/SQLite/migraciones | `core/skills/sqlite/SKILL.md`, `core/skills/database-design/SKILL.md` |
| Dependencias nuevas, parsers de archivos no confiables | `core/skills/rust-security/SKILL.md` |
| Publicar el binario | `core/skills/rust-crate-release/SKILL.md` |
| Async/red | Solo si se añaden: hoy `core/Cargo.toml` no tiene tokio ni red; no precargar |

## Comandos

- El único crate hoy es `core/`; **no hay workspace ni `Cargo.toml` en la raíz**.
  Ejecuta Cargo desde `core/`: `cargo run -- "<ruta-de-imagen>"`, `cargo test`,
  `cargo test <nombre_del_test>` para un solo test, `cargo bench` para los
  benchmarks de `core/benches/` (sobre las imágenes de `core/tests/fixtures/`).
- CI (`.github/workflows/core-ci.yml`, windows-latest, working-dir `core`):
  `cargo build` → `cargo build --release` → `cargo test` →
  `cargo clippy -- -D warnings` → `cargo fmt -- --check`.
- Binario `1mageViewer`, lib crate `one1mage`, edition 2024 (`core/Cargo.toml`).

## Arquitectura (puntos de entrada)

- `core/src/main.rs` → `cli::parse` (`ArgsOs`; conserva las rutas Unicode de Windows)
  → `app::viewer::Viewer` (trait `AppRunner`).
- `Viewer::run` inspecciona el archivo, muestra de inmediato la ventana Win32 vía
  `display::Display`, y luego `app::background_loader` carga imagen y datos de BD
  fuera del hilo de UI; `handle.run()` es el bucle de mensajes. No bloquees el hilo de UI.
- Módulos:
  - `app` (ciclo de vida/configuración)
  - `database` (SQLite + impl. en memoria)
  - `renderer` (Direct2D/D3D11/DXGI/DirectComposition)
  - `window` (Win32 + DPI)
  - `shell` (orden del Explorador vía COM)
  - `storage`
  - `models`.

## Cosas fáciles de pasar por alto

- Sin argumento o con ruta inexistente/no-archivo, `core/src/cli/mod.rs`
  muestra un msgbox previo a la ventana (con el detalle de uso por consola
  cuando falta el argumento) y termina; con varios archivos de imagen se
  usa solo el primero.
- Directorio de datos `%LOCALAPPDATA%\One1mage\`, archivo de BD **`1mage.sqlite3`**
  (`storage/file_system.rs`), esquema v2 migrado secuencialmente en
  `database/sqlite.rs`. El ID de imagen es un UUID v5 determinista de su SHA-256.
  La resolución de metadatos reutiliza un acierto por ruta+tamaño sin revalidar el contenido: es intencional.
- `rusqlite` usa SQLite `bundled`; no hace falta ninguna BD externa.
- `winui/` aún no tiene app (`winui/src/` vacío, solo `winui/skills/`); el visor
  publicado es el Win32/Direct2D de `core/`. No empieces WinUI ahí sin que se pida.
- `skills/`, `core/skills/`, `winui/skills/` son colecciones de skills para agentes, no
  código runtime. Lee `skills/solid/SKILL.md` (TDD primero, SOLID) antes de añadir funcionalidades.
- Los tests son módulos inline `#[cfg(test)]` bajo `core/src/`; `core/tests/`
  solo guarda fixtures JPG. Usa `tempfile` (dev-dependency) para BDs temporales.
- Comentarios/logs/docs suelen estar en español; los identificadores, en inglés: sigue el archivo.
- `core/Cargo.toml` es la fuente de verdad para las dependencias.

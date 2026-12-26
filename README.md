# One1mage

Visor de imágenes nativo para Windows, de alto rendimiento y con edición no
destructiva (en desarrollo). Este repositorio está organizado como varios
proyectos; cada proyecto documenta su detalle en su propio `README.md`.

> **Estado:** desarrollo activo únicamente en `core/`. El resto del
> repositorio (`winui/`) está en pausa y no es objeto de trabajo
> por ahora; se activará proyecto a proyecto.

## Proyectos

| Proyecto | Descripción | Detalle |
| --- | --- | --- |
| `core/` | Visor Win32/Direct2D (`1mageViewer`, lib `one1mage`) | [`core/README.md`](core/README.md) |

Al añadir un proyecto: crea su directorio con su `Cargo.toml` y su `README.md`, y
añade su fila aquí con un enlace a ese README. No hay workspace en la raíz:
los comandos de Cargo se ejecutan dentro de cada proyecto.

## Arquitectura general

- **`core/` es hoy la aplicación completa.** `winui/` contiene solo skills;
  aún no hay app WinUI.
- El flujo de `core` (ver su README para el detalle): `main` → parseo de
  argumentos → viewer → ventana Win32 mostrada de inmediato, mientras un
  loader en segundo plano resuelve imagen y metadatos (SQLite local) sin
  bloquear la UI.

## Desarrollo

- Principios: **TDD** (tests primero), **SOLID**, KISS/DRY. Lee
  [`skills/solid/SKILL.md`](skills/solid/SKILL.md) antes de implementar
  funcionalidades; hay skills de Rust en `core/skills/` y de WinUI en
  `winui/skills/` (son guía para agentes, no código runtime).
- Specs: el desarrollo sigue SSD (spec-driven development).
  [`ssd-template/`](ssd-template/README.md) es la plantilla de specs para
  todo el repositorio (prompts por fase, plantilla y muestra); cada
  proyecto guarda las suyas en `<proyecto>/specs/NNN-<nombre>/` —en `core/`,
  ver su `AGENTS.md` y `docs/constitution.md`—.
- Comandos: desde el directorio de cada crate (p. ej. `core/`):
  `cargo run`, `cargo test`, `cargo clippy -- -D warnings`,
  `cargo fmt -- --check`. La CI (`.github/workflows/core-ci.yml`) ejecuta
  build debug/release + tests + clippy + fmt en `windows-latest`.
- Idioma: comentarios, logs y documentación suelen estar en español; los
  identificadores, en inglés. Sigue el estilo del archivo que toques.
- Cuando la documentación contradiga a `Cargo.toml` o a la CI, manda el
  fuente ejecutable.

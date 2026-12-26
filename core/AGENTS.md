# AGENTS.md — 1mageViewer

## Proyecto

Visor de imagenes para Windows.

- La mayoría de los componentes se intentar implementar en una opción rápida,
pero en los posibles se implementa un fallback para en caso de fallo:

  - Render mediante Direct2D/DirectComposition >> Direct2D >> GDI+
  
- Usar practicas recomendadas de Windows en lo posible:
rutas predeterminadas y comportamientos.

## Comandos

- Ejecutar: `cargo run -- "C:\path\to\image.png"`
- Tests: `cargo test` · test simple: `cargo test <test_name>`

## Estilo

- Rust 0.1+, edición: 2024
- Identificadores en inglés; mensajes de usuario en español.

## Reglas

- Lee `docs/constitution.md` y la spec activa en `specs/` antes de tocar código.
- `../ssd-template/` es la plantilla de specs para todo el repositorio; las
  specs de este crate viven en `specs/` (ver también su `README.md`).
- Sigue el flujo por fases de [`../ssd-template/prompts.md`](../ssd-template/prompts.md)
  (constitución → spec → clarificación → plan → tareas → implementación →
  validación → cambio): sin spec aprobada y plan con tareas no se escribe código.
- Para crear una spec, usa la skill [`../skills/spec-generator/SKILL.md`](../skills/spec-generator/SKILL.md).
- Carga la skill según la tarea (rutas desde este crate; las `references/` de
  cada skill, solo cuando su `SKILL.md` las remite):

  | Cuándo | Skill a leer |
  | --- | --- |
  | Escribir código/tests Rust | `skills/rust-tdd/SKILL.md` |
  | `unsafe`, FFI, punteros | `skills/rust-unsafe/SKILL.md` y sus referencias de validez |
  | Esquema/SQLite/migraciones | `skills/sqlite/SKILL.md`, `skills/database-design/SKILL.md` |
  | Dependencias nuevas, parsers de archivos no confiables | `skills/rust-security/SKILL.md` |
  | Publicar el binario | `skills/rust-crate-release/SKILL.md` |
  | Async/red | Solo si se añaden: hoy `Cargo.toml` no tiene tokio ni red; no precargar |
- No añadas dependencias ni cambies el formato del JSON sin actualizar antes la spec.
- No modifiques archivos dentro de `specs/` salvo petición explícita.
- Para afirmar que algo es más rápido, mídlo: benchmark en `benches/` con las
  imágenes de `tests/fixtures/`, ejecutado con `cargo bench` (release) y el
  resultado anotado donde se decida. Nada de dependencias nuevas para el
  harness sin actualizar antes la spec.

## Al terminar cualquier tarea

- Ejecuta `cargo test`, `cargo clippy -- -D warnings` y `cargo fmt -- --check`
  (las tres puertas de la CI) y confirma en tu respuesta que todo pasa.

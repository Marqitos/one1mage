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
- No añadas dependencias ni cambies el formato del JSON sin actualizar antes la spec.
- No modifiques archivos dentro de `specs/` salvo petición explícita.

## Al terminar cualquier tarea

- Ejecuta `cargo test` y confirma en tu respuesta que todo pasa.

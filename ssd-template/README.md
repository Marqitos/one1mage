# ssd-template — plantilla de specs del repositorio

Esta carpeta es **la plantilla de especificación (SSD) para todo el
repositorio**: define el formato de las specs, los prompts de cada fase y
los documentos que las acompañan. Cada proyecto crea sus specs siguiendo
esta plantilla, en su propia carpeta —en `core/`:
`core/specs/NNN-<nombre-en-kebab-case>/`.

## Contenido

- `prompts.md` — el flujo por fases (constitución → spec → clarificación →
  plan → tareas → implementación → validación → cambio), con el prompt
  esencial de cada fase. Es la guía de trabajo; léela antes de implementar.
- `spec.md` — plantilla en blanco de una spec: contexto, historias, RF en
  EARS, requisitos no funcionales, casos límite, «Fuera de alcance»,
  criterios de finalización y dudas abiertas.
- `AGENTS.md` — plantilla para redactar el `AGENTS.md` de un proyecto nuevo
  a partir de este formato.
- `sample/001-habits-mvp/` — ejemplo completo y cerrado (`spec.md`,
  `plan.md`, `tasks.md`) para calibrar el nivel de detalle y la estructura.
  Es una muestra de otro proyecto (Python/pytest): se imita el formato, no
  el stack ni el dominio.

## Uso

1. Copia `spec.md` a `<proyecto>/specs/NNN-<nombre>/spec.md` y rellénala
   siguiendo la fase «Spec (entrevista)» de `prompts.md` (o la skill
   `../skills/spec-generator/SKILL.md`).
2. Genera `plan.md` y `tasks.md` en la misma carpeta, según las fases
   «Plan» y «Tareas» de `prompts.md`, imitando la estructura de la muestra.
3. Si cambia el formato de la spec, actualiza a la vez `spec.md` de esta
   carpeta y `../skills/spec-generator/spec-template.md`, que es la copia
   que usa la skill durante la entrevista.

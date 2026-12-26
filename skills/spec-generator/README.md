# spec-generator — instalación

La skill es una carpeta autocontenida con dos ficheros: `SKILL.md` (las
instrucciones, con frontmatter YAML) y `spec-template.md` (la plantilla).
El contenido es agnóstico de la herramienta; solo cambia dónde se coloca.

## Mantenimiento

`SKILL.md` es la única fuente de verdad. Para usarla en una herramienta,
copia la carpeta `spec-generator` a la ruta de skills de esa herramienta o
enlázala desde ahí. Si existe una copia en vez de un enlace, hay que sincronizarla.
Edita solo `SKILL.md` (y la plantilla `spec-template.md` cuando cambie el formato).

# Benchmarks — core

Carpeta designada para los benchmarks de rendimiento del crate. Sirven para
comprobar, con mediciones, que un cambio hace una ruta concreta más rápida
(lectura en memoria, cálculo del hash, decodificación, redimensionado para
vista previa…) antes de adoptar una estrategia frente a otra.

## Convenciones

- **Imágenes de prueba:** las de `../tests/fixtures/` (compartidas con los
  tests de integración). No dupliques imágenes aquí.
- **Ejecución:** siempre con `cargo bench` (perfil release). Compara
  antes/después sobre los mismos fixtures y la misma máquina; anota el
  resultado (mediana y fixture usado) donde se use para decidir.
- **Harness:** sin dependencias nuevas hasta que el plan de la spec lo
  decida (p. ej. un binario `harness = false` con `std::time::Instant`
  funciona en estable sin dependencias; `criterion` sería una dev-dependency
  a aprobar en la spec/plan).
- **Git:** `../tests/fixtures/.gitignore` ignora `*.jpg`; al añadir una
  imagen nueva hay que forzar su incorporación (`git add -f`).

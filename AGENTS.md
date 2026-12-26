# LoopEdiThor by m3nt41

## Stack
- Rust estable.
- egui + eframe para la interfaz gráfica nativa.
- CPAL para captura y reproducción de audio.
- rtrb para comunicación mediante buffers lock-free.
- Hound para lectura y escritura WAV.
- Serde + JSON para persistencia de sesiones.
- Prohibido: Electron, Tauri, WebView, servidores locales y dependencias web.

## Audio (no negociable)
El motor de audio es independiente del hilo de interfaz. Dentro del callback:
- Sin asignaciones dinámicas de memoria.
- Sin mutex bloqueantes.
- Sin acceso al sistema de archivos.
- Sin operaciones de interfaz.
- Sin operaciones que puedan bloquear.

Usar buffers preasignados y comunicación lock-free. Priorizar la estabilidad frente a una latencia artificialmente baja.

## Forma de trabajar
- Arquitectura modular, sencilla y mantenible, sin sobreingeniería.
- No añadir funcionalidades fuera del alcance.
- No simular métricas, formas de onda ni indicadores de funcionamiento.
- El resultado debe ser una aplicación musical funcional, no una demostración con controles simulados.
- Después de cada etapa: `cargo fmt`, `cargo check --all-targets`, `cargo clippy` y `cargo test`. Corregir los errores antes de continuar.
- No pedir aprobación para decisiones técnicas menores.

## Git
- Commit al terminar cada tarea o etapa.
- Push solo cuando yo lo pida.
- No usar `git add -A`.

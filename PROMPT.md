# LoopEdiThor — Native Rust Loop Station

Lee primero `AGENTS.md` y respétalo durante todo el desarrollo.

Desarrolla **LoopEdiThor by m3nt41**, una aplicación de escritorio nativa, inspirada en el funcionamiento de la BOSS RC-505 Loop Station.

El objetivo es crear un instrumento musical virtual independiente para grabar beatbox, guitarra, voces y sonidos ambientales, permitiendo construir ritmos mediante cinco pistas de audio simultáneas.

No es un DAW ni pretende convertirse en uno.

## 1. Diseño visual

Utiliza `references/mockup.png` como referencia visual oficial del proyecto. Respeta fielmente su composición, proporciones, distribución, estética y jerarquía.

- Estética industrial oscura, inspirada en hardware musical físico.
- Fondo negro y gris carbón.
- Superficies metálicas con profundidad visual.
- Bordes finos, biseles y sombras controladas.
- Iluminación LED en los controles activos.
- Botones circulares grandes con anillos luminosos.
- Potenciómetros rotatorios.
- Tipografía técnica, legible y compacta.
- Cinco canales distribuidos horizontalmente.
- Evitar la estética genérica de aplicaciones web, dashboards o interfaces generadas por IA.

Color de cada pista: 1 rojo, 2 violeta, 3 cian, 4 verde, 5 naranja.

Sustituye el nombre RC-505 Virtual de la referencia por **LoopEdiThor** y conserva la firma m3nt41.

La interfaz debe transmitir la sensación de estar usando un instrumento físico.

Dibuja los controles personalizados con el sistema de renderizado de egui. No utilices la imagen de referencia como fondo estático ni como sustituto de controles funcionales.

## 2. Distribución de la interfaz

### Cabecera
- Logotipo LoopEdiThor y firma m3nt41.
- Nombre de la sesión.
- BPM y compás.
- Visualizador de audio master.
- Guardar sesión, abrir sesión y configuración.

### Panel superior
- Ganancia y medidor de señal de entrada.
- Efectos master: reverb, delay y filtro.
- Metrónomo.
- Reproducción y detención global.
- Ajuste de BPM.
- Volumen master y medidor de salida.

### Cinco pistas de looping
Cada pista incluye:
- Identificador numérico.
- Forma de onda del audio grabado.
- Duración del loop.
- Control de volumen independiente.
- REC, PLAY, OVERDUB, MUTE y CLEAR.
- Botón circular principal de actuación.
- Anillo luminoso con el progreso real del loop.

Los controles deben reflejar el estado real del motor de audio.

Estados de pista: Empty, Recording, Playing, Overdubbing y Stopped. Mute funciona independientemente del estado de reproducción.

### Barra inferior
- Selector de dispositivo de entrada y de salida.
- Latencia estimada o medida, claramente identificada.
- Carga real del motor de audio.
- Estado del dispositivo de audio.

## 3. Adaptación a pantalla y escalado

Toda la interfaz debe verse a la vez en una sola ventana, sin desplazamiento ni ScrollArea.

- Trabajar en puntos lógicos de egui. egui ya aplica el DPI del sistema: no escalar dos veces.
- Diseñar sobre un lienzo base de 1280 × 640 puntos y calcular un factor único: min(ancho / 1280, alto / 640).
- Verificar en 1366 × 768 y 1920 × 1080, con escalado de Windows al 100 %, 125 % y 150 %, descontando barra de tareas y barra de título.
- Mantener las cinco pistas visibles en horizontal y conservar las proporciones del mockup.
- Si falta espacio, reducir primero márgenes y decoración. El texto no debe bajar de 11 puntos ni los botones de 28 puntos. Si el escalado uniforme incumple estos mínimos, utilizar una distribución compacta alternativa que mantenga las cinco pistas horizontales y todos los controles visibles, sin scroll.
- Definir un tamaño mínimo de ventana que respete esos límites y quepa en las combinaciones anteriores. Si alguna combinación no cabe incluso con la distribución compacta, avisarme y documentar la limitación; no ocultar controles ni introducir scroll como solución.
- Desactivar el zoom de egui con Ctrl +/- para que no rompa el layout.
- Permitir maximizar. F11 alterna pantalla completa.
- Recalcular la distribución al redimensionar.

Comprobación: separar el cálculo del layout del dibujo y añadir pruebas que confirmen, para cada resolución, que ningún control se sale del área ni se solapa con otro. Después, indicarme qué debo revisar visualmente.

## 4. Motor de audio

Implementa un motor de audio real, funcional y estable.

- Captura de audio desde el micrófono.
- Reproducción simultánea de cinco loops.
- Grabación independiente por pista.
- Overdub no destructivo, con posibilidad de deshacer la última capa.
- Mezcla de pistas en tiempo real.
- Volumen independiente por pista y volumen master.
- Monitorización directa configurable, desactivada inicialmente.
- Prevención de clipping.
- Transiciones suaves para evitar clics al iniciar, detener o repetir loops.
- Sincronización basada en muestras de audio.
- Metrónomo sincronizado con el motor.
- Cuantización opcional al compás.
- Compensación configurable de latencia de grabación.

Contempla diferencias entre las frecuencias de muestreo de entrada y salida, pérdida de dispositivos y errores de configuración.

## 5. Efectos

Tres efectos master:
- Reverb.
- Delay sincronizable con BPM.
- Filtro low-pass.

Los parámetros se modifican en tiempo real con potenciómetros. Cada efecto se activa y desactiva de forma independiente. Evita cambios abruptos que produzcan artefactos de audio.

No implementes plugins externos, VST ni cadenas de efectos complejas.

## 6. Atajos de teclado

- 1–5: seleccionar pista.
- Espacio: acción principal de la pista seleccionada.
- Q, W, E, R, T: silenciar o activar las pistas 1 a 5.
- Ctrl + Z: deshacer el último overdub de la pista seleccionada.
- Esc: detener todos los loops.
- Ctrl + S: guardar sesión.
- Ctrl + O: abrir sesión.
- F11: pantalla completa.

Acción principal: Empty → Recording → Playing → Overdubbing → Playing. Si la pista está detenida, reanuda su reproducción.

Los atajos musicales no se activan mientras el usuario escribe en campos de texto.

## 7. Persistencia local

Guardar y recuperar sesiones completas:
- Nombre, BPM y compás.
- Audio WAV de cada pista.
- Volúmenes y estados de silencio.
- Configuración de efectos.
- Configuración musical relevante.

Sin Internet, cuentas, autenticación ni almacenamiento en la nube.

## 8. Rendimiento

Equipo objetivo: Lenovo IdeaPad Gaming 3 (82EY), 8 GB de RAM, NVIDIA GTX 1650, Windows 11, audio Realtek.

- Aplicación ligera, con consumo moderado de recursos.
- Tamaño del buffer de audio configurable cuando el dispositivo lo soporte.
- Limitar la frecuencia de actualización visual cuando sea necesario. La interfaz nunca debe comprometer la estabilidad del audio.
- Límites razonables de duración de grabación para evitar un consumo descontrolado de memoria.

## 9. Etapas de implementación

### Etapa 1 — Motor funcional
Entrada y salida de audio, grabación, reproducción en loop, overdub, cinco pistas independientes y pruebas del motor. Incluye una interfaz mínima provisional para poder probarlo.

### Etapa 2 — Interfaz visual
Mockup, controles personalizados, potenciómetros, botones luminosos, formas de onda reales, anillos de progreso, escalado (sección 3) y atajos de teclado.

### Etapa 3 — Sincronización y efectos
BPM, metrónomo, cuantización, reverb, delay y filtro.

### Etapa 4 — Persistencia y estabilidad
Guardado y recuperación de sesiones, gestión de dispositivos, manejo de errores, optimización y compilación release para Windows.

Al final entrega un README con instrucciones de compilación, ejecución, configuración de audio y atajos.

**Empieza por la etapa 1 y detente al terminarla para que pruebe el audio. Dime cómo ejecutarla y qué debo comprobar.**

**Filosofía del proyecto: más tiempo haciendo música, menos tiempo desarrollando software.**

# LoopEdiThor by m3nt41

![LoopEdiThor en Windows con cinco pistas y los controles de grabación y mezcla](assets/loopedithor-screenshot.png)

Estación de loops nativa para Windows. Graba y superpone capas en cinco pistas, aísla una con **SOLO** y toca sobre la mezcla con **REC MIX**. Guarda tus proyectos localmente o exporta la mezcla y tus interpretaciones a MP3.

## Compilar y ejecutar

Se necesita Rust estable para `x86_64-pc-windows-msvc`, las herramientas de compilación de C++ de Visual Studio y el SDK de Windows. Ejecuta este comando desde PowerShell en la carpeta del proyecto.

```powershell
cargo build --release --locked
.\target\release\loopedithor.exe
```

Si Rust se instaló en `.cargo-home` y `.rustup` dentro del proyecto, configura esas rutas primero en la misma terminal.

```powershell
$env:RUSTUP_HOME = Join-Path $PWD '.rustup'
$env:CARGO_HOME = Join-Path $PWD '.cargo-home'
$env:Path = "$env:CARGO_HOME\bin;$env:Path"
```

Si `cargo` no encuentra `link.exe`, abre **Developer PowerShell for VS** y vuelve a ejecutar los comandos desde la carpeta del proyecto.

### Acceso directo en el Escritorio

Después de compilar, ejecuta este comando desde la carpeta del proyecto. Crea **LoopEdiThor** en el Escritorio de Windows con el icono del proyecto. El acceso abre la compilación de `target\release`, así que seguirá apuntando al ejecutable cuando vuelvas a compilar en la misma carpeta.

```powershell
.\scripts\Create-DesktopShortcut.ps1
```

## Probar el audio

1. Elige los dispositivos en **CFG** o pulsa las etiquetas de entrada y salida del pie. El valor inicial usa los predeterminados de Windows. Habla y comprueba que el medidor **Entrada** responde. **MONITOR** empieza desactivado.
2. Activa **Cuantizar** y elige una duración en la cabecera. Pulsa **REC** o el botón circular de una pista vacía. La toma comienza al pulsar y se cierra tras la duración elegida. Si una pista ya suena, la nueva entra en su misma fase musical. En grabación libre, vuelve a pulsar para cerrar.
3. Pulsa **OVERDUB** (o **DUB** en la vista compacta). Con duración sincronizada, la capa empieza al pulsar y se cierra tras una vuelta del loop. En modo manual, pulsa otra vez para cerrar. **UNDO** recupera el sonido y la forma de onda anteriores.
4. Graba en las otras pistas mientras la primera sigue sonando. **SOLO** aísla una pista mientras las demás conservan su posición. Vuelve a pulsarlo para recuperar la mezcla. **MUTE** conserva su ajuste durante el solo. Los controles de transporte de arriba actúan sobre todas las pistas.
5. Si se pierde un dispositivo, **Reintentar audio** recupera las muestras capturadas hasta la interrupción. También puedes aplicar otra entrada o salida desde **CFG**. Para abrir un micrófono en Windows, revisa los permisos de micrófono para aplicaciones de escritorio.

**CLEAR ALL** arma el borrado durante 2,5 segundos. Pulsa otra vez cuando aparezca **¿BORRAR TODO?** para vaciar las cinco pistas y descartar tomas, capas y acciones pendientes. Pulsa `Esc` para cancelar. La grabación general puede continuar mientras vacías las pistas.

Los potenciómetros de entrada y salida se ajustan arrastrando. El doble clic restablece su valor inicial. En el pie, **Est.** muestra la latencia estimada de salida y **Motor** muestra el tiempo de renderizado como porcentaje de la duración de un bloque de audio.

Los loops son mono. El límite es de 60 segundos por pista a 48 kHz o menos, y de 30 segundos a 96 kHz. Al llegar al límite, la pista comienza a reproducirse. Guarda la sesión antes de salir para conservar las tomas.

En **CFG** puedes seleccionar el búfer cuando los dispositivos admiten el tamaño elegido. **Automático** usa el tamaño predeterminado de CPAL. La **compensación automática de grabación** está activa inicialmente. Estima la latencia de entrada, la cola interna de captura y la latencia de salida para alinear una toma con el pulso que escuchas. Se fija al empezar cada toma y conserva la duración del loop y las pausas tocadas. Si necesitas calibrarla a mano, desactiva esa opción y elige entre 0 y 250 ms. El pie muestra solo la latencia de salida.

LoopEdiThor graba la señal que entrega la entrada seleccionada. Si el jack o el controlador devuelve parte de la salida a esa entrada, la grabación también la contiene.

## Tempo y efectos

- Arrastra el BPM hacia arriba o abajo en la cabecera. Haz doble clic para escribir una cifra exacta y pulsa `Enter` para aplicarla o `Esc` para cancelar. Pulsa la métrica para elegir de 2/4 a 8/4. Para una frase de ocho pulsos con acento cada cuatro, elige 4/4 y una duración de 2 compases.
- El selector junto a **Metrónomo** ofrece **Apagado**, **Visual** y **Audible**. El botón enciende o apaga el último modo usado. Las luces marcan el pulso y la primera luz del compás es roja. Ajusta el volumen del clic en **CFG**.
- Activa **Cuantizar** y elige **1, 2, 4 u 8 compases** en la cabecera. **REC** empieza inmediatamente y termina solo. El tiempo restante y el anillo muestran el avance de la toma. Para overdub, la duración es una vuelta de la pista. **STOP** permite terminar antes.
- La cabecera indica si la próxima toma es libre, sigue el reloj o toma como referencia una pista audible. La fase se guarda con cada pista sincronizada, así que puedes detenerla y reanudarla en el punto correspondiente del ciclo.
- **Manual al compás** conserva el armado y cierre en el siguiente primer tiempo. Con **Cuantizar** apagado, grabas y cierras en el momento de cada pulsación. **Esc** cancela las acciones pendientes y detiene las pistas.
- **REV**, **DLY** y **LPF** encienden la reverb, el delay y el filtro paso bajo. Los potenciómetros ajustan la cantidad de reverb y delay y la frecuencia del filtro. El delay usa una negra al sincronizarse, o 375 ms en modo libre (en **CFG**).
- El BPM cambia el reloj, el metrónomo y el delay sincronizado. Los loops ya grabados conservan su duración original.

Puedes comprobar el pulso sin grabar una toma. Activa **Metrónomo**, cambia entre 3/4 y 4/4 y comprueba el acento y el indicador del primer tiempo. `cargo test --locked` comprueba también los límites de compás, el overdub, la compensación, los efectos y el intercambio de sesiones con señales controladas.

## Sesiones

- El icono de guardar o `Ctrl+S` guarda un archivo `.loopedithor`. Cierra las tomas y cancela las acciones en cola antes de guardar. Puedes guardar mientras se reproducen los loops.
- El icono de abrir o `Ctrl+O` abre una sesión local. Los loops abiertos quedan detenidos. Pulsa **Reanudar** para escucharlos.
- El archivo contiene un `session.json` y un WAV mono de 32 bits flotantes por pista con audio. Incluye el nombre, el tempo, el compás, el metrónomo, la duración sincronizada, la fase de las pistas, la compensación, los efectos, las ganancias, los faders **LOOPS** y **VOZ** y los ajustes de volumen, **SOLO** y **MUTE**. Las sesiones anteriores abren con ambos faders al 100 %. El WAV guarda la mezcla acumulada de cada pista. El historial de deshacer pertenece a la sesión en ejecución.
- Si cambia la frecuencia de salida, el motor convierte las muestras conservando la duración siempre que quepan en el límite de la nueva frecuencia. La sesión anterior sigue abierta si falla la apertura de un archivo o de otro dispositivo.

## Grabación general y MP3

- **REC MIX** empieza a grabar los loops que suenan, los efectos y el micrófono en una sola toma. Pulsa el botón otra vez para terminar. La voz entra en la toma aunque **MONITOR** esté apagado. El metrónomo queda fuera de la mezcla digital.
- **LOOPS** ajusta en conjunto el nivel de las pistas y sus efectos en la salida y en **REC MIX**. **VOZ** ajusta el nivel en **REC MIX** de la señal que pasa por **ENTRADA**. Con **MONITOR** activo, también ajusta cuánto de esa señal escuchas. Las pistas y las capas siguen grabándose con la ganancia de **ENTRADA**.
- Los medidores junto a los faders muestran los picos después de cada fader y antes del volumen master. Puedes preparar el balance con **MONITOR** apagado y antes de pulsar **REC MIX**.
- **MP3 → Última grabación general** exporta la toma. Se conserva en memoria hasta la siguiente grabación general o hasta cerrar la aplicación. El límite es de 5 minutos a 48 kHz o menos y de 2 minutos y medio a 96 kHz.
- **MP3 → Mezcla de pistas** exporta las pistas de la sesión, incluso si están detenidas. Respeta **SOLO**, **MUTE**, los volúmenes, los efectos y el nivel de **LOOPS**. La mezcla dura lo que el loop audible más largo. Usa **REC MIX** si quieres elegir la duración o grabar cambios mientras tocas.
- La exportación produce un MP3 mono y requiere `ffmpeg` con `libmp3lame` en el `PATH`. Guarda la sesión como `.loopedithor` si quieres volver a editar las pistas por separado.

Comprueba el codificador desde PowerShell con este comando.

```powershell
ffmpeg -hide_banner -encoders | Select-String libmp3lame
```

## Atajos

| Tecla | Acción |
| --- | --- |
| `1`–`5` | Seleccionar pista |
| `Espacio` | Acción principal de la pista seleccionada |
| `Q` `W` `E` `R` `T` | Silenciar o activar las pistas 1 a 5 |
| `Ctrl+Z` | Deshacer la última capa de la pista seleccionada |
| `Ctrl+S` | Guardar sesión |
| `Ctrl+O` | Abrir sesión |
| `Esc` | Cancelar la confirmación de **CLEAR ALL** o detener todos los loops |
| `F11` | Alternar pantalla completa |

Los atajos musicales se suspenden al editar el nombre de la sesión o el BPM y mientras hay un selector abierto.

## Comprobar el escalado en Windows

Prueba la ventana a 1366 × 768 y 1920 × 1080 con el escalado al 100 %, 125 % y 150 %. Maximiza la ventana y vuelve a reducirla hasta que aparezca la distribución compacta. Verifica que las cinco pistas sigan en horizontal, que los botones y el pie sigan visibles y que **F11** vuelva al tamaño anterior al salir de pantalla completa. Las pruebas de geometría cubren esa matriz con espacio reservado para el título, la barra de tareas y los bordes de la ventana.

## Pruebas

```powershell
cargo fmt --check
cargo check --all-targets --locked
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

Con FFmpeg instalado, `cargo test --locked -- --include-ignored` incluye la prueba que exporta y vuelve a decodificar un MP3.

## Roadmap

Las ideas pendientes para la [próxima revisión de diseño](ROADMAP.md) están anotadas para discutirlas antes de implementarlas.

## Licencia

LoopEdiThor se distribuye bajo la [licencia MIT](LICENSE).

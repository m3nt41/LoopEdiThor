# LoopEdiThor by m3nt41

Estación de loops de escritorio para Windows con cinco pistas, formas de onda reales, sincronización al compás y efectos master.

## Compilar y ejecutar

Se necesita Rust estable para `x86_64-pc-windows-msvc`, las herramientas de compilación de C++ de Visual Studio y el SDK de Windows. Ejecuta este comando desde PowerShell en la carpeta del proyecto.

```powershell
cargo run --release --locked
```

Si Rust se instaló en `.cargo-home` y `.rustup` dentro del proyecto, configura esas rutas primero en la misma terminal.

```powershell
$env:RUSTUP_HOME = Join-Path $PWD '.rustup'
$env:CARGO_HOME = Join-Path $PWD '.cargo-home'
$env:Path = "$env:CARGO_HOME\bin;$env:Path"
```

Si `cargo` no encuentra `link.exe`, abre **Developer PowerShell for VS** y vuelve a ejecutar los comandos desde la carpeta del proyecto. Una vez compilada, también puedes abrir `target\release\loopedithor.exe` directamente.

## Probar el audio

1. Selecciona el micrófono y los auriculares predeterminados en Windows antes de abrir la aplicación. Habla y comprueba que el medidor **Entrada** responde. **Escuchar entrada** empieza desactivado. Actívalo con auriculares si quieres oír el micrófono directamente.
2. Pulsa **REC** o el botón circular de la pista 1. Cuando el motor arranca la toma, se enciende el botón y aparece **GRABANDO** con la duración real. Vuelve a pulsarlo para cerrar el loop. Comprueba que se repite sin un clic marcado y que el anillo vuelve al inicio en cada vuelta.
3. Pulsa **OVERDUB** (o **DUB** en la vista compacta), graba otro sonido y vuelve a pulsarlo para cerrar la capa. Pulsa **UNDO** y comprueba que se recuperan el sonido y la forma de onda anteriores.
4. Graba en las otras pistas mientras la primera sigue sonando. Prueba **VOL**, **MUTE**, **STOP** y **PLAY**. Los controles de transporte de arriba actúan sobre todas las pistas.
5. Si Windows no abre un dispositivo, revisa el dispositivo predeterminado y los permisos de micrófono para aplicaciones de escritorio. Pulsa **Reintentar audio** cuando aparezca el error.

Los potenciómetros de entrada y salida se ajustan arrastrando. El doble clic restablece su valor inicial. En el pie, **Est.** muestra la latencia estimada de salida y **Motor** muestra el tiempo de renderizado como porcentaje de la duración de un bloque de audio.

Los loops son mono y viven en memoria. El límite es de 60 segundos por pista a 48 kHz o menos, y de 30 segundos a 96 kHz. Al llegar al límite, la pista comienza a reproducirse. Cerrar la aplicación o reiniciar el motor descarta los loops. Guardar y abrir sesiones corresponde a la etapa 4.

## Tempo y efectos

- Ajusta el BPM con **−** y **+**. **CFG** permite editar el valor y elegir compases de 2/4 a 7/4.
- Activa **Metrónomo** para oír el pulso y su primer tiempo acentuado. El indicador de la cabecera muestra el tiempo actual.
- Con **Cuantizar** activo, el inicio y el cierre de la grabación y del overdub se ejecutan en el siguiente primer tiempo. La pista muestra la acción en cola. Repite la acción para cancelarla. **Esc** cancela las acciones en cola y detiene las pistas.
- **REV**, **DLY** y **LPF** encienden la reverb, el delay y el filtro paso bajo. Los potenciómetros ajustan la cantidad de reverb y delay y la frecuencia del filtro. El delay usa una negra al sincronizarse, o 375 ms en modo libre (en **CFG**).
- El BPM cambia el reloj, el metrónomo y el delay sincronizado. Los loops ya grabados conservan su duración original.

## Atajos

| Tecla | Acción |
| --- | --- |
| `1`–`5` | Seleccionar pista |
| `Espacio` | Acción principal de la pista seleccionada |
| `Q` `W` `E` `R` `T` | Silenciar o activar las pistas 1 a 5 |
| `Ctrl+Z` | Deshacer la última capa de la pista seleccionada |
| `Esc` | Detener todos los loops |
| `F11` | Alternar pantalla completa |

Los atajos musicales se suspenden al editar el nombre de la sesión.

## Comprobar el escalado en Windows

Prueba la ventana a 1366 × 768 y 1920 × 1080 con el escalado al 100 %, 125 % y 150 %. Maximiza la ventana y vuelve a reducirla hasta que aparezca la distribución compacta. Verifica que las cinco pistas sigan en horizontal, que los botones y el pie sigan visibles y que **F11** vuelva al tamaño anterior al salir de pantalla completa. Las pruebas de geometría cubren esa matriz con espacio reservado para el título, la barra de tareas y los bordes de la ventana.

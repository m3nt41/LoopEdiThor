# Próxima revisión de diseño

La idea es usar el panel principal como consola para tocar en vivo.

## Tempo y compás en la cabecera

- Implementado. El BPM se ajusta con arrastre vertical o doble clic. El compás y la duración de la toma se eligen en selectores de la cabecera.
- La cabecera muestra el pulso del reloj y la referencia de la próxima toma. Los loops grabados conservan su duración cuando cambia el BPM.

## Metrónomo y ajustes técnicos

- Implementado. El botón del metrónomo recupera el último modo usado y el selector contiguo permite elegir **Apagado**, **Visual** o **Audible**.
- **CFG** reúne los dispositivos de entrada y salida, el búfer, la compensación de grabación, el volumen del metrónomo y la opción de delay libre o sincronizado.

## Botones de transporte

- Implementado. **Reanudar**, **Detener** y **REC MIX** tienen icono y etiqueta en la vista normal e icono con ayuda emergente en la compacta. El contador sigue visible mientras se graba la mezcla.
- **SYNC** muestra el número de compases o **MAN** para el modo manual al compás. **MONITOR** y **SYNC** se iluminan al activarse.

## Borrado global

- Implementado. **CLEAR ALL** queda a la derecha del metrónomo. La primera pulsación muestra **¿BORRAR TODO?** en rojo fijo durante 2,5 segundos. Una segunda pulsación deliberada confirma el borrado de las cinco pistas.
- **Esc** desarma la confirmación y recupera su función de parada. Al confirmar, el motor descarta las tomas, capas y acciones en cola de las pistas.

## Mezcla en vivo para REC MIX

- **LOOPS**. Un fader para el conjunto de las cinco pistas, después de sus volúmenes, **SOLO**, **MUTE** y los efectos. Ajusta cuánto acompañamiento se escucha y cuánto entra en **REC MIX**, conservando el equilibrio entre pistas.
- **VOZ**. Un fader para el micrófono o instrumento en la mezcla general. **ENTRADA** sigue ajustando la señal con la que se graban las pistas y las capas. **VOZ** ajusta la señal que recibe **REC MIX** y la que se escucha al activar **MONITOR**. Mantener la compensación de latencia del micrófono en la toma general.
- Probar los dos faders juntos y visibles en el panel principal, cerca de **REC MIX**. Añadir medidores para **LOOPS** y **VOZ** después de sus faders y antes del volumen master, para poder preparar el balance con el monitor apagado y antes de grabar. Revisar el espacio de la vista compacta. Si hace falta plegar el grupo, dejarlo accesible también antes de activar **REC MIX**.
- Evaluar **DIM** manual después de probar ambos faders. Probar una atenuación temporal de 3 o 6 dB en los loops y una transición suave al recuperar el nivel. Dejar para otra revisión el ducking automático, que respondería al nivel del micrófono.

## Orden propuesto

Probar el grupo **LOOPS / VOZ** con una toma real de voz encima de varias pistas.

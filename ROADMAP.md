# Próxima revisión de diseño

La idea es usar el panel principal como consola para tocar en vivo.

## Tempo y compás en la cabecera

- Implementado. El BPM se ajusta con arrastre vertical o doble clic. El compás y la duración de la toma se eligen en selectores de la cabecera.
- La cabecera muestra el pulso del reloj y la referencia de la próxima toma. Los loops grabados conservan su duración cuando cambia el BPM.

## Metrónomo y ajustes técnicos

- Implementado. El bloque del metrónomo reúne el interruptor, que recupera el último modo usado, y el selector **Apagado**, **Visual** o **Audible**.
- **CFG** reúne los dispositivos de entrada y salida, el búfer, la compensación de grabación, el volumen del metrónomo y la opción de delay libre o sincronizado.

## Botones de transporte

- Implementado. **Reanudar**, **Detener** y **REC MIX** muestran el icono a la izquierda de la etiqueta en ambas vistas y en pantalla completa. El contador sigue visible mientras se graba la mezcla.
- **SYNC** muestra el número de compases o **MAN** para el modo manual al compás. **MONITOR** y **SYNC** se iluminan al activarse.

## Borrado global

- Implementado. **CLEAR ALL** queda a la derecha del metrónomo. La primera pulsación muestra **¿BORRAR TODO?** en rojo fijo durante 2,5 segundos. Una segunda pulsación deliberada confirma el borrado de las cinco pistas.
- **Esc** desarma la confirmación y recupera su función de parada. Al confirmar, el motor descarta las tomas, capas y acciones en cola de las pistas.

## Mezcla en vivo para REC MIX

- Implementado. **LOOPS** ajusta el conjunto de pistas después de sus volúmenes, **SOLO**, **MUTE** y efectos.
- **VOZ** ajusta el nivel de la entrada en **REC MIX** y **MONITOR**. **ENTRADA** conserva el control de la señal que se graba en pistas y capas. La grabación general conserva la compensación de latencia.
- Ambos faders quedan juntos debajo del transporte en las vistas normal y compacta. Sus medidores muestran el nivel después de cada fader y antes del volumen master.
- Evaluar **DIM** manual después de probar ambos faders. Probar una atenuación temporal de 3 o 6 dB en los loops y una transición suave al recuperar el nivel. Dejar para otra revisión el ducking automático, que respondería al nivel del micrófono.

## Orden propuesto

Probar el grupo **LOOPS / VOZ** con una toma real de voz encima de varias pistas y evaluar **DIM** manual.

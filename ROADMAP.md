# Próxima revisión de diseño

La idea es usar el panel principal como consola para tocar en vivo.

## Tempo y compás en la cabecera

- Implementado. El BPM se ajusta con arrastre vertical o doble clic. El compás y la duración de la toma se eligen en selectores de la cabecera.
- La cabecera muestra el pulso del reloj y la referencia de la próxima toma. Los loops grabados conservan su duración cuando cambia el BPM.

## Metrónomo y ajustes técnicos

- Implementado. El botón del metrónomo recupera el último modo usado y el selector contiguo permite elegir **Apagado**, **Visual** o **Audible**.
- **CFG** reúne los dispositivos de entrada y salida, el búfer, la compensación de grabación, el volumen del metrónomo y la opción de delay libre o sincronizado.

## Botones de transporte

- Usar símbolos reconocibles para **Reanudar**, **Detener** y **REC MIX**. Probar icono y etiqueta en vista normal e iconos con ayuda emergente en la compacta.
- Conservar una sigla o etiqueta de estado en **Cuantizar** y **Monitor** cuando el icono sea ambiguo. Mantener visible la duración de la toma en **SYNC** y distinguir los estados activos del gris de reposo.

## Borrado global

- Situar **CLEAR ALL** cerca del transporte, con separación visual respecto a **DETENER** y **REC MIX**.
- Probar una confirmación integrada en el botón. La primera pulsación lo arma y muestra **¿BORRAR TODO?** en rojo durante 2,5 segundos. Una segunda pulsación dentro del plazo confirma el borrado de las cinco pistas. Si vence el plazo, se desarma. Evaluar el parpadeo y filtrar los dobles clics accidentales.
- Probar que **Esc** desarme la confirmación mientras esté activa y conserve su función de parada el resto del tiempo. Revisar el comportamiento si hay una toma, una capa o una acción en cola cuando se confirma el borrado.

## Mezcla en vivo para REC MIX

- **LOOPS**. Un fader para el conjunto de las cinco pistas, después de sus volúmenes, **SOLO**, **MUTE** y los efectos. Ajusta cuánto acompañamiento se escucha y cuánto entra en **REC MIX**, conservando el equilibrio entre pistas.
- **VOZ**. Un fader para el micrófono o instrumento en la mezcla general. **ENTRADA** sigue ajustando la señal con la que se graban las pistas y las capas. **VOZ** ajusta la señal que recibe **REC MIX** y la que se escucha al activar **MONITOR**. Mantener la compensación de latencia del micrófono en la toma general.
- Probar los dos faders juntos y visibles en el panel principal, cerca de **REC MIX**. Añadir medidores para **LOOPS** y **VOZ** después de sus faders y antes del volumen master, para poder preparar el balance con el monitor apagado y antes de grabar. Revisar el espacio de la vista compacta. Si hace falta plegar el grupo, dejarlo accesible también antes de activar **REC MIX**.
- Evaluar **DIM** manual después de probar ambos faders. Probar una atenuación temporal de 3 o 6 dB en los loops y una transición suave al recuperar el nivel. Dejar para otra revisión el ducking automático, que respondería al nivel del micrófono.

## Orden propuesto

Continuar con los iconos del transporte y el espacio para **CLEAR ALL** en las vistas normal y compacta.

Con el transporte reorganizado, probar el grupo **LOOPS / VOZ** con una toma real de voz encima de varias pistas.

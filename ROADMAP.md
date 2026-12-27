# Próxima revisión de diseño

La idea es usar el panel principal como consola para tocar en vivo. Estas propuestas se revisarán antes de cambiar la interfaz.

## Tempo y compás en la cabecera

- Reunir el BPM, la métrica y la duración de la grabación sincronizada en el cuadro de tempo. Probar el arrastre vertical para ajustar el BPM y el doble clic para escribir una cifra exacta.
- Abrir un selector breve al pulsar la métrica o la duración. Mostrar claramente el número de tiempos por compás y el número de compases que durará la toma.
- Retirar **−** y **+** cuando funcione la edición directa. Evaluar la rueda sobre el BPM como atajo opcional y comprobar que mover el ratón durante una interpretación no provoque cambios involuntarios.
- Probar los cambios con un loop en marcha. Actualmente los loops grabados conservan su duración cuando cambia el BPM y una pista audible puede fijar la referencia de la siguiente toma. La cabecera debe permitir entender qué referencia se está usando.

## Metrónomo y ajustes técnicos

- Llevar al panel principal los estados **Apagado**, **Visual** y **Audible**. Probar un botón principal para encender o apagar y un selector visible al lado para escoger el modo. Valorar el ciclo de tres estados si se puede elegir **Visual** sin pasar por **Audible**.
- Mantener en **CFG** los dispositivos de entrada y salida, el búfer, la compensación de grabación, el volumen del metrónomo y la opción de delay libre o sincronizado.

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
- Probar los dos faders juntos y visibles en el panel principal, cerca de **REC MIX**. Añadir medidores para **LOOPS** y **VOZ** después de sus faders y antes del volumen master, para poder preparar el balance con el monitor apagado y antes de grabar. Revisar el espacio de la vista compacta cuando salgan los botones **−** y **+**. Si hace falta plegar el grupo, dejarlo accesible también antes de activar **REC MIX**.
- Evaluar **DIM** manual después de probar ambos faders. Probar una atenuación temporal de 3 o 6 dB en los loops y una transición suave al recuperar el nivel. Dejar para otra revisión el ducking automático, que respondería al nivel del micrófono.

## Orden propuesto

Empezar por la cabecera y el acceso directo al modo del metrónomo. Probarlos en la vista normal y en la compacta antes de decidir cuánto espacio queda para los iconos y **CLEAR ALL**.

Con el transporte reorganizado, probar el grupo **LOOPS / VOZ** con una toma real de voz encima de varias pistas.

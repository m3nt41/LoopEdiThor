# LoopEdiThor by m3nt41

Estación de loops de escritorio para Windows. La etapa 1 incluye un motor de audio y una interfaz provisional para probar cinco pistas simultáneas.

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
2. Pulsa **Grabar** en la pista 1. Graba unos segundos y pulsa **Cerrar loop**. Comprueba que se repite, que avanza el indicador de posición y que el cierre suena sin un clic marcado.
3. Pulsa **Añadir capa**, graba otro sonido y pulsa **Cerrar capa**. Deben escucharse los dos sonidos juntos. Pulsa **Deshacer capa** y comprueba que se conserva la toma original.
4. Graba en las otras pistas mientras la primera sigue sonando. Prueba **Vol.**, **Silenciar**, **Detener** y **Reanudar**. Verifica que **Detener todas** y **Reanudar todas** afectan a todo el conjunto.
5. Si Windows no abre un dispositivo, revisa el dispositivo predeterminado y los permisos de micrófono para aplicaciones de escritorio. Pulsa **Reintentar audio** cuando aparezca el error.

Los loops son mono y viven en memoria. El límite es de 60 segundos por pista a 48 kHz o menos, y de 30 segundos a 96 kHz. Al llegar al límite, la pista comienza a reproducirse. Cerrar la aplicación o reiniciar el motor descarta los loops. La interfaz definitiva, los atajos, la sincronización y el guardado corresponden a etapas posteriores.

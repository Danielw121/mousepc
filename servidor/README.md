# Servidor de MousePC en Rust

El servidor nuevo, en Rust, que reemplaza a `servidor_pc/` (Python). Habla el mismo protocolo (v2), así que la app de Android no cambia.

```
servidor/
  core/   lo común a todos los sistemas: red UDP, PIN, protocolo, configuración,
          y el hilo de volumen/música (tests con `cargo test`)
  app/    el programa `mousepc.exe`
    src/windows/   SendInput, Core Audio, controles multimedia de Windows,
                   icono de bandeja y ventana de configuración (Win32 nativo),
                   inicio con Windows (registro / tarea programada / tarea MSIX)
```

Linux, cuando toque, agrega `app/src/linux/` (uinput, PipeWire, MPRIS, AppIndicator) e implementa los mismos `Input` y `MediaSource` de `core/src/platform.rs`.

## Compilar

Hace falta Rust (https://rustup.rs) y Visual Studio Build Tools con "Desarrollo para el escritorio con C++".

```powershell
cd servidor
cargo test --workspace
cargo build --release      # -> target\release\mousepc.exe
```

## Probar al lado del MousePC instalado

Con `MOUSEPC_CONFIG_DIR`, usa otra carpeta de configuración y otro candado de "una sola instancia". Así puede correr junto al MousePC normal; cámbiale el puerto en su `config.json`.

```powershell
$env:MOUSEPC_CONFIG_DIR = "$env:TEMP\mousepc-dev"
cargo run
```

## Microsoft Store

El programa ya sabe si corre empaquetado (MSIX). En ese caso:
- usa la tarea de inicio del paquete (`MousePCStartup`) en vez del registro;
- oculta la opción "iniciar como administrador".

El manifiesto MSIX va en la fase siguiente.

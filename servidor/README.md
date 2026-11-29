# Servidor de MousePC en Rust

El programa del PC, en Rust (reemplazó a la versión Python desde la 1.5.0). Habla el protocolo v2 con la app de Android.

```
servidor/
  core/   lo común a todos los sistemas: red UDP, PIN, protocolo, configuración,
          y el hilo de volumen/música (tests con `cargo test`)
  app/    el programa `mousepc.exe`
    src/windows/   SendInput, Core Audio, controles multimedia de Windows,
                   icono de bandeja y ventana de configuración (Win32 nativo),
                   inicio con Windows (registro / tarea programada / tarea MSIX),
                   instalador integrado (install.rs)
  pruebas/         prueba de punta a punta del instalador (solo en el CI)
```

## Instalador integrado

El mismo `MousePC-Windows.exe` que se descarga se instala solo. Abierto desde fuera de su carpeta, ofrece **Instalar** (o **Actualizar** si hay otra versión) o **Abrir sin instalar**.

- Se instala en `%LOCALAPPDATA%\Programs\MousePC\MousePC.exe`, con accesos en Inicio y escritorio.
- Queda registrado en *Configuración → Aplicaciones*.
- No pide permisos de administrador.

| Comando | Qué hace |
|---|---|
| `MousePC-Windows.exe --install [--autostart]` | instala sin preguntar |
| `MousePC.exe --uninstall [--quiet] [--purge]` | desinstala (`--purge` borra también la configuración) |
| `--portable` | abre sin ofrecer instalar |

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

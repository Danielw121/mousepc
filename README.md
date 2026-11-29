# MousePC

Controla el mouse y el teclado de tu PC con Windows (y tu Android TV / Google TV) desde un teléfono Android, por WiFi:
como un **touchpad**, como un **air mouse con el giroscopio** o escribiendo con el teclado del teléfono,
y como **control remoto con joystick** para tu televisor.

**Descargas y guía:** https://danielw121.github.io/mousepc/

| | |
|---|---|
| 📱 **App Android** | [MousePC.apk](https://github.com/Danielw121/mousepc/releases/latest/download/MousePC.apk) (Android 8+) |
| 💻 **Programa Windows** | [MousePC-Windows.exe](https://github.com/Danielw121/mousepc/releases/latest/download/MousePC-Windows.exe) (Windows 10/11, menos de 1 MB) |

## Cómo se usa

1. En el PC: abre **`MousePC-Windows.exe`** y elige **Instalar**. Se instala para tu usuario (sin administrador),
   crea accesos directos y lo registra en *Configuración → Aplicaciones*. ¿No quieres instalar? Elige *Abrir sin instalar*.
   Para actualizar, abre el `.exe` de la versión nueva: cierra la anterior y la reemplaza conservando tu PIN.
2. Aparece un icono de mouse junto al reloj. Con clic derecho ves el **PIN**, la IP, lo activas/desactivas, lo configuras o lo cierras.
3. En el teléfono: instala `MousePC.apk`, conéctate a la misma WiFi, elige tu PC e ingresa el PIN.

La primera vez, Windows pregunta por el firewall: permite el acceso en **redes privadas**.

Si el mouse deja de responder en una ventana, es porque esa ventana corre **como administrador** (p. ej. el Administrador de tareas)
y Windows no deja controlarla: MousePC avisa en el PC y en el teléfono. Usa *clic derecho en el icono → Ejecutar como administrador*.

### Gestos

| Gesto | Acción |
|---|---|
| Deslizar 1 dedo | Mover el puntero (con aceleración) |
| Tocar con 1 / 2 / 3 dedos | Clic izquierdo / derecho / central |
| Deslizar 2 dedos | Scroll |
| Tocar, volver a tocar y deslizar | Arrastrar |
| Modo giroscopio (se activa en Ajustes) | Mantén apretado y apunta moviendo el teléfono; toque corto = clic |

Además: barra de **volumen del PC** que deja elegir la **salida de audio** si hay varias (y los botones de volumen del teléfono lo controlan),
**controles de música y video** cuando algo suena en el PC (pausar, ±10 segundos, anterior y siguiente), **sonido y vibración** al hacer clic,
y un **icono que sigue al dedo** (círculo, patita de gato, átomo, puntero grande o estrella) que se elige en Ajustes.

## Control remoto de TV (Android TV / Google TV)

En la app elige **Televisor**. La TV aparece sola si está en la misma WiFi (o escribe su IP); la primera vez muestra
un código de 6 caracteres para emparejar. No necesita el programa del PC.

- **Joystick** en el centro: arrastra la perilla para moverte por la interfaz (más lejos = más rápido) y tócala para **OK**.
- Encendido, entrada HDMI, ajustes de la TV, **Atrás / Inicio / Silencio**, volumen, canal y reproducción.
- **Apps** en dos filas: YouTube, Netflix, Prime Video, Disney+, Max y Spotify.
- **Teclado**: lo que escribes en el teléfono aparece en la búsqueda de la TV.
- Vibración al tocar cada botón (firme en OK) y los botones de volumen del teléfono controlan la TV.

Funciona con Sony, TCL, Hisense, Philips, Xiaomi, Chromecast con Google TV y otras TVs con Android TV / Google TV.

## Varios PCs y televisores

La app recuerda cada PC y TV a los que te conectas. **Toca el nombre en la barra superior** para cambiar de uno a otro
(por ejemplo del PC a la TV) sin volver a escribir IP ni PIN, quitar uno de la lista o conectar uno nuevo.

## Estructura

```
app_android/    App Android (Kotlin + Jetpack Compose)
servidor/       Programa del PC (Rust)
  core/             lo común: servidor UDP, PIN, protocolo, configuración, volumen y música
  app/src/windows/  Windows: mouse/teclado, audio, bandeja, configuración e instalador integrado
  pruebas/          prueba del instalador (la corre el CI)
docs/           Página web (GitHub Pages)
.github/        Workflow que compila y publica cada versión
```

## Desarrollo

**Programa del PC** (Rust y Visual Studio Build Tools con C++); más detalles en [servidor/README.md](servidor/README.md):

```powershell
cd servidor
cargo test --workspace
cargo build --release      # -> target\release\mousepc.exe
```

Instalación sin preguntas (por ejemplo en varios PCs): `MousePC-Windows.exe --install --autostart`;
desinstalar: `MousePC.exe --uninstall --quiet`.

**App** (JDK 17+ y Android SDK, o ábrela en Android Studio):

```powershell
cd app_android
.\gradlew.bat assembleRelease
```

### Publicar una versión

```powershell
git tag v1.0.1
git push origin v1.0.1
```

GitHub Actions compila el APK firmado y `MousePC-Windows.exe` (probando antes el instalador) y crea la Release. La página de descargas siempre apunta a la última.
La firma del APK usa los secrets `MOUSEPC_KEYSTORE_BASE64` y `MOUSEPC_KEYSTORE_PASSWORD`.

## Protocolo

UDP en el puerto 5005, mensajes JSON:

| App → PC | Significado |
|---|---|
| `{"t":"disc"}` | Buscar PCs (broadcast) → `here` |
| `{"t":"hello","pin":"1234","name":"…"}` | Conectar → `ok` / `off` / `badpin` / `blocked` |
| `{"t":"ping"}` | Cada 2 s → `pong` |
| `{"t":"m","dx":1.5,"dy":-2}` | Mover (relativo) |
| `{"t":"c","b":"l"}`, `d`, `u` | Clic / apretar / soltar (`l`, `r`, `m`) |
| `{"t":"s","v":-12,"h":0}` | Scroll (120 = un paso de rueda) |
| `{"t":"txt","s":"hola"}`, `{"t":"key","k":"enter"}` | Teclado |
| `{"t":"bye"}` | Desconectar |

**Seguridad:** solo acepta teléfonos con el PIN correcto. Tras 5 PIN incorrectos bloquea esa IP 1 minuto.
Está pensado para la red de tu casa, no para exponerlo a internet.

## Licencia

[MIT](LICENSE)

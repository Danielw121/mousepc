package com.mousepc.app.tv

import android.content.Context
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.io.IOException
import java.math.BigInteger
import java.net.InetSocketAddress
import java.security.MessageDigest
import java.security.cert.X509Certificate
import java.security.interfaces.RSAPublicKey
import java.util.concurrent.Executors
import javax.net.ssl.SSLException
import javax.net.ssl.SSLSocket
import kotlin.concurrent.thread

enum class TvState { IDLE, CONNECTING, WAITING_CODE, CHECKING_CODE, CONNECTED, RECONNECTING, ERROR }

/** Teclas de Android (KeyEvent) que entiende la TV. */
object TvKey {
    const val HOME = 3
    const val BACK = 4
    const val DPAD_UP = 19
    const val DPAD_DOWN = 20
    const val DPAD_LEFT = 21
    const val DPAD_RIGHT = 22
    const val DPAD_CENTER = 23
    const val VOLUME_UP = 24
    const val VOLUME_DOWN = 25
    const val POWER = 26
    const val ENTER = 66
    const val DEL = 67
    const val MENU = 82
    const val MEDIA_PLAY_PAUSE = 85
    const val MEDIA_NEXT = 87
    const val MEDIA_PREVIOUS = 88
    const val MEDIA_REWIND = 89
    const val MEDIA_FAST_FORWARD = 90
    const val CHANNEL_UP = 166
    const val CHANNEL_DOWN = 167
    const val MUTE = 164
    const val SETTINGS = 176
    const val TV_INPUT = 178
}

/**
 * Control remoto de Android TV / Google TV (el mismo protocolo que la app oficial de Google):
 *  - Emparejar (puerto 6467): la TV muestra un código de 6 caracteres que se escribe en el teléfono.
 *  - Controlar (puerto 6466): conexión cifrada por la que van las teclas, el texto y las apps.
 */
class AndroidTvRemote(context: Context) {
    private val prefs = context.getSharedPreferences("mousepc_tv", Context.MODE_PRIVATE)
    private val main = Handler(Looper.getMainLooper())
    private val sender = Executors.newSingleThreadExecutor()

    var state by mutableStateOf(TvState.IDLE)
        private set
    var error by mutableStateOf<String?>(null)
        private set
    var tvName by mutableStateOf("")
        private set
    var isOn by mutableStateOf(true)
        private set
    /** Volumen de la TV (0..max) si la TV lo informa. */
    var volume by mutableStateOf<Triple<Int, Int, Boolean>?>(null)
        private set

    @Volatile private var host = ""
    @Volatile private var wanted = false // el usuario quiere estar conectado
    @Volatile private var session: SSLSocket? = null
    @Volatile private var pairing: SSLSocket? = null
    @Volatile private var generation = 0 // cambia en cada conexión nueva: hilos viejos se callan
    private var imeCounter = 0
    private var imeField = 0
    @Volatile private var configured = false // la TV mandó su configuración (nos aceptó)
    @Volatile private var active = FEATURES.toLong()

    val lastHost: String get() = prefs.getString("lastHost", "") ?: ""
    val lastName: String get() = prefs.getString("lastName", "") ?: ""

    // ------------------------------------------------------------ conexión
    fun connect(host: String, name: String) {
        disconnect(keepState = true)
        val h = host.trim()
        this.host = h
        tvName = name.ifBlank { h }
        prefs.edit().putString("lastHost", h).putString("lastName", tvName).apply()
        wanted = true
        error = null
        state = TvState.CONNECTING
        val gen = ++generation
        thread(isDaemon = true, name = "atv-connect") { openSession(gen, allowPairing = true) }
    }

    fun disconnect(keepState: Boolean = false) {
        wanted = false
        generation++
        closeQuietly(session); session = null
        closeQuietly(pairing); pairing = null
        volume = null
        if (!keepState) {
            state = TvState.IDLE
            error = null
        }
    }

    /** Cancela el emparejamiento (la TV quita el código de la pantalla). */
    fun cancelPairing() = disconnect()

    private fun post(gen: Int, block: () -> Unit) = main.post { if (gen == generation) block() }

    private fun openSession(gen: Int, allowPairing: Boolean) {
        val s: SSLSocket
        try {
            s = tcpConnect(6466)
        } catch (e: IOException) {
            Log.w(TAG, "sin conexión TCP con la TV", e)
            post(gen) {
                if (state == TvState.RECONNECTING) scheduleReconnect(gen)
                else fail("No se pudo conectar con la TV. ¿Está encendida y en la misma WiFi?")
            }
            return
        }
        try {
            s.startHandshake()
            val cert = s.session.peerCertificates.firstOrNull() as? X509Certificate
            val pinned = prefs.getString("pin_$host", null)
            if (cert != null && pinned != null && TvIdentity.fingerprint(cert) != pinned) {
                throw SSLException("La TV presentó otro certificado")
            }
        } catch (e: Exception) {
            // La TV respondió pero cortó el saludo cifrado: no conoce este teléfono (o cambió).
            Log.w(TAG, "la TV rechazó el saludo", e)
            closeQuietly(s)
            if (allowPairing) startPairing(gen)
            else post(gen) { if (wanted) scheduleReconnect(gen) }
            return
        }
        if (gen != generation) {
            closeQuietly(s); return
        }
        session = s
        runSession(gen, s, firstTry = allowPairing)
    }

    private fun tcpConnect(port: Int): SSLSocket {
        val ctx = TvIdentity.sslContext()
        val s = ctx.socketFactory.createSocket() as SSLSocket
        try {
            s.connect(InetSocketAddress(host, port), 5000)
        } catch (e: IOException) {
            closeQuietly(s); throw e
        }
        s.soTimeout = 20_000 // la TV manda un "ping" cada pocos segundos
        return s
    }

    private fun tlsConnect(port: Int): SSLSocket = tcpConnect(port).also { it.startHandshake() }

    private fun runSession(gen: Int, s: SSLSocket, firstTry: Boolean) {
        configured = false
        try {
            val inp = s.inputStream
            while (gen == generation) {
                handleRemote(gen, PbMsg(readDelimited(inp)))
            }
        } catch (_: Exception) {
        }
        closeQuietly(s)
        if (gen != generation) return
        if (!configured && firstTry) {
            // La TV cortó antes de saludar: no reconoce este teléfono, hay que emparejar.
            startPairing(gen)
            return
        }
        post(gen) { if (wanted) scheduleReconnect(gen) }
    }

    private fun scheduleReconnect(gen: Int) {
        state = TvState.RECONNECTING
        main.postDelayed({
            if (gen == generation && wanted) {
                thread(isDaemon = true, name = "atv-reconnect") { openSession(gen, allowPairing = false) }
            }
        }, 2500)
    }

    private fun fail(msg: String) {
        wanted = false
        error = msg
        state = TvState.ERROR
    }

    // ------------------------------------------------------------ mensajes del control remoto
    private fun handleRemote(gen: Int, m: PbMsg) {
        val reply: Pb? = when {
            m.has(1) -> { // remote_configure: la TV dice qué sabe hacer; respondemos lo mismo
                configured = true
                val supported = m.msg(1)?.int(1) ?: 0
                active = FEATURES.toLong() and (if (supported == 0L) FEATURES.toLong() else supported)
                Pb().msg(1) {
                    int(1, active)
                    msg(2) {
                        str(1, Build.MODEL ?: "Android")
                        str(2, Build.MANUFACTURER ?: "Android")
                        int(3, 1)
                        str(4, "1")
                        str(5, "atvremote")
                        str(6, "1.0.0")
                    }
                }
            }
            m.has(2) -> Pb().msg(2) { int(1, active) } // remote_set_active
            m.has(8) -> Pb().msg(9) { int(1, m.msg(8)?.int(1) ?: 0) } // ping -> pong
            m.has(40) -> { // remote_start: la TV está lista
                val on = m.msg(40)?.bool(1) ?: true
                post(gen) {
                    isOn = on
                    state = TvState.CONNECTED
                    error = null
                }
                null
            }
            m.has(50) -> { // volumen de la TV
                m.msg(50)?.let { v ->
                    val level = v.int(7).toInt()
                    val max = v.int(6).toInt()
                    val muted = v.bool(8)
                    post(gen) { volume = Triple(level, max, muted) }
                }
                null
            }
            m.has(20) -> { // remote_ime_key_inject: hay un campo de texto activo
                m.msg(20)?.let { k ->
                    k.msg(1)?.let { imeCounter = it.int(1).toInt() }
                    k.msg(2)?.let { imeField = it.int(1).toInt() }
                }
                null
            }
            m.has(22) -> {
                m.msg(22)?.msg(2)?.let { imeField = it.int(1).toInt() }
                null
            }
            m.has(21) -> {
                m.msg(21)?.let { b ->
                    if (imeCounter == 0) imeCounter = b.int(1).toInt()
                    if (imeField == 0) imeField = b.int(2).toInt()
                }
                null
            }
            else -> null
        }
        if (reply != null) send(reply)
    }

    private fun send(msg: Pb) {
        val s = session ?: return
        val bytes = msg.toBytes()
        sender.execute {
            try {
                writeDelimited(s.outputStream, bytes)
            } catch (_: IOException) {
                closeQuietly(s) // el hilo lector se entera y reconecta
            }
        }
    }

    // ------------------------------------------------------------ comandos
    fun key(code: Int, direction: Int = SHORT) {
        if (state != TvState.CONNECTED) return
        send(Pb().msg(10) { int(1, code); int(2, direction) })
    }

    fun longPress(code: Int, start: Boolean) = key(code, if (start) START_LONG else END_LONG)

    /** Abre una app por su enlace (p. ej. "https://www.youtube.com"). */
    fun openApp(link: String) {
        if (state != TvState.CONNECTED) return
        send(Pb().msg(90) { str(1, link) })
    }

    /** Reemplaza el texto del campo que está activo en la TV (búsquedas, contraseñas WiFi, etc.). */
    fun setText(text: String) {
        if (state != TvState.CONNECTED) return
        send(Pb().msg(21) {
            int(1, imeCounter)
            int(2, imeField)
            msg(3) {
                int(1, 1)
                msg(2) { int(1, text.length); int(2, text.length); str(3, text) }
            }
        })
    }

    // ------------------------------------------------------------ emparejar
    private fun startPairing(gen: Int) {
        try {
            val p = tlsConnect(6467)
            if (gen != generation) {
                closeQuietly(p); return
            }
            pairing = p
            p.soTimeout = 10_000
            val out = p.outputStream
            val inp = p.inputStream
            writeDelimited(out, outer { msg(10) { str(1, "atvremote"); str(2, "MousePC (${Build.MODEL})") } })
            while (true) {
                val m = PbMsg(readDelimited(inp))
                if (m.int(2) != STATUS_OK) throw IOException("La TV respondió ${m.int(2)}")
                when {
                    m.has(11) -> writeDelimited(out, outer {
                        msg(20) { msg(1) { int(1, ENCODING_HEX); int(2, 6) }; int(3, ROLE_INPUT) }
                    })
                    m.has(20) -> writeDelimited(out, outer {
                        msg(30) { msg(1) { int(1, ENCODING_HEX); int(2, 6) }; int(2, ROLE_INPUT) }
                    })
                    m.has(31) -> break // la TV ya muestra el código
                }
            }
            p.soTimeout = 0
            post(gen) {
                state = TvState.WAITING_CODE
                error = null
            }
        } catch (e: Exception) {
            Log.w(TAG, "falló el emparejamiento", e)
            closeQuietly(pairing); pairing = null
            post(gen) { fail("No se pudo emparejar: la TV no respondió. ¿Es una Android TV o Google TV?") }
        }
    }

    /** El usuario escribió el código que muestra la TV. */
    fun submitCode(codeRaw: String) {
        val code = codeRaw.trim().uppercase()
        val p = pairing ?: return
        val gen = generation
        if (code.length != 6 || !code.all { it in "0123456789ABCDEF" }) {
            error = "El código tiene 6 caracteres (números y letras de la A a la F)."
            return
        }
        state = TvState.CHECKING_CODE
        error = null
        thread(isDaemon = true, name = "atv-pair") {
            try {
                val (_, clientCert) = TvIdentity.keyAndCert()
                val serverCert = p.session.peerCertificates.first() as X509Certificate
                val c = clientCert.publicKey as RSAPublicKey
                val s = serverCert.publicKey as RSAPublicKey
                val sha = MessageDigest.getInstance("SHA-256")
                sha.update(unsigned(c.modulus)); sha.update(unsigned(c.publicExponent))
                sha.update(unsigned(s.modulus)); sha.update(unsigned(s.publicExponent))
                sha.update(code.substring(2).chunked(2).map { it.toInt(16).toByte() }.toByteArray())
                val secret = sha.digest()
                if ((secret[0].toInt() and 0xFF) != code.substring(0, 2).toInt(16)) {
                    post(gen) {
                        state = TvState.WAITING_CODE
                        error = "Ese código no coincide. Revísalo en la TV."
                    }
                    return@thread
                }
                p.soTimeout = 10_000
                writeDelimited(p.outputStream, outer { msg(40) { bytes(1, secret) } })
                val m = PbMsg(readDelimited(p.inputStream))
                if (m.int(2) != STATUS_OK || !m.has(41)) throw IOException("código rechazado")
                prefs.edit().putString("pin_$host", TvIdentity.fingerprint(serverCert)).apply()
                closeQuietly(p); pairing = null
                post(gen) { state = TvState.CONNECTING }
                openSession(gen, allowPairing = false)
            } catch (e: Exception) {
                Log.w(TAG, "la TV no aceptó el código", e)
                closeQuietly(p); pairing = null
                post(gen) { fail("La TV no aceptó el código. Inténtalo de nuevo.") }
            }
        }
    }

    private fun outer(block: Pb.() -> Unit) = Pb().int(1, 2).int(2, STATUS_OK).apply(block).toBytes()

    private fun unsigned(n: BigInteger): ByteArray {
        val b = n.toByteArray()
        return if (b.size > 1 && b[0] == 0.toByte()) b.copyOfRange(1, b.size) else b
    }

    private fun closeQuietly(s: java.io.Closeable?) {
        try {
            s?.close()
        } catch (_: Exception) {
        }
    }

    companion object {
        const val SHORT = 3
        const val START_LONG = 1
        const val END_LONG = 2
        private const val STATUS_OK = 200L
        private const val ENCODING_HEX = 3
        private const val ROLE_INPUT = 1
        private const val TAG = "MousePC-TV"
        // PING | KEY | IME | POWER | VOLUME | APP_LINK
        private const val FEATURES = 1 or 2 or 4 or 32 or 64 or 512
    }
}

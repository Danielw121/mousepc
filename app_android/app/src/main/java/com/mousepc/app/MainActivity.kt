package com.mousepc.app

import android.os.Bundle
import android.view.KeyEvent
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.material3.darkColorScheme
import androidx.compose.ui.graphics.Color
import com.mousepc.app.ui.ConnectScreen
import com.mousepc.app.ui.ControlScreen
import com.mousepc.app.ui.TvRemoteScreen
import com.mousepc.app.tv.TvKey
import com.mousepc.app.tv.TvState

class MainActivity : ComponentActivity() {
    private val app get() = application as MousePcApp

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            MaterialTheme(
                colorScheme = darkColorScheme(
                    primary = Color(0xFF8AB4FF),
                    onPrimary = Color(0xFF00296B),
                    primaryContainer = Color(0xFF1F4A9E),
                    onPrimaryContainer = Color(0xFFDAE2FF),
                    background = Color(0xFF121318),
                    surface = Color(0xFF121318),
                ),
            ) {
                val conn = app.connection
                val inControl = conn.state == ConnState.CONNECTED ||
                    conn.state == ConnState.SERVER_OFF ||
                    conn.state == ConnState.LOST
                val tv = app.tv
                val tvActive = tv.state == TvState.CONNECTED || tv.state == TvState.RECONNECTING
                // Cada equipo al que te conectas queda en el selector de la barra superior.
                LaunchedEffect(conn.state) {
                    if (conn.state == ConnState.CONNECTED) {
                        val st = app.settings
                        app.devices.remember(SavedDevice("pc", st.lastHost, conn.serverName.ifBlank { st.lastHost }, st.port, st.pin))
                    }
                }
                LaunchedEffect(tv.state) {
                    if (tv.state == TvState.CONNECTED) app.devices.remember(SavedDevice("tv", tv.lastHost, tv.tvName))
                }
                when {
                    tvActive -> TvRemoteScreen(tv, app.settings)
                    inControl -> ControlScreen(conn, app.settings)
                    else -> ConnectScreen(conn, app.settings, tv, app.tvDiscovery)
                }
            }
        }
    }

    /** Con la opción activa, los botones de volumen del teléfono cambian el volumen del PC. */
    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        val code = event.keyCode
        val isVolume = code == KeyEvent.KEYCODE_VOLUME_UP || code == KeyEvent.KEYCODE_VOLUME_DOWN
        if (isVolume && app.settings.hwVolumeKeys && app.tv.state == TvState.CONNECTED) {
            if (event.action == KeyEvent.ACTION_DOWN) {
                app.tv.key(if (code == KeyEvent.KEYCODE_VOLUME_UP) TvKey.VOLUME_UP else TvKey.VOLUME_DOWN)
            }
            return true
        }
        if (isVolume && app.settings.hwVolumeKeys && app.connection.state == ConnState.CONNECTED) {
            if (event.action == KeyEvent.ACTION_DOWN) {
                app.connection.volumeStep(app.settings.audioDevice, if (code == KeyEvent.KEYCODE_VOLUME_UP) "up" else "down")
            }
            return true
        }
        return super.dispatchKeyEvent(event)
    }

    override fun onDestroy() {
        // Al cerrar la app (no al girar la pantalla) avisa al PC.
        if (isFinishing) {
            app.connection.disconnect()
            app.tv.disconnect()
        }
        super.onDestroy()
    }
}

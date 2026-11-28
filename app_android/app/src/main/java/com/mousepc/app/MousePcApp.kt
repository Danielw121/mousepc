package com.mousepc.app

import android.app.Application
import android.os.Build
import com.mousepc.app.tv.AndroidTvRemote
import com.mousepc.app.tv.TvDiscovery

/** Guarda la conexión y los ajustes durante toda la vida de la app. */
class MousePcApp : Application() {
    val settings by lazy { AppSettings(this) }
    val connection by lazy { PcConnection(Build.MODEL ?: "Android") }
    val feedback by lazy { Feedback(this, settings) }
    val tv by lazy { AndroidTvRemote(this) }
    val tvDiscovery by lazy { TvDiscovery(this) }
    val devices by lazy { SavedDevices(this) }

    /** Cambia a otro PC o TV recordado (se desconecta del actual). */
    fun switchTo(d: SavedDevice) {
        if (d.isTv) {
            connection.disconnect()
            settings.target = "tv"
            tv.connect(d.host, d.name)
        } else {
            tv.disconnect()
            connection.disconnect()
            settings.target = "pc"
            settings.lastHost = d.host
            settings.port = d.port
            settings.pin = d.pin
            connection.connect(d.host, d.port, d.pin)
        }
    }

    /** Vuelve a la pantalla de inicio para buscar o agregar otro equipo. */
    fun disconnectAll() {
        connection.disconnect()
        tv.disconnect()
    }
}

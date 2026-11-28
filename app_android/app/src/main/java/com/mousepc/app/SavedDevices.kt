package com.mousepc.app

import android.content.Context
import androidx.compose.runtime.mutableStateListOf
import org.json.JSONArray
import org.json.JSONObject

/** Un PC o TV al que ya te conectaste: aparece en el selector de la barra superior. */
data class SavedDevice(
    val kind: String, // "pc" | "tv"
    val host: String,
    val name: String,
    val port: Int = 5005,
    val pin: String = "",
) {
    val isTv get() = kind == "tv"
}

/** Lista de PCs y TVs recordados (el más reciente primero), guardada en el teléfono. */
class SavedDevices(context: Context) {
    private val prefs = context.getSharedPreferences("mousepc_devices", Context.MODE_PRIVATE)
    val list = mutableStateListOf<SavedDevice>()

    init {
        try {
            val a = JSONArray(prefs.getString("list", "[]"))
            for (i in 0 until a.length()) {
                val o = a.getJSONObject(i)
                list += SavedDevice(o.getString("k"), o.getString("h"), o.optString("n"), o.optInt("p", 5005), o.optString("pin"))
            }
        } catch (_: Exception) {
        }
    }

    fun remember(d: SavedDevice) {
        val i = list.indexOfFirst { it.kind == d.kind && it.host == d.host }
        if (i == 0 && list[0] == d) return
        if (i >= 0) list.removeAt(i)
        list.add(0, d)
        while (list.size > 12) list.removeAt(list.lastIndex)
        save()
    }

    fun forget(d: SavedDevice) {
        list.removeAll { it.kind == d.kind && it.host == d.host }
        save()
    }

    private fun save() {
        val a = JSONArray()
        list.forEach { d ->
            a.put(JSONObject().put("k", d.kind).put("h", d.host).put("n", d.name).put("p", d.port).put("pin", d.pin))
        }
        prefs.edit().putString("list", a.toString()).apply()
    }
}

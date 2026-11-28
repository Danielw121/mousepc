package com.mousepc.app.tv

import java.io.ByteArrayOutputStream
import java.io.EOFException
import java.io.InputStream
import java.io.OutputStream

/**
 * Protobuf mínimo (solo lo que usa el protocolo del control remoto de Android TV):
 * enteros (varint), textos/bytes y mensajes anidados.
 */
class Pb {
    private val out = ByteArrayOutputStream()

    fun int(field: Int, v: Long): Pb {
        tag(field, 0); writeVarint(out, v); return this
    }

    fun int(field: Int, v: Int) = int(field, v.toLong())

    fun bool(field: Int, v: Boolean) = int(field, if (v) 1L else 0L)

    fun bytes(field: Int, b: ByteArray): Pb {
        tag(field, 2); writeVarint(out, b.size.toLong()); out.write(b); return this
    }

    fun str(field: Int, s: String) = bytes(field, s.toByteArray(Charsets.UTF_8))

    fun msg(field: Int, block: Pb.() -> Unit) = bytes(field, Pb().apply(block).toBytes())

    fun toBytes(): ByteArray = out.toByteArray()

    private fun tag(field: Int, wire: Int) = writeVarint(out, ((field shl 3) or wire).toLong())
}

/** Mensaje leído: número de campo -> valores (Long para enteros, ByteArray para el resto). */
class PbMsg(bytes: ByteArray) {
    private val fields = HashMap<Int, MutableList<Any>>()

    init {
        var i = 0
        while (i < bytes.size) {
            val (key, a) = readVarint(bytes, i); i = a
            val field = (key ushr 3).toInt()
            val value: Any = when ((key and 7).toInt()) {
                0 -> readVarint(bytes, i).also { i = it.second }.first
                1 -> bytes.copyOfRange(i, i + 8).also { i += 8 }
                2 -> {
                    val (n, b) = readVarint(bytes, i)
                    bytes.copyOfRange(b, b + n.toInt()).also { i = b + n.toInt() }
                }
                5 -> bytes.copyOfRange(i, i + 4).also { i += 4 }
                else -> throw IllegalArgumentException("tipo de campo desconocido")
            }
            fields.getOrPut(field) { mutableListOf() } += value
        }
    }

    fun has(field: Int) = fields.containsKey(field)
    fun int(field: Int, def: Long = 0) = (fields[field]?.firstOrNull() as? Long) ?: def
    fun bool(field: Int) = int(field) != 0L
    fun bytes(field: Int) = fields[field]?.firstOrNull() as? ByteArray
    fun str(field: Int) = bytes(field)?.toString(Charsets.UTF_8) ?: ""
    fun msg(field: Int) = bytes(field)?.let { PbMsg(it) }
}

fun writeVarint(out: OutputStream, value: Long) {
    var v = value
    while (true) {
        if (v and 0x7FL.inv() == 0L) {
            out.write(v.toInt()); return
        }
        out.write(((v and 0x7F) or 0x80).toInt())
        v = v ushr 7
    }
}

private fun readVarint(b: ByteArray, start: Int): Pair<Long, Int> {
    var i = start
    var shift = 0
    var r = 0L
    while (true) {
        val c = b[i++].toInt() and 0xFF
        r = r or ((c and 0x7F).toLong() shl shift)
        if (c < 0x80) return r to i
        shift += 7
    }
}

/** Mensajes con su largo delante (varint), como los manda la TV. */
fun writeDelimited(out: OutputStream, msg: ByteArray) {
    val buf = ByteArrayOutputStream()
    writeVarint(buf, msg.size.toLong())
    buf.write(msg)
    out.write(buf.toByteArray())
    out.flush()
}

fun readDelimited(inp: InputStream): ByteArray {
    var shift = 0
    var len = 0L
    while (true) {
        val c = inp.read()
        if (c < 0) throw EOFException()
        len = len or ((c and 0x7F).toLong() shl shift)
        if (c < 0x80) break
        shift += 7
    }
    if (len > 1_000_000) throw EOFException("mensaje demasiado grande")
    val data = ByteArray(len.toInt())
    var off = 0
    while (off < data.size) {
        val n = inp.read(data, off, data.size - off)
        if (n < 0) throw EOFException()
        off += n
    }
    return data
}

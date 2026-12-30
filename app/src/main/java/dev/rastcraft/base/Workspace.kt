package dev.rastcraft.base

import org.json.JSONArray
import java.security.MessageDigest

internal data class Caret(val line: Int = 0, val column: Int = 0)

internal class Workspace(raw: String?) {
    private val slots = linkedMapOf<String, Caret>()
    val files get() = slots.keys.toList()

    init {
        runCatching {
            val rows = JSONArray(raw ?: "[]")
            for (i in 0 until rows.length()) {
                val row = rows.optJSONArray(i) ?: continue
                val name = row.optString(0)
                if (name.isNotBlank()) slots[name] = Caret(row.optInt(1).coerceAtLeast(0),
                    row.optInt(2).coerceAtLeast(0))
            }
        }
    }

    fun open(name: String) = slots.getOrPut(name) { Caret() }
    fun remember(name: String, pos: Caret) { if (name in slots) slots[name] = pos }
    fun close(name: String) { slots.remove(name) }

    fun neighbour(name: String, direction: Int): String? {
        val list = files
        val index = list.indexOf(name)
        return if (index < 0 || list.size < 2) null
        else list[(index + direction + list.size) % list.size]
    }

    fun encode(): String = JSONArray().apply {
        slots.forEach { (name, pos) -> put(JSONArray().put(name).put(pos.line).put(pos.column)) }
    }.toString()
}

/** Confined to the serial worker. Queued saves use the last successful revision. */
internal class Revision(initial: String) {
    private var disk = initial

    fun save(text: String, write: (String) -> Unit) {
        if (disk == text) return
        val digest = MessageDigest.getInstance("SHA-256").digest(disk.toByteArray())
        val hex = digest.joinToString("") { "%02x".format(it) }
        write("$hex\n$text")
        disk = text
    }
}

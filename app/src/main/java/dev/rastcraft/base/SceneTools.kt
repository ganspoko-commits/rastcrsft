package dev.rastcraft.base

import android.app.AlertDialog
import android.graphics.Color
import android.os.Handler
import android.widget.*
import org.json.JSONArray
import org.json.JSONObject

/** All native calls run on the same queue as the preview. Only one selected node crosses JNI. */
internal class SceneTools(
    private val host: MainActivity,
    private val handler: Handler,
    private val project: String,
    private val status: TextView,
    private val refresh: () -> Unit
) {
    private var waiting = false
    var closed = false
    private fun message(text: String) {
        status.text = "  $text"
    }

    private fun send(op: String, data: String = "", done: (String) -> Unit = {
        message(it)
        refresh()
    }) {
        if (waiting || closed) return
        waiting = true
        handler.post {
            val result = runCatching { host.sceneRequest(project, "edit.$op", data) }
            host.runOnUiThread {
                waiting = false
                if (!closed && !host.isDestroyed && !host.isFinishing) {
                    result.fold(done) { message(it.message ?: "Ошибка") }
                }
            }
        }
    }

    fun undo() = send("undo")
    fun redo() = send("redo")

    fun pick(x: Float, y: Float, dx: Float, dy: Float) {
        send("pick", JSONArray(listOf(x, y)).toString()) { raw ->
            if (raw == "null") {
                message("Здесь нет объекта. Для навигации включите «Камера»")
            } else {
                val n = JSONObject(raw)
                if (dx == 0f && dy == 0f) inspector(n)
                else send("move", JSONArray(listOf(n.getLong("id"), dx, dy)).toString())
            }
        }
    }

    fun tree() = send("tree") { raw ->
        val rows = JSONArray(raw)
        val children = mutableMapOf<Long, MutableList<JSONArray>>()
        for (i in 0 until rows.length()) {
            val row = rows.getJSONArray(i)
            children.getOrPut(row.getLong(1)) { mutableListOf() }.add(row)
        }
        val labels = mutableListOf<String>()
        val ids = mutableListOf<Long>()
        val stack = ArrayDeque<Pair<JSONArray, Int>>()
        fun push(parent: Long, depth: Int) {
            children[parent]?.asReversed()?.forEach { stack.addLast(it to depth) }
        }
        push(0, 0)
        while (stack.isNotEmpty()) {
            val (row, depth) = stack.removeLast()
            val id = row.getLong(0)
            ids.add(id)
            labels.add("    ".repeat(depth) + "#$id   " + row.getString(2))
            push(id, depth + 1)
        }
        AlertDialog.Builder(host).setTitle("Иерархия • ${ids.size}")
            .setItems(labels.toTypedArray()) { _, i ->
                send("get", ids[i].toString()) { if (it != "null") inspector(JSONObject(it)) }
            }.setNegativeButton("Закрыть", null).show()
    }

    private fun form() = LinearLayout(host).apply {
        orientation = LinearLayout.VERTICAL
        val pad = (16 * resources.displayMetrics.density).toInt()
        setPadding(pad, pad, pad, pad)
    }

    private fun LinearLayout.field(label: String, value: Any): EditText {
        addView(TextView(host).apply { text = label; setTextColor(Color.rgb(104, 221, 193)) })
        return EditText(host).also {
            it.setSingleLine()
            it.setText(value.toString())
            addView(it)
        }
    }

    private fun EditText.number(): Double =
        text.toString().trim().replace(',', '.').toDoubleOrNull()?.takeIf { it.isFinite() }
            ?: throw IllegalArgumentException("Проверьте число")

    fun gravity() = send("gravity") { raw ->
        val data = JSONArray(raw)
        val panel = form()
        val x = panel.field("X", data.getDouble(0))
        val y = panel.field("Y", data.getDouble(1))
        AlertDialog.Builder(host).setTitle("Гравитация").setView(panel)
            .setPositiveButton("Сохранить") { _, _ ->
                runCatching { send("gravity", JSONArray(listOf(x.number(), y.number())).toString()) }
                    .onFailure { message("Проверьте ускорение") }
            }.setNegativeButton("Отмена", null).show()
    }

    fun add(shape: String, x: Float, y: Float) {
        inspector(JSONObject().put("id", 0).put("name", if (shape == "circle") "Круг" else "Блок")
            .put("shape", shape).put("x", x.toDouble()).put("y", y.toDouble())
            .put("width", if (shape == "circle") 1 else 3).put("height", 1)
            .put("color", if (shape == "circle") 0xff9966 else 0x43d3c3).put("physics", "none"))
    }

    private fun inspector(n: JSONObject) {
        val id = n.getLong("id")
        val circle = n.getString("shape") == "circle"
        val panel = form()
        val name = panel.field("Имя", n.getString("name"))
        val parent = panel.field("ID родителя • 0 для корня", n.optLong("parent"))
        val x = panel.field("Локальная X", n.getDouble("x"))
        val y = panel.field("Локальная Y", n.getDouble("y"))
        val width = panel.field(if (circle) "Диаметр" else "Ширина", n.getDouble("width"))
        val height = if (circle) width else panel.field("Высота", n.getDouble("height"))
        val angle = panel.field("Угол в градусах", Math.toDegrees(n.optDouble("angle", 0.0)))
        val rgb = panel.field("Цвет RGB • 6 цифр HEX", "%06X".format(n.getInt("color")))
        val types = listOf("none", "fixed", "dynamic")
        val physics = Spinner(host).apply {
            adapter = ArrayAdapter(host, android.R.layout.simple_spinner_dropdown_item,
                listOf("Без физики", "Неподвижное тело", "Динамическое тело"))
            setSelection(types.indexOf(n.getString("physics")))
        }
        panel.addView(physics)
        val vx = panel.field("Скорость X", n.optDouble("vx", 0.0))
        val vy = panel.field("Скорость Y", n.optDouble("vy", 0.0))
        val builder = AlertDialog.Builder(host)
            .setTitle((if (circle) "Круг" else "Прямоугольник") + if (id == 0L) "" else " • #$id")
            .setView(ScrollView(host).apply { addView(panel) })
            .setNegativeButton("Отмена", null).setPositiveButton("Сохранить", null)
        if (id != 0L) builder.setNeutralButton("Удалить") { _, _ ->
            AlertDialog.Builder(host).setMessage("Удалить объект #$id?")
                .setPositiveButton("Удалить") { _, _ -> send("delete", id.toString()) }
                .setNegativeButton("Отмена", null).show()
        }
        val dialog = builder.show()
        dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener {
            try {
                val hex = rgb.text.toString().trim().removePrefix("#")
                require(hex.matches(Regex("[0-9a-fA-F]{6}"))) { "Нужны шесть цифр HEX" }
                require(width.number() > 0 && height.number() > 0) { "Размер должен быть положительным" }
                n.put("parent", parent.text.toString().trim().toLong()).put("name", name.text.toString().trim())
                    .put("x", x.number()).put("y", y.number()).put("width", width.number())
                    .put("height", height.number()).put("angle", Math.toRadians(angle.number()))
                    .put("vx", vx.number()).put("vy", vy.number()).put("color", hex.toInt(16))
                    .put("physics", types[physics.selectedItemPosition])
                send("put", n.toString())
                dialog.dismiss()
            } catch (e: Exception) {
                Toast.makeText(host, e.message ?: "Проверьте поля", Toast.LENGTH_LONG).show()
            }
        }
    }
}

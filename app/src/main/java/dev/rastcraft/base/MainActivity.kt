package dev.rastcraft.base

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.graphics.Color
import android.graphics.Typeface
import android.os.Bundle
import java.io.File
import android.widget.*
import io.github.rosemoe.sora.widget.CodeEditor
import io.github.rosemoe.sora.widget.schemes.SchemeDarcula
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.Executors

class MainActivity : Activity() {
    companion object {
        init { System.loadLibrary("base_core") }
        private val worker = Executors.newSingleThreadExecutor()
    }
    private external fun request(input: String): String
    private lateinit var editor: CodeEditor
    private lateinit var output: TextView
    private lateinit var titleView: TextView
    private var project = "Studio"
    private var file = "main.rhai"
    private var patch = ""
    private var saved = ""
    private var sceneDialog: Preview? = null
    private var ready = false
    private var changing = false
    private val prefs by lazy { getSharedPreferences("workspace", MODE_PRIVATE) }

    private fun call(cmd: String, data: String = "", p: String = project, f: String = file,
                     success: (String) -> Unit = { output.text = it }) {
        if (cmd in listOf("apply", "undo", "open", "init")) {
            changing = true
            editor.isEditable = false
        }
        val input = JSONArray(listOf(filesDir.absolutePath + "/projects", p, cmd, f, data)).toString()
        val job = Runnable {
            val result = runCatching { JSONObject(request(input)).getStringOrThrow() }
            runOnUiThread {
                if (!isDestroyed) {
                    if (cmd in listOf("apply", "undo", "open", "init")) {
                        changing = false
                        editor.isEditable = true
                    }
                    result.fold(success) {
                        output.text = it.message
                        if (!ready && f != "base.json") load(p, "base.json")
                    }
                }
            }
        }
        if (cmd == "stop") job.run() else worker.execute(job)
    }

    internal fun sceneRequest(owner: String, cmd: String, data: String): String {
        val input = JSONArray(listOf(filesDir.absolutePath + "/projects", owner, cmd, "", data))
        return JSONObject(request(input.toString())).getStringOrThrow()
    }

    private fun openDesigner() {
        val owner = project
        call("edit.start") { scenePath ->
            if (owner == project && !isFinishing && sceneDialog?.isShowing != true) {
                sceneDialog = Preview(this, owner) {
                    if (!isDestroyed && !isFinishing && owner == project && file == scenePath &&
                        editor.text.toString() == saved) load(owner, scenePath)
                }.also { it.show() }
            }
        }
    }

    private fun JSONObject.getStringOrThrow(): String {
        if (has("error")) error(getString("error"))
        return getString("ok")
    }

    private fun load(p: String, f: String, init: Boolean = false, after: () -> Unit = {}) {
        if (init && f.isEmpty()) {
            call("init", p = p, f = "base.json") {
                val entry = runCatching { JSONObject(it).getString("entry") }.getOrDefault("base.json")
                load(p, entry)
            }
            return
        }
        call(if (init) "init" else "open", p = p, f = f) {
            ready = true
            project = p
            file = f
            titleView.text = "  BASE   /   $p   /   $f"
            saved = it
            editor.setText(it)
            prefs.edit().putString("project", p).putString("file", f).apply()
            after()
        }
    }

    private fun save(then: () -> Unit) {
        if (!ready || changing) return
        val text = editor.text.toString()
        if (text == saved) {
            then()
            return
        }
        call("save", text) {
            saved = text
            output.text = it
            then()
        }
    }

    private fun ask(label: String, initial: String = "", accept: (String) -> Unit) {
        val field = EditText(this).apply { setText(initial); maxLines = 12 }
        AlertDialog.Builder(this).setTitle(label).setView(field)
            .setPositiveButton("ОК") { _, _ -> accept(field.text.toString()) }
            .setNegativeButton("Отмена", null).show()
    }

    private fun checkPatch(value: String) {
        patch = value
        call("preview", value) { preview ->
            AlertDialog.Builder(this).setTitle("Изменения • $project").setMessage(preview)
                .setPositiveButton("Применить") { _, _ -> terminal("apply") }
                .setNegativeButton("Отмена", null).show()
        }
    }

    private fun terminal(command: String) {
        if (changing && command != "stop") return
        val parts = command.trim().split(" ", limit = 2)
        val arg = parts.getOrNull(1)
        when (val cmd = parts.first()) {
            "stop", "ls", "projects", "help" -> call(cmd)
            "save" -> save {}
            "design" -> save { openDesigner() }
            "visual" -> if (!arg.isNullOrBlank()) save {
                call("visual", p = arg, f = "main.rhai") {
                    load(arg, "main.rhai", after = { openDesigner() })
                }
            }
            "scene" -> save { call("run") {
                output.text = it
                if (!isFinishing && sceneDialog?.isShowing != true) {
                    sceneDialog = Preview(this).also { it.show() }
                }
            } }
            "run", "current", "lines" -> save { call(cmd) }
            "open" -> save { load(project, arg ?: file) }
            "project" -> save { load(arg ?: project, "", true) }
            "new" -> if (!arg.isNullOrBlank()) save {
                checkPatch(JSONObject().put("file", arg).put("create", "").toString())
            }
            "preview" -> save { ask("Правки JSON", patch, ::checkPatch) }
            "apply", "undo" -> if (saved == editor.text.toString()) {
                call(cmd, patch) {
                    output.text = it
                    ready = false
                    load(project, file)
                }
            } else output.text = "Сначала сохраните файл"
            else -> output.text = "Неизвестная команда. Введите help"
        }
    }

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        val layout = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.rgb(20, 26, 34))
            setOnApplyWindowInsetsListener { view, i ->
                view.setPadding(i.systemWindowInsetLeft, i.systemWindowInsetTop,
                    i.systemWindowInsetRight, i.systemWindowInsetBottom)
                i.consumeSystemWindowInsets()
            }
        }
        titleView = TextView(this).apply { textSize = 19f; setTextColor(0xff70e4bd.toInt()) }
        layout.addView(titleView)
        val bar = LinearLayout(this)
        fun action(label: String, click: () -> Unit) {
            bar.addView(Button(this).apply {
                text = label
                isAllCaps = false
                setOnClickListener { click() }
            })
        }
        action("▶ Проект") { terminal("run") }
        action("Сцена 2D") { terminal("scene") }
        action("Конструктор") { terminal("design") }
        action("+ Сцена") { ask("Новый визуальный проект") { terminal("visual ${it.trim()}") } }
        action("Стоп") { terminal("stop") }
        action("Сохранить") { terminal("save") }
        action("Проекты") { call("projects") { list ->
            ask("Открыть или создать\n$list", project) { terminal("project $it") }
        } }
        action("Файлы") { call("ls") { list ->
            ask("Открыть по пути\n$list", file) { terminal("open $it") }
        } }
        action("+ Файл") { ask("Путь") { terminal("new $it") } }
        action("Правки JSON") { terminal("preview") }
        action("Импорт JSON") {
            startActivityForResult(Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
                type = "*/*"; addCategory(Intent.CATEGORY_OPENABLE)
            }, 1)
        }
        action("Экспорт ZIP") { save {
            startActivityForResult(Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
                type = "application/zip"
                putExtra(Intent.EXTRA_TITLE, "$project.zip")
            }, 2)
        } }
        action("Импорт ZIP") {
            startActivityForResult(Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
                type = "application/zip"
            }, 3)
        }
        action("Откат") { terminal("undo") }
        action("↶") { editor.undo() }
        action("↷") { editor.redo() }
        layout.addView(HorizontalScrollView(this).apply { addView(bar) })
        editor = CodeEditor(this).apply { colorScheme = SchemeDarcula() }
        layout.addView(editor, LinearLayout.LayoutParams(-1, 0, 4f))
        output = TextView(this).apply {
            typeface = Typeface.MONOSPACE
            setTextIsSelectable(true)
            text = "BASE • Rhai / Bevy ECS"
        }
        layout.addView(ScrollView(this).apply { addView(output) }, LinearLayout.LayoutParams(-1, 0, 1f))
        layout.addView(EditText(this).apply {
            hint = "Команда BASE • help"
            setSingleLine()
            setOnEditorActionListener { _, _, _ -> terminal(text.toString()); setText(""); true }
        })
        setContentView(layout)
        load(prefs.getString("project", project)!!, prefs.getString("file", file)!!, true)
    }

    override fun onActivityResult(code: Int, result: Int, intent: Intent?) {
        super.onActivityResult(code, result, intent)
        val uri = intent?.data ?: return
        if (result != RESULT_OK) return
        val base = File(filesDir, "projects")
        if (code == 2) {
            val root = File(base, project)
            worker.execute {
                val status = runCatching {
                    contentResolver.openOutputStream(uri, "wt")!!.use { Archives.export(root, it) }
                    "ZIP сохранён"
                }.getOrElse { it.message }
                runOnUiThread { output.text = status }
            }
        }
        if (code == 3) ask("Имя нового проекта") { name ->
            save {
                worker.execute {
                    val entry = runCatching {
                        contentResolver.openInputStream(uri)!!.use { Archives.restore(base, name, it) }
                    }
                    runOnUiThread {
                        if (!isDestroyed) entry.fold({ load(name, it) }) { output.text = it.message }
                    }
                }
            }
        }
        if (code == 1 && result == RESULT_OK) save {
            worker.execute {
                val value = runCatching {
                    contentResolver.openInputStream(uri)!!.bufferedReader().use { it.readText() }
                }
                runOnUiThread { if (!isDestroyed) value.fold(::checkPatch) { output.text = it.message } }
            }
        }
    }

    override fun onDestroy() {
        sceneDialog?.dismiss()
        editor.release()
        super.onDestroy()
    }
}

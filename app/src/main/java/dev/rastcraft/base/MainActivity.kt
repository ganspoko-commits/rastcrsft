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
    private external fun importResource(input: String, fd: Int): String
    private external fun importProgress(): Long
    @Volatile private var python: PythonBridge? = null
    private var importing = false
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
        val locksEditor = cmd in listOf("apply", "undo", "open", "init") ||
            (cmd == "terminal" && data.startsWith("git "))
        if (locksEditor) {
            changing = true
            editor.isEditable = false
        }
        val input = JSONArray(listOf(filesDir.absolutePath + "/projects", p, cmd, f, data)).toString()
        val job = Runnable {
            val result = runCatching {
                if (cmd == "stop") python?.stop()
                val response = JSONObject(request(input))
                if (response.has("python")) {
                    val bridge = PythonBridge(this) { sceneRequest(p, "python.api", it) }
                    python = bridge
                    try {
                        val log = bridge.execute(response.getString("python"))
                        sceneRequest(p, "python.end", "commit")
                        log
                    } finally {
                        python = null
                        sceneRequest(p, "python.end", "discard")
                    }
                } else response.getStringOrThrow()
            }
            runOnUiThread {
                if (!isDestroyed) {
                    if (locksEditor) {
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
        if (f.endsWith(".wasm")) {
            output.text = "Бинарный Wasm. Открыт манифест. Для запуска нажмите «▶ Проект»."
            load(p, "base.json", init, after)
            return
        }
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

    private fun gitMenu() {
        if (changing || !ready) return
        val actions = listOf(
            "Создать репозиторий" to "init",
            "Состояние" to "status",
            "Изменения" to "diff",
            "Подготовить файл • $file" to "add $file",
            "Подготовить все изменения" to "add .",
            "Просмотреть подготовленные изменения" to "diff --cached",
            "Убрать всё из индекса" to "unstage",
            "Создать коммит" to "commit",
            "История" to "log",
            "Ветки" to "branch",
            "Создать ветку" to "branch-new",
            "Переключить ветку" to "switch",
            "Объединить с веткой" to "merge",
            "Клонировать в новый проект" to "clone",
            "Получить ветку из оригинала" to "fetch",
            "Получить и объединить" to "pull",
            "Отправить ветку в оригинал" to "push"
        )
        AlertDialog.Builder(this).setTitle("Git • $project")
            .setItems(actions.map { it.first }.toTypedArray()) { _, index ->
                val (label, op) = actions[index]
                when (op) {
                    "commit", "branch-new", "switch", "merge", "clone" ->
                        ask(if (op == "commit") "Сообщение коммита" else label) {
                            if (it.isNotBlank()) terminal("git ${op.removeSuffix("-new")} ${it.trim()}")
                        }
                    else -> terminal("git $op")
                }
            }.show()
    }

    private fun gitCommand(args: String) {
        val owner = project
        val current = file
        val op = args.takeWhile { !it.isWhitespace() }
        val refresh = op in listOf("switch", "merge", "pull")
        save {
            if (owner != project || current != file || saved != editor.text.toString()) {
                output.text = "Редактор изменился. Повторите команду Git."
                return@save
            }
            call("terminal", "git $args") { result ->
                output.text = result
                if (refresh) {
                    ready = false
                    sceneDialog?.dismiss()
                    load(owner, current)
                }
            }
        }
    }

    private fun terminal(command: String) {
        if (changing && command != "stop") return
        val parts = command.trim().split(Regex("\\s+"), limit = 2)
        val arg = parts.getOrNull(1)
        when (val cmd = parts.first()) {
            "git" -> gitCommand(arg?.trim().orEmpty())
            "stop", "ls", "projects", "help" -> call(cmd)
            "save" -> save {}
            "asset" -> save { call("asset", arg ?: "stats") }
            "design" -> save { openDesigner() }
            "py" -> if (!arg.isNullOrBlank()) save {
                call("py", p = arg, f = "main.py") { load(arg, "main.py") }
            }
            "js" -> if (!arg.isNullOrBlank()) save {
                call("js", p = arg, f = "main.js") { load(arg, "main.js") }
            }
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
            else -> if (cmd.isNotEmpty()) call("terminal", command.trim())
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
        action("+ Python") { ask("Новый проект Python") { terminal("py ${it.trim()}") } }
        action("+ JavaScript") { ask("Новый проект JavaScript") { terminal("js ${it.trim()}") } }
        action("Стоп") { terminal("stop") }
        action("Сохранить") { terminal("save") }
        action("Проекты") { call("projects") { list ->
            ask("Открыть или создать\n$list", project) { terminal("project $it") }
        } }
        action("Git") { gitMenu() }
        action("Модули") { modules() }
        action("Ресурсы") { save { browser() } }
        action("Импорт файла") { if (!importing) save {
            startActivityForResult(Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
                type = "*/*"
                addCategory(Intent.CATEGORY_OPENABLE)
            }, 4)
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
        if (code == 5) {
            worker.execute {
                val staged = runCatching {
                    val folder = contentResolver.openInputStream(uri)!!.use { Archives.stageModule(base, it) }
                    try {
                        folder to JSONObject(File(folder, "manifest.json").readText()).toString(2)
                    } catch (e: Throwable) {
                        folder.deleteRecursively()
                        throw e
                    }
                }
                runOnUiThread {
                    staged.fold({ (folder, summary) ->
                        if (isDestroyed || isFinishing) {
                            worker.execute { folder.deleteRecursively() }
                        } else {
                            var installing = false
                            AlertDialog.Builder(this).setTitle("Установка модуля Wasm").setMessage(summary)
                                .setPositiveButton("Установить") { _, _ ->
                                    installing = true
                                    call("module.import", folder.name)
                                    worker.execute { folder.deleteRecursively() }
                                }.setNegativeButton("Отмена", null)
                                .setOnDismissListener {
                                    if (!installing) worker.execute { folder.deleteRecursively() }
                                }.show()
                        }
                    }) { output.text = it.message }
                }
            }
        }
        if (code == 4) {
            val name = runCatching {
                val key = android.provider.OpenableColumns.DISPLAY_NAME
                contentResolver.query(uri, arrayOf(key), null, null, null)?.use {
                    if (it.moveToFirst()) it.getString(0)?.substringAfterLast('/') else null
                }
            }.getOrNull() ?: "document.bin"
            ask("Путь в проекте $project", "assets/$name") { path ->
                val input = JSONArray(listOf(base.absolutePath, project, path.trim())).toString()
                val progress = object : Runnable {
                    override fun run() {
                        if (!importing || isDestroyed) return
                        output.text = "Импортировано ${importProgress()} байт • Стоп для отмены"
                        output.postDelayed(this, 250)
                    }
                }
                importing = true
                output.text = "Открываю документ…"
                output.postDelayed(progress, 250)
                worker.execute {
                    val result = runCatching {
                        contentResolver.openFileDescriptor(uri, "r")?.use {
                            importResource(input, it.fd)
                        } ?: error("Провайдер не открыл файл")
                    }
                    runOnUiThread {
                        importing = false
                        output.removeCallbacks(progress)
                        if (!isDestroyed) output.text = result.getOrElse { it.message ?: "Ошибка импорта" }
                    }
                }
            }
        }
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

    private fun modules() {
        call("terminal", "module catalog") { text ->
            val catalog = JSONObject(text)
            val ids = catalog.keys().asSequence().sorted().toList()
            val labels = ids.map { id ->
                val item = catalog.getJSONObject(id)
                val version = item.getJSONObject("active").getJSONObject("manifest").getString("version")
                "$id   $version   ·   " + if (item.getBoolean("enabled")) "включён" else "отключён"
            }
            AlertDialog.Builder(this).setTitle("Модули BASE • ${ids.size}")
                .setItems(labels.toTypedArray()) { _, index ->
                    val id = ids[index]
                    val item = catalog.getJSONObject(id)
                    val enabled = item.getBoolean("enabled")
                    val actions = mutableListOf("Информация", if (enabled) "Отключить" else "Включить", "Удалить")
                    if (!item.isNull("previous")) actions.add("Откатить версию")
                    AlertDialog.Builder(this).setTitle(id).setItems(actions.toTypedArray()) { _, i ->
                        when (i) {
                            0 -> AlertDialog.Builder(this).setTitle(id).setMessage(item.toString(2))
                                .setPositiveButton("Закрыть", null).show()
                            1 -> call("terminal", "module " + (if (enabled) "disable " else "enable ") + id) { modules() }
                            2 -> AlertDialog.Builder(this).setMessage("Удалить модуль $id и его версии?")
                                .setPositiveButton("Удалить") { _, _ -> call("terminal", "module remove $id") { modules() } }
                                .setNegativeButton("Отмена", null).show()
                            3 -> call("terminal", "module rollback $id") { modules() }
                        }
                    }.show()
                }.setPositiveButton("Установить ZIP") { _, _ ->
                    startActivityForResult(Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
                        type = "*/*"
                        addCategory(Intent.CATEGORY_OPENABLE)
                    }, 5)
                }.setNegativeButton("Закрыть", null).show()
        }
    }

    private fun browser(dir: String = "") {
        val owner = project
        call("asset", "ls $dir") { json ->
            if (owner != project) return@call
            val rows = JSONArray(json)
            val labels = Array(rows.length()) { i ->
                val row = rows.getJSONArray(i)
                if (row.getBoolean(0)) "${row.getString(1)}   ·   ${row.getLong(2)} Б"
                else "▸  ${row.getString(1)}/"
            }
            val dialog = AlertDialog.Builder(this).setTitle("$project / $dir")
                .setItems(labels) { _, i ->
                    val row = rows.getJSONArray(i)
                    val path = if (dir.isEmpty()) row.getString(1) else "$dir/${row.getString(1)}"
                    if (row.getBoolean(0)) fileActions(path, row.getLong(2)) else browser(path)
                }.setPositiveButton("Кеш") { _, _ -> cacheDialog() }
                .setNegativeButton("Закрыть", null)
            if (dir.isNotEmpty()) dialog.setNeutralButton("Вверх") { _, _ ->
                browser(dir.substringBeforeLast('/', ""))
            }
            dialog.show()
        }
    }

    private fun cacheDialog() {
        call("asset", "stats") { json ->
            val s = JSONObject(json)
            val text = "Данные   ${s.getLong("bytes")} / ${s.getLong("budget")} Б" +
                "\nФайлов   ${s.getInt("entries")}\nПопаданий   ${s.getLong("hits")}" +
                "\nПромахов   ${s.getLong("misses")}\nОбъединено   ${s.getLong("merged")}" +
                "\nВытеснено   ${s.getLong("evictions")}\nВ очереди   ${s.getJSONArray("pending").length()}" +
                if (s.isNull("lastError")) "" else "\n${s.getString("lastError")}"
            AlertDialog.Builder(this).setTitle("Кеш проекта").setMessage(text)
                .setPositiveButton("Обновить") { _, _ -> cacheDialog() }
                .setNeutralButton("Лимит") { _, _ ->
                    ask("МиБ • 0 отключает кеш", (s.getLong("budget") / 1048576).toString()) {
                        call("asset", "limit $it") { cacheDialog() }
                    }
                }.setNegativeButton("Очистить") { _, _ ->
                    call("asset", "clear") { cacheDialog() }
                }.show()
        }
    }

    private fun fileActions(path: String, size: Long) {
        val labels = arrayOf("Просмотр байтов", "Открыть текст", "SHA-256",
            "Предзагрузить", "Освободить или отменить", "Назад")
        AlertDialog.Builder(this).setTitle("$path · $size Б").setItems(labels) { _, i ->
            when (i) {
                0 -> hexPage(path, size, 0)
                1 -> {
                    if (size > 4L * 1024 * 1024) {
                        AlertDialog.Builder(this).setMessage("Редактор загрузит весь файл в память.")
                            .setPositiveButton("Открыть") { _, _ -> terminal("open $path") }
                            .setNegativeButton("По частям") { _, _ -> hexPage(path, size, 0) }.show()
                    } else terminal("open $path")
                }
                2 -> { output.text = "Вычисляю SHA-256…"; call("asset", "sha256 $path") }
                3 -> call("asset", "preload 0 $path") { cacheDialog() }
                4 -> call("asset", "release $path") { cacheDialog() }
                5 -> browser(path.substringBeforeLast('/', ""))
            }
        }.show()
    }

    private fun hexPage(path: String, size: Long, offset: Long) {
        call("asset", "read $offset 512 $path") { hex ->
            val body = TextView(this).apply {
                text = hex.ifEmpty { "Пустой файл" }
                typeface = Typeface.MONOSPACE
                textSize = 12f
                setTextIsSelectable(true)
            }
            val horizontal = HorizontalScrollView(this).apply { addView(body) }
            val d = AlertDialog.Builder(this).setTitle("$offset / $size Б")
                .setView(ScrollView(this).apply { addView(horizontal) })
                .setNeutralButton("Перейти") { _, _ ->
                    ask("Смещение в байтах", offset.toString()) { value ->
                        val pos = value.toLongOrNull()
                        if (pos != null && pos >= 0 && pos < size) hexPage(path, size, pos)
                        else output.text = "Смещение за пределами файла"
                    }
                }
            if (offset > 0) d.setNegativeButton("Назад") { _, _ ->
                hexPage(path, size, (offset - 512).coerceAtLeast(0))
            }
            if (size - offset > 512) d.setPositiveButton("Далее") { _, _ ->
                hexPage(path, size, offset + 512)
            }
            d.show()
        }
    }

    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        if (level >= android.content.ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW) {
            worker.execute { request("""["","","memory.trim","",""]""") }
        }
    }

    override fun onDestroy() {
        python?.stop()
        sceneDialog?.dismiss()
        editor.release()
        super.onDestroy()
    }
}

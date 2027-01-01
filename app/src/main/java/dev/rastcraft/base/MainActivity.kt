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
        init { System.loadLibrary("base_core"); System.loadLibrary("base_patch") }
        private val worker = Executors.newSingleThreadExecutor()
    }
    private external fun patchCommand(root:String, cmd:String, data:String):String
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
    private var webPreview: WebPreview? = null
    private var launchId = 0L
    private var sceneDialog: Preview? = null
    private var ready = false
    private var changing = false
    private val storage by lazy {
        StoragePanel(this, worker, { output.text = it }) { name, entry ->
            save { load(name, entry) }
        }
    }

    private val prefs by lazy { getSharedPreferences("workspace", MODE_PRIVATE) }

    private fun call(cmd: String, data: String = "", p: String = project, f: String = file,
                     success: (String) -> Unit = { output.text = it }) {
        val locksEditor = cmd in listOf("apply", "undo", "open", "init", "editor.copy", "web", "py", "js", "visual") ||
            (cmd == "terminal" && data.startsWith("git "))
        if (locksEditor) {
            changing = true
            editor.isEditable = false
        }
        val input = JSONArray(listOf(filesDir.absolutePath + "/projects", p, cmd, f, data)).toString()
        if (cmd in listOf("stop", "run", "current")) launchId++
        if (cmd == "stop") { storage.cancel(); webPreview?.dismiss() }
        val launch = launchId
        val job = Runnable {
            var webEntry: String? = null
            var webModules=emptySet<String>()
            var godotConfig:String?=null
            var syncWarning: String? = null
            val result = runCatching {
                if(cmd=="pip") return@runCatching PythonBridge(this){error("pip")}.pip(p,data)
                if (cmd == "stop") python?.stop()
                if (cmd in listOf("init","open","run","current","edit.start","preview","apply","undo","ls") ||
                    (cmd == "asset" && data.startsWith("ls "))) {
                    try {
                        storage.sync(p, if (cmd == "open") f else null)
                    } catch (e: Exception) {
                        if (cmd !in listOf("init","open","ls","asset")) throw e
                        syncWarning = "Рабочая копия • ${e.message}"
                    }
                }
                if(cmd in setOf("init","py","web","js")) {
                    val root=File(filesDir,"projects")
                    require('/' !in p)
                    if(cmd!="init" || !File(root,Archives.safe(p)).exists()){
                        BlankProject.create(root,p,cmd)
                        return@runCatching ProjectIO.source(root,p,f).readText()
                    }
                }
                if (cmd=="run") {
                    val base=File(filesDir,"projects")
                    val manifest=JSONObject(ProjectIO.source(base,p,"base.json").readText())
                    if(manifest.optString("runtime")=="godot") {
                        check(BuildConfig.FLAVOR=="nativeLab") { "Нужна другая сборка BASE · Native Lab" }
                        val entry=RuntimeSpec.entry(manifest)
                        if(entry=="world.json"){
                            require(File(base,"$p/project.godot").isFile){"Для старой лаборатории примените Volume-Migration.json. Сохранения остаются в BASE."}
                            godotConfig=RuntimeSpec.config(ProjectIO.source(base,p,entry).readText()).toString()
                        } else godotConfig=manifest.optString("renderer","gles")
                        if(godotConfig=="vulkan")check(packageManager.hasSystemFeature("android.hardware.vulkan.version")){
                            "Android не сообщает поддержку Vulkan. Выберите gles в base.json."
                        }
                        GamePack.build(this,p)
                        return@runCatching "Godot"
                    }
                }
                val response = if(cmd in listOf("preview","apply","undo")){
                    require('/' !in p)
                    val root=File(File(filesDir,"projects"),Archives.safe(p))
                    JSONObject(patchCommand(root.absolutePath,cmd,data))
                } else JSONObject(request(input))
                if (!response.has("error") && (cmd in listOf("apply","undo","editor.copy") ||
                    (cmd == "terminal" && data.startsWith("git ")))) {
                    runCatching { storage.sync(p, if (cmd == "editor.copy") f else null, true) }
                        .onFailure { syncWarning = "Записано локально • ${it.message}" }
                }
                if (response.has("web")) {
                    webModules=LibrarySet.read(this,p)
                    webEntry = response.getString("web")
                    ""
                } else if (response.has("python")) {
                    val bridge = PythonBridge(this) { sceneRequest(p, "python.api", it) }
                    python = bridge
                    try {
                        val log = bridge.execute(response.getString("python"),p)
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
                    val entry = webEntry
                    if (godotConfig!=null && result.isSuccess) {
                        if (launch==launchId && p==project && !isFinishing) {
                            fun startGame(){
                                if(launch!=launchId || project!=p || isFinishing)return
                                output.text="Godot 4 · $p"
                                startActivityForResult(Intent().setClassName(this,"dev.rastcraft.base.GameActivity")
                                    .putExtra("world",godotConfig).putExtra("slot",LibrarySet.slot(p)),87)
                            }

                            AlertDialog.Builder(this).setTitle("Доверенный проект • $p")
                                    .setMessage("Сценарии получат права BASE, доступ к проектам, сети и файлам. Запускайте только проверенный код. Графика: ${if(godotConfig=="vulkan") "Vulkan" else "OpenGL ES"}")
                                    .setPositiveButton("Запустить"){_,_->startGame()}
                                    .setNegativeButton("Отмена",null).show()

                        }
                    } else if (entry != null && result.isSuccess) {
                        if (launch == launchId && project == p && !isFinishing && webPreview == null) {
                            runCatching {
                                webPreview = WebPreview(this, p, entry, webModules, { storage.saveAs(p, it) }) { log ->
                                    webPreview = null
                                    if (!isDestroyed) output.text = log
                                }.also { it.show() }
                            }.onFailure { output.text = "WebView • ${it.message}" }
                        }
                    } else result.fold({ value ->
                        success(value)
                        syncWarning?.let { output.text = it }
                    }) {
                        output.text = it.message
                        if (!ready && f != "base.json") load(p, "base.json")
                        else if (cmd == "open" && p != project && f != "base.json") load(p, "base.json")
                    }
                }
            }
        }
        if (cmd == "stop") job.run() else worker.execute(job)
    }

    internal fun sceneRequest(owner: String, cmd: String, data: String): String {
        val input = JSONArray(listOf(filesDir.absolutePath + "/projects", owner, cmd, "", data))
        if (cmd == "run") storage.sync(owner)
        val result = JSONObject(request(input.toString())).getStringOrThrow()
        if (cmd in listOf("edit.move","edit.put","edit.delete","edit.undo","edit.redo") ||
            (cmd == "edit.gravity" && data.isNotEmpty())) storage.sync(owner, pushOnly = true)
        return result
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
                val entry = runCatching { RuntimeSpec.entry(JSONObject(it)) }.getOrDefault("base.json")
                val last = prefs.getString("active:$p", null)
                load(p, last ?: entry)
            }
            return
        }
        call(if (init) "init" else "open", p = p, f = f) {
            rememberCaret()
            ready = false
            editor.removeCallbacks(autosave)
            if (p != project || workspace.files.isEmpty()) {
                workspace = Workspace(prefs.getString("tabs:$p", null))
            }
            project = p
            file = f
            title()
            saved = it
            revision = Revision(it)
            conflict = false
            pendingWrites = 0
            editor.searcher.stopSearch()
            val ext = file.substringAfterLast('.', "").lowercase()
            editor.setEditorLanguage(if (Suggestions.supported(ext)) SourceLanguage(ext) else null)
            editor.setText(it)
            val pos = workspace.open(file)
            val line = pos.line.coerceAtMost(editor.lineCount - 1)
            editor.setSelection(line, pos.column.coerceAtMost(editor.text.getColumnCount(line)))
            ready = true
            storeTabs()
            drawTabs()
            prefs.edit().putString("project", p).putString("file", f).putString("active:$p", f).apply()
            after()
        }
    }

    private lateinit var tabs: LinearLayout
    private var workspace = Workspace(null)
    private var revision = Revision("")
    private var pendingWrites = 0
    private var conflict = false
    private val autosave = Runnable {
        if (!conflict && pendingWrites == 0) persist(false) {}
    }

    private fun title(state: String = "") {
        val prefix = if (storage.linked(project)) "BASE ↔" else "BASE"
        titleView.text = "  $prefix   /   $project   /   $file    $state"
    }

    private fun rememberCaret() {
        if (!::editor.isInitialized || file !in workspace.files) return
        workspace.remember(file, Caret(editor.cursor.leftLine, editor.cursor.leftColumn))
        storeTabs()
    }

    private fun storeTabs() {
        prefs.edit().putString("tabs:$project", workspace.encode()).apply()
    }

    private fun drawTabs() {
        tabs.removeAllViews()
        workspace.files.forEach { path ->
            val selected = file == path
            val tab = Button(this).apply {
                text = path
                isAllCaps = false
                setSingleLine()
                setTextColor(if (selected) 0xff70e4bd.toInt() else Color.LTGRAY)
                setBackgroundColor(if (selected) 0xff253f42.toInt() else Color.TRANSPARENT)
                setOnClickListener { if (!selected) save { load(project, path) } }
                setOnLongClickListener { closeTab(path); true }
            }
            tabs.addView(tab)
            if (selected) tab.post { tab.requestRectangleOnScreen(android.graphics.Rect(0,0,tab.width,tab.height)) }
        }
        tabs.addView(Button(this).apply {
            text = "×"
            contentDescription = "Закрыть текущую вкладку"
            setOnClickListener { closeTab(file) }
        })
    }

    private fun closeTab(path: String) {
        if (changing) return
        fun remove() { workspace.close(path); storeTabs(); drawTabs() }
        if (path != file) { remove(); return }
        val next = workspace.neighbour(path, -1) ?: "base.json"
        if (next == path) return
        save { load(project, next) { remove() } }
    }

    private fun save(then: () -> Unit) = persist(true, then)

    private fun persist(manual: Boolean, then: () -> Unit) {
        if (!ready || changing) return
        editor.removeCallbacks(autosave)
        val text = editor.text.toString()
        if (pendingWrites == 0 && text == saved) {
            conflict = false
            title()
            then()
            return
        }
        val target = revision
        val owner = project
        val path = file
        if (manual) {
            changing = true
            editor.isEditable = false
        }
        pendingWrites++
        title("Сохранение…")
        worker.execute {
            val result = runCatching {
                storage.sync(owner, path)
                target.save(text) { payload ->
                    val input = JSONArray(listOf(filesDir.absolutePath + "/projects", owner,
                        "editor.save", path, payload))
                    JSONObject(request(input.toString())).getStringOrThrow()
                }
                storage.sync(owner, path, true)
            }
            runOnUiThread {
                if (isDestroyed || target !== revision) return@runOnUiThread
                pendingWrites--
                if (manual) {
                    changing = false
                    editor.isEditable = true
                }
                result.fold({
                    saved = text
                    conflict = false
                    if (text == editor.text.toString()) {
                        title("✓")
                        then()
                    } else {
                        title("●")
                        if (pendingWrites == 0) {
                            editor.removeCallbacks(autosave)
                            editor.postDelayed(autosave, 1200)
                        }
                        if (manual) output.text = "Текст изменился. Повторите действие."
                    }
                }, {
                    conflict = true
                    title("⚠ Не сохранено")
                    output.text = it.message
                    if (manual && !isFinishing) resolveConflict(it.message.orEmpty())
                })
            }
        }
    }

    private fun resolveConflict(message: String) {
        AlertDialog.Builder(this).setTitle("Не удалось сохранить $file").setMessage(message)
            .setPositiveButton("Сохранить копию") { _, _ ->
                ask("Новый путь", "$file.copy") { name ->
                    val path = name.trim()
                    call("editor.copy", editor.text.toString(), f = path) { load(project, path) }
                }
            }
            .setNeutralButton("Перечитать") { _, _ ->
                AlertDialog.Builder(this).setMessage("Отбросить несохранённый текст и открыть версию с диска?")
                    .setPositiveButton("Перечитать") { _, _ -> load(project, file) }
                    .setNegativeButton("Отмена", null).show()
            }.setNegativeButton("Отмена", null).show()
    }

    private var foreground = false
    private var scan: Transfer? = null
    private fun idleEditor() = foreground && ready && !changing && !conflict &&
        pendingWrites == 0 && sceneDialog?.isShowing != true && webPreview == null &&
        editor.text.toString() == saved

    private val watchFolder = object : Runnable {
        override fun run() {
            if (!foreground) return
            editor.postDelayed(this, 30_000)
            if (scan != null || !storage.watching(project) || !idleEditor()) return
            val owner = project
            val path = file
            val target = revision
            val job = Transfer {}
            scan = job
            worker.execute {
                var refresh = false
                val result = runCatching {
                    job.checkActive()
                    storage.sync(owner, job = job, pulled = { if (it == path) refresh = true })
                }
                runOnUiThread {
                    scan = null
                    if (job.cancelled || !foreground || owner != project || isDestroyed) return@runOnUiThread
                    if (refresh && target === revision && idleEditor()) load(owner, path)
                    result.onFailure { output.text = "Автосинхронизация • ${it.message}" }
                        .onSuccess { if (it > 0) title("↔ $it") }
                }
            }
        }
    }

    override fun onResume() {
        super.onResume()
        foreground = true
        editor.postDelayed(watchFolder, 30_000)
        webPreview?.foreground()
        if (ready && !changing && !conflict && storage.linked(project) &&
            pendingWrites == 0 && sceneDialog?.isShowing != true && webPreview == null &&
            editor.text.toString() == saved) load(project, file, true)
    }

    override fun onPause() {
        foreground = false
        editor.removeCallbacks(watchFolder)
        scan?.cancelled = true
        webPreview?.background()
        rememberCaret()
        if (!conflict) persist(false) {}
        super.onPause()
    }

    override fun dispatchKeyEvent(event: android.view.KeyEvent): Boolean {
        if (::editor.isInitialized && event.isCtrlPressed && !changing && editor.hasFocus() && event.action == android.view.KeyEvent.ACTION_DOWN) {
            when (event.keyCode) {
                android.view.KeyEvent.KEYCODE_S -> save {}
                android.view.KeyEvent.KEYCODE_F -> editor.beginSearchMode()
                android.view.KeyEvent.KEYCODE_SPACE -> editor.getComponent(
                    io.github.rosemoe.sora.widget.component.EditorAutoCompletion::class.java
                ).requireCompletion()
                android.view.KeyEvent.KEYCODE_W -> closeTab(file)
                android.view.KeyEvent.KEYCODE_TAB -> workspace.neighbour(file,
                    if (event.isShiftPressed) -1 else 1)?.let { path -> save { load(project, path) } }
                else -> return super.dispatchKeyEvent(event)
            }
            return true
        }
        return super.dispatchKeyEvent(event)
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

    private lateinit var commandField: AutoCompleteTextView
    private val recent by lazy { CommandHistory(prefs.getString("commands", null)) }

    private fun history() {
        val entries = recent.entries
        val dialog = AlertDialog.Builder(this).setTitle("История команд")
            .setNegativeButton("Закрыть", null)
        if (entries.isEmpty()) dialog.setMessage("История пуста. Команды с произвольными аргументами не записываются.")
        else dialog.setItems(entries.toTypedArray()) { _, index ->
            commandField.setText(entries[index], false)
            commandField.setSelection(commandField.length())
            commandField.requestFocus()
        }.setNeutralButton("Очистить") { _, _ ->
            recent.clear()
            prefs.edit().remove("commands").apply()
        }
        dialog.show()
    }

    private fun checkSyntax() {
        if (!ready || changing) return
        val version = revision
        val text = editor.text.toString()
        call("syntax.check", text) { json ->
            if (version !== revision || text != editor.text.toString()) {
                output.text = "Текст изменился. Повторите проверку."
                return@call
            }
            val issues = JSONArray(json)
            if (issues.length() == 0) {
                output.text = "$file • синтаксических ошибок не найдено"
                return@call
            }
            val labels = Array(issues.length()) { i ->
                val row = issues.getJSONArray(i)
                "${row.getInt(0)}:${row.getInt(1)}  ${row.getString(2)}"
            }
            output.text = labels.joinToString("\n")
            AlertDialog.Builder(this).setTitle("$file • ${issues.length()}")
                .setItems(labels) { _, i ->
                    if (revision !== version) return@setItems
                    val row = issues.getJSONArray(i)
                    val line = (row.getInt(0) - 1).coerceIn(0, editor.lineCount - 1)
                    val col = (row.getInt(1) - 1).coerceIn(0, editor.text.getColumnCount(line))
                    editor.requestFocus()
                    editor.setSelection(line, col)
                }.show()
        }
    }

    private fun terminal(command: String) {
        if (changing && command != "stop") return
        if (recent.record(command)) prefs.edit().putString("commands", recent.encode()).apply()
        val parts = command.trim().split(Regex("\\s+"), limit = 2)
        val arg = parts.getOrNull(1)
        when (val cmd = parts.first()) {
            "godot" -> save { createGodot() }
            "describe" -> storage.describe(project)
            "pip" -> save { call("pip",arg.orEmpty()) }
            "check" -> checkSyntax()
            "history" -> history()
            "git" -> gitCommand(arg?.trim().orEmpty())
            "stop", "ls", "projects", "help" -> call(cmd)
            "save" -> save {}
            "asset" -> save { call("asset", arg ?: "stats") }
            "design" -> save { openDesigner() }
            "web" -> if (!arg.isNullOrBlank()) save {
                call("web", p = arg, f = "index.html") { load(arg, "index.html") }
            }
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
            "apply", "undo" -> if (pendingWrites == 0 && saved == editor.text.toString()) {
                val destination = if (cmd == "apply") runCatching {
                    val item = JSONObject(patch)
                    if (item.has("create") && !item.has("files")) item.getString("file") else file
                }.getOrDefault(file) else file
                call(cmd, patch) {
                    output.text = it
                    ready = false
                    load(project, if(File(filesDir,"projects/$project/$destination").exists()) destination else "base.json")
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
        action("Хранилище") {
            if (conflict || !ready) storage.menu(project, file)
            else save { storage.menu(project, file) }
        }
        action("Сохранить как…") { save { storage.saveAs(project, file) } }
        action("Проверить") { checkSyntax() }
        action("Сцена 2D · 3D") { terminal("scene") }
        action("Конструктор") { terminal("design") }
        action("+ Сцена") { ask("Новый визуальный проект") { terminal("visual ${it.trim()}") } }
        if(BuildConfig.FLAVOR=="nativeLab") action("+ Godot") { terminal("godot") }
        action("+ Web") { ask("Новый веб-проект") { terminal("web ${it.trim()}") } }
        action("+ Python") { ask("Новый проект Python") { terminal("py ${it.trim()}") } }
        action("+ JavaScript") { ask("Новый проект JavaScript") { terminal("js ${it.trim()}") } }
        action("Стоп") { terminal("stop") }
        action("Сохранить") { terminal("save") }
        action("Проекты") { call("projects") { list ->
            ask("Открыть или создать\n$list", project) { terminal("project $it") }
        } }
        action("Git") { gitMenu() }
        action("Модули") { save { libraries() } }
        action("Ресурсы") { save { browser() } }
        action("Импорт файла") { if (!importing) save {
            startActivityForResult(Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
                type = "*/*"
                addCategory(Intent.CATEGORY_OPENABLE)
            }, 4)
        } }
        action("Файлы") { save { browser(direct = true) } }
        action("Поиск и замена") { if (ready && !changing) editor.beginSearchMode() }
        action("К строке") {
            ask("Номер строки") { value ->
                val row = value.trim().toIntOrNull()
                if (row != null && row in 1..editor.lineCount) editor.setSelection(row - 1, 0)
                else output.text = "Укажите строку от 1 до ${editor.lineCount}"
            }
        }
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
        action("↶") { if (!changing) editor.undo() }
        action("↷") { if (!changing) editor.redo() }
        layout.addView(HorizontalScrollView(this).apply { addView(bar) })
        tabs = LinearLayout(this)
        layout.addView(HorizontalScrollView(this).apply { addView(tabs) })
        editor = CodeEditor(this).apply { colorScheme = SchemeDarcula() }
        editor.subscribeEvent(io.github.rosemoe.sora.event.ContentChangeEvent::class.java) { _, _ ->
            if (ready && !changing) {
                title(if (conflict) "⚠ Не сохранено" else "●")
                editor.removeCallbacks(autosave)
                editor.postDelayed(autosave, 1200)
            }
        }
        layout.addView(editor, LinearLayout.LayoutParams(-1, 0, 4f))
        output = TextView(this).apply {
            typeface = Typeface.MONOSPACE
            setTextIsSelectable(true)
            text = "BASE • Rhai / Bevy ECS"
        }
        layout.addView(ScrollView(this).apply { addView(output) }, LinearLayout.LayoutParams(-1, 0, 1f))
        commandField = AutoCompleteTextView(this).apply {
            hint = "Команда BASE • help"
            setSingleLine()
            isSaveEnabled = false
            imeOptions = android.view.inputmethod.EditorInfo.IME_ACTION_DONE or
                android.view.inputmethod.EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
            inputType = android.text.InputType.TYPE_CLASS_TEXT or android.text.InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
            threshold = 1
            setAdapter(ArrayAdapter(this@MainActivity, android.R.layout.simple_dropdown_item_1line, CommandHistory.commands))
            setOnEditorActionListener { _, _, event ->
                if (event == null || event.action == android.view.KeyEvent.ACTION_DOWN) {
                    val line = text.toString()
                    setText("", false)
                    dismissDropDown()
                    if (line.isNotBlank()) terminal(line)
                }
                true
            }
        }
        val footer = LinearLayout(this)
        footer.addView(commandField, LinearLayout.LayoutParams(0, -2, 1f))
        footer.addView(Button(this).apply {
            text = "История"
            setOnClickListener { history() }
        })
        layout.addView(footer)
        setContentView(layout)
        load(prefs.getString("project", project)!!, prefs.getString("file", file)!!, true)
    }

    override fun onActivityResult(code: Int, result: Int, intent: Intent?) {
        super.onActivityResult(code, result, intent)
        if (code==87) {
            val owner=project
            val status=if(result==RESULT_OK) "Godot · завершено" else "Игра завершилась без подтверждения"
            worker.execute {
                val log=File(filesDir,LibrarySet.slot(owner)+".log")
                val tail=runCatching { java.io.RandomAccessFile(log,"r").use { input ->
                    val bytes=ByteArray(minOf(input.length(),16384L).toInt())
                    input.seek(input.length()-bytes.size)
                    input.readFully(bytes)
                    String(bytes,Charsets.UTF_8)
                }}.getOrDefault("Нет журнала Godot")
                runOnUiThread { if(!isDestroyed && project==owner)output.text=status+"\n"+tail }
            }
            return
        }
        if (storage.result(code, result, intent, project)) return
        if (code == 65) {
            webPreview?.chosen(if (result == RESULT_OK) intent?.data else null)
            return
        }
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
                val owner = project
                val input = JSONArray(listOf(base.absolutePath, owner, path.trim())).toString()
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
                            importResource(input, it.fd).also { reply -> if (!reply.startsWith("Ошибка")) storage.sync(owner, path.trim(), true) }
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
                        if (!isDestroyed) entry.fold({ path -> save { load(name, path) } }) { output.text = it.message }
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

    private fun createGodot() {
        if(BuildConfig.FLAVOR!="nativeLab"){output.text="Нужна сборка NativeLab";return}
        ask("Имя пустого проекта Godot") { raw ->
            val owner=raw.trim()
            worker.execute {
                val result=runCatching {
                    BlankProject.create(File(filesDir,"projects"),owner,"godot")
                }
                runOnUiThread { if(!isDestroyed) result.fold({ path -> save { load(owner,path) {
                    output.text="Пустой проект. Добавьте сцену через JSON и задайте run/main_scene."
                } } },{output.text=it.message}) }
            }
        }
    }

    private fun libraries() {
        val lab=BuildConfig.FLAVOR=="nativeLab"
        val options=arrayOf("Новый пустой проект Godot","Подключить веб-библиотеки…",
            "Встроенные веб-библиотеки","Командные модули WASM","Лицензии")
        AlertDialog.Builder(this).setTitle(if(lab) "Native Lab · ARM64 · Godot 4.7" else "BASE Lite · ARM64")
            .setItems(options) { _,i -> when(i) {
                0 -> if(lab) createGodot() else output.text="Нужна сборка BASE Native Lab"
                1 -> call("open",f="base.json") { manifest ->
                    if (JSONObject(manifest).optString("runtime") !in listOf("web","html","browser")) {
                        output.text="Откройте веб-проект для подключения JS/WASM"
                        return@call
                    }
                    val items=LibrarySet.catalog(this)
                    val selected=BooleanArray(items.size){true}
                    val labels=items.map{"${it.getString("id")} · ${it.getString("version")}"}.toTypedArray()
                    AlertDialog.Builder(this).setTitle("Встроенные пакеты · $project")
                        .setMultiChoiceItems(labels,selected){_,j,on->selected[j]=on}
                        .setPositiveButton("Проверить правку"){_,_->
                            val name="base.modules.lock.json"
                            val text=LibrarySet.lock(items.filterIndexed{j,_->selected[j]})
                            val patch=JSONObject().put("file",name)
                            if (File(filesDir,"projects/$project/$name").exists()) call("open",f=name) { old ->
                                if (old==text) output.text="Эти версии уже подключены"
                                else checkPatch(patch.put("edits",JSONArray().put(JSONObject().put("old",old).put("new",text))).toString())
                            } else checkPatch(patch.put("create",text).toString())
                        }.setNegativeButton("Отмена",null).show()
                }
                2 -> output.text=LibrarySet.catalog(this).joinToString("\n"){it.getString("id")+" "+it.getString("version")}
                3 -> modules()
                4 -> {
                    val paths=mutableListOf("Godot-LICENSE.txt","Godot-COPYRIGHT.txt","Voxel-LICENSE.txt")
                    LibrarySet.catalog(this).forEach {
                        val dir="packages/${it.getString("id")}/${it.getString("version")}/licenses"
                        assets.list(dir).orEmpty().forEach { n -> paths.add("$dir/$n") }
                    }
                    AlertDialog.Builder(this).setTitle("Лицензии библиотек")
                        .setItems(paths.map{it.substringAfterLast('/')}.toTypedArray()) { _,j ->
                            AlertDialog.Builder(this).setMessage(assets.open(paths[j]).bufferedReader().use{it.readText()})
                                .setPositiveButton("OK",null).show()
                        }.show()
                }
            } }.show()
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

    private fun browser(dir: String = "", direct: Boolean = false) {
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
                    when {
                        !row.getBoolean(0) -> browser(path, direct)
                        direct && row.getLong(2) <= 4L * 1024 * 1024 -> terminal("open $path")
                        else -> fileActions(path, row.getLong(2))
                    }
                }.setPositiveButton("Кеш") { _, _ -> cacheDialog() }
                .setNegativeButton("Закрыть", null)
            if (dir.isNotEmpty()) dialog.setNeutralButton("Вверх") { _, _ ->
                browser(dir.substringBeforeLast('/', ""), direct)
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
            "Предзагрузить", "Освободить или отменить", "Назад", "Сохранить как…", "Поделиться…")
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
                6 -> save { storage.saveAs(project, path) }
                7 -> save { storage.share(project, path) }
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
        storage.cancel()
        python?.stop()
        webPreview?.dismiss()
        sceneDialog?.dismiss()
        editor.removeCallbacks(autosave)
        editor.release()
        super.onDestroy()
    }
}

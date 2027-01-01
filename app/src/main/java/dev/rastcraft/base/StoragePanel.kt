package dev.rastcraft.base

import android.app.Activity
import android.app.AlertDialog
import android.content.ClipData
import android.content.Intent
import android.net.Uri
import android.os.SystemClock
import android.provider.DocumentsContract
import android.widget.EditText
import androidx.core.content.FileProvider
import java.io.File
import org.json.JSONObject
import java.nio.file.Files
import java.util.concurrent.Executor

internal class StoragePanel(
    private val host: Activity,
    private val worker: Executor,
    private val report: (String) -> Unit,
    private val imported: (String, String) -> Unit
) {
    private val prefs = host.getSharedPreferences("storage", Activity.MODE_PRIVATE)
    private val resolver = host.contentResolver
    private val base = File(host.filesDir, "projects")
    private val folder get() = prefs.getString("tree", null)?.let(Uri::parse)
    private var destination: ((Uri) -> Unit)? = null
    private var transfer: Transfer? = null
    private val access = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION

    fun cancel() { transfer?.cancelled = true; syncing?.cancelled = true }

    private fun <T> task(label: String, work: (Transfer) -> T, done: (T) -> Unit) {
        if (transfer != null) { report("Дождитесь окончания передачи или нажмите «Стоп»"); return }
        var last = 0L
        val job = Transfer { bytes ->
            val now = SystemClock.elapsedRealtime()
            if (now - last >= 300) {
                last = now
                host.runOnUiThread { if (!host.isDestroyed) report("$label • $bytes Б • Стоп для отмены") }
            }
        }
        transfer = job
        report("$label…")
        worker.execute {
            val result = runCatching { job.checkActive(); work(job) }
            host.runOnUiThread {
                transfer = null
                if (!host.isDestroyed && !host.isFinishing) result.fold(done) {
                    report("$label • ${it.message ?: "ошибка доступа"}. Проверьте место и доступ к папке.")
                }
            }
        }
    }

    private fun launch(intent: Intent, code: Int) {
        runCatching { host.startActivityForResult(intent, code) }.onFailure {
            destination = null
            report("Не удалось открыть системный проводник")
        }
    }

    private fun chooseFile(name: String, save: (Uri) -> Unit) {
        destination = save
        launch(Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = android.webkit.MimeTypeMap.getSingleton()
                .getMimeTypeFromExtension(name.substringAfterLast('.', "").lowercase())
                ?: "application/octet-stream"
            putExtra(Intent.EXTRA_TITLE, name)
            folder?.let { putExtra(DocumentsContract.EXTRA_INITIAL_URI, it) }
        }, 61)
    }

    fun saveAs(owner: String, path: String) {
        chooseFile(path.substringAfterLast('/')) { uri ->
            task("Запись файла", { job ->
                val source = ProjectIO.source(base, owner, path)
                source.inputStream().use { input ->
                    resolver.output(uri).use { job.copy(input, it, source.length()) }
                }
                job.bytes
            }) { report("Сохранено в Android • $path • $it Б") }
        }
    }

    fun share(owner: String, path: String?) {
        val name = path?.substringAfterLast('/') ?: "$owner.zip"
        task("Подготовка файла", { job ->
            val root = File(host.cacheDir, "outgoing").apply { mkdirs() }
            val yesterday = System.currentTimeMillis() - 86400000L
            check(!Files.isSymbolicLink(root.toPath()) && root.isDirectory)
            root.listFiles()?.filter {
                it.name.startsWith("send-") && !Files.isSymbolicLink(it.toPath()) &&
                    it.isDirectory && it.lastModified() < yesterday
            }?.forEach { previous ->
                previous.listFiles()?.filter { it.isFile }?.forEach { it.delete() }
                previous.delete()
            }
            val dir = Files.createTempDirectory(root.toPath(), "send-").toFile()
            val copy = File(dir, name)
            try {
                if (path == null) {
                    Archives.export(File(base, owner), copy.outputStream(), job)
                } else {
                    val source = ProjectIO.source(base, owner, path)
                    source.inputStream().use { input ->
                        copy.outputStream().use { job.copy(input, it, source.length()) }
                    }
                }
                FileProvider.getUriForFile(host, host.packageName + ".share", copy)
            } catch (e: Exception) {
                copy.delete()
                dir.delete()
                throw e
            }
        }) { uri ->
            val send = Intent(Intent.ACTION_SEND).apply {
                type = mimeFor(name)
                putExtra(Intent.EXTRA_STREAM, uri)
                clipData = ClipData.newRawUri("BASE", uri)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            report("Выберите приложение для отправки")
            runCatching { host.startActivity(Intent.createChooser(send, "Поделиться файлом")) }
                .onFailure { report("Нет приложения для отправки") }
        }
    }

    private fun prompt(label: String, initial: String, action: (String) -> Unit) {
        val input = EditText(host).apply { setSingleLine(); setText(initial) }
        AlertDialog.Builder(host).setTitle(label).setView(input)
            .setPositiveButton("ОК") { _, _ -> action(input.text.toString().trim()) }
            .setNegativeButton("Отмена", null).show()
    }

    private fun download() {
        prompt("Прямая HTTPS-ссылка", "https://") { raw ->
            val link = runCatching { ProjectIO.https(raw) }.getOrNull()
            if (link == null) { report("Проверьте HTTPS-ссылку"); return@prompt }
            val name = link.path.substringAfterLast('/').takeIf {
                it.isNotBlank() && !it.startsWith('.') && it.none { c -> c < ' ' || c in "\\:" }
            } ?: "download.bin"
            chooseFile(name) { uri ->
                task("Скачивание", { job ->
                    try {
                        job.download(link) { resolver.output(uri) }
                    } catch (e: Exception) {
                        // Never echo a URL with signed query parameters into the log.
                        error(if (job.cancelled) "Отменено. Проверьте неполный файл"
                            else "Не удалось скачать файл. Проверьте ссылку и подключение. Возможен неполный файл")
                    }
                    job.bytes
                }) { report("Скачано в Android • $it Б") }
            }
        }
    }

    private fun chooseFolder(code: Int) {
        launch(Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).apply {
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            if (code == 62 || code == 64 || code == 66) addFlags(access or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)
            folder?.let { putExtra(DocumentsContract.EXTRA_INITIAL_URI, it) }
        }, code)
    }

    private fun forget() {
        folder?.takeIf { linkedOwner(it) == null }?.let { old -> runCatching { resolver.releasePersistableUriPermission(old, access) } }
        val edit = prefs.edit().remove("tree")
        prefs.all.keys.filter { it.startsWith("copy:") }.forEach { edit.remove(it) }
        edit.apply()
    }

    private fun export(owner: String, tree: Uri) {
        task("Копирование проекта", { job ->
            val state = TreeStorage(resolver, tree).export(File(base, owner), job)
            if (folder == tree) check(prefs.edit().putString("copy:$owner", state.toString()).commit())
            state.getString("folder")
        }) { report("Сохранено в выбранной папке Android • $it") }
    }

    private companion object { val syncLock = Any() }
    @Volatile private var syncing: Transfer? = null
    fun linked(owner: String) = prefs.contains("link:$owner")
    private fun linkedOwner(uri: Uri) = prefs.all.entries.firstOrNull {
        it.key.startsWith("link:") && it.value == uri.toString()
    }?.key?.removePrefix("link:")

    private fun connect(uri: Uri, name: String, flags: Int) {
        task("Подключение проекта", { job ->
            synchronized(syncLock) {
                require((flags and access) == access) { "Нужны чтение и запись" }
                check(linkedOwner(uri) == null && !linked(name)) { "Папка или имя уже подключены" }
                resolver.takePersistableUriPermission(uri, access)
                try {
                    val hashes = mutableMapOf<String, String>()
                    val entry = Archives.importFolder(base, name) { temp ->
                        val files = TreeStorage(resolver, uri).files(job)
                        require(files.read("base.json")?.use { true } == true ||
                            files.read("index.html")?.use { true } == true) {
                            "Выберите папку с base.json или index.html"
                        }
                        FolderSync(temp, files, job).sync(hashes)
                    }
                    check(prefs.edit().putString("link:$name", uri.toString())
                        .putString("hash:$name", JSONObject(hashes).toString()).commit())
                    entry
                } catch (e: Exception) {
                    if (uri != folder && linkedOwner(uri) == null)
                        runCatching { resolver.releasePersistableUriPermission(uri, access) }
                    throw e
                }
            }
        }) { imported(name, it) }
    }

    fun sync(owner: String, path: String? = null, pushOnly: Boolean = false,
             job: Transfer = Transfer {}, pulled: (String) -> Unit = {},
             resolve: Pair<Divergence, Boolean>? = null, backup: (String?) -> Unit = {}): Int = synchronized(syncLock) {
        val uri = prefs.getString("link:$owner", null) ?: return@synchronized 0
        val stored = prefs.getString("hash:$owner", null) ?: error("Нет истории синхронизации")
        val json = JSONObject(stored)
        val hashes = if (path == null) {
            json.keys().asSequence().associateWith { json.getString(it) }.toMutableMap()
        } else mutableMapOf<String,String>().apply {
            if (json.has(path)) put(path, json.getString(path))
        }
        val files = TreeStorage(resolver, Uri.parse(uri)).files(job)
        syncing = job
        try {
            val engine = FolderSync(File(base, owner), files, job)
            if (resolve == null) engine.sync(hashes, path, pushOnly, pulled)
            else {
                check(path == resolve.first.path)
                backup(engine.resolve(hashes, resolve.first, resolve.second))
                1
            }
        } finally {
            syncing = null
            val updated = if (path == null) JSONObject(hashes).toString()
                else if (hashes[path] == json.opt(path)) stored
                else { if (hashes.containsKey(path)) json.put(path, hashes[path]) else json.remove(path)
                    json.toString() }
            if (updated != stored) check(prefs.edit().putString("hash:$owner", updated).commit())
        }
    }

    fun watching(owner: String) = linked(owner) && prefs.getBoolean("watch:$owner", false)

    private fun manualSync(owner: String, current: String) {
        task("Синхронизация", { job ->
            try {
                val count = sync(owner, job = job)
                count to emptyList<Divergence>()
            } catch (e: FolderConflicts) {
                0 to e.entries
            }
        }) { (count, entries) ->
            if (entries.isEmpty()) {
                report("Синхронизация • изменений: $count")
                imported(owner, current)
                return@task
            }
            val names = entries.map { it.path }.toTypedArray()
            AlertDialog.Builder(host).setTitle("Конфликты • ${entries.size}")
                .setItems(names) { _, i ->
                    val item = entries[i]
                    fun choose(local: Boolean) {
                        var copy: String? = null
                        task("Восстановление", { job ->
                            sync(owner, item.path, job = job, resolve = item to local, backup = { copy = it })
                        }) {
                            imported(owner, current)
                            AlertDialog.Builder(host).setTitle("Синхронизировано")
                                .setMessage(copy?.let { "Вторая версия сохранена в проекте\n$it" }
                                    ?: "Файл восстановлен: ${item.path}")
                                .setPositiveButton("Готово", null).show()
                        }
                    }
                    val dialog = AlertDialog.Builder(host).setTitle(item.path)
                        .setMessage(if (item.here != null && item.there != null)
                            "Какую версию записать в обе папки? Вторая останется в Recovered внутри проекта."
                            else "Файл отсутствует с одной стороны. Восстановить из оставшейся копии?")
                        .setNegativeButton("Отмена", null)
                    if (item.here != null) dialog.setPositiveButton("Из BASE") { _, _ -> choose(true) }
                    if (item.there != null) dialog.setNeutralButton("Из Android") { _, _ -> choose(false) }
                    dialog.show()
                }.setNegativeButton("Закрыть", null).show()
        }
    }

    private fun disconnect(owner: String) {
        task("Отключение", {
            synchronized(syncLock) {
                val tree = Uri.parse(prefs.getString("link:$owner", null)!!)
                check(prefs.edit().remove("link:$owner").remove("hash:$owner").remove("watch:$owner").commit())
                if (tree != folder) runCatching { resolver.releasePersistableUriPermission(tree, access) }
            }
        }) { report("Связь отключена. Файлы сохранены в обеих папках.") }
    }

    private fun world(owner:String):WorldSave {
        val m=JSONObject(ProjectIO.source(base,owner,"base.json").readText())
        require(m.getString("runtime")=="godot")
        val cfg=RuntimeSpec.config(ProjectIO.source(base,owner,RuntimeSpec.entry(m)).readText())
        return WorldSave(host.filesDir,LibrarySet.slot(owner),cfg.getInt("seed"))
    }
    private var importWorld:String?=null
    fun describe(owner: String) {
        chooseFile("BASE-AI-"+BuildConfig.VERSION_NAME+".zip") { uri ->
            task("Описание BASE", { job ->
                val temp = File.createTempFile("spec-", ".zip", host.cacheDir)
                try {
                    temp.outputStream().use { out ->
                        Description.export(host,owner,linked(owner),job,out) { cmd ->
                            (host as MainActivity).sceneRequest(owner,"terminal",cmd)
                        }
                    }
                    temp.inputStream().use { input -> resolver.output(uri).use { out -> job.copy(input,out,temp.length()) } }
                } finally { temp.delete() }
            }) { report("Описание BASE сохранено • $it Б") }
        }
    }

    fun menu(owner: String, path: String) {
        val tree = folder
        val items = mutableListOf<Pair<String, () -> Unit>>()
        items += "Экспорт API для ИИ…" to { describe(owner) }
        val log=File(host.filesDir,LibrarySet.slot(owner)+".log")
        if(log.isFile) items += "Экспорт журнала Godot…" to {
            chooseFile("$owner.log"){uri->task("Журнал",{
                resolver.output(uri).use { out-> log.inputStream().use { it.copyTo(out) }; val stats=File(host.filesDir,LibrarySet.slot(owner)+".stats"); if(stats.isFile){out.write(10);stats.inputStream().use { it.copyTo(out) }} }
            }){report("Журнал экспортирован")}}
        }
        if (runCatching { JSONObject(ProjectIO.source(base,owner,"base.json").readText()).optString("id")=="nw_volume_lab" }.getOrDefault(false)) {
            items += "Экспорт мира Volume Lab…" to {
                chooseFile("$owner.bvl") { uri ->
                    task("Экспорт мира", {
                        val bytes=world(owner).export()
                        resolver.output(uri).use { it.write(bytes) }
                    }) { report("Снимок экспортирован") }
                }
            }
            items += "Восстановить мир Volume Lab…" to {
                AlertDialog.Builder(host).setTitle("Восстановить мир для текущего seed?")
                    .setMessage("Текущее поколение останется резервным до следующего сохранения.")
                    .setPositiveButton("Выбрать снимок") { _,_ ->
                        importWorld=owner
                        launch(Intent(Intent.ACTION_OPEN_DOCUMENT).apply {type="*/*";addCategory(Intent.CATEGORY_OPENABLE)},67)
                    }.setNegativeButton("Отмена",null).show()
                Unit
            }
        }
        items += "Открыть проект из папки Android…" to {
            AlertDialog.Builder(host).setTitle("Связать проект с папкой")
                .setMessage("Выберите отдельную папку с base.json или index.html. BASE создаст одну рабочую копию на диске и будет синхронизировать обычные файлы в обе стороны. Новые файлы тоже передаются. Не помещайте в проект секреты.")
                .setPositiveButton("Выбрать папку") { _, _ -> chooseFolder(66) }
                .setNegativeButton("Отмена", null).show()
            Unit
        }
        if (linked(owner)) {
            items += "Синхронизировать сейчас" to { manualSync(owner, path) }
            val active = watching(owner)
            items += (if (active) "Отключить автосинхронизацию" else "Автосинхронизация каждые 30 с") to {
                prefs.edit().putBoolean("watch:$owner", !active).apply()
                report(if (active) "Автосинхронизация отключена" else
                    "Включено • пока редактор активен, BASE сверяет содержимое всей папки в обе стороны")
            }
            items += "Отвязать проект от папки" to { disconnect(owner) }
        }
        items += "Сохранить файл как…" to { saveAs(owner, path) }
        items += "Поделиться файлом…" to { share(owner, path) }
        items += "Поделиться проектом ZIP…" to {
            AlertDialog.Builder(host).setTitle("Отправить $owner.zip?")
                .setMessage("В архив войдут все обычные файлы проекта. Проверьте, нет ли среди них паролей и ключей.")
                .setPositiveButton("Выбрать приложение") { _, _ -> share(owner, null) }
                .setNegativeButton("Отмена", null).show()
            Unit
        }
        items += "Скачать по HTTPS…" to { download() }
        items += "Выбрать папку Android…" to { chooseFolder(62) }
        items += "Сохранить проект папкой" to {
            if (tree == null) chooseFolder(64) else export(owner, tree)
        }
        if (tree != null && prefs.contains("copy:$owner")) {
            items += "Обновить файлы внешней копии…" to {
                val state = JSONObject(prefs.getString("copy:$owner", null)!!)
                AlertDialog.Builder(host).setTitle(state.getString("folder"))
                    .setMessage("Записать изменения BASE в существующие файлы? Новые, удалённые и изменённые извне файлы будут пропущены. Отмена остановит следующие замены.")
                    .setPositiveButton("Обновить") { _, _ ->
                        task("Обновление копии", { job ->
                            TreeStorage(resolver, tree).update(File(base, owner), state, job) {
                                check(folder == tree && prefs.edit().putString("copy:$owner", state.toString()).commit())
                            }
                        }, report)
                    }.setNegativeButton("Отмена", null).show()
                Unit
            }
        }
        items += "Импорт проекта из папки…" to { chooseFolder(63) }
        if (tree != null) items += "Отключить папку" to { forget(); report("Папка отключена") }
        AlertDialog.Builder(host).setTitle((prefs.getString("link:$owner", null)?.let {
            "$owner ↔ " + DocumentsContract.getTreeDocumentId(Uri.parse(it)) + "\n"
        } ?: "") + "Экспорт • " + (tree?.let {
            DocumentsContract.getTreeDocumentId(it)
        } ?: "папка не выбрана"))
            .setItems(items.map { it.first }.toTypedArray()) { _, i -> items[i].second() }
            .setNegativeButton("Закрыть", null).show()
    }

    fun result(code: Int, result: Int, intent: Intent?, owner: String): Boolean {
        if (code == 65 || code !in 61..67) return false
        val save = destination
        destination = null
        val uri = intent?.data
        if (result != Activity.RESULT_OK || uri == null) return true
        when (code) {
            61 -> if (save == null) report("Операция прервана. Повторите сохранение.") else save(uri)
            62, 64 -> {
                val connected = runCatching {
                    require((intent.flags and access) == access) { "Нужны чтение и запись" }
                    resolver.takePersistableUriPermission(uri, access)
                    if (folder != uri) forget()
                    prefs.edit().putString("tree", uri.toString()).apply()
                }
                connected.fold({
                    if (code == 64) export(owner, uri)
                    else report("Доступ к папке сохранён. Выберите «Сохранить проект папкой».")
                }) { report("Нет постоянного доступа. Выберите другую папку в Документах.") }
            }
            67 -> {
                if(importWorld!=owner) { report("Повторите выбор снимка");return true }
                importWorld=null
                task("Восстановление", {
                    val store=world(owner)
                    store.restore(resolver.openInputStream(uri) ?: error("Нет доступа к снимку"))
                }) {report("Снимок восстановлен. Запустите проект.")}
            }
            66 -> {
                val existing = linkedOwner(uri)
                if (existing != null) {
                    task("Повторное подключение", { job ->
                        require((intent.flags and access) == access) { "Нужны чтение и запись" }
                        resolver.takePersistableUriPermission(uri, access)
                        sync(existing, job = job)
                        RuntimeSpec.entry(JSONObject(File(File(base, existing), "base.json").readText()))
                    }) { imported(existing, it) }
                }
                else {
                    val proposed = DocumentsContract.getTreeDocumentId(uri)
                        .substringAfterLast('/').substringAfterLast(':').ifBlank { "Android" }
                    val name = if (File(base, proposed).exists()) "$proposed-Android" else proposed
                    prompt("Имя проекта в BASE", name) { connect(uri, it, intent.flags) }
                }
            }
            63 -> prompt("Имя новой копии проекта", "") { name ->
                task("Импорт папки", { job ->
                    Archives.importFolder(base, name) { TreeStorage(resolver, uri).importInto(it, job) }
                }) { entry -> imported(name, entry) }
            }
        }
        return true
    }
}

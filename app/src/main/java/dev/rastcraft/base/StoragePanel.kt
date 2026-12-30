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

    fun cancel() { transfer?.cancelled = true }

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
            if (code == 62 || code == 64) addFlags(access or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)
            folder?.let { putExtra(DocumentsContract.EXTRA_INITIAL_URI, it) }
        }, code)
    }

    private fun forget() {
        folder?.let { old -> runCatching { resolver.releasePersistableUriPermission(old, access) } }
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

    fun menu(owner: String, path: String) {
        val tree = folder
        val items = mutableListOf<Pair<String, () -> Unit>>()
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
        AlertDialog.Builder(host).setTitle("Хранилище • " + (tree?.let {
            DocumentsContract.getTreeDocumentId(it)
        } ?: "папка не выбрана"))
            .setItems(items.map { it.first }.toTypedArray()) { _, i -> items[i].second() }
            .setNegativeButton("Закрыть", null).show()
    }

    fun result(code: Int, result: Int, intent: Intent?, owner: String): Boolean {
        if (code !in 61..64) return false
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
            63 -> prompt("Имя новой копии проекта", "") { name ->
                task("Импорт папки", { job ->
                    Archives.importFolder(base, name) { TreeStorage(resolver, uri).importInto(it, job) }
                }) { entry -> imported(name, entry) }
            }
        }
        return true
    }
}

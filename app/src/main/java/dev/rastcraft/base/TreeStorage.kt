package dev.rastcraft.base

import android.content.ContentResolver
import android.net.Uri
import android.provider.DocumentsContract as Docs
import android.provider.DocumentsContract.Document as Doc
import android.provider.OpenableColumns
import java.io.File
import org.json.JSONObject
import java.util.UUID
import java.net.URLConnection

internal fun ContentResolver.displayName(uri: Uri): String =
    query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
        if (it.moveToFirst()) it.getString(0) else null
    } ?: error("Провайдер не вернул имя")

internal fun ContentResolver.output(uri: Uri) =
    openOutputStream(uri, "wt") ?: error("Документ недоступен для записи")

internal fun mimeFor(name: String) = when (name.substringAfterLast('.').lowercase()) {
    "js", "mjs" -> "text/javascript"
    "json" -> "application/json"
    "rs", "rhai", "wgsl", "wat", "py", "md" -> "text/plain"
    else -> URLConnection.guessContentTypeFromName(name) ?: "application/octet-stream"
}

internal class TreeStorage(private val resolver: ContentResolver, private val tree: Uri) {
    private val root = Docs.buildDocumentUriUsingTree(tree, Docs.getTreeDocumentId(tree))

    private fun create(parent: Uri, type: String, name: String): Uri {
        require('/' !in name)
        return Docs.createDocument(resolver, parent, type, Archives.safe(name))
            ?: error("Не удалось создать $name")
    }

    fun export(project: File, transfer: Transfer): JSONObject {
        val hashes = JSONObject()
        val folder = create(root, Doc.MIME_TYPE_DIR, project.name + "-" + System.currentTimeMillis())
        try {
            val folders = mutableMapOf(project to folder)
            for (file in ProjectIO.visible(project)) {
                transfer.checkActive()
                val parent = folders.getValue(file.parentFile!!)
                var item = create(parent, if (file.isDirectory) Doc.MIME_TYPE_DIR else mimeFor(file.name), file.name)
                if (resolver.displayName(item) != file.name) {
                    // Providers may append a MIME suffix, for example main.rhai.txt.
                    item = Docs.renameDocument(resolver, item, file.name) ?: error("Не удалось сохранить имя ${file.name}")
                }
                check(resolver.displayName(item) == file.name) { "Провайдер изменил имя ${file.name}" }
                if (file.isDirectory) folders[file] = item
                else file.inputStream().use { input ->
                    val digest = java.security.MessageDigest.getInstance("SHA-256")
                    resolver.output(item).use {
                        transfer.copy(java.security.DigestInputStream(input, digest), it, file.length())
                    }
                    val hash = digest.digest().joinToString("") { b -> "%02x".format(b) }
                    check(remoteHash(item, transfer) == hash) { "Ошибка проверки ${file.name}" }
                    hashes.put(file.relativeTo(project).invariantSeparatorsPath, hash)
                }
            }
            return JSONObject().put("folder", resolver.displayName(folder))
                .put("id", Docs.getDocumentId(folder)).put("hashes", hashes)
        } catch (e: Exception) {
            // Only the newly created child belongs to this operation.
            runCatching { Docs.deleteDocument(resolver, folder) }
            throw e
        }
    }

    fun importInto(temp: File, transfer: Transfer) {
        val queue = ArrayDeque<Pair<Uri, File>>()
        val seen = hashSetOf<String>()
        queue.add(root to temp)
        while (queue.isNotEmpty()) {
            transfer.checkActive()
            val (dir, local) = queue.removeFirst()
            val id = Docs.getDocumentId(dir)
            check(seen.add(id)) { "Зацикленный каталог" }
            val listing = Docs.buildChildDocumentsUriUsingTree(tree, id)
            val columns = arrayOf(Doc.COLUMN_DOCUMENT_ID, Doc.COLUMN_DISPLAY_NAME, Doc.COLUMN_MIME_TYPE, Doc.COLUMN_SIZE)
            val rows = resolver.query(listing, columns, null, null, null) ?: error("Каталог недоступен")
            rows.use {
                check(!rows.extras.getBoolean(Docs.EXTRA_LOADING)) { "Каталог ещё загружается. Повторите импорт." }
                while (rows.moveToNext()) {
                    transfer.checkActive()
                    val name = rows.getString(1)
                    if (name.startsWith('.')) continue
                    require('/' !in name)
                    val target = File(local, Archives.safe(name))
                    val item = Docs.buildDocumentUriUsingTree(tree, rows.getString(0))
                    if (rows.getString(2) == Doc.MIME_TYPE_DIR) {
                        check(target.mkdir()) { "Повтор каталога" }
                        queue.add(item to target)
                    } else {
                        check(target.createNewFile()) { "Повтор файла" }
                        val size = if (rows.isNull(3)) -1L else rows.getLong(3)
                        val stream = resolver.openInputStream(item) ?: error("Не удалось прочитать $name")
                        stream.use { input -> target.outputStream().use { transfer.copy(input, it, size) } }
                    }
                }
            }
        }
    }
    private fun remoteHash(uri: Uri, job: Transfer) =
        Snapshot.hash(resolver.openInputStream(uri) ?: error("Нет доступа к документу"), job)

    private fun children(parent: Uri, job: Transfer): Map<String, Uri> {
        val listing = Docs.buildChildDocumentsUriUsingTree(tree, Docs.getDocumentId(parent))
        val columns = arrayOf(Doc.COLUMN_DISPLAY_NAME, Doc.COLUMN_DOCUMENT_ID)
        val rows = resolver.query(listing, columns, null, null, null) ?: error("Нет доступа к папке")
        return rows.use {
            check(!it.extras.getBoolean(Docs.EXTRA_LOADING)) { "Папка ещё загружается" }
            val result = mutableMapOf<String, Uri>()
            while (it.moveToNext()) {
                job.checkActive()
                val uri = Docs.buildDocumentUriUsingTree(tree, it.getString(1))
                check(result.put(it.getString(0), uri) == null) { "Повтор имени в папке" }
            }
            result
        }
    }

    private fun rename(uri: Uri, name: String): Uri {
        val next = Docs.renameDocument(resolver, uri, name) ?: error("Не удалось переименовать в $name")
        check(resolver.displayName(next) == name) { "Провайдер изменил имя $name" }
        return next
    }

    fun update(project: File, state: JSONObject, job: Transfer, save: () -> Unit): String {
        val name = state.getString("folder")
        val dir = children(root, job)[name] ?: error("Не найдена папка $name")
        check(Docs.getDocumentId(dir) == state.getString("id")) { "Папка $name заменена" }
        val hashes = state.getJSONObject("hashes")
        val cache = mutableMapOf<Uri, Map<String, Uri>>()
        var written = 0
        var skipped = 0
        var first = ""
        fun skip(path: String) {
            if (skipped++ == 0) first = " • первый пропуск: $path"
        }
        val remaining = hashes.keys().asSequence().toMutableSet()
        for (file in ProjectIO.visible(project).filter { it.isFile }) {
            val path = file.relativeTo(project).invariantSeparatorsPath
            if (!remaining.remove(path)) { skip(path); continue }
            var parent = dir
            val parts = path.split('/')
            var item: Uri? = dir
            for (part in parts) {
                parent = checkNotNull(item)
                item = cache.getOrPut(parent) { children(parent, job) }[part]
                if (item == null) break
            }
            val old = hashes.getString(path)
            val local = Snapshot.hash(file.inputStream(), job)
            val remote = item?.let { remoteHash(it, job) }
            when (Snapshot.plan(old, local, remote)) {
                Snapshot.Action.SAME -> continue
                Snapshot.Action.CONFLICT -> { skip(path); continue }
                Snapshot.Action.ADOPT -> Unit
                Snapshot.Action.WRITE -> {
                    val original = checkNotNull(item)
                    publishFile(parent, original, file, old, local, job)
                    written++
                }
            }
            hashes.put(path, local)
            save()
        }
        remaining.forEach { skip(it) }
        return "$name • обновлено: $written • пропущено: $skipped$first"
    }
    private fun publishFile(parent: Uri, original: Uri?, file: File, old: String?, local: String, job: Transfer) {
        val token = UUID.randomUUID()
        val backup = "BASE-$token.bak"
        val stage = create(parent, "application/octet-stream", "BASE-$token.tmp")
        try {
            file.inputStream().use { input ->
                resolver.output(stage).use { job.copy(input, it, file.length()) }
            }
            check(remoteHash(stage, job) == local && children(parent, job)[file.name] == original &&
                original?.let { remoteHash(it, job) } == old) {
                "Изменения во время копирования ${file.name}"
            }
            job.checkActive()
        } catch (e: Exception) {
            runCatching { Docs.deleteDocument(resolver, stage) }
            throw e
        }
        val verify: (Uri) -> Unit = { check(remoteHash(it, Transfer {}) == local) }
        if (original == null) {
            verify(rename(stage, file.name))
        } else {
            val cleaned = Snapshot.replace(original, stage, file.name, backup, ::rename, verify,
                { remoteHash(it, Transfer {}) == old && Docs.deleteDocument(resolver, it) })
            if (!cleaned) error("Файл сохранён. Осталась резервная копия $backup")
        }
    }

    fun files(job: Transfer): FolderFiles = object : FolderFiles {
        private val index = mutableMapOf<Uri, Map<String, Uri>>()
        private fun list(dir: Uri) = index.getOrPut(dir) { children(dir, job) }
        private fun directory(item: Uri) = resolver.getType(item) == Doc.MIME_TYPE_DIR

        override fun paths(): Set<String> {
            val result = mutableSetOf<String>()
            val queue = ArrayDeque<Pair<Uri, String>>()
            val seen = mutableSetOf<Uri>()
            queue.add(root to "")
            while (queue.isNotEmpty()) {
                val (dir, prefix) = queue.removeFirst()
                check(seen.add(dir)) { "Зацикленный каталог" }
                for ((name, item) in list(dir)) {
                    job.checkActive()
                    if (name.startsWith('.') || Regex("BASE-[a-f0-9-]{36}\\.(bak|tmp)").matches(name)) continue
                    require('/' !in name)
                    val path = prefix + Archives.safe(name)
                    if (directory(item)) queue.add(item to "$path/") else result.add(path)
                }
            }
            return result
        }

        private fun parent(path: String, make: Boolean): Uri? {
            var dir = root
            for (part in Archives.safe(path).split('/').dropLast(1)) {
                val item = list(dir)[part] ?: if (make) {
                    val child = create(dir, Doc.MIME_TYPE_DIR, part)
                    index.remove(dir)
                    check(resolver.displayName(child) == part) { "Не удалось создать $part" }
                    child
                } else return null
                check(directory(item)) { "Ожидался каталог: $part" }
                dir = item
            }
            return dir
        }

        override fun read(path: String): java.io.InputStream? {
            val dir = parent(path, false) ?: return null
            val item = list(dir)[path.substringAfterLast('/')] ?: return null
            check(!directory(item)) { "Ожидался файл: $path" }
            return resolver.openInputStream(item) ?: error("Не удалось прочитать $path")
        }

        override fun publish(path: String, source: File, previous: String?, expected: String) {
            val dir = parent(path, true)!!
            publishFile(dir, list(dir)[source.name], source, previous, expected, job)
            index.remove(dir)
        }
    }
}

package dev.rastcraft.base

import android.content.ContentResolver
import android.net.Uri
import android.provider.DocumentsContract as Docs
import android.provider.DocumentsContract.Document as Doc
import android.provider.OpenableColumns
import java.io.File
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

    fun export(project: File, transfer: Transfer): String {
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
                    resolver.output(item).use { transfer.copy(input, it, file.length()) }
                }
            }
            return resolver.displayName(folder)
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
}

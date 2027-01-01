package dev.rastcraft.base

import android.app.Activity
import android.database.MatrixCursor
import android.os.CancellationSignal
import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document as Doc
import android.provider.DocumentsProvider
import java.io.File

// Emulator only. Exercise the real ContentResolver / DocumentsContract boundary.
class ProbeDocuments : DocumentsProvider() {
    private val root get() = File(context!!.cacheDir, "probe-provider").apply { mkdirs() }
    private fun file(id: String): File {
        val path = if (id=="root") root else File(root, Archives.safe(id))
        require(path.canonicalPath.startsWith(root.canonicalPath + "/") || path == root)
        return path
    }
    private fun id(f: File) = if (f==root) "root" else f.relativeTo(root).invariantSeparatorsPath
    override fun onCreate() = true
    override fun queryRoots(projection: Array<out String>?) = MatrixCursor(projection ?: arrayOf("root_id"))
    override fun isChildDocument(parentDocumentId: String, documentId: String) =
        file(documentId).canonicalPath.startsWith(file(parentDocumentId).canonicalPath + "/")
    private fun rows(files: List<File>, columns: Array<out String>?): MatrixCursor {
        val cursor = MatrixCursor(columns ?: arrayOf(Doc.COLUMN_DOCUMENT_ID, Doc.COLUMN_MIME_TYPE))
        for (f in files) cursor.addRow(cursor.columnNames.map {
            when(it) {
                Doc.COLUMN_DOCUMENT_ID -> id(f)
                Doc.COLUMN_DISPLAY_NAME -> f.name
                Doc.COLUMN_MIME_TYPE -> if (f.isDirectory) Doc.MIME_TYPE_DIR else "application/octet-stream"
                else -> null
            }
        })
        return cursor
    }
    override fun queryDocument(documentId: String, projection: Array<out String>?) =
        rows(listOf(file(documentId)), projection)
    override fun queryChildDocuments(parentDocumentId: String, projection: Array<out String>?, sortOrder: String?) =
        rows(file(parentDocumentId).listFiles()!!.toList(), projection)
    override fun openDocument(documentId: String, mode: String, signal: CancellationSignal?) =
        ParcelFileDescriptor.open(file(documentId), ParcelFileDescriptor.parseMode(mode))
    override fun createDocument(parentDocumentId: String, mimeType: String, displayName: String): String {
        val f = File(file(parentDocumentId), Archives.safe(displayName))
        check(if (mimeType == Doc.MIME_TYPE_DIR) f.mkdir() else f.createNewFile())
        return id(f)
    }
    override fun renameDocument(documentId: String, displayName: String): String {
        val old = file(documentId)
        val next = File(old.parentFile, Archives.safe(displayName))
        check(!next.exists() && old.renameTo(next))
        return id(next)
    }
    override fun deleteDocument(documentId: String) { check(file(documentId).delete()) }
}

internal fun Activity.checkSync() {
    val tree = DocumentsContract.buildTreeDocumentUri("dev.rastcraft.base.probe", "root")
    val remote = File(cacheDir, "probe-provider").apply { mkdirs() }
    val local = File(cacheDir, "probe-local").apply { mkdirs() }
    val source = File(remote, "main.gd")
    val target = File(local, "main.gd")
    val hashes = mutableMapOf<String,String>()
    fun engine(): FolderSync {
        val job = Transfer {}
        return FolderSync(local, TreeStorage(contentResolver, tree).files(job), job)
    }
    source.writeText("one")
    check(engine().sync(hashes)==1 && target.readText()=="one")
    target.writeText("two")
    check(engine().sync(hashes)==1 && source.readText()=="two")
    source.writeText("three")
    target.writeText("four")
    val issue = try { engine().sync(hashes); error("missing conflict") }
        catch(e: FolderConflicts) { e.entries.single() }
    val copy = engine().resolve(hashes, issue, false)!!
    check(target.readText()=="three" && File(local,copy).readText()=="four")
    check(engine().sync(hashes)==1 && File(remote,copy).readText()=="four")
    check(engine().sync(hashes)==0)
    android.util.Log.i("BASE_SYNC","SAF PASS pull push conflict backup")
}

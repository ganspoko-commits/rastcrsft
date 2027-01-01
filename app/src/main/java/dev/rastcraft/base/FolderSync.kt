package dev.rastcraft.base

import java.io.File
import java.io.InputStream
import java.nio.file.Files
import java.nio.file.StandardCopyOption.ATOMIC_MOVE

internal interface FolderFiles {
    fun paths(): Set<String>
    fun read(path: String): InputStream?
    fun publish(path: String, source: File, previous: String?, expected: String)
}

internal data class Divergence(val path: String, val previous: String?, val here: String?, val there: String?)

internal class FolderConflicts(val entries: List<Divergence>) : IllegalStateException(
    "Конфликт или удаление: ${entries.first().path} (всего ${entries.size}). Откройте «Синхронизировать сейчас»."
)

internal class FolderSync(
    private val root: File, private val folder: FolderFiles, private val job: Transfer
) {
    private fun local(path: String): File {
        var file = root
        require(root.isDirectory && !Files.isSymbolicLink(root.toPath()))
        for (part in Archives.safe(path).split('/')) {
            file = File(file, part)
            require(!Files.isSymbolicLink(file.toPath())) { "Ссылка запрещена: $path" }
        }
        check(!file.exists() || file.isFile) { "Конфликт типа: $path" }
        return file
    }

    private fun digest(file: File) = if (file.isFile) Snapshot.hash(file.inputStream(), job) else null

    private fun pull(path: String, file: File, before: String?, expected: String) {
        val dir = file.parentFile!!
        check(dir.isDirectory || dir.mkdirs()) { "Нет доступа к $path" }
        val tmp = Files.createTempFile(dir.toPath(), ".pull-", ".tmp").toFile()
        try {
            val stream = folder.read(path) ?: error("Файл исчез: $path")
            stream.use { input -> tmp.outputStream().use { job.copy(input, it) } }
            check(digest(tmp) == expected && digest(local(path)) == before) {
                "Изменения во время чтения: $path"
            }
            job.checkActive()
            Files.move(tmp.toPath(), file.toPath(), ATOMIC_MOVE)
        } finally {
            tmp.delete()
        }
    }

    // Revalidate the exact versions shown to the user before replacing either copy.
    fun resolve(hashes: MutableMap<String, String>, item: Divergence, useLocal: Boolean): String? {
        val path = item.path
        val file = local(path)
        val chosen = requireNotNull(if (useLocal) item.here else item.there)
        val other = if (useLocal) item.there else item.here
        check(hashes[path] == item.previous && digest(file) == item.here &&
            folder.read(path)?.let { Snapshot.hash(it, job) } == item.there) {
            "Версии изменились. Повторите синхронизацию: $path"
        }
        val backup = other?.let {
            val name = "Recovered/${java.util.UUID.randomUUID()}/${file.name.take(40)}.bak"
            val copy = local(name)
            check(copy.parentFile!!.mkdirs())
            try {
                val input = if (useLocal) checkNotNull(folder.read(path)) else file.inputStream()
                input.use { stream -> copy.outputStream().use { out -> job.copy(stream, out) } }
                check(digest(copy) == other) { "Не удалось проверить резервную копию $path" }
            } catch (e: Exception) {
                copy.delete()
                throw e
            }
            name
        }
        job.checkActive()
        if (useLocal) folder.publish(path, file, item.there, chosen)
        else pull(path, file, item.here, chosen)
        hashes[path] = chosen
        return backup
    }

    // One immutable baseline per path. A missing tracked file is never silently recreated.
    fun sync(hashes: MutableMap<String, String>, only: String? = null, pushOnly: Boolean = false,
             pulled: (String) -> Unit = {}): Int {
        val paths = if (only != null) setOf(only) else {
            val disk = ProjectIO.visible(root).filter { it.isFile }
                .map { it.relativeTo(root).invariantSeparatorsPath }.toSet()
            disk + folder.paths() + hashes.keys
        }
        var changes = 0
        val conflicts = mutableListOf<Divergence>()
        for (path in paths) {
            job.checkActive()
            val file = local(path)
            val previous = hashes[path]
            val here = digest(file)
            val there = folder.read(path)?.let { Snapshot.hash(it, job) }
            when {
                here == there -> {
                    if (here == null) hashes.remove(path) else hashes[path] = here
                    continue
                }
                here == previous && there != null && !pushOnly -> {
                    pull(path, file, here, there)
                    hashes[path] = there
                    pulled(path)
                }
                there == previous && here != null -> {
                    folder.publish(path, file, there, here)
                    hashes[path] = here
                }
                else -> { conflicts.add(Divergence(path, previous, here, there)); continue }
            }
            changes++
        }
        if (conflicts.isNotEmpty()) throw FolderConflicts(conflicts)
        return changes
    }
}

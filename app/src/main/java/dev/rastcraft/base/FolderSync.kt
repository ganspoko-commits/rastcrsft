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

    // One immutable baseline per path. A missing tracked file is never silently recreated.
    fun sync(hashes: MutableMap<String, String>, only: String? = null, pushOnly: Boolean = false): Int {
        val paths = if (only != null) setOf(only) else {
            val disk = ProjectIO.visible(root).filter { it.isFile }
                .map { it.relativeTo(root).invariantSeparatorsPath }.toSet()
            disk + folder.paths() + hashes.keys
        }
        var changes = 0
        val conflicts = mutableListOf<String>()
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
                }
                there == previous && here != null -> {
                    folder.publish(path, file, there, here)
                    hashes[path] = here
                }
                else -> { conflicts.add(path); continue }
            }
            changes++
        }
        check(conflicts.isEmpty()) {
            "Конфликт или удаление: ${conflicts.first()} (всего ${conflicts.size}). Обе версии сохранены. Сверьте файлы или отключите связь."
        }
        return changes
    }
}

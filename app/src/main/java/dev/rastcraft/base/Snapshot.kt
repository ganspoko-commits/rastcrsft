package dev.rastcraft.base

import java.io.InputStream
import java.security.MessageDigest

internal object Snapshot {
    enum class Action { SAME, WRITE, ADOPT, CONFLICT }

    fun plan(previous: String, local: String, remote: String?): Action = when {
        local == remote -> if (local == previous) Action.SAME else Action.ADOPT
        remote == previous -> Action.WRITE
        else -> Action.CONFLICT
    }

    fun hash(stream: InputStream, job: Transfer): String = stream.use {
        val digest = MessageDigest.getInstance("SHA-256")
        val buffer = ByteArray(65536)
        while (true) {
            job.checkActive()
            val n = it.read(buffer)
            if (n < 0) break
            digest.update(buffer, 0, n)
        }
        digest.digest().joinToString("") { b -> "%02x".format(b) }
    }

    // Only the staged file may be discarded. Keep the backup on any uncertain outcome.
    fun <T> replace(
        original: T, staged: T, name: String, backupName: String,
        rename: (T, String) -> T, verify: (T) -> Unit, remove: (T) -> Boolean
    ): Boolean {
        val backup = rename(original, backupName)
        val published = try {
            rename(staged, name)
        } catch (e: Exception) {
            runCatching { rename(backup, name) }.onFailure {
                error("Проверьте резервную копию $backupName для $name")
            }
            throw e
        }
        try {
            verify(published)
        } catch (e: Exception) {
            error("Проверьте файл $name. Исходник сохранён как $backupName")
        }
        return runCatching { remove(backup) }.getOrDefault(false)
    }
}

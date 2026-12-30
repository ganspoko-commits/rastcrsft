package dev.rastcraft.base

import java.io.*
import java.net.URI
import java.nio.file.Files
import javax.net.ssl.HttpsURLConnection

internal object ProjectIO {
    fun visible(root: File): Sequence<File> {
        require(root.isDirectory && !Files.isSymbolicLink(root.toPath())) { "Нет каталога проекта" }
        return root.walkTopDown().onEnter {
            (it == root || !it.name.startsWith('.')) && !Files.isSymbolicLink(it.toPath())
        }.onFail { _, error -> throw error }.filter {
            it != root && !it.name.startsWith('.') && !Files.isSymbolicLink(it.toPath())
        }
    }

    fun source(base: File, project: String, path: String): File {
        require('/' !in project)
        var file = File(base, Archives.safe(project))
        require(!Files.isSymbolicLink(file.toPath()))
        for (part in Archives.safe(path).split('/')) {
            file = File(file, part)
            require(!Files.isSymbolicLink(file.toPath())) { "Ссылка запрещена" }
        }
        require(file.isFile) { "Файл отсутствует" }
        return file
    }

    fun https(raw: String): URI {
        val uri = runCatching { URI(raw.trim()) }.getOrNull()
        require(uri != null && uri.scheme.equals("https", true) && !uri.host.isNullOrBlank() &&
            uri.rawUserInfo == null && uri.port in -1..65535) { "Нужна прямая HTTPS-ссылка без логина и пароля" }
        return uri
    }
}

internal class Transfer(private val progress: (Long) -> Unit) {
    @Volatile var cancelled = false
    var bytes = 0L
        private set
    private val buffer = ByteArray(65536)
    fun checkActive() = check(!cancelled) { "Операция отменена" }

    fun copy(input: InputStream, output: OutputStream, expected: Long = -1) {
        val before = bytes
        while (true) {
            checkActive()
            val n = input.read(buffer)
            if (n < 0) break
            output.write(buffer, 0, n)
            bytes += n
            progress(bytes)
        }
        check(expected < 0 || bytes - before == expected) { "Размер файла изменился или передача оборвалась" }
    }

    fun download(url: URI, destination: () -> OutputStream) {
        var next = url
        repeat(6) {
            checkActive()
            val connection = ProjectIO.https(next.toString()).toURL().openConnection() as HttpsURLConnection
            try {
                connection.instanceFollowRedirects = false
                connection.connectTimeout = 15000
                connection.readTimeout = 20000
                connection.useCaches = false
                connection.setRequestProperty("Accept-Encoding", "identity")
                val status = connection.responseCode
                if (status in listOf(301, 302, 303, 307, 308)) {
                    val location = connection.getHeaderField("Location") ?: error("Нет адреса перенаправления")
                    next = next.resolve(location)
                } else {
                    check(status == 200) { "HTTP $status" }
                    connection.inputStream.use { input ->
                        destination().use { out -> copy(input, out, connection.contentLengthLong) }
                    }
                    return
                }
            } finally { connection.disconnect() }
        }
        error("Слишком много перенаправлений")
    }
}

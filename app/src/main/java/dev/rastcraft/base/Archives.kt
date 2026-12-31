package dev.rastcraft.base

import java.io.*
import java.nio.file.Files
import java.util.zip.*
import org.json.JSONObject

internal object Archives {
    fun export(root: File, output: OutputStream, transfer: Transfer = Transfer {}) {
        ZipOutputStream(output.buffered()).use { zip ->
            ProjectIO.visible(root)
                .filter { it.isFile && !it.name.startsWith('.') }.forEach { file ->
                    zip.putNextEntry(ZipEntry(file.relativeTo(root).invariantSeparatorsPath))
                    file.inputStream().use { transfer.copy(it, zip, file.length()) }
                    zip.closeEntry()
                }
        }
    }

    fun safe(name: String): String {
        require(name.split('/').all {
            it.isNotBlank() && !it.startsWith('.') && '\\' !in it && ':' !in it && '\u0000' !in it
        }) { "Недопустимый путь" }
        return name
    }

    fun stageModule(base: File, input: InputStream): File {
        val tmp = Files.createTempDirectory(base.toPath(), ".stage-").toFile()
        try {
            unpack(tmp, input)
            val manifest = File(tmp, "manifest.json")
            require(manifest.isFile && manifest.length() <= 1048576) { "Проверьте manifest.json" }
            val entry = safe(JSONObject(manifest.readText()).getString("entry"))
            require(File(tmp, entry).isFile) { "Не найден файл модуля" }
            return tmp
        } catch (e: Throwable) {
            tmp.deleteRecursively()
            throw e
        }
    }

    private fun unpack(tmp: File, input: InputStream) {
        ZipInputStream(input.buffered()).use { zip ->
            val buffer = ByteArray(65536)
            while (true) {
                val entry = zip.nextEntry ?: break
                val dest = File(tmp, safe(entry.name.removeSuffix("/")))
                if (entry.isDirectory) {
                    require(dest.mkdirs() || dest.isDirectory)
                } else {
                    dest.parentFile!!.mkdirs()
                    require(dest.createNewFile()) { "Повтор файла" }
                    dest.outputStream().use { out ->
                        while (true) {
                            val count = zip.read(buffer)
                            if (count < 0) break
                            check(tmp.usableSpace > 32L * 1024 * 1024) { "Недостаточно места" }
                            out.write(buffer, 0, count)
                        }
                    }
                }
            }
        }
    }

    fun restore(base: File, name: String, input: InputStream): String =
        importFolder(base, name) { unpack(it, input) }

    fun importFolder(base: File, name: String, populate: (File) -> Unit): String {
        require('/' !in name)
        val project = File(base, safe(name))
        require(!project.exists()) { "Проект уже существует" }
        val tmp = Files.createTempDirectory(base.toPath(), ".import").toFile()
        try {
            populate(tmp)
            val config = File(tmp, "base.json")
            if (!config.exists() && File(tmp,"project.godot").isFile)
                config.writeText(JSONObject().put("schema",2).put("runtime","godot").put("entry","project.godot").put("name",name).toString())
            if (!config.exists() && File(tmp, "index.html").isFile) {
                config.writeText(JSONObject().put("schema", 1).put("name", name).put("id", name)
                    .put("runtime", "web").put("entry", "index.html").toString(2))
            }
            val manifest = JSONObject(config.readText())
            val entry = RuntimeSpec.entry(manifest)
            if (manifest.optString("runtime")=="godot" && entry=="world.json") RuntimeSpec.config(File(tmp, entry).readText())
            require(File(tmp, entry).isFile) { "Нет точки входа" }
            Files.move(tmp.toPath(), project.toPath())
            return entry
        } finally {
            tmp.deleteRecursively()
        }
    }
}

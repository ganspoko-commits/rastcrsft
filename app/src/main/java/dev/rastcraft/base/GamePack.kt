package dev.rastcraft.base

import android.content.Context
import org.json.JSONObject
import java.io.File
import java.io.InputStream
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

/** Stream a launch snapshot. Project metadata and user scripts are never rewritten on disk. */
internal object GamePack {
    private val reserved = setOf("project.binary", "base_metrics.gd", "base_host.gd",
        "base_host.tscn", "base_media.gd", "base_uids.json")
    private val media = setOf("png","jpg","jpeg","webp","wav","mp3","ogg","glb")
    private val plugins = setOf("so","gdextension","jar","apk","dex","pck","aar")
    private val headerUid = Regex("""(?:^|\s)uid\s*=\s*"(uid://[a-z0-9]+)"""")
    private val sidecarUid = Regex("""uid://[a-z0-9]+""")
    private val mainScene = Regex("""(?m)^\s*(?:application/)?run/main_scene\s*=\s*"([^"]+)"""")

    fun build(ctx:Context, owner:String) {
        val root=File(ctx.filesDir,"projects")
        ProjectIO.source(root,owner,"project.godot")
        val tmp=File.createTempFile("pack", ".tmp",ctx.cacheDir)
        try {
            write(File(root,owner),tmp)
            Files.move(tmp.toPath(),File(ctx.cacheDir,LibrarySet.slot(owner)+".zip").toPath(),
                StandardCopyOption.ATOMIC_MOVE)
        } finally { tmp.delete() }
    }

    private fun uidOf(file: File): String? = when(file.extension.lowercase()) {
        "tscn","tres" -> file.bufferedReader().useLines { lines ->
            val header=lines.map { it.trimStart('\uFEFF',' ','\t') }
                .firstOrNull { it.isNotBlank() && !it.startsWith(';') }
            if(header?.startsWith("[gd_")==true) headerUid.find(header)?.groupValues?.get(1) else null
        }
        "uid" -> file.bufferedReader().use { it.readLine()?.trim()?.takeIf(sidecarUid::matches) }
        else -> null
    }

    fun write(dir:File,tmp:File) {
        val config=File(dir,"project.godot")
        require(config.isFile && !Files.isSymbolicLink(config.toPath())){"Нет project.godot"}
        val text=config.readText().removePrefix("\uFEFF")
        val scene=mainScene.find(text)?.groupValues?.get(1)
            ?: throw IllegalArgumentException("Задайте run/main_scene в project.godot")
        val ids=JSONObject()
        ZipOutputStream(tmp.outputStream().buffered()).use { zip ->
            fun add(name:String,data:InputStream){
                data.use { zip.putNextEntry(ZipEntry(name)); it.copyTo(zip); zip.closeEntry() }
            }
            for(f in ProjectIO.visible(dir).filter { it.isFile }){
                val name=Archives.safe(f.relativeTo(dir).invariantSeparatorsPath)
                require(f.extension.lowercase() !in plugins && name !in reserved){
                    "Запрещённый файл в проекте: $name"
                }
                if(name=="project.godot")continue
                // Editor remaps point into .godot/imported, absent from runtime snapshots.
                val source=name.removeSuffix(".import")
                val raw=source!=name && source.substringAfterLast('.').lowercase() in media
                val uid=if(raw) f.bufferedReader().useLines { lines ->
                    lines.map { it.trim() }.takeWhile { !it.startsWith("[") || it=="[remap]" }
                        .mapNotNull { headerUid.find(it)?.groupValues?.get(1) }.firstOrNull()
                } else uidOf(f)
                if(uid!=null){
                    val target=if(raw)source else if(name.endsWith(".uid"))name.removeSuffix(".uid") else name
                    val path="res://$target"
                    if(target==name || File(dir,target).isFile) {
                        require(!ids.has(uid) || ids.getString(uid)==path){
                            "Повтор UID $uid в ${ids.getString(uid)} и $path"
                        }
                        ids.put(uid,path)
                    }
                }
                if(!raw) add(name,f.inputStream())
            }
            val path=if(scene.startsWith("uid://"))ids.optString(scene,"") else scene
            require(path.startsWith("res://") && path.endsWith(".tscn")){
                "Не удалось разрешить главную сцену $scene. Укажите res://путь.tscn"
            }
            val entry=Archives.safe(path.removePrefix("res://"))
            require(entry !in reserved && File(dir,entry).isFile){"Нет главной сцены $path"}
            add("project.godot",text.byteInputStream())
            add("base_uids.json",ids.toString().byteInputStream())
        }
    }
}

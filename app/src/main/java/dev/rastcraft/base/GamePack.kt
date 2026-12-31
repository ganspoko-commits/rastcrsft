package dev.rastcraft.base

import android.content.Context
import java.io.File
import java.io.InputStream
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

internal object GamePack {
    fun build(ctx:Context,owner:String){
        val root=File(ctx.filesDir,"projects")
        ProjectIO.source(root,owner,"project.godot")
        val dir=File(root,owner)
        val tmp=File.createTempFile("pack", ".tmp",ctx.cacheDir)
        try {
            write(dir,tmp){ctx.assets.open(it)}
            Files.move(tmp.toPath(),File(ctx.cacheDir,LibrarySet.slot(owner)+".zip").toPath(),StandardCopyOption.ATOMIC_MOVE)
        } finally {tmp.delete()}
    }

    fun write(dir:File,tmp:File,asset:(String)->InputStream) {
        val libs=listOf("voxel.gdextension","base_bridge.gdextension")
        val config=File(dir,"project.godot")
        require(config.isFile && !Files.isSymbolicLink(config.toPath())){"Нет project.godot"}
        val text=config.readText()
        require(Regex("(?m)^\\s*(?:application/)?run/main_scene\\s*=\\s*\"[^\"]+\"").containsMatchIn(text)){
            "Задайте run/main_scene в project.godot"
        }
        ZipOutputStream(tmp.outputStream().buffered()).use { zip ->
            fun add(name:String,data:InputStream){
                data.use { zip.putNextEntry(ZipEntry(name)); it.copyTo(zip); zip.closeEntry() }
            }
            for(f in ProjectIO.visible(dir).filter { it.isFile }){
                val name=Archives.safe(f.relativeTo(dir).invariantSeparatorsPath)
                require(f.extension.lowercase() !in setOf("so","gdextension","jar","apk","dex","pck","aar") && name !in setOf("project.binary","base_metrics.gd")){
                    "Запрещённый файл в проекте: $name"
                }
                if(name!="project.godot") add(name,f.inputStream())
            }
            add("project.godot",(text+"\n[autoload]\nBaseRuntimeMetrics=\"res://base_metrics.gd\"\n").byteInputStream())
            for(name in libs+"base_metrics.gd") add(name,asset(name))
            add(".godot/extension_list.cfg",libs.joinToString("\n",postfix="\n"){"res://$it"}.byteInputStream())
        }
    }
}

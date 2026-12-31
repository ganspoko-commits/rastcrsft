package dev.rastcraft.base

import android.content.Context
import java.io.File
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

/** Snapshot trusted sources after folder sync. Never put host files or project plugins in a pack. */
internal object GamePack {
    fun build(ctx:Context,owner:String){
        val root=File(ctx.filesDir,"projects")
        ProjectIO.source(root,owner,"project.godot")
        val dir=File(root,owner)
        val tmp=File.createTempFile("pack", ".tmp",ctx.cacheDir)
        try {
            ZipOutputStream(tmp.outputStream().buffered()).use { zip ->
                fun add(name:String,data:java.io.InputStream){
                    data.use { zip.putNextEntry(ZipEntry(name)); it.copyTo(zip); zip.closeEntry() }
                }
                for(f in ProjectIO.visible(dir).filter { it.isFile }){
                    val name=Archives.safe(f.relativeTo(dir).invariantSeparatorsPath)
                    require(f.extension.lowercase() !in setOf("so","gdextension","jar","apk","dex","pck","aar") && name!="project.binary"){
                        "Запрещённый файл в проекте: $name"
                    }
                    add(name,f.inputStream())
                }
                val libs=listOf("voxel.gdextension","base_bridge.gdextension")
                for(name in libs) add(name,ctx.assets.open(name))
                add(".godot/extension_list.cfg",libs.joinToString("\n",postfix="\n"){"res://$it"}.byteInputStream())
            }
            Files.move(tmp.toPath(),File(ctx.cacheDir,LibrarySet.slot(owner)+".zip").toPath(),StandardCopyOption.ATOMIC_MOVE)
        } finally {tmp.delete()}
    }
}

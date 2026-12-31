package dev.rastcraft.base
import org.junit.Test
import org.junit.Assert.*
import java.io.File
import java.nio.file.Files
import java.util.zip.ZipFile

class GamePackTest {
    @Test fun noStarterGames(){
        val root=Files.createTempDirectory("blank").toFile()
        try {
            for (type in listOf("godot","py","web","js","init")){
                val entry=BlankProject.create(root,type,type)
                val dir=File(root,type)
                assertEquals(setOf("base.json",entry),dir.list()!!.toSet())
                if(type=="godot") assertEquals(RuntimeSpec.EMPTY,File(dir,entry).readText())
                else if(type!="web") assertEquals("",File(dir,entry).readText())
            }
        } finally {root.deleteRecursively()}
    }
    @Test fun emptyThenOwnScene(){
        val tmp=Files.createTempDirectory("game").toFile()
        try {
            val root=File(tmp,"project").apply { mkdir() }
            val pack=File(tmp,"game.zip")
            val config=File(root,"project.godot")
            config.writeText(RuntimeSpec.EMPTY)
            fun build()=GamePack.write(root,pack)
            assertThrows(IllegalArgumentException::class.java){build()}
            val custom=RuntimeSpec.EMPTY.replace("\"\"","\"res://own.tscn\"")
            config.writeText(custom)
            File(root,"own.tscn").writeText("[gd_scene format=3]")
            File(root,".history").writeText("private")
            build()
            assertEquals(custom,config.readText())
            ZipFile(pack).use {z->
                assertNotNull(z.getEntry("own.tscn"))
                assertNull(z.getEntry(".history"))
                assertNull(z.getEntry("lab/main.tscn"))
                assertNotNull(z.getEntry("project.godot"))
            }
            File(root,"override.so").writeText("")
            assertThrows(IllegalArgumentException::class.java){build()}
        } finally {tmp.deleteRecursively()}
    }
    @Test fun resolvesUidsAndRejectsBrokenReferences(){
        val tmp=Files.createTempDirectory("uids").toFile()
        try {
            val root=File(tmp,"project").apply { mkdir() }
            val pack=File(tmp,"game.zip")
            val config=File(root,"project.godot")
            val uid="uid://dyr7wqwtxkq62"
            config.writeText(RuntimeSpec.EMPTY.replace("\"\"","\"$uid\""))
            fun build()=GamePack.write(root,pack)
            assertThrows(IllegalArgumentException::class.java){build()}
            val world=File(root,"world.tscn")
            world.writeText("[gd_scene format=3 uid=\"$uid\"]")
            File(root,"world.gd").writeText("extends Node")
            File(root,"world.gd.uid").writeText("uid://b123")
            build()
            ZipFile(pack).use {zip->
                fun read(path:String)=zip.getInputStream(zip.getEntry(path)).bufferedReader().use {it.readText()}
                assertEquals(config.readText(),read("project.godot"))
                val ids=org.json.JSONObject(read("base_uids.json"))
                assertEquals("res://world.tscn",ids.getString(uid))
                assertEquals("res://world.gd",ids.getString("uid://b123"))
            }
            val meta=File(root,"wall.png.import")
            meta.writeText("[remap]\nuid=\"uid://c123\"\npath=\"res://.godot/imported/wall.ctex\"")
            File(root,"wall.png").writeText("raw")
            build()
            ZipFile(pack).use {zip->
                assertNull(zip.getEntry(meta.name))
                assertNotNull(zip.getEntry("wall.png"))
                val ids=zip.getInputStream(zip.getEntry("base_uids.json")).bufferedReader().use {org.json.JSONObject(it.readText())}
                assertEquals("res://wall.png",ids.getString("uid://c123"))
            }
            assertTrue(meta.exists())
            world.copyTo(File(root,"duplicate.tscn"))
            assertThrows(IllegalArgumentException::class.java){build()}
        } finally {tmp.deleteRecursively()}
    }
}

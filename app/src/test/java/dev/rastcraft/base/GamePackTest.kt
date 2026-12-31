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
                assertNotNull(z.getEntry("base_user.cfg"))
            }
            File(root,"override.so").writeText("")
            assertThrows(IllegalArgumentException::class.java){build()}
        } finally {tmp.deleteRecursively()}
    }
}

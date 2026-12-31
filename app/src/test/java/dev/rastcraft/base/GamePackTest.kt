package dev.rastcraft.base
import org.junit.Test
import org.junit.Assert.*
import java.io.File
import java.nio.file.Files
import java.util.zip.ZipFile

class GamePackTest {
    @Test fun emptyThenOwnScene(){
        val tmp=Files.createTempDirectory("game").toFile()
        try {
            val root=File(tmp,"project").apply { mkdir() }
            val pack=File(tmp,"game.zip")
            val config=File(root,"project.godot")
            config.writeText(RuntimeSpec.EMPTY)
            fun build()=GamePack.write(root,pack){ it.byteInputStream() }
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
                assertNotNull(z.getEntry(".godot/extension_list.cfg"))
            }
            File(root,"override.so").writeText("")
            assertThrows(IllegalArgumentException::class.java){build()}
        } finally {tmp.deleteRecursively()}
    }
}

package dev.rastcraft.base

import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

class ArchivesTest {
    @get:Rule val folder = TemporaryFolder()

    @Test fun roundTrip() {
        val root = folder.newFolder("test")
        File(root, "base.json").writeText("""{"entry":"src/main.rhai"}""")
        File(root, "src").mkdir()
        File(root, "src/main.rhai").writeText("print(42);")
        File(root, ".history").writeText("private")
        val bytes = ByteArrayOutputStream()
        Archives.export(root, bytes)
        val data = bytes.toByteArray()
        val entry = Archives.restore(folder.root, "copy", data.inputStream())
        assertEquals("print(42);", File(folder.root, "copy/$entry").readText())
        assertFalse(File(folder.root, "copy/.history").exists())
        assertThrows(IllegalArgumentException::class.java) {
            Archives.restore(folder.root, "copy", data.inputStream())
        }
    }

    @Test fun traversalAndHiddenFiles() {
        for (path in listOf("../escape", ".journal", "/root", "src/../../escape")) {
            val bytes = ByteArrayOutputStream()
            ZipOutputStream(bytes).use {
                it.putNextEntry(ZipEntry(path))
                it.write(1)
            }
            assertThrows(IllegalArgumentException::class.java) {
                Archives.restore(folder.root, "copy", bytes.toByteArray().inputStream())
            }
            assertTrue(folder.root.list()!!.isEmpty())
        }
    }
    @Test fun stageAndRejectUnsafeModule() {
        fun archive(entry: String) = ByteArrayOutputStream().apply {
            ZipOutputStream(this).use {
                it.putNextEntry(ZipEntry("manifest.json"))
                it.write("""{"entry":"$entry"}""".toByteArray())
                it.putNextEntry(ZipEntry("tools.wat"))
                it.write("(module)".toByteArray())
            }
        }.toByteArray().inputStream()
        assertThrows(IllegalArgumentException::class.java) {
            Archives.stageModule(folder.root, archive("../tools.wat"))
        }
        assertTrue(folder.root.list()!!.isEmpty())
        val stage = Archives.stageModule(folder.root, archive("tools.wat"))
        assertTrue(stage.name.startsWith(".stage-"))
        assertEquals("(module)", File(stage, "tools.wat").readText())
    }
}

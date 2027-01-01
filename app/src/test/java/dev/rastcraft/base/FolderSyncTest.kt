package dev.rastcraft.base

import java.io.File
import java.nio.file.Files
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class FolderSyncTest {
    @get:Rule val folder = TemporaryFolder()
    private val saved = mutableMapOf<String,String>()
    private val data = mutableMapOf("src/main" to "version1")
    private val reads = mutableListOf<String>()
    private val remote = object : FolderFiles {
        override fun paths() = data.keys.toSet()
        override fun read(path: String) = data[path]?.also { reads.add(path) }?.byteInputStream()
        override fun publish(path: String, source: File, previous: String?, expected: String) {
            assertEquals(previous, data[path]?.let { Snapshot.hash(it.byteInputStream(), Transfer {}) })
            data[path] = source.readText()
        }
    }
    private fun sync(job: Transfer = Transfer {}) = FolderSync(folder.root, remote, job)
    private val main get() = File(folder.root,"src/main")

    @Test fun roundTripAndRestart() {
        assertEquals(1, sync().sync(saved))
        assertEquals("version1",main.readText())
        main.writeText("version2")
        assertEquals(1,sync().sync(saved,"src/main",true))
        assertEquals("version2",data["src/main"])
        data["src/main"]="outside"
        data["models/mesh"]="mesh"
        File(folder.root,"src/extra").writeText("extra")
        assertEquals(3,sync().sync(saved))
        assertEquals("outside",main.readText())
        assertEquals("mesh",File(folder.root,"models/mesh").readText())
        assertEquals("extra",data["src/extra"])
        assertEquals(0,sync().sync(saved.toMutableMap()))
        reads.clear()
        sync().sync(saved,"src/main")
        assertEquals(listOf("src/main"), reads)
    }

    @Test fun conflictAndDeletion() {
        sync().sync(saved)
        val before = saved.toMap()
        main.writeText("inside")
        data["src/main"]="outside"
        assertThrows(IllegalStateException::class.java) { sync().sync(saved) }
        assertEquals(before,saved)
        assertEquals("outside",data["src/main"])
        assertEquals("inside",main.readText())
        data.remove("src/main")
        assertThrows(IllegalStateException::class.java) { sync().sync(saved) }
        assertFalse(data.containsKey("src/main"))
        assertTrue(main.exists())
    }

    @Test fun interruptedPull() {
        sync().sync(saved)
        data["src/main"]="a".repeat(200000)
        lateinit var job: Transfer
        job=Transfer { job.cancelled=true }
        assertThrows(IllegalStateException::class.java) { sync(job).sync(saved) }
        assertEquals("version1",main.readText())
        assertEquals(listOf("main"),main.parentFile!!.list()!!.toList())
        assertEquals(1,sync().sync(saved))
    }

    @Test fun refuseSymlinkAndTraversal() {
        Files.createSymbolicLink(File(folder.root,"src").toPath(),folder.root.toPath())
        assertThrows(IllegalArgumentException::class.java) { sync().sync(saved) }
        assertThrows(IllegalArgumentException::class.java) { sync().sync(saved,"../bad") }
    }

    @Test fun postSaveCannotPullOverLocalFile() {
        sync().sync(saved)
        data["src/main"]="outside"
        assertThrows(IllegalStateException::class.java) { sync().sync(saved,"src/main",true) }
        assertEquals("version1",main.readText())
    }

    private fun conflict(): Divergence {
        sync().sync(saved)
        main.writeText("local")
        data["src/main"]="android"
        return assertThrows(FolderConflicts::class.java) { sync().sync(saved) }.entries.single()
    }

    @Test fun resolveToAndroidAndKeepLocal() {
        val item=conflict()
        val backup=sync().resolve(saved,item,false)!!
        assertEquals("android",main.readText())
        assertEquals("local",File(folder.root,backup).readText())
        assertEquals(1,sync().sync(saved))
        assertEquals("local",data[backup])
        assertEquals(0,sync().sync(saved))
    }

    @Test fun resolveToLocalAndKeepAndroid() {
        val backup=sync().resolve(saved,conflict(),true)!!
        assertEquals("local",data["src/main"])
        assertEquals("android",File(folder.root,backup).readText())
    }

    @Test fun staleSelectionCannotOverwrite() {
        val item=conflict()
        data["src/main"]="newer"
        assertThrows(IllegalStateException::class.java) { sync().resolve(saved,item,true) }
        assertEquals("newer",data["src/main"])
        assertEquals("local",main.readText())
    }

    @Test fun restoreMissingAndReportOnlyPulledFiles() {
        val pulled=mutableListOf<String>()
        sync().sync(saved,pulled={pulled.add(it)})
        assertEquals(listOf("src/main"),pulled)
        assertTrue(main.delete())
        val missing=assertThrows(FolderConflicts::class.java){sync().sync(saved)}.entries.single()
        assertNull(sync().resolve(saved,missing,false))
        assertEquals("version1",main.readText())
        data.clear()
        val absent=assertThrows(FolderConflicts::class.java){sync().sync(saved)}.entries.single()
        assertNull(sync().resolve(saved,absent,true))
        assertEquals("version1",data["src/main"])
    }
}

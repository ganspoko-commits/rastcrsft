package dev.rastcraft.base

import java.io.ByteArrayOutputStream
import java.io.File
import java.nio.file.Files
import java.util.zip.ZipInputStream
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class TransferTest {
    @get:Rule val folder = TemporaryFolder()

    @Test fun streamAndCancel() {
        val bytes = ByteArray(240001) { it.toByte() }
        val destination = ByteArrayOutputStream()
        val progress = mutableListOf<Long>()
        Transfer { progress.add(it) }.copy(bytes.inputStream(), destination, bytes.size.toLong())
        assertArrayEquals(bytes, destination.toByteArray())
        assertTrue(progress.size > 1)
        assertEquals(240001L, progress.last())
        lateinit var job: Transfer
        job = Transfer { job.cancelled = true }
        assertThrows(IllegalStateException::class.java) {
            job.copy(bytes.inputStream(), ByteArrayOutputStream())
        }
        assertTrue(job.bytes in 1 until bytes.size.toLong())
        assertThrows(IllegalStateException::class.java) {
            Transfer {}.copy(bytes.inputStream(), ByteArrayOutputStream(), 250000)
        }
    }

    @Test fun hiddenAndLinks() {
        val root = folder.newFolder("site")
        val nested = File(root, "sub").apply { mkdir() }
        File(nested, "x.bin").writeText("data")
        File(root, ".history").writeText("private")
        File(root, ".git").mkdir()
        File(root, ".git/config").writeText("private")
        val outside = folder.newFile("outside")
        Files.createSymbolicLink(File(root, "link").toPath(), outside.toPath())
        Files.createSymbolicLink(File(root, "cycle").toPath(), root.toPath())
        assertEquals("data", ProjectIO.source(folder.root, "site", "sub/x.bin").readText())
        for (name in listOf(".history", ".git/config", "link", "../outside", "cycle/sub/x.bin")) {
            assertThrows(IllegalArgumentException::class.java) { ProjectIO.source(folder.root, "site", name) }
        }
        val zip = ByteArrayOutputStream()
        Archives.export(root, zip)
        ZipInputStream(zip.toByteArray().inputStream()).use {
            assertEquals("sub/x.bin", it.nextEntry.name)
            assertNull(it.nextEntry)
        }
    }

    @Test fun importIsStaged() {
        val base = folder.root
        assertThrows(IllegalStateException::class.java) {
            Archives.importFolder(base, "draft") {
                File(it, "index.html").writeText("partial")
                error("cancelled")
            }
        }
        assertTrue(base.list()!!.isEmpty())
        val entry = Archives.importFolder(base, "draft") {
            File(it, "index.html").writeText("complete")
        }
        assertEquals("index.html", entry)
        assertThrows(IllegalArgumentException::class.java) {
            Archives.importFolder(base, "draft") { fail() }
        }
        assertEquals("complete", File(base, "draft/index.html").readText())
    }

    @Test fun onlyHttpsWithoutCredentials() {
        for (link in listOf("file:///data", "http://example.org/", "https://a:b@example.org/file",
            "content://downloads/id", "https:///bad", "https://example.org:90000")) {
            assertThrows(IllegalArgumentException::class.java) { ProjectIO.https(link) }
        }
        assertEquals("example.org", ProjectIO.https("https://example.org/test.zip?x=1").host)
    }
}

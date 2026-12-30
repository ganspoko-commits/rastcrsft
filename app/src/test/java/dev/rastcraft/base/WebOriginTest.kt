package dev.rastcraft.base

import org.junit.Assert.*
import org.junit.Test
import org.junit.Rule
import org.junit.rules.TemporaryFolder
import java.io.File
import java.io.ByteArrayOutputStream
import java.util.zip.ZipOutputStream
import java.util.zip.ZipEntry

class WebOriginTest {
    @get:Rule val folder = TemporaryFolder()

    @Test fun localResources() {
        val origin = WebOrigin()
        val name = "src/файл #1 + 20%.js"
        assertEquals(name, origin.path(origin.url(name) + "?v=1#test"))
        assertEquals("index.html", origin.path(origin.url("")))
        assertEquals("src/index.html", origin.path(origin.url("src/")))
        assertEquals("text/javascript", origin.mime("app.mjs"))
        assertEquals("application/wasm", origin.mime("core.wasm"))
        assertTrue(origin.headers.getValue("Content-Security-Policy").contains("worker-src 'none'"))
    }

    @Test fun rejectOtherOriginsAndPaths() {
        val origin = WebOrigin()
        val root = origin.url("")
        for (path in listOf("../a", "%2e%2e/a", "a/%2Ftest", "a%5Cb", ".git/config",
                "a%00b", "a//b", "%2ehistory", "a%3Ab", "%zz")) {
            assertNull(path, origin.path(root + path))
        }
        for (url in listOf("https://example.com", "content://example/a", "file:///etc/hosts",
                WebOrigin().url("index.html"), root.replace("https:", "http:"),
                root.replace("https://", "https://user@"), root.dropLast(1) + ":444/")) {
            assertNull(url, origin.path(url))
        }
    }

    @Test fun ranges() {
        assertEquals(2L..6L, byteRange("bytes=2-6", 10))
        assertEquals(8L..9L, byteRange("bytes=8-", 10))
        assertEquals(8L..9L, byteRange("bytes=-2", 10))
        assertEquals(0L..9L, byteRange("bytes=0-100", 10))
        assertEquals(5000000000L..5000000001L, byteRange("bytes=5000000000-", 5000000002L))
        for (invalid in listOf("bytes=10-", "bytes=2-1", "bytes=-0", "bytes=-", "bytes=+1-3"))
            assertNull(byteRange(invalid, 10))
        assertNull(byteRange("bytes=0-", 0))
        Slice("abcdefgh".byteInputStream(), 5).use {
            assertEquals(97, it.read())
            assertEquals(1L, it.skip(1))
            assertEquals("cde", String(it.readBytes()))
            assertEquals(-1, it.read())
        }
    }

    @Test fun importPlainSite() {
        val zip = ByteArrayOutputStream()
        ZipOutputStream(zip).use {
            it.putNextEntry(ZipEntry("index.html"))
            it.write("<p>Hello</p>".toByteArray())
        }
        assertEquals("index.html", Archives.restore(folder.root, "site", zip.toByteArray().inputStream()))
        val json = org.json.JSONObject(File(folder.root, "site/base.json").readText())
        assertEquals("web", json.getString("runtime"))
    }
}

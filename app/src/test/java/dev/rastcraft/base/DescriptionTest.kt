package dev.rastcraft.base

import org.json.JSONObject
import org.junit.Test
import org.junit.Assert.*
import java.io.ByteArrayOutputStream
import java.nio.file.Files
import java.util.zip.*

class DescriptionTest {
    private fun kit(game:Boolean, version:String="x"):Map<String,String> {
        val template = ByteArrayOutputStream()
        ZipOutputStream(template).use { zip ->
            for (file in listOf("reference.md","limits.json","libraries.json","schemas.json","examples/main.py","examples/main.gd")) {
                zip.putNextEntry(ZipEntry(file))
                zip.write((if(file=="libraries.json") """{"version":"x","core":{},"game":{"godot":"4"}}""" else "{}").toByteArray())
                zip.closeEntry()
            }
        }
        val out = ByteArrayOutputStream()
        Description.write(template.toByteArray().inputStream(),out,
            JSONObject().put("version",version).put("godotBundled",game),JSONObject(),42L,Transfer {})
        val result = mutableMapOf<String,String>()
        ZipInputStream(out.toByteArray().inputStream()).use { zip ->
            while(true) {
                val name = zip.nextEntry?.name ?: break
                result[name] = zip.readBytes().decodeToString()
            }
        }
        return result
    }
    @Test fun variants() {
        for (game in listOf(false,true)) {
            val files = kit(game)
            assertTrue(files.keys.containsAll(listOf("BASE-API.md","modules.json","capabilities.json","limits.json","schemas.json","examples/main.py")))
            assertEquals(game,"examples/main.gd" in files)
            assertEquals(game,JSONObject(files.getValue("modules.json")).has("game"))
            assertEquals(42,JSONObject(files.getValue("limits.json")).getInt("assetBudgetBytes"))
        }
    }
    @Test(expected=IllegalStateException::class) fun mismatch() { kit(true,"old") }
    @Test fun metadata() {
        val registry = JSONObject("""{"a":{"enabled":true,"active":{"manifest":{"apiVersion":1,"version":"1.0","entry":"secret","commands":{"add":"secret"}}}}}""")
        val commands = Description.commands(registry).toString()
        assertTrue("add" in commands && "secret" !in commands)
        val root = Files.createTempDirectory("pip").toFile()
        try {
            val pkg = root.resolve("wheel-1.0.dist-info").apply { mkdir() }
            Files.createSymbolicLink(root.resolve("alias-2.dist-info").toPath(),pkg.toPath())
            assertEquals(1,Description.packages(root).length())
        } finally { root.deleteRecursively() }
    }
}

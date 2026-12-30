package dev.rastcraft.base
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test

class RuntimeSpecTest {
    private fun manifest()=JSONObject("""{"schema":2,"id":"nw_volume_lab","runtime":"godot","entry":"res://lab/main.tscn","requires":["godot4","voxel_sdf"],"config":"world.json","saveFormat":1}""")
    @Test fun allowlist(){
        assertEquals("world.json",RuntimeSpec.entry(manifest()))
        for ((key,value) in mapOf("entry" to "res://hack.gd","config" to "../data","id" to "unknown"))
            assertThrows(IllegalArgumentException::class.java){RuntimeSpec.entry(manifest().put(key,value))}
        assertEquals("index.html",RuntimeSpec.entry(JSONObject("""{"entry":"index.html","runtime":"web"}""")))
    }
    @Test fun config(){
        val good=RuntimeSpec.config("""{"seed":71,"cameraDistance":14,"brushRadius":1.5}""")
        for (pair in listOf("seed" to 0.1,"cameraDistance" to 0,"brushRadius" to 20,"path" to "res://")) {
            assertThrows(IllegalArgumentException::class.java){RuntimeSpec.config(JSONObject(good.toString()).put(pair.first,pair.second).toString())}
        }
    }
    @Test fun routes(){
        val m=JSONObject("""{"id":"terrain","version":"1.0.0","sha256":"abc"}""")
        val lock=LibrarySet.lock(listOf(m))
        assertEquals(setOf("__modules/terrain/1.0.0/index.js"),LibrarySet.routes(lock,listOf(m)))
        assertThrows(IllegalArgumentException::class.java){LibrarySet.routes(lock.replace("abc","xyz"),listOf(m))}
        assertNotEquals(LibrarySet.slot("A"),LibrarySet.slot("B"))
    }
}

package dev.rastcraft.base

import org.junit.Assert.*
import org.junit.Test

class SnapshotTest {
    @Test fun threeWay() {
        assertEquals(Snapshot.Action.SAME, Snapshot.plan("a","a","a"))
        assertEquals(Snapshot.Action.WRITE, Snapshot.plan("a","b","a"))
        assertEquals(Snapshot.Action.ADOPT, Snapshot.plan("a","b","b"))
        for (remote in listOf("c", null)) {
            assertEquals(Snapshot.Action.CONFLICT, Snapshot.plan("a","b",remote))
            assertEquals(Snapshot.Action.CONFLICT, Snapshot.plan("a","a",remote))
        }
    }

    @Test fun digest() {
        assertEquals("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            Snapshot.hash("abc".byteInputStream(), Transfer {}))
    }

    @Test fun recover() {
        for (failure in listOf("rename","verify","none")) {
            val files = mutableMapOf("main" to "a", "stage" to "b")
            val result = runCatching {
                Snapshot.replace("main","stage","main","backup", { src, dst ->
                    check(src != "stage" || failure != "rename")
                    files[dst] = files.remove(src)!!
                    dst
                }, { check(failure != "verify" && files[it] == "b") }, { files.remove(it) != null })
            }
            assertEquals(failure == "none", result.isSuccess)
            assertEquals(if (failure == "rename") "a" else "b", files["main"])
            assertEquals(if (failure == "verify") "a" else null, files["backup"])
        }
    }
}

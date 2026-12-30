package dev.rastcraft.base

import org.junit.Assert.*
import org.junit.Test

class WorkspaceTest {
    @Test fun tabsAndCursor() {
        val tabs = Workspace(null)
        tabs.open("src/пример.py")
        tabs.open("other/пример.py")
        tabs.remember("src/пример.py", Caret(23, 8))
        val restored = Workspace(tabs.encode())
        assertEquals(Caret(23, 8), restored.open("src/пример.py"))
        assertEquals(Caret(), restored.open("other/пример.py"))
        assertEquals(tabs.files, restored.files)
        assertEquals("src/пример.py", restored.neighbour("other/пример.py", 1))
        assertEquals("other/пример.py", restored.neighbour("src/пример.py", -1))
        restored.close("other/пример.py")
        assertNull(restored.neighbour("src/пример.py", 1))
        assertEquals(listOf("src/пример.py"), Workspace(restored.encode()).files)
    }

    @Test fun corruptedPreferences() {
        assertTrue(Workspace("broken").files.isEmpty())
        assertEquals(Caret(), Workspace("""[null,["file",-2,-3]]""").open("file"))
    }

    @Test fun saveChainAndFailure() {
        val revision = Revision("")
        revision.save("") { fail() }
        val emptyHash = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        val abcHash = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        assertThrows(IllegalStateException::class.java) {
            revision.save("draft") { error("disk changed") }
        }
        revision.save("abc") { assertEquals("$emptyHash\nabc", it) }
        revision.save("abc") { fail() }
        revision.save("🪐\r\n") { assertEquals("$abcHash\n🪐\r\n", it) }
    }
}

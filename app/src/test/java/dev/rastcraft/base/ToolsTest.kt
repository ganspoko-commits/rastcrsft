package dev.rastcraft.base

import org.junit.Assert.*
import org.junit.Test

class ToolsTest {
    @Test fun noArgumentsInHistory() {
        val history = CommandHistory("history\nhelp\nopen private/file")
        for (text in listOf("git push https://user:token@example.org","git commit message",
            "module play test credentials","open a","run\nsecret","project name")) {
            assertFalse(history.record(text))
        }
        assertTrue(history.record("git status"))
        history.record("run")
        history.record("git status")
        assertEquals(listOf("git status","run","help"),CommandHistory(history.encode()).entries)
        history.clear()
        assertTrue(history.entries.isEmpty())
    }

    @Test fun completions() {
        val local = Suggestions.identifiers("let шарик = 5; let geometry = 42;")
        assertEquals("файл", Suggestions.matches("rhai","ша","ша",local)["шарик"])
        assertEquals("BASE", Suggestions.matches("py","base.re","re",local)["read_text"])
        assertEquals("BASE", Suggestions.matches("js","base.","",local)["readText"])
        assertFalse("readText" in Suggestions.matches("py","base.","",local))
        assertTrue("gravity" in Suggestions.matches("rhai","gr","gr",local))
        assertFalse(Suggestions.supported("bin"))
    }
}

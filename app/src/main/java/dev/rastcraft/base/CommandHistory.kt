package dev.rastcraft.base

// Only fixed command strings may be persisted. Never store arbitrary arguments.
internal class CommandHistory(raw: String?) {
    companion object {
        val safe = listOf("help","projects","ls","check","lines","run","current","save",
            "scene","design","stop","runtime","asset stats","module list","git status",
            "git log","git diff","git diff --cached","git branch","git help")
        val commands = safe + listOf("history","godot","pip install ","pip list","project ","open ","new ","web ","js ","py ",
            "visual ","preview","apply","undo","module info ","module install ","module play ",
            "asset read ","asset load ","asset sha256 ","wasm ","git add ","git commit ",
            "git switch ","git merge ","git init","git clone ","git fetch","git pull","git push")
    }
    private val recent = raw.orEmpty().lines().filter { it in safe }.distinct().toMutableList()
    val entries get() = recent.toList()
    fun record(command: String): Boolean {
        val value = command.trim()
        if (value !in safe) return false
        recent.remove(value)
        recent.add(0, value)
        return true
    }
    fun clear() = recent.clear()
    fun encode() = recent.joinToString("\n")
}

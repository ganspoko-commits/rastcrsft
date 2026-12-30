package dev.rastcraft.base

import android.os.Process
import org.godotengine.godot.Godot
import org.godotengine.godot.GodotActivity

/** Only the editor can start this activity. No user-supplied command line or resource path. */
class GameActivity : GodotActivity() {
    override fun getCommandLine(): MutableList<String> {
        val key = requireNotNull(intent.getStringExtra("slot"))
        require(key.matches(Regex("[0-9a-f]{64}")))
        val cfg = RuntimeSpec.config(requireNotNull(intent.getStringExtra("world")))
        return mutableListOf("--rendering-method", "gl_compatibility", "--", key,
            cfg.getInt("seed").toString(), cfg.getDouble("cameraDistance").toString(),
            cfg.getDouble("brushRadius").toString())
    }
    override fun onGodotForceQuit(instance: Godot) {
        runOnUiThread { setResult(RESULT_OK); finish() }
    }
    override fun onDestroy() {
        super.onDestroy()
        if (isFinishing && android.app.Application.getProcessName() == "$packageName:game")
            Process.killProcess(Process.myPid())
    }
}

package dev.rastcraft.base

import android.os.Process
import org.godotengine.godot.Godot
import org.godotengine.godot.GodotActivity

/** Only the editor can start this activity. No user-supplied command line or resource path. */
class GameActivity : GodotActivity() {
    override fun getCommandLine(): MutableList<String> {
        val key = requireNotNull(intent.getStringExtra("slot"))
        require(key.matches(Regex("[0-9a-f]{64}")))
        val log=java.io.File(filesDir,"$key.log").absolutePath
        val mode=intent.getStringExtra("world")
        if(mode=="gles" || mode=="vulkan"){
            val args=mutableListOf("--main-pack",java.io.File(cacheDir,"$key.zip").absolutePath,
                "--log-file",log,"--rendering-method",if(mode=="gles") "gl_compatibility" else "mobile",
                "--rendering-driver",if(mode=="gles") "opengl3" else "vulkan")
            args.addAll(listOf("--",key,"71","14","1.5"))
            return args
        }
        val cfg = RuntimeSpec.config(requireNotNull(intent.getStringExtra("world")))
        return mutableListOf("--log-file",log,"--rendering-method", "gl_compatibility", "--", key,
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

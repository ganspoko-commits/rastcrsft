package dev.rastcraft.base

import android.os.Process
import org.godotengine.godot.Godot
import org.godotengine.godot.GodotActivity
import java.io.File
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

class GameActivity : GodotActivity() {
    private val samples=Executors.newSingleThreadScheduledExecutor()
    private val key by lazy { requireNotNull(intent.getStringExtra("slot")).also{
        require(it.matches(Regex("[0-9a-f]{64}")))
    } }
    private var fallback=false
    override fun getCommandLine(): MutableList<String> {
        val mode=requireNotNull(intent.getStringExtra("world"))
        val vk=mode=="vulkan" || fallback
        val args=mutableListOf(
            "--log-file",File(filesDir,"$key.log").absolutePath,
            "--rendering-method",if(vk) "mobile" else "gl_compatibility",
            "--rendering-driver",if(vk) "vulkan" else "opengl3","--",key)
        if(mode!="gles" && mode!="vulkan"){
            val cfg=RuntimeSpec.config(mode)
            args.addAll(listOf(cfg.getInt("seed").toString(),cfg.getDouble("cameraDistance").toString(),
                cfg.getDouble("brushRadius").toString()))
        }
        return args
    }
    override fun onCreate(state:android.os.Bundle?){
        val stats=File(filesDir,"$key.stats")
        stats.writeText("BASE :game CPU 100% = one logical core\n")
        if(intent.getStringExtra("world")!="vulkan"){
            val driver=GraphicsProbe.driver()
            stats.appendText("GLES renderer=$driver\n")
            fallback=driver.contains("SwiftShader",ignoreCase=true) &&
                !driver.contains("ANGLE",ignoreCase=true) &&
                packageManager.hasSystemFeature("android.hardware.vulkan.version")
            android.util.Log.i("BASE_GPU","driver=$driver fallback=$fallback")
            if(fallback){
                stats.appendText("SwiftShader GLES -> Vulkan\n")
                android.widget.Toast.makeText(this,"SwiftShader • выбран Vulkan",android.widget.Toast.LENGTH_LONG).show()
            }
        }
        var cpu=Process.getElapsedCpuTime()
        var wall=android.os.SystemClock.elapsedRealtime()
        samples.scheduleWithFixedDelay({
            val now=android.os.SystemClock.elapsedRealtime()
            val active=Process.getElapsedCpuTime()
            val percent=100.0*(active-cpu)/(now-wall).coerceAtLeast(1)
            val pss=android.os.Debug.getPss()
            runCatching { stats.appendText("time_ms=${System.currentTimeMillis()} cpu_pct=%.1f pss_KiB=%d\n".format(java.util.Locale.US,percent,pss)) }
            wall=now
            cpu=active
        },1,2,TimeUnit.SECONDS)
        super.onCreate(state)
    }
    override fun onGodotForceQuit(instance: Godot) {
        runOnUiThread { setResult(RESULT_OK); finish() }
    }
    override fun onDestroy() {
        samples.shutdownNow()
        super.onDestroy()
        if (isFinishing && android.app.Application.getProcessName() == "$packageName:game")
            Process.killProcess(Process.myPid())
    }
}

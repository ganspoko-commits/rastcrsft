package dev.rastcraft.base

import android.app.Activity
import android.app.AlertDialog
import android.widget.EditText
import com.chaquo.python.Python
import com.chaquo.python.android.AndroidPlatform
import org.json.JSONObject
import java.util.concurrent.CompletableFuture

/** Called on the serial project worker. Only dialogs run on the UI thread. */
class PythonBridge(private val activity: Activity, private val api: (String) -> String) {
    @Volatile private var stopped = false
    private var dialog: AlertDialog? = null

    fun cancelled() = stopped
    fun sampleField(path: String, values: FloatArray, gain: Float) = sampleField(path, values, gain, false)
    external fun sampleField(path: String, values: FloatArray, gain: Float, persistent: Boolean): FloatArray
    fun invokeNative(data: String): String {
        check(!stopped) { "Остановлено" }
        return api(data)
    }

    fun stop() {
        stopped = true
        dialog?.dismiss()
    }

    private fun prompt(text: String, confirm: Boolean): String? {
        val result = CompletableFuture<String?>()
        activity.runOnUiThread {
            if (stopped || activity.isFinishing || activity.isDestroyed) {
                result.complete(null)
                return@runOnUiThread
            }
            val field = if (confirm) null else EditText(activity).apply { setSingleLine() }
            val builder = AlertDialog.Builder(activity)
                .setTitle(if (confirm) "Запуск Python" else "Python • ввод")
                .setMessage(text)
                .setPositiveButton(if (confirm) "Запустить" else "Ввести") { _, _ ->
                    result.complete(field?.text?.toString() ?: "yes")
                }
                .setNegativeButton("Отмена", null)
                .setOnDismissListener { result.complete(null) }
            if (field != null) builder.setView(field)
            dialog = builder.show()
        }
        return result.get()
    }

    fun readLine(message: String): String? = prompt(message, false)

    private fun packages(owner:String)=java.io.File(activity.filesDir,"pip/"+LibrarySet.slot(owner)).absolutePath

    fun pip(owner:String, command:String):String{
        if(command.trim()!="list") check(prompt("pip $command\nПакеты с PyPI будут доступны проекту $owner. Запускайте только доверенный код.",true)!=null)
        val wheel=java.io.File(activity.filesDir,"pip-25.1.1.whl")
        if(!wheel.exists()){
            val tmp=java.io.File.createTempFile("pip",".tmp",activity.filesDir)
            activity.assets.open("pip.whl").use { input->tmp.outputStream().use { input.copyTo(it) } }
            check(tmp.renameTo(wheel))
        }
        if(!Python.isStarted()) Python.start(AndroidPlatform(activity.applicationContext))
        return Python.getInstance().getModule("base_pip").callAttr("run",wheel.absolutePath,packages(owner),command).toString()
    }

    fun execute(payload: String,owner:String): String {
        val entry = JSONObject(payload).getString("entry")
        check(prompt("$entry\nКод получает права BASE, доступ к интернету, проектам и разрешённым документам Android. Запускайте только доверенные файлы.", true) != null) {
            "Запуск отменён"
        }
        if (!Python.isStarted()) Python.start(AndroidPlatform(activity.applicationContext))
        check(!stopped) { "Остановлено" }
        val module = Python.getInstance().getModule("base_runner")
        val response = JSONObject(module.callAttr("execute", payload, this,packages(owner)).toString())
        check(!stopped) { "Остановлено" }
        if (response.has("error")) error(response.getString("error"))
        return response.getString("ok")
    }
}

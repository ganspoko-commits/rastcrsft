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

    fun execute(payload: String): String {
        val entry = JSONObject(payload).getString("entry")
        check(prompt("$entry\nКод получает права BASE, доступ к интернету, проектам и разрешённым документам Android. Запускайте только доверенные файлы.", true) != null) {
            "Запуск отменён"
        }
        if (!Python.isStarted()) Python.start(AndroidPlatform(activity.applicationContext))
        check(!stopped) { "Остановлено" }
        val module = Python.getInstance().getModule("base_runner")
        val response = JSONObject(module.callAttr("execute", payload, this).toString())
        check(!stopped) { "Остановлено" }
        if (response.has("error")) error(response.getString("error"))
        return response.getString("ok")
    }
}

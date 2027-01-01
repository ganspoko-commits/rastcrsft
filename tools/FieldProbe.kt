package dev.rastcraft.base

import android.app.Activity
import com.chaquo.python.Python
import com.chaquo.python.android.AndroidPlatform
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

// Only compiled into the isolated emulator fixture. All scripts come from CI assets.
internal fun Activity.checkFields() {
    val home = File(cacheDir, "sample-projects")
    val project = File(home, "sample").apply { mkdirs() }
    for (name in listOf("main.js","main.py","main.rhai","field.wasm","counter.wasm")) {
        assets.open("sample/$name").use { input ->
            File(project, name).outputStream().use { input.copyTo(it) }
        }
    }
    File(project, "base.json").writeText("""{"schema":1,"runtime":"python","entry":"main.py"}""")
    val activity = MainActivity()
    val request = MainActivity::class.java.getDeclaredMethod("request",String::class.java).apply { isAccessible=true }
    fun call(op:String, file:String, payload:String=""):JSONObject {
        val raw = JSONArray(listOf(home.path,"sample",op,file,payload)).toString()
        val response = JSONObject(request.invoke(activity,raw) as String)
        check(!response.has("error")) { response.toString() }
        return response
    }
    val output = java.io.ByteArrayOutputStream()
    Description.export(this,"sample",false,Transfer {},output) { call("terminal","",it).getString("ok") }
    val kit = mutableMapOf<String,String>()
    java.util.zip.ZipInputStream(output.toByteArray().inputStream()).use { input ->
        while (true) {
            val item = input.nextEntry ?: break
            kit[item.name] = input.readBytes().decodeToString()
        }
    }
    check(JSONObject(kit.getValue("capabilities.json")).getBoolean("godotBundled"))
    check(JSONObject(kit.getValue("limits.json")).getLong("assetBudgetBytes") >= 0)
    JSONObject(kit.getValue("modules.json")).getJSONArray("commands")
    check(kit.keys.containsAll(listOf("examples/main.gd","schemas.json","BASE-API.md")))
    android.util.Log.i("BASE_FIELDS","DESCRIPTION PASS")
    for (file in listOf("main.js","main.rhai")) {
        val result=call("current",file).getString("ok")
        check("SAMPLE PASS" in result && "SESSION PASS" in result) { result }
        android.util.Log.i("BASE_FIELDS",result)
    }
    if (!Python.isStarted()) Python.start(AndroidPlatform(applicationContext))
    val api=PythonBridge(this) { call("python.api","main.py",it).getString("ok") }
    val session=call("current","main.py").getString("python")
    try {
        val runner=Python.getInstance().getModule("base_runner")
        val response=JSONObject(runner.callAttr("execute",session,api).toString())
        check(response.optString("ok").contains("SAMPLE PASS Python") && response.optString("ok").contains("SESSION PASS Python")) { response.toString() }
        android.util.Log.i("BASE_FIELDS",response.getString("ok"))
    } finally { call("python.end","main.py","discard") }
}

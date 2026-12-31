package dev.rastcraft.base
import org.json.JSONObject
import java.io.File

internal object BlankProject {
    fun create(root:File, owner:String, type:String):String {
        val (runtime,entry)=when(type){
            "py" -> "python" to "main.py"
            "web" -> "web" to "index.html"
            "js" -> "javascript" to "main.js"
            "godot" -> "godot" to "project.godot"
            "init" -> "rhai" to "main.rhai"
            else -> error("Неизвестный тип")
        }
        root.mkdirs()
        return Archives.importFolder(root,owner){dir->
            val manifest=JSONObject().put("schema",if(type=="godot")2 else 1)
                .put("name",owner).put("id",owner).put("runtime",runtime).put("entry",entry)
                .put("dependencies",JSONObject()).put("modules",org.json.JSONArray()).put("permissions",org.json.JSONArray())
            if(type=="godot")manifest.put("renderer","gles")
            File(dir,"base.json").writeText(manifest.toString(2))
            File(dir,entry).writeText(when(type){
                "godot" -> RuntimeSpec.EMPTY
                "web" -> "<!doctype html>\n<meta charset=\"utf-8\">\n"
                else -> ""
            })
        }
    }
}

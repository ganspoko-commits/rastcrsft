package dev.rastcraft.base

import android.content.Context
import org.json.JSONObject
import java.io.File
import java.security.MessageDigest

internal object LibrarySet {
    fun slot(project:String)=MessageDigest.getInstance("SHA-256")
        .digest(project.toByteArray()).joinToString("") { "%02x".format(it) }

    fun catalog(ctx:Context): List<JSONObject> {
        val items=ctx.assets.open("packages/catalog.json").bufferedReader().use { JSONObject(it.readText()) }.getJSONArray("modules")
        return (0 until items.length()).map { items.getJSONObject(it) }
    }
    fun lock(items:List<JSONObject>):String {
        val versions=JSONObject()
        for (m in items) versions.put(m.getString("id"),JSONObject()
            .put("version",m.getString("version")).put("sha256",m.getString("sha256")))
        return JSONObject().put("schema",1).put("runtime","web").put("modules",versions).toString(2)
    }
    fun routes(text:String, items:List<JSONObject>):Set<String>{
        val lock=JSONObject(text)
        require(lock.getInt("schema")==1 && lock.getString("runtime")=="web")
        val versions=lock.getJSONObject("modules")
        return versions.keys().asSequence().map { id ->
            val m=items.singleOrNull { it.getString("id")==id } ?: error("Нет библиотеки $id")
            val v=versions.getJSONObject(id)
            require(v.getString("version")==m.getString("version") && v.getString("sha256")==m.getString("sha256")) {
                "Несовместимая версия $id"
            }
            "__modules/$id/${m.getString("version")}/index.js"
        }.toSet()
    }
    fun read(ctx:Context, owner:String):Set<String>{
        val base=File(ctx.filesDir,"projects")
        val name="base.modules.lock.json"
        if (!File(File(base,owner),name).exists()) return emptySet()
        val f=ProjectIO.source(base,owner,name)
        require(f.length()<=65536)
        return routes(f.readText(),catalog(ctx))
    }
}

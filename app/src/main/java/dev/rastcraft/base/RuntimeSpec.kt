package dev.rastcraft.base

import org.json.JSONObject

internal object RuntimeSpec {
    const val EMPTY="config_version=5\n[application]\nrun/main_scene=\"\"\n"
    fun entry(m: JSONObject): String {
        if (m.optString("runtime") != "godot") return Archives.safe(m.getString("entry"))
        if(m.optString("entry")=="project.godot"){
            require(m.getInt("schema")==2 && m.optString("renderer","gles") in setOf("gles","vulkan"))
            return "project.godot"
        }
        require(m.getInt("schema")==2 && m.getString("id")=="nw_volume_lab" &&
            m.getString("entry")=="res://lab/main.tscn" && m.getString("config")=="world.json" &&
            m.getInt("saveFormat")==1) { "Неизвестный встроенный проект Godot" }
        val required=m.getJSONArray("requires")
        require((0 until required.length()).map { required.getString(it) }.toSet()==setOf("godot4","voxel_sdf")) {
            "Нужна другая сборка BASE"
        }
        return "world.json"
    }

    fun config(text: String): JSONObject {
        val cfg=JSONObject(text)
        require(cfg.keys().asSequence().toSet()==setOf("seed","cameraDistance","brushRadius"))
        fun number(key:String)=(cfg.get(key) as? Number)?.toDouble() ?: error("Нужно число: $key")
        val seed=number("seed")
        require(seed in 0.0..2147483647.0 && seed==seed.toInt().toDouble()) { "seed: целое 0…2147483647" }
        require(number("cameraDistance") in 5.0..32.0) { "cameraDistance: 5…32" }
        require(number("brushRadius") in 0.75..3.0) { "brushRadius: 0.75…3" }
        return cfg
    }
}

package dev.rastcraft.base
import android.app.Activity
import android.content.Intent
import android.os.Bundle
import java.io.File

class Probe:Activity(){
    override fun onCreate(state:Bundle?){
        super.onCreate(state)
        if(state!=null)return
        if(!intent.getBooleanExtra("again",false)) checkSync()
        if(!intent.getBooleanExtra("again",false) && intent.getBooleanExtra("vk",false)) checkFields()
        val owner="probe"
        val dir=File(filesDir,"projects/$owner")
        dir.mkdirs()
        if(intent.getBooleanExtra("again",false)){
            check(File(dir,"main.tscn").isFile)
            File(dir,"project.godot").writeText("config_version=5\n[application]\nrun/main_scene=\"uid://dyr7wqwtxkq62\"\n")
            File(dir,"second.tscn").writeText("""
                [gd_scene load_steps=4 format=3 uid="uid://dyr7wqwtxkq62"]
                [ext_resource type="Script" path="res://relaunch.gd" id="1"]
                [ext_resource type="Texture2D" path="res://tile.png" id="2"]
                [ext_resource type="PackedScene" path="res://model.glb" id="3"]
                [node name="Second" type="Node"]
                script = ExtResource("1")
                [node name="Icon" type="Sprite2D" parent="."]
                texture = ExtResource("2")
                [node name="Model" parent="." instance=ExtResource("3")]
            """.trimIndent())
            assets.open("relaunch.gd").use { input->File(dir,"relaunch.gd").outputStream().use { input.copyTo(it) } }
        } else for(name in assets.list("probe").orEmpty()){
            assets.open("probe/$name").use { input->File(dir,name).outputStream().use { input.copyTo(it) } }
        }
        GamePack.build(this,owner)
        startActivity(Intent(this,GameActivity::class.java).putExtra("world",if(intent.getBooleanExtra("vk",false)) "vulkan" else "gles")
            .putExtra("slot",LibrarySet.slot(owner)))
        finish()
    }
}

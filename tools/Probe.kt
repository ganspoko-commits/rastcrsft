package dev.rastcraft.base
import android.app.Activity
import android.content.Intent
import android.os.Bundle
import java.io.File

class Probe:Activity(){
    override fun onCreate(state:Bundle?){
        super.onCreate(state)
        if(state!=null)return
        val owner="probe"
        val dir=File(filesDir,"projects/$owner")
        dir.mkdirs()
        for(name in assets.list("probe").orEmpty()){
            assets.open("probe/$name").use { input->File(dir,name).outputStream().use { input.copyTo(it) } }
        }
        GamePack.build(this,owner)
        startActivity(Intent(this,GameActivity::class.java).putExtra("world",if(intent.getBooleanExtra("vk",false)) "vulkan" else "gles")
            .putExtra("slot",LibrarySet.slot(owner)))
        finish()
    }
}

package dev.rastcraft.base

import java.io.DataInputStream
import java.io.File
import java.io.InputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.security.MessageDigest
import kotlin.math.abs

/** Fixed-layout BVL1 data, never a project, Godot resource or deserialized object. */
internal class WorldSave(private val root:File, private val slot:String, private val seed:Int) {
    companion object { const val SIZE = 40 + 131*67*131*2 + 32 }
    private fun file(i:Int)=File(root,"$slot-$seed-v1.$i")
    private fun header(bytes:ByteArray)=ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN)
    private fun hash(bytes:ByteArray)=MessageDigest.getInstance("SHA-256").apply {
        update(bytes,0,SIZE-32)
    }.digest()

    private fun read(input:InputStream):ByteArray {
        val bytes=ByteArray(SIZE)
        DataInputStream(input).use { it.readFully(bytes); require(it.read()<0) }
        val h=header(bytes)
        require(h.getInt(0)==0x314c5642 && h.getInt(4)==seed) { "Другой формат или seed" }
        require(h.getLong(8) in 1 until Long.MAX_VALUE)
        for (i in 16..24 step 4) require(abs(h.getFloat(i))<=32f)
        require(h.getFloat(28).isFinite())
        for (i in 32..36 step 4) require(h.getInt(i) in 0..131*67*131)
        require(hash(bytes).contentEquals(bytes.copyOfRange(SIZE-32,SIZE))) { "Снимок повреждён" }
        return bytes
    }
    private fun latest()=(0..1).mapNotNull { i ->
        val f=file(i)
        if(f.isFile && !Files.isSymbolicLink(f.toPath())) runCatching { read(f.inputStream()) }.getOrNull() else null
    }.maxByOrNull { header(it).getLong(8) }

    fun export()=latest() ?: error("Нет сохранения. Нажмите «Сохранить» в лаборатории.")
    fun restore(input:InputStream) {
        val data=read(input)
        val generation=(latest()?.let{header(it).getLong(8)} ?: 0L)+1L
        header(data).putLong(8,generation)
        hash(data).copyInto(data,SIZE-32)
        val tmp=Files.createTempFile(root.toPath(),".world-",null).toFile()
        try {
            tmp.outputStream().use { it.write(data); it.fd.sync() }
            Files.move(tmp.toPath(),file((generation%2).toInt()).toPath(),StandardCopyOption.ATOMIC_MOVE)
        } finally {tmp.delete()}
    }
}

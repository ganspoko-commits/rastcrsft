package dev.rastcraft.base
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.file.Files
import java.security.MessageDigest
import org.junit.Test
import org.junit.Assert.*

class WorldSaveTest {
    @Test fun restoreChecksSeedAndIntegrity() {
        val root=Files.createTempDirectory("world").toFile()
        try {
            val a=WorldSave(root,"a",71)
            val bytes=ByteArray(WorldSave.SIZE)
            ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN).putInt(0x314c5642).putInt(71).putLong(1)
            MessageDigest.getInstance("SHA-256").digest(bytes.copyOf(bytes.size-32)).copyInto(bytes,bytes.size-32)
            a.restore(bytes.inputStream())
            assertArrayEquals(bytes,a.export())
            assertTrue(runCatching { WorldSave(root,"b",72).restore(bytes.inputStream()) }.isFailure)
            bytes[100]=1
            assertTrue(runCatching { a.restore(bytes.inputStream()) }.isFailure)
            assertNotEquals(1,a.export()[100].toInt())
        } finally {root.deleteRecursively()}
    }
}

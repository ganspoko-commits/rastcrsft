package dev.rastcraft.base

import java.net.URI
import java.net.URLConnection
import java.util.UUID

/** Isolate project requests. Tests and anonymous previews get an ephemeral origin. */
internal class WebOrigin(key:String=UUID.randomUUID().toString(), workers:Boolean=false) {
    private val host = "p-${key.take(60)}.invalid"

    fun url(path: String): String = URI("https", host, "/$path", null).toASCIIString()

    fun path(url: String): String? {
        val uri = runCatching { URI(url) }.getOrNull() ?: return null
        if (uri.scheme != "https" || uri.rawAuthority != host) return null
        val raw = uri.rawPath ?: return null
        if (raw.contains("%2f", true) || raw.contains("%5c", true)) return null
        val decoded = uri.path.removePrefix("/")
        val name = if (raw.endsWith('/')) decoded + "index.html" else decoded
        if (name.split('/').any { part ->
            part.isBlank() || part.startsWith('.') || part.any { it < ' ' || it == ':' || it == '\\' }
        }) return null
        return name
    }

    fun mime(path: String): String = when (path.substringAfterLast('.', "").lowercase()) {
        "html", "htm" -> "text/html"
        "css" -> "text/css"
        "mjs", "js" -> "text/javascript"
        "json", "map" -> "application/json"
        "svg" -> "image/svg+xml"
        "wasm" -> "application/wasm"
        "woff", "woff2" -> "font/${path.substringAfterLast('.').lowercase()}"
        "webp" -> "image/webp"
        "glb" -> "model/gltf-binary"
        "gltf" -> "model/gltf+json"
        else -> URLConnection.guessContentTypeFromName(path) ?: "application/octet-stream"
    }

    val headers = mapOf(
        "Cache-Control" to "no-store",
        "X-Content-Type-Options" to "nosniff",
        "Referrer-Policy" to "no-referrer",
        "Content-Security-Policy" to ("default-src 'self'; script-src 'self' 'unsafe-inline' 'wasm-unsafe-eval'; " +
            "style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' blob:; " +
            "font-src 'self' data:; connect-src 'self'; worker-src ${if(workers) "'self'" else "'none'"}; frame-src 'none'; " +
            "object-src 'none'; base-uri 'self'; form-action 'none'")
    )
}

// Single HTTP byte range. Multiple ranges can be ignored and served as a full response.
internal fun byteRange(value: String, size: Long): LongRange? {
    if (size <= 0) return null
    val match = Regex("bytes=([0-9]*)-([0-9]*)").matchEntire(value.trim()) ?: return null
    val (left, right) = match.destructured
    if (left.isEmpty()) {
        val count = right.toLongOrNull() ?: return null
        return if (count > 0) (size - count).coerceAtLeast(0) until size else null
    }
    val start = left.toLongOrNull() ?: return null
    val end = if (right.isEmpty()) size - 1 else right.toLongOrNull() ?: return null
    return if (start <= end && start < size) start..minOf(end, size - 1) else null
}

internal class Slice(input: java.io.InputStream, private var left: Long) : java.io.FilterInputStream(input) {
    override fun read(): Int {
        if (left == 0L) return -1
        val byte = super.read()
        if (byte >= 0) left--
        return byte
    }

    override fun read(buffer: ByteArray, offset: Int, length: Int): Int {
        if (length == 0) return 0
        if (left == 0L) return -1
        val n = super.read(buffer, offset, minOf(length.toLong(), left).toInt())
        if (n > 0) left -= n
        return n
    }

    override fun available() = minOf(super.available().toLong(), left).toInt()
    override fun skip(count: Long) = super.skip(minOf(count, left)).also { left -= it }
}

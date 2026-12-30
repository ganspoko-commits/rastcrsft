package dev.rastcraft.base

import android.app.Activity
import android.app.Dialog
import android.graphics.Color
import android.os.ParcelFileDescriptor
import android.view.ViewGroup
import android.webkit.*
import android.widget.*

internal class WebPreview(
    private val activity: Activity,
    private val project: String,
    private val entry: String,
    private val modules: Set<String>,
    private val saveFile: (String) -> Unit,
    private val finished: (String) -> Unit
) : Dialog(activity, android.R.style.Theme_Material_NoActionBar) {
    private external fun openResource(base: String, project: String, path: String): Int
    private val root = activity.filesDir.absolutePath + "/projects"
    private val origin = WebOrigin(LibrarySet.slot(project), modules.isNotEmpty())
    private val page = WebView(activity)
    private val console = StringBuilder()
    private val status = TextView(activity)
    @Volatile private var closed = false
    private var crashed = false
    private var chooser: ValueCallback<Array<android.net.Uri>>? = null

    fun chosen(uri: android.net.Uri?) {
        val callback = chooser
        chooser = null
        callback?.onReceiveValue(if (uri?.scheme == "content") arrayOf(uri) else null)
    }

    private fun report(text: String) {
        if (closed || console.length >= 65536) return
        val line = text.take(2048)
        console.appendLine(line)
        status.text = line
    }

    private fun response(request: WebResourceRequest): WebResourceResponse {
        fun fail(code: Int, reason: String) = WebResourceResponse("text/plain", "UTF-8", code,
            reason, origin.headers, reason.byteInputStream())
        if (closed || request.method != "GET") return fail(403, "Forbidden")
        val path = origin.path(request.url.toString()) ?: return fail(403, "Forbidden")
        if (path.substringBefore('/')=="__modules") {
            if (path !in modules) return fail(403,"Forbidden")
            return try {
                val stream=activity.assets.open("packages/"+path.removePrefix("__modules/"))
                WebResourceResponse("text/javascript","UTF-8",200,"OK",origin.headers,stream)
            } catch (_:java.io.IOException) { fail(404,"Not Found") }
        }
        val fd = openResource(root, project, path)
        if (fd < 0) {
            activity.runOnUiThread { report("404 • $path") }
            return fail(404, "Not Found")
        }
        val stream = ParcelFileDescriptor.AutoCloseInputStream(ParcelFileDescriptor.adoptFd(fd))
        val type = origin.mime(path)
        val charset = if (type.startsWith("text/") || type == "application/json") "UTF-8" else null
        return try {
            val size = stream.channel.size()
            val headers = origin.headers + ("Accept-Ranges" to "bytes")
            val range = request.requestHeaders.entries.firstOrNull {
                it.key.equals("Range", true)
            }?.value
            if (range == null || ',' in range) {
                WebResourceResponse(type, charset, 200, "OK",
                    headers + ("Content-Length" to size.toString()), stream)
            } else {
                val span = byteRange(range, size)
                if (span == null) {
                    stream.close()
                    WebResourceResponse("text/plain", "UTF-8", 416, "Range Not Satisfiable",
                        headers + ("Content-Range" to "bytes */$size"), "".byteInputStream())
                } else {
                    val count = span.last - span.first + 1
                    stream.channel.position(span.first)
                    WebResourceResponse(type, charset, 206, "Partial Content",
                        headers + mapOf("Content-Length" to count.toString(),
                            "Content-Range" to "bytes ${span.first}-${span.last}/$size"), Slice(stream, count))
                }
            }
        } catch (_: java.io.IOException) {
            runCatching { stream.close() }
            fail(500, "Read Error")
        }
    }

    init {
        val layout = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.rgb(17, 26, 36))
        }
        val bar = LinearLayout(activity)
        status.apply {
            text = "$project / $entry"
            maxLines = 2
            setTextColor(Color.rgb(125, 225, 209))
        }
        bar.addView(status, LinearLayout.LayoutParams(0, -2, 1f))
        bar.addView(Button(activity).apply {
            text = "Заново"
            setOnClickListener { page.loadUrl(origin.url(entry)) }
        })
        bar.addView(Button(activity).apply { text = "Стоп"; setOnClickListener { dismiss() } })
        layout.addView(bar)
        layout.addView(page, LinearLayout.LayoutParams(-1, 0, 1f))
        setContentView(layout)
        page.settings.apply {
            allowFileAccess = false
            allowContentAccess = false
            blockNetworkLoads = true
            javaScriptCanOpenWindowsAutomatically = false
            setSupportMultipleWindows(false)
            setGeolocationEnabled(false)
            domStorageEnabled = false
            cacheMode = WebSettings.LOAD_NO_CACHE
            mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
            javaScriptEnabled = true
        }
        page.webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) =
                origin.path(request.url.toString()) == null
            override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest) = response(request)
            override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
                report("WebView • ${error.description}")
            }
            override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
                crashed = true
                report("Процесс WebView завершён")
                dismiss()
                return true
            }
        }
        page.webChromeClient = object : WebChromeClient() {
            override fun onShowFileChooser(view: WebView, callback: ValueCallback<Array<android.net.Uri>>,
                params: FileChooserParams): Boolean {
                if (closed || chooser != null || params.mode != FileChooserParams.MODE_OPEN) return false
                chooser = callback
                android.app.AlertDialog.Builder(activity)
                    .setMessage("Разрешить странице проекта $project прочитать один выбранный файл?")
                    .setNegativeButton("Отмена") { _, _ -> chosen(null) }
                    .setOnCancelListener { chosen(null) }
                    .setPositiveButton("Выбрать") { _, _ ->
                        runCatching {
                            activity.startActivityForResult(android.content.Intent(android.content.Intent.ACTION_OPEN_DOCUMENT)
                                .addCategory(android.content.Intent.CATEGORY_OPENABLE).setType("*/*"), 65)
                        }.onFailure { chosen(null) }
                    }.show()
                return true
            }
            override fun onConsoleMessage(msg: ConsoleMessage): Boolean {
                val file = origin.path(msg.sourceId().orEmpty()) ?: entry
                report("$file • ${msg.lineNumber()} • ${msg.message()}")
                return true
            }
        }
        page.setDownloadListener { url, _, _, _, _ ->
            val path = origin.path(url)
            if (path == null) report("Доступно сохранение только файлов проекта")
            else saveFile(path)
        }
        setOnDismissListener {
            chosen(null)
            closed = true
            if (!crashed) page.stopLoading()
            (page.parent as? ViewGroup)?.removeView(page)
            page.destroy()
            finished(console.toString().ifBlank { "Web • $entry • остановлено" })
        }
        setOnShowListener { page.loadUrl(origin.url(entry)) }
    }

    fun background() { if (!closed && !crashed) page.onPause() }
    fun foreground() { if (!closed && !crashed) page.onResume() }
}

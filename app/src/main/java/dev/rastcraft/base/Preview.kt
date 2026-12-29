package dev.rastcraft.base

import android.app.Activity
import android.app.Dialog
import android.graphics.SurfaceTexture
import android.os.Handler
import android.os.HandlerThread
import android.view.*
import android.widget.*

/** Only the rendering thread touches the native GPU context. */
internal class Preview(activity: Activity) : Dialog(activity, android.R.style.Theme_Material_NoActionBar),
    TextureView.SurfaceTextureListener, Choreographer.FrameCallback {
    private external fun render(surface: Surface?, width: Int, height: Int, dt: Double, span: Float, cx: Float, cy: Float): String?
    private val worker = HandlerThread("BASE Vulkan").apply { start() }
    private val handler = Handler(worker.looper)
    private val texture = TextureView(activity)
    private val status = TextView(activity).apply { text = "  Подключение Vulkan…" }
    private val clock = Choreographer.getInstance()
    private var running = false
    private var last = 0L
    private var steps = 0
    private var span = 24f
    private var centerX = 0f
    private var centerY = 0f
    private var dirty = true
    private var busy = false
    private var active = false
    private var epoch = 0
    private var pending: Surface? = null
    private var failed = false
    private var closed = false

    init {
        val root = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }
        val controls = LinearLayout(activity)
        fun button(label: String, click: (Button) -> Unit) {
            controls.addView(Button(activity).apply {
                text = label
                isAllCaps = false
                setOnClickListener { click(this) }
            })
        }
        button("К коду") { dismiss() }
        button("▶ Пуск") {
            running = !running
            last = 0L
            it.text = if (running) "Пауза" else "▶ Пуск"
        }
        button("Шаг") { if (!running) steps++ }
        button("+") { span = (span / 1.4f).coerceAtLeast(0.001f); dirty = true }
        button("−") { span = (span * 1.4f).coerceAtMost(1e8f); dirty = true }
        button("Центр") { centerX = 0f; centerY = 0f; span = 24f; dirty = true }
        val zoom = ScaleGestureDetector(activity, object : ScaleGestureDetector.SimpleOnScaleGestureListener() {
            override fun onScale(detector: ScaleGestureDetector): Boolean {
                val width = texture.width.coerceAtLeast(1)
                val before = span
                span = (span / detector.scaleFactor).coerceIn(0.001f, 1e8f)
                centerX += (detector.focusX - width / 2f) * (before - span) / width
                centerY -= (detector.focusY - texture.height / 2f) * (before - span) / width
                dirty = true
                return true
            }
        })
        var x = 0f
        var y = 0f
        var dragging = false
        texture.setOnTouchListener { view, event ->
            zoom.onTouchEvent(event)
            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> { x = event.x; y = event.y; dragging = true }
                MotionEvent.ACTION_POINTER_DOWN, MotionEvent.ACTION_CANCEL -> dragging = false
                MotionEvent.ACTION_MOVE -> if (dragging && event.pointerCount == 1) {
                    val units = span / view.width.coerceAtLeast(1)
                    centerX -= (event.x - x) * units
                    centerY += (event.y - y) * units
                    x = event.x
                    y = event.y
                    dirty = true
                }
                MotionEvent.ACTION_UP -> { dragging = false; view.performClick() }
            }
            true
        }
        root.addView(HorizontalScrollView(activity).apply { addView(controls) })
        root.addView(status)
        texture.surfaceTextureListener = this
        root.addView(texture, LinearLayout.LayoutParams(-1, 0, 1f))
        setContentView(root)
        setOnDismissListener {
            closed = true
            clock.removeFrameCallback(this)
            pending?.release()
            pending = null
            handler.post { render(null, 0, 0, 0.0, 1f, 0f, 0f); worker.quitSafely() }
        }
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        active = hasFocus
        last = 0L
        clock.removeFrameCallback(this)
        if (active && !closed) clock.postFrameCallback(this)
    }

    override fun doFrame(time: Long) {
        if (!active || closed) return
        clock.postFrameCallback(this)
        if (busy || failed || !texture.isAvailable || (!running && steps == 0 && !dirty)) return
        val w = texture.width
        val h = texture.height
        if (w <= 0 || h <= 0) return
        val dt = when {
            steps > 0 -> { steps--; -1.0 }
            !running || last == 0L -> 0.0
            else -> (time - last) / 1e9
        }
        last = time
        val target = pending
        pending = null
        dirty = false
        busy = true
        val scale = span
        val cx = centerX
        val cy = centerY
        val generation = epoch
        handler.post {
            val result = try { render(target, w, h, dt, scale, cx, cy) } finally { target?.release() }
            texture.post {
                busy = false
                if (generation == epoch && result != null) {
                    failed = result.startsWith("!")
                    status.text = "  " + result.removePrefix("!")
                }
            }
        }
    }

    override fun onSurfaceTextureAvailable(t: SurfaceTexture, w: Int, h: Int) {
        pending = Surface(t)
        failed = false
        dirty = true
        last = 0L
    }
    override fun onSurfaceTextureSizeChanged(t: SurfaceTexture, w: Int, h: Int) { dirty = true }
    override fun onSurfaceTextureUpdated(t: SurfaceTexture) = Unit
    override fun onSurfaceTextureDestroyed(t: SurfaceTexture): Boolean {
        epoch++
        pending?.release()
        pending = null
        if (closed) return true
        handler.post {
            render(null, 0, 0, 0.0, 1f, 0f, 0f)
            t.release()
        }
        return false
    }
}

package dev.rastcraft.base

import android.app.Dialog
import android.graphics.SurfaceTexture
import android.os.Handler
import android.os.HandlerThread
import android.view.*
import android.widget.*

/** Only the rendering thread touches the native GPU context. */
internal class Preview(activity: MainActivity, project: String? = null, afterEdit: () -> Unit = {}) : Dialog(activity, android.R.style.Theme_Material_NoActionBar),
    TextureView.SurfaceTextureListener, Choreographer.FrameCallback {
    private external fun render(surface: Surface?, width: Int, height: Int, dt: Double, span: Float, cx: Float, cy: Float, px: Float = 0f, py: Float = 0f, flags: Int = 0): String?
    private val worker = HandlerThread("BASE Vulkan").apply { start() }
    private val handler = Handler(worker.looper)
    private val texture = TextureView(activity)
    private val status = TextView(activity).apply { text = "  Подключение Vulkan…" }
    private val clock = Choreographer.getInstance()
    private var pointerX = 0f
    private var pointerY = 0f
    private var pointerDown = false
    private var pressed = false
    private fun resetInput() {
        pointerDown = false
        pressed = false
    }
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
    private val tools = project?.let { SceneTools(activity, handler, it, status) { dirty = true } }

    init {
        val root = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }
        root.setOnApplyWindowInsetsListener { view, i ->
            view.setPadding(i.systemWindowInsetLeft, i.systemWindowInsetTop,
                i.systemWindowInsetRight, i.systemWindowInsetBottom)
            i
        }
        val controls = LinearLayout(activity)
        fun button(label: String, click: (Button) -> Unit): Button {
            return Button(activity).apply {
                text = label
                isAllCaps = false
                setOnClickListener { click(this) }
            }.also { controls.addView(it) }
        }
        button("К коду") { dismiss() }
        var camera = tools == null
        var testing = tools == null
        var switching = false
        var gameInput = false
        val inputMode = button("Ввод: камера") {
            gameInput = !gameInput
            resetInput()
            it.text = if (gameInput) "Ввод: игра" else "Ввод: камера"
        }
        inputMode.visibility = if (testing) View.VISIBLE else View.GONE
        lateinit var play: Button
        lateinit var step: Button
        if (tools != null && project != null) {
            val editButtons = mutableListOf<View>()
            button("Тест") { toggle ->
                if (switching) {
                    activity.sceneRequest(project, "stop", "")
                } else {
                    switching = true
                    running = false
                    steps = 0
                    val start = !testing
                    toggle.text = "Стоп"
                    editButtons.forEach { it.isEnabled = false }
                    play.isEnabled = false
                    step.isEnabled = false
                    handler.post {
                        val result = runCatching {
                            activity.sceneRequest(project, if (start) "run" else "edit.reset", "")
                        }
                        activity.runOnUiThread {
                            if (!closed) {
                                switching = false
                                if (result.isSuccess) testing = start
                                toggle.text = if (testing) "К сцене" else "Тест"
                                editButtons.forEach {
                                    it.isEnabled = !testing
                                    it.visibility = if (testing) View.GONE else View.VISIBLE
                                }
                                play.visibility = if (testing) View.VISIBLE else View.GONE
                                step.visibility = play.visibility
                                inputMode.visibility = play.visibility
                                resetInput()
                                failed = false
                                play.isEnabled = true
                                step.isEnabled = true
                                running = testing && result.isSuccess
                                play.text = if (running) "Пауза" else "▶ Пуск"
                                status.text = result.fold({ "  " + it.ifBlank { "Симуляция" }.take(160) }, { it.message })
                                last = 0L
                                dirty = true
                            }
                        }
                    }
                }
            }
            val first = controls.childCount
            button("Объекты") { tools.tree() }
            button("+ Круг") { tools.add("circle", centerX, centerY) }
            button("+ Блок") { tools.add("rectangle", centerX, centerY) }
            button("Выбор") {
                camera = !camera
                it.text = if (camera) "Камера" else "Выбор"
                status.text = if (camera) "  Перемещайте камеру одним пальцем"
                    else "  Коснитесь объекта для правки или перетащите его"
            }
            button("Отмена") { tools.undo() }
            button("Повтор") { tools.redo() }
            button("Гравитация") { tools.gravity() }
            for (index in first until controls.childCount) editButtons.add(controls.getChildAt(index))
        }
        play = button("▶ Пуск") {
            running = !running
            last = 0L
            it.text = if (running) "Пауза" else "▶ Пуск"
        }
        step = button("Шаг") { if (!running) steps++ }
        if (!testing) {
            play.visibility = View.GONE
            step.visibility = View.GONE
        }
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
            if (testing && gameInput) {
                val units = span / view.width.coerceAtLeast(1)
                if (event.actionMasked == MotionEvent.ACTION_CANCEL || event.pointerCount > 1) {
                    resetInput()
                } else if (event.actionMasked == MotionEvent.ACTION_DOWN || pointerDown) {
                    pointerX = centerX + (event.x - view.width / 2f) * units
                    pointerY = centerY - (event.y - view.height / 2f) * units
                    pointerDown = event.actionMasked != MotionEvent.ACTION_UP
                    if (event.actionMasked == MotionEvent.ACTION_DOWN) pressed = true
                    if (!pointerDown) view.performClick()
                }
                return@setOnTouchListener true
            }
            zoom.onTouchEvent(event)
            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> { x = event.x; y = event.y; dragging = true }
                MotionEvent.ACTION_POINTER_DOWN, MotionEvent.ACTION_CANCEL -> dragging = false
                MotionEvent.ACTION_MOVE -> if ((testing || camera) && dragging && event.pointerCount == 1) {
                    val units = span / view.width.coerceAtLeast(1)
                    centerX -= (event.x - x) * units
                    centerY += (event.y - y) * units
                    x = event.x
                    y = event.y
                    dirty = true
                }
                MotionEvent.ACTION_UP -> {
                    if (!switching && !testing && !camera && dragging && tools != null) {
                        val units = span / view.width.coerceAtLeast(1)
                        val move = Math.hypot((event.x-x).toDouble(), (event.y-y).toDouble()) >
                            ViewConfiguration.get(activity).scaledTouchSlop
                        tools.pick(centerX + (x-view.width/2f)*units, centerY - (y-view.height/2f)*units,
                            if (move) (event.x-x)*units else 0f, if (move) (y-event.y)*units else 0f)
                    }
                    dragging = false
                    view.performClick()
                }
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
            tools?.closed = true
            if (switching && project != null) activity.sceneRequest(project, "stop", "")
            handler.post {
                render(null, 0, 0, 0.0, 1f, 0f, 0f)
                if (tools != null && project != null) {
                    runCatching { activity.sceneRequest(project, "edit.close", "") }
                    activity.runOnUiThread { afterEdit() }
                }
                worker.quitSafely()
            }
        }
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        active = hasFocus
        if (!active) resetInput()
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
        val px = pointerX
        val py = pointerY
        val flags = (if (pointerDown) 1 else 0) or (if (pressed) 2 else 0)
        pressed = false
        handler.post {
            val result = try { render(target, w, h, dt, scale, cx, cy, px, py, flags) } finally { target?.release() }
            texture.post {
                busy = false
                if (generation == epoch && result != null) {
                    failed = result.startsWith("!")
                    status.text = "  " + result.removePrefix("!") + if (tools != null && !failed) "   •   Коснитесь объекта или перетащите его" else ""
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

extends Node
var stamp := 0
var count := 0
var peak := 0
var viewport_id: RID
func _ready():
    process_mode = Node.PROCESS_MODE_ALWAYS
    viewport_id = get_viewport().get_viewport_rid()
    RenderingServer.viewport_set_measure_render_time(viewport_id, true)
    stamp = Time.get_ticks_usec()
    if not ClassDB.class_exists("BaseRust"):
        var result = GDExtensionManager.load_extension("res://base_bridge.gdextension")
        print("[BASE] GDExtension Rust status=",result," loaded=",GDExtensionManager.get_loaded_extensions())
    print("[BASE] ", Engine.get_version_info().string, " renderer=", RenderingServer.get_current_rendering_method(), " BaseRust=", ClassDB.class_exists("BaseRust"), " VoxelBuffer=", ClassDB.class_exists("VoxelBuffer"))
var previous := 0
func _process(_delta):
    var now = Time.get_ticks_usec()
    if previous:
        peak = maxi(peak, now - previous)
    previous = now
    count += 1
    var elapsed = now - stamp
    if elapsed < 1000000:
        return
    var gpu = RenderingServer.viewport_get_measured_render_time_gpu(viewport_id)
    var cpu = RenderingServer.viewport_get_measured_render_time_cpu(viewport_id)
    var metrics = "[BASE] t=%d fps=%.1f frame_ms=%.2f max_ms=%.2f" % [now/1000, count*1000000.0/elapsed, elapsed/1000.0/count, peak/1000.0]
    if cpu > 0: metrics += " render_cpu_ms=%.2f" % cpu
    if gpu > 0: metrics += " render_gpu_ms=%.2f" % gpu
    print(metrics)
    stamp = now
    count = 0
    peak = 0

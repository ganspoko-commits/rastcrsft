extends Node
func _ready():
    var bridge = ClassDB.instantiate("BaseRust")
    var code = FileAccess.get_file_as_bytes("res://counter.wasm")
    var ok = not code.is_empty() and bridge.submit_session(PackedFloat32Array([0,0]),code,1.0)
    if ok:
        while not bridge.ready(): await get_tree().process_frame
        ok = bridge.take() == PackedFloat32Array([1,2])
    if ok and bridge.submit_session(PackedFloat32Array([0]),PackedByteArray(),1.0):
        while not bridge.ready(): await get_tree().process_frame
        ok = bridge.take() == PackedFloat32Array([3]) and bridge.sample_reset()
    else:
        ok = false
    if ok: print("SESSION PASS Godot [1,2] [3]")
    else: push_error("Session failed " + bridge.last_error())
    get_tree().quit()

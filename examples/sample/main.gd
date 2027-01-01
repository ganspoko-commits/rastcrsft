extends Node
func _ready():
    var bridge = ClassDB.instantiate("BaseRust")
    var code = FileAccess.get_file_as_bytes("res://field.wasm")
    var input = PackedFloat32Array([1,0,-1])
    if code.is_empty() or not bridge.submit(input,code,2.0):
        push_error("Could not start field.wasm")
    else:
        while not bridge.ready():
            await get_tree().process_frame
        var v = bridge.take()
        if v == PackedFloat32Array([1.84,-0.16,-2.16]):
            print("SAMPLE PASS Godot ",v)
        else:
            push_error("sample mismatch " + str(v) + bridge.last_error())
    get_tree().quit()

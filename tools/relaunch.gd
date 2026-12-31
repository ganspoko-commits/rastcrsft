extends Node
var bridge
var callback_ok := false

func receive(points, indices, materials):
    if points[0] == Vector3(1,2,3) and indices[0] == 0 and materials[0] == 7:
        callback_ok = bridge.submit(PackedFloat32Array([3]), PackedByteArray(), 2.0)

func _ready():
    bridge = ClassDB.instantiate("BaseRust")
    var field = PackedFloat32Array([1])
    var none = PackedByteArray()
    if not bridge.submit(field, PackedByteArray([0,1]), 1.0):return
    while not bridge.ready():await get_tree().process_frame
    if not bridge.take().is_empty() or not bridge.last_error().contains("WASM module"):return
    if not bridge.submit(field, none, INF):return
    while not bridge.ready():await get_tree().process_frame
    if not bridge.take().is_empty() or not bridge.last_error().contains("finite"):return
    if not bridge.submit(field, none, 1.0) or not bridge.cancel() or bridge.ready():return
    bridge.chunk(PackedVector3Array([Vector3(1,2,3)]), PackedInt32Array([0]), PackedByteArray([7]), receive)
    if not callback_ok:return
    while not bridge.ready():await get_tree().process_frame
    if bridge.take() != PackedFloat32Array([6]) or not bridge.last_error().is_empty():return
    print("RELAUNCH PASS uid wasm-error nonfinite cancel callback reuse")
    get_tree().quit()

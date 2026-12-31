extends Node
var bridge
var callback_ok := false

func receive(points, indices, materials):
    if points[0] == Vector3(1,2,3) and indices[0] == 0 and materials[0] == 7:
        callback_ok = bridge.submit(PackedFloat32Array([3]), PackedByteArray(), 2.0)

func _ready():
    if $Icon.texture == null or $Icon.texture != load("uid://b123"):return
    for ext in ["png", "jpg", "jpeg", "webp"]:
        var tex = load("res://tile." + ext)
        if not tex is Texture2D or tex.get_width() != 7 or tex.get_height() != 5:return
    for ext in ["wav", "mp3", "ogg"]:
        var sound = load("res://silence." + ext)
        if not sound is AudioStream or sound.get_length() < 0.4:return
    print("MEDIA PASS png jpg jpeg webp wav mp3 ogg")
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

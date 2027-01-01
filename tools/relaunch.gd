extends Node
var bridge
var callback_ok := false

func receive(points, indices, materials):
    if points[0] == Vector3(1,2,3) and indices[0] == 0 and materials[0] == 7:
        callback_ok = bridge.submit(PackedFloat32Array([3]), PackedByteArray(), 2.0)

func _ready():
    var scene = load("res://model.glb")
    if not scene is PackedScene or scene != load("uid://c567"):return
    var mesh = $Model/Mover
    var material = mesh.get_active_material(0)
    if not is_equal_approx(material.metallic, 0.25) or material.albedo_texture.get_width() != 4:return
    var player = $Model/AnimationPlayer
    player.play("Slide")
    player.seek(0.5, true)
    if not is_equal_approx(mesh.position.x, 1.0):return
    var copy = scene.instantiate()
    var independent = is_zero_approx(copy.get_node("Mover").position.x)
    copy.free()
    if not independent:return
    print("GLB PASS texture material animation instances uid")
    if $Icon.texture == null or $Icon.texture != load("uid://b123"):return
    for ext in ["png", "jpg", "jpeg", "webp"]:
        var tex = load("res://tile." + ext)
        if not tex is Texture2D or tex.get_width() != 7 or tex.get_height() != 5:return
    for ext in ["wav", "mp3", "ogg"]:
        var sound = load("res://silence." + ext)
        if not sound is AudioStream or sound.get_length() < 0.4:return
    print("MEDIA PASS png jpg jpeg webp wav mp3 ogg")
    bridge = ClassDB.instantiate("BaseRust")
    var field_code = FileAccess.get_file_as_bytes("res://field.wasm")
    if not bridge.submit(PackedFloat32Array([1,0,-1]),field_code,2.0):return
    while not bridge.ready():await get_tree().process_frame
    if bridge.take() != PackedFloat32Array([1.84,-0.16,-2.16]):return
    print("SAMPLE PASS Godot")
    var counter = FileAccess.get_file_as_bytes("res://counter.wasm")
    if not bridge.submit_session(PackedFloat32Array([0,0]),counter,1.0):return
    while not bridge.ready():await get_tree().process_frame
    if bridge.take() != PackedFloat32Array([1,2]):return
    if not bridge.submit_session(PackedFloat32Array([0]),PackedByteArray(),1.0):return
    while not bridge.ready():await get_tree().process_frame
    if bridge.take() != PackedFloat32Array([3]) or not bridge.sample_reset():return
    print("SESSION PASS Godot")
    var field = PackedFloat32Array([1])
    var none = PackedByteArray()
    var vertices = PackedVector3Array([Vector3.ZERO, Vector3.UP, Vector3.RIGHT])
    var indices = PackedInt32Array([0,1,2])
    if not bridge.submit_mesh(vertices, PackedInt32Array([0,-1,2])):return
    while not bridge.ready():await get_tree().process_frame
    if not bridge.take_mesh().is_empty() or not bridge.last_error().contains("indices[1]"):return
    if not bridge.submit_mesh(vertices, indices) or not bridge.cancel():return
    if not bridge.submit_mesh(vertices, indices) or bridge.submit(field, none, 1.0):return
    while not bridge.ready():await get_tree().process_frame
    if not bridge.take().is_empty():return
    var g = bridge.take_mesh()
    if g.is_empty() or g.area != 0.5 or g.triangles != 1 or g.degenerate != 0:return
    if g.normals[0] != Vector3.BACK or g.min != Vector3.ZERO or g.max != Vector3(1,1,0):return
    var arrays = []
    arrays.resize(Mesh.ARRAY_MAX)
    arrays[Mesh.ARRAY_VERTEX] = vertices
    arrays[Mesh.ARRAY_INDEX] = indices
    arrays[Mesh.ARRAY_NORMAL] = g.normals
    var surface_mesh = ArrayMesh.new()
    surface_mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
    if surface_mesh.get_surface_count() != 1 or surface_mesh.surface_get_array_len(0) != 3:return
    print("MESH PASS normals area bounds ArrayMesh cancel reuse")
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
    add_child(preload("res://check.gd").new())

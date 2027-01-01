extends ResourceFormatLoader

func _get_recognized_extensions() -> PackedStringArray:
    return PackedStringArray(["png", "jpg", "jpeg", "webp", "wav", "mp3", "ogg", "glb"])

func _handles_type(kind: StringName) -> bool:
    return kind == &"" or ClassDB.is_parent_class("PackedScene", kind) or ClassDB.is_parent_class("ImageTexture", kind) or ClassDB.is_parent_class("AudioStreamWAV", kind) or ClassDB.is_parent_class("AudioStreamMP3", kind) or ClassDB.is_parent_class("AudioStreamOggVorbis", kind)

func _get_resource_type(path: String) -> String:
    match path.get_extension().to_lower():
        "png", "jpg", "jpeg", "webp": return "ImageTexture"
        "wav": return "AudioStreamWAV"
        "mp3": return "AudioStreamMP3"
        "ogg": return "AudioStreamOggVorbis"
        "glb": return "PackedScene"
    return ""

func _load(path: String, _original_path: String, _use_sub_threads: bool, _cache_mode: int):
    var result: Resource
    match _get_resource_type(path):
        "PackedScene": return _model(path)
        "ImageTexture":
            var image := Image.load_from_file(path)
            if image != null and not image.is_empty():
                result = ImageTexture.create_from_image(image)
        "AudioStreamWAV": result = AudioStreamWAV.load_from_file(path)
        "AudioStreamMP3": result = AudioStreamMP3.load_from_file(path)
        "AudioStreamOggVorbis": result = AudioStreamOggVorbis.load_from_file(path)
    if result == null:
        push_error("BASE: не удалось декодировать " + path)
        return ERR_FILE_CORRUPT
    return result

# Preserve Godot-generated skeletons, materials and animation tracks on instantiation.
func _model(path: String):
    var document := GLTFDocument.new()
    var state := GLTFState.new()
    var error := document.append_from_file(path, state)
    if error != OK:
        push_error("BASE GLB %s: %s" % [path, error_string(error)])
        return error
    var root := document.generate_scene(state)
    if root == null:
        push_error("BASE GLB %s: нет сцены" % path)
        return ERR_INVALID_DATA
    var scene := PackedScene.new()
    error = scene.pack(root)
    root.free()
    if error != OK:
        push_error("BASE GLB %s: %s" % [path, error_string(error)])
        return error
    return scene

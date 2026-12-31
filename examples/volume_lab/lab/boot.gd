extends Node3D

func _ready():
    var missing = []
    for type in ["VoxelBuffer","VoxelTool","VoxelViewer","VoxelTerrain","VoxelMesherTransvoxel"]:
        if not ClassDB.class_exists(type):
            missing.append(type)
    if missing.is_empty():
        var script = load("res://lab/main.gd")
        if script and script.can_instantiate():
            add_child(script.new())
            return
    var back = Button.new()
    back.text = "Volume Lab: ошибка запуска\nVoxel Tools: %s\nВернуться в BASE" % str(missing)
    back.pressed.connect(func():get_tree().quit())
    add_child(back)
    back.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)

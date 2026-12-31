extends Node

func fail(reason):
    push_error(reason)
    var back = Button.new()
    back.text = str(reason) + "\nВернуться в BASE"
    back.pressed.connect(func():get_tree().quit())
    add_child(back)
    back.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)

func _ready():
    call_deferred("start_project")

func start_project():
    var args = OS.get_cmdline_user_args()
    if args.is_empty() or args[0].length() != 64 or not args[0].is_valid_hex_number(false):
        fail("BASE: нет ключа проекта")
        return
    if not ClassDB.class_exists("BaseRust") or not ClassDB.class_exists("VoxelBuffer"):
        fail("BASE: недоступно расширение Rust или Voxel Tools. Проверьте журнал.")
        return
    var path = OS.get_cache_dir().path_join(args[0]+".zip")
    if not ProjectSettings.load_resource_pack(path):
        fail("BASE: не открыт архив проекта " + path)
        return
    var config = ConfigFile.new()
    if config.load("res://base_user.cfg") != OK:
        fail("BASE: ошибка project.godot")
        return
    for section in config.get_sections():
        for key in config.get_section_keys(section):
            var setting = section + "/" + key
            if section != "autoload":
                ProjectSettings.set_setting(setting,config.get_value(section,key))
    var scene = str(config.get_value("application","run/main_scene",""))
    if not scene.begins_with("res://") or not scene.ends_with(".tscn"):
        fail("BASE: ожидается путь res://…tscn в run/main_scene")
        return
    InputMap.load_from_project_settings()
    Engine.physics_ticks_per_second = clampi(int(ProjectSettings.get_setting("physics/common/physics_ticks_per_second",60)),1,1000)
    var window = get_window()
    var width = int(config.get_value("display","window/size/viewport_width",0))
    var height = int(config.get_value("display","window/size/viewport_height",0))
    if width>0 and height>0:
        window.content_scale_size = Vector2i(width,height)
        match config.get_value("display","window/stretch/mode","disabled"):
            "canvas_items":window.content_scale_mode = Window.CONTENT_SCALE_MODE_CANVAS_ITEMS
            "viewport":window.content_scale_mode = Window.CONTENT_SCALE_MODE_VIEWPORT
        if config.get_value("display","window/stretch/aspect","")=="expand":
            window.content_scale_aspect=Window.CONTENT_SCALE_ASPECT_EXPAND
    if config.has_section("autoload"):
        for key in config.get_section_keys("autoload"):
            var location = str(config.get_value("autoload",key)).trim_prefix("*")
            var resource = load(location)
            var instance = null
            if resource is PackedScene:
                instance = resource.instantiate()
            elif resource is Script and resource.can_instantiate():
                instance = resource.new()
            if not instance is Node:
                fail("BASE: ошибка autoload " + key)
                return
            instance.name = key
            get_tree().root.add_child(instance)
    print("[BASE] scene=", scene)
    if get_tree().change_scene_to_file(scene)!=OK:
        fail("BASE: не удалось запустить " + scene)

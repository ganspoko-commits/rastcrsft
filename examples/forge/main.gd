extends Node3D
# Sample centres are 0.5 m apart. One padded SDF is shared by all 16 columns.
const ORIGIN = Vector3i(65,9,65)
const SDF = VoxelBuffer.CHANNEL_SDF
const DIMS = Vector3i(131,67,131)
var field := VoxelBuffer.new()
var builder := VoxelMesherTransvoxel.new()
var chunks := {}
var stone := ShaderMaterial.new()
var player := CharacterBody3D.new()
var camera := Camera3D.new()
var label := Label.new()
var info := Label.new()
var world_seed := 71
var zoom := 14.0
var radius := 1.5
var yaw := 0.0
var inventory := [0,0]
var slot := "user://world"
var generation := 0
var pending := false
var exiting := false
var move_axis := 0.0
var turn_axis := 0.0
var active := false
var automated := false

func _ready():
    var args = OS.get_cmdline_user_args()
    automated = args.has("--selftest") and OS.has_feature("editor")
    var key := "forge-desktop"
    if args.size() >= 1 and args[0].length()==64 and args[0].is_valid_hex_number(false):
        key = args[0]
        if args.size() > 1: world_seed = int(args[1])
        if args.size() > 2: zoom = float(args[2])
        if args.size() > 3: radius = float(args[3])
    slot = "user://"+key+"-"+str(world_seed)+"-v1"
    if automated:
        slot = "user://test-"+str(OS.get_process_id())
    var classes = ["VoxelBuffer","VoxelTool","VoxelViewer","VoxelTerrain","VoxelMesherTransvoxel"]
    var available = classes.filter(func(c):return ClassDB.class_exists(c))
    setup_ui()
    info.text = "Godot %s  ·  %s  ·  %s  ·  Voxel Tools %s/5  ·  seed %d" % [Engine.get_version_info().string,Engine.get_architecture_name(),RenderingServer.get_current_rendering_method(),available.size(),world_seed]
    print(info.text)
    if available.size()!=5:
        label.text="Не загружены классы Voxel Tools"
        return
    var sun=DirectionalLight3D.new()
    sun.rotation_degrees=Vector3(-50,-32,0)
    var compact = RenderingServer.get_current_rendering_method()=="gl_compatibility"
    sun.shadow_enabled=not compact
    add_child(sun)
    var environment=Environment.new()
    environment.background_mode=Environment.BG_COLOR
    environment.background_color=Color("#162a40")
    environment.ambient_light_source=Environment.AMBIENT_SOURCE_COLOR
    environment.ambient_light_color=Color("#bed8eb")
    environment.ambient_light_energy=0.56
    camera.environment=environment
    add_child(camera)
    camera.current=true
    var shape=CapsuleShape3D.new()
    shape.radius=0.34
    shape.height=1.68
    var collider=CollisionShape3D.new()
    collider.shape=shape
    player.add_child(collider)
    var model=MeshInstance3D.new()
    model.mesh=CapsuleMesh.new()
    model.mesh.radius=shape.radius
    model.mesh.height=shape.height
    model.material_override=StandardMaterial3D.new()
    model.material_override.albedo_color=Color("#22e1c2")
    if compact:
        model.material_override.shading_mode=BaseMaterial3D.SHADING_MODE_UNSHADED
    player.add_child(model)
    player.collision_layer=2
    player.collision_mask=1
    player.floor_snap_length=0.3
    add_child(player)
    player.position=Vector3(0,1.0,8.0)
    stone.shader=load("res://stone.gdshader")
    if compact:
        var source = stone.shader.code
        stone.shader = Shader.new()
        stone.shader.code = source.replace("shader_type spatial;", "shader_type spatial;\nrender_mode unshaded;").replace("ROUGHNESS=0.78;", "ALBEDO *= 0.53 + 0.47 * max(dot(NORMAL, normalize(vec3(0.35,0.65,0.72))),0.0);")
    field.create(DIMS.x,DIMS.y,DIMS.z)
    if not restore():
        if not await generate():return
    rebuild(Vector3i.ZERO,DIMS)
    active=true
    status("Готово")
    if automated:
        test_lab()

func generate():
    field.fill_f(1.0,SDF)
    field.fill_area_f(-1.0,Vector3i.ZERO,Vector3i(DIMS.x,9,DIMS.z),SDF)
    var noise=FastNoiseLite.new()
    noise.seed=world_seed
    noise.frequency=0.095
    var raw=PackedFloat32Array()
    for z in range(-18,19):
        for x in range(-18,19):
            for y in range(0,26):
                var p=Vector3(x,y-5,z)
                var d=p.length()-12.0+noise.get_noise_3d(x,y,z)*2.1
                raw.append(d)
    var rust=ClassDB.instantiate("BaseRust")
    var code=FileAccess.get_file_as_bytes("res://field.wasm")
    if code.is_empty() or not rust.submit(raw,code,1.0):
        status("Нет field.wasm")
        return false
    while not rust.ready():
        await get_tree().process_frame
    var samples=rust.take()
    if samples.size()!=raw.size():
        status(rust.last_error())
        push_error(rust.last_error())
        return false
    print("Rust + WASM samples: ",samples.size())
    var i=0
    for z in range(-18,19):
        for x in range(-18,19):
            for y in range(0,26):
                var d=samples[i]
                i+=1
                field.set_voxel_f(clampf(d,-1.0,1.0),65+x,9+y,65+z,SDF)
    return true

func rebuild(lo:Vector3i,hi:Vector3i):
    for x in 4:
        for z in 4:
            var offset=Vector3i(32*x,0,32*z)
            if hi.x<offset.x or lo.x>=offset.x+35 or hi.z<offset.z or lo.z>=offset.z+35:
                continue
            var data=VoxelBuffer.new()
            var size=Vector3i(35,67,35)
            data.create(size.x,size.y,size.z)
            data.copy_channel_from_area(field,offset,offset+size,Vector3i.ZERO,SDF)
            var mesh=builder.build_mesh(data,[stone])
            if chunks.has(offset):
                chunks[offset].free()
                chunks.erase(offset)
            if mesh==null or mesh.get_surface_count()==0:
                continue
            var body=StaticBody3D.new()
            var visual=MeshInstance3D.new()
            visual.mesh=mesh
            visual.material_override=stone
            var col=CollisionShape3D.new()
            col.shape=mesh.create_trimesh_shape()
            body.add_child(visual)
            body.add_child(col)
            body.scale=Vector3.ONE*0.5
            body.position=Vector3(offset+Vector3i.ONE-ORIGIN)*0.5
            add_child(body)
            chunks[offset]=body

func direction()->Vector3:
    return Vector3(-sin(yaw),0,-cos(yaw))

func ray():
    var p=player.position+Vector3.UP*0.26
    return get_world_3d().direct_space_state.intersect_ray(PhysicsRayQueryParameters3D.create(p,p+direction()*5.0,1))

func edit(add:bool):
    if pending or not active: return
    var hit=ray()
    if hit.is_empty():
        status("Нет породы в пределах 5 м")
        return
    var center=hit.position + direction()*(-0.2 if add else 0.25)
    carve(center,add)

func carve(center:Vector3,add:bool):
    if pending: return
    var c=Vector3i((center*2.0).round())+ORIGIN
    var r=radius*2.0
    var half=Vector3i.ONE*int(ceil(r+1.0))
    var lo=c-half
    var hi=c+half
    if lo.x<1 or lo.y<1 or lo.z<1 or hi.x>129 or hi.y>65 or hi.z>129:
        status("Граница участка")
        return
    var changed=false
    var start=Time.get_ticks_msec()
    for z in range(lo.z,hi.z+1):
        for x in range(lo.x,hi.x+1):
            for y in range(maxi(lo.y,9),hi.y+1):
                var p=Vector3i(x,y,z)
                var dist=Vector3(p-c).length()-r
                if dist>=1.0: continue
                var old=field.get_voxel_f(x,y,z,SDF)
                var value=clampf(minf(old,dist) if add else maxf(old,-dist),-1.0,1.0)
                if absf(value-old)<0.0001: continue
                var kind=1 if absi(x-65)<=3 and y>=11 else 0
                if (old<0.0)!=(value<0.0):
                    if add:
                        if inventory[kind]<=0 or Vector3(p-ORIGIN).distance_to(player.position*2.0)<2.6: continue
                        inventory[kind]-=1
                    else:
                        inventory[kind]+=1
                elif add and inventory[kind]<=0: continue
                field.set_voxel_f(value,x,y,z,SDF)
                changed=true
    if not changed:
        status("Нет изменений")
        return
    pending=true
    rebuild(lo,hi)
    await get_tree().physics_frame
    await get_tree().physics_frame
    pending=false
    status("Меш и коллизия · %d мс" % (Time.get_ticks_msec()-start))

func status(message:String):
    label.text="%s   |   Гранит %.3f м³   ·   Медь %.3f м³" % [message,inventory[0]*0.125,inventory[1]*0.125]

func save_world()->bool:
    if not active: return false
    var bytes=PackedByteArray()
    bytes.resize(40)
    bytes.encode_u32(0,0x314c5642)
    bytes.encode_u32(4,world_seed)
    bytes.encode_s64(8,generation+1)
    bytes.encode_float(16,player.position.x)
    bytes.encode_float(20,player.position.y)
    bytes.encode_float(24,player.position.z)
    bytes.encode_float(28,yaw)
    bytes.encode_u32(32,inventory[0])
    bytes.encode_u32(36,inventory[1])
    bytes.append_array(field.get_channel_as_byte_array(SDF))
    var dest=slot+"."+str((generation+1)%2)
    var hash=HashingContext.new()
    hash.start(HashingContext.HASH_SHA256)
    hash.update(bytes)
    var out=FileAccess.open(dest+".tmp",FileAccess.WRITE)
    if out==null: return false
    out.store_buffer(bytes)
    out.store_buffer(hash.finish())
    out.flush()
    var ok=out.get_error()==OK and out.get_position()==bytes.size()+32
    out.close()
    if not ok or DirAccess.rename_absolute(ProjectSettings.globalize_path(dest+".tmp"),ProjectSettings.globalize_path(dest))!=OK: return false
    generation+=1
    return true

func restore()->bool:
    var best=[]
    for i in 2:
        var path=slot+"."+str(i)
        if not FileAccess.file_exists(path): continue
        var f=FileAccess.open(path,FileAccess.READ)
        if not f or f.get_length()<33 or f.get_length()>5000000:continue
        var data=f.get_buffer(f.get_length()-32)
        var hash=HashingContext.new()
        hash.start(HashingContext.HASH_SHA256)
        hash.update(data)
        if f.get_buffer(32)!=hash.finish(): continue
        if data.size()!=40+DIMS.x*DIMS.y*DIMS.z*2 or data.decode_u32(0)!=0x314c5642 or data.decode_u32(4)!=world_seed:continue
        var pos=Vector3(data.decode_float(16),data.decode_float(20),data.decode_float(24))
        var angle=data.decode_float(28)
        if not pos.is_finite() or not is_finite(angle):continue
        var state=[data.decode_s64(8),pos,[data.decode_u32(32),data.decode_u32(36)],data.slice(40),angle]
        if best.is_empty() or state[0]>best[0]:best=state
    if best.is_empty():return false
    generation=best[0]
    player.position=best[1]
    player.velocity=Vector3.ZERO
    inventory=best[2]
    field.set_channel_from_byte_array(SDF,best[3])
    yaw=best[4]
    return true

func button(bar:HBoxContainer,title:String,action:Callable)->Button:
    var b=Button.new()
    b.text=title
    b.custom_minimum_size=Vector2(80,60)
    b.add_theme_font_size_override("font_size",19)
    b.pressed.connect(action)
    bar.add_child(b)
    return b

func hold(bar:HBoxContainer,title:String,value:float,turn:bool):
    var b=button(bar,title,func():pass)
    b.button_down.connect(func():
        if turn:turn_axis=value
        else:move_axis=value)
    b.button_up.connect(func():
        if turn:turn_axis=0.0
        else:move_axis=0.0)

func setup_ui():
    var ui=CanvasLayer.new()
    add_child(ui)
    var panel=VBoxContainer.new()
    ui.add_child(panel)
    panel.position=Vector2(32,26)
    for l in [info,label]:
        panel.add_child(l)
        l.add_theme_font_size_override("font_size",20)
        l.add_theme_constant_override("outline_size",6)
    var bar=HBoxContainer.new()
    ui.add_child(bar)
    bar.set_anchors_and_offsets_preset(Control.PRESET_CENTER_BOTTOM)
    bar.grow_horizontal=Control.GROW_DIRECTION_BOTH
    bar.position.y-=110
    hold(bar,"↶",1.0,true)
    hold(bar,"Вперёд",1.0,false)
    hold(bar,"Назад",-1.0,false)
    hold(bar,"↷",-1.0,true)
    button(bar,"+",func():zoom=maxf(5.0,zoom-2.0))
    button(bar,"−",func():zoom=minf(32.0,zoom+2.0))
    button(bar,"Копать",func():edit(false))
    button(bar,"Добавить",func():edit(true))
    button(bar,"Сохранить",func():status("Сохранено" if save_world() else "Ошибка записи"))
    button(bar,"Загрузить",reload_world)
    button(bar,"В BASE",leave)

func reload_world():
    if pending:return
    if restore():
        rebuild(Vector3i.ZERO,DIMS)
        status("Загружено")
    else:status("Нет снимка")

func leave():
    if exiting:return
    exiting=true
    if active and not save_world():
        status("Ошибка сохранения")
        exiting=false
        return
    get_tree().quit()

func _notification(what):
    if what==NOTIFICATION_WM_GO_BACK_REQUEST: leave()
    if what==NOTIFICATION_APPLICATION_PAUSED and active and not exiting:
        move_axis=0
        turn_axis=0
        save_world()

func _physics_process(delta):
    if not active:return
    yaw+=delta*turn_axis*1.65
    var walk=direction()*move_axis*3.0
    player.velocity.x=walk.x
    player.velocity.z=walk.z
    player.velocity.y-=delta*15.0
    if not pending:player.move_and_slide()
    player.position.x=clampf(player.position.x,-31.0,31.0)
    player.position.z=clampf(player.position.z,-31.0,31.0)
    if player.position.y < -2.0:player.position=Vector3(0,1.0,8.0)
    var target=player.position+direction()*2.2
    camera.position=target+(-direction()*0.72+Vector3.UP*0.78)*zoom
    camera.look_at(target)

func test_lab():
    for i in 12:await get_tree().physics_frame
    assert(chunks.size()==16)
    assert(not ray().is_empty())
    await carve(Vector3(0,1.0,5.5),false)
    var first=inventory.duplicate()
    await carve(Vector3(0,1.0,5.5),false)
    assert(first==inventory and first[0]+first[1]>0)
    for i in range(5,-7,-1):await carve(Vector3(0,1.0,i),false)
    assert(ray().is_empty())
    assert(save_world())
    var old=inventory.duplicate()
    await carve(Vector3(0,1.0,5.5),true)
    assert(not ray().is_empty())
    assert(inventory[0]+inventory[1]<old[0]+old[1])
    assert(save_world())
    var bad=FileAccess.open(slot+".0",FileAccess.WRITE)
    bad.store_8(42)
    bad.close()
    reload_world()
    await get_tree().physics_frame
    assert(inventory==old and ray().is_empty())
    move_axis=1
    for i in 330:await get_tree().physics_frame
    move_axis=0
    assert(player.position.z < -7.0 and player.is_on_floor())
    print("LAB PASS ",chunks.size()," chunks ", inventory, " crossed ",player.position)
    get_tree().quit()

extends Node

func compute() -> String:
    if RenderingServer.get_rendering_device() == null:
        return "no_rendering_device"
    var rd := RenderingServer.create_local_rendering_device()
    if rd == null:
        return "no_local_device"
    var source := RDShaderSource.new()
    source.source_compute = """#version 450
layout(local_size_x = 1) in;
layout(set=0, binding=0, std430) restrict buffer Data { int value; } data;
void main() { data.value = data.value * 2 + 1; }
"""
    var spirv := rd.shader_compile_spirv_from_source(source)
    if spirv == null or not spirv.compile_error_compute.is_empty():
        rd.free()
        return "compiler_unavailable_or_error"
    var shader := rd.shader_create_from_spirv(spirv)
    if not shader.is_valid():
        rd.free()
        return "shader_failed"
    var buffer := rd.storage_buffer_create(4, PackedInt32Array([20]).to_byte_array())
    var uniform := RDUniform.new()
    uniform.uniform_type = RenderingDevice.UNIFORM_TYPE_STORAGE_BUFFER
    uniform.binding = 0
    uniform.add_id(buffer)
    var bindings := rd.uniform_set_create([uniform], shader, 0)
    var pipeline := rd.compute_pipeline_create(shader)
    var answer := "pipeline_failed"
    if bindings.is_valid() and pipeline.is_valid():
        var commands := rd.compute_list_begin()
        rd.compute_list_bind_compute_pipeline(commands, pipeline)
        rd.compute_list_bind_uniform_set(commands, bindings, 0)
        rd.compute_list_dispatch(commands, 1, 1, 1)
        rd.compute_list_end()
        rd.submit()
        rd.sync()
        answer = "pass" if rd.buffer_get_data(buffer).to_int32_array() == PackedInt32Array([41]) else "readback_failed"
    rd.free_rid(buffer)
    rd.free_rid(shader)
    rd.free()
    return answer

func _ready():
    var report = {"os":OS.get_name(), "arch":Engine.get_architecture_name(),
        "godot":Engine.get_version_info().string, "renderer":RenderingServer.get_current_rendering_method(),
        "cpu_threads":OS.get_processor_count(), "compute":compute(), "voxel":false, "rust_wasm":"missing"}
    if ClassDB.class_exists("VoxelBuffer"):
        var volume = ClassDB.instantiate("VoxelBuffer")
        volume.create(4,4,4)
        volume.set_voxel(7,1,1,1,0)
        report.voxel = volume.get_voxel(1,1,1,0) == 7
    if ClassDB.class_exists("BaseRust") and FileAccess.file_exists("res://field.wasm"):
        var bridge = ClassDB.instantiate("BaseRust")
        var code = FileAccess.get_file_as_bytes("res://field.wasm")
        if not code.is_empty() and bridge.submit(PackedFloat32Array([1.0]), code, 1.0):
            var deadline = Time.get_ticks_msec() + 10000
            while not bridge.ready() and Time.get_ticks_msec() < deadline:
                await get_tree().process_frame
            if bridge.ready():
                var values = bridge.take()
                report.rust_wasm = "pass" if values.size() == 1 and is_equal_approx(values[0],0.92) else "unexpected_result"
            else:
                bridge.cancel()
                report.rust_wasm = "timeout"
        else:
            report.rust_wasm = "submit_failed"
    print("BASE_CAPS ", JSON.stringify(report))
    get_tree().quit()

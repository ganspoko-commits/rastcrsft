struct Scene {
    vp: mat4x4f,
    light: vec4f,
}
@group(0) @binding(0) var<uniform> scene: Scene;
struct Vertex {
    @builtin(position) clip: vec4f,
    @location(0) normal: vec3f,
    @location(1) albedo: vec3f,
}
fn rotate(q: vec4f, v: vec3f) -> vec3f {
    return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v);
}
@vertex fn vertex(
    @location(0) p: vec3f, @location(1) n: vec3f,
    @location(2) origin: vec4f, @location(3) size: vec4f,
    @location(4) rotation: vec4f, @location(5) color: vec4f
) -> Vertex {
    let point = origin.xyz + rotate(rotation, p * size.xyz);
    let normal = normalize(rotate(rotation, n / size.xyz));
    return Vertex(scene.vp * vec4f(point, 1.0), normal, color.rgb);
}
@fragment fn fragment(v: Vertex) -> @location(0) vec4f {
    let diffuse = max(dot(normalize(v.normal), scene.light.xyz), 0.0);
    let intensity = mix(scene.light.w, 1.0, diffuse);
    return vec4f(v.albedo * intensity, 1.0);
}

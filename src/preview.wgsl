@group(0) @binding(0) var sheet: texture_2d<f32>;
@group(0) @binding(1) var tex_sampler: sampler;

struct Vertex {
    @builtin(position) pos: vec4f,
    @location(0) local: vec2f,
    @location(1) color: vec3f,
    @location(2) shape: f32,
    @location(3) uv: vec2f,
}

@vertex fn vertex(@builtin(vertex_index) i: u32,
                  @location(0) center: vec3f,
                  @location(1) axes: vec4f,
                  @location(2) color: vec3f,
                  @location(3) rect: vec4f) -> Vertex {
    let corners = array<vec2f, 6>(vec2f(-1,-1), vec2f(1,-1), vec2f(1,1),
                                 vec2f(-1,-1), vec2f(1,1), vec2f(-1,1));
    let p = corners[i];
    return Vertex(vec4f(center.xy + p.x * axes.xy + p.y * axes.zw, 0, 1), p, color, center.z,
                  rect.xy + rect.zw * (vec2f(0.5) + p * vec2f(0.5, -0.5)));
}
@fragment fn fragment(in: Vertex) -> @location(0) vec4f {
    let r = select(length(in.local), max(abs(in.local.x), abs(in.local.y)), in.shape > 0.5);
    let alpha = clamp((1.0 - r) / max(fwidth(r), 0.0001), 0.0, 1.0);
    if in.shape > 1.5 {
        return textureSampleLevel(sheet, tex_sampler, in.uv, 0.0);
    }
    return vec4f(in.color, alpha);
}

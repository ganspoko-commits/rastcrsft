struct Vertex {
    @builtin(position) pos: vec4f,
    @location(0) local: vec2f,
    @location(1) color: vec3f,
}

@vertex fn vertex(@builtin(vertex_index) i: u32,
                  @location(0) bounds: vec4f,
                  @location(1) color: vec3f) -> Vertex {
    let corners = array<vec2f, 6>(vec2f(-1,-1), vec2f(1,-1), vec2f(1,1),
                                 vec2f(-1,-1), vec2f(1,1), vec2f(-1,1));
    let p = corners[i];
    return Vertex(vec4f(bounds.xy + p * bounds.zw, 0, 1), p, color);
}
@fragment fn fragment(in: Vertex) -> @location(0) vec4f {
    let r = length(in.local);
    let alpha = clamp((1.0 - r) / max(fwidth(r), 0.0001), 0.0, 1.0);
    return vec4f(in.color, alpha);
}

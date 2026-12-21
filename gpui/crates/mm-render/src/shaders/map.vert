#version 450
// A part of the map: its corners baked into the map's space, or a model's corners placed by each
// copy's rows. Compile with
// glslangValidator -V map.vert -o map.vert.spv
layout(set = 0, binding = 0) uniform View {
    // the rest of it is light.glsl's
    mat4 onto;
    // y: the seconds the waves have run
    layout(offset = 304) vec4 water;
} view;

layout(location = 0) in vec3 position;
// w: 1 where the corner goes with the wind, as far as its paint's alpha has it
layout(location = 1) in vec4 normal;
layout(location = 2) in vec2 uv;
layout(location = 3) in vec4 tint;
layout(location = 4) in vec4 row0;
layout(location = 5) in vec4 row1;
layout(location = 6) in vec4 row2;
layout(location = 7) in vec4 copy_tint;

layout(location = 0) out vec3 out_normal;
layout(location = 1) out vec2 out_uv;
// rgb the copy's tint times the vertex's paint, a the paint's alpha
layout(location = 2) out vec4 out_tint;
layout(location = 3) out vec3 out_world;

// How far the wind takes a lawn's card at a place, of its height: four triangle waves over the
// ground, smoothed (grasstile.vfx, RenderDoc 2026-12-19).
float wind(vec3 world) {
    vec3 p = vec3(world.zx / 0.0254 * 0.03, 0.0) + view.water.y * vec3(0.5, 0.6, 0.4);
    vec4 w = vec4(p, p.x + p.y + p.z) * vec4(0.5, 1.0, 0.5, 1.5);
    w = abs(fract(fract(w) * 2.0 - 0.5) * 2.0 - 1.0);
    w = w * w * (3.0 - 2.0 * w);
    return dot(w, vec4(1.0, 0.5, 0.25, 0.05)) * 0.15;
}

void main() {
    vec4 p = vec4(position, 1.0);
    vec3 world = vec3(dot(row0, p), dot(row1, p), dot(row2, p));
    if (normal.w > 0.5) {
        // to the north-east, at most mm-core map_grass.rs SWAY inches
        world.zx += 0.70711 * wind(world) * tint.a * 160.0 * 0.0254;
    }
    out_normal = vec3(dot(row0.xyz, normal.xyz), dot(row1.xyz, normal.xyz), dot(row2.xyz, normal.xyz));
    out_uv = uv;
    out_tint = vec4(tint.rgb * copy_tint.rgb, tint.a);
    out_world = world;
    gl_Position = view.onto * vec4(world, 1.0);
    // Vulkan's rows run down the picture
    gl_Position.y = -gl_Position.y;
}

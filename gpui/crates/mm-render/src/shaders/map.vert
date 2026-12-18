#version 450
// A part of the map: its corners baked into the map's space, or a model's corners placed by each
// copy's rows. Compile with
// glslangValidator -V map.vert -o map.vert.spv
layout(set = 0, binding = 0) uniform View {
    mat4 onto;
    vec4 sun;
    vec4 eye;
    vec4 fog;
    vec4 fog_color;
} view;

layout(location = 0) in vec3 position;
layout(location = 1) in vec4 normal;
layout(location = 2) in vec2 uv;
layout(location = 3) in vec4 tint;
layout(location = 4) in vec4 row0;
layout(location = 5) in vec4 row1;
layout(location = 6) in vec4 row2;
layout(location = 7) in vec4 copy_tint;

layout(location = 0) out vec3 out_normal;
layout(location = 1) out vec2 out_uv;
layout(location = 2) out vec3 out_tint;
layout(location = 3) out vec3 out_world;

void main() {
    vec4 p = vec4(position, 1.0);
    vec3 world = vec3(dot(row0, p), dot(row1, p), dot(row2, p));
    out_normal = vec3(dot(row0.xyz, normal.xyz), dot(row1.xyz, normal.xyz), dot(row2.xyz, normal.xyz));
    out_uv = uv;
    out_tint = tint.rgb * copy_tint.rgb;
    out_world = world;
    gl_Position = view.onto * vec4(world, 1.0);
    // Vulkan's rows run down the picture
    gl_Position.y = -gl_Position.y;
}

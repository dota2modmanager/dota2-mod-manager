#version 450
// A part of the map seen from the sun, for its shadows (map.rs Shadows). Compile with
// glslangValidator -V shadow.vert -o shadow.vert.spv
layout(set = 0, binding = 0) uniform Sun {
    mat4 onto;
} sun;

layout(location = 0) in vec3 position;
layout(location = 2) in vec2 uv;
layout(location = 4) in vec4 row0;
layout(location = 5) in vec4 row1;
layout(location = 6) in vec4 row2;

layout(location = 0) out vec2 out_uv;

void main() {
    vec4 p = vec4(position, 1.0);
    vec3 world = vec3(dot(row0, p), dot(row1, p), dot(row2, p));
    out_uv = uv;
    gl_Position = sun.onto * vec4(world, 1.0);
    gl_Position.y = -gl_Position.y;
}

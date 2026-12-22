#version 450
// The map seen from the sun (map.rs Shadows), or through one pixel of the camera to pick what
// lies there (MapViewer::pick). Compile with
// glslangValidator -V shadow.vert -o shadow.vert.spv
layout(set = 0, binding = 0) uniform Sun {
    mat4 onto;
    // x: 0 the sun's depth, 1 what is drawn, 2 how far it lies
    vec4 mode;
} sun;

layout(location = 0) in vec3 position;
layout(location = 2) in vec2 uv;
layout(location = 4) in vec4 row0;
layout(location = 5) in vec4 row1;
layout(location = 6) in vec4 row2;

layout(location = 0) out vec2 out_uv;
layout(location = 1) flat out int out_copy;

void main() {
    vec4 p = vec4(position, 1.0);
    vec3 world = vec3(dot(row0, p), dot(row1, p), dot(row2, p));
    out_uv = uv;
    out_copy = gl_InstanceIndex;
    gl_Position = sun.onto * vec4(world, 1.0);
    gl_Position.y = -gl_Position.y;
}

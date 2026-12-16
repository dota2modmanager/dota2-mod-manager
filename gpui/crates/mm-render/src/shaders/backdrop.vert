#version 450
// One triangle over the whole picture. Compile with
// glslangValidator -V backdrop.vert -o backdrop.vert.spv
layout(location = 0) in vec2 corner;
layout(location = 0) out vec2 at;

void main() {
    at = corner * 0.5 + 0.5;
    gl_Position = vec4(corner, 1.0, 1.0);
}

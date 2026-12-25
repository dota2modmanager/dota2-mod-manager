#version 450
// One triangle over the whole picture, its corners by number. Compile with
// glslangValidator -V glow.vert -o glow.vert.spv
layout(location = 0) out vec2 at;

void main() {
    at = vec2(gl_VertexIndex & 1, gl_VertexIndex >> 1) * 2.0;
    gl_Position = vec4(at * 2.0 - 1.0, 0.0, 1.0);
}

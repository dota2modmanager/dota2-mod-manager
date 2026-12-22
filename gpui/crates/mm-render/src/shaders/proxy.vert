#version 450
// One corner of an occlusion proxy square, already in clip space. Compile with
// glslangValidator -V proxy.vert -o proxy.vert.spv
layout(location = 0) in vec4 position;

void main() {
    gl_Position = position;
}

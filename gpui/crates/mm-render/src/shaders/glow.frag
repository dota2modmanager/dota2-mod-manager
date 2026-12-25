#version 450
// The game's bloom_blur, one way at a time: five looks between the pixels of a picture a quarter of the
// size. Compile with glslangValidator -V glow.frag -o glow.frag.spv
layout(location = 0) in vec2 at;
layout(location = 0) out vec4 color;
layout(set = 0, binding = 0) uniform sampler2D picture;
layout(push_constant) uniform Way { vec2 texel; };

const float OFF[3] = float[](0.0, 1.2768779993, 3.0962150097);
const float SHARE[3] = float[](0.3192240000, 0.3205609918, 0.0198270008);

void main() {
    color = texture(picture, at) * SHARE[0];
    for (int i = 1; i < 3; i++) {
        color += (texture(picture, at + texel * OFF[i]) + texture(picture, at - texel * OFF[i])) * SHARE[i];
    }
}

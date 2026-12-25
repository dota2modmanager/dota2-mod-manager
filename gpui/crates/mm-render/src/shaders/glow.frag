#version 450
// The game's particle_bloom_blur, one way at a time: seven looks between the pixels of a picture a
// quarter of the size. Compile with glslangValidator -V glow.frag -o glow.frag.spv
layout(location = 0) in vec2 at;
layout(location = 0) out vec4 color;
layout(set = 0, binding = 0) uniform sampler2D picture;
layout(push_constant) uniform Way { vec2 texel; };

const float OFF[4] = float[](0.0, 1.3799420595, 3.2417960167, 5.1423487663);
const float SHARE[4] = float[](0.2280050069, 0.3123250008, 0.0691850036, 0.0044869999);

void main() {
    color = texture(picture, at) * SHARE[0];
    for (int i = 1; i < 4; i++) {
        color += (texture(picture, at + texel * OFF[i]) + texture(picture, at - texel * OFF[i])) * SHARE[i];
    }
}

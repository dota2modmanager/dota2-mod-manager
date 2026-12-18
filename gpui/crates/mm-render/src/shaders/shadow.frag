#version 450
// What stops the sun's light, as how near the sun it lies: 1 - depth, 16 bits, the high byte in
// alpha (stored as it is) and the low in green (sRGB encoded on the way out, so it goes in linear).
// 0 everywhere is what nothing has been drawn on. In the picking modes (MapViewer::pick) the same
// four bytes carry the map's draw and its copy, or the distance in millimetres. Compile with
// glslangValidator -V shadow.frag -o shadow.frag.spv
layout(set = 0, binding = 0) uniform Sun {
    mat4 onto;
    vec4 mode;
} sun;

layout(set = 0, binding = 1) uniform Cut {
    // x: the alpha below which nothing is drawn, 0 for none; y: the material's alpha; z: the
    // map's draw it is, from 1; w: 1 for what lets light through, drawn only to be picked
    vec4 cut;
} cut;

layout(set = 0, binding = 2) uniform texture2D picture;
layout(set = 0, binding = 3) uniform sampler smoothly;

layout(location = 0) in vec2 in_uv;
layout(location = 1) flat in int in_copy;

layout(location = 0) out vec4 out_color;

float linear(float byte) {
    float v = byte / 255.0;
    return v <= 0.04045 ? v / 12.92 : pow((v + 0.055) / 1.055, 2.4);
}

vec4 bytes(uint v) {
    return vec4(linear(float((v >> 24) & 255u)), linear(float((v >> 16) & 255u)), linear(float((v >> 8) & 255u)), float(v & 255u) / 255.0);
}

void main() {
    if (sun.mode.x < 0.5 && cut.cut.w > 0.0) {
        discard;
    }
    if (cut.cut.x > 0.0 && texture(sampler2D(picture, smoothly), in_uv).a * cut.cut.y < cut.cut.x) {
        discard;
    }
    if (sun.mode.x > 1.5) {
        out_color = bytes(uint(clamp(1.0 / gl_FragCoord.w, 0.0, 4.0e6) * 1000.0));
        return;
    }
    if (sun.mode.x > 0.5) {
        out_color = bytes((uint(cut.cut.z) << 16) | uint(in_copy + 1));
        return;
    }
    float e = clamp(1.0 - gl_FragCoord.z, 0.0, 1.0) * 65535.0;
    float hi = floor(e / 256.0);
    out_color = vec4(0.0, linear(e - hi * 256.0), 0.0, hi / 255.0);
}

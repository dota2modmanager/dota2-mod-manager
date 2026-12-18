#version 450
// How far from the sun the nearest thing is, kept in 16 bits: the high byte in alpha, which the
// sRGB target stores as it is, the low in green, written so the sRGB encoding gives it back; one
// minus the depth, so where nothing was drawn (cleared to 0) nothing is in the way. A leaf's
// picture cuts the shadow as it cuts the leaf. Compile with
// glslangValidator -V shadow.frag -o shadow.frag.spv
layout(set = 0, binding = 1) uniform Cut {
    // x: the alpha below which nothing is drawn, 0 for none; y: the material's alpha
    vec4 cut;
} cut;

layout(set = 0, binding = 2) uniform texture2D picture;
layout(set = 0, binding = 3) uniform sampler smoothly;

layout(location = 0) in vec2 in_uv;

layout(location = 0) out vec4 out_color;

void main() {
    if (cut.cut.x > 0.0 && texture(sampler2D(picture, smoothly), in_uv).a * cut.cut.y < cut.cut.x) {
        discard;
    }
    float e = clamp(1.0 - gl_FragCoord.z, 0.0, 1.0) * 65535.0;
    float hi = floor(e / 256.0);
    float lo = (e - hi * 256.0) / 255.0;
    lo = lo <= 0.04045 ? lo / 12.92 : pow((lo + 0.055) / 1.055, 2.4);
    out_color = vec4(0.0, lo, 0.0, hi / 255.0);
}

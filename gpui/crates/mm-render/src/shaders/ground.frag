#version 450
// A terrain blend as the game's multiblend.vfx lays it (renderer/catalog/decor/map-ground.ts):
// each layer above the first comes in where its painted weight rises over the height in its
// picture's alpha, across a band as wide as the corner's softness, smoothstepped; each takes what
// the ones before it left, the first the rest. A layer's colour is its picture under one of two
// tints, picked by its channel of the tint mask; the whole under the corner's paint, lit and fogged
// as map.frag does. Compile with
// glslangValidator -V ground.frag -o ground.frag.spv
layout(set = 0, binding = 0) uniform View {
    mat4 onto;
    vec4 sun;
    vec4 eye;
    vec4 fog;
    vec4 fog_color;
} view;

layout(set = 0, binding = 1) uniform Ground {
    vec4 tint[4];
    vec4 tint_b[4];
    // x, y: the cosine and sine of the layer's turn; z: how many times its picture repeats a unit
    vec4 turn[4];
    // x: 1 where a tint mask picks between the two tints
    vec4 mask;
} ground;

layout(set = 0, binding = 2) uniform texture2D layer0;
layout(set = 0, binding = 3) uniform texture2D layer1;
layout(set = 0, binding = 4) uniform texture2D layer2;
layout(set = 0, binding = 5) uniform texture2D layer3;
layout(set = 0, binding = 6) uniform texture2D tint_mask;
layout(set = 0, binding = 7) uniform sampler smoothly;

layout(location = 0) in vec3 in_normal;
layout(location = 1) in vec2 in_uv;
layout(location = 2) in vec3 in_tint;
layout(location = 3) in vec3 in_world;
layout(location = 4) in vec4 in_blend;
layout(location = 5) in vec3 in_soft;
layout(location = 6) in vec3 in_paint;

layout(location = 0) out vec4 out_color;

float edge(float h, float b, float s) {
    float lo = max(h - s, 0.0);
    float hi = min(h + s, 1.0);
    return smoothstep(0.0, 1.0, clamp((b - lo) / max(hi - lo, 1e-4), 0.0, 1.0));
}

vec2 uv_of(int k) {
    vec4 t = ground.turn[k];
    return mat2(t.x, t.y, -t.y, t.x) * (in_uv - 0.5) * t.z + 0.5;
}

vec3 tinted(int k, vec2 uv, vec3 picture) {
    float pick = 1.0;
    if (ground.mask.x > 0.5) {
        pick = texture(sampler2D(tint_mask, smoothly), uv)[k];
    }
    return picture * mix(ground.tint_b[k].rgb, ground.tint[k].rgb, pick);
}

void main() {
    vec2 uv0 = uv_of(0), uv1 = uv_of(1), uv2 = uv_of(2), uv3 = uv_of(3);
    vec4 c0 = texture(sampler2D(layer0, smoothly), uv0);
    vec4 c1 = texture(sampler2D(layer1, smoothly), uv1);
    vec4 c2 = texture(sampler2D(layer2, smoothly), uv2);
    vec4 c3 = texture(sampler2D(layer3, smoothly), uv3);
    float rest = 1.0;
    float w1 = min(rest, edge(c1.a, in_blend.x, in_soft.x));
    rest -= w1;
    float w2 = min(rest, edge(c2.a, in_blend.y, in_soft.y));
    rest -= w2;
    float w3 = min(rest, edge(c3.a, in_blend.z, in_soft.z));
    rest -= w3;
    vec3 albedo = rest * tinted(0, uv0, c0.rgb) + w1 * tinted(1, uv1, c1.rgb) + w2 * tinted(2, uv2, c2.rgb)
        + w3 * tinted(3, uv3, c3.rgb);
    // the paint is sRGB, as the game's vertex shader reads it
    vec3 p = in_paint;
    vec3 paint = mix(p / 12.92, pow((p + 0.055) / 1.055, vec3(2.4)), step(0.04045, p));

    vec3 n = normalize(in_normal);
    vec3 toward_eye = view.eye.xyz - in_world;
    if (dot(n, toward_eye) < 0.0) {
        n = -n;
    }
    float sun = max(dot(n, view.sun.xyz), 0.0);
    float sky = 0.5 + 0.5 * n.y;
    vec3 light = view.sun.w * sun * vec3(1.0, 0.95, 0.85) + view.eye.w * mix(vec3(0.35, 0.33, 0.30), vec3(0.55, 0.6, 0.7), sky);
    vec3 color = albedo * paint * in_tint * light;
    float far = smoothstep(view.fog.x, view.fog.y, length(toward_eye));
    out_color = vec4(mix(color, view.fog_color.rgb, far * view.fog.z), 1.0);
}

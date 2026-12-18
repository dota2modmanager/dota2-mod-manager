#version 450
// The colour picture times the copy's tint, in the zone's light and fog (light.glsl). The answer
// is premultiplied by alpha. Compile with
// glslangValidator -V map.frag -o map.frag.spv
#extension GL_GOOGLE_include_directive : require

layout(set = 0, binding = 1) uniform Look {
    vec4 color;
    // x: the alpha below which nothing is drawn, 0 for none; y: 1 adds onto what is behind
    vec4 mode;
} look;

layout(set = 0, binding = 2) uniform texture2D picture;
layout(set = 0, binding = 3) uniform sampler smoothly;
layout(set = 0, binding = 4) uniform texture2D clouds;
layout(set = 0, binding = 5) uniform texture2D shadows;
layout(set = 0, binding = 6) uniform texture2D waters;

#include "light.glsl"

layout(location = 0) in vec3 in_normal;
layout(location = 1) in vec2 in_uv;
layout(location = 2) in vec3 in_tint;
layout(location = 3) in vec3 in_world;

layout(location = 0) out vec4 out_color;

void main() {
    vec4 albedo = texture(sampler2D(picture, smoothly), in_uv) * look.color;
    if (look.mode.x > 0.0 && albedo.a < look.mode.x) {
        discard;
    }
    vec3 n = normalize(in_normal);
    vec3 toward_eye = view.eye.xyz - in_world;
    // both sides of a leaf or a cloth are lit as the side the camera sees
    if (dot(n, toward_eye) < 0.0) {
        n = -n;
    }
    vec3 color = albedo.rgb * in_tint * world_light(n, in_world);
    float far = fog_at(length(toward_eye));
    if (look.mode.y > 0.5) {
        // what adds its light: the fog takes it away rather than painting it
        out_color = vec4(tonemap(color) * albedo.a * (1.0 - far), 0.0);
        return;
    }
    color = tonemap(mix(under_water(color, in_world), view.fog_color.rgb, far));
    if (look.mode.x > 0.0) {
        out_color = vec4(color, 1.0);
    } else {
        out_color = vec4(color * albedo.a, albedo.a);
    }
}

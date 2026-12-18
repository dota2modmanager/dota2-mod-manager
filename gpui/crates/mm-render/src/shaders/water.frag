#version 450
// The river's surface: the sun's shine on its waves, added onto the bed (light.glsl's under_water
// has tinted and clouded the bed already). The waves are the game's normal picture flowing
// (water_dota's F_FLOW_NORMALS, map-water.ts), along the map's flow picture where it has one.
// Compile with
// glslangValidator -V water.frag -o water.frag.spv
#extension GL_GOOGLE_include_directive : require

layout(set = 0, binding = 1) uniform Water {
    // bump, flow time scale, flow interval (seconds), flow scroll distance
    vec4 flow_nums;
    // noise scale, noise strength, one over the normal picture's size (inches), the fade's power
    vec4 wave_nums;
    // rgb: the reflection colour (linear); w: its power
    vec4 reflection;
    // xyz: the material's reflection direction (the game's axes); w: 1 with the map's flow picture
    vec4 reflection_dir;
    // xy: the material's own flow, without the map's
    vec4 flow;
} water;

layout(set = 0, binding = 2) uniform texture2D normals;
layout(set = 0, binding = 3) uniform sampler smoothly;
layout(set = 0, binding = 4) uniform texture2D clouds;
layout(set = 0, binding = 5) uniform texture2D shadows;
layout(set = 0, binding = 6) uniform texture2D waters;
layout(set = 0, binding = 7) uniform texture2D noise;
layout(set = 0, binding = 8) uniform texture2D flow_map;

#include "light.glsl"

layout(location = 0) in vec3 in_normal;
layout(location = 1) in vec2 in_uv;
layout(location = 2) in vec3 in_tint;
layout(location = 3) in vec3 in_world;

layout(location = 0) out vec4 out_color;

const float INCH = 0.0254;
// inches across the map's flow picture (1184 pixels of 16)
const float FLOW_SPAN = 18944.0;

void main() {
    // the game's axes: east, north, up
    vec3 p = in_world.zxy;
    vec3 eye = view.eye.zxy;
    vec2 at = vec2(p.x, -p.y) / INCH;
    vec2 flow = water.reflection_dir.w > 0.5
        ? texture(sampler2D(flow_map, smoothly), clamp(0.5 + p.xy / INCH / FLOW_SPAN, 0.0, 1.0)).xy * 2.0 - 1.0
        : water.flow.xy;
    vec2 scroll = flow * water.flow_nums.w;
    float t = water.flow_nums.y * view.water.y / (2.0 * water.flow_nums.z)
        + texture(sampler2D(noise, smoothly), at * water.wave_nums.x).y * water.wave_nums.y;
    vec2 base = at * water.wave_nums.z;
    float a = t + 0.5;
    float fa = fract(a);
    float fb = fract(t);
    vec2 pa = texture(sampler2D(normals, smoothly), base + floor(a) * 0.311 + 0.5 + fa * scroll).xy;
    vec2 pb = texture(sampler2D(normals, smoothly), base + floor(t) * 0.311 + fb * scroll).xy;
    vec2 bend = (pb * pow(abs(2.0 * fa - 1.0), water.wave_nums.w) + pa * pow(abs(2.0 * fb - 1.0), water.wave_nums.w)) * 2.0 - 1.0;
    bend *= (dot(flow, flow) + 0.1) * water.flow_nums.x;
    if (dot(bend, bend) > 1.0) {
        bend = normalize(bend);
    }
    vec3 n = vec3(bend, sqrt(max(1.0 - dot(bend, bend), 0.0)));

    vec3 ray = p - eye;
    vec3 v = normalize(ray);
    vec3 r = 2.0 * dot(v, n) * n - v;
    float shine = pow(clamp(dot(water.reflection_dir.xyz, r), 0.0, 1.0), water.reflection.w);
    vec3 own = water.reflection.rgb * view.spec.rgb;
    vec3 c = mix(own * view.sun.rgb, own, clamp(view.spec.w, 0.0, 1.0)) * shine;
    out_color = vec4(tonemap(c) * (1.0 - fog_at(length(ray))), 0.0);
}

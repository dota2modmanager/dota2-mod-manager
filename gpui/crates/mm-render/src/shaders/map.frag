#version 450
// The colour picture times the copy's tint, in the zone's light and fog (light.glsl). The answer
// is premultiplied by alpha. Compile with
// glslangValidator -V map.frag -o map.frag.spv
#extension GL_GOOGLE_include_directive : require

layout(set = 0, binding = 1) uniform Look {
    vec4 color;
    // x: the alpha below which nothing is drawn, 0 for none; y: 1 adds onto what is behind;
    // z: 1 a glow (map.rs Glow), 2 tinted by a mask (map.rs TintMask),
    // 3 a lawn's card; w: the glow's fade power as
    // it turns from the camera
    vec4 mode;
    // a glow's: xy its UVs a second at full speed, z its opacity, w 1 when the world lights it;
    // a masked tint's: rgb g_vColorTint
    vec4 glow;
    // a masked tint's: rgb g_vColorTint2
    vec4 tint2;
} look;

layout(set = 0, binding = 2) uniform texture2D picture;
layout(set = 0, binding = 3) uniform sampler smoothly;
layout(set = 0, binding = 4) uniform texture2D clouds;
layout(set = 0, binding = 5) uniform texture2D shadows;
layout(set = 0, binding = 6) uniform texture2D waters;
// a glow's colour picture, or a prop's tint mask
layout(set = 0, binding = 7) uniform texture2D glow_colour;

#include "light.glsl"

layout(location = 0) in vec3 in_normal;
layout(location = 1) in vec2 in_uv;
layout(location = 2) in vec4 in_tint;
layout(location = 3) in vec3 in_world;

layout(location = 0) out vec4 out_color;

void main() {
    vec4 albedo = texture(sampler2D(picture, smoothly), in_uv) * look.color;
    if (look.mode.z > 0.5 && look.mode.z < 1.5) {
        // the picture is the scroll's: green the speed, alpha the opacity; under F_SCROLL_UV 2
        // (tint2.x) the opacity is read where the colour is, so it flows with it
        vec4 trans = texture(sampler2D(picture, smoothly), in_uv);
        vec2 moved = in_uv + look.glow.xy * trans.g * view.water.y;
        vec3 colour = texture(sampler2D(glow_colour, smoothly), moved).rgb;
        float opacity = look.tint2.x > 0.5 ? texture(sampler2D(picture, smoothly), moved).a : trans.a;
        albedo = vec4(colour * look.color.rgb, opacity * look.glow.z);
    }
    // a shader that writes the sample mask anywhere must write it everywhere: unwritten it is undefined
    gl_SampleMask[0] = -1;
    if (look.mode.x > 0.0) {
        // Alpha to coverage by hand. A plain cut left the leaves' edges a pixel's yes or no, which
        // crawled as the camera moved, worst zoomed out. The cut's edge, sharpened to about a pixel
        // by the alpha's own slope, takes 0 to 4 of the pixel's samples, turned by the pixel so
        // overlapping leaves do not take the same ones. The colour's alpha stays as it was.
        float edge = (albedo.a - look.mode.x) / max(fwidth(albedo.a), 1e-4) + 0.5;
        int n = int(clamp(edge, 0.0, 1.0) * 4.0 + 0.5);
        if (n == 0) {
            discard;
        }
        int r = (int(gl_FragCoord.x) + 2 * int(gl_FragCoord.y)) & 3;
        int m = (1 << n) - 1;
        gl_SampleMask[0] = ((m << r) | (m >> (4 - r))) & 15;
    }
    vec3 n = normalize(in_normal);
    vec3 toward_eye = view.eye.xyz - in_world;
    // both sides of a leaf or a cloth are lit as the side the camera sees
    if (dot(n, toward_eye) < 0.0) {
        n = -n;
    }
    vec3 tint = in_tint.rgb;
    if (look.mode.z > 1.5 && look.mode.z < 2.5) {
        tint = mix(look.tint2.rgb, look.glow.rgb * in_tint.rgb, texture(sampler2D(glow_colour, smoothly), in_uv).g);
    }
    vec3 color = albedo.rgb * tint;
    bool glows = look.mode.z > 0.5 && look.mode.z < 1.5;
    // a vertex's painted alpha (F_PAINT_VERTEX_COLORS) fades what adds its light; a solid part keeps
    // its alpha for its own cut-out
    if (glows || look.mode.y > 0.5) {
        albedo.a *= in_tint.a;
    }
    if (!glows || look.glow.w > 0.5) {
        color *= world_light(n, in_world);
    }
    if (glows && look.mode.w > 0.0) {
        vec3 forward = normalize(in_world - view.eye.xyz);
        albedo.a *= pow(abs(dot(normalize(in_normal), forward)), look.mode.w);
    }
    if (look.mode.z > 2.5) {
        // a lawn is gone from 2000 to 3000 inches away
        albedo.a *= 1.0 - clamp((length(toward_eye) / 0.0254 - 2000.0) / 1000.0, 0.0, 1.0);
    }
    float far = fog_at(length(toward_eye));
    if (look.mode.y > 0.5) {
        // what adds its light: the fog takes it away rather than painting it
        out_color = vec4(tonemap(under_water_added(color, in_world)) * albedo.a * (1.0 - far), 0.0);
        return;
    }
    color = tonemap(mix(under_water(color, in_world), view.fog_color.rgb, far));
    if (look.mode.x > 0.0) {
        out_color = vec4(color, 1.0);
    } else {
        out_color = vec4(color * albedo.a, albedo.a);
    }
}

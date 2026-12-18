#version 450
// The colour picture times the copy's tint, lit by the sun and the sky, into the camera's fog.
// The answer is premultiplied by alpha. Compile with
// glslangValidator -V map.frag -o map.frag.spv
layout(set = 0, binding = 0) uniform View {
    mat4 onto;
    vec4 sun;
    vec4 eye;
    vec4 fog;
    vec4 fog_color;
} view;

layout(set = 0, binding = 1) uniform Look {
    vec4 color;
    // x: the alpha below which nothing is drawn, 0 for none; y: 1 adds onto what is behind
    vec4 mode;
} look;

layout(set = 0, binding = 2) uniform texture2D picture;
layout(set = 0, binding = 3) uniform sampler smoothly;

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
    float sun = max(dot(n, view.sun.xyz), 0.0);
    float sky = 0.5 + 0.5 * n.y;
    vec3 light = view.sun.w * sun * vec3(1.0, 0.95, 0.85) + view.eye.w * mix(vec3(0.35, 0.33, 0.30), vec3(0.55, 0.6, 0.7), sky);
    vec3 color = albedo.rgb * in_tint * light;
    float far = smoothstep(view.fog.x, view.fog.y, length(toward_eye));
    color = mix(color, view.fog_color.rgb, far * view.fog.z);
    if (look.mode.y > 0.5) {
        out_color = vec4(color * albedo.a * (1.0 - far), 0.0);
    } else if (look.mode.x > 0.0) {
        out_color = vec4(color, 1.0);
    } else {
        out_color = vec4(color * albedo.a, albedo.a);
    }
}

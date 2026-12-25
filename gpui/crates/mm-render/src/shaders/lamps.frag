#version 450
// The small lights of the effects on what they stand by, over the picture drawn so far, as the game's
// deferred_local_light.vfx has them: the colour of the thing, its smooth normal and no shine. Compile
// with glslangValidator -V lamps.frag -o lamps.frag.spv, and what the pedestals are made of, whose vertex
// shader hands on the same things in other places, with -DSIMPLE -o lamps_simple.frag.spv
layout(location = 0) in vec2 uv;
layout(location = 2) in vec3 normal;
#ifdef SIMPLE
layout(location = 1) in vec3 at;
layout(location = 3) in vec4 tint;
#else
layout(location = 4) in vec4 tint;
layout(location = 5) in vec3 at;
#endif
layout(location = 0) out vec4 color;

struct Lamp {
    vec4 place; // and how far it reaches
    vec4 color; // and over what part of that it fades
};
layout(set = 1, binding = 0) uniform Thing { float least_alpha; };
layout(set = 1, binding = 1) uniform Lamps { ivec4 count; Lamp lamps[32]; };
layout(set = 1, binding = 16) uniform sampler between;
layout(set = 1, binding = 30) uniform texture2D paint;

void main() {
    vec4 own = texture(sampler2D(paint, between), uv);
    if (own.a < least_alpha) discard;
    vec3 side = normalize(normal), sum = vec3(0.0);
    for (int i = 0; i < count.x; i++) {
        vec3 way = lamps[i].place.xyz - at;
        float far = length(way), reach = lamps[i].place.w;
        float left = smoothstep(0.0, lamps[i].color.w, (reach - far) / reach);
        sum += lamps[i].color.rgb * left * max(dot(side, way / max(far, 0.001)), 0.0);
    }
    color = vec4(own.rgb * tint.rgb * sum, 0.0);
}

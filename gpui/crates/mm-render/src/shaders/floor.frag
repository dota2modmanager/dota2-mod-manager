#version 450
// What the effects throw on the floor (`C_OP_RenderProjected`), over the floor drawn so far, as the game's
// projected_dota.vfx has it: a box round the particle, its picture laid from above on what is inside. Compile
// with glslangValidator -V floor.frag -o floor.frag.spv. The fields are those of the pedestals' vertex shader.
layout(location = 1) in vec3 at;
layout(location = 2) in vec3 normal;
layout(location = 0) out vec4 color;

struct Spot {
    vec4 place; // and half its side
    vec4 turn; // cosine and sine, then how far down and up it reaches
    vec4 color;
};
layout(set = 1, binding = 0) uniform Spots {
    ivec4 count; // then whether it is added, turned over
    vec4 slope; // where a slope starts to lose it, and over how much; no loss when that is 0
    Spot spots[16];
};
layout(set = 1, binding = 16) uniform sampler between;
layout(set = 1, binding = 30) uniform texture2D paint;

void main() {
    float left = 1.0;
    if (slope.y > 0.0) left = 1.0 - clamp((1.0 - normalize(normal).z - slope.x) / slope.y, 0.0, 1.0);
    vec4 sum = vec4(0.0);
    for (int i = 0; i < count.x; i++) {
        vec3 way = at - spots[i].place.xyz;
        vec2 turn = spots[i].turn.xy;
        vec2 own = vec2(dot(way.xy, turn), dot(way.xy, vec2(-turn.y, turn.x))) / (2.0 * spots[i].place.w) + 0.5;
        vec2 uv = vec2(count.z != 0 ? 1.0 - own.x : own.x, 1.0 - own.y);
        vec4 one = texture(sampler2D(paint, between), uv) * spots[i].color;
        bool inside = all(greaterThanEqual(own, vec2(0.0))) && all(lessThanEqual(own, vec2(1.0)))
            && way.z >= spots[i].turn.z && way.z <= spots[i].turn.w;
        float a = inside ? clamp(one.a * left, 0.0, 1.0) : 0.0;
        sum = count.y != 0 ? sum + vec4(one.rgb * a, 0.0) : vec4(one.rgb * a, a) + sum * (1.0 - a);
    }
    color = sum;
}

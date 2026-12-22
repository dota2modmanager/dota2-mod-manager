#version 450
// The backdrop once more, over the scene, where the game's page lets the scene go. Compile with
// glslangValidator -V fade.frag -o fade.frag.spv
layout(location = 0) in vec2 at;
layout(location = 0) out vec4 color;
layout(set = 1, binding = 0) uniform texture2D picture;
layout(set = 1, binding = 1) uniform sampler between;
layout(set = 1, binding = 2) uniform texture2D mask;
// from a point of the stage to the one of the mask: how many times, then how far
layout(set = 1, binding = 3) uniform Place { vec4 place; };

void main() {
    float seen = texture(sampler2D(mask, between), at * place.xy + place.zw).a;
    // as in backdrop.frag
    float stage = abs(dFdy(at.y) / dFdx(at.x));
    vec2 size = vec2(textureSize(sampler2D(picture, between), 0));
    float own = size.x / size.y;
    vec2 part = stage > own ? vec2(1.0, own / stage) : vec2(stage / own, 1.0);
    vec3 c = texture(sampler2D(picture, between), (at - 0.5) * part + 0.5).rgb;
    float noise = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715)))) - 0.5;
    vec3 one = 2.2 * pow(max(c, vec3(0.0003)), vec3(0.545)) / 255.0;
    color = vec4(max(c + noise * one, 0.0), 1.0 - seen);
}

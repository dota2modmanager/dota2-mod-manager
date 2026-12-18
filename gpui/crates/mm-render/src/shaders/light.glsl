// The map's world light, shared by map.frag and ground.frag (map_light.rs has the formula): the
// zone's sun under the clouds and the shadows, its sky's light and its shadow's, the fog, the
// game's tonemap, the river over its bed. Before including it a shader declares `clouds`, `shadows`
// and `waters` (texture2Ds) and `smoothly` (a sampler).

layout(set = 0, binding = 0) uniform View {
    mat4 onto;
    // the scene onto the sun's shadow map (map.rs Shadows)
    mat4 sun_onto;
    // x: 1 with the shadow map; y: its texels a side; z: the depth a point must be past to be in
    // shadow; w: how far along its normal a point is moved before it is looked up, in metres
    vec4 shadow;
    // xyz: toward the sun; w: how much the clouds take of the sky's light
    vec4 sun_dir;
    // rgb: the sun's light; w: 1 where the map has clouds
    vec4 sun;
    // xyz: where the sky's light comes from; w: the metres one picture of the clouds covers
    vec4 ambient_dir;
    vec4 ambient;
    vec4 shade_up;
    vec4 shade_down;
    vec4 eye;
    // start, end, exponent, the most it covers
    vec4 fog;
    vec4 fog_color;
    // the two layers of clouds' offsets, in pictures
    vec4 clouds;
    // x: one over how deep the river's murk turns full, per metre, 0 for a map without water;
    // y: the seconds the waves have run
    vec4 water;
    // the bed seen through the water, tinted as deep as it lies (g_vRefractionTint, linear)
    vec4 water_tint;
    // the murk the deep bed turns to: the water's fog colour in the zone's shadow colour
    vec4 murk;
    // the water's heights' picture over the map: xy where it starts (the scene's x and z), zw one
    // over its size, in metres
    vec4 water_box;
    // rgb: the zone's specular colour; w: how little of it the sun's colour takes (0: all)
    vec4 spec;
    // x: how many of the map's small lights follow (map.rs LOCAL at most)
    vec4 locals;
    // each small light: xyz where it stands, w how far it reaches, in metres; its colour × intensity
    vec4 local_at[48];
    vec4 local_colour[48];
} view;

// The clouds' shadow: the global light's picture cast down the sun's way in two layers that drift,
// the darker of the two. In the game's axes (east, north, up = the scene's z, x, y) the game shifts
// a point along the sun by its north, not its height (RenderDoc 2026-11-27, map-light.ts).
float cloud_shade(vec3 world) {
    if (view.sun.w < 0.5) {
        return 1.0;
    }
    vec3 p = world.zxy;
    vec3 l = -view.sun_dir.zxy;
    vec4 uv = (p.xy + l.xy * p.y).xyxy / view.ambient_dir.w + view.clouds;
    float a = texture(sampler2D(clouds, smoothly), uv.xy).r;
    float b = texture(sampler2D(clouds, smoothly), uv.zw).g;
    return clamp(min(a, b), 0.0, 1.0);
}

// Whether the sun reaches the point: its 4 by 4 texels of the shadow map, each in shadow or not,
// weighed as a 3 by 3 filter slid by the point's place between them.
float sun_shadow(vec3 world, vec3 n) {
    if (view.shadow.x < 0.5) {
        return 1.0;
    }
    vec4 c = view.sun_onto * vec4(world + n * view.shadow.w, 1.0);
    vec2 uv = vec2(c.x, -c.y) * 0.5 + 0.5;
    if (any(lessThan(uv, vec2(0.0))) || any(greaterThan(uv, vec2(1.0)))) {
        return 1.0;
    }
    float d = c.z - view.shadow.z;
    float size = view.shadow.y;
    vec2 t = uv * size - 0.5;
    ivec2 base = ivec2(floor(t)) - 1;
    vec2 f = fract(t);
    float lit = 0.0;
    for (int y = 0; y < 4; y++) {
        float wy = y == 0 ? 1.0 - f.y : (y == 3 ? f.y : 1.0);
        for (int x = 0; x < 4; x++) {
            float wx = x == 0 ? 1.0 - f.x : (x == 3 ? f.x : 1.0);
            ivec2 at = clamp(base + ivec2(x, y), ivec2(0), ivec2(int(size) - 1));
            vec4 texel = texelFetch(sampler2D(shadows, smoothly), at, 0);
            float nearest = 1.0 - (round(texel.a * 255.0) * 256.0 + round(texel.g * 255.0)) / 65535.0;
            lit += wx * wy * (d <= nearest ? 1.0 : 0.0);
        }
    }
    return lit / 9.0;
}

vec3 world_light(vec3 n, vec3 world) {
    float shade = cloud_shade(world) * sun_shadow(world, n);
    float sun = clamp(dot(n, view.sun_dir.xyz), 0.0, 1.0) * shade;
    vec3 sky = clamp(dot(n, view.ambient_dir.xyz), 0.0, 1.0) * view.ambient.rgb * (1.0 + view.sun_dir.w * (shade - 1.0));
    vec3 light = sun * view.sun.rgb + sky + (1.0 - sun) * mix(view.shade_down.rgb, view.shade_up.rgb, n.y * 0.5 + 0.5);
    // the map's small lights (deferred_local_light.vfx, map-light.ts): each added over what it
    // reaches, start_falloff 0.5
    int count = int(view.locals.x);
    for (int i = 0; i < count; i++) {
        vec3 to = view.local_at[i].xyz - world;
        float far = length(to);
        float reach = clamp((view.local_at[i].w - far) / view.local_at[i].w / 0.5, 0.0, 1.0);
        light += clamp(dot(n, to / max(far, 1e-4)), 0.0, 1.0) * reach * reach * (3.0 - 2.0 * reach) * view.local_colour[i].rgb;
    }
    return light;
}

float fog_at(float far) {
    float t = clamp((far - view.fog.x) / max(view.fog.y - view.fog.x, 1e-3), 0.0, 1.0);
    return min(pow(t, view.fog.z), view.fog.w);
}

// The game's tonemap (deferred_post_process.vfx with D_TONEMAP): the darks and mid-tones kept near
// where they are, anything over about 0.85 run to white.
vec3 tonemap(vec3 c) {
    vec3 x = 0.6 * c;
    return clamp(x * (c * 9.48 + 2.12) / (x * (c * 0.72 + 5.92) + 1.9), 0.0, 1.0);
}

// The heights' picture's range (map.rs LOWEST and HIGHEST), in metres.
const float WATER_LOW = -10.0;
const float WATER_SPAN = 55.0;

// The river's bed as the game's water shows it (map-water.ts): tinted as deep as it lies under the
// water's plane, then gone into the murk. The plane's height is the water's heights' picture's
// where the point lies; 0 there is no water.
// How deep under the water a point lies, 0 above it to 1 lost in its murk.
float water_depth(vec3 world) {
    if (view.water.x <= 0.0) {
        return 0.0;
    }
    vec2 uv = (world.xz - view.water_box.xy) * view.water_box.zw;
    if (any(lessThan(uv, vec2(0.0))) || any(greaterThanEqual(uv, vec2(1.0)))) {
        return 0.0;
    }
    vec4 h = texelFetch(sampler2D(waters, smoothly), ivec2(uv * vec2(textureSize(sampler2D(waters, smoothly), 0))), 0);
    float e = round(h.r * 255.0) * 256.0 + round(h.g * 255.0);
    if (e < 0.5) {
        return 0.0;
    }
    return clamp((WATER_LOW + e / 65535.0 * WATER_SPAN - world.y) * view.water.x, 0.0, 1.0);
}

vec3 under_water(vec3 color, vec3 world) {
    float d = water_depth(world);
    color = mix(color, color * view.water_tint.rgb, clamp(3.5 * d, 0.0, 1.0));
    return mix(color, view.murk.rgb, d);
}

// The same for light added under the water (the river's flow streaks, riverflow.vmat, lie 8 to 15
// inches under its top): tinted as the bed is, and the murk over it takes the rest away rather
// than adding its own, which the bed behind already has.
vec3 under_water_added(vec3 color, vec3 world) {
    float d = water_depth(world);
    return mix(color, color * view.water_tint.rgb, clamp(3.5 * d, 0.0, 1.0)) * (1.0 - d);
}

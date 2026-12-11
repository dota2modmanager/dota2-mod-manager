// Dota's hero shader (hero.vfx, pixel shader of the forward mode, read from the game's compiled
// shader) on three's Phong, which only gives the colour texture, the normal map, skinning and the
// alpha test here. Textures: masks R detail, G self-illumination, B rim; specular R specular,
// G metalness, B tint by base colour; the normal's blue carries the specular exponent mask (its z
// is rebuilt); the fresnel warp gives rim (R) and specular (B) strength by the angle to the eye.
//   detail      = detail × tint × detail mask × blend, as F_DETAIL says (None, Add, Add Self Illum, Mod2X):
//   albedo      = colour + detail (Add), colour × mix(1, 2 × detail, detail mask × blend) (Mod2X), or colour
//   diffuse     = half-Lambert key light (or the diffuse warp's ramp of it, where its mask says) × shadow
//                 + directional ambient + shadow colour in shadow
//   specular    = N·L × (L·R)^(exponent mask × exponent) × light × scale × specular mask
//                 × mix(colour, specular colour, tint mask) × max(fresnel B, metalness)
//   lit         = mix(albedo × diffuse + specular, specular, metalness)
//                 + rim mask × rim colour × ambient colour × rim scale × max(N·up, 0) × fresnel R
//               + cube map (F_SPECULAR_CUBE_MAP) of the reflection × scale × specular mask (or metalness),
//                 off a non-metal only at grazing angles (fresnel B), as Viper's wings and Marci's cloth look
//                 × mix(1, colour, max(tint mask, metalness)) — a metal reflects in its own colour
//   out         = mix(lit, albedo, self-illumination) + detail (Add Self Illum: the scrolling fire of
//                 Terrorblade's items, in his gem's colour over the colour's own, lit)
import * as THREE from 'three';

const BLACK = new THREE.DataTexture(new Uint8Array([0, 0, 0, 255]), 1, 1); BLACK.needsUpdate = true;
const GREY = new THREE.DataTexture(new Uint8Array([128, 128, 255, 255]), 1, 1); GREY.needsUpdate = true;
// F_DETAIL's blends of the detail into the albedo, and what the pixel then is (by mode; other shaders'
// modes past Mod2X blend as Add with the detail's alpha as self-illumination, as before).
const DETAIL_ALBEDO = ['vec3 heroAlbedo = heroBase;', 'vec3 heroAlbedo = heroBase + heroDetailColor * heroDetail;', 'vec3 heroAlbedo = heroBase;',
  'vec3 heroAlbedo = heroBase * mix(vec3(1.0), 2.0 * heroDetailColor, clamp(heroDetail, 0.0, 1.0));'];
const DETAIL_OUT = ['outgoingLight = mix(heroLit, heroAlbedo, heroMasks.g);', 'outgoingLight = mix(heroLit, heroAlbedo, heroMasks.g);',
  'outgoingLight = mix(heroLit, heroAlbedo, heroMasks.g) + heroDetailColor * heroDetail;', 'outgoingLight = mix(heroLit, heroAlbedo, heroMasks.g);'];
const srgb = (c) => new THREE.Color().setRGB(...c, THREE.SRGBColorSpace);

// The game's axes from the scene's (glTF), for looking up the cube maps, which are in the game's.
const TO_SOURCE = new THREE.Matrix3().setFromMatrix4(new THREE.Matrix4().makeRotationFromEuler(new THREE.Euler(-Math.PI / 2, 0, -Math.PI / 2, 'YXZ')).invert());

// m: a material of hero.json; texture(file, srgb) loads one of its textures, cube(file) a cube map
// from its strip of faces; time and light are uniforms shared by every material of the scene.
export function heroMaterial(m, texture, time, light, cube = null) {
  const material = new THREE.MeshPhongMaterial({
    map: m.color ? texture(m.color, true) : null, normalMap: m.normal ? texture(m.normal) : null,
    alphaMap: m.opacity ? texture(m.opacity) : null, alphaTest: m.alphaTest || 0, transparent: !!(m.translucent || m.additive || m.opacity && !m.alphaTest), depthWrite: !(m.translucent || m.additive || m.opacity && !m.alphaTest), side: THREE.DoubleSide,
  });
  // Compatibility for existing glTF PBR color factors.
  if (m.baseColor?.length >= 3) { material.color.setRGB(...m.baseColor.slice(0, 3)); material.opacity = m.baseColor[3] ?? 1; }
  // F_ENABLE_CLOAK: a cloaked body is not drawn (the game only bends what is behind it), a partly
  // cloaked one fades by its factor.
  if (m.cloak >= 1) material.visible = false;
  else if (m.cloak > 0) Object.assign(material, { transparent: true, opacity: 1 - m.cloak, depthWrite: false });
  // F_ADDITIVE_BLEND: glow layers (weapons, wings, Visage's spectral body) add to what lies behind.
  // The canvas is see-through (the page shows behind it): adding light must not add alpha too, or
  // a glow's dark edges turn the page behind them into the scene's black (Terrorblade's sword planes
  // as dark stars).
  if (m.additive) Object.assign(material, { blending: THREE.CustomBlending, blendEquation: THREE.AddEquation, blendSrc: THREE.SrcAlphaFactor, blendDst: THREE.OneFactor, blendSrcAlpha: THREE.ZeroFactor, blendDstAlpha: THREE.OneFactor });
  const uniforms = {
    ...light, tExponent: { value: m.exponent ? texture(m.exponent) : BLACK }, tMasks: { value: m.masks ? texture(m.masks) : BLACK }, tSpec: { value: m.specular ? texture(m.specular) : BLACK },
    tDetail: { value: m.detail ? texture(m.detail, true) : BLACK }, tFresnel: { value: m.fresnel ? texture(m.fresnel) : GREY }, uTime: time,
    uDetailScale: { value: new THREE.Vector2(...(m.detailScale?.length === 2 ? m.detailScale : [1, 1])) }, uDetailScroll: { value: new THREE.Vector2(...(m.detailScroll || [0, 0])) },
    uDetailBlend: { value: m.detailMode ? m.detailBlend ?? 1 : 0 }, uDetailTint: { value: srgb(m.detailTint || [1, 1, 1]) },
    uRimColor: { value: srgb(m.rimColor?.length === 3 ? m.rimColor : [1, 1, 1]).multiplyScalar(m.rimScale ?? 0) }, uSpecColor: { value: srgb(m.specColor?.length === 3 ? m.specColor : [1, 1, 1]) },
    uSpecExponent: { value: m.specExponent ?? 16 }, uSpecScale: { value: m.specScale ?? 1 },
    tDiffuseWarp: { value: m.diffuseWarp ? texture(m.diffuseWarp) : BLACK }, uDiffuseWarp: { value: m.diffuseWarp ? 1 : 0 },
    tCube: { value: m.cube && cube ? cube(m.cube) : null }, uCubeScale: { value: m.cubeScale ?? 0 }, uToSource: { value: TO_SOURCE },
    // the event creeps' crystal shader: g_vColorTint where the tint mask says, and the hue running
    // along the lookup's colours (tintCycle: speed, by the angle to the eye, only in the mask)
    tTintMask: { value: m.tintMask ? texture(m.tintMask) : BLACK }, uTint: { value: srgb(m.tint?.length === 3 ? m.tint : [1, 1, 1]) },
    tTintLookup: { value: m.tintLookup ? texture(m.tintLookup, true) : BLACK }, uTintCycle: { value: new THREE.Vector3(...(m.tintCycle?.length === 3 ? m.tintCycle : [0, 0, 0])) },
    // hero.vfx's "blend to full": each mask is at least its g_fl*BlendToFull (heroMasks, then heroSpec order)
    uFull1: { value: new THREE.Vector4(...(m.blendToFull?.length === 8 ? m.blendToFull.slice(0, 4) : [0, 0, 0, 0])) },
    uFull2: { value: new THREE.Vector4(...(m.blendToFull?.length === 8 ? m.blendToFull.slice(4) : [0, 0, 0, 0])) },
  };
  // The builder can inherit a prismatic color onto a cosmetic whose glow
  // is painted in the base texture rather than linked to $GemColor.
  const bakedGlow = !!m.previewLighting && !m.detailGem && !m.specGem && !!(m.masks || m.additive);
  uniforms.uGlowTint = { value: new THREE.Color(1, 1, 1) };
  uniforms.uGlowMix = { value: 0 };
  const useCube = !!(m.cube && cube);
  // Missing environment lighting must not make the reflective parts black.
  const missingReflection = m.previewLighting && m.expectsReflectionCube;
  uniforms.uMetalness = { value: useCube ? 1 : m.metalnessWithoutCube ?? (missingReflection ? 0.45 : 1) };
  uniforms.uPreviewLighting = { value: m.previewLighting ? 1 : 0 };
  material.customProgramCacheKey = () => JSON.stringify([!!m.color, !!m.exponent, !!m.normal, m.detailMode, useCube, !!m.cubeByMetalness, !!m.unlit, bakedGlow, !!m.workshopMasks, !!m.selfIllum, !!m.masks, !!m.specular, !!(m.tint && m.tintMask), !!(m.tintCycle && m.tintLookup)]);
  material.userData.hero = uniforms;
  // The hero's prismatic gem colours the detail (and the specular) of the materials that read it;
  // without one they take their own colour back. hex: '#rrggbb' or null.
  if (m.detailGem || m.specGem || bakedGlow) material.userData.gem = (hex, blend = 1) => {
    const c = hex ? new THREE.Color(hex) : null;
    if (m.detailGem) uniforms.uDetailTint.value.lerp(c || srgb(m.detailTint || [1, 1, 1]), blend);
    if (m.specGem) uniforms.uSpecColor.value.lerp(c || srgb(m.specGem), blend);
    if (bakedGlow) {
      if (c) {
        c.multiplyScalar(1 / Math.max(c.r, c.g, c.b, 0.0001));
        if (uniforms.uGlowMix.value === 0) uniforms.uGlowTint.value.copy(c);
        else uniforms.uGlowTint.value.lerp(c, blend);
      }
      uniforms.uGlowMix.value = THREE.MathUtils.lerp(uniforms.uGlowMix.value, c ? 1 : 0, blend);
      if (!c && uniforms.uGlowMix.value < 0.001) uniforms.uGlowMix.value = 0;
    }
  };
  if (m.specGem) uniforms.uSpecColor.value.copy(srgb(m.specGem));
  // The recolour window paints the colour texture the way its build will (paint_recipe.rs): each
  // pixel by the zones its own colour is in, softly at their borders (paintWeights), a tone per zone
  // [h, s, v, mode] (mode 0 off, 1 tint, 2 hue only, 3 whole, 4 rainbow, 5 gradient map to the
  // zone's light colour; 8 more where the zone asked for it, greys too) and a material per zone
  // [metalness, gloss, shine, rim] in 0-1, -1 for the material's own, and the detail's strength
  // (its mask) per zone the same way.
  // mode 0 until a paint comes: a material no paint reaches (a particle's model) keeps its colour
  uniforms.uPaintTone = { value: Array.from({ length: 9 }, () => new THREE.Vector4(0, 0, 0, 0)) };
  uniforms.uPaintTo = { value: Array.from({ length: 9 }, () => new THREE.Vector4(0, 0, 0, 0.5)) };
  uniforms.uPaintMat = { value: Array.from({ length: 9 }, () => new THREE.Vector4(-1, -1, -1, -1)) };
  uniforms.uPaintDetail = { value: Array.from({ length: 9 }, () => -1) };
  uniforms.uPaintDark = { value: Array.from({ length: 9 }, () => new THREE.Vector3(0, 0, 0)) };
  uniforms.tHandPaint = { value: null };
  uniforms.uHandOn = { value: 0 };
  let hand = null;
  const drawn = (url) => {
    if (url !== hand) {
      hand = url;
      // the drawing before stays up until the new one is read, so a stroke does not blink
      if (!url) { uniforms.tHandPaint.value?.dispose(); uniforms.tHandPaint.value = null; }
      else new THREE.TextureLoader().load(url, (t) => {
        if (url !== hand) return t.dispose();
        uniforms.tHandPaint.value?.dispose();
        // as the glTF's own textures: not flipped, its bytes as they are
        t.flipY = false; t.wrapS = t.wrapT = THREE.RepeatWrapping;
        uniforms.tHandPaint.value = t;
      });
    }
    uniforms.uHandOn.value = uniforms.tHandPaint.value ? 1 : 0;
  };
  material.userData.paint = (p) => {
    drawn(p?.art ?? null);
    for (let z = 0; z < 9; z++) {
      const t = p?.tones?.[z], m = p?.mats?.[z];
      if (t) uniforms.uPaintTone.value[z].set(t[0], t[1], t[2], t[3]); else uniforms.uPaintTone.value[z].set(0, 0, 0, 0);
      if (m) uniforms.uPaintMat.value[z].set(m[0], m[1], m[2], m[3]); else uniforms.uPaintMat.value[z].set(-1, -1, -1, -1);
      uniforms.uPaintDetail.value[z] = m?.[4] ?? -1;
      const to = p?.tos?.[z];
      uniforms.uPaintTo.value[z].set(to?.[0] ?? 0, to?.[1] ?? 0, to?.[2] ?? 0, to?.[3] ?? 0.5);
      const dark = p?.darks?.[z];
      uniforms.uPaintDark.value[z].set(dark?.[0] ?? 0, dark?.[1] ?? 0, dark?.[2] ?? 0);
    }
  };
  material.onBeforeCompile = (shader) => {
    Object.assign(shader.uniforms, uniforms);
    shader.fragmentShader = shader.fragmentShader
      .replace('#include <common>', `#include <common>
#define USE_PACKED_NORMALMAP
uniform sampler2D tExponent, tMasks, tSpec, tDetail, tFresnel, tDiffuseWarp; uniform float uTime, uDetailBlend, uSpecExponent, uSpecScale, uDiffuseWarp, uCubeScale; uniform vec2 uDetailScale, uDetailScroll;
uniform float uMetalness, uPreviewLighting;
uniform mat3 uToSource;${useCube ? '\nuniform samplerCube tCube;' : ''}
uniform float uGlowMix; uniform vec3 uGlowTint;
uniform sampler2D tHandPaint; uniform float uHandOn;
uniform vec4 uPaintTone[9], uPaintMat[9]; uniform float uPaintDetail[9]; uniform vec4 uPaintTo[9]; uniform vec3 uPaintDark[9];
uniform sampler2D tTintMask, tTintLookup; uniform vec3 uTint, uTintCycle;
vec3 paintHsv(vec3 c) {
  vec4 K = vec4(0.0, -1.0 / 3.0, 2.0 / 3.0, -1.0);
  vec4 p = mix(vec4(c.bg, K.wz), vec4(c.gb, K.xy), step(c.b, c.g));
  vec4 q = mix(vec4(p.xyw, c.r), vec4(c.r, p.yzx), step(p.x, c.r));
  float d = q.x - min(q.w, q.y);
  return vec3(abs(q.z + (q.w - q.y) / (6.0 * d + 1e-10)), d / (q.x + 1e-10), q.x);
}
vec3 paintRgb(vec3 c) {
  vec3 p = abs(fract(c.xxx + vec3(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - 3.0);
  return c.z * mix(vec3(1.0), clamp(p - 1.0, 0.0, 1.0), c.y);
}
// how much a pixel's own colour is in each zone, softly at the borders (paint_recipe.rs zone_weights)
void paintWeights(vec3 linear, out float w[9]) {
  vec3 hsv = paintHsv(pow(max(linear, vec3(0.0)), vec3(1.0 / 2.2)));
  float dark = 1.0 - smoothstep(0.15, 0.25, hsv.z);
  float grey = (1.0 - dark) * (1.0 - smoothstep(0.12, 0.24, hsv.y));
  float hue = 1.0 - dark - grey, h = hsv.x;
  float a0 = smoothstep(0.017, 0.067, h), a1 = smoothstep(0.085, 0.135, h), a2 = smoothstep(0.165, 0.215, h),
    a3 = smoothstep(0.425, 0.475, h), a4 = smoothstep(0.505, 0.555, h), a5 = smoothstep(0.695, 0.745, h), a6 = smoothstep(0.895, 0.945, h);
  w[0] = dark; w[1] = grey; w[2] = hue * (1.0 - a0 + a6); w[3] = hue * (a0 - a1); w[4] = hue * (a1 - a2);
  w[5] = hue * (a2 - a3); w[6] = hue * (a3 - a4); w[7] = hue * (a4 - a5); w[8] = hue * (a5 - a6);
}
vec3 studioPaint(vec3 linear, vec2 uv, int zone) {
  vec4 tone = uPaintTone[zone];
  if (tone.w < 0.5) return linear;
  bool forced = tone.w > 7.5;
  float mode = forced ? tone.w - 8.0 : tone.w;
  vec3 own = pow(max(linear, vec3(0.0)), vec3(1.0 / 2.2));
  if (mode > 5.5) {
    // a set in three colours (paint_recipe.rs trio_pixel): coloured pixels take the accent at
    // their own brightness, the rest go from the dark colour to the light one
    vec4 light = uPaintTo[zone];
    vec3 was = paintHsv(own);
    float coloured = smoothstep(0.22, 0.48, was.y) * smoothstep(0.04, 0.14, was.z);
    float lum = clamp((dot(own, vec3(0.299, 0.587, 0.114)) - (light.w - 0.35)) / 0.7, 0.0, 1.0);
    vec3 hot = paintRgb(vec3(tone.xy, min(1.0, was.z * tone.z)));
    return pow(mix(mix(uPaintDark[zone], light.rgb, lum), hot, coloured), vec3(2.2));
  }
  if (mode > 4.5) {
    // a gradient map: the pixel's brightness between the zone's colour and its light one
    vec4 light = uPaintTo[zone];
    float lum = smoothstep(light.w - 0.2, light.w + 0.2, dot(own, vec3(0.299, 0.587, 0.114)));
    return pow(mix(paintRgb(tone.xyz), light.rgb, lum), vec3(2.2));
  }
  vec3 hsv = paintHsv(own);
  vec3 t = tone.xyz, next;
  if ((mode > 2.5 && mode < 3.5) || (forced && hsv.y < 0.1)) next = vec3(t.x, t.y, min(1.0, hsv.z * t.z));
  else if (hsv.y < 0.1) return linear;
  else if (mode < 1.5) next = vec3(t.x, min(1.0, hsv.y * t.y), min(1.0, hsv.z * t.z));
  else if (mode < 2.5) next = vec3(t.x, hsv.y, hsv.z);
  else next = vec3(fract(t.x + (fract(uv.x) + fract(uv.y)) * 0.5), max(hsv.y, 0.6), min(1.0, hsv.z * max(t.z, 0.5) * 1.2));
  return pow(paintRgb(next), vec3(2.2));
}
uniform vec4 uFull1, uFull2;
uniform vec3 uRimColor, uSpecColor, uDetailTint, uLightDir, uLightColor, uAmbientDir, uAmbientColor, uAmbientTint, uShadowColor, uUp;`)
      .replace('#include <opaque_fragment>', `${m.color ? '' : 'vec2 vMapUv = vec2(0.0);'}
vec4 heroMasks = texture2D(tMasks, vMapUv), heroSpec = texture2D(tSpec, vMapUv);
${m.workshopMasks ? `// the game's own masks, in the Workshop's layout: masks 1 R detail, G diffuse warp, B metalness,
// A self-illumination; masks 2 R specular, G rim, B tint, A exponent. hero.vfx has no self-illumination
// combo: it always mixes towards the albedo by masks 1 A (Invoker Kid's orbs light their faces that way)
vec4 heroRaw1 = ${m.masks ? 'heroMasks' : 'vec4(0.0)'}, heroRaw2 = ${m.specular ? 'heroSpec' : 'vec4(0.0)'};
heroMasks = vec4(heroRaw1.r, heroRaw1.a, heroRaw2.g, heroRaw1.g);
heroSpec = vec4(heroRaw2.r, heroRaw1.b, heroRaw2.b, heroRaw2.a);
// each at least its g_fl*BlendToFull, as hero.vfx takes them (Vengeful Spirit's weapon is detailed all over)
heroMasks = max(heroMasks, uFull1); heroSpec = max(heroSpec, uFull2);` : ''}
vec4 heroDetailTex = texture2D(tDetail, vMapUv * uDetailScale + fract(uDetailScroll * uTime));
// the recolour: each zone's paint and material by how much of the pixel is in it
// the player's drawing goes into the texture first: the zones, paint and material see it
if (uHandOn > 0.5) {
  vec4 hand = texture2D(tHandPaint, vMapUv);
  diffuseColor.rgb = pow(mix(pow(max(diffuseColor.rgb, vec3(0.0)), vec3(1.0 / 2.2)), hand.rgb, hand.a), vec3(2.2));
}
float heroW[9];
paintWeights(diffuseColor.rgb, heroW);
vec3 heroOwnColor = diffuseColor.rgb, heroPainted = vec3(0.0);
float heroMetal = 0.0, heroMetalSet = 0.0, heroShine = 0.0, heroRim = 0.0, heroDetailOwn = 0.0, heroGloss = 0.0, heroGlossSet = 0.0;
for (int z = 0; z < 9; z++) {
  float wz = heroW[z];
  if (wz < 0.001) continue;
  vec4 pm = uPaintMat[z];
  heroPainted += wz * studioPaint(heroOwnColor, vMapUv, z);
  heroMetal += wz * (pm.x >= 0.0 ? pm.x : heroSpec.g); heroMetalSet += pm.x >= 0.0 ? wz : 0.0;
  heroShine += wz * (pm.z >= 0.0 ? pm.z : heroSpec.r);
  heroRim += wz * (pm.w >= 0.0 ? pm.w : heroMasks.b);
  heroDetailOwn += wz * (uPaintDetail[z] >= 0.0 ? uPaintDetail[z] : heroMasks.r);
  heroGloss += pm.y >= 0.0 ? wz * pm.y : 0.0; heroGlossSet += pm.y >= 0.0 ? wz : 0.0;
}
diffuseColor.rgb = heroPainted;
// the recolour's metalness is the game's: the reflection in place of the colour, not tinted by it
float heroMetalTint = 1.0 - heroMetalSet;
heroSpec.g = heroMetal; heroSpec.r = heroShine; heroMasks.b = heroRim; heroMasks.r = heroDetailOwn;
${m.tintMask ? `vec4 heroTintRaw = texture2D(tTintMask, vMapUv); float heroTintMask = max(heroTintRaw.r, max(heroTintRaw.g, heroTintRaw.b));` : 'float heroTintMask = 0.0;'}
${m.tint && m.tintMask ? 'diffuseColor.rgb *= mix(vec3(1.0), uTint, heroTintMask);' : ''}
${m.tintCycle && m.tintLookup ? `{
  float heroFacing = clamp(dot(normal, normalize(vViewPosition)), 0.0, 1.0);
  float heroCycle = fract(uTime * uTintCycle.x + (vMapUv.x + vMapUv.y) * 0.5 + uTintCycle.y * (1.0 - heroFacing));
  vec3 heroLook = paintHsv(pow(max(texture2D(tTintLookup, vec2(heroCycle, 0.5)).rgb, vec3(0.0)), vec3(1.0 / 2.2)));
  vec3 heroOwn = paintHsv(pow(max(diffuseColor.rgb, vec3(0.0)), vec3(1.0 / 2.2)));
  float heroWeight = smoothstep(0.15, 0.45, heroOwn.y) * mix(1.0, heroTintMask, step(0.5, uTintCycle.z));
  vec3 heroCycled = pow(paintRgb(vec3(heroLook.x, heroOwn.y * clamp(heroLook.y * 1.5, 0.0, 1.0), heroOwn.z)), vec3(2.2));
  diffuseColor.rgb = mix(diffuseColor.rgb, heroCycled, heroWeight);
}` : ''}
vec3 heroBase = diffuseColor.rgb, heroV = normalize(vViewPosition), heroR = reflect(-heroV, normal);
vec4 heroWarp = texture2D(tFresnel, vec2(clamp(dot(normal, heroV), 0.0, 1.0), 0.5));
float heroDetail = heroMasks.r * uDetailBlend, heroNL = dot(normal, uLightDir), heroExponent = uSpecExponent * (heroGloss + (1.0 - heroGlossSet) * ${m.exponent ? 'texture2D(tExponent, vMapUv).r' : m.normal ? 'texture2D(normalMap, vNormalMapUv).b' : '1.0'});
vec3 heroDetailColor = heroDetailTex.rgb * uDetailTint;
${bakedGlow && m.detailMode === 2 ? 'heroDetailColor = mix(heroDetailColor, max(heroDetailColor.r, max(heroDetailColor.g, heroDetailColor.b)) * uGlowTint, uGlowMix);' : ''}
${DETAIL_ALBEDO[m.detailMode] ?? 'vec3 heroAlbedo = heroBase + heroDetailColor * heroDetail;'}
float heroShadow = 1.0;
#if NUM_DIR_LIGHT_SHADOWS > 0
heroShadow = getShadow(directionalShadowMap[0], directionalLightShadows[0].shadowMapSize, directionalLightShadows[0].shadowIntensity, directionalLightShadows[0].shadowBias, directionalLightShadows[0].shadowRadius, vDirectionalShadowCoord[0]);
#endif
float heroHalf = heroNL * 0.5 + 0.5;
// the warp's row is the warp mask too (hero.vfx samples it at u = lighting, v = masks 1 G)
vec3 heroRamp = mix(vec3(heroHalf), texture2D(tDiffuseWarp, vec2(heroHalf, heroMasks.a)).rgb, uDiffuseWarp * heroMasks.a);
vec3 heroDiffuse = heroRamp * heroShadow * uLightColor + clamp(dot(uAmbientDir, normal), 0.0, 1.0) * uAmbientColor + (1.0 - heroShadow) * uShadowColor;
// Keep the native metal mask. Without the game's lighting stages, dielectric
// highlights need a bounded gain, and near-zero exponents gloss entire limbs.
float dielectricPreview = uPreviewLighting * (1.0 - heroSpec.g);
float previewExponent = mix(heroExponent, max(heroExponent, 5.0), dielectricPreview);
float previewGain = mix(uSpecScale, min(uSpecScale, 0.65), dielectricPreview);
vec3 heroSpecular = clamp(heroNL, 0.0, 1.0) * pow(max(dot(uLightDir, heroR), 0.001), previewExponent) * uLightColor * previewGain * heroSpec.r * mix(heroBase, uSpecColor, heroSpec.b) * max(heroWarp.b, heroSpec.g);
vec3 heroLit = mix(heroAlbedo * heroDiffuse + heroSpecular, heroSpecular, heroSpec.g * uMetalness) + heroMasks.b * uRimColor * uAmbientTint * max(dot(normal, uUp), 0.0) * heroWarp.r;
${useCube ? `heroLit += textureCube(tCube, uToSource * inverseTransformDirection(heroR, viewMatrix)).rgb * uCubeScale * ${m.cubeByMetalness ? 'heroSpec.g' : 'heroSpec.r * mix(heroWarp.b, 1.0, heroSpec.g)'} * mix(vec3(1.0), heroBase, max(heroSpec.b, heroSpec.g * heroMetalTint));` : ''}
${m.unlit ? 'outgoingLight = heroBase + heroDetailColor * heroDetail;' : DETAIL_OUT[m.detailMode] ?? 'outgoingLight = mix(heroLit, heroAlbedo, clamp(heroDetailTex.a * heroDetail + heroMasks.g, 0.0, 1.0));'}
${bakedGlow ? `vec3 paintedGlow = ${m.additive ? 'outgoingLight' : 'heroAlbedo'};
outgoingLight += (max(paintedGlow.r, max(paintedGlow.g, paintedGlow.b)) * uGlowTint - paintedGlow) * uGlowMix * ${m.additive ? '1.0' : 'heroMasks.g'};` : ''}
#include <opaque_fragment>`);
  };
  return material;
}

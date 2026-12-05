// The video settings the per-setting bench flips, as convar, value off, value on.
export const SETTINGS = [
  ['dota_cheap_water', 0, 1],
  ['cl_globallight_shadow_mode', 0, 2],
  ['r_ssao', 0, 1],
  ['r_deferred_specular', 0, 1],
  ['r_deferred_specular_bloom', 0, 1],
  ['r_deferred_additive_pass', 0, 1],
  ['r_deferred_simple_light', 0, 1],
  ['r_deferred_height_fog', 0, 1],
  ['r_dota_normal_maps', 0, 1],
  ['r_dota_allow_parallax_mapping', 0, 1],
  ['r_dota_allow_wind_on_trees', 0, 1],
  ['r_grass_quality', 0, 2],
  ['dota_ambient_creatures', 0, 1],
  ['dota_ambient_cloth', 0, 1],
  ['r_dota_fxaa', 0, 1],
  ['r_texture_stream_mip_bias', 2, 0],
];
export const SPOTS = { rune_dire: [-996, 4580], mid: [0, 0], dire_base: [7020, 6146], river_bot: [3500, -3500] };
/** video.txt values of a profile file, by convar, as numbers (true 1, false 0) */
export function readProfile(text) {
  const out = {};
  for (const m of text.matchAll(/"setting\.([^"]+)"\s+"([^"]*)"/g)) out[m[1]] = m[2] === 'true' ? 1 : m[2] === 'false' ? 0 : Number.isNaN(Number(m[2])) ? m[2] : Number(m[2]);
  return out;
}
/** the profile with one setting set, written as a video.txt */
export function writeProfile(text, set) {
  let t = text;
  for (const [k, v] of Object.entries(set)) {
    const re = new RegExp(`("setting\\.${k}"\\s+")[^"]*(")`);
    t = re.test(t) ? t.replace(re, `$1${v}$2`) : t.replace(/\}\s*$/, `\t"setting.${k}"\t\t"${v}"\n}\n`);
  }
  return t;
}
/** the steps from a base profile: each setting flipped from what the base has */
export function steps(base) {
  const out = [{ name: 'base', set: {} }];
  for (const [k, off, on] of SETTINGS) {
    const now = base[k] ?? on;
    const flip = now === off ? on : off;
    out.push({ name: `${k}=${flip}`, key: k, from: now, set: { [k]: flip } });
  }
  // the lamps need both of these: flipped together
  out.push({ name: 'lights=both', set: base.r_deferred_additive_pass && base.r_deferred_simple_light ? { r_deferred_additive_pass: 0, r_deferred_simple_light: 0 } : { r_deferred_additive_pass: 1, r_deferred_simple_light: 1 } });
  out.push({ name: 'base2', set: {} });
  return out;
}

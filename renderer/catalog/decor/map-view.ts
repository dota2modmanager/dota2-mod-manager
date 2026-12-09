/* The game's whole map in the map windows: Rust's light copy of its world (map_scene.rs, decor:map),
 * lit as the game lights it (map-light.ts), drawn with three.js. Each material carries its path
 * (userData.vmat.Name), which is how a group's parts are found and hidden; the trees switch between
 * their own and the lightest of their kind or of the map (map-trees.ts); the weather is the game's. */
import * as THREE from 'three';
import { GLTFLoader, type GLTF } from 'three/examples/jsm/loaders/GLTFLoader.js';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import { MeshoptDecoder } from 'three/examples/jsm/libs/meshopt_decoder.module.js';
import type { DecorGroup, DecorSample, GroundLayer } from '../../api/content.ts';
import { lightMap, litShader } from './map-light.ts';
import type { ZoneLight } from '../../api/decor.ts';
import { hiddenPart, mapTrees, stemOf, treeModelOf, type Swaps, type Trees } from './map-trees.ts';
import { mergeMeshesAsync } from './map-merge.ts';
import { compileInSteps } from './map-compile.ts';
import { mapWeather, type MapWeather } from './map-weather.ts';
import { keepOnGround, mapHeights, type Heights } from './map-heights.ts';
import { forgetGrounds, groundLight, isGround, paintGround, setGround } from './map-ground.ts';
import { mapKeys } from './map-keys.ts';
import { cameraBounds, dotaCamera } from './map-camera.ts';
import { painter } from './map-paint.ts';
import type { TerrainPaint, VideoSettings } from '../../api/decor.ts';
import { cheapWater, isWater, waterBed, waterFlow, waterOf, waterTime, wavePictures } from './map-water.ts';
import { mapAO } from './map-ao.ts';
import { mapVideo } from './map-video.ts';
import { mapOutput } from './map-output.ts';
import { isShiny, specPictures, specShader } from './map-spec.ts';
import { glowKey, glowPictures, glowShader, isGlow, isSelfLit, prepareGlow, selfLitShader } from './map-glow.ts';
import { isMaskTinted, tintPictures, tintShader } from './map-tint.ts';
import { isWindy, windPictures, windShader, windTime } from './map-wind.ts';
import { particlePrograms } from 'dota-loadout';
import { mapEffects, type MapEffects, type WorldEffect } from './map-effects.ts';

/** The game's own tree sets picked per side, and a catalog Trees mod. */
/** `trees`: a tree set's models by the game tree each stands in for; `mod`: a catalog Trees mod's,
 * which win (map-trees.ts) */
export interface MapLooks { trees: Swaps; mod?: Record<string, string>; oneSize?: boolean; treesBySide?: boolean }

/** The ground's look: another map's ground (its word) or null, and its polygons. */
export interface GroundLook { map: string | null; facets: 'small' | 'large' | null }

export interface MapView {
  /** the groups taken out (their parts hidden, the trees swapped) and the sets picked */
  show(removed: ReadonlySet<DecorGroup>, looks: MapLooks, ground: GroundLook): void;
  /** a catalog terrain that is a pak, on this map in place (map-paint.ts), or null for the map as it is */
  paint(p: TerrainPaint | null): void;
  /** the weather picked over the map (map-weather.ts), by its key, or none; the game's light for each (map-light.ts).
   * Without `particles` the weather's light stays and its particles go, as Optimization's Weather does in the game */
  weather(key: string | null, lights?: Record<string, ZoneLight> | null, particles?: boolean): void;
  dispose(): void;
}

const TREE = /^materials\/models\/props_tree\//;

/** A material the game draws as nothing: the fog of war's shader. */
const isHidden = (m: THREE.Material): boolean => /dota_fow\.vfx/i.test(String((m.userData as { vmat?: { ShaderName?: string } }).vmat?.ShaderName ?? ''));

const vmatOf = (m: THREE.Material): string => String((m.userData as { vmat?: { Name?: string } }).vmat?.Name || '').toLowerCase();

async function loadGlb(map: string | null): Promise<GLTF> {
  const bytes = await window.api.decor.map(map ?? undefined);
  if (!bytes) throw new Error('no map');
  // the map's geometry comes in meshoptimizer's codecs (EXT_meshopt_compression, map_scene.rs)
  // the bytes as they came when they are a buffer of their own: a copy of seventy megabytes otherwise
  const own = bytes.byteOffset === 0 && bytes.byteLength === bytes.buffer.byteLength ? bytes.buffer : bytes.slice().buffer;
  return new GLTFLoader().setMeshoptDecoder(MeshoptDecoder).parseAsync(own as ArrayBuffer, '');
}

const vmatInt = (m: THREE.Material, key: string): number | undefined =>
  (m.userData as { vmat?: { IntParams?: Record<string, number> } }).vmat?.IntParams?.[key];
const isOverlay = (m: THREE.Material): boolean => vmatInt(m, 'F_OVERLAY') === 1;

function prepare(mat: THREE.Material): void {
  mat.side = THREE.DoubleSide;
  const m = mat as THREE.MeshStandardMaterial;
  // an overlay (F_OVERLAY: the Dire's lava cracks, blood, the paths' edges) is painted over the ground
  // it lies on, blended and writing no depth, after the props and before the water (renderOrder below);
  // F_ADDITIVE_BLEND (the cracks' glow) adds its light instead
  if (isOverlay(m)) {
    m.transparent = false; m.depthWrite = false;
    m.blending = THREE.CustomBlending; m.blendSrc = THREE.SrcAlphaFactor;
    m.blendDst = vmatInt(m, 'F_ADDITIVE_BLEND') === 1 ? THREE.OneFactor : THREE.OneMinusSrcAlphaFactor;
    // its alpha goes over what is under it, as the game's does over the bed's water fog: under the
    // river an overlay is drawn as deep as it covers (map-water.ts), so the Dire camp's marking fades
    m.blendSrcAlpha = THREE.OneFactor; m.blendDstAlpha = THREE.OneMinusSrcAlphaFactor;
    m.polygonOffset = true; m.polygonOffsetFactor = -1; m.polygonOffsetUnits = -4;
  }
  // a glow (the light in the Dire's lava pit) adds its light over what is behind it (map-glow.ts)
  else if (isGlow(m)) prepareGlow(m);
  // leaves and grass are cards with holes: cut where the picture is clear, so they sort right
  else if (m.map && m.transparent) { m.transparent = false; m.alphaTest = 0.4; }
  // lit as the game lights its world (map-light.ts); a leaf seen from its back takes the shadows'
  // light on that side, as the game's shader turns the normal to the viewer; a tree's leaves sway
  // in the wind as the game's vertex shader sways them (map-wind.ts); a tint mask keeps the copy's
  // tint to where the game lays it (map-tint.ts); a prop with a specular picture shines (map-spec.ts);
  // a prop of the heroes' shader lights itself by its mask (map-glow.ts)
  if (!('emissive' in m)) return;
  const windy = isWindy(m) && !isStill(m), masked = isMaskTinted(m), shiny = specular && isShiny(m), overlay = isOverlay(m), glow = isGlow(m), self = isSelfLit(m);
  m.onBeforeCompile = (sh) => { if (windy) windShader(sh, m); if (masked) tintShader(sh, m); if (shiny) specShader(sh, m); litShader(sh, overlay); if (glow) glowShader(sh, m); if (self) selfLitShader(sh, m); };
  m.customProgramCacheKey = () => `map-${windy ? 'wind' : ''}-${masked ? 'tint' : ''}-${shiny ? 'spec' : ''}-${overlay ? 'overlay' : ''}-${glow ? glowKey(m) : ''}-${self ? 'self' : ''}`;
}

/** Whether the props shine, as the player's game has it (video.txt r_deferred_specular). */
let specular = true;

/** Whether the trees a player can cut sway, as the player's game has it (video.txt
 * r_dota_allow_wind_on_trees). The game checks it as it makes a tree (client.dll) and leaves out
 * the wind's constants for one made without: in its frames with it off those trees stand still,
 * while the leaves of the map's own props, the bushes, flowers, banners and lily pads sway on. */
let treeWind = true;

/** A swaying material taken out of the wind (a copy of it, for the trees that stand still). */
const isStill = (m: THREE.Material): boolean => (m.userData as { still?: boolean }).still === true;
const stills = new Map<THREE.Material, THREE.Material>();
function stillOf(m: THREE.Material): THREE.Material {
  if (!isWindy(m)) return m;
  let s = stills.get(m);
  if (!s) { s = m.clone(); s.userData.still = true; stills.set(m, s); }
  return s;
}

/** `map`: another of the game's maps to draw (a terrain's: "winter"), or null for the default one.
 * `video`: the player's Dota video settings (video.txt), so the map leaves out what their game leaves out. */
export async function mountMapView(host: HTMLElement, samples: Partial<Record<DecorGroup, DecorSample>>, map: string | null,
  onProgress: (text: string | null, failed?: boolean) => void, video: VideoSettings | null = null,
  onTrees: (stoodIn: number | null) => void = () => {}): Promise<MapView> {
  // what the player's own game leaves out or draws cheaper (video.txt, map-video.ts)
  const look = mapVideo(video);
  cheapWater(look.cheapWater);
  specular = look.specular;
  treeWind = look.treeWind;
  stills.clear();
  const ssao = look.ssao;
  const renderer = new THREE.WebGLRenderer({ antialias: true });
  renderer.outputColorSpace = THREE.SRGBColorSpace;
  // a map of five million triangles at twice the pixels is a slideshow: one and a half is enough
  renderer.setPixelRatio(Math.min(window.devicePixelRatio, 1.5));
  renderer.setClearColor(0x1b222b);
  host.append(renderer.domElement);
  const scene = new THREE.Scene();
  const light = lightMap(renderer, scene, look.shadows, look.smallLights, look.cheapShaders);
  const paints = painter(isGround);
  // the pak picked, put on once the map has loaded; the ground's layers it brought
  let paintWanted: TerrainPaint | null = null;
  let paintGrounds: Record<string, GroundLayer[]> | null = null;
  let loaded = false;
  const repaint = () => {
    if (!loaded) return;
    const want = paintWanted;
    void paints.paint(want).then((g) => {
      if (paintWanted !== want) return;
      paintGrounds = g;
      groundShown = null;
      apply();
    });
  };
  const camera = new THREE.PerspectiveCamera(45, 1, 1, 5000);
  const controls = new OrbitControls(camera, renderer.domElement);
  controls.enableDamping = true;
  controls.screenSpacePanning = false;
  // the game's camera does not turn and its wheel is its own (map-camera.ts): any button drags the map
  controls.enableRotate = false;
  controls.enableZoom = false;
  controls.mouseButtons = { LEFT: THREE.MOUSE.PAN, MIDDLE: THREE.MOUSE.PAN, RIGHT: THREE.MOUSE.PAN };
  const dota = dotaCamera(camera, controls.target, (z) => light.zoom(z));
  const wheel = (e: WheelEvent) => { e.preventDefault(); if (e.deltaY) dota.wheel(Math.sign(e.deltaY)); };
  renderer.domElement.addEventListener('wheel', wheel, { passive: false });

  // The map stands still: a frame is drawn only when the camera moved or something switched, and
  // the shadows (a second pass over the whole map) are drawn again only when something switched.
  renderer.shadowMap.autoUpdate = false;
  let dirty = true;
  // whether the view or the map changed since the water's bed was drawn (map-water.ts)
  let moved = true;
  const changed = () => { dirty = true; moved = true; renderer.shadowMap.needsUpdate = true; };
  controls.addEventListener('change', () => { dirty = true; moved = true; });
  const size = () => {
    const w = host.clientWidth || 800, h = host.clientHeight || 600;
    renderer.setSize(w, h, false);
    camera.aspect = w / h;
    camera.updateProjectionMatrix();
    dirty = true;
  };
  size();
  const resize = new ResizeObserver(size);
  resize.observe(host);
  let box: THREE.Box3 | null = null;
  // where the point the camera looks at may go, as the game's camera keeps it (map-camera.ts)
  const limits = new THREE.Box3();
  const bounds = () => (box ? cameraBounds(camera, controls.target, dota.zoom, limits) : null);
  const keys = mapKeys(camera, controls, bounds);
  const clock = new THREE.Clock();
  // the water's waves run while there is water to see: then every frame is drawn (the shadows stay as they are)
  let water = false;
  // and so do the trees, while any material sways in the wind
  let windy = false;
  // the map under the water (the game's refraction map), drawn again when the view moved
  const bedPass = waterBed();
  // the game's ambient occlusion, drawn again with every frame (map-ao.ts)
  const ao = mapAO();
  // the frame drawn as light and tonemapped at the end, as the game draws it (map-output.ts)
  const output = mapOutput();
  // the weather, made once the map's size is known; the ground's heights, the map's width
  let weather: MapWeather | null = null, weatherWanted: string | null = null, heights: Heights | null = null, mapReach = 1;
  // the map's standing effects (map-effects.ts), once the map is in and the core listed them
  let effects: MapEffects | null = null, effectList: WorldEffect[] | null = null;
  renderer.setAnimationLoop(() => {
    const dt = clock.getDelta();
    if (keys.step(dt)) dirty = true;
    if (effects?.tick(dt, camera, controls.target)) dirty = true;
    controls.update();
    if (water) { waterTime.value = clock.elapsedTime; dirty = true; }
    if (windy) { windTime.value = clock.elapsedTime; dirty = true; }
    if (weather?.tick(clock.elapsedTime, controls.target, renderer.domElement.height, camera)) dirty = true;
    if (light.tick(clock.elapsedTime, camera, controls.target) || keepOnGround(heights, camera, controls.target, mapReach)) dirty = true;
    // the target kept within the game's bounds, the camera stood where the game's stands over it
    const b = bounds();
    if (b) {
      controls.target.x = THREE.MathUtils.clamp(controls.target.x, b.min.x, b.max.x);
      controls.target.z = THREE.MathUtils.clamp(controls.target.z, b.min.z, b.max.z);
    }
    if (dota.step(dt)) dirty = true;
    if (light.sunMoved()) renderer.shadowMap.needsUpdate = true;
    if (!dirty) return;
    dirty = false;
    if (water) { bedPass.draw(renderer, scene, camera, moved); moved = false; }
    if (ssao) ao.draw(renderer, scene, camera);
    output.draw(renderer, scene, camera);
  });

  let disposed = false;
  let byGroup = new Map<string, THREE.Mesh[]>();
  let trees: Trees | null = null;
  let removed: ReadonlySet<DecorGroup> = new Set();
  let looks: MapLooks = { trees: {} };
  // another map's ground, asked for once per map and kept for the window
  let ground: GroundLook = { map: null, facets: null };
  let groundShown: string | null = null;
  const groundsAsked = new Map<string, Promise<Record<string, GroundLayer[]> | null>>();
  // the pictures: another map's, this map's in polygons, or both
  const showGround = () => {
    // a terrain's own ground comes before polygons of the map's
    if (paintGrounds) {
      if (groundShown !== 'paint') { groundShown = 'paint'; void setGround(paintGrounds, changed); }
      return;
    }
    const key = `${ground.map ?? ''}|${ground.facets ?? ''}`;
    if (key === groundShown) return;
    groundShown = key;
    if (key === '|') { void setGround(null, changed); return; }
    let asked = groundsAsked.get(key);
    if (!asked) {
      onProgress(ground.facets ? L`Режу землю на полигоны` : L`Достаю землю с другой карты`);
      asked = window.api.decor.ground(ground.map ?? '', ground.facets ?? undefined).then((r) => r?.materials ?? null, () => null);
      groundsAsked.set(key, asked);
    }
    void asked.then((m) => { onProgress(null); if (groundShown === key) void setGround(m, changed, key.startsWith('|')); });
  };

  const startEffects = () => {
    if (effects || !loaded || !effectList || disposed) return;
    effects = mapEffects(scene, effectList);
    effects.hide(removed);
  };
  const apply = () => {
    for (const [g, list] of byGroup) for (const m of list) m.visible = !removed.has(g as DecorGroup);
    effects?.hide(removed);
    if (trees) onTrees(trees.show('own', looks.trees, looks.mod, looks.oneSize, looks.treesBySide));
    if (trees) showGround();
    // the ground in the dusk or the dark, by the factor the build writes into the game (map_optimize.rs)
    groundLight.value = removed.has('dark') ? 0.4 : removed.has('dusk') ? 0.65 : 1;
    // and Dota's own light lower with it: the sun and the sky (map_optimize.rs LIGHT_DUSK, LIGHT_DARK)
    light.dim(removed.has('dark') ? 0.5 : removed.has('dusk') ? 0.75 : 1);
    changed();
  };

  onProgress(L`Готовлю карту. В первый раз это до минуты`);
  void (async () => {
    const ready = await window.api.decor.scene(map ?? undefined).catch(() => null);
    if (disposed) return;
    if (!ready?.ready) { onProgress(ready && !ready.tool ? L`Для 3D-карты нужны инструменты Source 2: их можно скачать в настройках` : L`Не удалось выгрузить карту`, true); return; }
    onProgress(L`Загружаю карту`);
    const gltf = await loadGlb(map).catch(() => null);
    const world = gltf?.scene ?? null;
    if (disposed) return;
    if (!world) { onProgress(L`Не удалось загрузить карту`, true); return; }
    // the clouds' picture the light copy carries (map_scene.rs): their shadows drift over the ground
    const cloudsAt = (gltf!.parser.json as { extras?: { clouds?: number } }).extras?.clouds;
    if (typeof cloudsAt === 'number') {
      void gltf!.parser.getDependency('texture', cloudsAt).then((t: THREE.Texture) => { if (!disposed) { light.clouds(t); dirty = true; } }, () => {});
    }
    // and the way its water runs (map-water.ts)
    const flowAt = (gltf!.parser.json as { extras?: { waterFlow?: number } }).extras?.waterFlow;
    if (typeof flowAt === 'number') {
      void gltf!.parser.getDependency('texture', flowAt).then((t: THREE.Texture) => { if (!disposed) { waterFlow(t); dirty = true; } }, () => {});
    }
    const owner = new Map<string, DecorGroup>();
    for (const [g, s] of Object.entries(samples) as [DecorGroup, DecorSample][]) for (const m of s.materials ?? []) owner.set(m.toLowerCase(), g);
    const treeMeshes: THREE.Mesh[] = [];
    const rest: THREE.Mesh[] = [];
    const gone: THREE.Mesh[] = [];
    // the pictures the materials take in after the map is in: a ground's layers change its shader,
    // so the shaders are built once they are all in (a program built before is built again on the
    // first frames, a second held each)
    const pictures: Promise<unknown>[] = [];
    scene.add(world);
    world.updateMatrixWorld(true);
    // one each, so what takes them still merges into a few draws
    const plain = {
      tree: new THREE.MeshStandardMaterial({ color: 0x2c4a1e, roughness: 1, metalness: 0 }),
      rest: new THREE.MeshStandardMaterial({ color: 0x5a554c, roughness: 1, metalness: 0 }),
    };
    world.traverse((o) => {
      const mesh = o as THREE.Mesh;
      if (!mesh.isMesh) return;
      // a tree's stump and close-up copy come along with it, and the game shows neither standing
      if (hiddenPart(mesh.name) || hiddenPart(mesh.parent?.name ?? '')) { gone.push(mesh); return; }
      // what wears the fog of war's shader draws nothing in the game: it is how a terrain of the
      // catalog takes rocks, flowers and leaves away (Mossy Cobblestone, Bedrock, Dark Terrain)
      if ([mesh.material].flat().every(isHidden)) { gone.push(mesh); return; }
      // the game's water flows and shines: a material of its own instead of the export's flat one
      if (!Array.isArray(mesh.material) && isWater(mesh.material)) {
        const w = waterOf(mesh.material);
        mesh.material = w;
        mesh.castShadow = false;
        // its waves' normal and noise the light copy carries (map_scene.rs)
        pictures.push(wavePictures(w, gltf!.parser).then(() => { dirty = true; }));
        water = true;
      }
      // a part whose material the toolchain could not read comes with none, and three draws it white
      // (a low-poly terrain's trees): a tree's green or a neutral grey in its place
      const isTree = !!(treeModelOf(mesh.name) ?? treeModelOf(mesh.parent?.name ?? ''));
      if (!Array.isArray(mesh.material) && !vmatOf(mesh.material)) {
        mesh.material = isTree ? plain.tree : plain.rest;
      }
      // a tree a player can cut stands still when the player's game keeps the wind off the trees
      if (isTree && !treeWind) mesh.material = Array.isArray(mesh.material) ? mesh.material.map(stillOf) : stillOf(mesh.material);
      const mats = [mesh.material].flat();
      mats.forEach(prepare);
      mats.forEach((x) => paints.add(x));
      if (isTree || mats.map(vmatOf).some((n) => TREE.test(n))) treeMeshes.push(mesh);
      else rest.push(mesh);
    });
    for (const m of gone) { m.geometry.dispose(); m.removeFromParent(); }
    // the ground's layers blended as the game paints them: the paths are a layer of their own
    const grounds = new Set<THREE.MeshStandardMaterial>();
    for (const m of rest) for (const x of [m.material].flat()) if (isGround(x)) grounds.add(x as THREE.MeshStandardMaterial);
    // once every ground is painted, another map's ground (if one is picked) goes over them all
    const painted = Promise.all([...grounds].map((g) => paintGround(g, gltf!.parser, changed))).then(() => { groundShown = null; });
    pictures.push(painted);
    // the swaying materials' wind masks and noise the light copy carries (map_scene.rs)
    const swaying = new Set([...treeMeshes, ...rest].flatMap((m) => [m.material].flat()).filter((m) => isWindy(m) && !isStill(m)));
    windy = swaying.size > 0;
    pictures.push(Promise.all([...swaying].map((m) => windPictures(m, gltf!.parser))).then(() => { dirty = true; }));
    // the tint masks (map-tint.ts)
    const masked = new Set([...treeMeshes, ...rest].flatMap((m) => [m.material].flat()).filter(isMaskTinted));
    pictures.push(Promise.all([...masked].map((m) => tintPictures(m, gltf!.parser))).then(() => { dirty = true; }));
    // the props' specular pictures (map-spec.ts)
    const shiny = new Set([...treeMeshes, ...rest].flatMap((m) => [m.material].flat()).filter(isShiny));
    pictures.push(Promise.all([...shiny].map((m) => specPictures(m, gltf!.parser))).then(() => { dirty = true; }));
    // the glows' colour pictures (map-glow.ts)
    const glows = new Set([...treeMeshes, ...rest].flatMap((m) => [m.material].flat()).filter(isGlow));
    pictures.push(Promise.all([...glows].map((m) => glowPictures(m, gltf!.parser))).then(() => { dirty = true; }));
    // the map's box before its meshes leave the tree the toolchain gave them
    box = new THREE.Box3().setFromObject(world);
    // everything else as one mesh per material and per group a slider takes away
    const groupOf = (m: THREE.Mesh) => [m.material].flat().map((x) => owner.get(vmatOf(x))).find(Boolean) ?? '';
    light.fit(box);
    const centre = box.getCenter(new THREE.Vector3());
    const span = box.getSize(new THREE.Vector3());
    const reach = (mapReach = Math.max(span.x, span.z));
    weather = mapWeather(scene, reach);
    weather.set(weatherWanted);
    // the camera on the middle of the map, the mid lane's river (the game's 0, 0), as the game's
    // stands over it (map-camera.ts); the ground's height comes in with the heights
    controls.target.set(0, 0, 0);
    camera.near = reach / 40000; // close enough to read a tavern's steps
    const kind = new Map((samples.treesSimple?.swaps ?? []).map(([from, to]) => [stemOf(from), to]));
    // every tree model of the map by its name: each but the lightest becomes the lightest (trees)
    const pathOf = new Map([...(samples.trees?.swaps ?? []).flat(), samples.trees?.after ?? ''].filter(Boolean).map((p) => [stemOf(p), p]));
    // the rest and the trees merged side by side, in workers, the window free meanwhile
    onProgress(L`Собираю карту`);
    const [merged, t] = await Promise.all([
      mergeMeshesAsync(rest, groupOf, scene),
      mapTrees(scene, treeMeshes, kind, pathOf, samples.trees?.after, centre, treeWind ? prepare : (m) => { if (isWindy(m)) m.userData.still = true; prepare(m); }, changed),
    ]);
    if (disposed) return;
    // the game draws the props and the ground, then the overlays over what they lie on (depth tested,
    // not written), then the water: the rune's cracks lie on its pad, the Dire's logo stands over the
    // stones painted round it, and a drawing on the river's bed stays under the water (RenderDoc 2026-11-28)
    scene.traverse((o) => {
      const mesh = o as THREE.Mesh;
      if (!mesh.isMesh) return;
      const mats = [mesh.material].flat();
      if (mats.some(isGround)) mesh.renderOrder = -2;
      else if (mats.some(isOverlay)) { mesh.renderOrder = 1; mesh.castShadow = false; }
      else if (mats.some(isWater)) mesh.renderOrder = 2;
      else if (mats.some(isGlow)) mesh.castShadow = false;
    });
    // the ground's heights for the weather (no trees: the rain falls through them)
    weather?.ground((heights = mapHeights(renderer, scene, [...merged.values()].flat(), box)));
    byGroup = merged;
    byGroup.delete('');
    trees = t;
    // what is left of the toolchain's node tree holds no mesh now
    world.removeFromParent();
    await Promise.all(pictures.map((p) => p.catch(() => undefined)));
    if (disposed) return;
    // the map as it is to be shown first, then the shaders of what it shows compiled a few at a time
    // before the first frame (which held the window a second), the particles' among them
    apply();
    scene.add(particlePrograms());
    await compileInSteps(renderer, scene, camera, output.target(renderer)).catch(() => undefined);
    if (disposed) return;
    // the compile puts back what each mesh showed when it began: a tree set or a mod's trees that
    // came in meanwhile (a map put on opens with its trees asked for at once) hid the map's own
    // trees, which came back under them
    apply();
    onProgress(null);
    loaded = true;
    startEffects();
    if (paintWanted) repaint();
  })();

  return {
    show(next, nextLooks, nextGround) { removed = next; looks = nextLooks; ground = nextGround; apply(); },
    paint(p) { if (p === paintWanted) return; paintWanted = p; repaint(); },
    weather(key, lights, particles = true) {
      light.weather(key ? lights?.[key] ?? null : null, lights?.plain ?? null);
      if (!effectList && lights?.plain?.world_effects) { effectList = lights.plain.world_effects; startEffects(); }
      const falls = particles ? key : null;
      if (falls !== weatherWanted) { weatherWanted = falls; weather?.set(falls); } changed(); },
    dispose() {
      disposed = true;
      weather?.dispose();
      effects?.dispose();
      keys.dispose();
      forgetGrounds();
      renderer.setAnimationLoop(null);
      bedPass.dispose();
      ao.dispose();
      output.dispose();
      resize.disconnect();
      controls.dispose();
      renderer.domElement.removeEventListener('wheel', wheel);
      scene.traverse((o) => {
        const mesh = o as THREE.Mesh;
        if (!mesh.isMesh) return;
        mesh.geometry.dispose();
        for (const mat of [mesh.material].flat()) { (mat as THREE.MeshStandardMaterial).map?.dispose(); mat.dispose(); }
      });
      renderer.dispose();
      renderer.domElement.remove();
    },
  };
}

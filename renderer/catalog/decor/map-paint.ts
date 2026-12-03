/* A catalog terrain that is a pak of materials, put on the map already loaded rather than a map
 * exported again (crates/mm-core/src/looks/map_paint.rs reads the pak): what it hides goes dark, every
 * other material it brings takes its picture and tint, and what it does to the ground comes back
 * as layers for the ground's own blend (map-ground.ts setGround). Each material remembers what it
 * was, so picking the default map again gives the map back as it loaded. */
import * as THREE from 'three';
import type { GroundLayer, TerrainPaint } from '../../api/decor.ts';
import { pictureOf } from './map-ground.ts';
import { isWater, waterLook } from './map-water.ts';

interface Was { color: THREE.Color; map: THREE.Texture | null; visible: boolean }

export interface Painter {
  /** a material of the map, under its path */
  add(m: THREE.Material): void;
  /** the pak put on, or taken off with null; the ground's layers it brings, by the ground's path */
  paint(p: TerrainPaint | null): Promise<Record<string, GroundLayer[]> | null>;
}

const nameOf = (m: THREE.Material): string => String((m.userData as { vmat?: { Name?: string } }).vmat?.Name || '').toLowerCase();
const isOverlay = (m: THREE.Material): boolean => !!(m.userData as { vmat?: { IntParams?: Record<string, number> } }).vmat?.IntParams?.F_OVERLAY;

export function painter(isGround: (m: THREE.Material) => boolean): Painter {
  const byName = new Map<string, THREE.MeshStandardMaterial[]>();
  const was = new Map<THREE.MeshStandardMaterial, Was>();
  /** the waters a pak gave its numbers, to take their own back */
  const wet = new Set<THREE.ShaderMaterial>();
  const remember = (m: THREE.MeshStandardMaterial) => {
    if (!was.has(m)) was.set(m, { color: m.color.clone(), map: m.map, visible: m.visible });
  };
  const restore = () => {
    for (const [m, w] of was) {
      m.color.copy(w.color);
      if (m.map !== w.map) { m.map = w.map; m.needsUpdate = true; }
      m.visible = w.visible;
    }
    was.clear();
    for (const w of wet) waterLook(w, null);
    wet.clear();
  };
  return {
    add(m) {
      const n = nameOf(m);
      if (!n) return;
      const list = byName.get(n) ?? [];
      if (!list.includes(m as THREE.MeshStandardMaterial)) list.push(m as THREE.MeshStandardMaterial);
      byName.set(n, list);
    },
    async paint(p) {
      restore();
      if (!p) return null;
      for (const n of p.hidden) for (const m of byName.get(n) ?? []) { remember(m); m.visible = false; }
      const grounds: Record<string, GroundLayer[]> = { ...p.grounds };
      for (const [n, v] of Object.entries(p.waters ?? {})) {
        for (const m of byName.get(n) ?? []) {
          if (!isWater(m)) continue;
          waterLook(m as unknown as THREE.ShaderMaterial, v);
          wet.add(m as unknown as THREE.ShaderMaterial);
        }
      }
      for (const [n, look] of Object.entries(p.plain)) {
        // the water keeps the window's own (map-water.ts): a pak's flat picture of it would be a grey sheet
        const mats = (byName.get(n) ?? []).filter((m) => !isWater(m));
        // a ground the pak draws with one picture on a plain shader: the blend takes it on every
        // layer, at the mesh's own UVs times the material's scale (the blend's Texture Scale drew
        // Mossy Cobblestone's stones three to six times the game's size), without the blend's paint
        if (mats.some(isGround)) {
          if (look.png) grounds[n] = [{ png: look.png, tint: look.tint, scale: 1 / (look.uv || 1), plain: true }];
          continue;
        }
        const picture = look.png ? await pictureOf(look.png) : null;
        for (const m of mats) {
          remember(m);
          m.color.setRGB(look.tint[0], look.tint[1], look.tint[2]);
          if (picture && m.map !== picture) {
            picture.flipY = false;
            m.map = picture;
            m.needsUpdate = true;
          }
        }
      }
      // on a ground of one plain picture the game draws none of the overlays (the paths' edges,
      // the cliffs' rims, the stains): Mossy Cobblestone in the game, 2026-12-03
      if (Object.values(grounds).some((ls) => ls[0]?.plain)) {
        for (const list of byName.values()) for (const m of list) if (isOverlay(m)) { remember(m); m.visible = false; }
      }
      return Object.keys(grounds).length ? grounds : null;
    },
  };
}

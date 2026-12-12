/* The release manifest (manifest.json of h6rd/Dota2PornFx): every archive the releases carry, with
 * its category, name, size and sha256. The catalog's mods.json still says what a mod is; this says
 * where its archive is now. It is fetched from GitHub first, then the Hugging Face dataset, then
 * jsDelivr, and kept in the catalog cache so an offline start still knows where the releases put
 * things. Ported from main's #769 and #1013.
 *
 * The manifest is not signed, unlike mods.json, so it is never the only word: the archive's hash is
 * checked against the catalog's own signed list when that list has one, and the old GitHub files
 * tree stays as the last place a download can come from.
 */
import fs from 'node:fs';

import { fetchText } from './net.ts';

/** The manifest as the releases repository publishes it, best first. */
export const MANIFEST_URLS = [
  'https://raw.githubusercontent.com/h6rd/Dota2PornFx/main/manifest.json',
  'https://huggingface.co/datasets/hrdq/Dota2PornFx/resolve/main/manifest.json',
  'https://cdn.jsdelivr.net/gh/h6rd/Dota2PornFx@main/manifest.json',
];

/** The file name in the catalog cache. */
export const MANIFEST_CACHE_FILE = 'manifest.json';

/** One archive in the manifest. */
export type ManifestEntry = { category: string; name: string; asset: string; url: string; sha256: string; size: number; date: number };

/** Every release archive, looked up by category and the name mods.json uses. */
export type Manifest = { find(category: string, name: string): ManifestEntry | null };

const key = (category: string, name: string) => `${category.toLowerCase()}\n${name}`;
// GitHub writes a release asset's spaces as dots, and some manifest entries carry that asset name
// as their `name` too, so mods.json's spaced name would otherwise find nothing (#1013)
const dotted = (category: string, name: string) => key(category, name.replace(/ /g, '.'));

/**
 * The manifest's text read into its lookups; a name repeated (a release rebuilt under another
 * tag) is the newest one.
 * @param text manifest.json
 */
export function parseManifest(text: string): Manifest {
  const value = JSON.parse(text) as { files?: unknown };
  if (!Array.isArray(value?.files)) throw new Error('manifest has no files');
  const byName = new Map<string, ManifestEntry>();
  const byAsset = new Map<string, ManifestEntry>();
  const byDotted = new Map<string, ManifestEntry>();
  const put = (map: Map<string, ManifestEntry>, k: string, e: ManifestEntry) => {
    const old = map.get(k);
    if (!old || e.date >= old.date) map.set(k, e);
  };
  for (const f of value.files as Record<string, unknown>[]) {
    const str = (v: unknown) => (typeof v === 'string' ? v : '');
    const num = (v: unknown) => (typeof v === 'number' && Number.isFinite(v) ? v : 0);
    const category = str(f?.category);
    const name = str(f?.name);
    const url = str(f?.url);
    if (!category || !name || !url.startsWith('https://')) continue;
    const e: ManifestEntry = { category, name, asset: str(f.asset) || name, url, sha256: str(f.sha256).toLowerCase(), size: num(f.size), date: num(f.date) };
    put(byName, key(category, name), e);
    if (e.asset) put(byAsset, key(category, e.asset), e);
    put(byDotted, dotted(category, name), e);
    put(byDotted, dotted(category, e.asset), e);
  }
  return {
    find: (category, name) => byName.get(key(category, name)) ?? byAsset.get(key(category, name)) ?? byDotted.get(dotted(category, name)) ?? null,
  };
}

let current: Manifest | null = null;

/**
 * Put a manifest in place for every later download; null forgets it (tests).
 * @param manifest the parsed manifest
 */
export function rememberManifest(manifest: Manifest | null): void {
  current = manifest;
}

/**
 * Read the cache once, so a start with no network still knows the release addresses.
 * @param file the cached manifest.json
 */
export function loadCachedManifest(file: string): void {
  if (current) return;
  try { current = parseManifest(fs.readFileSync(file, 'utf8')); } catch { /* none yet, or unreadable: the old tree still answers */ }
}

/**
 * The manifest text from the first source that answers with one that parses.
 * @param urls where to ask, best first
 */
export async function fetchManifestText(urls: readonly string[] = MANIFEST_URLS): Promise<string> {
  let last = 'manifest.json is unreachable';
  for (const url of urls) {
    try {
      const text = await fetchText(url);
      parseManifest(text);
      return text;
    } catch (err) {
      last = `${url}: ${(err as Error)?.message || err}`;
    }
  }
  throw new Error(last);
}

/**
 * The release entry for a catalog archive, by mods.json's category and file name.
 * @param category the mod's category
 * @param name the archive's file name
 */
export function manifestEntry(category: string, name: string): ManifestEntry | null {
  return current?.find(category, name) ?? null;
}

/**
 * The hash the release manifest gives an archive, when it has a well-formed one.
 * @param category the mod's category
 * @param name the archive's file name
 */
export function manifestSha256(category: string, name: string): string | null {
  const h = manifestEntry(category, name)?.sha256 || '';
  return /^[0-9a-f]{64}$/.test(h) ? h : null;
}

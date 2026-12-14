/*
 * The author's drafts (issue #236, main's tools/creator.rs): a mod being made for the catalog, kept
 * on the author's disk until it is ready, and then either written out as the archive the catalog's
 * own packer makes (src/creator-premod.ts) for the catalog's maintainer, or sent to the catalog's
 * upload API as the form that API takes.
 *
 * A draft is a folder under userData/creator/<id>/: draft.json and the files it names, copied in so
 * the draft survives the originals being moved. Each style is a look of the mod with its own VPK,
 * picture and up to two circle colours, the way the catalog lists styles.
 *
 * The draft is kept as the JSON it is on disk, so a field this app does not know stays as it was.
 */
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { VPK_SIGNATURE } from './vpk-read.ts';
import { catalogProblems, MAX_STYLES, premodArchive, type PackedStyle } from './creator-premod.ts';
import { t } from './i18n.ts';

/** One look of the mod: its label, its VPK and its picture by file name inside the draft, its circle's colours. */
export interface DraftStyle { label: string; vpk: string | null; picture: string | null; colors: string[]; [k: string]: unknown }

/** A mod being made for the catalog. */
export interface Draft {
  id: string;
  name: string;
  category: string;
  subcategory: string;
  hero: string;
  description: string;
  /** a name the catalog lists, a new one, or nobody */
  authorMode: 'existing' | 'new' | 'skip';
  author: string;
  authorUrl: string;
  /** a second credit: none, another author, the source, or what it was modded from */
  extraMode: 'none' | 'author' | 'source' | 'modded';
  extraOrigin: 'existing' | 'new';
  extraName: string;
  extraUrl: string;
  video: string;
  /** the catalog's tag switches that are on */
  tags: Record<string, true>;
  styles: DraftStyle[];
  /** the catalog mod this changes, when it is an update of a published one rather than a new one */
  replaces: { category: string; name: string } | null;
  updatedAt: number;
  [k: string]: unknown;
}

/** One look of the mod as the upload API takes it: its label, its circle's colours, its VPK and preview. */
export interface UploadStyle { label: string; colors: string[]; vpk: Buffer; preview: Buffer }

/** The terms as recorded for this installation. */
export interface Consent { accepted: boolean; version: string; at: string | null }

/** A picture's bytes as the catalog's 854x480 WebP preview, or null when they are no picture. */
export type PreviewMaker = (picture: Buffer) => Promise<Buffer | null>;

const PICTURE = /\.(png|jpe?g|webp|gif|mp4|webm)$/i;
const CLIP = /\.(mp4|webm)$/i;
const MAX_TEXT = 2000;
const ID = /^[0-9a-f-]{36}$/;
const AUTHOR_MODES = ['existing', 'new', 'skip'] as const;
const EXTRA_MODES = ['none', 'author', 'source', 'modded'] as const;
const ORIGINS = ['existing', 'new'] as const;
/** The palette the catalog offers for a style's circle, in the order a new style takes them. */
export const STYLE_COLORS = ['#ddd4ff', '#ff8f8f', '#8fd3ff'];
/** The fields a save may change, with how long each may be. */
const TEXTS: [string, number][] = [['name', 120], ['category', 60], ['subcategory', 60], ['hero', 60], ['description', MAX_TEXT],
  ['author', 80], ['authorUrl', 2048], ['extraName', 2048], ['extraUrl', 2048], ['video', 2048]];

const text = (v: unknown, max = 120) => (typeof v === 'string' ? v.trim().slice(0, max) : '');
const oneOf = <T extends string>(v: unknown, allowed: readonly T[], fallback: T): T => (allowed.includes(v as T) ? v as T : fallback);
const nullOr = (v: unknown) => (typeof v === 'string' && v ? v : null);
const isObject = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v);

/** A style's circle colours: at most two `#rrggbb`, lowercased, with the palette as the default. */
export function colorsOf(v: unknown, i: number): string[] {
  const list = (Array.isArray(v) ? v : []).filter((c): c is string => typeof c === 'string' && /^#[0-9a-fA-F]{6}$/.test(c)).slice(0, 2).map((c) => c.toLowerCase());
  return list.length ? list : [STYLE_COLORS[i] ?? STYLE_COLORS[0]];
}

/** The catalog's tag switches, keeping only the ones that are on. */
export function tagSwitches(v: unknown): Record<string, true> {
  if (!isObject(v)) return {};
  return Object.fromEntries(Object.entries(v).filter(([k, on]) => /^[A-Za-z0-9_-]{1,40}$/.test(k) && on === true).slice(0, 40).map(([k]) => [k, true]));
}

const replacesOf = (r: unknown) => {
  const c = text(isObject(r) ? r.category : '', 60);
  const n = text(isObject(r) ? r.name : '', 300);
  return isObject(r) && c && n ? { category: c, name: n } : null;
};

const newStyle = (): DraftStyle => ({ label: '', vpk: null, picture: null, colors: [STYLE_COLORS[0]] });

/** A draft as this build reads it: what older drafts had in a different shape becomes the current
 *  fields, and a field this app does not know is kept as it was written. */
export function normalize(raw: unknown): Draft {
  const d: Record<string, unknown> = isObject(raw) ? { ...raw } : {};
  const styles = (Array.isArray(d.styles) ? d.styles : []).slice(0, MAX_STYLES).map((s, i) => {
    const st = isObject(s) ? s : {};
    return { ...st, label: text(st.label, 120), vpk: nullOr(st.vpk), picture: nullOr(st.picture), colors: colorsOf(st.colors, i) };
  });
  // drafts from before the extra credit kept their source under `source`
  const legacy = text(d.source, 2048);
  const out: Record<string, unknown> = { ...d };
  for (const [k, max] of TEXTS) out[k] = text(d[k], max);
  out.authorMode = oneOf(d.authorMode, AUTHOR_MODES, 'new');
  out.extraMode = oneOf(d.extraMode, EXTRA_MODES, legacy ? 'source' : 'none');
  out.extraOrigin = oneOf(d.extraOrigin, ORIGINS, 'new');
  if (!d.extraName && legacy) out.extraName = legacy;
  out.tags = tagSwitches(d.tags);
  out.styles = styles;
  out.replaces = replacesOf(d.replaces);
  return out as Draft;
}

/** The terms are per installation, as they are per browser on the site. */
const CONSENT = 'consent.json';
/** The terms version the app records when an author accepts them; must match the upload worker's. */
export const UPLOAD_CONSENT_VERSION = '1';

/**
 * The drafts under userDataDir/creator, and the archive one of them becomes.
 * @param preview makes the catalog's WebP preview of a picture (src/creator-preview.ts)
 */
export function createCreator({ userDataDir, preview }: { userDataDir: string; preview: PreviewMaker }) {
  const root = path.join(userDataDir, 'creator');
  const folder = (id: string) => {
    if (typeof id !== 'string' || !ID.test(id)) throw new Error(t('Черновик не найден'));
    return path.join(root, id);
  };
  const file = (id: string) => path.join(folder(id), 'draft.json');

  function read(id: string): Draft {
    let raw;
    try { raw = JSON.parse(fs.readFileSync(file(id), 'utf-8')); } catch { throw new Error(t('Черновик не найден')); }
    return normalize(raw);
  }
  // two saves in one millisecond still come out in the order they were made
  let last = 0;
  function write(d: Draft): Draft {
    d.updatedAt = last = Math.max(Date.now(), last + 1);
    fs.mkdirSync(folder(d.id), { recursive: true });
    fs.writeFileSync(file(d.id), JSON.stringify(d, null, 2));
    return d;
  }

  /** Every draft, the one touched last first. */
  function list(): Draft[] {
    let ids: string[] = [];
    try { ids = fs.readdirSync(root).filter((n) => ID.test(n)).sort(); } catch { return []; }
    return ids.flatMap((id) => { try { return [read(id)]; } catch { return []; } }).sort((a, b) => b.updatedAt - a.updatedAt);
  }

  /** A new draft, or the fields of one changed. A style dropped takes its files with it. */
  function save(id: string | null, fields: Record<string, unknown>): Draft {
    const d: Draft = id ? read(id) : {
      id: crypto.randomUUID(), name: '', category: '', subcategory: '', hero: '', description: '', authorMode: 'new', author: '', authorUrl: '',
      extraMode: 'none', extraOrigin: 'existing', extraName: '', extraUrl: '', video: '', tags: {}, styles: [newStyle()], replaces: null, updatedAt: 0,
    };
    const f = isObject(fields) ? fields : {};
    for (const [k, max] of TEXTS) if (f[k] !== undefined) d[k] = text(f[k], max);
    if (f.authorMode !== undefined) d.authorMode = oneOf(f.authorMode, AUTHOR_MODES, d.authorMode);
    if (f.extraMode !== undefined) d.extraMode = oneOf(f.extraMode, EXTRA_MODES, d.extraMode);
    if (f.extraOrigin !== undefined) d.extraOrigin = oneOf(f.extraOrigin, ORIGINS, d.extraOrigin);
    if (f.tags !== undefined) d.tags = tagSwitches(f.tags);
    if (f.replaces !== undefined) d.replaces = replacesOf(f.replaces);
    if (Array.isArray(f.styles)) {
      const next = f.styles.slice(0, MAX_STYLES).map((s, i): DraftStyle => {
        const st = isObject(s) ? s : {};
        return { ...(d.styles[i] ?? { vpk: null, picture: null }), label: text(st.label, 120), colors: colorsOf(st.colors, i) };
      });
      for (const gone of d.styles.slice(next.length)) dropFiles(d.id, gone);
      d.styles = next.length ? next : [newStyle()];
    }
    return write(d);
  }

  function dropFiles(id: string, s: DraftStyle) {
    for (const f of [s.vpk, s.picture]) if (f) fs.rmSync(path.join(folder(id), f), { force: true });
  }

  /** A style's file: kind, style and a few random digits, so a file picked again never collides. */
  const fileName = (kind: string, style: number, ext: string) => `${kind}-${style}-${crypto.randomBytes(3).toString('hex')}${ext}`;

  /** A style's VPK or picture, copied into the draft from where it is. Refuses anything else. */
  function attach(id: string, style: unknown, kind: 'vpk' | 'picture', from: string): Draft {
    const d = read(id);
    const i = typeof style === 'number' && Number.isInteger(style) && style >= 0 ? style : -1;
    const s = d.styles[i];
    if (!s) throw new Error(t('Черновик не найден'));
    if (kind === 'vpk') {
      const head = Buffer.alloc(4);
      const fd = fs.openSync(from, 'r');
      try { fs.readSync(fd, head, 0, 4, 0); } finally { fs.closeSync(fd); }
      if (head.readUInt32LE(0) !== VPK_SIGNATURE) throw new Error(t('Это не VPK-файл'));
    } else if (!PICTURE.test(from)) throw new Error(t('Картинка должна быть PNG, JPG, WebP, GIF или видео MP4/WebM'));
    const name = fileName(kind, i, kind === 'vpk' ? '.vpk' : path.extname(from).toLowerCase());
    const old = s[kind];
    fs.copyFileSync(from, path.join(folder(id), name));
    if (old) fs.rmSync(path.join(folder(id), old), { force: true });
    s[kind] = name;
    return write(d);
  }

  /** A new draft around a VPK the app already holds: a mod made with its own tools, published from
   *  My mods without the author hunting for the file. `fields` prefill the form. */
  function draftAround(fields: Record<string, unknown>, vpk: Buffer): Draft {
    if (vpk.length < 4 || vpk.readUInt32LE(0) !== VPK_SIGNATURE) throw new Error(t('Это не VPK-файл'));
    const d = save(null, fields);
    const name = fileName('vpk', 0, '.vpk');
    fs.writeFileSync(path.join(folder(d.id), name), vpk);
    d.styles[0].vpk = name;
    return write(d);
  }

  function remove(id: string): void {
    fs.rmSync(folder(id), { recursive: true, force: true });
  }

  /** What is still missing before the draft can go to the catalog, in words for the author. */
  function missing(d: Draft): string[] {
    const out: string[] = [];
    if (!d.name) out.push(t('название'));
    if (!d.category) out.push(t('категория'));
    if (d.authorMode !== 'skip' && !d.author) out.push(t('автор'));
    const many = d.styles.length > 1;
    d.styles.forEach((s, i) => {
      // one look is the mod itself; with several, each is named
      const which = many ? ` ${s.label || i + 1}` : '';
      if (!s.vpk) out.push(many ? t('VPK стиля{0}', which) : 'VPK');
      if (!s.picture) out.push(many ? t('картинка стиля{0}', which) : t('картинка'));
      if (many && !s.label) out.push(t('название стиля {0}', i + 1));
    });
    return out;
  }

  /** The draft and each style's VPK and preview, refused while something is missing or the
   *  catalog's rules say no. */
  async function ready(id: string): Promise<{ draft: Draft; styles: UploadStyle[] }> {
    const d = read(id);
    const gaps = [...missing(d), ...catalogProblems(d)];
    if (gaps.length) throw new Error(t('Не хватает: {0}', gaps.join(', ')));
    const styles: UploadStyle[] = [];
    for (const [i, s] of d.styles.entries()) {
      const which = s.label || d.name;
      if (CLIP.test(s.picture!)) throw new Error(t('Каталогу нужна картинка-превью, а не видео: {0}', which));
      const made = await preview(fs.readFileSync(path.join(folder(id), s.picture!)));
      if (!made) throw new Error(t('Не удалось прочитать картинку-превью: {0}', which));
      styles.push({ label: s.label, colors: colorsOf(s.colors, i), vpk: fs.readFileSync(path.join(folder(id), s.vpk!)), preview: made });
    }
    return { draft: d, styles };
  }

  /** The draft as the archive PreMod makes, for the catalog's maintainer. */
  async function bundle(id: string): Promise<{ name: string; zip: Buffer }> {
    const { draft, styles } = await ready(id);
    return premodArchive(draft, styles.map((s): PackedStyle => ({ label: s.label, vpk: s.vpk, preview: s.preview })));
  }

  const consentFile = () => path.join(root, CONSENT);

  /** The terms as recorded; an agreement to an older version of them is not one to these. */
  function consent(current: string): Consent {
    let c: Record<string, unknown> = {};
    try { const v = JSON.parse(fs.readFileSync(consentFile(), 'utf8')); if (isObject(v)) c = v; } catch { /* never accepted */ }
    const version = typeof c.version === 'string' ? c.version : '';
    return { accepted: c.accepted === true && version === current, version, at: typeof c.at === 'string' ? c.at : null };
  }

  /** The author accepted the terms of this version, now. */
  function acceptTerms(version: string, at: string): Consent {
    const c = { accepted: true, version, at };
    fs.mkdirSync(root, { recursive: true });
    fs.writeFileSync(consentFile(), JSON.stringify(c, null, 2));
    return c;
  }

  return { list, save, attach, draftAround, remove, missing, ready, bundle, consent, acceptTerms, folder };
}

/** The store createCreator makes. */
export type Creator = ReturnType<typeof createCreator>;

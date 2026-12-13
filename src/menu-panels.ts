/* The main menu's event panels, each shown or hidden (#1046): the tiles of the right column and,
 * over a background of one's own, the current event's art and its block of buttons.
 *
 * Nothing here names a tile: the list is read from the game's `frontpage_contents` layout, each tile
 * titled by the first string its own layout shows, so a tile Valve removes is gone from the list and
 * a new one is in it. The event is the one a tile's layout (`front_page_cell_<event>`) names and that
 * has a background of its own (`events/<event>/background_<event>`).
 *
 * The event's switches: the game's main layout forces the event's background, and a background mod
 * forces its own. With either switch on, the event's is forced; with its art off the mod's movie goes
 * into the event's layout, under its block of buttons; with both off the menu shows the mod's.
 *
 * The pak starts every file from the copy in force (src/menu-panels-service.ts), so mods of other
 * parts of the interface are not touched. A copy that cannot be read is left alone.
 */
import { readKv3, type Kv3Node } from './kv3.ts';
import { resourceBlock } from './resource.ts';
import { entryAt, type VpkEntry } from './vpk.ts';
import { LAYOUTS, children, moviePanels, panels, rewrite, setAttribute } from './menu-background.ts';
import { t } from './i18n.ts';

const CONTENTS = 'panorama/layout/frontpage_contents.vxml_c';
const HOME = 'panorama/layout/dashboard_page_home.vxml_c';
const FORCE = 'override-background';
/** The background a movie mod, and the app's own, show. */
const MOVIE_BACKGROUND = 'DOTADashboardBackgroundLastMatch';
const TILE = 'CustomLayoutPanel';
/** The event's switch for its art and heroes, beside the tiles' keys. */
export const ART = 'event:art';
/** The event's switch for its block of buttons. */
export const BLOCK = 'event:block';
/** The paths the pak can hold, for tests. */
export const MENU_FILES = { CONTENTS, HOME, DASHBOARD: LAYOUTS.dashboard, MANAGER: LAYOUTS.manager, MOVIE_BACKGROUND };

/** A thing of the main menu that can be hidden. */
export interface MenuItem { key: string; kind: 'tile' | 'art' | 'block'; title: string }
/** A layout read out of pak01 or the copy in force: null when nobody has it. */
export type Read = (file: string) => Buffer | null;

type Obj = Extract<Kv3Node, { kind: 'object' }>;
interface Tile { item: MenuItem; layout: string }
interface Event { layout: string; panel: string }

const text = (n: Kv3Node | undefined, k: string): string | undefined => {
  const v = n?.kind === 'object' ? n.members.get(k) : undefined;
  return v?.kind === 'string' ? v.value : undefined;
};

/** A panel's children, whether stored as one `child` or a list; not changed. */
function kids(n: Obj): Kv3Node[] {
  const list = n.members.get('vecChildren');
  if (list?.kind === 'array') return list.items;
  const one = n.members.get('child');
  return one ? [one] : [];
}

function attr(panel: Obj, name: string): string | undefined {
  const found = kids(panel).find((c) => text(c, 'eType') === 'PANEL_ATTRIBUTE' && text(c, 'name') === name);
  return found?.kind === 'object' ? text(found.members.get('child'), 'name') : undefined;
}

/** Every panel of the tree with its attribute `name`, in order. */
function attributes(n: Kv3Node, name: string, out: [Obj, string][] = []): [Obj, string][] {
  if (n.kind === 'object') {
    if (text(n, 'eType') === 'PANEL') {
      const v = attr(n, name);
      if (v !== undefined) out.push([n, v]);
    }
    for (const v of n.members.values()) attributes(v, name, out);
  } else if (n.kind === 'array') {
    for (const v of n.items) attributes(v, name, out);
  }
  return out;
}

const tree = (file: Buffer): Kv3Node => readKv3(resourceBlock(file, 'LaCo').data).root;

/** A token's words in the game's localization file, whatever its case. */
export function localized(table: string, token: string): string | null {
  const want = `"${token.replace(/^#+/, '').toLowerCase()}"`;
  for (const line of table.split('\n')) {
    const l = line.trimStart();
    if (l.slice(0, want.length).toLowerCase() !== want) continue;
    const words = l.slice(want.length).split('"')[1];
    if (words !== undefined) return words;
  }
  return null;
}

/** `s2r://panorama/layout/x.vxml` as pak01 has it. */
const compiled = (src: string): string => `${src.replace(/^s2r:\/\//, '').toLowerCase().replace(/_c$/, '')}_c`;

/** The words a tile is known by: its title string if it has one, else the first it shows that is
 *  whole without the game's own values. */
function titleOf(found: [Obj, string][], table: string): string | null {
  const words = (titleOnly: boolean): string | null => {
    for (const [, v] of found) {
      if (!v.startsWith('#') || (titleOnly && !v.toLowerCase().includes('title'))) continue;
      const w = localized(table, v);
      if (w !== null && !w.includes('{')) return w;
    }
    return null;
  };
  return words(true) ?? words(false);
}

/** A tile's key, the layout it shows and that layout's name. */
function tileOf(panel: Obj): { key: string; layout: string; stem: string } | null {
  const src = attr(panel, 'layout');
  if (!src) return null;
  const layout = compiled(src);
  const stem = (layout.split('/').pop() ?? layout).replace(/\.vxml_c$/, '');
  return { key: `tile:${attr(panel, 'id') ?? stem}`, layout, stem };
}

function tiles(read: Read, table: string): Tile[] {
  const file = read(CONTENTS);
  if (!file) return [];
  const out: Tile[] = [];
  for (const panel of panels(tree(file), TILE)) {
    const tile = tileOf(panel);
    if (!tile) continue;
    let title: string | null = null;
    const own = read(tile.layout);
    if (own) {
      try { title = titleOf(attributes(tree(own), 'text'), table); } catch { /* titled by its name */ }
    }
    out.push({ item: { key: tile.key, kind: 'tile', title: title ?? tile.stem }, layout: tile.layout });
  }
  return out;
}

/** The classes of the event background's parts: its art and heroes, and its block of buttons. */
const ART_CLASSES = ['ActContainer', 'BackgroundSceneContainer'];
const BLOCK_CLASSES = ['ActUIContainer'];
const hasClass = (classes: string, of: string[]) => classes.split(/\s+/).some((c) => of.includes(c));

/** The background a layout forces on its background manager, if it does. */
const forced = (file: Buffer): string | null => attributes(tree(file), FORCE)[0]?.[1] ?? null;

/** The current event's background: the game forces one, a tile names its event, and its layout
 *  holds that panel with parts known here. */
function event(read: Read, list: Tile[]): { event: Event; parts: string[] } | null {
  const main = read(LAYOUTS.dashboard);
  const panel = main && forced(main);
  if (!panel) return null;
  for (const tile of list) {
    const name = /front_page_cell_(.+)\.vxml_c$/.exec(tile.layout.split('/').pop() ?? '')?.[1];
    if (!name) continue;
    const layout = `panorama/layout/events/${name}/background_${name}.vxml_c`;
    const file = read(layout);
    if (!file) continue;
    const root = tree(file);
    if (!panels(root, panel).length) continue;
    const classes = attributes(root, 'class').map(([, c]) => c);
    const parts: string[] = [];
    if (classes.some((c) => hasClass(c, ART_CLASSES))) parts.push(ART);
    if (classes.some((c) => hasClass(c, BLOCK_CLASSES))) parts.push(BLOCK);
    if (parts.length) return { event: { layout, panel }, parts };
  }
  return null;
}

/** A layout with its background managers forced to `to`, or null when it already is. */
function forcing(file: Buffer, to: string): Buffer | null {
  if (forced(file) === to) return null;
  return rewrite(file, (kv) => {
    for (const p of panels(kv.root, 'DOTADashboardBackgroundManager')) setAttribute(p, FORCE, to);
  });
}

/** What the game has now that can be hidden. `table`: its localization files' text. */
export function menuItems(read: Read, table: string): MenuItem[] {
  const list = tiles(read, table);
  const found = event(read, list);
  const out: MenuItem[] = (found?.parts ?? []).map((key) => ({ key, kind: key === ART ? 'art' : 'block', title: '' }));
  return [...out, ...list.map((tl) => tl.item)];
}

const collapse = (panel: Obj) => setAttribute(panel, 'style', 'visibility: collapse;');

/** Collapse every panel under `root` that has one of these classes. */
function collapseClasses(root: Kv3Node, of: string[]): void {
  if (root.kind === 'object') {
    const classes = text(root, 'eType') === 'PANEL' ? attr(root, 'class') : undefined;
    if (classes !== undefined && hasClass(classes, of)) return collapse(root);
    for (const v of root.members.values()) collapseClasses(v, of);
  } else if (root.kind === 'array') {
    for (const v of root.items) collapseClasses(v, of);
  }
}

/** The home page in force with the game's right column put back, or null when it has one. */
export function withColumn(home: Buffer, game: Buffer): Buffer | null {
  if (panels(tree(home), 'DOTAFrontpageContents').length) return null;
  const column = attributes(tree(game), 'id').find(([, id]) => id === 'TodayPages')?.[0];
  if (!column) return null;
  return rewrite(home, (kv) => {
    const page = panels(kv.root, 'DOTAHomePage')[0];
    if (!page) throw new Error('no home page panel');
    children(page).push(column);
  });
}

/** What the pak takes, and the files in force that could not be read, left as they are. */
export interface MenuBuilt { entries: VpkEntry[]; skipped: string[] }

/**
 * The pak's files with `hidden` (the items' keys) off. `game` reads pak01, `held` the copy in force,
 * `movie` is the background's movie when one is behind the menu.
 */
export function menuEntries(game: Read, held: Read, table: string, hidden: string[], movie: string | null): MenuBuilt {
  const get = (read: Read, f: string): Buffer => {
    const b = read(f);
    if (!b) throw new Error(t('В игре нет файла {0}', f));
    return b;
  };
  const off = (key: string) => hidden.includes(key);
  const list = tiles(game, table);
  const out: MenuBuilt = { entries: [], skipped: [] };
  const put = (file: string, made: () => Buffer | null) => {
    let data: Buffer | null;
    try { data = made(); } catch { out.skipped.push(file); return; }
    if (data) out.entries.push(entryAt(file, data));
  };
  // a file that cannot be had stops the build; a copy that cannot be changed is skipped
  if (list.some((tl) => off(tl.item.key))) {
    const column = get(held, CONTENTS);
    put(CONTENTS, () => rewrite(column, (kv) => {
      for (const panel of panels(kv.root, TILE)) {
        const tile = tileOf(panel);
        if (tile && off(tile.key)) collapse(panel);
      }
    }));
  }
  if (list.some((tl) => !off(tl.item.key))) {
    const [mine, theirs] = [get(held, HOME), get(game, HOME)];
    put(HOME, () => withColumn(mine, theirs));
  }
  const found = event(game, list);
  if (!found) return out;
  const { event: ev, parts } = found;
  const art = parts.includes(ART) && !off(ART);
  const block = parts.includes(BLOCK) && !off(BLOCK);
  // nothing of one's own behind the menu: the event's, with both of its parts collapsed
  const to = !art && !block && movie ? MOVIE_BACKGROUND : ev.panel;
  for (const file of [LAYOUTS.dashboard, LAYOUTS.manager]) {
    put(file, () => {
      const f = get(held, file);
      // the game's manager forces nothing of its own: its main layout names the event's
      return to === ev.panel && forced(f) === null ? null : forcing(f, to);
    });
  }
  if (to === ev.panel && !(art && block)) {
    const own = get(held, ev.layout);
    put(ev.layout, () => rewrite(own, (kv) => {
      if (!art) collapseClasses(kv.root, ART_CLASSES);
      if (!block) collapseClasses(kv.root, BLOCK_CLASSES);
      // the movie behind the block, where the art was
      if (!art && movie) {
        const panel = panels(kv.root, ev.panel)[0];
        if (!panel) throw new Error('no event panel');
        const made = moviePanels({ dim: 0, blur: 0 }, panel, movie);
        const list2 = children(panel);
        const at = list2.findIndex((c) => text(c, 'eType') === 'PANEL');
        list2.splice(at < 0 ? list2.length : at, 0, ...made);
      }
    }));
  }
  return out;
}

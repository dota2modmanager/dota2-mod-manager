/* A My mods row as the components draw it (library/model.ts), out of a record from main. */
import { COSMETIC_PREFIX } from '../../core/constants.ts';
import { matchLabel } from '../../core/installed.ts';
import { catName, catIcon } from '../../core/categories.ts';
import { isCursorRec, isFontRec, isCosmeticRec, effectNames } from '../../core/records.ts';
import { staleFix, staleTerrainText } from '../../core/terrain-age.ts';
import { fmtMB } from '../../ui/format.ts';
import { cosmeticName } from '../../ui/cosmetic-name.ts';
import { catalogName, catalogLabel } from '../../ui/catalog-name.ts';
import { isVideo } from '../../ui/media.ts';
import { recPreviewUrl } from '../../ui/thumb.ts';
import { extThumb, recThumb } from '../../library/thumbs.ts';
import { memberKey } from '../../library/selection.ts';
import { pakFileName } from '../../library/order.ts';
import type { ExternalRowModel, PackRowModel, RowModel, Tag } from '../../library/model.ts';
import type { Cover, ExternalFile, LibRecord } from '../../library/types.ts';
import { fileLabelKey, labelFor, recLabelKey } from '../../library/labels.ts';
import { lib } from './state.ts';
import { configIssue, isDelisted } from './delisted.ts';

/* Mods that carry item-schema changes: their model installs like any other, but the effects and
 * icons only exist once the schema patch is on. Say which of the two it is. */
/* A pak the app built itself (a map, music, a menu look): what it is for is the row's own name. */
function ownFileTag(rec: LibRecord): Tag | null {
  if (!rec.generated) return null;
  return { cls: '', icon: 'lock', text: L`файл менеджера`, title: L`Этот файл собрало приложение для «${rec.name}». Не удаляй его вручную: мод убирается здесь, а пропавший файл приложение соберёт заново при запуске.` };
}

function schemaTag(rec: LibRecord): Tag | null {
  if (!rec.schemaCount) return null;
  return rec.schemaLive
    ? { cls: 'schema', icon: 'auto_awesome', text: L`эффекты`, title: L`Мод меняет схему предметов: его эффекты и иконки собраны в общую таблицу` }
    : { cls: 'schema off', icon: 'error', text: L`нужны правки`, title: L`Мод меняет схему предметов. Без правок схемы встанет только модель — эффекты и иконки работать не будут.` };
}

/* Installed, switched on, and still not the one the game loads: two mods carry the same file and
 * the one loaded first wins it. The fix is the load order, which right-click offers. */
function coveredTag(x: { coveredBy?: Cover[]; enabled: boolean }): Tag | null {
  const by = x.coveredBy;
  if (!by || !by.length || !x.enabled) return null;
  const total = by.reduce((n, c) => n + c.files, 0);
  const who = by.map((c) => `«${catalogName(c.name)}» (${c.files})`).join(', ');
  return { cls: 'covered', icon: 'layers', text: L`перекрыт`, opens: 'covers',
    title: L`Файлов перекрыто: ${total} — ${who}. Побеждает мод, который загружается раньше; порядок меняется правой кнопкой.` };
}

/* A whole-map terrain the game's new map left behind (core/terrain-age.ts). Clickable when a fix
 * is on offer — the author's new build or a rebuild of one's own map; when the author has not
 * updated yet, the pill is not a promise: it just says so in its title. */
function staleMapTag(rec: LibRecord): Tag | null {
  if (!rec.staleMap) return null;
  const fix = staleFix(rec);
  const tag: Tag = { cls: 'stale', icon: 'history', text: L`старая карта`, title: staleTerrainText(rec) };
  if (fix === 'update' || fix === 'rebuild') tag.opens = 'staleMap';
  return tag;
}

/* A Dota update changed files this mod replaces, so the mod now puts the old versions back over
 * the new ones. Most of the time nothing shows; when something does, this is the mod to look at,
 * and its author the one to rebuild it. */
function prePatchTag(rec: LibRecord): Tag | null {
  const p = rec.prePatch;
  if (!p || (!p.changed && !p.removed)) return null;
  const build = p.since ? ` ${p.since}` : '';
  const changed = p.changed ? L`Dota${build} поменяла файлы, которые подменяет этот мод: ${p.changed}. Мод возвращает их старые версии, и если в игре что-то выглядит не так, начни с него. Автору пора пересобрать мод.` : '';
  const removed = p.removed ? L`Dota${build} убрала файлы, которые подменяет этот мод: ${p.removed}. Эта часть мода больше ни на что не действует.` : '';
  return { cls: 'stale', icon: 'history', text: L`до патча`, opens: 'prePatch', title: [changed, removed].filter(Boolean).join(' ') };
}

const known = <T>(list: (T | null)[]): T[] => list.filter((x): x is T => x !== null);

/* What the maintainers marked about this mod after it shipped: known to misbehave, or revoked
 * because it does harm (a black screen in a match). The words are the config's own. */
function issueTag(rec: LibRecord): Tag | null {
  const issue = configIssue(rec);
  if (!issue) return null;
  return issue.revoked
    ? { cls: 'stale', icon: 'gpp_bad', text: L`отозван`, title: `${issue.text} ${L`Удали его: так советуют те, кто ведёт каталог.`}` }
    : { cls: 'stale', icon: 'report', text: L`известная проблема`, title: issue.text };
}

export function modRow(rec: LibRecord, index: number): RowModel {
  const cosmetic = isCosmeticRec(rec);
  const place = lib.order.get(rec.id);
  // the user's own name goes first, and the one the mod came with stays readable under it
  const label = labelFor(recLabelKey(rec.id));
  const kind = cosmetic ? catName(COSMETIC_PREFIX + rec.slot) + effectNames(rec) : catName(rec.categoryId);
  return {
    kind: 'mod',
    id: rec.id,
    name: label || (cosmetic ? cosmeticName(rec.name) : rec.name),
    styleLabel: rec.styleLabel || null,
    enabled: rec.enabled,
    selected: lib.sel.has(rec.id),
    selectable: !isFontRec(rec),
    order: place ? place.index : null,
    index,
    lift: lib.moved === rec.id,
    thumb: cosmetic ? { icon: null } : recThumb(rec),
    cosmetic: cosmetic ? { name: rec.name, icon: catIcon(COSMETIC_PREFIX + rec.slot) } : null,
    tags: known([
      rec.match ? { cls: 'match', text: matchLabel(rec.match) } : rec.info ? { cls: '', text: catalogLabel(rec.info) } : null,
      ownFileTag(rec),
      schemaTag(rec),
      coveredTag(rec),
      staleMapTag(rec),
      prePatchTag(rec),
      rec.updateAvailable ? { cls: 'update', icon: 'upgrade', text: L`новая версия`, title: L`Автор выложил новую версию мода. Обнови его правой кнопкой: файл скачается заново, а место в порядке загрузки и включённость останутся.` } : null,
      issueTag(rec),
      isDelisted(rec) ? { cls: 'stale', icon: 'block', text: L`убран из каталога`, title: L`Этого мода больше нет в каталоге: его сняли автор или каталог, обновлений не будет. Если в игре с ним что-то не так, удали его.` } : null,
    ]),
    meta: label ? `${catalogName(rec.name)} · ${kind}` : kind,
    pakFile: pakFileName(rec),
    toggle: isFontRec(rec) ? null : {
      title: isCursorRec(rec) ? L`Курсор в игре может быть только один — этот выключит остальные`
        : cosmetic ? L`На один слот — только один активный вид` : null,
    },
    adoptable: Boolean(rec.match),
  };
}

export function packRow(rec: LibRecord, index: number): PackRowModel {
  const members = rec.members || [];
  const place = lib.order.get(rec.id);
  // four empty boxes say nothing a single "several heroes in one" stand-in would not say better
  let cells: PackRowModel['cells'] = null;
  if (members.some((m) => recPreviewUrl(m))) {
    const four: NonNullable<PackRowModel['cells']> = members.slice(0, 4).map((m) => {
      const p = recPreviewUrl(m);
      return p ? { url: p, video: isVideo(p) } : { icon: catIcon(m.categoryId) };
    });
    while (four.length < 4) four.push(null);
    cells = four;
  }
  return {
    kind: 'pack',
    id: rec.id,
    name: labelFor(recLabelKey(rec.id)) || rec.name,
    enabled: rec.enabled,
    selected: lib.sel.has(rec.id),
    open: lib.open.has(rec.id),
    order: place ? place.index : null,
    index,
    lift: lib.moved === rec.id,
    cells,
    standIn: { key: 'generic:pack', icon: 'auto_awesome' },
    onCount: members.filter((m) => m.enabled).length,
    pakFile: pakFileName(rec),
    members: members.map((m) => ({
      key: memberKey(rec.id, m.id),
      id: m.id,
      name: m.name,
      styleLabel: m.styleLabel || null,
      enabled: m.enabled,
      selected: lib.sel.has(memberKey(rec.id, m.id)),
      meta: m.info || catName(m.categoryId),
      thumb: recThumb(m),
    })),
  };
}

export function externalRow(f: ExternalFile): ExternalRowModel {
  const simple = f.kind === 'cursor' || f.kind === 'font'; // whole-folder sets: adopted, never switched
  const own = simple ? null : labelFor(fileLabelKey(f.key));
  const name = f.kind === 'cursor' ? L`Курсор в игре` : own || f.name;
  const label: Tag | null = f.own
    ? { cls: '', icon: 'lock', text: L`файл менеджера`, title: L`Этот файл собрало приложение, он нужен модам. Не удаляй его вручную: пропавший файл приложение соберёт заново при запуске.` }
    : f.duplicateOf
    ? { cls: 'dup', icon: 'content_copy', text: L`копия`, title: L`Тот же файл уже стоит как «${f.duplicateOf}» — эта копия лишняя` }
    : f.match ? { cls: 'match', text: matchLabel(f.match) }
      : f.info ? { cls: '', text: f.info } : null;
  // what the row is, then where it lives: the file name is what the user sees in the folder
  const what = f.kind === 'cursor' ? 'resource/cursor'
    : f.kind === 'font' ? L`шрифт · panorama/fonts`
      : f.own ? L`собран приложением, не удалять`
      : f.duplicateOf ? L`копия «${f.duplicateOf}»`
        : f.match ? L`мод из каталога` : f.info ? L`опознан по содержимому` : L`внешний файл`;
  // under the user's own name, the name the app found for the file is still worth reading
  const sub = own && f.name !== f.fileName ? `${f.name} · ${what}` : what;
  return {
    key: f.key,
    name,
    enabled: f.enabled,
    dup: Boolean(f.duplicateOf),
    thumb: extThumb(f),
    tags: known([label, coveredTag(f)]),
    fileName: !simple && f.fileName && f.fileName !== name ? f.fileName : null,
    size: simple ? null : `${fmtMB(f.size)} MB`,
    sub,
    simple,
    own: Boolean(f.own),
    adopt: f.duplicateOf || f.own ? null : {
      title: f.match ? L`Привязать к каталогу и управлять как обычным модом` : L`Взять файл к себе — дальше как у обычного мода`,
    },
    splittable: (f.subjects || 0) >= 2,
    labelled: Boolean(own),
  };
}

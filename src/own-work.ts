/* Which of the user's mods are theirs to send to the catalog (main's tools/own_work.rs).
 *
 * A file they dragged in that the catalog does not know is theirs. A mod one of the app's tools
 * made is theirs only when it holds real work: a hero painted part by part in several colours,
 * sounds of their own for a few events, an effect changed in a few ways. A pick of what the game
 * already has (a set in one colour, a HUD scale) is not a catalog mod. A catalog mod, a cursor
 * set and a file out of somebody's shared preset are not theirs at all. Their own music never
 * goes: it rewrites every music pack's event files, and a copy would break the game after the
 * next Dota update.
 *
 * A pack is theirs when every switched-on piece is: some real work carries picks along with it,
 * and picks alone count once there are enough of them.
 */
import { t } from './i18n.ts';
import { isCursorRecord } from './cursors.ts';
import type { LibFile } from './types.ts';

const PAINT_LAYERS = 3;
const PAINT_COLORS = 2;
const SOUND_EVENTS = 3;
const EFFECT_CHANGES = 3;
const PACK_PIECES = 4;

/** A record or a pack member, as far as this reads it. */
type Rec = Record<string, unknown>;

const isObject = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v);
const truthy = (v: unknown) => !!v;
const sizeOf = (v: unknown) => (Array.isArray(v) ? v.length : isObject(v) ? Object.keys(v).length : 0);

/** The fields that say where a mod came from: kept on a pack member, and back on the mod taken out. */
export function origin(rec: Rec): Rec {
  return Object.fromEntries((['generated', 'shared'] as const).filter((k) => truthy(rec[k])).map((k) => [k, rec[k]]));
}

const musicStays = () => t('Своя музыка не уходит в каталог: она переписывает файлы событий всех музыкальных паков, и после обновления Доты чужая копия сломает игру. У тебя она пересобирается сама');

/** Ok, or what the mod lacks before it can go to the catalog. */
export type Verdict = { ok: true } | { ok: false; why: string };
const OK: Verdict = { ok: true };
const no = (why: string): Verdict => ({ ok: false, why });

/**
 * Whether a mod is the user's own and enough of it to publish: null when it is not theirs to send
 * (no menu item at all), else the verdict.
 * @param inCatalog whether a fingerprint is a catalog mod's
 */
export function ownWork(rec: Rec, inCatalog: (fp: string) => boolean): Verdict | null {
  if (rec.kind === 'pack') return packWork(rec, inCatalog);
  const generated = isObject(rec.generated) ? rec.generated : null;
  const imported = rec.categoryId === 'imported';
  if (!(generated || imported) || truthy(rec.shared) || isCursorRecord({ files: (Array.isArray(rec.files) ? rec.files : []) as LibFile[] })) return null;
  const fp = [rec.fpOriginal, rec.fp].find((f): f is string => typeof f === 'string' && f !== '');
  if (!generated) return fp && inCatalog(fp) ? null : OK;
  const thin = (hint: string) => no(t('Для каталога здесь мало своей работы: {0}', hint));
  if (generated.paint) {
    const layers = isObject(generated.layers) ? Object.values(generated.layers) : [];
    const colors = new Set(layers.map((v) => JSON.stringify(v).toLowerCase()));
    return layers.length >= PAINT_LAYERS && colors.size >= PAINT_COLORS ? OK
      : thin(t('перекрась хотя бы {0} части в {1} разных цвета', PAINT_LAYERS, PAINT_COLORS));
  }
  if (generated.sounds) return sizeOf(generated.edits) >= SOUND_EVENTS ? OK : thin(t('замени звуки хотя бы у {0} событий', SOUND_EVENTS));
  if (generated.music) return no(musicStays());
  if (generated.effect) {
    const edits = isObject(generated.edits) ? Object.values(generated.edits) : [];
    const changes = edits.reduce<number>((n, e) => n + (isObject(e) ? Object.values(e).filter((v) => v !== null).length : 0), 0);
    return changes >= EFFECT_CHANGES ? OK : thin(t('поменяй у эффекта хотя бы {0} настройки', EFFECT_CHANGES));
  }
  return thin(t('это выбор из того, что уже есть в игре, а не свой мод'));
}

function packWork(rec: Rec, inCatalog: (fp: string) => boolean): Verdict | null {
  const on = (Array.isArray(rec.members) ? rec.members : []).filter((m): m is Rec => isObject(m) && m.enabled !== false);
  if (on.some((m) => isObject(m.generated) && m.generated.music)) return no(musicStays());
  const verdicts = on.map((m) => ownWork(m, inCatalog));
  if (verdicts.every((v) => v === null)) return null;
  const foreign = on.filter((_, i) => verdicts[i] === null).map((m) => String(m.name ?? ''));
  if (foreign.length) {
    const names = foreign.slice(0, 3).join(', ') + (foreign.length > 3 ? ', ...' : '');
    return no(t('В паке есть моды, сделанные не тобой: {0}. Выключи их или убери из пака', names));
  }
  if (verdicts.some((v) => v?.ok) || on.length >= PACK_PIECES) return OK;
  return no(t('Для каталога здесь мало своей работы: добавь в пак перекраску по частям, свои звуки или эффект, или собери его хотя бы из {0} своих модов', PACK_PIECES));
}

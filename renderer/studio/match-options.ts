/* Match options moved out of Settings into Workshop windows (views/studio.ts, studio-options.ts):
 * which tiles report as on, which windows require the item table, and the model each window draws. */
import type { AppSettings } from '../api/app.ts';
import type { EveryoneModel, StockLookModel } from '../settings/GameFilesBlock.tsx';

export type MatchOptionKind = 'match-looks' | 'match-wards' | 'match-plus';

export interface MatchOptionsModel {
  kind: MatchOptionKind;
  tableOn: boolean;
  everyone: EveryoneModel;
  stockLook: StockLookModel;
  stockPortraits: boolean;
  stockWards: boolean;
  stockCouriers: boolean;
  wardRings: boolean;
  forceDotaPlus: boolean;
  allEmoticons: boolean;
}

type SettingsLike = Partial<AppSettings> | null | undefined;

/** Any toggle in the "Вид героев у всех" window is on. */
export const matchLooksOn = (s: SettingsLike): boolean =>
  Boolean(s?.everyoneWearsMine || s?.stockLookOn || s?.heroPortraitsStock);

/** Any toggle in the "Варды и курьеры" window is on. */
export const matchWardsOn = (s: SettingsLike): boolean =>
  Boolean(s?.stockWards || s?.stockCouriers || s?.wardRings);

/** Any toggle in the "Dota Plus и чат" window is on. */
export const matchPlusOn = (s: SettingsLike): boolean =>
  Boolean(s?.forceDotaPlus || s?.allEmoticons);

/** True for windows that carry toggles disabled while the item table is off. */
export const needsItemTable = (kind: MatchOptionKind): boolean =>
  kind === 'match-looks' || kind === 'match-wards';

/** Add or remove a hero id in an exclusion list without mutating the input. */
export const toggleExcluded = (list: string[], id: string): string[] =>
  (list.includes(id) ? list.filter((h) => h !== id) : [...list, id]);

/** Shape the stored settings into what MatchOptionsModal draws. */
export function matchModel(kind: MatchOptionKind, s: SettingsLike): MatchOptionsModel {
  return {
    kind,
    tableOn: Boolean(s?.schemaPatch),
    everyone: {
      on: s?.everyoneWearsMine === true,
      built: s?.everyoneBuilt ?? [],
      excluded: s?.everyoneExcluded ?? [],
      leftOut: s?.everyoneLeftOut ?? [],
    },
    stockLook: {
      on: s?.stockLookOn === true,
      heroes: s?.stockLookHeroes ?? [],
      excluded: s?.stockLookExcluded ?? [],
      leftOut: s?.stockLookLeftOut ?? [],
    },
    stockPortraits: s?.heroPortraitsStock === true,
    stockWards: s?.stockWards === true,
    stockCouriers: s?.stockCouriers === true,
    wardRings: s?.wardRings === true,
    forceDotaPlus: s?.forceDotaPlus === true,
    allEmoticons: s?.allEmoticons === true,
  };
}

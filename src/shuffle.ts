/* Shuffle: a category of looks from the game, or a hero with looks saved in the Hero builder, gets
 * another look from the player's list each time Dota closes. Dota reads the item table once, at its start, so the look changes between launches and
 * never in the middle of one.
 *
 * Two things roll. A close of Dota, told by match mode (src/match-mode.ts onRunning), which owns that
 * moment: the roll only changes the library and match mode's own build writes it, so one close is one
 * build. And the ReShuffle button, which asks for a build of its own. Either is all or nothing: a
 * build that is cancelled or fails takes the roll back with it (src/shuffle-undo.ts).
 */
import { t } from './i18n.ts';
import { cosmeticOptions } from './schema-items.ts';
import { errorText } from './error-text.ts';
import { rollAll, type RollDeps } from './shuffle-roll.ts';
import { createShuffleUndo, type ListBefore } from './shuffle-undo.ts';
import { currentGroups, equippedIn, heroOfGroup, isGroup, setMember, setSwitch, wornBy } from './shuffle-state.ts';
import type { createSchemaService } from './schema-service.ts';
import type { Settings } from './settings.ts';
import type { Library } from './library.ts';

type SchemaService = Pick<ReturnType<typeof createSchemaService>, 'vanilla' | 'pickCosmetic' | 'wearLook' | 'refreshInBackground' | 'busy' | 'onBusy'>;

/** What the window draws from (renderer/api/app.ts ShuffleState). */
export interface ShuffleView {
  groups: Record<string, { ids: string[]; on: boolean }>;
  /** why ReShuffle cannot be pressed now, in the user's language, or null */
  refusal: string | null;
}

/** What the shuffle is handed. */
export interface ShuffleDeps {
  settings: Pick<Settings, 'get' | 'set'>;
  library: Pick<Library, 'list' | 'find' | 'update' | 'removeRecord' | 'save'>;
  schemaService: SchemaService;
  /** Dota open or the looks switched off remotely (src/feature-gate.ts) */
  blocked: (feature: string) => { error: string } | null;
  /** the master switch */
  modsOff: () => boolean;
  /** Restart & play, or a plan's build, under way (src/match-plan.ts restarting) */
  restarting: () => { error: string } | null;
  /** to the window. `shuffle:changed` with nothing: other looks are on; 'lists': read the lists again; 'refusal': ask again whether ReShuffle can run */
  send: (channel: string, what?: 'lists' | 'refusal') => void;
  log: (msg: string) => void;
  random?: (n: number) => number;
}

/** The shuffle over the app's services. */
export function createShuffle(deps: ShuffleDeps) {
  const { settings, library, schemaService, log } = deps;
  const rollDeps: RollDeps = {
    settings, library, log, random: deps.random,
    options: (slot) => cosmeticOptions(schemaService.vanilla(), slot),
    pick: (slot, itemId, name) => schemaService.pickCosmetic(slot, itemId, name, '', { write: false }),
    tableOn: () => settings.get('schemaPatch') === true,
    looks: (hero) => (settings.get('itemLooks') || []).filter((l) => l.hero === hero),
    wear: (hero, picks) => schemaService.wearLook(hero, picks, { write: false }),
  };
  // the game watch says "closed" at every start of the app and every reload of the window too
  let sawOpen = false;

  const anyOn = () => Object.values(currentGroups(settings, library)).some((g) => g.on);

  function refusal(): string | null {
    if (!settings.get('dotaGamePath')) return t('Путь к Dota 2 не задан');
    const stop = deps.blocked('cosmetics') ?? deps.restarting();
    if (stop) return stop.error;
    if (deps.modsOff()) return t('Моды выключены');
    if (schemaService.busy()) return t('Подожди, пока соберутся предметы');
    return null;
  }

  const undo = createShuffleUndo({
    settings, library, log, busy: () => schemaService.busy(),
    tell: () => { deps.send('shuffle:changed'); deps.send('shuffle:changed', 'lists'); },
  });

  // ReShuffle waits for a build, whoever asked for it, and a build says nothing to the window by itself
  schemaService.onBusy(() => { undo.buildChanged(); deps.send('shuffle:changed', 'refusal'); });

  function state(): ShuffleView {
    const groups = Object.fromEntries(Object.entries(currentGroups(settings, library)).map(([id, g]) => [id, { ids: g.ids, on: g.on }]));
    return { groups, refusal: refusal() };
  }

  /**
   * Other looks on now, on everything that shuffles or on one group, and the game written with them.
   * @param all  Shuffle all's group, with its list and switch from before it
   */
  async function rollNow(only?: string, all?: { group: string; list: ListBefore }) {
    const why = refusal();
    if (why) return { error: why, ...state() };
    let rolled: number;
    try { rolled = undo.roll(() => rollAll(rollDeps, only), all); } catch (err) { return { error: errorText(err), ...state() }; }
    if (!rolled) return { ok: true as const, rolled, ...state() };
    deps.send('shuffle:changed');
    // Shuffle all's list and switch show while the build runs, not only once it has answered
    if (all) deps.send('shuffle:changed', 'lists');
    const built = await undo.carry(schemaService.refreshInBackground());
    if (built.error) return { error: built.error, ...state() };
    if (built.cancelled) return { ok: true as const, rolled: 0, cancelled: true as const, ...state() };
    return { ok: true as const, rolled, ...state() };
  }

  return {
    state,
    /** Cancel on the build bar, run through here so that the lists and switches go back with the looks. */
    cancelling: undo.cancelling,
    /** The answer of a build that may be writing a roll, passed on: a failed one takes the roll back. */
    carry: undo.carry,

    member(group: string, ids: string | string[], member: boolean) {
      if (!isGroup(group)) return { error: t('Образ не найден') };
      const empty = (currentGroups(settings, library)[group]?.ids.length ?? 0) === 0;
      setMember(settings, library, group, ids, member);
      // A look flagged from its card. One id is a card; a list of them is given whole and stays as given.
      // Into an empty list the equipped look goes in with it, so that the list can shuffle at once. Only
      // then: a list with a look in it needs one more and no more, and one the player took out stays out.
      // Once the list has two looks it can shuffle, so the shuffle starts if it was off, whatever the reason.
      if (member && typeof ids === 'string' && (heroOfGroup(group) || rollDeps.tableOn())) {
        const equipped = empty ? equippedIn(settings, library, group) : '';
        if (equipped && equipped !== ids) setMember(settings, library, group, equipped, true);
        const now = currentGroups(settings, library)[group];
        if (now && !now.on && now.ids.length >= 2) setSwitch(settings, library, group, true);
      }
      undo.edited(group);
      return { ok: true as const, ...state() };
    },
    setSwitch(group: string, on: boolean) {
      if (!isGroup(group)) return { error: t('Образ не найден') };
      setSwitch(settings, library, group, on);
      undo.edited(group);
      return { ok: true as const, ...state() };
    },

    /**
     * Shuffle all: these looks into the list, the shuffle on, and on a group with nothing equipped one
     * of them now. Where ReShuffle could not run now that last part is left to the roll at Dota's close.
     */
    async fill(group: string, ids: string[]) {
      if (!isGroup(group)) return { error: t('Образ не найден') };
      undo.mark();
      const had = currentGroups(settings, library)[group];
      const list = had ? { ids: [...had.ids], on: had.on } : null;
      setMember(settings, library, group, ids, true);
      setSwitch(settings, library, group, true);
      if (wornBy(library, group) || refusal()) {
        undo.edited(group);
        undo.unmark();
        return { ok: true as const, rolled: 0, ...state() };
      }
      return rollNow(group, { group, list });
    },

    /** ReShuffle, or with a group a category's own button in the rail. */
    async roll(only?: string) {
      if (only !== undefined && !isGroup(only)) return { error: t('Образ не найден') };
      return rollNow(only);
    },

    /** Dota was seen open. */
    opened() { sawOpen = true; },

    /**
     * Dota was seen closed. `normal` false: Restart & play closed it to start it again, which is the
     * same game going on. `midMatch`: match mode last heard of a match still being played, so this is
     * a crash or a quit the player reconnects after, and they keep the looks they had. True when a
     * look changed, and the close's build has to write it.
     */
    closed(normal: boolean, midMatch = false): boolean {
      const played = sawOpen;
      sawOpen = false;
      if (!played || !normal) return false;
      try {
        if (!anyOn()) return false;
        if (midMatch) { log('shuffle: not rolled: Dota closed in the middle of a match'); return false; }
        const why = !settings.get('dotaGamePath') ? 'no game path' : deps.modsOff() ? 'the mods are off' : deps.blocked('cosmetics')?.error;
        if (why) { log(`shuffle: not rolled: ${why}`); return false; }
        const rolled = undo.roll(() => rollAll(rollDeps));
        if (!rolled) return false;
        log(`shuffle: Dota closed, ${rolled} look(s) rolled`);
        deps.send('shuffle:changed');
        return true;
      } catch (err) {
        // the close is match mode's to finish whatever happens here
        log(`shuffle: not rolled: ${errorText(err)}`);
        return false;
      }
    },
  };
}

/** What src/ipc-shuffle.ts and match mode are handed. */
export type Shuffle = ReturnType<typeof createShuffle>;

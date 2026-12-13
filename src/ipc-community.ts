/* The community presets' channels (main's owner_community.rs): the list with your votes on it,
 * publishing a preset of yours, taking one down, voting, and taking somebody else's preset in and
 * putting it on. The presets live on the catalog's account service (src/community-presets.ts);
 * writing goes through the session likes use (src/cloud-social.ts), signed in from the title bar.
 */
import { electron } from './electron.ts';
import { t } from './i18n.ts';
import { createCommunityPresets, isPresetId, normalizeMine, said, MAX_ABOUT, MAX_NAME } from './community-presets.ts';
import { presetFlowsFor } from './preset-install.ts';
import type { AppContext } from './app-context.ts';
import type { Preset, PresetEntry } from './types.ts';

/** Register this module's channels, over the services src/main.ts hands it. */
export function registerCommunityIpc({
  social, library, presets, installer, schemaService, adoptImportedFiles, afterDeployMaster, disableOtherCursors, sendProgress, blocked, deployAndApply, settings, diag,
}: Pick<AppContext, 'social' | 'library' | 'presets' | 'installer' | 'schemaService' | 'adoptImportedFiles' | 'afterDeployMaster' | 'disableOtherCursors' | 'sendProgress' | 'blocked' | 'deployAndApply' | 'settings' | 'diag'>): void {
  const { ipcMain, app } = electron();
  let store: ReturnType<typeof createCommunityPresets> | null = null;
  const com = () => (store ||= createCommunityPresets({ userData: app.getPath('userData'), log: diag }));
  const flows = presetFlowsFor({ installer, library, schemaService, presets, adoptImportedFiles, afterDeployMaster, disableOtherCursors, sendProgress, blocked, deployAndApply, settings, diag });
  const gone = () => ({ error: t('Пресет уже снят с публикации') });
  const service = () => {
    const api = social.api();
    if (!api) throw new Error(t('Пресеты сообщества пока выключены'));
    return api;
  };
  /** The preset a community one was taken as, by its id in the taken preset's source. */
  const takenFrom = (id: string) => library.listPresets().find((p) => p.source?.community === id) ?? null;

  // The list as the window draws it: each preset with your vote, whether it is yours, and the
  // preset it became if you took it. `refresh` asks the service for the list and for your part of it.
  ipcMain.handle('community:list', async (e, refresh) => {
    const api = social.api();
    if (!api) return { enabled: false, signedIn: false, presets: [] };
    let error: string | null = null;
    let list = com().list();
    if (refresh) {
      try { list = await com().refresh(api); } catch (err) {
        error = (err as Error).message.startsWith('JSON')
          ? t('Список пресетов сообщества пришёл повреждённым')
          : t('Не удалось обновить пресеты сообщества — показан последний список');
      }
    }
    if (!social.signedIn()) com().setMine(null);
    else if (refresh || !com().mine()) {
      try { com().setMine(normalizeMine(await social.request(api, 'GET', 'api/presets/mine'))); } catch (err) {
        diag(`community presets, mine: ${(err as Error).message}`);
      }
    }
    const mine = (social.signedIn() && com().mine()) || { presets: [] as string[], votes: {} as Record<string, number>, canPublish: false, moderator: false };
    return {
      enabled: true,
      signedIn: social.signedIn(),
      canPublish: mine.canPublish,
      moderator: mine.moderator,
      presets: list.map((p) => {
        const taken = takenFrom(p.id);
        return { ...p, mine: mine.presets.includes(p.id), vote: mine.votes[p.id] ?? 0, taken: taken ? { id: taken.id, wanted: !!taken.wanted } : null };
      }),
      error,
    };
  });

  ipcMain.handle('community:publish', async (e, id, about) => {
    try {
      const api = service();
      const preset = library.getPreset(String(id));
      if (!preset) return { error: t('Пресет не найден') };
      const link = await presets.presetShareLink(preset);
      if ('error' in link) return link;
      const body = { name: preset.name.trim().slice(0, MAX_NAME), about: about ? String(about).slice(0, MAX_ABOUT) : '', code: link.code };
      const r = await social.request(api, 'POST', 'api/presets', body) as { id?: unknown } | null;
      if (!isPresetId(r?.id)) return { error: t('Сервис каталога не ответил') };
      com().published(r.id);
      // the preset remembers where it went, so its card and the share window can say so
      const source = { ...(preset.source ?? {}), published: r.id } as Preset['source'];
      library.updatePreset(preset.id, { source });
      return { ok: true, id: r.id, count: link.count, skipped: link.skipped };
    } catch (err) { return { error: said(err) }; }
  });

  ipcMain.handle('community:unpublish', async (e, id) => {
    if (!isPresetId(id)) return gone();
    try {
      await social.request(service(), 'DELETE', `api/presets/${id}`);
      com().forget(id);
      for (const p of library.listPresets().filter((x) => x.source?.published === id)) {
        const source = { ...p.source } as NonNullable<Preset['source']>;
        delete source.published;
        library.updatePreset(p.id, { source });
      }
      return { ok: true };
    } catch (err) { return { error: said(err) }; }
  });

  ipcMain.handle('community:vote', async (e, id, value) => {
    if (!isPresetId(id)) return gone();
    const v = Math.round(Math.min(Math.max(typeof value === 'number' && Number.isFinite(value) ? value : 0, -1), 1));
    try {
      const api = service();
      const r = (v === 0
        ? await social.request(api, 'DELETE', `api/presets/${id}/vote`)
        : await social.request(api, 'PUT', `api/presets/${id}/vote?value=${v}`)) as Record<string, unknown> | null;
      const n = (k: string) => { const x = r?.[k]; return typeof x === 'number' && Number.isFinite(x) && x >= 0 ? Math.trunc(x) : 0; };
      const vote = typeof r?.vote === 'number' && [-1, 0, 1].includes(r.vote) ? r.vote : v;
      com().counted(id, n('likes'), n('dislikes'));
      com().voted(id, vote);
      return { ok: true, vote, likes: n('likes'), dislikes: n('dislikes') };
    } catch (err) { return { error: said(err) }; }
  });

  // Somebody's preset added as a received one and installed, or, taken before, put on again.
  ipcMain.handle('community:take', async (e, id) => {
    const p = com().get(String(id));
    if (!p) return gone();
    let preset = takenFrom(p.id);
    if (!preset) {
      const made = library.addSharedPreset({ name: p.name, note: p.about, author: p.author, wanted: p.mods as PresetEntry[] });
      preset = library.updatePreset(made.id, { source: { ...made.source!, community: p.id } }) ?? made;
    }
    return preset.wanted ? flows.resolve(preset as Preset & { wanted: PresetEntry[] }) : flows.applyOwn(preset);
  });
}

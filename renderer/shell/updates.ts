/* News that arrives while the window is open: a new version of the app, and Dota patching itself
 * underneath the mods. */
import { state } from '../core/store.ts';
import { render } from '../core/router.ts';
import { switchOffStaleTerrains } from '../core/terrain-age.ts';
import { forgetPatchImpact } from '../core/patch-impact.ts';
import { refreshInstalledIndex } from '../core/installed.ts';
import { esc } from '../ui/format.ts';
import { toast } from '../ui/toast.ts';
import { reportDialog } from '../ui/report.ts';
import type { BisectState } from '../api/app.ts';

/** A bar along the bottom of the window, with its buttons wired by the caller. */
function updateBar(html: string): HTMLElement {
  const bar = document.createElement('div');
  bar.className = 'update-bar';
  bar.innerHTML = html;
  document.body.appendChild(bar);
  return bar;
}
const on = (bar: HTMLElement, id: string, fn: (btn: HTMLButtonElement) => void) =>
  bar.querySelector<HTMLButtonElement>(`#${id}`)?.addEventListener('click', (e) => fn(e.currentTarget as HTMLButtonElement));

window.api.update.onUpdate((evt) => {
  if (evt.type === 'available') {
    toast(L`Найдено обновление v${evt.version} — скачиваю в фоне…`, 'ok', 6000);
  } else if (evt.type === 'portable') {
    // A portable copy cannot install over itself, so the new build is fetched to sit beside it and
    // this turns into "it is there, go run it". Nothing on disk is replaced.
    const bar = updateBar(`
      <span class="ms">system_update_alt</span>
      <span>${L`Вышла версия `}<b>v${esc(evt.version)}</b></span>
      <button class="btn btn-sm btn-primary" id="portableGetBtn">${L`Скачать рядом`}</button>
      <button class="btn btn-sm btn-ghost" id="portableLaterBtn">${L`Позже`}</button>`);
    on(bar, 'portableLaterBtn', () => bar.remove());
    on(bar, 'portableGetBtn', async (btn) => {
      btn.disabled = true;
      const r = await window.api.update.fetchPortable();
      if (r?.error) { toast(r.error, 'error', 7000); btn.disabled = false; return; }
      bar.innerHTML = `
        <span class="ms">check_circle</span>
        <span>${L`Новая версия лежит рядом: `}<b>${esc(r.name)}</b>${L`. Закрой это окно и запусти её.`}</span>
        <button class="btn btn-sm btn-primary" id="portableShowBtn">${L`Показать файл`}</button>
        <button class="btn btn-sm btn-ghost" id="portableCloseBtn">${L`Понятно`}</button>`;
      on(bar, 'portableShowBtn', () => window.api.update.revealPortable(r.path));
      on(bar, 'portableCloseBtn', () => bar.remove());
    });
  } else if (evt.type === 'download') {
    // macOS: an unsigned bundle cannot install over itself, so the news is the release page and
    // the person downloads the dmg there (crates/mm-core/src/app/updater.rs, "manual").
    const bar = updateBar(`
      <span class="ms">system_update_alt</span>
      <span>${L`Вышла версия v${esc(evt.version)}`}${L`. Скачай её со страницы релиза: эта сборка не обновляет себя сама.`}</span>
      <button class="btn btn-sm btn-primary" id="downloadPageBtn">${L`Скачать`}</button>
      <button class="btn btn-sm btn-ghost" id="downloadLaterBtn">${L`Позже`}</button>`);
    on(bar, 'downloadPageBtn', () => { void window.api.misc.openExternal('https://github.com/dota2modmanager/dota2-mod-manager/releases/latest'); });
    on(bar, 'downloadLaterBtn', () => bar.remove());
  } else if (evt.type === 'downloaded') {
    const bar = updateBar(`
      <span class="ms">system_update_alt</span>
      <span>${L`Обновление `}<b>v${esc(evt.version)}</b>${L` готово к установке`}</span>
      <button class="btn btn-sm btn-primary" id="updateNowBtn">${L`Перезапустить и обновить`}</button>
      <button class="btn btn-sm btn-ghost" id="updateLaterBtn">${L`Позже`}</button>`);
    on(bar, 'updateNowBtn', () => window.api.update.install());
    on(bar, 'updateLaterBtn', () => bar.remove());
  }
});

// The repair itself runs in the main process whether or not this window is looking; this only
// decides how the user hears about it. On My mods that is the banner, so redraw and let it speak;
// anywhere else a toast, because a patch that ate the mods is news wherever you are standing.
window.api.patch.onRepair((st) => {
  // an update can change the map under a whole-map terrain (core/terrain-age.ts)
  if (st.state === 'done') switchOffStaleTerrains().then((off: unknown[]) => { if (off.length && state.view === 'library') render(); });
  // the catalog's comparison has likely caught up with the build by now (core/patch-impact.ts)
  if (st.state === 'done') forgetPatchImpact();
  // a HUD the patch made unable to start the game was switched off (game_repair.rs): the cards
  // and the list say so, and away from My mods a toast does, since Dota would not start with it
  const off = st.touched?.off || [];
  const carried = st.touched?.carried || [];
  if (carried.length && state.view !== 'library') toast(L`Dota обновилась. HUD перенесён на новый интерфейс игры: ${carried.join(', ')}`, 'ok', 10000);
  if (off.length) {
    void refreshInstalledIndex().then(() => { if (state.view === 'library') render(); });
    if (state.view !== 'library') toast(L`Dota обновилась. Выключено: ${off.join(', ')}. Этот мод возвращает прежний интерфейс игры, и с ним Dota не запускается`, 'warn', 12000);
  }
  if (state.view === 'library') { render(); return; }
  // a button started it (Settings' "Repair the app"), and that button shows what came of it
  if (st.reason === 'manual') return;
  if (st.state === 'waiting' && st.steam) toast(L`Steam проверяет файлы Dota: моды вернутся, когда он закончит`, 'ok', 8000);
  else if (st.state === 'waiting') toast(L`Dota обновилась — вернём моды, как только закроешь игру`, 'warn', 8000);
  else if (st.state === 'failed') toast(L`Dota обновилась, вернуть моды не вышло — загляни в «Мои моды»`, 'error', 8000);
  else if (st.state === 'done') toast(L`Dota обновилась — моды на месте`, 'ok', 6000);
});

/* The hunt for the mod that closes Dota (crates/mm-core/src/game/game_watch.rs Bisect): main
 * holds the step and switches the mods; the window only shows it. One bar at a time - the same
 * quick-exit one - and it goes when the hunt ends or "Понятно" hides it. */
let bisectNow: BisectState | null = null;

function bisectBar(st: BisectState) {
  document.querySelector('.update-bar.quick-exit')?.remove();
  const bar = updateBar(st.found ? `
    <span class="ms">check_circle</span>
    <span><b>${L`Виновник найден: «${esc(st.found.name)}»`}</b>${L`. Он выключен, остальные моды снова включены.`}</span>
    <button class="btn btn-sm btn-ghost" id="bisectDoneBtn">${L`Понятно`}</button>` : `
    <span class="ms">report</span>
    <span><b>${L`Поиск виновника: шаг ${st.step}`}</b>${L`. Включено ${st.on} из ${st.total}, под подозрением ${st.pool}. Запусти Dota кнопкой «Играть» и поиграй хотя бы минуту: приложение сузит поиск.`}</span>
    <button class="btn btn-sm btn-primary" id="bisectBackBtn">${L`Вернуть все моды`}</button>
    <button class="btn btn-sm btn-ghost" id="bisectCloseBtn">${L`Понятно`}</button>`);
  bar.classList.add('quick-exit');
  // "Понятно" on a found culprit clears the hunt; the culprit itself stays off until its own
  // switch in the library turns it back on
  on(bar, 'bisectDoneBtn', () => { void window.api.game.bisectRestore(); });
  on(bar, 'bisectBackBtn', async (btn) => {
    btn.disabled = true;
    const r = await window.api.game.bisectRestore();
    if (r.error) { toast(r.error, 'error', 6000); btn.disabled = false; return; }
    toast(L`Все моды снова включены`, 'ok', 6000);
  });
  on(bar, 'bisectCloseBtn', () => bar.remove());
}

window.api.game.onBisect((st) => {
  bisectNow = st;
  if (st) bisectBar(st);
  else document.querySelector('.update-bar.quick-exit')?.remove();
  // a step of the hunt switched mods: the installed index and the My mods screen follow
  void refreshInstalledIndex().then(() => { if (state.view === 'library') render(); });
});

// a hunt that outlived the window: its step is kept in the settings (owner_bisect.rs)
void window.api.game.bisectState().then((r) => {
  if (r.state) { bisectNow = r.state; bisectBar(r.state); }
});

// Dota closed seconds after Play (crates/mm-core/src/game/game_watch.rs). The mods put in since
// the game last ran normally are the first suspects; with none of those, the files other programs
// put into the mod folder are the next (owner_watch.rs names them); with neither, the bar offers
// the hunt. Switching anything waits for a press, since a game closed on purpose looks the same
// from here.
window.api.game.onQuickExit((exit) => {
  document.querySelector('.update-bar.quick-exit')?.remove();
  const list = (xs: string[], take: number) => xs.slice(0, take).map((s) => `«${esc(s)}»`).join(', ')
    + (xs.length > take ? ` ${L`и ещё ${xs.length - take}`}` : '');
  const foreign = exit.foreignPaks || [];
  // mid-hunt the next step is already on its way: the "game:bisect" event takes the bar over
  const hunting = !!bisectNow && !bisectNow.found;
  const why = exit.suspects.length
    ? L`. После последней нормальной игры поставлены ${list(exit.suspects.map((s) => s.name), 3)}: начни с них.`
    : hunting
      ? L`. Поиск продолжается: приложение переключит следующую половину модов — это займёт минуту.`
      : foreign.length
        ? L`. Игра грузит файлы других программ: ${list(foreign, 4)} — начни с них.`
        : L`. Новых модов нет: виновник среди тех, что включены давно.`;
  const bar = updateBar(`
    <span class="ms">report</span>
    <span><b>${L`Dota закрылась через ${exit.seconds} с после запуска`}</b>${why}</span>
    ${exit.suspects.length ? `<button class="btn btn-sm btn-primary" id="quickExitOffBtn">${L`Выключить их`}</button>` : ''}
    ${!exit.suspects.length && !hunting ? `<button class="btn btn-sm btn-primary" id="quickExitBisectBtn">${L`Выключить половину модов`}</button>` : ''}
    <button class="btn btn-sm btn-ghost" id="quickExitReportBtn">${L`Сообщить`}</button>
    <button class="btn btn-sm btn-ghost" id="quickExitCloseBtn">${L`Понятно`}</button>`);
  bar.classList.add('quick-exit');
  // the report starts with what the app saw; the user adds what they did
  on(bar, 'quickExitReportBtn', () => {
    const mods = exit.suspects.map((s) => s.name).join(', ');
    void reportDialog({ note: L`Dota закрылась через ${exit.seconds} с после запуска.` + (mods ? ' ' + L`Новые моды: ${mods}.` : '') + '\n\n' });
  });
  on(bar, 'quickExitOffBtn', async (btn) => {
    btn.disabled = true;
    const res = await window.api.mods.setEnabledMany(exit.suspects.map((s) => s.id), false);
    bar.remove();
    if (res.error) { toast(res.error, 'error', 6000); return; }
    toast(L`Выключено: ${res.changed ?? 0}. Запусти Dota ещё раз`, 'ok', 6000);
    if (state.view === 'library') render();
  });
  on(bar, 'quickExitBisectBtn', async (btn) => {
    btn.disabled = true;
    const r = await window.api.game.bisectStart();
    if (r.error) { toast(r.error, 'error', 6000); btn.disabled = false; }
  });
  on(bar, 'quickExitCloseBtn', () => bar.remove());
});

/* The usage statistics as the window shows them (crates/mm-core/src/app/telemetry.rs): the exact
 * ping that would go, and the one-time word about them after the update that brought them.
 *
 * The word comes once, says what goes and what never does, and has the off switch on it, not three
 * screens away. "Show what is sent" is the same JSON the app posts, so the claim can be checked
 * rather than trusted. */
import { esc } from './escape.ts';
import { toast } from './toast.ts';
import { state } from '../core/store.ts';

const part = <T extends HTMLElement = HTMLElement>(root: ParentNode, sel: string) => root.querySelector(sel) as T;

export function overlayWith(html: string): { overlay: HTMLElement; close: () => void; done: Promise<void> } {
  const overlay = document.createElement('div');
  overlay.className = 'confirm-overlay';
  overlay.innerHTML = html;
  document.body.appendChild(overlay);
  let resolve: () => void = () => {};
  const done = new Promise<void>((r) => { resolve = r; });
  // Escape closes the window on top only: "what is sent" opens over the notice
  const onKey = (e: KeyboardEvent) => {
    const all = document.querySelectorAll('.confirm-overlay');
    if (e.key === 'Escape' && all[all.length - 1] === overlay) close();
  };
  const close = () => {
    overlay.remove();
    document.removeEventListener('keydown', onKey);
    resolve();
  };
  document.addEventListener('keydown', onKey);
  overlay.addEventListener('click', (e) => { if (e.target === overlay) close(); });
  return { overlay, close, done };
}

/** The ping as it would leave now, pretty-printed. */
export async function showPing(): Promise<void> {
  const r = await window.api.telemetry.preview();
  const note = !r.official
    ? L`Эта сборка ничего не отправляет: статистику шлют только сборки с GitHub.`
    : r.on ? L`Уходит раз в день на ${new URL(r.url).host}.` : L`Статистика выключена: это ушло бы, если её включить.`;
  const { overlay, close, done } = overlayWith(`
    <div class="confirm-box telemetry-box" role="dialog" aria-modal="true" aria-labelledby="pingDlgTitle">
      <div class="tool-head">
        <span class="ms">data_object</span>
        <div>
          <div class="tool-title" id="pingDlgTitle">${L`Что отправляется`}</div>
          <div class="tool-sub">${esc(note)}</div>
        </div>
      </div>
      <pre class="telemetry-json selectable">${esc(JSON.stringify(r.ping, null, 2))}</pre>
      <div class="confirm-actions">
        <button class="btn" data-c="copy"><span class="ms">content_copy</span>${L`Скопировать`}</button>
        <button class="btn btn-primary" data-c="close">${L`Закрыть`}</button>
      </div>
    </div>`);
  part(overlay, '[data-c="close"]').addEventListener('click', close);
  part(overlay, '[data-c="copy"]').addEventListener('click', () => {
    navigator.clipboard.writeText(JSON.stringify(r.ping, null, 2)).then(() => toast(L`Скопировано`), () => {});
  });
  part<HTMLButtonElement>(overlay, '[data-c="close"]').focus();
  return done;
}

/** Once, after the update that brought the statistics, and only on a build that sends them.
 * Answers whether it showed, so the next window at start can wait for another day. */
export async function offerTelemetryNotice(): Promise<boolean> {
  if (state.settings?.telemetryNoticeSeen) return false;
  let r: Awaited<ReturnType<typeof window.api.telemetry.preview>>;
  try { r = await window.api.telemetry.preview(); } catch { return false; }
  if (!r.official) return false;
  const { overlay, close, done } = overlayWith(`
    <div class="confirm-box telemetry-box" role="dialog" aria-modal="true" aria-labelledby="telemetryDlgTitle">
      <div class="tool-head">
        <span class="ms">monitoring</span>
        <div>
          <div class="tool-title" id="telemetryDlgTitle">${L`Анонимная статистика`}</div>
          <div class="tool-sub">${L`Чтобы чинить то, что ломается у вас, а не только у нас.`}</div>
        </div>
      </div>
      <div class="telemetry-cols">
        <div>
          <div class="telemetry-col-title">${L`Раз в день уходит`}</div>
          <ul>
            <li>${L`версия приложения, система и язык`}</li>
            <li>${L`сколько модов включено и какие из них из каталога`}</li>
            <li>${L`какими функциями пользовались и сколько раз`}</li>
            <li>${L`на каких героях подобраны предметы`}</li>
            <li>${L`случайный номер установки, чтобы считать людей, а не запуски`}</li>
          </ul>
        </div>
        <div>
          <div class="telemetry-col-title">${L`Не уходит никогда`}</div>
          <ul>
            <li>${L`имя, Discord ID и Steam ID (IP-адрес не сохраняется)`}</li>
            <li>${L`пути к папкам и названия твоих собственных модов`}</li>
            <li>${L`журнал приложения`}</li>
          </ul>
        </div>
      </div>
      <p class="telemetry-more">${L`Выключить можно в любой момент: Настройки → Приватность. Там же видно, что именно отправляется.`}</p>
      <div class="confirm-actions">
        <button class="btn" data-c="show">${L`Что именно`}</button>
        <button class="btn" data-c="off">${L`Выключить`}</button>
        <button class="btn btn-primary" data-c="keep">${L`Оставить включённой`}</button>
      </div>
    </div>`);
  const seen = async (on: boolean) => {
    await window.api.settings.set('telemetryNoticeSeen', true);
    if (!on) {
      state.settings = await window.api.settings.set('telemetry', false);
      toast(L`Статистика выключена`);
    }
    close();
  };
  part(overlay, '[data-c="keep"]').addEventListener('click', () => { seen(true); });
  part(overlay, '[data-c="off"]').addEventListener('click', () => { seen(false); });
  part(overlay, '[data-c="show"]').addEventListener('click', () => { showPing(); });
  part<HTMLButtonElement>(overlay, '[data-c="keep"]').focus();
  // closed without an answer (Escape, a click outside) is asked again next start
  await done;
  return true;
}

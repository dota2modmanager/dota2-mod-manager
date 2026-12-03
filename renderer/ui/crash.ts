/* After a start that followed a crash of the app itself (crates/mm-core/src/app/crash_log.rs): one
 * window that says so, shows the error as it was written, and sends the support report on one
 * button. A line about what the user was doing is welcome and not required: the crash text and the
 * log usually say more than "it closed".
 *
 * By default the crash is not asked about: the short crash report (crash:send, the error, the
 * statistics' facts and the end of the log) goes on its own at the next start, and a toast names its
 * number with a button to add words to it. "Crash reports without asking" in Settings → Privacy
 * switches that off, and then this window asks, and its button sends the full support report. */
import { esc } from './escape.ts';
import { toast } from './toast.ts';
import { reportDialog, sendError } from './report.ts';
import { overlayWith } from './telemetry.ts';
import { state } from '../core/store.ts';

type Crash = { at: string; version: string; thread: string; text: string };

const part = <T extends HTMLElement = HTMLElement>(root: ParentNode, sel: string) => root.querySelector(sel) as T;

/** The note the report carries: the user's words, if any, then the crashes. */
function noteFor(words: string, crashes: Crash[]): string {
  const lines = crashes.map((c) => `[app crash] ${c.version} ${c.thread} ${c.at}\n${c.text}`);
  return [words.trim(), ...lines].filter(Boolean).join('\n\n').slice(0, 4000);
}

async function send(words: string, crashes: Crash[]): Promise<string | null> {
  const r = await window.api.diag.send({ note: noteFor(words, crashes), shots: [], discord: false });
  if (r?.error || !r?.id) {
    toast(sendError(r?.error || ''), 'error', 9000);
    return null;
  }
  await window.api.crash.seen();
  return r.id;
}

/** At start, before the other one-time windows. Answers whether anything showed. */
export async function offerCrashReport(): Promise<boolean> {
  let crashes: Crash[];
  try { crashes = await window.api.crash.unseen(); } catch { return false; }
  if (!crashes?.length) return false;

  if (state.settings?.crashAutoSend !== false) {
    // not awaited: a slow network must not hold the start
    void window.api.crash.send().then((r) => {
      if (!r?.id) return;
      toast(L`Приложение упало в прошлый раз, отчёт #${r.id} отправлен сам`, 'ok', 12000, {
        label: L`Рассказать подробнее`,
        run: () => { void reportDialog({ note: L`К отчёту о падении #${r.id}:` + ' ' }); },
      });
    }, () => {});
    return false;
  }

  const last = crashes[crashes.length - 1];
  const more = crashes.length > 1 ? L`И ещё ${crashes.length - 1} до неё.` : '';
  const { overlay, close, done } = overlayWith(`
    <div class="confirm-box report-box" role="dialog" aria-modal="true" aria-labelledby="crashDlgTitle">
      <div class="tool-head">
        <span class="ms">heart_broken</span>
        <div>
          <div class="tool-title" id="crashDlgTitle">${L`В прошлый раз приложение упало`}</div>
          <div class="tool-sub">${L`Отправь отчёт, и мы увидим, где именно. Журнал приложения и список модов приложатся сами.`}</div>
        </div>
      </div>
      <pre class="telemetry-json crash-text selectable">${esc(last.text)}</pre>
      ${more ? `<p class="telemetry-more">${esc(more)}</p>` : ''}
      <div class="report-form">
        <textarea class="input report-note" rows="3" maxlength="2000" placeholder="${esc(L`Что ты делал перед этим (можно не писать)`)}"></textarea>
        <label class="report-discord">
          <input type="checkbox" class="lib-check" data-c="auto">
          <span>${L`Отправлять такие отчёты без вопроса`}</span>
        </label>
      </div>
      <div class="confirm-actions">
        <button class="btn" data-c="skip">${L`Не отправлять`}</button>
        <button class="btn btn-primary" data-c="send"><span class="ms">send</span>${L`Отправить отчёт`}</button>
      </div>
    </div>`);
  const sendBtn = part<HTMLButtonElement>(overlay, '[data-c="send"]');
  const auto = () => part<HTMLInputElement>(overlay, '[data-c="auto"]').checked;
  const remember = async () => {
    if (auto()) state.settings = await window.api.settings.set('crashAutoSend', true);
  };
  part(overlay, '[data-c="skip"]').addEventListener('click', async () => {
    await window.api.crash.seen();
    close();
  });
  sendBtn.addEventListener('click', async () => {
    sendBtn.disabled = true;
    sendBtn.innerHTML = `<span class="ms">progress_activity</span>${L`Отправляю…`}`;
    const id = await send(part<HTMLTextAreaElement>(overlay, '.report-note').value, crashes);
    if (!id) {
      sendBtn.disabled = false;
      sendBtn.innerHTML = `<span class="ms">send</span>${L`Отправить отчёт`}`;
      return;
    }
    await remember();
    toast(L`Отчёт #${id} отправлен. Этот номер можно назвать в Discord.`, 'ok', 9000);
    close();
  });
  sendBtn.focus();
  // closed without an answer (Escape, a click outside): asked again next start
  await done;
  return true;
}

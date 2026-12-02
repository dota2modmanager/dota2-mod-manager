/* "Report a problem": what went wrong in the user's words, a screenshot pasted with Ctrl+V, and the
 * support report the app builds itself, sent with one button (crates/mm-core/src/owner/owner_report.rs).
 *
 * Built for the complaint that arrives in Discord as "it doesn't work" with nothing else: the words
 * are required, the picture is one keystroke, the rest goes without being asked. What comes back is
 * a short number to say in Discord, so a conversation starts from the report instead of from
 * "send a screenshot".
 *
 * The reports sent from here are listed under the form, with what became of each and a way to take
 * one back. Saving the report as a file is still one click away, for whoever would rather not send.
 */
import { esc } from './escape.ts';
import { toast } from './toast.ts';
import { state } from '../core/store.ts';
import type { SentReport } from '../api/app.ts';

const MAX_SHOTS = 3;
/** a screenshot wider than this is scaled down: text stays readable, the upload stays small */
const SHOT_MAX_SIDE = 1920;
const SHOT_QUALITY = 0.86;
const MIN_NOTE = 3;

const part = <T extends HTMLElement = HTMLElement>(root: ParentNode, sel: string) => root.querySelector(sel) as T;

/** A picture as a JPEG data URL no wider or taller than SHOT_MAX_SIDE. */
async function shrink(blob: Blob): Promise<string> {
  const img = await createImageBitmap(blob);
  const k = Math.min(1, SHOT_MAX_SIDE / Math.max(img.width, img.height));
  const canvas = document.createElement('canvas');
  canvas.width = Math.round(img.width * k);
  canvas.height = Math.round(img.height * k);
  canvas.getContext('2d')?.drawImage(img, 0, 0, canvas.width, canvas.height);
  img.close();
  return canvas.toDataURL('image/jpeg', SHOT_QUALITY);
}

/** The service's refusals (owner_report.rs `refused`) in the user's language. */
export function sendError(code: string): string {
  switch (code) {
    case 'off': return L`Отправка отчётов сейчас выключена. Сохрани отчёт файлом и пришли его в Discord.`;
    case 'note': return L`Напиши хотя бы пару слов о том, что случилось.`;
    case 'offline': return L`Не получилось связаться с сервером. Проверь интернет или сохрани отчёт файлом.`;
    case 'enough': return L`На сегодня с этого адреса отчётов хватит. Попробуй завтра или напиши в Discord.`;
    case 'busy': return L`Сегодня пришло слишком много отчётов. Попробуй завтра или напиши в Discord.`;
    case 'big': return L`Отчёт слишком большой: убери один из скриншотов.`;
    default: return L`Не отправилось: ${code}`;
  }
}

export function statusText(r: Pick<SentReport, 'status' | 'fixedIn'>): string {
  switch (r.status) {
    case 'seen': return L`посмотрели`;
    case 'fixed': return r.fixedIn ? L`исправлено в ${r.fixedIn}` : L`исправлено`;
    case 'wontfix': return L`менять не будем`;
    case 'dup': return L`уже известно`;
    default: return L`получен`;
  }
}

const when = (iso: string) => {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? '' : d.toLocaleDateString(window.i18nLocale(), { day: 'numeric', month: 'short' });
};

function sentList(host: HTMLElement, list: SentReport[]): void {
  if (!list.length) { host.innerHTML = ''; return; }
  host.innerHTML = `
    <details class="report-sent">
      <summary>${L`Мои отчёты`} <span class="report-count">${list.length}</span></summary>
      <ul>${list.map((r) => `
        <li data-id="${esc(r.id)}">
          <b>#${esc(r.id)}</b>
          <span class="report-when">${esc(when(r.at))}</span>
          <span class="report-line">${esc(r.note || '')}</span>
          <span class="report-status" data-status="${esc(r.status || 'new')}">${esc(statusText(r))}</span>
          <button class="btn btn-sm btn-ghost" data-forget title="${esc(L`Удалить отчёт с сервера`)}"><span class="ms">delete</span></button>
        </li>`).join('')}
      </ul>
    </details>`;
  host.querySelectorAll<HTMLElement>('[data-forget]').forEach((b) => {
    b.addEventListener('click', async () => {
      const id = b.closest<HTMLElement>('li')?.dataset.id || '';
      b.setAttribute('disabled', '');
      const r = await window.api.diag.forget(id);
      if (r?.error) { toast(sendError(r.error), 'error', 7000); b.removeAttribute('disabled'); return; }
      toast(L`Отчёт #${id} удалён`);
      sentList(host, list.filter((x) => x.id !== id));
    });
  });
}

/** `note` starts the description, for a window that already knows what went wrong. */
export function reportDialog(opts: { note?: string } = {}): Promise<void> {
  return new Promise((resolve) => {
    const account = state.settings?.account;
    const shots: string[] = [];
    const overlay = document.createElement('div');
    overlay.className = 'confirm-overlay';
    overlay.innerHTML = `
      <div class="confirm-box report-box" role="dialog" aria-modal="true" aria-labelledby="reportDlgTitle">
        <div class="tool-head">
          <span class="ms">bug_report</span>
          <div>
            <div class="tool-title" id="reportDlgTitle">${L`Сообщить о проблеме`}</div>
            <div class="tool-sub">${L`Опиши, что случилось. Отчёт о приложении приложится сам.`}</div>
          </div>
        </div>
        <div class="report-form">
          <textarea class="input report-note" rows="5" maxlength="4000" placeholder="${esc(L`Что ты делал и что пошло не так. Например: включил мод на Spectre, зашёл в игру, а предметы остались старые.`)}"></textarea>
          <div class="report-shots">
            <div class="report-thumbs"></div>
            <button class="report-paste" type="button">
              <span class="ms">add_photo_alternate</span>
              <span>${L`Вставь скриншот (Ctrl+V) или выбери файл`}</span>
            </button>
            <input type="file" accept="image/png,image/jpeg" multiple hidden>
          </div>
          ${account ? `
          <label class="report-discord">
            <input type="checkbox" class="lib-check" checked>
            <span>${L`Приложить мой Discord (${esc(account.username || '')}), чтобы мне ответили`}</span>
          </label>` : ''}
          <p class="report-what">${L`Вместе с описанием уйдут: путь к игре, список модов, настройки и конец журнала приложения. Имя пользователя Windows из путей убирается.`}
            <button class="report-link" data-c="save">${L`Сохранить файлом вместо отправки`}</button></p>
        </div>
        <div class="report-done hidden"></div>
        <div class="report-sent-host"></div>
        <div class="confirm-actions">
          <button class="btn" data-c="close">${L`Отмена`}</button>
          <button class="btn btn-primary" data-c="send" disabled><span class="ms">send</span>${L`Отправить`}</button>
        </div>
      </div>`;
    document.body.appendChild(overlay);

    const note = part<HTMLTextAreaElement>(overlay, '.report-note');
    const sendBtn = part<HTMLButtonElement>(overlay, '[data-c="send"]');
    const thumbs = part(overlay, '.report-thumbs');
    const pasteBtn = part<HTMLButtonElement>(overlay, '.report-paste');
    const fileInput = part<HTMLInputElement>(overlay, 'input[type="file"]');
    let busy = false;

    const ready = () => { sendBtn.disabled = busy || note.value.trim().length < MIN_NOTE; };
    const drawShots = () => {
      thumbs.innerHTML = shots.map((s, i) => `
        <figure class="report-thumb"><img src="${s}" alt="">
          <button class="report-thumb-x" data-i="${i}" title="${esc(L`Убрать`)}"><span class="ms">close</span></button></figure>`).join('');
      thumbs.querySelectorAll<HTMLElement>('[data-i]').forEach((b) => b.addEventListener('click', () => {
        shots.splice(Number(b.dataset.i), 1);
        drawShots();
      }));
      pasteBtn.classList.toggle('hidden', shots.length >= MAX_SHOTS);
    };
    const add = async (files: Blob[]) => {
      for (const f of files) {
        if (shots.length >= MAX_SHOTS) break;
        if (!/^image\/(png|jpeg)$/.test(f.type)) continue;
        try { shots.push(await shrink(f)); } catch { toast(L`Не получилось прочитать картинку`, 'error'); }
      }
      drawShots();
    };

    const close = () => {
      overlay.remove();
      document.removeEventListener('keydown', onKey);
      document.removeEventListener('paste', onPaste, true);
      resolve();
    };
    const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape' && !busy) close(); };
    // the dialog takes the paste before the window's own handlers: a screenshot here is not a mod
    const onPaste = (e: ClipboardEvent) => {
      const files = [...(e.clipboardData?.items || [])].filter((i) => i.kind === 'file').map((i) => i.getAsFile()).filter((f): f is File => !!f);
      if (!files.length) return;
      e.preventDefault();
      e.stopPropagation();
      add(files);
    };

    note.addEventListener('input', ready);
    pasteBtn.addEventListener('click', () => fileInput.click());
    fileInput.addEventListener('change', () => { add([...(fileInput.files || [])]); fileInput.value = ''; });
    part(overlay, '[data-c="close"]').addEventListener('click', () => { if (!busy) close(); });
    overlay.addEventListener('click', (e) => { if (e.target === overlay && !busy) close(); });
    part(overlay, '[data-c="save"]').addEventListener('click', async () => {
      const r = await window.api.diag.export();
      if (r?.error) toast(r.error, 'error', 7000);
      else if (!r?.cancelled) toast(L`Отчёт сохранён`);
    });

    sendBtn.addEventListener('click', async () => {
      busy = true;
      ready();
      sendBtn.innerHTML = `<span class="ms">progress_activity</span>${L`Отправляю…`}`;
      const discord = overlay.querySelector<HTMLInputElement>('.report-discord input')?.checked ?? false;
      const r = await window.api.diag.send({ note: note.value.trim(), shots: [...shots], discord });
      busy = false;
      if (r?.error || !r?.id) {
        sendBtn.innerHTML = `<span class="ms">send</span>${L`Отправить`}`;
        ready();
        toast(sendError(r?.error || ''), 'error', 9000);
        return;
      }
      part(overlay, '.report-form').classList.add('hidden');
      sendBtn.classList.add('hidden');
      part(overlay, '[data-c="close"]').textContent = L`Готово`;
      const done = part(overlay, '.report-done');
      done.classList.remove('hidden');
      done.innerHTML = `
        <div class="report-number">#${esc(r.id)}</div>
        <p>${L`Отчёт отправлен. Если захочешь что-то добавить, напиши этот номер в Discord: по нему найдут всё, что ты прислал.`}</p>
        <button class="btn btn-sm" data-c="copy"><span class="ms">content_copy</span>${L`Скопировать номер`}</button>`;
      part(done, '[data-c="copy"]').addEventListener('click', () => {
        navigator.clipboard.writeText(`#${r.id}`).then(() => toast(L`Номер скопирован`), () => toast(`#${r.id}`));
      });
      window.api.diag.sent().then((list) => sentList(part(overlay, '.report-sent-host'), list || []));
    });

    document.addEventListener('keydown', onKey);
    document.addEventListener('paste', onPaste, true);
    drawShots();
    if (opts.note) { note.value = opts.note; ready(); }
    note.focus();
    // the list asks the service what became of the newest reports: drawn when it answers
    window.api.diag.sent().then((list) => { if (overlay.isConnected) sentList(part(overlay, '.report-sent-host'), list || []); });
  });
}

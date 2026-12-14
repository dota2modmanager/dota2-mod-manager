/* The loopback page sign-in comes back to, without Electron: Discord's implicit grant
 * (src/discord-auth.ts) and the catalog's account service (src/cloud-social.ts) both send the
 * browser to http://127.0.0.1:53174/callback, whose page posts the query and the fragment back
 * to us. Also the one picture off Discord's CDN, as a data URI.
 */
import http from 'node:http';
import { t } from './i18n.ts';

/** Discord matches redirect URIs exactly, so the port can't be random. */
export const PORT = 53174;
const HOST = '127.0.0.1';
/** Where the browser comes back to. */
export const REDIRECT_URI = `http://${HOST}:${PORT}/callback`;
const TIMEOUT_MS = 3 * 60 * 1000;
const AVATAR_MAX = 256 * 1024;

// served on the loopback: posts the query and the fragment back to us, the token being in either
// (Discord's in the fragment, the account service's d2pfx_token too, its state in the query)
const CALLBACK_PAGE = `<!doctype html><meta charset="utf-8"><title>Dota 2 Mod Manager</title>
<style>body{font:15px/1.6 system-ui,sans-serif;background:#0e0e14;color:#e8e6f0;display:grid;place-items:center;height:100vh;margin:0}
.b{text-align:center;max-width:420px;padding:28px}.m{color:#a99ee0}</style>
<div class="b"><h2 id="h">Готово</h2><p class="m" id="p">Можно закрыть эту вкладку и вернуться в Mod Manager.</p></div>
<script>
  var f = [location.search.slice(1), location.hash.slice(1)].filter(Boolean).join('&');
  if (!/(^|&)(access_token|d2pfx_token)=/.test(f)) {
    document.getElementById('h').textContent = 'Не получилось';
    document.getElementById('p').textContent = 'Вход не прошёл. Вернись в Mod Manager: там написано, почему.';
  }
  fetch('/token', { method: 'POST', body: f }).catch(function () {});
</script>`;

const page = (res: http.ServerResponse, body: string, code = 200) => {
  res.writeHead(code, { 'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-store' });
  res.end(body);
};

/** The account service's reason a sign-in failed (`d2pfx_err`), in words. */
export function signInError(code: string): string {
  if (code === 'denied') return t('Вход отменён');
  if (code === 'not_member') return t('Войти могут только участники сервера D2PFX в Discord');
  return t('Вход не удался ({0})', code.slice(0, 40));
}

/**
 * Wait on the loopback for Discord, or the account service (src/cloud-social.ts), to come back.
 * Resolves with the token: Discord's `access_token` or the service's `d2pfx_token`.
 * @param state what this sign-in sent, which the answer must carry back
 * @param at the loopback port and how long to wait, which a test sets
 */
export function awaitToken(state: string, at: { port?: number; timeoutMs?: number } = {}): Promise<string> {
  const port = at.port ?? PORT;
  return new Promise((resolve, reject) => {
    let done = false;
    const server = http.createServer((req, res) => {
      const url = new URL(req.url || '/', `http://${HOST}:${port}`);
      if (req.method === 'GET' && url.pathname === '/callback') return page(res, CALLBACK_PAGE);
      if (req.method === 'POST' && url.pathname === '/token') {
        let body = '';
        req.on('data', (c: Buffer) => { body += c; if (body.length > 4096) req.destroy(); });
        req.on('end', () => {
          res.writeHead(204).end();
          const q = new URLSearchParams(body);
          if (q.get('state') !== state) return finish(new Error(t('Ответ Discord не совпал с запросом')));
          const token = q.get('access_token') || q.get('d2pfx_token');
          if (token) return finish(null, token);
          const code = q.get('d2pfx_err');
          finish(new Error(code ? signInError(code) : (q.get('error_description') || t('Discord не выдал токен'))));
        });
        return undefined;
      }
      return page(res, 'Not found', 404);
    });

    const finish = (err: Error | null, token = '') => {
      if (done) return;
      done = true;
      clearTimeout(timer);
      server.close();
      if (err) reject(err); else resolve(token);
    };
    const timer = setTimeout(() => finish(new Error(t('Вход занял слишком много времени'))), at.timeoutMs ?? TIMEOUT_MS);

    server.on('error', (err: NodeJS.ErrnoException) => finish(err.code === 'EADDRINUSE'
      ? new Error(t('Порт {0} занят — закрой другой вход и попробуй снова', port))
      : err));
    server.listen(port, HOST); // loopback only: never reachable from the network
  });
}

/** A picture on Discord's CDN, once, as a data URI; null when it cannot be had or is too big. */
export async function pictureDataUri(url: string): Promise<string | null> {
  try {
    const res = await fetch(url, { signal: AbortSignal.timeout(15_000) });
    if (!res.ok) return null;
    const buf = Buffer.from(await res.arrayBuffer());
    if (buf.length > AVATAR_MAX) return null;
    return `data:image/png;base64,${buf.toString('base64')}`;
  } catch {
    return null;
  }
}

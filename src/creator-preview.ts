/* The catalog's preview of a draft's style (main's tools/creator_preview.rs): the author's picture
 * as 854x480 WebP, cropped to fill, the size PreMod makes and the catalog's upload page requires.
 *
 * Drawn by Chromium in a hidden window that loads nothing, so it is the same on every system and
 * for every size, and needs no image library: createImageBitmap reads PNG, JPEG, WebP and a GIF's
 * first frame, and an OffscreenCanvas writes WebP. The window used to do this itself before the
 * form went to main's window, which asks the backend for the file instead.
 */
import { electron } from './electron.ts';

/** The catalog's preview width. */
export const WIDTH = 854;
/** The catalog's preview height. */
export const HEIGHT = 480;

/** What runs in the hidden page: the bytes in, the WebP out, both as base64; '' for no picture. */
const DRAW = `async (b64, w, h) => {
  try {
    const bin = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
    const img = await createImageBitmap(new Blob([bin]));
    if (!img.width || !img.height) return '';
    const scale = Math.max(w / img.width, h / img.height);
    const sw = w / scale, sh = h / scale;
    const canvas = new OffscreenCanvas(w, h);
    const ctx = canvas.getContext('2d');
    ctx.imageSmoothingQuality = 'high';
    ctx.drawImage(img, (img.width - sw) / 2, (img.height - sh) / 2, sw, sh, 0, 0, w, h);
    const out = new Uint8Array(await (await canvas.convertToBlob({ type: 'image/webp', quality: 0.92 })).arrayBuffer());
    let s = '';
    for (let i = 0; i < out.length; i += 0x8000) s += String.fromCharCode(...out.subarray(i, i + 0x8000));
    return btoa(s);
  } catch { return ''; }
}`;

/** The picture as the catalog's preview, or null when its bytes are no picture Chromium reads. */
export async function previewWebp(bytes: Buffer): Promise<Buffer | null> {
  const { BrowserWindow } = electron();
  const w = new BrowserWindow({ show: false, width: 64, height: 64, webPreferences: { sandbox: true, contextIsolation: true, nodeIntegration: false } });
  try {
    await w.loadURL('about:blank');
    const out: unknown = await w.webContents.executeJavaScript(`(${DRAW})(${JSON.stringify(bytes.toString('base64'))}, ${WIDTH}, ${HEIGHT})`);
    const webp = typeof out === 'string' && out ? Buffer.from(out, 'base64') : null;
    return webp && webp.toString('latin1', 8, 12) === 'WEBP' ? webp : null;
  } finally {
    w.destroy();
  }
}

/* One channel, and the biggest handler in the app: the support report.
 *
 * Everything worth having when something does not work, gathered into one zip - the game path,
 * what is installed, the displays and their work areas, the tail of the log, the window sizes,
 * what the updater last said. It is the answer to "it does not work on my machine" that does
 * not need twenty questions first.
 *
 * MM_DIAG_OUT writes the archive straight to a path instead of asking, because a report that
 * can only be produced by a human clicking through a save dialog is a report nobody checks
 * after changing it.
 */
import fs from 'node:fs';
import AdmZip from 'adm-zip';

import { t } from './i18n.ts';
import { gatherReport, reportEntries } from './diagnostics-gather.ts';
import { electron } from './electron.ts';
import { errorText } from './error-text.ts';
import type { AppContext } from './app-context.ts';


/** Register this module's channels, over the services and callbacks src/main.ts hands it. */
export function registerDiagnosticsIpc({
  autoUpdater, catalog, diag, dotaIsRunning, icons, installer, library, logFile, remoteConfig,
  schemaService, settings, toolchain, compiler, win, rendererErrors, lastUpdateError, telemetry,
}: Pick<AppContext, 'telemetry' | 'autoUpdater' | 'catalog' | 'diag' | 'dotaIsRunning' | 'icons' | 'installer' | 'library' | 'logFile' | 'remoteConfig' | 'schemaService' | 'settings' | 'toolchain' | 'compiler' | 'win' | 'rendererErrors' | 'lastUpdateError'>): void {
  const { app, BrowserWindow, dialog, ipcMain, screen, shell } = electron();
  // fire-and-forget: a renderer crash it can't recover from still lands in the log a support
  // report is built from, instead of vanishing with the window
  ipcMain.on('diag:rendererError', (e, msg) => {
    const text = String(msg || '').slice(0, 2000);
    diag(`renderer: ${text}`);
    // Kept apart from the log as well, because in the log they are twenty lines among two
    // thousand. A report that lists them on their own is the difference between "the app
    // does nothing when I click" and a stack trace.
    rendererErrors().push({ at: new Date().toISOString(), text });
    telemetry.countRendererError(text); // where it was raised, never its words (src/telemetry.ts)
    if (rendererErrors().length > 50) rendererErrors().shift();
  });

  /* One button, and inside the archive two reports written for two different readers.
   *
   * SUMMARY.txt is a screen of plain sentences that opens with whether anything is wrong at
   * all, because whoever answers a support message first should not have to read JSON to find
   * out that the game is not where the app thinks it is.
   *
   * REPORT.md is the same data with nothing left out, laid out to be read: every section, the
   * full mod list in load order, the errors the interface reported. That is the one to hand
   * to somebody who is going to work out what actually happened.
   *
   * report.json stays exactly as it was, for anything that wants the raw shape. Nothing about
   * this changes for the user: the same button, the same zip, the same place to send it. */
  ipcMain.handle('diag:export', async () => {
    try {
      const gathered = await gatherReport({ autoUpdater, catalog, dotaIsRunning, icons, installer, library, logFile, remoteConfig, schemaService, settings, toolchain, compiler, rendererErrors, lastUpdateError, app, BrowserWindow, screen });
      const stamp = new Date().toISOString().replace(/[:.]/g, '-').slice(0, 19);
      // dev: MM_DIAG_OUT=<path> writes the archive straight there instead of asking. A report
      // that can only be produced by a human clicking through a save dialog is a report nobody
      // checks after changing it.
      const res = process.env.MM_DIAG_OUT
        ? { canceled: false, filePath: process.env.MM_DIAG_OUT }
        : await dialog.showSaveDialog(win(), {
          title: t('Сохранить отчёт для поддержки'),
          defaultPath: `dota2-mod-manager-diag-${stamp}.zip`,
          filters: [{ name: t('Отчёт диагностики'), extensions: ['zip'] }],
        });
      if (res.canceled || !res.filePath) return { cancelled: true };
      const zip = new AdmZip();
      for (const [name, bytes] of reportEntries(gathered, library.file)) zip.addFile(name, bytes);
      fs.writeFileSync(res.filePath, zip.toBuffer());
      if (!process.env.MM_DIAG_OUT) shell.showItemInFolder(res.filePath);
      return { ok: true, path: res.filePath };
    } catch (err) {
      return { error: errorText(err) };
    }
  });
}

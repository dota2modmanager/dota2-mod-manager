/* "Report a problem" and the app's own crashes (src/report-send.ts, src/crash-log.ts; main's
 * owner_report.rs): send the support report with the user's words, list the ones sent and take
 * one back; the crashes since the window last asked, and their short report.
 *
 * A refusal answers `{ error }` with a word the window has its own text for.
 */
import { electron } from './electron.ts';
import { gatherReport, reportEntries } from './diagnostics-gather.ts';
import { createReports, ReportRefused } from './report-send.ts';
import { markSeen, unseen } from './crash-log.ts';
import type { AppContext } from './app-context.ts';

const answer = async <T>(work: () => Promise<T>) => {
  try { return await work(); } catch (err) {
    if (err instanceof ReportRefused) return { error: err.message };
    throw err;
  }
};

/** Register this module's channels, over the services src/main.ts hands it. */
export function registerReportIpc({
  autoUpdater, catalog, diag, dotaIsRunning, icons, installer, library, logFile, remoteConfig,
  schemaService, settings, toolchain, compiler, rendererErrors, lastUpdateError, telemetry,
}: Pick<AppContext, 'telemetry' | 'autoUpdater' | 'catalog' | 'diag' | 'dotaIsRunning' | 'icons' | 'installer' | 'library' | 'logFile' | 'remoteConfig' | 'schemaService' | 'settings' | 'toolchain' | 'compiler' | 'rendererErrors' | 'lastUpdateError'>): void {
  const { app, BrowserWindow, ipcMain, screen } = electron();
  const userData = app.getPath('userData');
  const reports = createReports({
    userData,
    version: () => app.getVersion(),
    lang: () => String(settings.get('uiLang') || 'en'),
    off: () => remoteConfig.feature('report').off,
    accountName: () => settings.get('account')?.username ?? null,
    crashFacts: () => telemetry.crashFacts(),
    ownNames: () => telemetry.ownNames(),
    logFile,
    log: diag,
  });
  const entries = async () => reportEntries(await gatherReport({ autoUpdater, catalog, dotaIsRunning, icons, installer, library, logFile, remoteConfig, schemaService, settings, toolchain, compiler, rendererErrors, lastUpdateError, app, BrowserWindow, screen }), library.file);

  ipcMain.handle('diag:send', (_e, a) => answer(() => reports.send(a ?? {}, entries)));
  ipcMain.handle('diag:sent', () => reports.sent());
  ipcMain.handle('diag:forget', (_e, id) => answer(() => reports.forget(String(id))));
  ipcMain.handle('crash:unseen', () => unseen(userData));
  ipcMain.handle('crash:seen', () => { markSeen(userData); return null; });
  ipcMain.handle('crash:send', () => answer(() => reports.sendCrash()));
}

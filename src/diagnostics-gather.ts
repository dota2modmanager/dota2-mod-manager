/* The support report as the app gathers it, for the button that saves it (diag:export) and the
 * one that sends it (diag:send, src/ipc-report.ts): the report and its files, and the zip's
 * entries built from them. What only Electron knows (the windows, the screens, the graphics card)
 * is asked of the parts handed in.
 */
import fs from 'node:fs';
import { buildReport, renderSummary, renderDetailed } from './diagnostics.ts';
import { redactHome } from './diagnostics-files.ts';
import { errorText } from './error-text.ts';
import type { AppContext } from './app-context.ts';
import type { App, BrowserWindow as BW, Screen } from 'electron';

/** One graphics device as Chromium lists it under getGPUInfo("basic"). */
type GpuDevice = { active?: boolean; vendorId?: number; deviceId?: number; driverVendor?: string; driverVersion?: string };

/** What the report is gathered from. */
export type GatherDeps = Pick<AppContext, 'autoUpdater' | 'catalog' | 'dotaIsRunning' | 'icons' | 'installer' | 'library' | 'logFile'
  | 'remoteConfig' | 'schemaService' | 'settings' | 'toolchain' | 'compiler' | 'rendererErrors' | 'lastUpdateError'>
  & { app: App; BrowserWindow: typeof BW; screen: Screen };

/** The report and its files, gathered now. */
export async function gatherReport({
  autoUpdater, catalog, dotaIsRunning, icons, installer, library, logFile, remoteConfig,
  schemaService, settings, toolchain, compiler, rendererErrors, lastUpdateError, app, BrowserWindow, screen,
}: GatherDeps) {
  return buildReport({
    settings, library, installer, schemaService, catalog, icons,
    app: {
      version: app.getVersion(),
      logFile: logFile(),
      userDataDir: app.getPath('userData'),
      updateError: lastUpdateError(),
    },
    extra: {
      dotaRunning: await dotaIsRunning(),
      rendererErrors: rendererErrors(),
      windows: BrowserWindow.getAllWindows().map((w) => {
        const [width, height] = w.getSize();
        return {
          id: w.id, width, height,
          visible: w.isVisible(), focused: w.isFocused(),
          maximized: w.isMaximized(), minimized: w.isMinimized(),
          url: w.webContents.getURL(),
          zoom: w.webContents.getZoomFactor(),
          crashed: w.webContents.isCrashed(),
        };
      }),
      /* The screen, because "it stops scrolling partway" is often a window taller than
       * the room there is for it. Without this the report shows a window 860 tall and no
       * way to tell whether 860 was ever on the screen. Scale factor included: at 150% a
       * 1080p display has less usable height than a 1366x768 laptop. */
      displays: (() => {
        try {
          return screen.getAllDisplays().map((d) => ({
            id: d.id,
            primary: d.id === screen.getPrimaryDisplay().id,
            size: d.size,
            workArea: d.workArea,
            scaleFactor: d.scaleFactor,
          }));
        } catch (err) { return { error: errorText(err) }; }
      })(),
      // The UI scale is not gathered here: the report already carries it under settings,
      // and a second copy under extra was one more field for buildReport to drop.
      /* The graphics card, because a picture can be wrong while the page is right.
       * On 2026-09-15 a user sent a catalog where cards were drawn over one another and cut
       * off mid-tile. Measured in the same category here: no two cards overlapping in the
       * layout, none skipped while on screen, frames under 6 ms - so the document was fine
       * and whatever painted it was not. That is a GPU and driver question, and the report
       * had no way to answer it. */
      gpu: await (async () => {
        try {
          const info = await app.getGPUInfo('basic') as { gpuDevice?: GpuDevice[] };
          return {
            featureStatus: app.getGPUFeatureStatus(),
            devices: (info.gpuDevice || []).map((d) => ({
              active: !!d.active, vendorId: d.vendorId, deviceId: d.deviceId,
              driverVendor: d.driverVendor, driverVersion: d.driverVersion,
            })),
          };
        } catch (err) { return { error: errorText(err) }; }
      })(),
      updater: { available: !!autoUpdater, lastError: lastUpdateError() },
      remoteConfig: (() => {
        try {
          return {
            url: remoteConfig.url,
            switches: Object.fromEntries(remoteConfig.SWITCHABLE.map((k) => [k, remoteConfig.feature(k)])),
            notices: remoteConfig.notices(settings.get('uiLang') || 'en').length,
          };
        } catch (err) { return { error: errorText(err) }; }
      })(),
      toolchain: (() => {
        // state(), not installed(): the toolchain never had an installed(), and this section
        // of every report said so instead of saying what was on disk
        try { return toolchain.state(); } catch (err) { return { error: errorText(err) }; }
      })(),
      compiler: (() => {
        // the paths with the home folder taken out, as the game's is
        try { const st = compiler.state(); return { ...st, exe: redactHome(st.exe), wine: redactHome(st.wine) }; } catch (err) { return { error: errorText(err) }; }
      })(),
    },
  });
}

/** The zip's entries, by name: the summary, the full report, the raw one, the files, the manifest. */
export function reportEntries({ report, files }: Awaited<ReturnType<typeof gatherReport>>, manifest: string): [string, Buffer][] {
  const out: [string, Buffer][] = [
    ['SUMMARY.txt', Buffer.from(renderSummary(report), 'utf-8')],
    ['REPORT.md', Buffer.from(renderDetailed(report, files), 'utf-8')],
    ['report.json', Buffer.from(JSON.stringify(report, null, 2))],
    ...Object.entries(files).map(([name, text]): [string, Buffer] => [name, Buffer.from(text, 'utf-8')]),
  ];
  try { out.push(['manifest.json', fs.readFileSync(manifest)]); } catch { /* nothing installed yet */ }
  return out;
}

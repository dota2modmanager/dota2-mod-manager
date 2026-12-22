/* The removal window may open for exactly one reason: a person is removing the program.
 *
 * Updating to 2.6.1 ran the old uninstaller, which started the app with --uninstall, and everybody who
 * updated got "Remove Dota 2 Mod Manager" with boxes ticked
 * (docs/incidents/2026-08-31-uninstaller-during-update.md). Two things stop it now, and they only work
 * while they agree: the installer never asks on an update's command line, and the app refuses to open
 * the window on one (uninstall.rs, tested there). This holds the two lists to each other.
 */
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const ROOT = path.resolve(__dirname, '..');
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8').replace(/\r\n/g, '\n');
const rust = read('gpui/crates/mm-core/src/install/uninstall.rs');
const nsi = read('gpui/installer/windows/installer.nsi');
const onInit = /\nFunction un\.onInit\n([\s\S]*?)\nFunctionEnd\n/.exec(nsi)[1];

test('the uninstaller asks nothing on the same command lines the app does not', () => {
  const flags = [...(/UPDATE_FLAGS: \[&str; \d+\] = \[([^\]]+)\]/.exec(rust)[1]).matchAll(/"([^"]+)"/g)].map((m) => m[1]);
  assert.deepEqual([...flags].sort(), ['--updated', '/KEEP_APP_DATA', '/S']);

  const asked = onInit.indexOf('--uninstall\'');
  const quiet = /\$\{If\} \$\{Silent\}\n\s*\$\{OrIf\} \$IsUpdate = 1\n\s*\$\{OrIf\} \$KeepAppData = 1\n[\s\S]*?\n\s*Return\n/.exec(onInit);
  assert.ok(quiet, 'un.onInit no longer returns on an update');
  assert.ok(asked > quiet.index, 'the app is started before the update is ruled out');
  // ${Silent} is NSIS' own reading of /S; the other two are read by name
  for (const [flag, into] of [['--updated', '$IsUpdate'], ['/KEEP_APP_DATA', '$KeepAppData']]) {
    const at = onInit.indexOf(`ReadFlag "un." "${flag}" ${into}`);
    assert.ok(at >= 0 && at < quiet.index, `${flag} is not read before the question`);
  }
});

test('the uninstaller acts on the answers the app exits with', () => {
  const code = (name) => new RegExp(`${name}: i32 = (\\d+);`).exec(rust)[1];
  const answers = onInit.slice(onInit.indexOf('--uninstall\''));
  const after = (n) => new RegExp(`\\$\\{If\\} \\$0 = ${n}\\n([\\s\\S]*?)\\$\\{EndIf\\}`).exec(answers)?.[1] || '';
  assert.match(after(code('UNINSTALL_CANCELLED')), /\bQuit\b/, 'Cancel in the window does not stop the removal');
  assert.match(after(code('UNINSTALL_WIPE_DATA')), /StrCpy \$WipeData 1/, 'the app\'s data stays when it was asked for');
});

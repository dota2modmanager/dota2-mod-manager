/* The ConVars lines (src/gameinfo-convars.ts) against text and against a throwaway game tree, with and
 * without a signature list, next to the search-path patch they share the files with. The Tauri
 * build's crates/mm-core/src/game/gameinfo_convars_tests.rs, ported. */
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { DOTA_PLUS, EMOTICONS, reconcile, strip, sync, target, wanted, withConvars } from '../src/gameinfo-convars.ts';
import { apply, fileHashes, FOLDER, MARKER, paths, revert, signatureLine } from '../src/patcher.ts';

/** The shape of Valve's file: CRLF, tabs, a ConVars block among others, the search paths. */
const GAMEINFO = '"GameInfo"\r\n{\r\n\tFileSystem\r\n\t{\r\n\t\tSearchPaths\r\n\t\t{\r\n\t\t\tGame\t\t\t\tdota\r\n\t\t\tGame\t\t\t\tcore\r\n\t\t\tMod\t\t\t\t\tdota\r\n\t\t\tWrite\t\t\t\tdota\r\n\t\t}\r\n\t}\r\n\r\n\tConVars\r\n\t{\r\n\t\t"dota_enable_spatial_audio"\t\t\t\t\t\t"1"\r\n\t\t"cl_predict"\t\t\t\t"0"\r\n\t}\r\n\r\n\tpulse\r\n\t{\r\n\t\t"pulse_enabled"\t\t\t\t\t"1"\r\n\t}\r\n}\r\n';
const BRANCH = '"GameInfo"\r\n{\r\n\tFileSystem\r\n\t{\r\n\t\tSteamAppId\t\t\t\t570\r\n\t}\r\n}\r\n';
const ALL = [...DOTA_PLUS, ...EMOTICONS];
const read = (f: string) => fs.readFileSync(f, 'latin1');

test('the lines go at the end of the ConVars block and come out byte for byte', () => {
  const out = withConvars(GAMEINFO, ALL);
  const want = '\t\t"cl_predict"\t\t\t\t"0"\r\n\t\t"dota_force_plus"\t"1"\t// Dota 2 Mod Manager\r\n\t\t"dota_override_plus_status"\t"1"\t// Dota 2 Mod Manager\r\n\t\t"dota_versus_scene_featured_hero_force_plus_subscriber"\t"1"\t// Dota 2 Mod Manager\r\n\t\t"dota_hud_chat_enable_all_emoticons"\t"1"\t// Dota 2 Mod Manager\r\n\t}\r\n\r\n\tpulse';
  assert.ok(out.includes(want), out);
  assert.equal(strip(out), GAMEINFO);
});

test('a switch turned off takes its lines and leaves the others', () => {
  const both = target(GAMEINFO, ALL);
  const emotes = target(both, EMOTICONS);
  assert.ok(!emotes.includes('dota_force_plus'));
  assert.ok(emotes.includes('dota_hud_chat_enable_all_emoticons"\t"1"\t// Dota 2 Mod Manager'));
  assert.equal(target(emotes, []), GAMEINFO);
  assert.equal(target(both, ALL), both, 'written again it is the same text');
});

test('a variable Valve already sets is left to Valve', () => {
  const valve = GAMEINFO.replace('\t\t"cl_predict"', '\t\t"dota_force_plus" "1"\r\n\t\t"cl_predict"');
  const out = withConvars(valve, DOTA_PLUS);
  assert.equal(out.split('dota_force_plus').length - 1, 1);
  assert.ok(out.includes('"dota_override_plus_status"\t"1"\t// Dota 2 Mod Manager'));
});

test('a file with no ConVars block gets one of ours', () => {
  const bare = '"GameInfo"\n{\n\tpulse\n\t{\n\t}\n}\n';
  const out = withConvars(bare, EMOTICONS);
  assert.equal(out, '"GameInfo"\n{\n\tpulse\n\t{\n\t}\n\tConVars\t// Dota 2 Mod Manager\n\t{\t// Dota 2 Mod Manager\n\t\t"dota_hud_chat_enable_all_emoticons"\t"1"\t// Dota 2 Mod Manager\n\t}\t// Dota 2 Mod Manager\n}\n');
  assert.equal(strip(out), bare);
  assert.throws(() => withConvars('"GameInfo" { }', EMOTICONS), /last brace/);
});

test('the settings ask for their groups, in a fixed order', () => {
  const s = (o: Record<string, unknown>) => ({ get: (k: string) => o[k] });
  assert.deepEqual(wanted(s({})), []);
  assert.deepEqual(wanted(s({ allEmoticons: true, forceDotaPlus: true })), ALL);
  assert.deepEqual(wanted(s({ allEmoticons: true, forceDotaPlus: 'yes' })), EMOTICONS);
});

function tree(signed: boolean) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'mm-convars-'));
  const game = path.join(root, 'game');
  fs.mkdirSync(path.join(game, 'dota'), { recursive: true });
  fs.writeFileSync(path.join(game, 'dota', 'gameinfo.gi'), GAMEINFO, 'latin1');
  fs.writeFileSync(path.join(game, 'dota', 'gameinfo_branchspecific.gi'), BRANCH, 'latin1');
  if (signed) {
    const g = fileHashes(Buffer.from(GAMEINFO, 'latin1'));
    const b = fileHashes(Buffer.from(BRANCH, 'latin1'));
    const sig = paths(game).signatures;
    fs.mkdirSync(path.dirname(sig), { recursive: true });
    fs.writeFileSync(sig, `...\\..\\..\\dota\\gameinfo.gi~SHA1:${g.sha1};CRC:${g.crc}\r\n...\\..\\..\\dota\\gameinfo_branchspecific.gi~SHA1:${b.sha1};CRC:${b.crc}\r\nDIGEST:${'A'.repeat(64)}\r\n`, 'latin1');
  }
  return { root, game, p: paths(game), done: () => fs.rmSync(root, { recursive: true, force: true }) };
}

test('a signed game gets our line for gameinfo after the DIGEST, and loses it again', () => {
  const t = tree(true);
  try {
    const vanilla = read(t.p.signatures);
    assert.equal(sync(t.game, ALL), true);
    const gi = fs.readFileSync(t.p.gameinfo);
    assert.ok(gi.toString('latin1').includes(MARKER));
    const h = fileHashes(gi);
    assert.ok(read(t.p.signatures).endsWith(`DIGEST:${'A'.repeat(64)}\r\n...\\..\\..\\dota\\gameinfo.gi~SHA1:${h.sha1};CRC:${h.crc}\r\n`));
    assert.equal(sync(t.game, ALL), false, 'nothing changed, nothing written');
    assert.equal(sync(t.game, []), true);
    assert.equal(read(t.p.gameinfo), GAMEINFO);
    assert.equal(read(t.p.signatures), vanilla);
  } finally { t.done(); }
});

test('the search-path patch keeps our gameinfo line, and we keep its line', () => {
  const t = tree(true);
  try {
    const backupDir = path.join(t.root, 'backups');
    apply({ gamePath: t.game, folder: FOLDER, backupDir });
    sync(t.game, EMOTICONS);
    const both = read(t.p.signatures);
    const branchLine = signatureLine(fs.readFileSync(t.p.branch));
    assert.ok(both.includes(branchLine));
    assert.ok(both.includes(`gameinfo.gi~SHA1:${fileHashes(fs.readFileSync(t.p.gameinfo)).sha1}`));
    apply({ gamePath: t.game, folder: FOLDER, backupDir });
    assert.ok(read(t.p.signatures).includes('dota\\gameinfo.gi~SHA1'), 'applied again, the gameinfo line stays');
    revert({ gamePath: t.game, folder: FOLDER, backupDir });
    const after = read(t.p.signatures);
    assert.ok(!after.includes(branchLine));
    assert.ok(after.trimEnd().split('\r\n').at(-1)!.startsWith('...\\..\\..\\dota\\gameinfo.gi~SHA1'));
  } finally { t.done(); }
});

test('an unsigned game only gets gameinfo written, and a game with no path or no file nothing', () => {
  const t = tree(false);
  try {
    assert.equal(sync(t.game, DOTA_PLUS), true);
    assert.ok(!fs.existsSync(t.p.signatures));
    const gi = read(t.p.gameinfo);
    assert.ok(gi.includes('"dota_force_plus"\t"1"\t// Dota 2 Mod Manager'));
    assert.equal(strip(gi), GAMEINFO);
    const log: string[] = [];
    reconcile(t.game, { get: (k: string) => k === 'allEmoticons' }, (m) => log.push(m));
    reconcile(t.game, { get: () => true }, (m) => log.push(m), () => true);
    assert.equal(read(t.p.gameinfo), GAMEINFO, 'every mod switched off: Valve\'s file, whatever the settings say');
    reconcile(null, { get: () => true }, (m) => log.push(m));
    assert.deepEqual(log, ['gameinfo convars: dota_hud_chat_enable_all_emoticons', 'gameinfo convars: taken out']);
    assert.equal(sync(path.join(t.root, 'nowhere'), ALL), false);
  } finally { t.done(); }
});

/* Background music of the user's own (src/own-music.ts, src/own-music-service.ts): the songs go on
 * the menu and the calm layer of every music pack, the fights' and Roshan's where the game tells a
 * fight, and nothing else. On a game folder made here with two music packs of the shape the game's
 * have; the compiler is a fake that answers with the files Valve's makes of the sources. Ported from
 * main's own_music.rs and own_music_service.rs tests. */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { Installer } from '../src/installer.ts';
import { Library } from '../src/library.ts';
import { buildVpk, entryAt, listVpkPathsFile } from '../src/vpk.ts';
import { readKv3 } from '../src/kv3.ts';
import { dataBlock } from '../src/resource.ts';
import { compiledOf, type CompileJob } from '../src/resource-compiler.ts';
import { encodeWav } from '../renderer/catalog/sounds/wav.ts';
import { SILENCE, musicEvents, packEvents, songKind, songPath } from '../src/own-music.ts';
import { RULE, createOwnMusic } from '../src/own-music-service.ts';
import { encodeKv3, resource, type V } from './helpers/kv3-build.ts';

const ev = (type: string, extra: [string, V][] = []): V => ({ obj: [['type', { str: type }], ['vsnd_files', { arr: [{ str: 'sounds/music/game.vsnd' }] }],
  ['vsnd_duration', { dbl: 120.5 }], ['syncpoints', { arr: [{ dbl: 1 }, { dbl: 2 }] }], ...extra] });
const PACK = resource([['RED2', Buffer.from('editor')], ['DATA', encodeKv3({ obj: [
  ['music.startup', ev('dota_update_ui_startup')],
  ['music.main', ev('dota_update_ui_main')],
  ...['explore1', 'explore2', 'explore3'].map((track, i): [string, V] => [`music.explore_${i}`, ev('dota_update_music_3layer', [['track', { str: track }]])]),
  ['music.battle', ev('dota_update_battle_music')],
  ['music.battle_end', ev('dota_update_battle_end')],
  ['music.roshan', ev('dota_update_roshan')],
  ['music.roshan_end', ev('dota_update_roshan_end')],
  ['music.smoke', ev('dota_update_smoke')],
] })]]);
const PACKS = ['soundevents/music/valve_dota_001/soundevents_music.vsndevts_c', 'soundevents/music/valve_ti10/soundevents_music.vsndevts_c'];
const kv = () => readKv3(dataBlock(PACK).data);
const MP3 = Buffer.from('ID3\x04\x00\x00\x00\x00\x00\x00rest of the song', 'latin1');

test('a song file is known by its bytes, and the packs by their events files', () => {
  assert.equal(songKind(Buffer.from('ID3\x04\x00\x00\x00\x00\x00\x00', 'latin1')), 'mp3');
  assert.equal(songKind(Buffer.from([0xff, 0xfb, 0x90, 0x64, 0])), 'mp3');
  assert.equal(songKind(Buffer.from('OggS\x00\x02\x00\x00\x00\x00\x00\x00\x00', 'latin1')), null);
  assert.equal(songKind(Buffer.from(encodeWav(new Float32Array(100), 44100))), 'wav');
  const odd = Buffer.from(encodeWav(new Float32Array(100), 44100));
  odd.writeUInt32LE(11025, 24);
  assert.equal(songKind(odd), null, 'a WAV the compiler would not take');
  assert.equal(songPath('ab12'), 'sounds/d2mm/music/ab12.vsnd');
  const paths = [PACKS[0], 'soundevents/music/valve_dota_001/soundevents_stingers.vsndevts_c', 'soundevents/music/game_sounds_music_test.vsndevts_c'];
  assert.deepEqual(packEvents(paths), [PACKS[0]]);
});

test('the songs go on the menu and the calm layer, the fights\' and Roshan\'s where the game tells them, and nothing else', () => {
  const songs = [songPath('a'), songPath('b')];
  const all = musicEvents(kv(), { calm: songs, fights: [songPath('f')], roshan: [songPath('r')], menu: true, game: true });
  assert.equal(all.changed, 9);
  assert.ok(all.text.includes(songPath('a')) && all.text.includes(songPath('f')) && all.text.includes(songPath('r')) && all.text.includes(SILENCE));
  assert.ok(all.text.startsWith('<!-- kv3 encoding:text'));
  assert.ok(all.text.includes('dota_update_smoke') && all.text.includes('sounds/music/game.vsnd'), 'smoke stays the game\'s');
  assert.equal(musicEvents(kv(), { calm: songs, fights: [], roshan: [], menu: false, game: true }).changed, 3);
  const menu = musicEvents(kv(), { calm: songs, fights: [], roshan: [], menu: true, game: false });
  assert.equal(menu.changed, 2);
  assert.ok(!menu.text.includes(SILENCE));
  const none = musicEvents(kv(), { calm: songs, fights: [], roshan: [], menu: false, game: false });
  assert.equal(none.changed, 0);
  assert.ok(!none.text.includes('d2mm'));
  // the songs lose the loop points and the duration cut for the game's tracks
  const count = (s: string, w: string) => s.split(w).length - 1;
  assert.ok(count(all.text, 'syncpoints') < count(none.text, 'syncpoints'));
  assert.ok(count(all.text, 'vsnd_duration') < count(none.text, 'vsnd_duration'));
  assert.equal(musicEvents(kv(), { calm: [], fights: [], roshan: [], menu: true, game: true }).changed, 0, 'no calm song: the menu stays the game\'s');
  assert.throws(() => musicEvents({ ...kv(), root: { kind: 'string', value: 'x' } }, { calm: songs, fights: [], roshan: [], menu: true, game: true }), /no events/);
});

function world(t: TestContext, { compiles = true } = {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-music-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const game = path.join(dir, 'game');
  const lang = path.join(game, 'dota_russian');
  fs.mkdirSync(lang, { recursive: true });
  fs.mkdirSync(path.join(game, 'dota'), { recursive: true });
  fs.writeFileSync(path.join(game, 'dota', 'pak01_dir.vpk'), buildVpk([
    ...PACKS.map((p) => entryAt(p, PACK)),
    entryAt('soundevents/music/broken_pack/soundevents_music.vsndevts_c', Buffer.from('not a resource')),
  ]));
  const userdata = path.join(dir, 'userdata');
  const installer = new Installer({ userDataDir: userdata, getGamePath: () => game, getLangSuffix: () => 'russian', onProgress: () => {} });
  const library = new Library(userdata);
  const jobs: CompileJob[] = [];
  const lines: string[] = [];
  const compile = async (job: CompileJob) => {
    jobs.push(job);
    const done = compiles ? job.compile : job.compile.slice(1);
    return done.map((rel) => entryAt(compiledOf(rel), Buffer.from(`compiled ${rel}`)));
  };
  let gamePath: string | null = game;
  const music = createOwnMusic({ gamePath: () => gamePath, userDataDir: userdata, installer, library, compile, log: (m) => lines.push(m) });
  const paths = (rec: { files: { relPath: string }[] }) => listVpkPathsFile(path.join(lang, rec.files[0].relPath)).sort();
  const store = path.join(userdata, 'own-music');
  return { library, music, jobs, lines, paths, store, noGame: () => { gamePath = null; } };
}

test('a song is kept once by its bytes, and only an MP3 or a WAV', (t) => {
  const w = world(t);
  const a = w.music.keep(MP3);
  assert.equal(a, w.music.keep(MP3));
  assert.match(a, /^[0-9a-f]{40}$/);
  assert.deepEqual(fs.readdirSync(w.store), [`${a}.mp3`]);
  assert.throws(() => w.music.keep(Buffer.from('OggS\x00\x02 not taken')), /MP3|WAV/);
  w.music.tidy([]);
  assert.deepEqual(fs.readdirSync(w.store), []);
});

test('the songs are built into one record, swapped in its place, and taken off when nothing plays', async (t) => {
  const w = world(t);
  assert.deepEqual(w.music.state(), { songs: [], menu: true, game: true, installed: false, enabled: false });
  const calm = w.music.keep(MP3);
  const fight = w.music.keep(Buffer.from(encodeWav(new Float32Array(100), 44100)));
  const rec = (await w.music.install([
    { id: calm, name: 'Calm one', seconds: 200 },
    { id: fight, name: 'Fight', role: 'fight' },
    { id: calm, name: 'again' }, { id: 'not-an-id', name: 'x' },
  ], { menu: true, game: true }))!;
  assert.match(rec.name, /: 2$/);
  assert.equal(rec.categoryId, 'backgrounds');
  assert.deepEqual(rec.generated, { music: true, menu: true, game: true, rule: RULE, songs: [
    { id: calm, name: 'Calm one', seconds: 200, role: 'calm' }, { id: fight, name: 'Fight', seconds: null, role: 'fight' }] });
  assert.deepEqual(w.paths(rec), [...PACKS, `${songPath(calm)}_c`, `${songPath(fight)}_c`].sort());
  assert.deepEqual(w.jobs[0].compile, [songPath(calm).replace('.vsnd', '.mp3'), songPath(fight).replace('.vsnd', '.wav'), ...PACKS.map((p) => p.replace(/_c$/, ''))]);
  assert.ok(w.lines.some((l) => l.startsWith('music: soundevents/music/broken_pack/soundevents_music.vsndevts_c left as it is')));
  assert.ok(w.lines.includes('music: 2 song(s), 2 pack(s)'));
  assert.equal(w.music.state().installed, true);

  // one song taken off: the same record, and the song nobody uses is gone from the store
  const again = (await w.music.install([{ id: fight, name: 'Fight', role: 'fight' }], { menu: false, game: false }))!;
  assert.equal(again.id, rec.id);
  assert.deepEqual(fs.readdirSync(w.store), [`${fight}.wav`]);
  assert.deepEqual(w.music.state().songs.map((s) => s.role), ['fight']);

  // only calm songs and nowhere to play them: back to the game's
  assert.equal(await w.music.install([{ id: fight, name: 'Fight' }], { menu: false, game: false }), null);
  assert.equal(w.library.list().length, 0);
  assert.ok(w.lines.includes("music: back to the game's"));
});

test('the music is owed a build when an update reaches it or it predates the rule, and is built again in the background', async (t) => {
  const w = world(t);
  assert.equal(w.music.due([]), null, 'no music, nothing owed');
  const song = w.music.keep(MP3);
  const rec = (await w.music.install([{ id: song, name: 's' }], { menu: true, game: false }))!;
  assert.equal(w.music.due([]), null);
  assert.equal(w.music.due(['other']), null);
  assert.equal(w.music.due([rec.id]), rec.id);
  w.library.update(rec.id, { generated: { music: true, songs: [{ id: song, name: 's', seconds: null, role: 'calm' }], menu: true, game: false } } as never);
  assert.equal(w.music.due([]), rec.id, 'built before the rule: never rebuilt yet');

  // switched off by the player: built again, and still off
  w.library.update(rec.id, { enabled: false });
  assert.deepEqual(w.music.rebuildLater(['other']), [rec.id]);
  await new Promise((r) => setTimeout(r, 20));
  const after = w.library.list()[0];
  assert.equal(after.enabled, false);
  assert.equal((after.generated as { rule: number }).rule, RULE);
  assert.deepEqual(w.music.rebuildLater([]), []);
});

test('a song gone from the store, a compile that fell short and no game folder are told', async (t) => {
  const w = world(t);
  const id = 'c'.repeat(40);
  await assert.rejects(w.music.install([{ id, name: 'lost' }], { menu: true, game: true }), /добавь её заново|add it again/i);
  const song = w.music.keep(MP3);
  w.noGame();
  await assert.rejects(w.music.install([{ id: song, name: 's' }], { menu: true, game: true }), /папка игры|game folder/i);
  assert.equal(await w.music.rebuild(), null, 'no record to build');

  const short = world(t, { compiles: false });
  const s2 = short.music.keep(MP3);
  await assert.rejects(short.music.install([{ id: s2, name: 's' }], { menu: true, game: true }), /resourcecompiler/);
  assert.ok(short.lines.includes('music: compiled 2 of 3 files'));
  // a rebuild that fails is told in the log, not thrown at the repair
  short.library.add({ name: 'm', categoryId: 'backgrounds', files: [] } as never);
  const r = short.library.list()[0];
  short.library.update(r.id, { generated: { music: true, songs: [{ id: s2, name: 's', role: 'calm' }], menu: true, game: true, rule: RULE } } as never);
  assert.deepEqual(short.music.rebuildLater([r.id]), [r.id]);
  await new Promise((res) => setTimeout(res, 20));
  assert.ok(short.lines.some((l) => l.startsWith('music: could not build again:')));
});

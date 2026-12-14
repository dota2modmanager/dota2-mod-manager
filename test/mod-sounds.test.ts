// A catalog sound mod heard before it goes in (src/mod-sounds.ts, src/mod-sounds-service.ts), and
// the compiled sounds made playable (src/vsnd.ts), as main's mod_sounds.rs and vsnd.rs test them.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import AdmZip from 'adm-zip';

import { encodeKv3, resource } from './helpers/kv3-build.ts';
import { buildVpk, entryAt } from '../src/vpk.ts';
import { playable, soundInfo, wav } from '../src/vsnd.ts';
import { compiledSound, isVolume, MOST_LISTED, openSounds, soundListing } from '../src/mod-sounds.ts';
import { createModSounds } from '../src/mod-sounds-service.ts';

/** A compiled sound: its format in a CTRL block, the audio after the blocks. */
function ctrlSound(format: string, rate: number, channels: number, seconds: number, audio: Buffer): Buffer {
  const ctrl = encodeKv3({ obj: [['m_vSound', { obj: [['m_nFormat', { str: format }], ['m_nRate', { int: rate }], ['m_nChannels', { int: channels }], ['m_flDuration', { dbl: seconds }], ['m_nStreamingSize', { int: audio.length }]] }]] });
  return Buffer.concat([resource([['CTRL', ctrl]]), audio]);
}

/** An older compiled sound: its format packed into the first bytes of its DATA block. */
function structSound(packed: number, seconds: number, audio: Buffer): Buffer {
  const d = Buffer.alloc(44);
  d.writeUInt32LE(packed, 0);
  d.writeFloatLE(seconds, 12);
  d.writeUInt32LE(audio.length, 28);
  return Buffer.concat([resource([['DATA', d]]), audio]);
}

const MP3 = Buffer.from([0xff, 0xf3, 0x70, 0xc0, 1, 2, 3, 4]);

test('a new sound reads its format from CTRL, MP3 comes out as it is and PCM with a WAV header', () => {
  const mp3 = playable(ctrlSound('MP3', 22050, 1, 0.5, MP3));
  assert.deepEqual([mp3.mime, mp3.bytes, mp3.seconds, mp3.silent], ['audio/mpeg', MP3, 0.5, false]);
  const pcm = playable(ctrlSound('PCM16', 44100, 2, 0.1, Buffer.alloc(40)));
  assert.equal(pcm.mime, 'audio/wav');
  assert.ok(pcm.silent, 'all zero samples are silence');
  assert.equal(pcm.bytes.toString('ascii', 0, 4), 'RIFF');
  assert.deepEqual([pcm.bytes.readUInt16LE(22), pcm.bytes.readUInt32LE(24), pcm.bytes.length], [2, 44100, 84]);
  const quiet8 = playable(ctrlSound('PCM8', 11025, 1, 0, Buffer.alloc(10, 0x80)));
  assert.deepEqual([quiet8.silent, quiet8.seconds, quiet8.bytes.readUInt16LE(34)], [true, 0, 8]);
  assert.throws(() => playable(ctrlSound('ADPCM', 22050, 1, 1, MP3)), /^Error: ADPCM$/);
  assert.throws(() => playable(ctrlSound('OGG', 22050, 1, 1, MP3)), /unknown sound format OGG/);
  assert.throws(() => playable(ctrlSound('PCM16', 900_000, 1, 1, MP3)), /not a sound a webview plays/);
});

test('an older sound packs its format into its DATA block', () => {
  // type 1 (PCM), 16 bits, 1 channel, 22050 Hz
  const pcm16 = (1 | (16 << 2) | (1 << 7) | (22050 << 14)) >>> 0;
  const i = soundInfo(structSound(pcm16, 1.5, Buffer.alloc(8, 1)));
  assert.deepEqual([i.codec, i.rate, i.channels, i.len], ['pcm16', 22050, 1, 8]);
  assert.equal(soundInfo(structSound(2, 1, MP3)).codec, 'mp3');
  assert.equal(soundInfo(structSound(1 | (8 << 2), 1, MP3)).codec, 'pcm8');
  assert.equal(soundInfo(structSound(1 | (2 << 12), 1, MP3)).codec, 'adpcm');
  assert.throws(() => soundInfo(structSound(3, 1, MP3)), /unknown sound type 3/);
  const v4 = Buffer.alloc(44);
  v4.writeUInt16LE(44100, 0); v4[2] = 2; v4[3] = 2; v4.writeUInt32LE(MP3.length, 28);
  const file = Buffer.concat([resource([['DATA', v4]]), MP3]);
  file.writeUInt16LE(4, 6);
  assert.deepEqual([soundInfo(file).codec, soundInfo(file).rate, soundInfo(file).channels], ['mp3', 44100, 2]);
  v4[2] = 9;
  const bad = Buffer.concat([resource([['DATA', v4]]), MP3]);
  bad.writeUInt16LE(4, 6);
  assert.throws(() => soundInfo(bad), /unknown sound format 9/);
});

test('what is not a whole sound is said so', () => {
  assert.throws(() => soundInfo(Buffer.alloc(4)), /not a compiled resource/);
  assert.throws(() => soundInfo(resource([['RERL', Buffer.alloc(4)]])), /not a compiled sound/);
  assert.throws(() => soundInfo(ctrlSound('MP3', 22050, 1, 1, MP3).subarray(0, -2)), /runs past the end/);
  assert.throws(() => soundInfo(structSound(2, 1, MP3).subarray(0, 40)), /DATA block runs past|cut short/);
  const noSound = Buffer.concat([resource([['CTRL', encodeKv3({ obj: [['x', { int: 1 }]] })]])]);
  assert.throws(() => soundInfo(noSound), /no m_vSound/);
  const noRate = resource([['CTRL', encodeKv3({ obj: [['m_vSound', { obj: [['m_nFormat', { str: 'MP3' }]] }]] })]]);
  assert.throws(() => soundInfo(noRate), /no m_nRate/);
  const noSize = resource([['CTRL', encodeKv3({ obj: [['m_vSound', { obj: [['m_nFormat', { str: 'MP3' }], ['m_nRate', { int: 1 }]] }]] })]]);
  assert.throws(() => soundInfo(noSize), /no m_nStreamingSize/);
  assert.equal(wav(Buffer.alloc(2), 1_000_000, 20, 16).readUInt16LE(22), 8, 'a WAV header keeps to what a webview plays');
});

test('a mod is heard by the sounds it brings, else by the game sounds its events name', () => {
  const own = soundListing(['sounds/a.vsnd_c', 'sounds/b.vsnd_c'], ['sounds/vo/x.vsnd_c'], () => true);
  assert.deepEqual(own, [{ path: 'sounds/a.vsnd_c', game: false }, { path: 'sounds/b.vsnd_c', game: false }]);
  const named = soundListing([], ['sounds/vo/a.vsnd_c', 'sounds/vo/b.vsnd_c', 'sounds/vo/a.vsnd_c', 'sounds/vo/gone.vsnd_c'], (p) => !p.includes('gone'));
  assert.deepEqual(named, [{ path: 'sounds/vo/a.vsnd_c', game: true }, { path: 'sounds/vo/b.vsnd_c', game: true }]);
  assert.equal(soundListing([], Array.from({ length: MOST_LISTED + 50 }, (_, i) => `sounds/${i}.vsnd_c`), () => true).length, MOST_LISTED);
  assert.equal(compiledSound('sounds/vo/announcer/ann_01.vsnd'), 'sounds/vo/announcer/ann_01.vsnd_c');
  assert.equal(compiledSound('Sounds\\VO\\x.wav'), 'sounds/vo/x.vsnd_c');
  assert.equal(compiledSound('../evil.vsnd'), null);
  assert.equal(compiledSound('materials/x.vsnd'), null);
  assert.deepEqual(['pak01_dir.vpk', 'pak01_000.vpk', 'pak40.vpk', 'PAK01_012.VPK'].map(isVolume), [false, true, false, true]);
});

function tmp(t: { after: (fn: () => void) => void }) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-mod-sounds-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  return dir;
}

function zipOf(file: string, entries: Record<string, Buffer>): string {
  const z = new AdmZip();
  for (const [name, body] of Object.entries(entries)) z.addFile(name, body);
  z.writeZip(file);
  return file;
}

const events = (files: string[]) => resource([['DATA', encodeKv3({ obj: [['ann.kill', { obj: [['vsnd_files', { arr: files.map((str) => ({ str })) }]] }], ['broken', { obj: [] }]] })]]);

test('an archive is unpacked once, read again from its folder, and unpacked anew for another mod', (t) => {
  const dir = tmp(t);
  const vpk = buildVpk([entryAt('sounds/ui/a.vsnd_c', Buffer.from('one')), entryAt('scripts/x.vsndevts_c', events(['sounds/vo/y.vsnd']))]);
  const zip = zipOf(path.join(dir, 'mod.zip'), { 'Mod/pak40_dir.vpk': vpk, 'Mod/readme.txt': Buffer.from('hi') });
  const root = path.join(dir, 'open');
  const o = openSounds(zip, root, 'sounds/Mod.zip');
  assert.deepEqual(o.sounds(), ['sounds/ui/a.vsnd_c']);
  assert.equal(o.read('sounds/ui/a.vsnd_c')?.toString(), 'one');
  assert.deepEqual(o.namedSounds(), ['sounds/vo/y.vsnd_c']);
  assert.equal(o.movie(), null);
  fs.writeFileSync(path.join(root, 'keep'), 'x');
  openSounds(zip, root, 'sounds/Mod.zip');
  assert.ok(fs.existsSync(path.join(root, 'keep')), 'the same mod again: what was unpacked is read');
  openSounds(zip, root, 'sounds/Other.zip');
  assert.ok(!fs.existsSync(path.join(root, 'keep')), 'another mod: unpacked anew');
});

test('the window lists a mod\'s sounds, plays one, and sees a background\'s movie', async (t) => {
  const dir = tmp(t);
  const game = path.join(dir, 'game');
  fs.mkdirSync(path.join(game, 'dota'), { recursive: true });
  fs.writeFileSync(path.join(game, 'dota', 'pak01_dir.vpk'), buildVpk([entryAt('sounds/vo/y.vsnd_c', ctrlSound('MP3', 22050, 1, 2, MP3))]));
  const zips: Record<string, string> = {
    'announcers/Own.zip': zipOf(path.join(dir, 'own.zip'), { 'pak40_dir.vpk': buildVpk([entryAt('sounds/a.vsnd_c', ctrlSound('PCM16', 8000, 1, 1, Buffer.alloc(4, 1))), entryAt('sounds/big.vsnd_c', Buffer.alloc(8)), entryAt('sounds/odd.vsnd_c', Buffer.from('junk'))]) }),
    'announcers/Events.zip': zipOf(path.join(dir, 'events.zip'), { 'pak41_dir.vpk': buildVpk([entryAt('scripts/x.vsndevts_c', events(['sounds/vo/y.vsnd', 'sounds/vo/gone.vsnd']))]) }),
    'backgrounds/Bg.zip': zipOf(path.join(dir, 'bg.zip'), { 'pak42_dir.vpk': buildVpk([entryAt('panorama/videos/bg.webm', Buffer.from('webm'))]) }),
    'backgrounds/Two.zip': zipOf(path.join(dir, 'two.zip'), { 'pak42_dir.vpk': buildVpk([entryAt('a.webm', Buffer.from('1')), entryAt('b.webm', Buffer.from('2'))]) }),
    'music/Bad.zip': path.join(dir, 'bad.zip'),
  };
  fs.writeFileSync(zips['music/Bad.zip'], 'not a zip');
  const progress: unknown[] = [];
  const logs: string[] = [];
  let downloads = 0;
  const ms = createModSounds({
    userData: dir, gamePath: () => game, progress: (e) => progress.push(e), log: (m) => logs.push(m),
    download: async (c, f) => { downloads++; const z = zips[`${c}/${f}`]; if (!z) throw new Error('404'); return z; },
  });

  assert.deepEqual(await ms.list('announcers', 'Own.zip'), { sounds: ['sounds/a.vsnd_c', 'sounds/big.vsnd_c', 'sounds/odd.vsnd_c'].map((p) => ({ path: p, game: false })) });
  const a = await ms.sound('announcers', 'Own.zip', 'sounds/a.vsnd_c');
  assert.ok('mime' in a && a.mime === 'audio/wav' && !a.silent);
  assert.equal(downloads, 1, 'the open mod is kept: its sounds do not download it again');
  assert.match(String((await ms.sound('announcers', 'Own.zip', 'sounds/vo/y.vsnd_c') as { error: string }).error), /Звука нет|neither/i, 'a mod with its own sounds never plays the game\'s');
  assert.ok('error' in await ms.sound('announcers', 'Own.zip', 'sounds/odd.vsnd_c'));
  assert.deepEqual(await ms.sound('announcers', 'Own.zip', 'sounds/a.txt'), { error: 'not a sound' });

  assert.deepEqual(await ms.list('announcers', 'Events.zip'), { sounds: [{ path: 'sounds/vo/y.vsnd_c', game: true }] });
  const y = await ms.sound('announcers', 'Events.zip', 'sounds/vo/y.vsnd_c');
  assert.ok('mime' in y && y.mime === 'audio/mpeg' && y.seconds === 2, 'read out of the game\'s pak01');

  assert.match(String((await ms.list('heroes', 'X.zip') as { error: string }).error), /no sounds for heroes/);
  assert.match(String((await ms.list('music', 'Missing.zip') as { error: string }).error), /404/);
  assert.ok('error' in await ms.list('music', 'Bad.zip'));
  assert.ok('error' in await ms.sound('music', 'Missing.zip', 'sounds/a.vsnd_c'));
  assert.ok(progress.some((p) => (p as { type: string }).type === 'error'), 'a failed download closes its bar');

  assert.deepEqual(await ms.movie('Bg.zip'), { bytes: Buffer.from('webm') });
  assert.deepEqual(await ms.movie('Two.zip'), {}, 'two movies is not a background of that shape');
  assert.ok('error' in await ms.movie('Gone.zip'));
  assert.ok(logs.length >= 2);

  assert.ok(ms.folderSize() > 0);
  ms.forget();
  assert.equal(ms.folderSize(), 0);
  assert.ok('sounds' in await ms.list('announcers', 'Own.zip'), 'after forgetting, the mod opens again');
});

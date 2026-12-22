/* A sound of the user's own on a hero's event (src/ability-sounds.ts, issue #423): which events the
 * window offers, what replacing and layering write into the events file the compiler reads, and
 * which WAVs it takes. The events here are the shape Valve's are: a type, files, a volume, a layer. */
import test from 'node:test';
import assert from 'node:assert/strict';

import { editedEvents, eventFiles, eventsFile, gameSoundStem, heroEvents, heroesWithSounds, kvText, soundPath, soundPlan, eventVolumes, replaceGain, wavAtVolume, wavProblem, type SoundEdit } from '../src/ability-sounds.ts';
import { readKv3, type Kv3Block, type Kv3Node } from '../src/kv3.ts';
import { encodeKv3 } from './helpers/kv3-build.ts';

const s = (value: string): Kv3Node => ({ kind: 'string', value });
const obj = (o: Record<string, Kv3Node>): Kv3Node => ({ kind: 'object', members: new Map(Object.entries(o)) });
const files = (...f: string[]): Kv3Node => ({ kind: 'array', items: f.map(s) });

const KV = {
  root: obj({
    'Hero_Lion.Voodoo': obj({ type: s('dota_src1_3d'), vsnd_files: files('sounds/weapons/hero/lion/voodoo.vsnd'), soundevent_layer2: s('Hero_Lion.Voodoo.Immortal'), soundevent_layer2_on: s('1') }),
    'Hero_Lion.FingerOfDeath': obj({ type: s('dota_src1_3d'), vsnd_files: files('sounds/weapons/hero/lion/finger.vsnd') }),
    'Hero_Lion.Death': obj({ type: s('dota_null_start') }),
  }),
} as unknown as Kv3Block;

const edit = (event: string, mode: SoundEdit['mode']): SoundEdit => ({ event, mode, volume: 0.9, sound: 'a1b2c3d4e5f6a7b8c9d0', name: 'boom.mp3' });

test('an event with a true or false of the compact kind is written as text (18 heroes have one)', () => {
  const flag = (type: number): Kv3Node => ({ kind: 'other', type });
  const text = kvText(KV, obj({ on: flag(13), off: flag(14), plain: { kind: 'other', type: 2, value: 1 }, none: flag(1) }));
  assert.equal(text, '{\n\ton = true\n\toff = false\n\tplain = true\n\tnone = null\n}');
  assert.throws(() => kvText(KV, flag(99)), /type 99/);
});

test('the window is offered the events that play a sound, and the heroes that have a file of them', () => {
  assert.deepEqual(heroEvents(KV).map((e) => e.name), ['Hero_Lion.Voodoo', 'Hero_Lion.FingerOfDeath'], 'an event that plays nothing has no sound to change');
  const ix = { paths: () => [eventsFile('lion'), eventsFile('axe'), 'soundevents/voscripts/game_sounds_vo_lion.vsndevts_c', 'scripts/items/items_game.txt'] };
  assert.deepEqual(heroesWithSounds(ix), ['axe', 'lion']);
});

test('replacing makes the event play only the sound of the user, without the layers it had', () => {
  const { text, gone } = editedEvents(KV, 'lion', [edit('Hero_Lion.Voodoo', 'replace')]);
  assert.deepEqual(gone, []);
  assert.match(text, /^<!-- kv3 encoding:text/);
  const voodoo = /"Hero_Lion\.Voodoo" = \{([^}]*)\}/.exec(text)![1];
  assert.match(voodoo, new RegExp(`"${soundPath('lion', 'a1b2c3d4e5f6a7b8c9d0')}"`));
  assert.doesNotMatch(voodoo, /voodoo\.vsnd|soundevent_layer/);
  assert.match(voodoo, /type = "dota_src1_3d"/, "the template's type stays");
  assert.match(voodoo, /volume = 0\.90/);
});

test("layering keeps Valve's sound and plays the user's on top, in the first free layer", () => {
  const { text } = editedEvents(KV, 'lion', [edit('Hero_Lion.FingerOfDeath', 'layer'), edit('Hero_Lion.Voodoo', 'layer')]);
  assert.match(text, /"Hero_Lion\.FingerOfDeath\.d2mm_a1b2c3d4" = \{[^}]*mods\/d2mm\/lion\//);
  const finger = /"Hero_Lion\.FingerOfDeath" = \{([^}]*)\}/.exec(text)![1];
  assert.match(finger, /finger\.vsnd/);
  assert.match(finger, /soundevent_layer2 = "Hero_Lion\.FingerOfDeath\.d2mm_a1b2c3d4"/);
  const voodoo = /"Hero_Lion\.Voodoo" = \{([^}]*)\}/.exec(text)![1];
  assert.match(voodoo, /soundevent_layer2 = "Hero_Lion\.Voodoo\.Immortal"/, "Valve's own layer is left where it was");
  assert.match(voodoo, /soundevent_layer3 = "Hero_Lion\.Voodoo\.d2mm_a1b2c3d4"/);
});

test('an event the game no longer has, or one that plays nothing, is passed over and named', () => {
  const { gone } = editedEvents(KV, 'lion', [edit('Hero_Lion.Gone', 'replace'), edit('Hero_Lion.Death', 'layer')]);
  assert.deepEqual(gone, ['Hero_Lion.Gone', 'Hero_Lion.Death']);
});

function wav({ format = 1, rate = 44100, bits = 16 } = {}): Buffer {
  const b = Buffer.alloc(44);
  b.write('RIFF', 0, 'ascii'); b.writeUInt32LE(36, 4); b.write('WAVE', 8, 'ascii');
  b.write('fmt ', 12, 'ascii'); b.writeUInt32LE(16, 16); b.writeUInt16LE(format, 20); b.writeUInt16LE(1, 22);
  b.writeUInt32LE(rate, 24); b.writeUInt32LE(rate * 2, 28); b.writeUInt16LE(2, 32); b.writeUInt16LE(bits, 34);
  b.write('data', 36, 'ascii'); b.writeUInt32LE(0, 40);
  return b;
}

test('the compiler is handed 16-bit PCM WAV at a rate the game plays, and nothing else', () => {
  assert.equal(wavProblem(wav()), null);
  assert.equal(wavProblem(wav({ rate: 48000 })), null);
  assert.match(wavProblem(wav({ bits: 24 }))!, /16-bit/);
  assert.match(wavProblem(wav({ rate: 8000 }))!, /44100/);
  assert.match(wavProblem(wav({ format: 3 }))!, /PCM/);
  assert.match(wavProblem(Buffer.from('ID3 an mp3'))!, /not a WAV/);
});

// main's #819: a pak that carries a hero's events file freezes it, and once Valve changes the file
// the game crashes on that sound. A sound in place of the game's goes in at the game's own files.
test('a replaced sound goes in at the game files its event plays; a layer or an odd path still needs the events file', () => {
  const events = new Map([
    ['A', ['sounds/weapons/hero/lion/a.vsnd', 'sounds/weapons/hero/lion/shared.vsnd']],
    ['B', ['sounds/weapons/hero/lion/shared.vsnd']],
    ['Null', ['null.vsnd']],
  ]);
  const e = (event: string, mode: SoundEdit['mode'], sound: string): SoundEdit => ({ event, mode, volume: 0.5, sound, name: '' });
  const plan = soundPlan(events, new Map([['A', 0.3]]), [e('A', 'replace', 'one'), e('B', 'replace', 'two'), e('Null', 'replace', 'three'), e('A', 'layer', 'four'), e('Gone', 'replace', 'five')]);
  assert.deepEqual(plan.files, [
    { stem: 'sounds/weapons/hero/lion/a', sound: 'one', volume: 0.5, eventVolume: 0.3 },
    { stem: 'sounds/weapons/hero/lion/shared', sound: 'two', volume: 0.5, eventVolume: 1 },
  ], 'two edits on one game file: the later one has it');
  assert.deepEqual(plan.shared, ['sounds/weapons/hero/lion/shared']);
  assert.deepEqual(plan.events.map((x) => x.sound), ['three', 'four']);
  assert.deepEqual(plan.gone, ['Gone']);
});

test("a game file's stem is a plain lowercase path under sounds/, or nothing", () => {
  assert.equal(gameSoundStem('Sounds\\Weapons\\Hero/Lion/Finger.vsnd'), 'sounds/weapons/hero/lion/finger');
  assert.equal(gameSoundStem('sounds/a/b.wav'), 'sounds/a/b');
  for (const odd of ['null.vsnd', 'sounds/../x.vsnd', 'sounds/a b.vsnd', 'sounds/', 'sounds//x.vsnd']) assert.equal(gameSoundStem(odd), null, odd);
});

test('an event tells how many others play one of its files, where a replaced sound is heard too', () => {
  const kv = { root: obj({
    A: obj({ vsnd_files: files('sounds/x.vsnd', 'sounds/y.vsnd') }), B: obj({ vsnd_files: files('sounds/x.vsnd') }),
    C: obj({ vsnd_files: files('sounds/y.vsnd', 'sounds/x.vsnd') }), D: obj({ vsnd_files: files('sounds/z.vsnd') }), E: obj({ type: s('none') }),
  }) } as unknown as Kv3Block;
  assert.deepEqual([...eventFiles(kv).keys()], ['A', 'B', 'C', 'D']);
  assert.deepEqual(heroEvents(kv).map((x) => [x.name, x.shares]), [['A', 2], ['B', 2], ['C', 2], ['D', 0]]);
});

test("a WAV taking a game file's place carries the volume in its samples", () => {
  const wav = Buffer.alloc(44 + 6);
  wav.write('RIFF', 0, 'ascii'); wav.write('WAVE', 8, 'ascii');
  wav.write('fmt ', 12, 'ascii'); wav.writeUInt32LE(16, 16);
  wav.write('data', 36, 'ascii'); wav.writeUInt32LE(6, 40);
  [1000, -2000, 32767].forEach((v, i) => wav.writeInt16LE(v, 44 + i * 2));
  const half = wavAtVolume(wav, 0.5);
  assert.deepEqual([0, 1, 2].map((i) => half.readInt16LE(44 + i * 2)), [500, -1000, 16384]);
  assert.deepEqual(wavAtVolume(wav, 1), wav, 'full volume is the file as it is');
  assert.deepEqual(wav.readInt16LE(44), 1000, 'the stored file is not touched');
});

// main's #1053: the game's event still applies its own volume on top of a replaced file (0.2 for
// the chat wheel, 0.3 to 0.6 for pings), so a sound played at a fifth to a half of the file.
test("a replaced file makes up for its event's own volume, never past the headroom", () => {
  assert.equal(replaceGain(1, 0.2, 3000), 5, 'a quiet file under the chat wheel: five times');
  assert.equal(replaceGain(0.5, 0.2, 3000), 2.5, 'the slider still counts');
  assert.ok(Math.abs(replaceGain(1, 0.2, 15000) - 30934 / 15000) < 1e-9, 'capped at the headroom');
  assert.equal(replaceGain(0.8, 0.2, 32767), 0.8, 'a file at full scale keeps the slider alone');
  assert.equal(replaceGain(0.8, 1, 3000), 0.8, 'an event at 1 needs nothing');
  assert.equal(replaceGain(0.8, 1.5, 3000), 0.8);
  assert.equal(replaceGain(0.8, 0, 3000), 0.8);
  assert.equal(replaceGain(0.8, 0.2, 0), 0.8, 'silence stays silence');
});

test("an event's volume is read from the events file, and one without a readable positive volume is left out", () => {
  const kv = readKv3(encodeKv3({ obj: [['Wheel', { obj: [['volume', { dbl: 0.25 }]] }], ['Zero', { obj: [['volume', { dbl: 0 }]] }],
    ['Text', { obj: [['volume', { str: 'loud' }]] }], ['None', { obj: [] }]] }));
  assert.deepEqual([...eventVolumes(kv)], [['Wheel', 0.25]]);
});

test('a quiet WAV under a quiet event is boosted end to end, and a full-scale one is left as it is', () => {
  const make = (samples: number[]) => {
    const wav = Buffer.alloc(44 + samples.length * 2);
    wav.write('RIFF', 0, 'ascii'); wav.write('WAVE', 8, 'ascii');
    wav.write('fmt ', 12, 'ascii'); wav.writeUInt32LE(16, 16);
    wav.write('data', 36, 'ascii'); wav.writeUInt32LE(samples.length * 2, 40);
    samples.forEach((v, i) => wav.writeInt16LE(v, 44 + i * 2));
    return wav;
  };
  const read = (b: Buffer) => Array.from({ length: (b.length - 44) / 2 }, (_, i) => b.readInt16LE(44 + i * 2));
  assert.deepEqual(read(wavAtVolume(make([1000, -3000]), 1, 0.2)), [5000, -15000]);
  assert.deepEqual(read(wavAtVolume(make([1000, -32768]), 1, 0.2)), [1000, -32768]);
});

/* The author's drafts (src/creator.ts, issue #236): a draft keeps what the form sends, refuses a file
 * that is not what it says, names what is still missing, and comes out as the archive PreMod makes
 * (src/creator-premod.ts), held to the catalog's upload rules. */
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import AdmZip from 'adm-zip';

import { colorsOf, createCreator, normalize } from '../src/creator.ts';
import { latinName, pakName } from '../src/creator-premod.ts';
import { VPK_SIGNATURE } from '../src/vpk-read.ts';

const WEBP = Buffer.concat([Buffer.from('RIFF'), Buffer.alloc(4), Buffer.from('WEBPVP8 '), Buffer.alloc(8)]);
const PNG = Buffer.from('89504e470d0a1a0a', 'hex');
/** Chromium's part (src/creator-preview.ts), stood in for: a PNG becomes the WebP, anything else is no picture. */
const preview = async (b: Buffer) => (b.subarray(0, 8).equals(PNG) ? WEBP : null);

function setup() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mm-creator-'));
  const vpk = path.join(dir, 'glow.vpk');
  const head = Buffer.alloc(12);
  head.writeUInt32LE(VPK_SIGNATURE, 0);
  fs.writeFileSync(vpk, head);
  const png = path.join(dir, 'glow.png');
  fs.writeFileSync(png, PNG);
  const txt = path.join(dir, 'notes.txt');
  fs.writeFileSync(txt, 'not a vpk');
  return { dir, vpk, png, txt, creator: createCreator({ userDataDir: path.join(dir, 'user'), preview }) };
}

test('a new draft keeps what the form sends, trimmed, and lists first when touched last', () => {
  const { creator } = setup();
  const a = creator.save(null, { name: '  Blue glow  ', author: 'me' });
  assert.equal(a.name, 'Blue glow');
  assert.equal(a.styles.length, 1);
  const b = creator.save(null, { name: 'Second' });
  assert.deepEqual(creator.list().map((d) => d.id), [b.id, a.id]);
  creator.save(a.id, { description: 'x'.repeat(5000) });
  const [first] = creator.list();
  assert.equal(first.id, a.id);
  assert.equal(first.description.length, 2000);
});

test('a file that is not a VPK or a picture is refused, and the draft is unchanged', () => {
  const { creator, txt } = setup();
  const { vpk } = setup();
  const d = creator.save(null, { name: 'x' });
  assert.throws(() => creator.attach(d.id, 0, 'vpk', txt));
  assert.throws(() => creator.attach(d.id, 0, 'picture', txt));
  assert.throws(() => creator.attach(d.id, 9, 'vpk', vpk));
  assert.throws(() => creator.attach(d.id, 0.5, 'vpk', vpk));
  assert.equal(creator.list()[0].styles[0].vpk, null);
});

test('an id that is not a draft id does not reach outside the drafts folder', () => {
  const { creator } = setup();
  assert.throws(() => creator.remove('../../etc'));
  assert.throws(() => creator.save('../x', {}));
});

test('what is missing is named, and the archive is refused until nothing is', async () => {
  const { creator, vpk, png } = setup();
  const d = creator.save(null, {});
  assert.equal(creator.missing(d).length, 5);
  await assert.rejects(creator.bundle(d.id));
  creator.save(d.id, { name: 'Blue glow', category: 'river', author: 'me' });
  creator.attach(d.id, 0, 'vpk', vpk);
  const full = creator.attach(d.id, 0, 'picture', png);
  assert.deepEqual(creator.missing(full), []);
  // a second style asks for its own files and its own name
  const two = creator.save(d.id, { styles: [{ label: '' }, { label: '' }] });
  assert.equal(creator.missing(two).length, 4);
  const nobody = creator.save(d.id, { styles: [{ label: '' }], authorMode: 'skip', author: '' });
  assert.deepEqual(creator.missing(nobody), [], 'crediting nobody needs no author');
});

test('the archive is the one PreMod makes: the VPK zipped as a pak, a WebP preview, mod.json and hash.json', async () => {
  const { creator, vpk, png } = setup();
  const d = creator.save(null, { name: 'Blue glow', category: 'river', author: 'https://example.com/me', styles: [{ label: 'Day' }, { label: 'Night' }] });
  for (const i of [0, 1]) {
    creator.attach(d.id, i, 'vpk', vpk);
    creator.attach(d.id, i, 'picture', png);
  }
  const { name, zip } = await creator.bundle(d.id);
  assert.equal(name, 'Blue glow.zip');
  const z = new AdmZip(zip);
  assert.deepEqual(z.getEntries().map((e) => e.entryName).sort(),
    ['Blue glow Night.webp', 'Blue glow Night.zip', 'Blue glow.webp', 'Blue glow.zip', 'hash.json', 'mod.json', 'submit.json']);
  const entry = JSON.parse(z.readAsText('mod.json'));
  assert.equal(entry.name, 'Blue glow');
  assert.equal(entry.file, 'Blue glow.zip');
  assert.equal(entry.preview, 'Blue glow.webp');
  assert.deepEqual(entry.styles.map((s: { label: string }) => s.label), ['Day', 'Night']);
  assert.deepEqual(entry.links, [{ type: 'author', url: 'https://example.com/me' }]);
  const inner = new AdmZip(z.getEntry('Blue glow.zip')!.getData());
  // the game loads only pakNN_dir.vpk: a VPK named after the mod did nothing when unpacked by hand
  const pak = pakName('Blue glow');
  assert.match(pak, /^pak(3\d|[4-9]\d)_dir\.vpk$/);
  assert.deepEqual(inner.getEntries().map((e) => e.entryName), [pak]);
  assert.ok(inner.getEntry(pak)!.getData().equals(fs.readFileSync(vpk)));
  const hash = JSON.parse(z.readAsText('hash.json'));
  assert.equal(hash.mod_name, 'Blue glow');
  assert.match(hash.vpk_hash, /^[0-9a-f]{64}$/);
  assert.deepEqual(JSON.parse(z.readAsText('submit.json')), { mode: 'new', category: 'river', hero: null, description: null });
  assert.ok(z.getEntry('Blue glow.webp')!.getData().equals(WEBP), 'the picture as the preview the maker made');
});

test('a clip or a file no picture reader takes is no preview', async () => {
  const { creator, vpk, dir } = setup();
  const d = creator.save(null, { name: 'Blue glow', category: 'river', author: 'me' });
  creator.attach(d.id, 0, 'vpk', vpk);
  const clip = path.join(dir, 'a.mp4');
  fs.writeFileSync(clip, 'x');
  creator.attach(d.id, 0, 'picture', clip);
  await assert.rejects(creator.bundle(d.id), /видео|clip/i);
  const fake = path.join(dir, 'b.png');
  fs.writeFileSync(fake, 'not a png');
  creator.attach(d.id, 0, 'picture', fake);
  await assert.rejects(creator.bundle(d.id), /превью|preview/i);
});

test('the catalog’s rules: a Latin name, the hero then a title in a hero’s mod, three styles at most', async () => {
  const { creator, vpk, png } = setup();
  const d = creator.save(null, { name: 'Синий свет', category: 'heroes', hero: 'Anti-Mage', author: 'me' });
  creator.attach(d.id, 0, 'vpk', vpk);
  creator.attach(d.id, 0, 'picture', png);
  await assert.rejects(creator.bundle(d.id), /латиниц|Latin/i);
  creator.save(d.id, { name: 'Blue Glow' });
  await assert.rejects(creator.bundle(d.id), /геро|hero/i);
  creator.save(d.id, { name: 'Anti-Mage' });
  await assert.rejects(creator.bundle(d.id), /после имени героя|after the hero/i);
  creator.save(d.id, { name: 'Anti-Mage Blue Glow' });
  assert.equal((await creator.bundle(d.id)).name, 'Anti-Mage Blue Glow.zip');
  creator.save(d.id, { hero: '' });
  await assert.rejects(creator.bundle(d.id), /выбери героя|hero/i);
  const many = creator.save(d.id, { styles: [1, 2, 3, 4].map((i) => ({ label: `s${i}` })) });
  assert.equal(many.styles.length, 3, 'the form keeps no more styles than the catalog takes');
});

test('a style dropped takes its files with it, and a deleted draft is gone from disk', () => {
  const { creator, vpk } = setup();
  const d = creator.save(null, { styles: [{ label: 'a' }, { label: 'b' }] });
  const withFile = creator.attach(d.id, 1, 'vpk', vpk);
  const file = path.join(creator.folder(d.id), withFile.styles[1].vpk!);
  assert.ok(fs.existsSync(file));
  creator.save(d.id, { styles: [{ label: 'a' }] });
  assert.ok(!fs.existsSync(file));
  creator.remove(d.id);
  assert.deepEqual(creator.list(), []);
});

test('a name is Latin words with single spaces, or a hero’s hyphen', () => {
  assert.ok(latinName('Arcana Pudge 2'));
  assert.ok(latinName('Anti-Mage Blue Glow'));
  assert.ok(!latinName('Arcana  Pudge'));
  assert.ok(!latinName(' Arcana'));
  assert.ok(!latinName('Пудж'));
});

test('a style takes two colours, and falls back to the palette', () => {
  assert.deepEqual(colorsOf(['#AABBCC', '#112233', '#445566'], 0), ['#aabbcc', '#112233']);
  assert.deepEqual(colorsOf('nope', 1), ['#ff8f8f']);
});

test('a draft keeps the form’s credits, tags and style colours', () => {
  const { creator } = setup();
  const d = creator.save(null, {
    name: 'Blue Glow', category: 'hero-items', subcategory: 'weapons', hero: 'Anti-Mage',
    authorMode: 'new', author: 'me', authorUrl: 'https://example.com/me',
    extraMode: 'source', extraOrigin: 'new', extraName: 'someone', extraUrl: 'https://example.com/source',
    video: 'https://youtu.be/x', tags: { weapon: true, effects: false, 'bad key': true },
    styles: [{ label: 'Day', colors: ['#112233', '#445566'] }, { label: 'Night', colors: ['#778899'] }],
  });
  const [listed] = creator.list();
  assert.equal(listed.subcategory, 'weapons');
  assert.equal(listed.extraMode, 'source');
  assert.equal(listed.extraOrigin, 'new');
  assert.deepEqual(listed.tags, { weapon: true }, 'only the switches that are on are kept');
  assert.deepEqual(listed.styles.map((s) => s.colors), [['#112233', '#445566'], ['#778899']]);
  assert.equal(creator.save(d.id, { authorMode: 'existing', author: '' }).authorMode, 'existing');
  const picked = creator.save(d.id, { author: 'Someone', authorMode: 'nonsense' });
  assert.equal(picked.authorMode, 'existing', 'a mode it does not know leaves the one there');
  assert.equal(picked.author, 'Someone');
});

test('an older draft reads in the current shape, and a field this app does not know stays', () => {
  const d = normalize({ id: 'x', name: ' Old ', source: 'https://example.com/src', styles: [{ label: 'a', vpk: '' }], future: 7 });
  assert.equal(d.name, 'Old');
  assert.equal(d.extraMode, 'source');
  assert.equal(d.extraName, 'https://example.com/src');
  assert.equal(d.authorMode, 'new');
  assert.equal(d.styles[0].vpk, null);
  assert.deepEqual(d.styles[0].colors, ['#ddd4ff']);
  assert.equal(d.future, 7);
});

test('a credit is a name or a link, and a second credit is kept beside the author', async () => {
  const { creator, vpk, png } = setup();
  const d = creator.save(null, { name: 'Blue glow', category: 'river', author: 'me', authorUrl: 'https://example.com/me', extraMode: 'modded', extraName: 'Old Glow' });
  creator.attach(d.id, 0, 'vpk', vpk);
  creator.attach(d.id, 0, 'picture', png);
  const z = new AdmZip((await creator.bundle(d.id)).zip);
  assert.deepEqual(JSON.parse(z.readAsText('mod.json')).links, [{ type: 'author', url: 'https://example.com/me' }, { type: 'modded', name: 'Old Glow' }]);
  creator.save(d.id, { authorMode: 'skip' });
  const nobody = new AdmZip((await creator.bundle(d.id)).zip);
  assert.deepEqual(JSON.parse(nobody.readAsText('mod.json')).links, [{ type: 'modded', name: 'Old Glow' }]);
});

test('a mod from My mods starts a draft with its VPK in style one', () => {
  const { creator, vpk } = setup();
  const bytes = fs.readFileSync(vpk);
  const d = creator.draftAround({ name: 'Pudge Red', category: 'hero-items' }, bytes);
  assert.equal(d.name, 'Pudge Red');
  assert.ok(fs.readFileSync(path.join(creator.folder(d.id), d.styles[0].vpk!)).equals(bytes));
  assert.ok(!creator.missing(creator.list()[0]).includes('VPK'));
  assert.throws(() => creator.draftAround({}, Buffer.from('not a vpk')), /VPK/);
  assert.equal(creator.list().length, 1, 'a refused file leaves no empty draft behind');
});

test('the terms are recorded for this installation, and new terms are asked again', () => {
  const { creator } = setup();
  assert.deepEqual(creator.consent('1'), { accepted: false, version: '', at: null });
  assert.deepEqual(creator.acceptTerms('1', '2026-01-01T00:00:00.000Z'), { accepted: true, version: '1', at: '2026-01-01T00:00:00.000Z' });
  assert.deepEqual(creator.consent('1'), { accepted: true, version: '1', at: '2026-01-01T00:00:00.000Z' });
  assert.equal(creator.consent('2').accepted, false);
});

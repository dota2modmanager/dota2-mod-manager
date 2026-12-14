/* The window's half of a sound of the user's own on a hero's sound event (issue #423; the events
 * themselves are src/ability-sounds.ts). One record in My mods per hero, since a hero's sounds are
 * one events file and two paks of it would hide each other; each sound in it can be taken off on
 * its own, and taking off the last removes the record.
 *
 * The user's WAVs are kept in userData/ability-sounds by their sha1, so building the hero again (a
 * sound added or taken off, or after a Dota update rewrote his events file) needs nothing but what
 * the app has. The window decodes whatever the user dropped in (MP3, OGG, WAV) and hands over
 * 16-bit PCM; this side checks it again before anything is compiled.
 */
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { editedEvents, eventFiles, eventsFile, eventVolumes, heroEvents, heroesWithSounds, soundHero, soundPath, soundPlan, wavAtVolume, wavProblem, type HeroEvent, type SoundEdit, type SoundMode } from './ability-sounds.ts';
import { swapPak, writePak, type PakInstaller } from './generated-pak.ts';
import { buildVpk, sharedVpkIndex, type VpkEntry } from './vpk.ts';
import { readKv3 } from './kv3.ts';
import { dataBlock } from './resource.ts';
import { heroDisplayName } from './hero-names.ts';
import { t } from './i18n.ts';
import { errorText } from './error-text.ts';
import type { CompileJob } from './resource-compiler.ts';
import type { Library } from './library.ts';
import type { LibRecord } from './types.ts';

/** What a sounds record was built from; `rule` 2: built by main's #819 rule (soundPlan). */
export interface SoundsGenerated { sounds: string; edits: SoundEdit[]; rule?: number }

/** How the paks are built: 2 puts a sound in place of the game's own file and writes the events file only when it must. */
export const RULE = 2;

/** What the window shows for a hero: his events, and the sounds already on them. */
export interface HeroSounds { hero: string; events: HeroEvent[]; edits: SoundEdit[]; recId: string | null }

/** The longest sound the window takes: 30 s of 48 kHz stereo is 5.5 MB. */
export const MAX_WAV = 8 * 1024 * 1024;

/** The service the sounds:* channels call. */
export function createAbilitySounds({ gamePath, userDataDir, installer, library, compile, log = () => {}, onRebuilt = () => {} }: {
  gamePath: () => string | null | undefined;
  userDataDir: string;
  installer: PakInstaller;
  library: Pick<Library, 'list' | 'add' | 'update' | 'removeRecord'>;
  compile: (job: CompileJob) => Promise<VpkEntry[]>;
  log?: (msg: string) => void;
  /** after a rebuild run: the master pak follows what changed */
  onRebuilt?: () => void;
}) {
  const store = path.join(userDataDir, 'ability-sounds');
  const pak01 = () => {
    const g = gamePath();
    if (!g) throw new Error(t('Не указана папка игры'));
    return sharedVpkIndex(path.join(g, 'dota', 'pak01_dir.vpk'));
  };
  const eventsOf = (hero: string) => {
    const raw = pak01().read(eventsFile(hero));
    if (!raw) throw new Error(t('У этого героя нет файла звуков'));
    return readKv3(dataBlock(raw).data);
  };
  const recordOf = (hero: string): LibRecord | null =>
    library.list().find((r) => (r.generated as SoundsGenerated | undefined)?.sounds === hero) ?? null;
  const editsOf = (hero: string) => ((recordOf(hero)?.generated as SoundsGenerated | undefined)?.edits ?? []);

  /** The hero's pak: the user's sounds compiled in place of the game's own files, and the events file only for what has no file to take (ability-sounds.ts `SoundPlan`). */
  async function build(hero: string, edits: SoundEdit[]): Promise<Buffer> {
    const kv = eventsOf(hero);
    const plan = soundPlan(eventFiles(kv), eventVolumes(kv), edits);
    if (plan.gone.length) log(`sounds: ${hero}: ${plan.gone.length} events are not in the game any more, first ${plan.gone[0]}`);
    if (plan.shared.length) log(`sounds: ${hero}: ${plan.shared.length} game files wanted by two sounds, the later kept, first ${plan.shared[0]}`);
    const wav = (sound: string) => fs.readFileSync(path.join(store, `${sound}.wav`));
    const files = plan.files.map(({ stem, sound, volume, eventVolume }) => ({ path: `${stem}.wav`, data: wavAtVolume(wav(sound), volume, eventVolume) }));
    if (plan.events.length) {
      const { text } = editedEvents(kv, hero, plan.events);
      for (const sound of new Set(plan.events.map((e) => e.sound))) files.push({ path: soundPath(hero, sound).replace(/\.vsnd$/, '.wav'), data: wav(sound) });
      files.push({ path: eventsFile(hero).replace(/_c$/, ''), data: Buffer.from(text) });
    }
    if (!files.length) throw new Error(t('У героя нет такого звука'));
    const out = await compile({ id: `snd_${hero}`.slice(0, 64), files, compile: files.map((f) => f.path) });
    const want = new Set(files.map((f) => `${f.path.replace(/\.wav$/, '.vsnd')}_c`));
    const at = (e: VpkEntry) => `${e.folder}/${e.name}.${e.ext}`;
    const kept = out.filter((e) => want.has(at(e)));
    if (kept.length !== want.size) throw new Error(t('resourcecompiler.exe не собрал звуки'));
    return buildVpk(kept);
  }

  /** The hero built again with `edits`: in his record's slot, a new record, or none when empty. A
   *  rebuild (`keepOff`) leaves a record switched off as it was. */
  async function apply(hero: string, edits: SoundEdit[], keepOff = false): Promise<LibRecord | null> {
    const old = recordOf(hero);
    if (!edits.length) {
      if (old) { installer.remove(old.files, { recId: old.id }); library.removeRecord(old.id); }
      return null;
    }
    const vpk = await build(hero, edits);
    const name = t('Свои звуки: {0}', heroDisplayName(soundHero(hero)));
    const generated: SoundsGenerated = { sounds: hero, edits, rule: RULE };
    if (old) {
      const files = swapPak(installer, old, vpk, keepOff && old.enabled === false);
      return library.update(old.id, { name, files, generated, enabled: keepOff ? old.enabled !== false : true, updatedAt: Date.now() }) as LibRecord;
    }
    const rec = library.add({ name, categoryId: 'hero-sounds', styleLabel: null, fileRef: null, preview: null, files: writePak(installer, vpk) });
    return library.update(rec.id, { generated }) as LibRecord;
  }

  /** The records holding a hero's own sounds that a Dota update leaves to build again: those among
   *  `ids` it reached, and any built before RULE, whose pak may still carry the events file and so
   *  freeze it (main's #819). */
  function due(ids: string[]): { id: string; hero: string }[] {
    return library.list().flatMap((r) => {
      const g = r.generated as SoundsGenerated | undefined;
      return g?.sounds && (ids.includes(r.id) || g.rule !== RULE) ? [{ id: r.id, hero: g.sounds }] : [];
    });
  }

  return {
    /** Every hero with an events file: the file's name, the hero's own id (for his portrait), and his name. */
    heroes(): { id: string; hero: string; name: string }[] {
      return heroesWithSounds(pak01()).map((id) => ({ id, hero: soundHero(id), name: heroDisplayName(soundHero(id)) }));
    },

    /** A hero's events and the sounds of the user's on them. */
    hero(hero: string): HeroSounds {
      return { hero, events: heroEvents(eventsOf(hero)), edits: editsOf(hero), recId: recordOf(hero)?.id ?? null };
    },

    /** The user's sound on `event`, in place of one already there. */
    async add(hero: string, event: string, mode: SoundMode, volume: number, wav: Buffer, label: string): Promise<LibRecord | null> {
      const why = wavProblem(wav);
      if (why) throw new Error(t('Этот звук не подходит: {0}', why));
      if (!heroEvents(eventsOf(hero)).some((e) => e.name === event)) throw new Error(t('У героя нет такого звука'));
      const sound = crypto.createHash('sha1').update(wav).digest('hex');
      fs.mkdirSync(store, { recursive: true });
      fs.writeFileSync(path.join(store, `${sound}.wav`), wav);
      const edits = [...editsOf(hero).filter((e) => e.event !== event), { event, mode, volume, sound, name: label.slice(0, 120) }];
      const rec = await apply(hero, edits);
      log(`sounds: ${hero}: ${event} ${mode} with ${sound.slice(0, 8)}, ${edits.length} in all`);
      return rec;
    },

    /** The user's sound off `event`; the last one off takes the record with it. */
    async remove(hero: string, event: string): Promise<LibRecord | null> {
      return apply(hero, editsOf(hero).filter((e) => e.event !== event));
    },

    /** The hero built again from the game's current events file, after a Dota update. */
    async rebuild(hero: string): Promise<LibRecord | null> {
      return apply(hero, editsOf(hero), true);
    },

    due,

    /** After a Dota update: each owed hero built again, one after another, once the repair has
     *  answered; their records' ids. */
    rebuildLater(ids: string[]): string[] {
      const owed = due(ids);
      if (!owed.length) return [];
      void (async () => {
        for (const { hero } of owed) {
          try { await apply(hero, editsOf(hero), true); } catch (err) { log(`sounds: ${hero}: could not build again after the update: ${errorText(err)}`); }
        }
        onRebuilt();
      })();
      return owed.map((o) => o.id);
    },
  };
}

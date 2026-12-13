/* A compiled sound (.vsnd_c) made into something the window can play (main's formats/vsnd.rs).
 *
 * The audio sits after the resource's header and blocks, as it was compiled: MP3 as it is, PCM
 * without a header of its own. A newer sound says its format in a CTRL block (KV3); an older one
 * packs it into the first bytes of its DATA block. MP3 goes to the window as it is, PCM with a
 * WAV header in front. ADPCM is a format the window cannot play, and is said so.
 */
import { resourceBlocks } from './resource.ts';
import { numberOf, readKv3, type Kv3Node } from './kv3.ts';

/** How the samples are stored. */
export type Codec = 'pcm8' | 'pcm16' | 'mp3' | 'adpcm';

/** What a sound's header says, and where its audio is. */
export interface SoundInfo { codec: Codec; rate: number; channels: number; seconds: number; start: number; len: number }

/** A sound ready for the window: its type, its bytes, how long it lasts, and whether it is all silence. */
export interface Playable { mime: 'audio/mpeg' | 'audio/wav'; bytes: Buffer; seconds: number; silent: boolean }

const SHORT = "the sound's info is cut short";
const MOST_RATE = 384_000;
const MOST_CHANNELS = 8;

const bits = (v: number, from: number, n: number) => (v >>> from) & ((1 << n) - 1);
const whole = (n: number | undefined, most = 0xffffffff) => (n !== undefined && Number.isFinite(n) && n >= 0 && n <= most ? Math.trunc(n) : null);

type Header = [Codec, number, number, number, number];

function fromStruct(d: Buffer, version: number): Header {
  if (d.length < 32) throw new Error(SHORT);
  let codec: Codec, rate: number, channels: number;
  if (version >= 4) {
    const kinds: Codec[] = ['pcm16', 'pcm8', 'mp3', 'adpcm'];
    if (d[2] >= kinds.length) throw new Error(`unknown sound format ${d[2]}`);
    [codec, rate, channels] = [kinds[d[2]], d.readUInt16LE(0), d[3]];
  } else {
    const packed = d.readUInt32LE(0);
    const type = bits(packed, 0, 2);
    if (type === 2) codec = 'mp3';
    else if (type === 1 && bits(packed, 12, 2) === 2) codec = 'adpcm';
    else if (type === 1 && bits(packed, 2, 5) === 8) codec = 'pcm8';
    else if (type <= 1) codec = 'pcm16';
    else throw new Error(`unknown sound type ${type}`);
    [rate, channels] = [bits(packed, 14, 16), bits(packed, 7, 2)];
  }
  return [codec, rate, channels, d.readFloatLE(12), d.readUInt32LE(28)];
}

function fromCtrl(ctrl: Buffer): Header {
  const kv = readKv3(ctrl);
  const sound = kv.root.kind === 'object' ? kv.root.members.get('m_vSound') : undefined;
  if (sound?.kind !== 'object') throw new Error("no m_vSound in the sound's CTRL");
  const get = (k: string): Kv3Node | undefined => sound.members.get(k);
  const num = (k: string) => { const n = get(k); return n?.kind === 'number' ? numberOf(kv, n) : undefined; };
  const format = get('m_nFormat');
  const named = format?.kind === 'string' ? format.value : '(none)';
  const codec = ({ MP3: 'mp3', PCM16: 'pcm16', PCM8: 'pcm8', ADPCM: 'adpcm' } as Record<string, Codec>)[named];
  if (!codec) throw new Error(`unknown sound format ${named}`);
  if (num('m_nRate') === undefined) throw new Error('no m_nRate');
  const rate = whole(num('m_nRate'));
  if (rate === null) throw new Error('a rate that is no number');
  const channels = whole(num('m_nChannels') ?? 1);
  if (channels === null) throw new Error('channels that are no number');
  if (num('m_nStreamingSize') === undefined) throw new Error('no m_nStreamingSize');
  const streamed = whole(num('m_nStreamingSize'));
  if (streamed === null) throw new Error('a streamed size that is no number');
  return [codec, rate, channels, num('m_flDuration') ?? 0, streamed];
}

/** The sound's format and where its audio lies; an error for a file that is not one. */
export function soundInfo(file: Buffer): SoundInfo {
  if (file.length < 16) throw new Error('not a compiled resource');
  const header = file.readUInt32LE(0);
  const version = file.readUInt16LE(6);
  const blocks = resourceBlocks(file);
  const ctrl = blocks.find((b) => b.name === 'CTRL');
  const data = blocks.find((b) => b.name === 'DATA');
  const slice = (b: { at: number; size: number }, name: string) => {
    if (b.at + b.size > file.length) throw new Error(`the ${name} block runs past the end`);
    return file.subarray(b.at, b.at + b.size);
  };
  let got: Header;
  if (ctrl) got = fromCtrl(slice(ctrl, 'CTRL'));
  else if (data && data.size > 0) got = fromStruct(slice(data, 'DATA'), version);
  else throw new Error('not a compiled sound');
  const [codec, rate, channels, seconds, streamed] = got;
  if (header + streamed > file.length) throw new Error("the sound's audio runs past the end of the file");
  if (rate > MOST_RATE || channels > MOST_CHANNELS) throw new Error(`${rate} Hz in ${channels} channels is not a sound a webview plays`);
  return { codec, rate, channels, seconds, start: header, len: streamed };
}

/** PCM with a WAV header in front. */
export function wav(pcm: Buffer, rate: number, channels: number, depth: 8 | 16): Buffer {
  const ch = Math.min(Math.max(channels, 1), MOST_CHANNELS);
  const hz = Math.min(rate, MOST_RATE);
  const align = (ch * depth) / 8;
  const head = Buffer.alloc(44);
  head.write('RIFF', 0, 'ascii');
  head.writeUInt32LE(Math.min(36 + pcm.length, 0xffffffff), 4);
  head.write('WAVEfmt ', 8, 'ascii');
  head.writeUInt32LE(16, 16);
  head.writeUInt16LE(1, 20);
  head.writeUInt16LE(ch, 22);
  head.writeUInt32LE(hz, 24);
  head.writeUInt32LE(hz * align, 28);
  head.writeUInt16LE(align, 32);
  head.writeUInt16LE(depth, 34);
  head.write('data', 36, 'ascii');
  head.writeUInt32LE(pcm.length, 40);
  return Buffer.concat([head, pcm]);
}

/** The sound as the window plays it; an error 'ADPCM' for that format, which it cannot. */
export function playable(file: Buffer): Playable {
  const i = soundInfo(file);
  const audio = file.subarray(i.start, i.start + i.len);
  const seconds = Number.isFinite(i.seconds) && i.seconds > 0 ? i.seconds : 0;
  if (i.codec === 'mp3') return { mime: 'audio/mpeg', bytes: Buffer.from(audio), seconds, silent: false };
  if (i.codec === 'pcm16') return { mime: 'audio/wav', bytes: wav(audio, i.rate, i.channels, 16), seconds, silent: audio.every((b) => b === 0) };
  if (i.codec === 'pcm8') return { mime: 'audio/wav', bytes: wav(audio, i.rate, i.channels, 8), seconds, silent: audio.every((b) => b === 0x80) };
  throw new Error('ADPCM');
}

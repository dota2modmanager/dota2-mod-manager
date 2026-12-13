// Human-looking keyboard slips for Jean Claude's casual chat messages.
// One slip at most per message, only in plain Cyrillic words, never in links, code, mentions or numbers.
//   import { slip } from './typo.mjs'; slip(text, 0.04)
//   node .claude/discord/typo.mjs "текст" [rate]   -> preview

const ROWS = ['йцукенгшщзхъ', 'фывапролджэ', 'ячсмитьбю'];
const POS = new Map();
ROWS.forEach((row, r) => [...row].forEach((ch, c) => POS.set(ch, [r, c + r * 0.5])));
const NEAR = new Map();
for (const [a, [ra, ca]] of POS) {
  NEAR.set(a, [...POS].filter(([b, [rb, cb]]) => b !== a && Math.abs(ra - rb) <= 1 && Math.abs(ca - cb) <= 1).map(([b]) => b));
}

const pick = (arr, rnd) => arr[Math.floor(rnd() * arr.length)];

function mangle(word, rnd) {
  const i = 1 + Math.floor(rnd() * (word.length - 1)); // keep the first letter: people rarely miss it
  const ch = word[i].toLowerCase();
  const kind = rnd();
  if (kind < 0.55 && NEAR.has(ch)) return word.slice(0, i) + pick(NEAR.get(ch), rnd) + word.slice(i + 1); // fat finger
  if (kind < 0.75 && i < word.length - 1) return word.slice(0, i) + word[i + 1] + word[i] + word.slice(i + 2); // swapped
  if (kind < 0.9) return word.slice(0, i) + word.slice(i + 1); // dropped
  return word.slice(0, i) + word[i] + word.slice(i); // doubled
}

export function slip(text, rate = 0.04, rnd = Math.random) {
  if (rnd() >= rate) return text;
  const words = [];
  const re = /(?<![\w@<:/.#-])[а-яё]{4,}(?![\w>/.-])/gi;
  for (let m; (m = re.exec(text)); ) words.push(m);
  if (!words.length || /```|`/.test(text)) return text;
  const m = pick(words, rnd);
  return text.slice(0, m.index) + mangle(m[0], rnd) + text.slice(m.index + m[0].length);
}

if (import.meta.url === `file:///${process.argv[1].replace(/\\/g, '/')}`) {
  const [text = 'привет, щас посмотрю что там у тебя сломалось', rate = '1'] = process.argv.slice(2);
  for (let k = 0; k < 8; k++) console.log(slip(text, Number(rate)));
}

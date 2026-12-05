// node game.mjs <base video.txt> <out dir>: the game at that profile, then each setting flipped (MM_STEPS)
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { readProfile, steps, SPOTS } from './settings.mjs';
const [baseFile, out] = process.argv.slice(2);
const text = fs.readFileSync(baseFile, 'utf8');
const base = readProfile(text);
const usr = path.resolve(out, 'usr');
fs.mkdirSync(path.join(usr, 'cfg'), { recursive: true });
fs.writeFileSync(path.join(usr, 'cfg', 'video.txt'), text);
// the player's own key bindings: a fresh USRLOCAL has the defaults, with the console on backslash
const keys = process.env.MM_KEYS_VCFG || 'C:/Program Files (x86)/Steam/userdata/<steamid3>/570/local/cfg/user_keys_0_slot0.vcfg';
fs.copyFileSync(keys, path.join(usr, 'cfg', 'user_keys_0_slot0.vcfg'));
const list = steps(base).map((s) => ({
  name: s.name,
  cmds: Object.entries(s.set).map(([k, v]) => `${k} ${v}`),
  undo: Object.keys(s.set).map((k) => `${k} ${base[k] ?? 1}`),
  wait: 4000,
}));
fs.writeFileSync(path.join(out, 'steps.json'), JSON.stringify(list, null, 1));
const env = { ...process.env, USRLOCALDOTA: usr, MM_SPOTS: JSON.stringify(SPOTS), MM_STEPS: JSON.stringify(list),
  MM_PRE: 'sv_cheats 1;dota_all_vision 1;dota_daynightcycle_pause 1' };
delete env.MM_RD;
const r = spawnSync('npm', ['run', 'dota:bench', '--', '--map', 'full', '--camera', '1134', '--console-key', '\\','--out', path.resolve(out, 'shots')],
  { cwd: 'C:/Users/user/Desktop/dota2-mod-manager', env, stdio: 'inherit', shell: true });
process.exit(r.status ?? 1);

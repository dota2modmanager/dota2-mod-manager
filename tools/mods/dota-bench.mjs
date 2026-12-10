#!/usr/bin/env node
/**
 * The bench: a mod tried in the real game, by the machine, with pictures to read afterwards.
 *
 *   npm run dota:bench -- --vpk <mod_dir.vpk> [--hero terrorblade] [--out <folder>] [--camera 900]
 *                          [--skills "q,w,r@enemy,e@self"] [--console-key "\\"] [--short] [--wait-idle]
 *                          [--console "cmd;cmd"] (with --look: run once the map is up, output in console.log)
 *                          [--idle-seconds 12] [--spawn] [--death] [--map small|full]
 *   npm run dota:bench -- --vpk towers_dir.vpk --towers     the demo's two towers, for tower looks
 *   npm run dota:bench -- --vpk trees.vpk --trees --map full  only the forest of both sides, for tree looks
 *   npm run dota:bench -- --with-mods --look mid:-544,-400;base:-4100,-3700 --map full  the camera over the spots given
 *   npm run dota:bench -- --hero terrorblade                the game as it is, for comparison
 *   npm run dota:bench -- --vpk pick.vpk --schema items_game.txt --hero juggernaut
 *                          a build that changes the item table too (tools/mods/dota-bench/schema.mjs)
 *   npm run dota:bench -- --vpk sounds.vpk --sound mine.wav --hero juggernaut --skills q
 *                          whether the game plays that sound when the abilities are cast: what the
 *                          computer plays is recorded (record.ps1) and the sound looked for in it
 *                          (hear.mjs), into verdict.json as "sound"
 *   npm run dota:bench -- --lobby --vpk <pak.vpk> --hero <hero> [--enemy <hero>] [--skills "q,w,r@enemy"]
 *                          the mod in a match on Valve's servers, where some looks break that the
 *                          demo shows whole (an item sewn into the body lost the head only there): a
 *                          private lobby with the last lobby's settings (set the server, a password
 *                          and cheats once by hand; the first picture shows them), the hero picked
 *                          through the console, then the chat's cheats typed into the chat (chat.ps1): -lvlup 29,
 *                          Aghanim's Scepter and Shard by -item, -wtf, and -createhero for an enemy.
 *                          Pictures of the hero close and turned in the inspect, the attack on the
 *                          enemy and every ability; the console log tells which server it was.
 *   npm run dota:bench -- --loadout --vpk <mod_dir.vpk> --hero <hero> [--search <name>] [--tile <n>]
 *                          the hero on its pedestal in the main menu's Heroes page, as a player sees
 *                          a persona or a set: the demo map puts it among effects, a target dummy and
 *                          a second copy of the hero. The page is opened by typing --search (the
 *                          hero's name, its internal one by default) into the grid's search and
 *                          clicking the tile the grid lights (dota-bench/tile.ps1); a search that
 *                          lights several stops the run unless --tile names one ("axe" lights Axe
 *                          and Drow Ranger: --tile 1); then the model is
 *                          turned by dragging, a picture each quarter.
 *   npm run dota:bench -- --loadout --persona-tab --hero <hero>
 *                          the game's own persona on the same page, for a picture to hold a built one
 *                          against: the persona switch over the loadout (the second of its two tabs)
 *                          is pressed before the pictures and the first tab after them, with a
 *                          picture of the switch before and after (02-tabs, 05-tabs-back) to show it
 *                          went back. The switch is the player's choice and the game keeps it.
 *                          It shows only a persona the account owns; for one it does not, the
 *                          Arsenal draws the game's persona on a row of its own: --menu with
 *                          "type:<hero>" in --clicks.
 *   npm run dota:bench -- --direct --vpk <mod_dir.vpk> --hero <hero>
 *                          the demo started by dota2.exe itself rather than through Steam: Steam
 *                          drops the arguments of -applaunch (its log says ShowLaunchOption answered
 *                          "0", and the game opened on the dashboard with only the player's own
 *                          launch options, 2026-12-03). -insecure keeps the game off VAC servers,
 *                          which the demo does not need; a lobby and --fps do, so they refuse it.
 *   npm run dota:bench -- --fps [--vpk pak.vpk] [--against <verdict.json>]
 *                          how fast the real map runs, in a match of a private lobby: FPS at each
 *                          spot, and how busy the graphics card is at 60 FPS (dota-bench/fps.mjs).
 *                          The game keeps the last lobby's settings: set a password and cheats
 *                          once by hand. With no cheats the match does not start and the run stops.
 *
 * It runs only with no other mod in the game (dota-bench/mods.mjs; --with-mods overrides), so a
 * picture shows the one mod under test. It puts the mod into the language folder through the app's own installer (a free slot), starts
 * Dota straight into hero demo with the hero (`+dota_demo_hero`, no client screens), and plays a
 * scenario: level 30 with Aghanim's Scepter and Shard (a picture after each, then the ability
 * icons), the hero close in the in-world inspect turned by dragging, a target dummy placed away
 * from the hero, the hero turned on the spot to four sides, an enemy hero, the attack on the dummy
 * (from afar and in the inspect), every ability with the aimed ones on the enemy (--skills, the
 * hero's own list in tools/mods/dota-bench/scene.mjs), with no cooldowns (--short stops after the attack). Units are found by their health bars (tools/mods/dota-bench/bars.ps1).
 * Whether the hero swings through its attacks it says by itself, from the burst
 * (tools/mods/dota-bench/verdict.mjs), into verdict.json: a fidget at rest was once taken for the attack
 * by eye. Then it closes Dota, copies the console log and takes the mod out again. The window fills
 * a 1920x1080 screen, and the camera is brought closer than the game's 1134 (`+dota_camera_distance`).
 *
 * Buttons are clicked at their place in the window, and abilities are their keys sent as scan
 * codes (Dota reads keys that way; SendKeys did nothing). A few steps go through the console
 * (tools/mods/dota-bench/console.ps1): the chat's -wtf, by its console name dota_ability_debug_enable.
 * The console key and the inspect key are the player's own, read from dotakeys_personal.lst. Each
 * batch of commands starts with a mark, a command the game does not know: its "Unknown command"
 * in console.log (-condebug) says the console took them (what echo prints never reaches the log); without it Esc closes whatever opened and the bench goes on without the console. It
 * refuses to start when Dota is already running, or when somebody touched the mouse or keyboard
 * in the last two minutes (only with --wait-idle; by default it says so and goes on), and every
 * click, key and picture first checks that Dota's window is in front: once it clicked into a video
 * playing over the game.
 *
 * Windows only, and Steam has to be running. The network consoles (-netconport, -vconsole) do not
 * answer in the retail game, which is why it works through the window. Written 2026-10-10 for
 * issue #118, where three bugs of a built arcana were found only by playing it.
 */
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync, spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';
import { attackVerdict, readDiffs } from './dota-bench/verdict.mjs';
import { placeSchema } from './dota-bench/schema.mjs';
import { modsIn } from './dota-bench/mods.mjs';
import { litTiles, tilePoints, pickTile } from './dota-bench/tiles.mjs';
import { hear } from './dota-bench/hear.mjs';
import { SPOTS, readFps, readBusy, mean, fpsChange } from './dota-bench/fps.mjs';
import { readBars, bodyOf, spawned, follow, frame, readSkills, bindOf, unknownCommands, SCAN, SKILLS, DEFAULT_SKILLS } from './dota-bench/scene.mjs';

const HERE = path.dirname(fileURLToPath(import.meta.url));
/**
 * Steam is wherever its installer put it, and it says where in the registry: a fixed C: path
 * failed on a machine with Steam on E:, after the mod was already in the game folder.
 */
function findSteam() {
  if (process.env.STEAM && fs.existsSync(process.env.STEAM)) return process.env.STEAM;
  try {
    const out = execFileSync('reg', ['query', 'HKCU\\Software\\Valve\\Steam', '/v', 'SteamExe'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] });
    const m = /SteamExe\s+REG_SZ\s+(.+)/i.exec(out);
    if (m && fs.existsSync(m[1].trim())) return m[1].trim();
  } catch { /* no key: the default below */ }
  return 'C:/Program Files (x86)/Steam/steam.exe';
}
const STEAM = findSteam();
const W = 1920;
const H = 1080;
/** The demo panel, the ability bar and the hero on screen, measured in a 1600x900 window: they scale with the height. */
const AT900 = {
  level30: [170, 270], scepter: [117, 303], shard: [193, 303], dummy: [189, 213], enemy: [117, 213], mana: [18, 393], refresh: [126, 446], decline: [908, 563], towers: [15, 417], towerGood: [98, 819], towerBad: [168, 773], slot1: [977, 808], wardWalk: [50, 833],
  icons: [583, 771, 467, 96], hero: [500, 40, 600, 600], fight: [630, 200, 290, 310],
};
const AT = Object.fromEntries(Object.entries(AT900).map(([k, v]) => [k, v.map((n) => Math.round(n * H / 900))]));

/** The play menu and the lobby's button, in the 1920x1080 window; a note about the last match sits at `dismiss`. */
const LOBBY = { dismiss: [960, 597], play: [1696, 1034], create: [1617, 709] };

/** The Heroes tab of the menu's top bar, and where the hero page's model stands and how far a drag turns it a quarter. */
const MENU = { heroes: [470, 30], model: [960, 560], quarter: 150, tabs: [1400, 330, 360, 50], classic: [1480, 352], persona: [1650, 352] };

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const arg = (name, fallback = null) => { const i = process.argv.indexOf(name); return i === -1 ? fallback : process.argv[i + 1]; };

/** The key file of the Steam account that played last (its localconfig.vdf was written last), or ''. */
function playerKeys() {
  const root = path.join(path.dirname(STEAM), 'userdata');
  let best = null;
  try {
    for (const id of fs.readdirSync(root)) {
      const t = (() => { try { return fs.statSync(path.join(root, id, 'config', 'localconfig.vdf')).mtimeMs; } catch { return 0; } })();
      if (t && (!best || t > best.t)) best = { id, t };
    }
    return best ? fs.readFileSync(path.join(root, best.id, '570', 'remote', 'cfg', 'dotakeys_personal.lst'), 'utf8') : '';
  } catch { return ''; }
}

function appSettings() {
  try { return JSON.parse(fs.readFileSync(path.join(process.env.APPDATA || '', 'Dota 2 Mod Manager', 'settings.json'), 'utf8')); } catch { return {}; }
}

function dotaRunning() {
  try { return /dota2\.exe/i.test(execFileSync('tasklist', ['/FI', 'IMAGENAME eq dota2.exe'], { encoding: 'utf8' })); } catch { return false; }
}

/**
 * The game's console log, if it was written after `since`, else ''. One open file is asked both
 * when it changed and what it says, so the two cannot be of different files.
 */
function logSince(log, since) {
  let fd;
  try { fd = fs.openSync(log, 'r'); } catch { return ''; }
  try { return fs.fstatSync(fd).mtimeMs > since ? fs.readFileSync(fd, 'utf8') : ''; } finally { fs.closeSync(fd); }
}

/** The graphics card's busy figure now (dota-bench/fps.mjs), or null without an NVIDIA card. */
function cardBusy() {
  try {
    return readBusy(execFileSync('nvidia-smi', ['--query-gpu=utilization.gpu,clocks.gr', '--format=csv,noheader,nounits'], { encoding: 'utf8' }));
  } catch { return null; }
}

function ps(script, ...args) {
  try {
    return execFileSync('powershell', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', path.join(HERE, 'dota-bench', script), ...args.map(String)], { encoding: 'utf8' }).trim();
  } catch (e) {
    // the scripts say why they stopped on stdout ("dota is not in front"), which the error leaves out
    throw new Error(`bench: ${script} stopped: ${String(e.stdout ?? '').trim() || e.message}`);
  }
}

async function until(test, ms, what) {
  const end = Date.now() + ms;
  while (Date.now() < end) { if (await test()) return; await sleep(1500); }
  throw new Error(`bench: timed out waiting for ${what}`);
}

/** The mod into a free slot of the language folder, through the app's installer; its file. */
async function install(vpk, game, lang) {
  // the app's own installer (crates/mm-core/src/install/), through mm-cli (tools/dev/mm-cli.js)
  const { mm } = createRequire(import.meta.url)('../dev/mm-cli.js');
  return mm('bench-install', game, lang, vpk);
}

async function main() {
  const hero = arg('--hero', 'terrorblade');
  const camera = arg('--camera', '900');
  const cam = Number(camera);
  const vpk = arg('--vpk');
  const skills = readSkills(arg('--skills', SKILLS[hero] ?? DEFAULT_SKILLS));
  // the player's own keys: the in-world inspect and the console are bound by each player
  const keys = playerKeys();
  const inspectKey = arg('--inspect-key', (bindOf(keys, 'InspectHeroInWorld') ?? 'i').toLowerCase());
  const consoleKey = SCAN[arg('--console-key', bindOf(keys, 'Console') ?? '`')];
  // without --out, a folder of its own in the temp dir, named at random and made in one step
  const given = arg('--out');
  const out = given ? path.resolve(given) : fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-bench-'));
  fs.mkdirSync(out, { recursive: true });
  if (dotaRunning()) throw new Error('bench: Dota is running; close it first, the bench does not take over a game');
  // it fills the screen and clicks: once it clicked into a video somebody was watching. The owner
  // wants it run at once all the same (2026-12-10): a busy computer is only said, not waited on;
  // --wait-idle brings the refusal back
  const idle = Number(ps('idle.ps1'));
  if (idle < 120) {
    if (process.argv.includes('--wait-idle')) throw new Error(`bench: somebody used this computer ${idle} s ago; run it when the computer is free`);
    console.log(`bench: somebody used this computer ${idle} s ago; taking the screen anyway`);
  }
  const settings = appSettings();
  const game = settings.dotaGamePath;
  if (!game) throw new Error('bench: no game folder in the app settings');
  const log = path.join(game, 'dota', 'console.log');
  const direct = process.argv.includes('--direct');
  if (direct && (process.argv.includes('--lobby') || process.argv.includes('--fps'))) {
    throw new Error("bench: --direct starts the game -insecure, off Valve's servers; a lobby and --fps need them");
  }
  const exe = path.join(game, 'bin', 'win64', 'dota2.exe');
  if (direct && !fs.existsSync(exe)) throw new Error(`bench: no ${exe}`);
  /**
   * Dota in a window with `args`: through Steam, or with --direct by its own exe. The exe gets
   * what Steam's launch options would have given the bench (-console -condebug for the log it
   * reads), since the player's own options are not passed to it.
   */
  const launch = (args) => {
    const win = ['-windowed', '-noborder', '-w', String(W), '-h', String(H)];
    const [file, all, cwd] = direct
      ? [exe, ['-insecure', '-novid', '-console', '-condebug', ...win, ...args], path.dirname(exe)]
      : [STEAM, ['-applaunch', '570', ...win, ...args], undefined];
    spawn(file, all, { cwd, detached: true, stdio: 'ignore' }).unref();
  };
  // a failed spawn is an 'error' event the finally below never sees, so it left the mod installed
  if (!fs.existsSync(STEAM)) throw new Error(`bench: no Steam at ${STEAM}; set STEAM to steam.exe`);
  const lang = settings.langSuffix || 'russian';
  const others = modsIn(game, lang);
  if (others.length && !process.argv.includes('--with-mods')) {
    throw new Error(`bench: other mods are in the game (${others.join(', ')} in dota_${lang}); turn them off in the app first, or run with --with-mods`);
  }
  const placed = vpk ? await install(path.resolve(vpk), game, lang) : null;
  if (placed) console.log(`bench: mod in ${placed}`);
  const table = arg('--schema');
  let unplace = null;
  try {
    // safe mode off in the app: a patch an update unsigned is applied again, as the app's next start would
    const heal = settings.schemaPatch === true ? { backupDir: path.join(process.env.APPDATA || '', 'Dota 2 Mod Manager', 'backups', 'patch') } : null;
    unplace = table ? await placeSchema(path.resolve(table), game, heal) : null;
  } catch (e) {
    if (placed) fs.rmSync(placed, { force: true });
    throw e;
  }
  if (unplace) console.log('bench: item table in dota_mods');
  const shots = [];
  const notes = [];
  const note = (msg) => { notes.push(msg); console.log(`bench: ${msg}`); };
  const input = (...a) => ps('input.ps1', ...a);
  const click = ([x, y]) => input('click', x, y);
  // a picture of the window and the bars in it; with a point, a close-up around it as well
  const shot = (name, around = null) => {
    const full = path.join(out, `${name}.png`);
    ps('shot.ps1', '-Out', full);
    if (around) {
      const [x, y, w, h] = frame([around], { pad: 0, min: AT.hero.slice(2) });
      ps('crop.ps1', '-In', full, '-Out', path.join(out, `${name}_hero.png`), '-X', x, '-Y', y, '-W', w, '-H', h, '-Scale', 1.5);
    }
    shots.push(name);
    console.log(`bench: ${name}`);
    return readBars(ps('bars.ps1', '-In', full));
  };
  // a run of pictures of a region, kept as one sheet; the differences between them, for the verdict
  const burst = (name, [x, y, w, h], count, every, scale) => {
    const diffs = readDiffs(ps('burst.ps1', '-Out', out, '-Prefix', name, '-X', x, '-Y', y, '-W', w, '-H', h, '-Count', count, '-EveryMs', every));
    const parts = Array.from({ length: count }, (_, i) => path.join(out, `${name}-${String(i).padStart(2, '0')}.png`));
    ps('sheet.ps1', '-Out', path.join(out, `${name}.png`), '-Columns', count > 8 ? 8 : 4, '-Scale', scale, ...parts);
    for (const f of parts) fs.rmSync(f, { force: true });
    shots.push(name);
    console.log(`bench: ${name}, ${count} pictures ${every} ms apart`);
    return diffs;
  };
  // Commands through the console, each batch after a mark of its own, a made-up command: the game
  // logs "Unknown command: <mark>" (echo's output stays out of console.log), so the console took
  // them. When it is not there the console did not open, Enter may have opened the chat, so Esc
  // closes it and the bench does without commands from then on. A command of the batch the game
  // does not know (the developers' ones, dota_camera_yaw among them) makes the batch fail too.
  let consoleWorks = consoleKey ? null : false;
  const command = async (...cmds) => {
    if (consoleWorks === false) return false;
    const mark = `d2mm_bench_${Date.now()}`;
    const since = Date.now() - 1000;
    ps('console.ps1', '-Key', `0x${consoleKey.toString(16)}`, mark, ...cmds);
    const took = await until(() => logSince(log, since).includes(`Unknown command: ${mark}`), 4000, 'the console').then(() => true, () => false);
    if (!took) {
      input('key', 'esc');
      consoleWorks = false;
      note('the console did not take commands; the steps that need it are left out');
      return false;
    }
    consoleWorks = true;
    await sleep(1000);
    const unknown = unknownCommands(logSince(log, since), cmds);
    if (unknown.length) note(`the game does not know ${unknown.join(', ')}`);
    return !unknown.length;
  };
  const me = (bars, last) => follow(bars, last, 'green');
  const close = [W / 2 - 400, H / 2 - 330, 800, 660];
  const turn = [W / 2 + 200, H / 2, W / 2 - 250, H / 2].join(',');
  try {
    const started = Date.now();
    // --menu: the game's own screens instead of the demo, for what a mod changes there (a menu
    // background, a medal, a hero badge). A picture once the menu is up, then one after each
    // click of --clicks "x,y;x,y" (points in the 1920x1080 window), three seconds apart; "wait:N"
    // in the list is a picture N seconds on, with no click, and "type:text" types into the field
    // the last click focused (the Arsenal's hero search).
    if (process.argv.includes('--menu')) {
      launch([]);
      await until(() => /CResponseSystem/.test(logSince(log, started)), 240000, 'the game to load').catch(() => note('no word of the menu in console.log; taking the pictures anyway'));
      await sleep(Number(arg('--menu-wait', '25')) * 1000);
      shot('01-menu');
      for (const [k, at] of (arg('--clicks') || '').split(';').filter(Boolean).entries()) {
        // "wait:20" is no click, only a picture twenty seconds later (a match loading)
        if (at.startsWith('wait:')) { await sleep(Number(at.slice(5)) * 1000); shot(`02-click-${k + 1}`); continue; }
        if (at.startsWith('type:')) { input('text', at.slice(5)); await sleep(2000); shot(`02-click-${k + 1}`); continue; }
        // Panorama takes a click only on a panel the pointer is already over
        const p = at.split(',').map(Number);
        input('hover', p[0] - 6, p[1]);
        await sleep(400);
        input('hover', ...p);
        await sleep(400);
        click(p);
        await sleep(3000);
        shot(`02-click-${k + 1}`);
      }
      fs.writeFileSync(path.join(out, 'verdict.json'), JSON.stringify({ vpk: vpk ?? null, menu: true, notes }, null, 2));
      return;
    }
    // --loadout: the hero on its pedestal in the menu's Heroes page, with nothing else in the scene
    if (process.argv.includes('--loadout')) {
      // Panorama takes a click only on a panel the pointer is already over
      const press = (p) => { input('hover', p[0] - 6, p[1]); input('hover', ...p); click(p); };
      launch([]);
      await until(() => /DOTA_GAME_UI_STATE_DASHBOARD/.test(logSince(log, started)), 240000, 'the main menu');
      await sleep(Number(arg('--menu-wait', '15')) * 1000);
      shot('01-menu');
      press(MENU.heroes);
      await sleep(2500);
      const search = arg('--search', hero.replace(/_/g, ' '));
      input('text', search);
      await sleep(1200);
      const grid = path.join(out, '02-grid.png');
      ps('shot.ps1', '-Out', grid);
      shots.push('02-grid');
      press(pickTile(litTiles(tilePoints(ps('tile.ps1', '-In', grid))), search, Number(arg('--tile', '0'))));
      await sleep(6000);
      // The switch is saved on the player's account: the first tab, where every player stands
      // unless they chose the persona, goes back after the pictures, and both states are kept.
      const tabs = process.argv.includes('--persona-tab');
      const tabShot = (name) => {
        const [x, y, w, h] = MENU.tabs;
        const full = path.join(out, `${name}-full.png`);
        ps('shot.ps1', '-Out', full);
        ps('crop.ps1', '-In', full, '-Out', path.join(out, `${name}.png`), '-X', x, '-Y', y, '-W', w, '-H', h, '-Scale', 1);
        fs.rmSync(full, { force: true });
        shots.push(name);
      };
      if (tabs) {
        tabShot('02-tabs');
        press(MENU.persona);
        await sleep(6000);
      }
      // the cursor stays where the tile was, and on the hero page that can be an ability, whose
      // tooltip covered half of Dragon Knight: it waits on the model, where the turns start anyway
      input('hover', ...MENU.model);
      await sleep(800);
      shot('03-loadout');
      for (let k = 1; k <= 3; k++) {
        input('drag', [MENU.model[0], MENU.model[1], MENU.model[0] + MENU.quarter, MENU.model[1]].join(','));
        await sleep(1500);
        shot(`04-turn-${k}`);
      }
      if (tabs) {
        press(MENU.classic);
        await sleep(3000);
        tabShot('05-tabs-back');
      }
      fs.writeFileSync(path.join(out, 'verdict.json'), JSON.stringify({ vpk: vpk ?? null, hero, loadout: true, notes }, null, 2));
      return;
    }
    // --lobby: the hero in a match on Valve's servers, where the demo's local server hides what breaks
    if (process.argv.includes('--lobby')) {
      const press = async (at, wait) => {
        input('hover', at[0] - 6, at[1]);
        await sleep(300);
        input('hover', ...at);
        await sleep(300);
        click(at);
        await sleep(wait);
      };
      spawn(STEAM, ['-applaunch', '570', '-windowed', '-noborder', '-w', String(W), '-h', String(H), '-condebug', '-console', '+dota_camera_distance', camera], { detached: true, stdio: 'ignore' }).unref();
      await until(() => /CResponseSystem/.test(logSince(log, started)), 240000, 'the game to load');
      await sleep(30000);
      // A second try when the picks do not come: the match of the run before can still be alive on
      // Valve's side, and the first lobby then ends in "the server could not find the game".
      let inLobby = Date.now();
      for (let attempt = 1; ; attempt++) {
        await press(LOBBY.dismiss, 2500);
        await press(LOBBY.play, 2500);
        await press(LOBBY.create, 4000);
        // the lobby's settings in the picture: the server, the cheats and the password it kept
        shot(attempt === 1 ? '01-lobby' : `01-lobby-${attempt}`);
        inLobby = Date.now();
        await press(LOBBY.play, 3000);
        const picked = await until(() => /HERO_SELECTION/.test(logSince(log, inLobby).slice(-200000)), 90000, 'the picks')
          .then(() => true, (err) => { if (attempt >= 2) throw err; return false; });
        if (picked) break;
        note('no picks: the last match was still up; once more');
        shot(`01-no-picks-${attempt}`);
        await sleep(5000);
      }
      // the last host the client went to: the menu's own idle host comes first in the log
      const hosts = [...logSince(log, inLobby).matchAll(/Host activate: (.+)/g)].map((m) => m[1].trim());
      const server = hosts.filter((h) => !/^Idle/.test(h)).pop() ?? hosts.pop() ?? '';
      note(`server: ${server || 'not in the log'}`);
      if (/loopback|local/i.test(server)) note('the lobby runs on this computer, not on Valve\'s servers: set a server in the lobby settings');
      await sleep(4000);
      await command(`dota_select_hero npc_dota_hero_${hero}`);
      await sleep(3000);
      await command('dota_dev forcegamestart');
      await until(() => /STATE_PRE_GAME/.test(logSince(log, inLobby).slice(-200000)), 180000, 'the match, which takes a lobby with cheats on');
      await sleep(8000);
      // the chat's cheats, typed into the chat: the console's `say` reached the server as text only
      const chat = (...lines) => ps('chat.ps1', ...lines);
      chat('-lvlup 29', '-item item_ultimate_scepter', '-item item_aghanims_shard', '-wtf');
      await sleep(2000);
      // the camera held on the hero: a double F1 centred nothing with the player's own keys, and
      // every step below is a point on the screen around the hero
      await command('dota_camera_lock 1');
      // -lvlup gives the levels but leaves the points unspent ("ability not learned"): the "+"
      // over each ability is clicked, along the row in steps narrower than one, a few times over
      for (let round = 0; round < 5; round++) {
        for (let x = 690; x <= 1110; x += 29) {
          click([x, 918]);
          await sleep(60);
        }
      }
      await sleep(1000);
      // F1 twice: the hero selected and the camera on it
      input('key', 'f1');
      await sleep(150);
      input('key', 'f1');
      await sleep(1500);
      const centre = { x: W / 2, y: H / 2 - 40 };
      let bars = shot('02-hero', [centre.x, centre.y + 80]);
      let heroBar = me(bars, centre);
      if (!heroBar) throw new Error('bench: the hero\'s health bar is not on screen');
      // a walk out of the fountain onto the open grass below it, filmed on the way: what goes wrong
      // only in motion. The hero comes up by the shop's wall, where a step right ran into the
      // cliff and the inspect's camera into the shop; Esc first closes a shop that may be open
      input('key', 'esc');
      await sleep(500);
      const away = [heroBar.x - Math.round(260 * 700 / cam), heroBar.y + Math.round(260 * 700 / cam)];
      input('rclick', ...away);
      burst('04-walk', [W / 2 - 500, H / 2 - 300, 1000, 700], 10, 250, 0.5);
      input('key', 'f1');
      await sleep(150);
      input('key', 'f1');
      await sleep(1500);
      bars = shot('04-after-walk');
      heroBar = me(bars, centre) ?? heroBar;
      // a step by the fountain can land on the shopkeeper: the shop it opens would cover the inspect
      input('key', 'esc');
      await sleep(500);
      // the hero close, from in front and round it: the in-world inspect, turned by dragging. F1
      // selected it: a click on the body by the fountain hit the shopkeeper and opened the shop
      input('key', inspectKey);
      await sleep(2000);
      shot('03-inspect-0');
      burst('03-inspect-idle', close, 8, 250, 0.5);
      for (const k of [1, 2, 3]) {
        input('drag', turn, 'left');
        await sleep(900);
        shot(`03-inspect-${k}`);
      }
      input('key', inspectKey);
      await sleep(2000);
      // out of the base first: an enemy made by the fountain was killed by it at once. A right
      // click on the minimap moved nothing, so steps on the ground along the stone path up and
      // right of the fountain, the camera on the hero again before each
      input('key', 'esc');
      await sleep(300);
      for (let step = 0; step < Number(arg('--walk-steps', '9')); step++) {
        input('key', 'f1');
        await sleep(150);
        input('key', 'f1');
        await sleep(600);
        input('rclick', W / 2 + Math.round(330 * 700 / cam), H / 2 - Math.round(300 * 700 / cam));
        await sleep(2800);
      }
      input('key', 'f1');
      await sleep(150);
      input('key', 'f1');
      await sleep(1500);
      bars = shot('05-out');
      heroBar = me(bars, centre) ?? heroBar;
      // an enemy hero, made where ours stands, for the attack and the aimed abilities
      const enemyName = arg('--enemy', 'axe');
      // it comes up where the pointer is: once by the fountain, which killed it
      input('hover', heroBar.x + Math.round(260 * 700 / cam), heroBar.y + Math.round(120 * 700 / cam));
      await sleep(300);
      chat(`-createhero ${enemyName} enemy`);
      await sleep(3000);
      const withEnemy = shot('05-enemy');
      let enemy = spawned(bars, withEnemy) ?? withEnemy.find((b) => b.kind === 'red') ?? null;
      if (!enemy) note('the enemy hero\'s bar did not show up; the attack and aimed abilities are left out');
      if (enemy) {
        input('rclick', ...bodyOf(enemy, cam));
        await sleep(2000);
        bars = shot('06-attack', bodyOf(heroBar, cam));
        heroBar = me(bars, heroBar) ?? heroBar;
        const [hx, hy] = bodyOf(heroBar, cam);
        const diffs = burst('06-swing', frame([[hx, hy - 40]], { pad: 0, min: AT.fight.slice(2) }), 16, 80, 0.6);
        const verdict = attackVerdict(diffs);
        fs.writeFileSync(path.join(out, 'verdict.json'), JSON.stringify({ vpk: vpk ?? null, hero, server, ...verdict, diffs, notes }, null, 2));
        // the hero stops: a stop key the player may have rebound, so a step beside it instead
        input('rclick', heroBar.x - Math.round(120 * 700 / cam), heroBar.y + Math.round(160 * 700 / cam));
        await sleep(1500);
        for (const { key, enemy: aimed } of skills) {
          const look = path.join(out, `07-before-${key}.png`);
          ps('shot.ps1', '-Out', look);
          bars = readBars(ps('bars.ps1', '-In', look));
          fs.rmSync(look, { force: true });
          heroBar = me(bars, heroBar) ?? heroBar;
          const target = aimed ? follow(bars, enemy, 'red') : null;
          if (target) enemy = target;
          if (target) input('hover', ...bodyOf(target, cam));
          await sleep(200);
          input('key', key);
          await sleep(150);
          if (target) click(bodyOf(target, cam));
          const points = [bodyOf(heroBar, cam), ...(target ? [bodyOf(target, cam)] : [])];
          burst(`07-skill-${key}`, frame(points, { pad: 260, min: [900, 640] }), 12, 220, 0.45);
          click(bodyOf(heroBar, cam));
          await sleep(1500);
        }
      } else {
        fs.writeFileSync(path.join(out, 'verdict.json'), JSON.stringify({ vpk: vpk ?? null, hero, server, notes }, null, 2));
      }
      shot('08-end');
      // out of the match before Dota closes: one left running met the next run's lobby
      await command('disconnect');
      await sleep(5000);
      return;
    }
    // --fps: a match of a private lobby rather than the demo, whose small map is not the one played
    if (process.argv.includes('--fps')) {
      const press = async (at, wait) => {
        input('hover', at[0] - 6, at[1]);
        await sleep(300);
        input('hover', ...at);
        await sleep(300);
        click(at);
        await sleep(wait);
      };
      spawn(STEAM, ['-applaunch', '570', '-windowed', '-noborder', '-w', String(W), '-h', String(H), '-condebug'], { detached: true, stdio: 'ignore' }).unref();
      await until(() => /CResponseSystem/.test(logSince(log, started)), 240000, 'the game to load');
      await sleep(30000);
      await press(LOBBY.dismiss, 2500);
      await press(LOBBY.play, 2500);
      await press(LOBBY.create, 4000);
      shot('01-lobby');
      const inLobby = Date.now();
      await press(LOBBY.play, 3000);
      await until(() => /HERO_SELECTION/.test(logSince(log, inLobby).slice(-200000)), 120000, 'the picks');
      await sleep(4000);
      await command(`dota_select_hero npc_dota_hero_${hero}`);
      await sleep(3000);
      await command('dota_dev forcegamestart', 'fps_max 999', 'cl_showfps 2');
      await until(() => /STATE_PRE_GAME/.test(logSince(log, inLobby).slice(-200000)), 120000, 'the match, which takes a lobby with cheats on');
      await sleep(6000);
      await command('dota_pause', 'dota_all_vision 1');
      await sleep(3000);
      const measure = async (cap) => {
        await command(`fps_max ${cap}`);
        const run = {};
        for (const [spot, [x, y]] of Object.entries(SPOTS)) {
          await command(`dota_camera_set_lookatpos ${x} ${y}`);
          await sleep(3000);
          const from = fs.readFileSync(log).length;
          await command('cl_resetfps');
          await sleep(3000);
          const busy = [];
          for (let k = 0; k < 8; k++) { busy.push(cardBusy()); await sleep(450); }
          await sleep(3000);
          shot(`${cap}-${spot}`);
          await command('cl_printfps');
          run[spot] = { fps: readFps(fs.readFileSync(log).subarray(from).toString('latin1')), busy: mean(busy) };
          console.log(`bench: ${cap} ${spot}: ${run[spot].fps} FPS, card busy ${run[spot].busy}`);
        }
        return run;
      };
      const free = await measure(999);
      const held = await measure(60);
      const result = { vpk: vpk ?? null, free, held, notes };
      const against = arg('--against');
      if (against) {
        const was = JSON.parse(fs.readFileSync(against, 'utf8'));
        result.against = { free: fpsChange(free, was.free), held: fpsChange(held, was.held) };
        console.table(result.against.free);
      }
      fs.writeFileSync(path.join(out, 'verdict.json'), JSON.stringify(result, null, 2));
      return;
    }
    // --map small: the demo's own small map instead of the whole one, where an effect is not lost
    // against the lanes. The convar is the demo menu's map choice (context_menu_demo_mode: 0 the demo
    // map, 1 the full map), kept between launches: without --map the demo opens on what the player
    // last picked. A map's name is no value for it ("Error parsing string ... as int").
    const demoMap = { small: '0', full: '1' }[arg('--map')] ?? arg('--map');
    launch([...(demoMap ? ['+dota_hero_demo_map', demoMap] : []), '+dota_demo_hero', `npc_dota_hero_${hero}`, '+dota_camera_distance', camera]);
    await until(() => /OnAddNewHeroEntry/.test(logSince(log, started)), 240000, 'the demo to start');
    await sleep(4000);
    // --trees: only the forest, for tree looks: the camera over each wooded spot of the full map
    // (use --map full), all vision on so the fog does not grey the trees out, and nothing else
    // --look name:x,y;name:x,y does the same over the spots given, for any map look
    const looks = arg('--look');
    if (process.argv.includes('--trees') || looks) {
      await command('dota_all_vision 1', 'dota_camera_lock 0');
      await sleep(1500);
      // --console "cmd;cmd": the player's console commands once the map is up (lookups such as
      // ent_list); their output lands in console.log, which the bench copies next to the pictures
      const extra = (arg('--console') || '').split(';').map((c) => c.trim()).filter(Boolean);
      if (extra.length) {
        for (const c of extra) await command(c);
        await sleep(1500);
      }
      const spots = looks
        ? Object.fromEntries(looks.split(';').map((s) => { const [n, xy] = s.split(':'); return [n, xy.split(',').map(Number)]; }))
        : { rad_jungle: SPOTS.rad_jungle, rad_forest: SPOTS.rad_forest, dire_jungle: SPOTS.dire_jungle, dire_forest: [4200, 1200] };
      for (const [spot, [x, y]] of Object.entries(spots)) {
        await command(`dota_camera_set_lookatpos ${x} ${y}`);
        await sleep(2500);
        shot(`10-${looks ? 'look' : 'trees'}-${spot}`);
      }
      fs.writeFileSync(path.join(out, 'verdict.json'), JSON.stringify({ vpk: vpk ?? null, trees: Object.keys(spots), notes }, null, 2));
      return;
    }
    const centre = { x: AT.hero[0] + AT.hero[2] / 2, y: AT.hero[1] + AT.hero[3] / 3 };
    let bars = shot('01-idle', [centre.x, centre.y + 80]);
    let heroBar = me(bars, centre);
    // a party invite from another player can cover the screen: declined, as the player allowed
    for (let tries = 0; !heroBar && tries < 3; tries++) {
      note('no health bar: declining a party invite, in case that is what covers it');
      click(AT.decline);
      await sleep(1500);
      bars = shot('01-idle', [centre.x, centre.y + 80]);
      heroBar = me(bars, centre);
    }
    if (!heroBar) throw new Error('bench: the hero\'s health bar is not on screen');
    // --wards: an Observer and a Sentry from the demo's cheats (they stack into the ward dispenser
    // in the first slot, Observer on top). The fountain is a no-ward zone, so the hero walks out
    // first (a right click on the minimap, then a left one there for the camera); each ward then
    // goes down by a click on the slot and one on the ground beside the hero, and a last picture,
    // the camera pulled back, shows both rings
    if (process.argv.includes('--wards')) {
      await command('dota_create_item item_ward_observer', 'dota_create_item item_ward_sentry');
      await sleep(1500);
      const spot = AT.wardWalk;
      input('rclick', ...spot);
      await sleep(Number(arg('--ward-walk', '14')) * 1000);
      click(spot);
      await sleep(1500);
      heroBar = me(shot('10-ward-0'), centre) ?? heroBar;
      const side = Math.round(300 * 700 / cam);
      for (const [k, dx] of [-side, side].entries()) {
        click(AT.slot1);
        await sleep(500);
        click([heroBar.x + dx, heroBar.y + Math.round(120 * 700 / cam)]);
        await sleep(2500);
        shot(`10-ward-${k + 1}`);
      }
      await command(`dota_camera_distance ${arg('--ward-camera', '1600')}`);
      await sleep(2000);
      shot('11-wards');
      fs.writeFileSync(path.join(out, 'verdict.json'), JSON.stringify({ vpk: vpk ?? null, wards: true, notes }, null, 2));
      return;
    }
    // --towers: hero demo's "Towers" box puts up a Radiant and a Dire tower, and keeps its state
    // from the last demo, so the box is read by its colour (light when ticked) before a click. A
    // click on the minimap takes the camera to each tower. Towers named with --units are killed
    // after their picture and filmed as they fall (the demo's own towers did not die by name).
    if (process.argv.includes('--towers')) {
      const box = path.join(out, 'box.png');
      ps('shot.ps1', '-Out', box);
      const [r, g, b] = ps('pixel.ps1', '-In', box, '-X', AT.towers[0] + 4, '-Y', AT.towers[1]).trim().split(/\s+/).map(Number);
      fs.rmSync(box, { force: true });
      if (r + g + b < 300) {
        click(AT.towers);
        await sleep(3000);
      }
      // the fog of war greys out the other side's base: all vision shows both as they are lit
      await command('dota_all_vision 1');
      await sleep(1000);
      const names = (arg('--units') || '').split(',').filter(Boolean);
      const looks = (arg('--look') || [AT.towerGood, AT.towerBad].map((p) => p.join(',')).join(';')).split(';').filter(Boolean);
      for (const [k, at] of looks.entries()) {
        click(at.split(',').map(Number));
        await sleep(1500);
        shot(`10-tower-${k + 1}`);
        if (!names[k]) continue;
        await command(`dota_kill_unit_by_name ${names[k]}`);
        burst(`10-tower-${k + 1}-falls`, [W / 2 - 600, H / 2 - 450, 1200, 900], 16, 300, 0.4);
      }
      fs.writeFileSync(path.join(out, 'verdict.json'), JSON.stringify({ vpk: vpk ?? null, towers: looks.length, notes }, null, 2));
      return;
    }
    // --idle-seconds: the hero left standing, close, for an idle that does something every few seconds
    const idleFor = Number(arg('--idle-seconds', '0'));
    if (idleFor > 0) {
      // a step first, so its idle starts over; then the inspect, which looks at the face, not the
      // top of the head the game's camera sees
      const step = Math.round(70 * 700 / cam);
      const [bx, by] = [heroBar.x, heroBar.y + Math.round(110 * 700 / cam) + step];
      input('rclick', bx, by);
      await sleep(1200);
      click(bodyOf({ x: heroBar.x, y: heroBar.y + step }, cam));
      await sleep(300);
      input('key', inspectKey);
      await sleep(1500);
      burst('01-idle-long', close, Math.round(idleFor * 4), 250, 0.5);
      input('key', inspectKey);
      await sleep(2000);
      bars = shot('01-idle-after');
      heroBar = me(bars, heroBar) ?? heroBar;
    }
    // --death: the hero killed with time running at a quarter, so the death animation, under a second
    // or two and greyed by the game, is filmed frame by frame; the demo then brings it back
    if (process.argv.includes('--death')) {
      await command('host_timescale 0.25');
      await command(`dota_kill_unit_by_name npc_dota_hero_${hero}`);
      const r = Math.round(240 * 700 / cam);
      burst('01-death', [heroBar.x - r, heroBar.y - Math.round(r * 0.8), 2 * r, Math.round(r * 2)], 24, 300, 0.5);
      await command('host_timescale 1');
      await sleep(6000);
      bars = shot('01-death-after');
      heroBar = me(bars, heroBar) ?? heroBar;
    }
    // --spawn: the hero killed; the demo brings it back where it stood some four seconds later, and
    // six seconds of pictures from the kill hold its death and its spawn animation
    if (process.argv.includes('--spawn')) {
      await command(`dota_kill_unit_by_name npc_dota_hero_${hero}`);
      const r = Math.round(240 * 700 / cam);
      burst('01-spawn', [heroBar.x - r, heroBar.y - Math.round(r * 0.6), 2 * r, Math.round(r * 2.2)], 40, 150, 0.5);
      bars = shot('01-spawn-after');
      heroBar = me(bars, heroBar) ?? heroBar;
    }
    // the hero at its height, with Aghanim's Scepter and Shard and mana that does not run out:
    // every ability can be cast, the ones those two add included, and the bar shows all the icons
    // A picture after each: what one of them switches on is seen on its own (the Scepter can).
    for (const [name, at] of [['level30', AT.level30], ['scepter', AT.scepter], ['shard', AT.shard]]) {
      click(at);
      await sleep(1800);
      shot(`02-${name}`, bodyOf(heroBar, cam));
    }
    click(AT.mana);
    await sleep(1500);
    // the chat's -wtf by its console name: no cooldowns and no mana, so no refresh before each ability
    const wtf = await command('dota_ability_debug_enable');
    const full = path.join(out, '02-abilities.png');
    ps('shot.ps1', '-Out', full);
    const [ix, iy, iw, ih] = AT.icons;
    ps('crop.ps1', '-In', full, '-Out', path.join(out, '02-icons.png'), '-X', ix, '-Y', iy, '-W', iw, '-H', ih, '-Scale', 2);
    fs.rmSync(full, { force: true });
    shots.push('02-icons');
    // the hero close, from in front and round it: the in-world inspect, turned by dragging
    click(bodyOf(heroBar, cam));
    await sleep(500);
    input('key', inspectKey);
    await sleep(2000);
    shot('03-inspect-0');
    burst('03-inspect-idle', close, 8, 250, 0.5);
    for (const k of [1, 2, 3]) {
      input('drag', turn, 'left');
      await sleep(900);
      shot(`03-inspect-${k}`);
    }
    input('key', inspectKey);
    await sleep(2000);
    bars = shot('04-back');
    heroBar = me(bars, heroBar) ?? heroBar;
    // the dummy comes in front of the hero, then the hero walks away from it: an attack from
    // right next to it looked crooked, and a ranged hero attacks from where it stands
    const before = bars;
    click(AT.dummy);
    await sleep(2000);
    bars = shot('04-dummy');
    let dummy = spawned(before, bars);
    if (!dummy) throw new Error('bench: the dummy\'s bar did not show up');
    const away = [heroBar.x - Math.round(320 * 700 / cam), heroBar.y + Math.round(150 * 700 / cam)];
    input('rclick', ...away);
    await sleep(3000);
    // the hero turned on the spot, to see it from every side in the game's own camera
    let i = 0;
    for (const [dx, dy] of [[0, 1], [1, 0], [0, -1], [-1, 0]]) {
      const to = [away[0] + dx * 70, away[1] + dy * 70];
      input('rclick', ...to);
      await sleep(1300);
      shot(`05-turn-${++i}`, [to[0], to[1] - Math.round(90 * 700 / cam)]);
    }
    // a long walk across the screen and back, filmed on the way: a pose layer that goes wrong only in
    // motion (the head turned round while it ran) does not show in a hero that has stopped, and side
    // on the face shows which way it looks
    const far = Math.round(520 * 700 / cam);
    const lane = [away[0] - Math.round(120 * 700 / cam), away[1] - Math.round(300 * 700 / cam), far + Math.round(240 * 700 / cam), Math.round(360 * 700 / cam)];
    input('rclick', away[0] + far, away[1]);
    burst('05-walk-right', lane, 10, 200, 0.5);
    input('rclick', ...away);
    burst('05-walk-left', lane, 10, 200, 0.5);
    await sleep(500);
    // the enemy hero, for the abilities aimed at a hero; it comes in front of where ours now stands
    bars = shot('05-before-enemy');
    click(AT.enemy);
    await sleep(2500);
    let withEnemy = shot('05-enemy');
    let enemy = spawned(bars, withEnemy);
    if (!enemy) note('the enemy hero\'s bar did not show up; aimed abilities go to the dummy');
    // it comes up inside our hero: ours steps back from both, or the two models are one blot
    input('rclick', away[0] + Math.round(60 * 700 / cam), away[1] + Math.round(200 * 700 / cam));
    await sleep(2500);
    withEnemy = shot('05-apart');
    enemy = enemy && follow(withEnemy, enemy, 'red', [dummy]);
    dummy = follow(withEnemy, dummy, 'red', enemy ? [enemy] : []) ?? dummy;
    heroBar = me(withEnemy, heroBar) ?? heroBar;
    // the attack, on the dummy
    input('rclick', ...bodyOf(dummy, cam));
    await sleep(2500);
    bars = shot('06-attack', bodyOf(heroBar, cam));
    heroBar = me(bars, heroBar) ?? heroBar;
    // the swing itself: one picture a second would catch it at the same point every time
    const [hx, hy] = bodyOf(heroBar, cam);
    const diffs = burst('06-swing', frame([[hx, hy - 40]], { pad: 0, min: AT.fight.slice(2) }), 16, 80, 0.6);
    const verdict = attackVerdict(diffs);
    fs.writeFileSync(path.join(out, 'verdict.json'), JSON.stringify({ vpk: vpk ?? null, hero, ...verdict, diffs, notes }, null, 2));
    console.log(`bench: the attack ${verdict.swings ? 'swings' : verdict.swings === false ? 'DOES NOT SWING' : 'could not be judged'} (median change ${verdict.median})`);
    // the same attack close, in the inspect, from the front and turned once
    input('key', inspectKey);
    await sleep(1800);
    burst('06-attack-close', close, 12, 120, 0.5);
    input('drag', turn, 'left');
    await sleep(700);
    burst('06-attack-close-side', close, 12, 120, 0.5);
    input('key', inspectKey);
    await sleep(2000);
    const sound = arg('--sound');
    if (sound && process.argv.includes('--short')) note('--sound is heard while the abilities are cast, which --short leaves out');
    if (!process.argv.includes('--short')) {
      // what the game plays while the abilities go, for --sound to be looked for in
      const heard = path.join(out, 'heard.wav');
      const stop = path.join(out, 'heard.stop');
      fs.rmSync(stop, { force: true });
      const recorder = sound ? spawn('powershell', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', path.join(HERE, 'dota-bench', 'record.ps1'), '-Out', heard, '-Seconds', '600', '-Stop', stop], { stdio: 'ignore' }) : null;
      const recorded = recorder ? new Promise((r) => recorder.on('exit', r)) : null;
      // every ability, cooldowns refreshed before each, the ones aimed at a hero on the enemy
      for (const { key, casts } of skills) {
        const look = path.join(out, `07-before-${key}.png`);
        ps('shot.ps1', '-Out', look);
        bars = readBars(ps('bars.ps1', '-In', look));
        fs.rmSync(look, { force: true });
        heroBar = me(bars, heroBar) ?? heroBar;
        if (!wtf) {
          click(AT.refresh);
          await sleep(600);
        }
        let target = null;
        for (const [n, c] of casts.entries()) {
          target = c.enemy ? (enemy && follow(bars, enemy, 'red', [dummy])) || follow(bars, dummy, 'red') : c.self ? heroBar : null;
          if (c.enemy && enemy && target) enemy = target;
          if (target) input('hover', ...bodyOf(target, cam));
          await sleep(200);
          input('key', c.key);
          await sleep(150);
          if (target) click(bodyOf(target, cam));
          else if (c.enemy) note(`${c.key}: no enemy on screen to aim at`);
          // the next one of a "+" step waits for this cast to land, not for pictures
          if (n < casts.length - 1) await sleep(700);
        }
        const points = [bodyOf(heroBar, cam), ...(target ? [bodyOf(target, cam)] : [])];
        burst(`07-skill-${key}`, frame(points, { pad: 260, min: [900, 640] }), 12, 220, 0.45);
        shot(`07-skill-${key}-after`, bodyOf(heroBar, cam));
        // back to our hero: a click on an enemy with no ability waiting selected that enemy
        click(bodyOf(heroBar, cam));
        await sleep(1500);
      }
      if (recorder) {
        fs.writeFileSync(stop, '');
        await recorded;
        const file = path.join(out, 'verdict.json');
        const result = fs.existsSync(heard) ? hear(path.resolve(sound), heard) : { heard: false, score: 0, at: 0, error: 'nothing was recorded' };
        fs.writeFileSync(file, JSON.stringify({ ...JSON.parse(fs.readFileSync(file, 'utf8')), sound: result }, null, 2));
        console.log(`bench: the sound ${result.heard ? 'was heard' : 'WAS NOT HEARD'} (match ${result.score} at ${result.at} s of the casts)`);
      }
    }
    shot('08-end');
  } finally {
    try { execFileSync('taskkill', ['/IM', 'dota2.exe'], { stdio: 'ignore' }); } catch { /* not running */ }
    await until(() => !dotaRunning(), 60000, 'Dota to close').catch(() => {});
    try { fs.copyFileSync(log, path.join(out, 'console.log')); } catch { /* the game wrote none */ }
    if (placed) { fs.rmSync(placed, { force: true }); console.log('bench: mod taken out'); }
    if (unplace) { unplace(); console.log('bench: item table taken out'); }
  }
  console.log(`bench: ${shots.length} pictures in ${out}`);
}

main().catch((e) => { console.error(e.message); process.exitCode = 1; });

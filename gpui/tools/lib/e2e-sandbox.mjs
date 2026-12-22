// The place the end-to-end run plays in (gpui/tools/e2e.mjs): the least of a Steam library with
// Dota in it, a Steam account, the app's settings with every first-run question answered, and a
// catalog of one hero mod whose archive is already downloaded. All of it is made here, from no real
// game and no network, so a run is the same on every machine.
//
// The layout is a real library's, because the app derives things from it: the game's path ends in
// steamapps/common/dota 2 beta/game, and the Steam root three folders up has the account.
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { crc32 } from 'node:zlib';
import { fileURLToPath } from 'node:url';

export const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..', '..');
const FIXTURES = path.join(ROOT, 'test', 'fixtures', 'e2e');

export const MOD = { categoryId: 'heroes', hero: 'Brewmaster', name: 'Brewmaster E2E Fixture', file: 'Brewmaster E2E Fixture.zip', preview: 'Brewmaster E2E Fixture.webp' };

/** Where everything of a sandbox lies. */
export function placesIn(sandbox) {
  const game = path.join(sandbox, 'steamapps', 'common', 'dota 2 beta', 'game');
  return { sandbox, game, dota: path.join(game, 'dota'), lang: path.join(game, 'dota_russian'), userData: path.join(sandbox, 'userdata') };
}

// ---------- archives ----------

/** A single-file VPK v2 with these files in it: { 'folder/name.ext': bytes }. */
export function vpk(files) {
  const z = Buffer.from([0]);
  const word = (s) => Buffer.concat([Buffer.from(s, 'utf8'), z]);
  const tree = [];
  const data = [];
  let offset = 0;
  // one file to a branch: longer than a grouped tree, and read the same
  for (const [file, bytes] of Object.entries(files)) {
    const { dir, name, ext } = path.posix.parse(file);
    const entry = Buffer.alloc(18);
    entry.writeUInt32LE(crc32(bytes) >>> 0, 0);
    entry.writeUInt16LE(0x7fff, 6); // the data is in this file
    entry.writeUInt32LE(offset, 8);
    entry.writeUInt32LE(bytes.length, 12);
    entry.writeUInt16LE(0xffff, 16);
    tree.push(word(ext.slice(1)), word(dir || ' '), word(name), entry, z, z);
    data.push(bytes);
    offset += bytes.length;
  }
  tree.push(z);
  const body = Buffer.concat(tree);
  const head = Buffer.alloc(28);
  head.writeUInt32LE(0x55aa1234, 0);
  head.writeUInt32LE(2, 4);
  head.writeUInt32LE(body.length, 8);
  head.writeUInt32LE(offset, 12);
  return Buffer.concat([head, body, ...data]);
}

/** A zip of one file, stored, dated 1 January 2026: the same bytes on every run and every machine. */
export function zipOf(name, bytes) {
  const title = Buffer.from(name, 'utf8');
  const common = Buffer.alloc(26);
  common.writeUInt16LE(20, 0); // needs version 2.0
  common.writeUInt16LE(((2026 - 1980) << 9) | (1 << 5) | 1, 8);
  common.writeUInt32LE(crc32(bytes) >>> 0, 10);
  common.writeUInt32LE(bytes.length, 14);
  common.writeUInt32LE(bytes.length, 18);
  common.writeUInt16LE(title.length, 22);
  const local = Buffer.concat([Buffer.from('PK\x03\x04', 'latin1'), common, title, bytes]);
  const central = Buffer.concat([Buffer.from('PK\x01\x02\x14\x00', 'latin1'), common, Buffer.alloc(14), title]);
  const end = Buffer.alloc(22);
  end.write('PK\x05\x06', 0, 'latin1');
  end.writeUInt16LE(1, 8);
  end.writeUInt16LE(1, 10);
  end.writeUInt32LE(central.length, 12);
  end.writeUInt32LE(local.length, 16);
  return Buffer.concat([local, central, end]);
}

/** The shape most catalog mods have: a zip with one pak01_dir.vpk, here with one small file in it. */
export function fixtureArchive() {
  return zipOf('pak01_dir.vpk', vpk({ 'materials/e2e/fixture_marker.txt': Buffer.from('dota2-mod-manager end-to-end fixture\n') }));
}

// ---------- files the fake game needs ----------

// Valve's own SearchPaths block. The app reads this out of gameinfo.gi to build the
// patched branch file, and the language line is what makes dota_<audio lang> mount at all
// (measured 2026-07-30) - so it has to be verbatim, not paraphrased. Its key has been
// Game_AudioLanguage since build 6946 (2026-10-07); the engine no longer reads Game_Language.
const GAMEINFO = `"GameInfo"
{
	game 		"Dota 2"
	title 		"Dota 2"

	FileSystem
	{
		SteamAppId				570

		SearchPaths
		{
			// These are optional language paths. They must be mounted first, which is why there are first in the list.
			// *LANGUAGE* will be replaced with the actual language name. If not running a specific language, these paths will not be mounted
			Game_AudioLanguage	dota_*LANGUAGE*

			// These are optional low-violence paths. They will only get mounted if you're in a low-violence mode.
			Game_LowViolence	dota_lv

			Game				dota
			Game				core

			Mod					dota

			Write				dota

			AddonRoot_AudioLanguage	dota_*LANGUAGE*_addons

			AddonRoot			dota_addons

			// Note: addon content is included in publiccontent by default.
			PublicContent		dota_core
			PublicContent		core
		}
	}
}
`;

// Vanilla branch file: no SearchPaths of its own, which is exactly the state the patcher
// expects to find before it writes one.
const BRANCHSPECIFIC = `"GameInfo"
{
	game 		"Dota 2"
	title 		"Dota 2"

	FileSystem
	{
		SteamAppId				570
		BreakpadAppId			373300
		BreakpadAppId_Tools		375360
	}
}
`;

// Valve's shape for a language folder.
const LANG_GAMEINFO = (suffix) => `"GameInfo"
{
	LayeredOnMod	dota

	FileSystem
	{
		SearchPaths
		{
			Game				dota_${suffix}
			Game				dota
			Game				core

			Mod					dota_${suffix}
			Mod					dota

			AddonRoot			dota_addons

			// Note: addon content is included in publiccontent by default.
			PublicContent		core
		}
	}
}
`;

const BOOT_VCFG = `"boot"
{
	"UILanguage"		"english"
	"AudioLanguage"		"russian"
}
`;

// Real steam.inf shape. The app watches this file for a patch and reads ClientVersion out
// of it, so the sandbox needs something parseable to bump when simulating a game update.
const STEAM_INF = `ClientVersion=8888
ServerVersion=8888
PatchVersion=7.39c
ProductName=dota
appID=570
`;

const APPMANIFEST = `"AppState"
{
	"appid"		"570"
	"name"		"Dota 2"
	"MountedConfig"
	{
		"language"		"russian"
	}
}
`;

// dota.signatures is a list of "<path>~SHA1:...;CRC:..." lines closed by DIGEST. The patcher
// appends its own line after DIGEST and reverts by dropping it, so the sandbox only needs a
// well-formed file with Valve's own entry for the branch file present.
function signaturesFor(branchText) {
  const sha1 = crypto.createHash('sha1').update(branchText).digest('hex').toUpperCase();
  const le = Buffer.alloc(4);
  le.writeUInt32LE(crc32(Buffer.from(branchText)) >>> 0);
  return [
    `...\\..\\..\\dota\\gameinfo.gi~SHA1:${'0'.repeat(40)};CRC:00000000`,
    `...\\..\\..\\dota\\gameinfo_branchspecific.gi~SHA1:${sha1};CRC:${le.toString('hex').toUpperCase()}`,
    'DIGEST:0000000000000000000000000000000000000000',
    '',
  ].join('\n');
}

const FALLBACK_SCHEMA = `"items_game"
{
	"items"
	{
		"1"
		{
			"name"		"Default Item"
			"prefab"		"default_item"
			"item_name"		"#DOTA_Item_Default"
			"used_by_heroes"
			{
				"npc_dota_hero_axe"		"1"
			}
		}
	}
}
`;

const SANDBOX_STEAM_ID = '76561197972611406'; // 32-bit account 12345678
const LOGINUSERS = `"users"\n{\n\t"${SANDBOX_STEAM_ID}"\n\t{\n\t\t"AccountName"\t\t"sandbox"\n\t\t"MostRecent"\t\t"1"\n\t\t"Timestamp"\t\t"1757894400"\n\t}\n}\n`;
const LOCALCONFIG = '"UserLocalConfigStore"\n{\n\t"Software"\n\t{\n\t\t"Valve"\n\t\t{\n\t\t\t"Steam"\n\t\t\t{\n\t\t\t\t"apps"\n\t\t\t\t{\n\t\t\t\t\t"570"\n\t\t\t\t\t{\n\t\t\t\t\t\t"LaunchOptions"\t\t""\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n}\n';

// ---------- seeding ----------

function put(file, bytes) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, bytes);
}

function seedGame({ sandbox, game, dota, lang }) {
  put(path.join(dota, 'gameinfo.gi'), GAMEINFO);
  put(path.join(dota, 'gameinfo_branchspecific.gi'), BRANCHSPECIFIC);
  put(path.join(dota, 'cfg', 'boot.vcfg'), BOOT_VCFG);
  put(path.join(dota, 'steam.inf'), STEAM_INF);
  put(path.join(dota, 'pak01_dir.vpk'), vpk({ 'scripts/items/items_game.txt': Buffer.from(FALLBACK_SCHEMA, 'latin1') }));
  // Valve's Linux build ships no dota.signatures at all, so a sandbox there has none either
  if (process.platform !== 'linux') put(path.join(game, 'bin', 'win64', 'dota.signatures'), signaturesFor(BRANCHSPECIFIC));
  for (const dir of [['bin', 'linuxsteamrt64'], ['core'], ['dota', 'panorama', 'fonts'], ['dota', 'resource', 'cursor']]) {
    fs.mkdirSync(path.join(game, ...dir), { recursive: true });
  }
  // the voice paks are what tells a language folder of Valve's from one of the app's
  put(path.join(lang, 'gameinfo.gi'), LANG_GAMEINFO('russian'));
  put(path.join(lang, 'pak01_dir.vpk'), vpk({ 'sounds/vo/announcer_placeholder.vsnd_c': Buffer.from('sandbox voice-over stand-in') }));
  put(path.join(lang, 'pak01_000.vpk'), Buffer.alloc(1024, 0x5a));
  put(path.join(sandbox, 'steamapps', 'appmanifest_570.acf'), APPMANIFEST);
}

/* The library's own Steam account, whose launch options say nothing. Without one the app looks at
   the machine's Steam, and a -language there sends the mod into another folder. */
function seedSteamAccount({ sandbox, userData }) {
  const account = String(BigInt(SANDBOX_STEAM_ID) - 76561197960265728n);
  put(path.join(userData, account, 'config', 'localconfig.vdf'), LOCALCONFIG);
  put(path.join(sandbox, 'config', 'loginusers.vdf'), LOGINUSERS);
}

/** Every window the app opens by itself is answered already: one left out stands over the catalog. */
export function settingsFor(game, version) {
  return {
    dotaGamePath: game,
    langSuffix: 'russian',
    langSuffixAuto: true,
    uiLang: 'ru',
    langPromptSeen: true,
    toolsPromptSeen: true,
    showAdult: false,
    lastSeenVersion: version,
    telemetryNoticeSeen: true,
    supportPrompt: { launches: 1, state: 'done', until: 0, later: 0 },
    // a crash of a run is read off the disk, not sent anywhere
    crashAutoSend: false,
    discordPresence: false,
    schemaPatch: false,
  };
}

/** Writes the fixture catalog and the fixture archive where the app looks for its caches. */
export function seedCaches({ userData, fixtures = FIXTURES, now = Date.now() }) {
  const cache = path.join(userData, 'catalog-cache');
  for (const name of ['mods.json', 'constants.json', 'guides.json']) put(path.join(cache, name), fs.readFileSync(path.join(fixtures, name)));
  const archive = fixtureArchive();
  const sha256 = crypto.createHash('sha256').update(archive).digest('hex');
  put(path.join(cache, 'mod-hashes.json'), JSON.stringify({ [`${MOD.categoryId}/${MOD.file}`]: sha256 }));
  // fresh, so the app does not go and replace the fixture with the live catalog
  put(path.join(cache, 'meta.json'), JSON.stringify({ fetchedAt: now }));
  put(path.join(userData, 'downloads', MOD.categoryId, MOD.file), archive);
  return { sha256, bytes: archive.length };
}

/** The folders of the person playing, inside the sandbox, by the variables that name them here. */
export function homeIn(sandbox, platform = process.platform) {
  const at = (...names) => path.join(sandbox, 'home', ...names);
  if (platform === 'win32') return { env: { APPDATA: at('Roaming'), LOCALAPPDATA: at('Local') }, cache: at('Local') };
  if (platform === 'darwin') return { env: { HOME: at() }, cache: at('Library', 'Caches') };
  return { env: { XDG_CONFIG_HOME: at('config'), XDG_CACHE_HOME: at('cache') }, cache: at('cache') };
}

/* The fixture's preview is on no host, and finding that out takes the app as long as the slowest of
   them. So the file the window keeps of it (mm-core's PreviewStore) is there already and is no
   picture the window can draw: it fails at once, and with no network the same. */
function seedBrokenPicture({ sandbox }) {
  const { env, cache } = homeIn(sandbox);
  for (const dir of Object.values(env)) fs.mkdirSync(dir, { recursive: true });
  const rel = `assets/previews/${MOD.categoryId}/${encodeURIComponent(MOD.preview)}`;
  put(path.join(cache, 'dota2-mod-manager-gpui', 'previews', crypto.createHash('sha1').update(rel).digest('hex')), Buffer.from([0, 0, 1, 0]));
}

/** A new sandbox in this folder, whatever was there gone. */
export function seed(sandbox, version) {
  const places = placesIn(sandbox);
  fs.rmSync(sandbox, { recursive: true, force: true, maxRetries: 5, retryDelay: 500 });
  seedGame(places);
  seedSteamAccount(places);
  seedBrokenPicture(places);
  put(path.join(places.userData, 'settings.json'), `${JSON.stringify(settingsFor(places.game, version), null, 2)}\n`);
  return { ...places, ...seedCaches(places) };
}

/* The profile page: who is signed in, what they do with mods, and what they keep.
 *
 * Opened from the account's menu in the title bar. The account part comes through what the window
 * already has (settings.account from the sign-in, core/social.ts for likes and follows, the
 * community presets for the published ones); the numbers of use are this computer's own
 * (crates/mm-core/src/app/usage_stats.rs). profile/model.ts holds the rules, profile/ProfileScreen.tsx
 * draws it. */
import { registerView, switchView } from '../core/router.ts';
import { state } from '../core/store.ts';
import { paint } from '../ui/transitions.ts';
import { toast } from '../ui/toast.ts';
import { countKey, downloadsOf } from '../core/download-counts.ts';
import { followersOf, likesOf, refreshSocial, social } from '../core/social.ts';
import { modsOfAuthors } from '../catalog/author-mods.ts';
import { collectAuthors } from '../catalog/filters.ts';
import { confirmDialog } from '../ui/dialog.ts';
import { categoryMods, visibleCategories } from './catalog/lists.ts';
import { openModWindow } from './catalog/mod-window.ts';
import { openAuthorPage } from './catalog.ts';
import { openPerson } from './person.ts';
import { showProfile } from '../profile/root.tsx';
import { byCategory, likedMods, safeFrame, tabsFor, topMods, type ProfileTab } from '../profile/model.ts';
import type { Frame } from '../profile/model.ts';
import { allBadges, featuredId, featuredItems, remember, risen, togglePicked, withLevels, type BadgeState, type FeaturedItem } from '../profile/badges.ts';
import { hasConfirmed, myAuthors } from '../profile/identity.ts';
import { accountErrorText, claimEventBadges, claimView, hasPumpkin, pickable, sameChoice, toChoice, type ClaimView } from '../profile/server.ts';
import { readPrivacy, type Privacy } from '../profile/privacy.ts';
import { readLinks, type ProfileLink } from '../profile/links.ts';
import { readPins, togglePin, MAX_PINS } from '../profile/pins.ts';
import type { Mod } from '../catalog/types.ts';
import type { AuthorClaim, EventBadge, PeopleChoice, PersonProfile, Submission, UsageStats } from '../api/app.ts';
import type { CommunityPresetRecord, PresetRecord } from '../api/content.ts';

// its numbers move while it is not on show (a launch, a like, a badge won): redrawn on every visit
registerView('profile', () => { serverStale = true; return renderProfile(); }, { everyVisit: true });
window.addEventListener('mm:catalog', () => refreshProfile());
document.addEventListener('mm:account', () => { serverStale = true; refreshProfile(); });

export interface ProfileModel {
  account: { name: string; avatar: string | null; frame: Frame | null; label: string | null } | null;
  /** signed in to the catalog's account service: likes, follows and the role are real */
  cloud: boolean;
  tabs: ProfileTab[];
  tab: ProfileTab;
  stats: UsageStats | null;
  installed: number;
  on: number;
  categories: { categoryId: string; count: number; on: number }[];
  top: ReturnType<typeof topMods>;
  /** the author names that are mine (profile/identity.ts): the confirmed ones, else the account's name */
  authors: string[];
  /** the claims on the catalog's authors, from the account service; null when it did not answer or not signed in */
  claim: { canClaim: boolean; moderator: boolean; view: ClaimView } | null;
  /** the event badges the service gave this account */
  events: EventBadge[];
  /** the signed-in author's own mods in the catalog, by their author names */
  ownMods: Mod[];
  ownDownloads: number;
  ownLikes: number;
  liked: Mod[];
  likedGone: number;
  following: { name: string; mods: number; followers: number }[];
  presets: PresetRecord[];
  published: CommunityPresetRecord[];
  /** every badge with its tier; a tier once reached stays (remembered on this computer until the service keeps badges) */
  badges: BadgeState[];
  /** up to three by the name: tier badges and event badges */
  featured: FeaturedItem[];
  /** the ids picked to stand by the name */
  pinned: string[];
  /** badges won since the page last looked, shown at the top until closed */
  won: BadgeState[];
  /** who sees what (profile/privacy.ts), from the app's settings */
  privacy: Privacy;
  /** links to the person elsewhere (profile/links.ts), from the app's settings */
  links: ProfileLink[];
  /** the author's submissions to the catalog, or null when GitHub did not answer (catalog/submissions.rs) */
  submissions: Submission[] | null;
  /** the works pinned to the top, by catalog key */
  pins: string[];
}

let tab: ProfileTab | null = null;
let won: BadgeState[] = [];

/* The badges' memory on this computer: the highest tier each has reached, and the ones picked to
 * stand by the name. The service will keep both; until then a lost store only means the next look
 * remembers again without a card. */
/* What the account service said this visit: the person's page (people:mine) and their author claims
 * (authors:mine). Asked once per visit and again after a claim; a tab or a pin redraws from it. */
interface Server {
  mine: { choice: PeopleChoice; profile: PersonProfile } | null;
  claims: { claims: AuthorClaim[]; canClaim: boolean; moderator: boolean } | null;
}
let server: Server = { mine: null, claims: null };
let serverStale = true;
let pushing = false;
let pushBlocked = false;
let latestLocal: PeopleChoice | null = null;

/** What a call gives, or `fallback` if it has not answered in `ms`. A request that never returns
 *  must not freeze the profile: every tab and every redraw waits on these. */
function bounded<T>(p: Promise<T>, fallback: T, ms = 15_000): Promise<T> {
  let timer: ReturnType<typeof setTimeout>;
  return Promise.race([p, new Promise<T>((done) => { timer = setTimeout(() => done(fallback), ms); })]).finally(() => clearTimeout(timer));
}

async function loadServer(cloud: boolean): Promise<void> {
  if (!cloud) { server = { mine: null, claims: null }; return; }
  if (!serverStale) return;
  serverStale = false;
  pushBlocked = false;
  let [mine, claims, eventGiven] = await Promise.all([
    bounded(window.api.people.mine().catch(() => null), null),
    bounded(window.api.authors.mine().catch(() => null), null),
    bounded(claimEventBadges(true), false),
  ]);
  // a badge of the event given just now is not on the page read beside it
  if (eventGiven && mine && !mine.error) mine = await window.api.people.mine().catch(() => mine);
  // the Halloween badge the pumpkin's key earned: asked for quietly, and the page read again when it was given
  if (mine && !mine.error && !hasPumpkin(mine.profile.events)) {
    const claimed = await bounded(window.api.badges.claimPumpkin().catch(() => null), null);
    if (claimed && !claimed.error && claimed.granted === 1) mine = await window.api.people.mine().catch(() => mine);
  }
  server = { mine: mine && !mine.error ? mine : null, claims: claims && !claims.error ? claims : null };
  void window.api.profile.syncStats(false).catch(() => {});
}

/** The author names the service confirmed, put into the window's copy of the account so that the
 *  mod window and the author's desk ask the same question (the settings only learn it at sign-in). */
function applyConfirmed(): void {
  const acc = state.settings?.account;
  if (!state.settings || !acc || !server.claims) return;
  const authors = claimView(server.claims.claims).confirmed;
  if (JSON.stringify(acc.authors || []) !== JSON.stringify(authors)) state.settings = { ...state.settings, account: { ...acc, authors } };
}

/** The local choice is the source of truth: when the service holds another one, it is sent. */
async function syncChoice(local: PeopleChoice): Promise<void> {
  latestLocal = local;
  const held = server.mine;
  if (!held || pushing || pushBlocked || sameChoice(held.choice, local)) return;
  pushing = true;
  let sent = false;
  try {
    const r = await window.api.people.save(local);
    if (r.error) pushBlocked = true;
    else {
      sent = true;
      server.mine = { ...held, choice: local };
      void window.api.profile.syncStats(false).catch(() => {});
    }
  } catch { pushBlocked = true; } finally { pushing = false; }
  // something was picked while it was on its way
  if (sent && latestLocal && server.mine && !sameChoice(server.mine.choice, latestLocal)) void syncChoice(latestLocal);
}

const SEEN_KEY = 'profileBadgesSeen';
const PINNED_KEY = 'profileBadgesPinned';
function readJson<T>(key: string): T | null {
  try { return JSON.parse(localStorage.getItem(key) || 'null') as T | null; } catch { return null; }
}
function writeJson(key: string, v: unknown): void {
  try { localStorage.setItem(key, JSON.stringify(v)); } catch { /* the next look remembers again */ }
}
/** the tabs the page last had: a sign-in or a new role starts it again on the first of them, so a
 *  mod maker who signs in lands on their own mods */
let tabsWere = '';

/** Every catalog mod by the download counter's key, and by category and name. */
function catalogIndex(): { byKey: Map<string, Mod>; byName: Map<string, Mod>; cats: [string, Mod[]][] } {
  const byKey = new Map<string, Mod>();
  const byName = new Map<string, Mod>();
  const cats: [string, Mod[]][] = [];
  for (const c of visibleCategories()) {
    const mods = categoryMods(c.id).map((m) => ({ ...m, _cat: c.id }));
    cats.push([c.id, mods]);
    for (const m of mods) {
      byKey.set(countKey(c.id, m), m);
      byName.set(`${c.id}/${m.name}`.toLowerCase(), m);
    }
  }
  return { byKey, byName, cats };
}

async function model(): Promise<ProfileModel> {
  await bounded(refreshSocial(), undefined);
  const s = social();
  const cloud = s.enabled && s.signedIn;
  const acc = state.settings?.account || null;
  const frame = cloud ? safeFrame(acc?.frame) : null;
  await loadServer(cloud);
  applyConfirmed();
  const names = myAuthors(acc);
  const claim = cloud && server.claims ? { canClaim: server.claims.canClaim, moderator: server.claims.moderator, view: claimView(server.claims.claims) } : null;
  const asAuthor = cloud && acc ? names : [];
  const [stats, mods, presets, community, subs] = await Promise.all([
    bounded(window.api.profile.stats().catch(() => null), null),
    bounded(window.api.mods.list().catch(() => null), null),
    bounded(window.api.presets.list().catch(() => [] as PresetRecord[]), [] as PresetRecord[]),
    cloud ? bounded(window.api.community.list(false).catch(() => null), null) : Promise.resolve(null),
    asAuthor.length ? bounded(Promise.all(asAuthor.map((n) => window.api.profile.submissions(n).catch(() => null))), null) : Promise.resolve(null),
  ]);
  const installed = (mods?.installed || []).filter((r) => r.categoryId !== 'cosmetic');
  const { byKey, byName, cats } = catalogIndex();
  // the badges count the catalog mods under my author names, as "My work" does
  const authored = acc && cloud ? modsOfAuthors(names, cats) : null;
  const own = asAuthor.length && authored ? authored : [];
  const inCatalog = installed.filter((r) => byName.has(`${r.categoryId}/${r.name}`.toLowerCase())).length;
  const mine = (community?.presets || []).filter((p) => p.mine);
  const serverBadges = server.mine?.profile.badges;
  const events = server.mine?.profile.events || [];
  const seen = readJson<Record<string, number>>(SEEN_KEY);
  const counted = allBadges({
    tenureDays: serverBadges?.tenureDays ?? null,
    likes: authored ? authored.reduce((n, m) => n + likesOf(countKey(m._cat || '', m)), 0) : null,
    authored: authored ? authored.length : null,
    downloads: authored ? authored.reduce((n, m) => n + downloadsOf(m._cat || '', m), 0) : null,
    presets: serverBadges?.presets ?? (cloud ? mine.length : null),
    presetLikes: serverBadges?.presetLikes ?? (cloud ? mine.reduce((n, p) => n + (p.likes || 0), 0) : null),
    installed: inCatalog,
    hours: stats?.playedHours || 0,
  });
  won = [...won.filter((w) => !risen(counted, seen).some((r) => r.def.id === w.def.id)), ...risen(counted, seen)];
  const kept = remember(counted, seen);
  writeJson(SEEN_KEY, kept);
  const badges = withLevels(counted.map((b) => (kept[b.def.id] > b.tier ? { ...b, tier: kept[b.def.id] } : b)), server.mine?.profile.levels);
  const pinned = (readJson<string[]>(PINNED_KEY) || []).filter((id) => typeof id === 'string');
  const liked = likedMods(cloud ? s.likes : [], byKey);
  const tabs = tabsFor(frame, cloud, { author: hasConfirmed(acc), maker: !!claim?.canClaim, moderator: !!claim?.moderator });
  if (!tab || !tabs.includes(tab) || tabs.join() !== tabsWere) tab = tabs[0];
  tabsWere = tabs.join();
  const featured = featuredItems(badges, events, pinned);
  const privacy = readPrivacy(state.settings?.profilePrivacy);
  const links = readLinks(state.settings?.profileLinks);
  const pins = readPins(state.settings?.profilePinned);
  if (cloud) void syncChoice(toChoice(privacy, links, pins, featured.map(featuredId)));
  return {
    account: acc ? { name: acc.username, avatar: acc.avatar || null, frame, label: cloud ? acc.label || null : null } : null,
    cloud,
    tabs,
    tab,
    stats,
    installed: installed.length,
    on: installed.filter((r) => r.enabled !== false).length,
    categories: byCategory(installed),
    top: topMods(stats, (c, n) => byName.get(`${c}/${n}`.toLowerCase()) || null),
    authors: names,
    claim,
    events,
    ownMods: own,
    ownDownloads: own.reduce((n, m) => n + downloadsOf(m._cat || '', m), 0),
    ownLikes: own.reduce((n, m) => n + likesOf(countKey(m._cat || '', m)), 0),
    liked: liked.mods,
    likedGone: liked.gone,
    following: (cloud ? s.follows : []).map((name) => ({
      name,
      mods: modsOfAuthors([name], cats).length,
      followers: followersOf(name),
    })),
    presets: presets || [],
    published: mine,
    badges,
    featured,
    pinned,
    won: won.map((w) => badges.find((b) => b.def.id === w.def.id) || w),
    privacy,
    links,
    pins,
    submissions: mergeSubmissions(subs),
  };
}

/** The submissions under every one of my author names, each once, newest number first. */
function mergeSubmissions(replies: ({ error?: string; items?: Submission[] } | null)[] | null): Submission[] | null {
  const ok = (replies || []).filter((r) => r && !r.error);
  if (!ok.length) return null;
  const byNumber = new Map<number, Submission>();
  for (const r of ok) for (const s of r?.items || []) byNumber.set(s.number, s);
  return [...byNumber.values()].sort((a, b) => b.number - a.number);
}

const actions = {
  pick: (t: ProfileTab) => { tab = t; void renderProfile(); },
  openMod: (mod: Mod, from: Element | null) => openModWindow(mod._cat || '', mod, from),
  openAuthor: (name: string) => void openAuthorPage(name),
  openPerson: (name: string) => openPerson(name),
  go: (view: string) => void switchView(view),
  /** A badge picked to stand by the name, or put back; three at most, the oldest pick gives way. */
  pin: (id: string) => {
    writeJson(PINNED_KEY, togglePicked(readJson<string[]>(PINNED_KEY) || [], id));
    void renderProfile();
  },
  /** Redrawn from what the service says now: after a claim, a decision, a new event. */
  refresh: () => { serverStale = true; void renderProfile(); },
  /** The catalog's authors a person may claim: the names nobody has taken and that are not mine yet. */
  authorChoices: async (query: string) => {
    const r = await window.api.authors.list().catch(() => null);
    const taken = r && !r.error ? r.authors : [];
    const all = visibleCategories().flatMap((c) => categoryMods(c.id));
    return pickable(collectAuthors(all), taken, myAuthors(state.settings?.account), query);
  },
  claim: async (name: string): Promise<boolean> => {
    const r = await window.api.authors.claim(name).catch((e) => ({ error: String(e), code: null as string | null }));
    if (r.error) { toast(accountErrorText(r.code, r.error), 'error', 6000); return false; }
    toast(L`Заявка отправлена: её проверят модераторы`);
    serverStale = true;
    void renderProfile();
    return true;
  },
  /** A waiting claim is taken back at once; a confirmed author is unlinked after the question. */
  unclaim: async (name: string, confirmed: boolean) => {
    if (confirmed && !(await confirmDialog(L`Отвязать автора «${name}» от аккаунта? Твои моды перестанут показываться как твои.`, { okLabel: L`Отвязать` }))) return;
    const r = await window.api.authors.unclaim(name).catch((e) => ({ error: String(e), code: null as string | null }));
    if (r.error) { toast(accountErrorText(r.code, r.error), 'error', 6000); return; }
    serverStale = true;
    void renderProfile();
  },
  dismissWon: () => { won = []; void renderProfile(); },
  /** A work pinned to the top of the profile, or put back; six at most, a seventh says so. */
  pinWork: async (key: string) => {
    const r = togglePin(readPins(state.settings?.profilePinned), key);
    if (r.full) { toast(L`Закрепить можно до ${MAX_PINS} работ: открепи одну`, 'error'); return; }
    try {
      state.settings = await window.api.settings.set('profilePinned', r.pins);
    } catch (e) {
      toast(String(e), 'error');
    }
    void renderProfile();
  },
  /** The links, saved at once in the order given. */
  setLinks: async (links: ProfileLink[]) => {
    try {
      state.settings = await window.api.settings.set('profileLinks', links);
    } catch (e) {
      toast(String(e), 'error');
    }
    void renderProfile();
  },
  /** A link opens in the browser: only https, which links.ts already holds every link to. */
  openLink: (url: string) => { if (url.startsWith('https://')) void window.api.misc.openExternal(url); },
  /** Saved at once; the page redraws from what the settings kept. */
  setPrivacy: async (p: Privacy) => {
    try {
      state.settings = await window.api.settings.set('profilePrivacy', p);
    } catch (e) {
      toast(String(e), 'error');
    }
    void renderProfile();
  },
  /** The service reads the roles at sign-in: signing in again is how a new role arrives, as on the site. */
  signIn: async () => {
    toast(L`Открыл Discord в браузере — подтверди вход там`, 'ok', 6000);
    const r = await window.api.account.signIn();
    if (r.error) { toast(r.error, 'error', 7000); return; }
    state.settings = await window.api.settings.get();
    document.dispatchEvent(new Event('mm:account'));
    toast(r.account.label ? L`Роль на сервере: ${r.account.label}` : L`Роли обновлены`);
  },
};
export type ProfileActions = typeof actions;

let drawing = 0;
export async function renderProfile(): Promise<void> {
  // Tabs pressed in a row start overlapping draws; only the last one may paint, or an older,
  // slower one lands over the tab the user is on.
  const mine = ++drawing;
  const m = await model();
  if (mine !== drawing || state.view !== 'profile') return;
  await paint(() => showProfile(m, actions));
}

function refreshProfile(): void {
  if (state.view === 'profile') void renderProfile();
}

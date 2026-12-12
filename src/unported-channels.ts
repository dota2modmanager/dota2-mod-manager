/* What the window calls that this build does not do yet.
 *
 * The window (renderer/) and its bridge (src/page/api.js) are the Tauri build's, where these
 * channels are answered in Rust. Each one here gets a handler (src/ipc-unported.ts) so a call
 * fails with a sentence instead of "No handler registered", and the guard lets it through with
 * any arguments, since nothing reads them. A channel leaves this list when a module of its own
 * answers it: test/ipc-contract.test.js fails when one is both here and handled elsewhere.
 */
import type { Check } from './channel-args.ts';

/** The channels, by name. */
export const UNPORTED: readonly string[] = [
  'authors:claim',
  'authors:decide',
  'authors:list',
  'authors:mine',
  'authors:pending',
  'authors:unclaim',
  'badges:claimEvent',
  'badges:claimPumpkin',
  'badges:events',
  'badges:grant',
  'badges:revoke',
  'badges:saveEvent',
  'badges:setLevel',
  'catalog:changed',
  'catalog:modMovie',
  'catalog:modSound',
  'catalog:modSounds',
  'catalog:patchImpact',
  'community:list',
  'community:publish',
  'community:take',
  'community:unpublish',
  'community:vote',
  'cosmetics:dressAll',
  'cosmetics:effects',
  'cosmetics:pedestals',
  'cosmetics:undressAll',
  'crash:seen',
  'crash:send',
  'crash:unseen',
  'creator:accept',
  'creator:fromRecord',
  'creator:history',
  'creator:upload',
  'cursor:install',
  'cursor:state',
  'decor:ground',
  'decor:map',
  'decor:modModel',
  'decor:modTrees',
  'decor:paint',
  'decor:scene',
  'diag:forget',
  'diag:send',
  'diag:sent',
  'event:act',
  'event:download',
  'event:giftRedeem',
  'event:rewardInstall',
  'event:rewardsManifest',
  'event:road',
  'event:state',
  'game:bisectRestore',
  'game:bisectStart',
  'game:bisectState',
  'grid:all',
  'match:plan',
  'match:restart',
  'match:setEnabled',
  'match:setNotify',
  'match:setPlanStock',
  'match:state',
  'menupanels:apply',
  'menupanels:state',
  'mods:parts',
  'mods:setParts',
  'music:install',
  'music:keep',
  'music:state',
  'paint:art',
  'paint:art:base',
  'paint:art:save',
  'paint:parts',
  'people:get',
  'people:mine',
  'people:save',
  'portraits:hero',
  'portraits:set',
  'portraits:state',
  'preview3d:backdrop',
  'preview3d:keepBackdrop',
  'preview3d:keepPedestalPicture',
  'preview3d:modHero',
  'preview3d:modModels',
  'preview3d:modProps',
  'preview3d:pedestalPicture',
  'profile:readStats',
  'profile:stats',
  'profile:submissions',
  'profile:syncStats',
  'render3d:close',
  'render3d:frame',
  'render3d:open',
  'render3d:prepare',
  'render3d:ready',
  'social:mark',
  'social:state',
  'telemetry:newId',
  'telemetry:preview',
];

/** The few the window asks at every start, answered with "nothing here" in the shape it expects
 *  (renderer/api/), so a feature that is not here stays out of sight instead of failing. */
export const UNPORTED_QUIET: Readonly<Record<string, unknown>> = {
  // no search for a broken mod is running
  'game:bisectState': { ok: true, state: null },
  // no crash reports with answers to show
  'crash:unseen': [],
  // likes and follows switched off, as the Tauri build is when the cloud service is unset
  'social:state': { enabled: false, signedIn: false, likes: [], follows: [], counts: { likes: {}, followers: {} } },
  // this build sends no telemetry, so there is nothing to preview
  'telemetry:preview': { ping: {}, official: false, on: false, url: '' },
};

/** What a call to one of them says. */
export const UNPORTED_MESSAGE = 'This is not in the Node build yet.';

const ANY: Check = () => null;

/** Their argument checks: up to eight arguments, of anything. */
export const UNPORTED_ARGS: Record<string, Check[]> = Object.fromEntries(UNPORTED.map((c) => [c, Array(8).fill(ANY)]));

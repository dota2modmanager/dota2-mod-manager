/* window.api: the bridge src-tauri/src/page/api.js exposes, typed for the window's TypeScript.
 *
 * Every name here is a name in api.js and the other way round (test/api-types.test.ts), and
 * every channel behind them has an entry in the argument table and a handler in Rust
 * (test/rust-channels.test.ts). A reply's type is written from its handler in
 * crates/mm-core/src/owner/owner_*.rs; a change to what a handler answers changes the type beside
 * the others of its group here. */
import type { AppApi } from './app.ts';
import type { ArcanaApi, BackgroundApi, MenuPanelsApi, CatalogApi, HudApi, RankApi, DecorApi, PaintApi, MapLooksApi, SoundsApi, CompilerApi, ConfigApi, CosmeticsApi, PatchApi, PresetsApi, CommunityApi, PreviewApi, ToolsApi } from './content.ts';
import type { FxApi } from './fx.ts';
import type { IconsApi } from './icons.ts';
import type { PortraitsApi } from './portraits.ts';
import type { MusicApi } from './music.ts';
import type { Preview3dApi } from './preview3d.ts';
import type { Render3dApi } from './render3d.ts';
import type { CreatorApi } from './creator.ts';
import type { CursorApi } from './cursor.ts';
import type { ModsApi, PacksApi } from './mods.ts';

export interface Api extends AppApi {
  catalog: CatalogApi;
  mods: ModsApi;
  /** item schema: the search-path patch, the built schema, and the free cosmetics it enables */
  patch: PatchApi;
  /** the Source 2 toolchain: downloaded on request, never behind the user's back */
  tools: ToolsApi;
  /** Valve's resourcecompiler.exe: found or picked, and the Wine prefix it runs in on Linux */
  compiler: CompilerApi;
  /** what the app was told from the network: features switched off, dated notices */
  config: ConfigApi;
  cosmetics: CosmeticsApi;
  /** the arcana built out of the game's own files */
  arcana: ArcanaApi;
  /** the in-game HUD smaller or larger */
  hud: HudApi;
  fx: FxApi;
  rank: RankApi;
  decor: DecorApi;
  /** a movie of the user's own behind the main menu */
  background: BackgroundApi;
  /** the main menu's event panels, each shown or hidden over any background */
  menuPanels: MenuPanelsApi;
  portraits: PortraitsApi;
  music: MusicApi;
  paint: PaintApi;
  /** a hero's ability icons picked from his own cosmetics' */
  icons: IconsApi;
  /** towers and trees from the game's own looks */
  map: MapLooksApi;
  /** sounds of the user's own on a hero's events */
  sounds: SoundsApi;
  /** an author's drafts of mods for the catalog */
  creator: CreatorApi;
  /** the item builder's 3D preview */
  preview3d: Preview3dApi;
  render3d: Render3dApi;
  preview: PreviewApi;
  /** a cursor set of the user's own */
  cursor: CursorApi;
  packs: PacksApi;
  presets: PresetsApi;
  community: CommunityApi;
}

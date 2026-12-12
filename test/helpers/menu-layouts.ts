/* Compiled menu layouts with the shape the game's have, a tree of panels in the LaCo block, for the
 * menu background's tests: Valve's own files cannot be committed. */
import { LAYOUTS } from '../../src/menu-background.ts';
import { encodeKv3, resource, type V } from './kv3-build.ts';

/** A string value. */
export const s = (str: string): V => ({ str });
/** A panel attribute. */
export const at = (name: string, value: string): V => ({ obj: [['eType', s('PANEL_ATTRIBUTE')], ['name', s(name)], ['child', { obj: [['eType', s('PANEL_ATTRIBUTE_VALUE')], ['name', s(value)]] }]] });
/** A panel with its attributes and children. */
export const panel = (name: string, kids: V[] = []): V => ({ obj: [['eType', s('PANEL')], ['name', s(name)],
  ...(kids.length === 1 ? [['child', kids[0]] as [string, V]] : kids.length ? [['vecChildren', { arr: kids }] as [string, V]] : [])] });
/** A compiled layout holding these panels. */
export const layout = (...body: V[]): Buffer => resource([['RED2', Buffer.from('editor')], ['DATA', Buffer.alloc(6)],
  ['LaCo', encodeKv3({ obj: [['m_AST', { obj: [['m_pRoot', { obj: [['eType', s('ROOT')], ['vecChildren', { arr: body }]] }]] }]] })]]);

/** The game's three background layouts. */
export const GAME_LAYOUTS = new Map<string, Buffer>([
  [LAYOUTS.dashboard, layout(panel('DOTADashboard', [panel('Panel', [at('id', 'DashboardCore'), panel('DOTADashboardBackgroundManager', [at('id', 'DashboardBackgroundManager')])])]))],
  [LAYOUTS.manager, layout(panel('DOTADashboardBackgroundManager'))],
  [LAYOUTS.lastMatch, layout(panel('DOTADashboardBackgroundLastMatch', [
    panel('DOTAScenePanel', [at('id', 'BackgroundScene'), at('map', 'scenes/dashboard_background/last_match')]),
    panel('Panel', [at('id', 'DetailsContainer')]),
  ]))],
]);

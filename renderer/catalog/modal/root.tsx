/* Where the catalog hands a window to React: a mod's (ModModal.tsx), a free look's
 * (cosmetic/CosmeticModal.tsx), the arcana's (arcana/ArcanaModal.tsx), towers' or trees' (map/MapLookModal.tsx) or one of the item
 * builder's (builder/). Drawn synchronously, so
 * the window is laid out by the time the overlay shows and modal-motion.ts measures it to grow it
 * out of the card. A builder window carries the number of the time it was opened: the same number
 * updates the window on show, a new one draws it fresh, entrances and all. */
import type { ReactNode } from 'react';
import { createRoot } from 'react-dom/client';
import { flushSync } from 'react-dom';
import { ModModal } from './ModModal.tsx';
import type { ModModalActions, ModModalModel } from './model.ts';
import { CosmeticModal, type CosmeticModalActions, type CosmeticModalModel } from '../cosmetic/CosmeticModal.tsx';
import { ArcanaModal, type ArcanaModalActions, type ArcanaModalModel } from '../arcana/ArcanaModal.tsx';
import { MapLookModal, type MapLookModalActions, type MapLookModalModel } from '../map/MapLookModal.tsx';
import { SoundModal, type SoundModalActions, type SoundModalModel } from '../sounds/SoundModal.tsx';
import { IconModal, type IconModalActions, type IconModalModel } from '../icons/IconModal.tsx';
import { BackgroundModal, type BackgroundModalActions, type BackgroundModalModel } from '../background/BackgroundModal.tsx';
import { HudModal, type HudModalActions, type HudModalModel } from '../hud/HudModal.tsx';
import { CursorModal } from '../cursor/CursorModal.tsx';
import type { CursorModalActions, CursorModalModel } from '../cursor/model.ts';
import { EffectModal, type EffectModalActions, type EffectModalModel } from '../fx/EffectModal.tsx';
import { RankModal, type RankModalActions, type RankModalModel } from '../rank/RankModal.tsx';
import { DecorModal, type DecorModalActions, type DecorModalModel } from '../decor/DecorModal.tsx';
import { PaintModal, type PaintModalActions, type PaintModalModel } from '../paint/PaintModal.tsx';
import { CreatorModal, type CreatorActions, type CreatorModel } from '../../creator/CreatorModal.tsx';
import { HeroModal } from '../builder/HeroModal.tsx';
import { PortraitStudio } from '../portraits/PortraitStudio.tsx';
import type { PortraitStudioActions, PortraitStudioModel } from '../portraits/model.ts';
import { MusicModal, type MusicModalActions, type MusicModalModel } from '../music/MusicModal.tsx';
import { MatchOptionsModal, type MatchOptionsActions } from '../../studio/MatchOptionsModal.tsx';
import type { MatchOptionsModel } from '../../studio/match-options.ts';
import { GridsModal } from '../../studio/GridsModal.tsx';
import type { GridState } from '../../api/app.ts';
import type * as B from '../builder/model.ts';

const panel = document.getElementById('modalContent') as HTMLElement;
const layer = document.createElement('div');
layer.id = 'modalReact';
layer.className = 'modal-layer';
panel.append(layer);
const root = createRoot(layer);

function show(node: ReactNode): void {
  flushSync(() => root.render(node));
}

/** The window has closed: draw nothing until the next one. */
export const clearModal = (): void => show(null);

export const showModModal = (model: ModModalModel, actions: ModModalActions): void => show(<ModModal m={model} actions={actions} />);
export const showCosmeticModal = (model: CosmeticModalModel, actions: CosmeticModalActions): void =>
  show(<CosmeticModal m={model} actions={actions} />);
export const showMapLookModal = (model: MapLookModalModel, actions: MapLookModalActions): void =>
  show(<MapLookModal m={model} actions={actions} />);
export const showSoundModal = (model: SoundModalModel, actions: SoundModalActions): void => show(<SoundModal m={model} actions={actions} />);
export const showIconModal = (model: IconModalModel, actions: IconModalActions): void => show(<IconModal m={model} actions={actions} />);
export const showPaintModal = (key: number, model: PaintModalModel, actions: PaintModalActions): void => show(<PaintModal key={key} m={model} actions={actions} />);
export const showBackgroundModal = (model: BackgroundModalModel, actions: BackgroundModalActions): void => show(<BackgroundModal m={model} actions={actions} />);
export const showHudModal = (model: HudModalModel, actions: HudModalActions): void => show(<HudModal m={model} actions={actions} />);
export const showCursorModal = (model: CursorModalModel, actions: CursorModalActions): void => show(<CursorModal m={model} actions={actions} />);
export const showEffectModal = (model: EffectModalModel, actions: EffectModalActions): void => show(<EffectModal m={model} actions={actions} />);
export const showCreatorModal = (model: CreatorModel, actions: CreatorActions): void => show(<CreatorModal m={model} actions={actions} />);
export const showRankModal = (model: RankModalModel, actions: RankModalActions): void => show(<RankModal m={model} actions={actions} />);
export const showDecorModal = (model: DecorModalModel, actions: DecorModalActions): void => show(<DecorModal m={model} actions={actions} />);
export const showPortraitStudio = (model: PortraitStudioModel, actions: PortraitStudioActions): void => show(<PortraitStudio m={model} actions={actions} />);
export const showMusicModal = (model: MusicModalModel, actions: MusicModalActions): void => show(<MusicModal m={model} actions={actions} />);
export const showArcanaModal = (model: ArcanaModalModel, actions: ArcanaModalActions): void =>
  show(<ArcanaModal m={model} actions={actions} />);

export const showHeroModal = (key: number, m: B.HeroModalModel, actions: B.HeroModalActions): void =>
  show(<HeroModal key={key} m={m} actions={actions} />);
export const showMatchOptionsModal = (model: MatchOptionsModel, actions: MatchOptionsActions): void =>
  show(<MatchOptionsModal m={model} actions={actions} />);
export const showGridsModal = (key: number, initial: GridState | null | undefined, onClose: () => void, onChange?: (st: GridState) => void): void =>
  show(<GridsModal key={key} initial={initial} onClose={onClose} onChange={onChange} />);

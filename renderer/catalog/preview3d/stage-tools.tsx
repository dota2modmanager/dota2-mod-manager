/* What both 3D previews of a hero have around the stage: the list of motions, the way back to the
 * game's view, and how to move about. */
import type { Motion } from '../../api/preview3d.ts';
import { Dropdown } from '../../ui/Dropdown.tsx';
import { motionLabels } from './motion-label.ts';

const MOTION_ICON: Record<Motion['group'], string> = {
  stance: 'accessibility_new', idle: 'self_improvement', run: 'directions_run', attack: 'swords', ability: 'auto_awesome', emote: 'celebration', other: 'more_horiz',
};

/** What the game calls an activity, in this window's language; null for one with no plain word. */
function motionWord(act: string, ability: string | null): string | null {
  if (ability) return L`Способность ${ability}`;
  switch (act) {
    case 'LOADOUT': return L`Стойка`;
    case 'LOADOUT_RARE': return L`Редкая стойка`;
    case 'SPAWN': return L`Появление`;
    case 'IDLE': return L`Покой`;
    case 'IDLE_RARE': return L`Редкий покой`;
    case 'RUN': return L`Бег`;
    case 'ATTACK': return L`Атака`;
    case 'TAUNT': return L`Насмешка`;
    case 'VICTORY': return L`Победа`;
    case 'DEFEAT': return L`Поражение`;
    case 'DIE': return L`Смерть`;
    case 'FLAIL': return L`В воздухе`;
    case 'DISABLED': return L`Оглушение`;
    case 'TELEPORT': return L`Телепорт`;
    case 'TELEPORT_END': return L`Конец телепорта`;
    case 'GENERIC_CHANNEL': return L`Каст с удержанием`;
    case 'CAPTURE': return L`Портрет`;
    case 'VERSUS': return L`Перед боем`;
    default: return null;
  }
}

/** The body's motions; '' is the one the hero stands in. */
export function MotionPicker({ motions, value, busy = false, onPick }: { motions: Motion[]; value: string; busy?: boolean; onPick: (name: string) => void }) {
  if (!motions.length) return null;
  const options = motionLabels(motions, motionWord).map((label, i) => ({ value: motions[i].name, label, icon: MOTION_ICON[motions[i].group] }));
  return <Dropdown id="preview3dMotion" icon={busy ? 'progress_activity' : 'animation'} label={L`Анимация`} value={value} first={L`Как в игре`} options={options} onPick={onPick} />;
}

export function HomeButton({ onClick }: { onClick: () => void }) {
  return (
    <button className="btn btn-sm btn-ghost preview3d-home" id="preview3dHome" title={L`Вернуть вид`} aria-label={L`Вернуть вид`} onClick={onClick}>
      <span className="ms">center_focus_strong</span>
    </button>
  );
}

export function MoveHints() {
  return (
    <div className="preview3d-hint" aria-hidden="true">
      <span><b>{L`Левая кнопка`}</b> {L`вращать`}</span>
      <span><b>{L`Правая`}</b> {L`двигать`}</span>
      <span><b>{L`Колесо`}</b> {L`ближе`}</span>
      <span><b>WASD, Q, E</b> {L`лететь`}</span>
      <span><b>Shift</b> {L`быстрее`}</span>
    </div>
  );
}

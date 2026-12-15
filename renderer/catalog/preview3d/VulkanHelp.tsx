/* Why the hero is not drawn with Dota's shaders, under the Vulkan button (HeroPreview.tsx), and the one
 * click that fixes it when Steam can: Dota's Vulkan add-on on Windows, or a check of the game's files,
 * which brings back the shaders Linux's game comes with. */
import { useState } from 'react';
import type { Render3dStatus } from '../../api/render3d.ts';

type NotReady = Extract<Render3dStatus, { ready: false }>;

/** What is wrong, in a sentence. `broken` is the error of a hero Dota's shaders could not draw. */
function why(status: NotReady | null, broken: string | null): string {
  if (broken) return L`Шейдеры Доты не смогли нарисовать этого героя, поэтому показан обычный вид.`;
  switch (status?.missing) {
    case 'shaders': return status.fix === 'dlc'
      ? L`Не установлена поддержка Vulkan для Доты: это бесплатное дополнение в Steam. Пока показан обычный вид.`
      : L`В папке игры нет шейдеров Vulkan. Steam вернёт их, если проверить файлы игры. Пока показан обычный вид.`;
    case 'library': return L`В папке игры не хватает файла, которым упакованы шейдеры. Steam вернёт его, если проверить файлы игры.`;
    case 'webgl': return L`Видеокарта или драйвер не дают приложению WebGL 2, без него шейдеры Доты не нарисовать. Показан обычный вид.`;
    default: return L`Сначала укажи папку Доты в настройках.`;
  }
}

export function VulkanHelp({ status, broken, onRecheck, onClose, onOff }: {
  status: NotReady | null; broken: string | null; onRecheck: () => void; onClose: () => void;
  /** turns Dota's shaders off, and with them this warning */
  onOff: () => void;
}) {
  const [asked, setAsked] = useState(false);
  const fix = broken ? null : status?.fix ?? null;
  const install = () => {
    setAsked(true);
    void window.api.render3d.install();
  };
  return (
    <div className="preview3d-vulkan-help" id="preview3dVulkanHelp" role="dialog" aria-label="Vulkan">
      <button type="button" className="btn btn-ghost btn-xs preview3d-vulkan-close" aria-label={L`Закрыть`} onClick={onClose}><span className="ms">close</span></button>
      <p>{why(status, broken)}</p>
      {broken && <small>{broken}</small>}
      <div className="preview3d-vulkan-actions">
        {fix && (
          <button type="button" className="btn btn-sm btn-primary" id="preview3dVulkanInstall" onClick={install}>
            <span className="ms">download</span>{fix === 'dlc' ? L`Установить в Steam` : L`Проверить файлы в Steam`}
          </button>
        )}
        {fix && <button type="button" className="btn btn-sm btn-ghost" id="preview3dVulkanRecheck" onClick={onRecheck}>{L`Проверить снова`}</button>}
        <button type="button" className="btn btn-sm btn-ghost" id="preview3dVulkanOff" onClick={onOff}>{L`Выключить Vulkan`}</button>
      </div>
      {fix === 'dlc' && asked && (
        <small>
          {L`Если Steam не начал загрузку, включи «Vulkan support» в свойствах Доты, на вкладке DLC.`}{' '}
          <button type="button" className="btn btn-ghost btn-xs" onClick={() => { void window.api.game.steamProperties(); }}>{L`Открыть свойства`}</button>
        </small>
      )}
    </div>
  );
}

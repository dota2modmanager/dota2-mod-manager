/* The item builder's hero in 3D, drawn by one of two renderers: Dota's own shaders, unless the player
 * turned them off with the Vulkan button, or the app's own scene. The app's scene stands in whenever
 * Dota's shaders cannot draw: the game's Vulkan shaders or WebGL 2 are missing, or a hero failed. The
 * button then says why, and how Steam can bring what is missing (VulkanHelp.tsx). */
import { useEffect, useState, type ComponentProps } from 'react';
import type { Render3dStatus } from '../../api/render3d.ts';
import { GamePreview } from './GamePreview.tsx';
import { chooseGame, gameChosen, tellWhy, toldWhy } from './game-choice.ts';
import { Preview3d } from './Preview3d.tsx';
import { VulkanHelp } from './VulkanHelp.tsx';

// what a status that could not be asked for counts as
const notReady = { ready: false, missing: 'webgl', fix: null } as const;

export function HeroPreview(props: Omit<ComponentProps<typeof Preview3d>, 'tools' | 'load' | 'waiting'>) {
  // null until the shaders were looked for; with Dota's shaders chosen nothing is drawn until then, so
  // a hero is not read twice
  const [status, setStatus] = useState<Render3dStatus | null>(null);
  const [game, setGame] = useState(gameChosen);
  // the error of the hero Dota's shaders could not draw: that hero is shown the usual way
  const [broken, setBroken] = useState<{ hero: string; text: string } | null>(null);
  const [help, setHelp] = useState(false);

  const recheck = () => {
    window.api.render3d.status().then(setStatus, () => setStatus(notReady));
  };
  useEffect(() => {
    let gone = false;
    const look = () => window.api.render3d.status().then((s) => { if (!gone) setStatus(s); }, () => { if (!gone) setStatus(notReady); });
    look();
    // back from Steam, the add-on may be there
    window.addEventListener('focus', look);
    return () => { gone = true; window.removeEventListener('focus', look); };
  }, []);

  const failed = broken?.hero === props.hero ? broken.text : null;
  // not known yet counts as ready for the button: it warns only once there is something to say
  const ready = (status?.ready ?? true) && !failed;
  // say why once by itself, when the player has not turned Dota's shaders off and Steam can help
  useEffect(() => {
    if (status && !status.ready && status.missing !== 'game' && game && !toldWhy()) { setHelp(true); tellWhy(); }
  }, [status, game]);
  useEffect(() => { if (ready) setHelp(false); }, [ready]);

  if (status === null && game) return <div className="preview3d preview3d-studio" id="preview3d" data-status="loading" />;
  const choose = (on: boolean) => { setGame(on); chooseGame(on); };
  // while Dota's shaders cannot draw, the button explains instead; turned on again, it explains first
  const swap = () => {
    if (!ready) { if (!game) choose(true); setHelp(!help || !game); return; }
    choose(!game);
  };
  const warn = game && !ready;
  const shown = status?.ready !== false || status.missing !== 'game';
  const tools = shown && (
    <span className="preview3d-vulkan">
      <button className={`btn btn-sm btn-ghost preview3d-game ${game && ready ? 'on' : ''}`} id="preview3dGame" aria-pressed={game && ready} aria-expanded={warn ? help : undefined}
        onClick={swap} title={warn ? L`Шейдеры Доты сейчас не рисуют: нажми, чтобы узнать почему` : L`Рисовать шейдерами Доты. Пока без частиц и цвета гемов`}>
        {warn && <span className="ms">warning</span>}Vulkan
      </button>
      {help && warn && (
        <VulkanHelp status={status?.ready === false ? status : null} broken={failed} onRecheck={recheck} onClose={() => setHelp(false)}
          onOff={() => { choose(false); setHelp(false); }} />
      )}
    </span>
  );
  return status?.ready && !failed && game
    ? <GamePreview hero={props.hero} slots={props.slots} sig={props.sig} onSettled={props.onSettled} tools={tools}
      onFailed={(text) => setBroken({ hero: props.hero, text })} />
    : <Preview3d {...props} tools={tools} />;
}

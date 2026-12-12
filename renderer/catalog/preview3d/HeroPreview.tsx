/* The item builder's hero in 3D, drawn by one of two renderers: the app's own scene, or Dota's
 * shaders when its Vulkan add-on is installed and the player chose them. */
import { useEffect, useState, type ComponentProps } from 'react';
import { GamePreview } from './GamePreview.tsx';
import { chooseGame, gameChosen } from './game-choice.ts';
import { Preview3d } from './Preview3d.tsx';

export function HeroPreview(props: Omit<ComponentProps<typeof Preview3d>, 'tools' | 'load' | 'waiting'>) {
  // null until the add-on was looked for, so a hero is not read twice
  const [ready, setReady] = useState<boolean | null>(gameChosen() ? null : false);
  const [game, setGame] = useState(gameChosen);
  useEffect(() => {
    let gone = false;
    window.api.render3d.ready().then((r) => { if (!gone) setReady(r); }, () => { if (!gone) setReady(false); });
    return () => { gone = true; };
  }, []);
  const swap = () => {
    setGame(!game);
    chooseGame(!game);
  };
  if (ready === null) return <div className="preview3d preview3d-studio" id="preview3d" data-status="loading" />;
  const tools = ready && (
    <button className={`btn btn-sm btn-ghost preview3d-game ${game ? 'on' : ''}`} id="preview3dGame" aria-pressed={game} onClick={swap}
      title={L`Рисовать шейдерами Доты. Пока без частиц и цвета гемов`}>Vulkan</button>
  );
  return ready && game
    ? <GamePreview hero={props.hero} slots={props.slots} sig={props.sig} onSettled={props.onSettled} tools={tools} />
    : <Preview3d {...props} tools={tools} />;
}

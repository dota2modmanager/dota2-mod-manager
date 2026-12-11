/* Which dota_<lang> folder the mods live in (crates/mm-core/src/app/settings.rs langFolderLock). By default they
 * follow the game, and a `-language` in Steam's launch options moves them into its folder at the
 * next start. Somebody who sets English there for the Workshop Tools and plays in Russian had every
 * mod moved and renumbered each time; kept here, they stay where they are. Any other language folder on
 * disk can be kept too, Minify's dota_dutch say (crates/mm-core/src/game/gamelang.rs keepable_folders). */
import { useState } from 'react';
import { state } from '../core/store.ts';
import { toast } from '../ui/toast.ts';
import { Dropdown } from '../ui/Dropdown.tsx';
import { keepModsIn } from './mod-folder.ts';
import { Row } from './parts.tsx';

const AUTO = 'auto';

export function ModFolderRow({ redraw }: { redraw: () => void }) {
  const [busy, setBusy] = useState(false);
  const lock = state.settings?.langFolderLock ?? null;
  const now = state.settings?.langSuffix || 'russian';
  // Valve's three and every other dota_* folder on disk; the kept one stays listed even if it is gone
  const found = state.settings?.modFolders ?? ['russian', 'schinese', 'koreana'];
  const folders = lock && !found.includes(lock) ? [...found, lock] : found;
  const pick = async (value: string) => {
    if (busy || (value === AUTO ? null : value) === lock) return;
    setBusy(true);
    try {
      await keepModsIn(value === AUTO ? null : value);
      toast(value === AUTO ? L`Моды снова следуют за языком игры` : L`Моды остаются в dota_${value}`);
    } catch (error) { toast(String(error), 'error'); }
    finally { setBusy(false); redraw(); }
  };
  return (
    <Row label={L`Папка модов`}
      more={L`По умолчанию моды идут в папку языка, которую читает игра, и «-language» в параметрах запуска Steam переносит их туда при запуске приложения. Выбери папку, чтобы моды оставались в ней: пока в параметрах стоит другой язык, игра их не увидит, а когда уберёшь его, они на месте. Папки других языков Доты, которые есть на диске (например dota_dutch от Minify), тоже в списке: игра читает такую папку, только пока в параметрах запуска стоит «-language» с этим языком. Папку с выдуманным именем вроде dota_123 игра не читает.`}>
      <Dropdown id="modFolderSelect" icon="folder" label={L`Папка модов`} value={lock ?? AUTO} disabled={busy}
        options={[
          { value: AUTO, label: L`Как у игры (сейчас dota_${now})` },
          ...folders.map((f) => ({ value: f, label: `dota_${f}` })),
        ]}
        onPick={(v) => { void pick(v); }} />
    </Row>
  );
}

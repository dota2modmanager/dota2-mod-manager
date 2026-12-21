/* "Game files" in Settings (3.0) and the match option rows opened from the Workshop: the two ways
 * the app puts mods into Dota, and the one switch that replaced safe mode. On means the game reads
 * the item table (the looks from the game, the builder, mods' effects); off puts gameinfo and
 * dota.signatures back byte for byte. Turning it on asks the same question the first look picked
 * asks (ui/game-files.ts), so there is one place it is explained and one place it is undone.
 *
 * The match toggles (look on everybody, default cosmetics/wards/couriers, ward rings, Dota Plus,
 * chat emoticons, stock portraits) live in Workshop windows now (renderer/studio/MatchOptionsModal.tsx)
 * so Settings stays about the app itself. */
import { useState } from 'react';
import { state } from '../core/store.ts';
import { allowItemTable, setItemTable } from '../ui/game-files.ts';
import { confirmDialog } from '../ui/dialog.ts';
import { Swap } from '../motion/Swap.tsx';
import { Toggle } from './Toggle.tsx';
import { ModFolderRow } from './ModFolderRow.tsx';
import { Row } from './parts.tsx';
import { HeroPicker } from './HeroPicker.tsx';
import { heroName } from '../ui/hero-name.ts';

export interface EveryoneModel {
  on: boolean;
  /** the heroes the user built, picked last first */
  built: { id: string; name: string }[];
  /** the heroes left alone; every other one built is dressed */
  excluded: string[];
  /** who the last build left out */
  leftOut: string[];
}

export interface StockLookModel {
  on: boolean;
  /** every hero in the game's item table */
  heroes: { id: string; name: string }[];
  /** the heroes left in their paid cosmetics */
  excluded: string[];
  /** who the last build left out */
  leftOut: string[];
}

/** The edit fell off or half-landed: a Dota update, Steam's file check, another patcher. */
function trouble(): boolean {
  const st = state.patchState;
  // the mods switched off take the edit with them on purpose
  if (!st || !state.settings?.schemaPatch || state.masterOff) return false;
  // `signable` is false where the game ships no signature list (Linux): unsigned is finished there
  return Boolean(st.stale || !st.patched || (st.signable && !st.signed) || st.foreign);
}

export function GameFilesRows() {
  // read from the settings on every draw, not kept here: a screen drawn again (a language change
  // remounts it) from a copy taken mid-switch showed the table off while it was on (2026-11-04)
  const on = Boolean(state.settings?.schemaPatch);
  const [, redraw] = useState(0);
  const [busy, setBusy] = useState(false);

  const flip = async () => {
    if (busy) return;
    setBusy(true);
    try {
      if (!on) await allowItemTable();
      else if (await confirmDialog(L`Вернуть файлы игры к оригиналу? Виды из игры и эффекты модов перестанут работать, VPK-моды останутся.`, { okLabel: L`Вернуть`, danger: false })) {
        await setItemTable(false);
      }
    } finally {
      setBusy(false); // draws again, with what setItemTable left in the settings
    }
  };

  return (
    <>
      <Row label={L`Таблица предметов`}
        hint={<Swap className="settings-state" value={on}>{on ? L`работает` : L`выключена, файлы игры как у Valve`}</Swap>}
        more={<>
          <p>{L`Приложение ставит моды двумя способами. VPK-моды кладёт в папку, которую Dota читает сама, и файлы игры не трогает. Предметы героев идут туда же. Остальные виды из игры и эффекты модов работают через таблицу предметов: ради неё приложение вписывает свою папку в gameinfo_branchspecific.gi и подписывает его в dota.signatures.`}</p>
          <p>{L`Это и есть «небезопасный режим» прошлых версий. Выключишь его, и приложение вернёт gameinfo и dota.signatures как у Valve, а VPK-моды продолжат работать.`}</p>
        </>}>
        <Toggle id="itemTableSwitch" on={on} label={L`Таблица предметов`} disabled={busy} onClick={() => { void flip(); }} />
      </Row>
      {trouble() && <div className="settings-hint warn set-warn">{L`Правку в файлах игры стёрло обновление Dota или проверка файлов Steam. Приложение впишет её заново при запуске игры кнопкой «Играть» или по кнопке «Починить приложение» ниже.`}</div>}
      <ModFolderRow redraw={() => redraw((n) => n + 1)} />
    </>
  );
}

/** Hero look options opened from the Workshop's "Вид героев у всех" tile. */
export function MatchLooksRows({ tableOn, everyone, onEveryone, onHero, stockLook, onStockLook, onStockLookHero, stock, onStock }: {
  tableOn: boolean;
  everyone: EveryoneModel; onEveryone: () => void; onHero: (id: string) => void;
  stockLook: StockLookModel; onStockLook: () => void; onStockLookHero: (id: string) => void;
  /** hero portraits as Valve drew them, whatever arcana or persona the builder put on */
  stock: boolean; onStock: () => void;
}) {
  const everyoneLabel = L`Мой вид на всех, кто играет этим героем`;
  const stockLookLabel = L`Стандартная косметика у всех`;
  return (
    <>
      <Row label={everyoneLabel}
        hint={L`Кто бы ни играл героем, которого ты собрал в конструкторе, союзник или враг, у тебя на экране он будет в твоих предметах. Видишь это только ты.`}>
        <Toggle id="everyoneToggle" on={everyone.on} label={everyoneLabel} disabled={!tableOn} onClick={onEveryone} />
      </Row>
      {tableOn && everyone.on && everyone.built.length > 0 && (
        <ExcludedHeroes
          heroes={everyone.built}
          excluded={everyone.excluded}
          leftOut={everyone.leftOut}
          label={L`Кроме героев`}
          hint={L`Все собранные герои, начиная с тех, что ты собирал последними, сколько выдержит игра. Исключи тех, кто не нужен.`}
          idPrefix="everyoneHero"
          onHero={onHero}
        />
      )}
      <Row label={stockLookLabel}
        hint={L`Только у тебя: все герои в стандартных предметах. Персоны и арканы, меняющие героя, не трогаются.`}>
        <Toggle id="stockLookToggle" on={stockLook.on} label={stockLookLabel} onClick={onStockLook} />
      </Row>
      {stockLook.on && stockLook.heroes.length > 0 && (
        <ExcludedHeroes
          heroes={stockLook.heroes}
          excluded={stockLook.excluded}
          leftOut={stockLook.leftOut}
          label={L`Оставить косметику у героев`}
          idPrefix="stockLookHero"
          onHero={onStockLookHero}
        />
      )}
      <Row label={L`Обычные портреты героев`}
        hint={L`Аркана или личность в конструкторе меняет портрет героя в сетке выбора, на верхней панели и в таблице счёта. Включи, и портреты останутся как у Valve, а сам образ в матче не изменится.`}>
        <Toggle id="stockPortraitsToggle" on={stock} label={L`Обычные портреты героев`} onClick={onStock} />
      </Row>
    </>
  );
}

/** Ward and courier options opened from the Workshop's "Варды и курьеры" tile. */
export function MatchWardsRows({ tableOn, stockWards, onStockWards, stockCouriers, onStockCouriers, wardRings, onWardRings }: {
  tableOn: boolean;
  stockWards: boolean; onStockWards: () => void;
  stockCouriers: boolean; onStockCouriers: () => void;
  wardRings: boolean; onWardRings: () => void;
}) {
  const stockWardsLabel = L`Стандартные варды у всех`;
  const stockCouriersLabel = L`Стандартный курьер у всех`;
  const wardRingsLabel = L`Кольца обзора у вардов`;
  return (
    <>
      <Row label={stockWardsLabel}
        hint={L`Только у тебя: каждый вард как обычный, той же модели и размера, без эффектов.`}>
        <Toggle id="stockWardsToggle" on={stockWards} label={stockWardsLabel} disabled={!tableOn} onClick={onStockWards} />
      </Row>
      <Row label={stockCouriersLabel}
        hint={L`Только у тебя: каждый курьер как ослик по умолчанию, без эффектов.`}>
        <Toggle id="stockCouriersToggle" on={stockCouriers} label={stockCouriersLabel} disabled={!tableOn} onClick={onStockCouriers} />
      </Row>
      <Row label={wardRingsLabel}
        hint={L`Жёлтое кольцо - обзор Observer (1600), синее - где Sentry видит невидимых (1050). Видно у всех вардов, которые ты видишь.`}>
        <Toggle id="wardRingsToggle" on={wardRings} label={wardRingsLabel} onClick={onWardRings} />
      </Row>
    </>
  );
}

/** Dota Plus and chat options opened from the Workshop's "Dota Plus и чат" tile. */
export function MatchPlusRows({ forceDotaPlus, onForceDotaPlus, allEmoticons, onAllEmoticons }: {
  forceDotaPlus: boolean; onForceDotaPlus: () => void;
  allEmoticons: boolean; onAllEmoticons: () => void;
}) {
  const forceDotaPlusLabel = L`Dota Plus принудительно`;
  const allEmoticonsLabel = L`Все смайлики в чате`;
  return (
    <>
      <Row label={forceDotaPlusLabel}
        hint={L`Игра показывает всё, что открывает Dota Plus, как при подписке. Приложение прописывает это в gameinfo.gi игры при каждом запуске. Заработает после перезапуска Dota.`}>
        <Toggle id="forceDotaPlusToggle" on={forceDotaPlus} label={forceDotaPlusLabel} onClick={onForceDotaPlus} />
      </Row>
      <Row label={allEmoticonsLabel}
        hint={L`Любой смайлик в чате, а не только твои. Приложение прописывает это в gameinfo.gi игры при каждом запуске. Заработает после перезапуска Dota.`}>
        <Toggle id="allEmoticonsToggle" on={allEmoticons} label={allEmoticonsLabel} onClick={onAllEmoticons} />
      </Row>
    </>
  );
}

/** Heroes excluded from a look-on-everyone setting, plus who the last build could not fit. */
function ExcludedHeroes({ heroes, excluded, leftOut, label, hint, idPrefix, onHero }: {
  heroes: { id: string; name: string }[];
  excluded: string[];
  leftOut: string[];
  label: string;
  hint?: string;
  idPrefix: string;
  onHero: (id: string) => void;
}) {
  const names = new Map(heroes.map((h) => [h.id, heroName(h.name)]));
  const leftNames = leftOut.map((id) => names.get(id) ?? id);
  // a library of a hundred heroes leaves out dozens: the first few, and how many more
  const left = leftNames.length > 10 ? `${leftNames.slice(0, 10).join(', ')} ${L`и ещё ${leftNames.length - 10}`}` : leftNames.join(', ');
  return (
    <>
      {/* a hundred heroes is a hundred chips: only the excluded ones are drawn, the rest are typed */}
      <Row sub label={label} hint={hint}>
        <HeroPicker built={heroes} chosen={excluded} names={names} idPrefix={idPrefix} onPick={onHero} />
      </Row>
      {excluded.length > 0 && (
        <div className="settings-heroes" role="group" aria-label={label}>
          {excluded.map((id) => (
            <button key={id} className="fchip" data-hero={id} aria-label={L`Вернуть ${names.get(id) ?? id}`} onClick={() => onHero(id)}>
              {names.get(id) ?? id}<span className="ms">close</span>
            </button>
          ))}
        </div>
      )}
      {leftNames.length > 0 && (
        <div className="settings-hint warn set-warn" role="status">
          {L`Не поместились, иначе игра начала бы показывать чужие модели: ${left}. Исключи тех, кто не нужен, чтобы освободить место.`}
        </div>
      )}
    </>
  );
}

/* Workshop modal for the three "Матч" tiles (views/studio-options.ts): reuses the toggle rows from
 * settings/GameFilesBlock.tsx and points to Settings when a window's toggles need the item table. */
import { MatchLooksRows, MatchPlusRows, MatchWardsRows } from '../settings/GameFilesBlock.tsx';
import { needsItemTable, type MatchOptionKind, type MatchOptionsModel } from './match-options.ts';

export interface MatchOptionsActions {
  close: () => void;
  openSettings: () => void;
  everyone: () => void;
  everyoneHero: (id: string) => void;
  stockLook: () => void;
  stockLookHero: (id: string) => void;
  stockPortraits: () => void;
  stockWards: () => void;
  stockCouriers: () => void;
  wardRings: () => void;
  forceDotaPlus: () => void;
  allEmoticons: () => void;
}

function heading(kind: MatchOptionKind): { title: string; sub: string } {
  if (kind === 'match-looks') {
    return {
      title: L`Вид героев у всех`,
      sub: L`Твой вид на всех, кто играет твоим героем, стандартная косметика у всех и обычные портреты.`,
    };
  }
  if (kind === 'match-wards') {
    return {
      title: L`Варды и курьеры`,
      sub: L`Обычные варды и курьер у всех, кольца обзора вардов.`,
    };
  }
  return {
    title: L`Dota Plus и чат`,
    sub: L`Всё из Dota Plus без подписки и любые смайлики в чате.`,
  };
}

export function MatchOptionsModal({ m, actions }: { m: MatchOptionsModel; actions: MatchOptionsActions }) {
  const head = heading(m.kind);
  return (
    <div className="modal-body studio-opts" data-studio-modal={m.kind}>
      <div className="modal-title-row">
        <div className="modal-title">{head.title}</div>
        <button className="modal-close" id="modalCloseBtn" aria-label={L`Закрыть`} onClick={actions.close}>
          <span className="ms">close</span>
        </button>
      </div>
      <div className="modal-sub"><span>{head.sub}</span></div>
      {needsItemTable(m.kind) && !m.tableOn && (
        <div className="studio-opts-note" id="itemTableNeededNote">
          <span>{m.kind === 'match-looks'
            ? L`«Мой вид на всех» работает только с таблицей предметов: включи её в Настройках`
            : L`Нужна таблица предметов: включи её в Настройках`}</span>
          <button type="button" className="btn btn-sm btn-primary" id="openItemTableSettingsBtn" onClick={actions.openSettings}>
            {L`Открыть настройки`}
          </button>
        </div>
      )}
      <div className="studio-opts-rows">
        {m.kind === 'match-looks' && (
          <MatchLooksRows
            tableOn={m.tableOn}
            everyone={m.everyone} onEveryone={actions.everyone} onHero={actions.everyoneHero}
            stockLook={m.stockLook} onStockLook={actions.stockLook} onStockLookHero={actions.stockLookHero}
            stock={m.stockPortraits} onStock={actions.stockPortraits}
          />
        )}
        {m.kind === 'match-wards' && (
          <MatchWardsRows
            tableOn={m.tableOn}
            stockWards={m.stockWards} onStockWards={actions.stockWards}
            stockCouriers={m.stockCouriers} onStockCouriers={actions.stockCouriers}
            wardRings={m.wardRings} onWardRings={actions.wardRings}
          />
        )}
        {m.kind === 'match-plus' && (
          <MatchPlusRows
            forceDotaPlus={m.forceDotaPlus} onForceDotaPlus={actions.forceDotaPlus}
            allEmoticons={m.allEmoticons} onAllEmoticons={actions.allEmoticons}
          />
        )}
      </div>
    </div>
  );
}

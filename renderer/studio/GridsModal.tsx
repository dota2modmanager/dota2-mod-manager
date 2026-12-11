/* Workshop modal for hero grids (views/studio-options.ts): reuses GridRows from settings/GridBlock.tsx
 * directly in the overlay instead of jumping to Settings. */
import type { GridState } from '../api/app.ts';
import { GridRows } from '../settings/GridBlock.tsx';

export function GridsModal({ initial, onClose, onChange }: {
  initial?: GridState | null;
  onClose: () => void;
  onChange?: (st: GridState) => void;
}) {
  return (
    <div className="modal-body studio-opts" data-studio-modal="grids">
      <div className="modal-title-row">
        <div className="modal-title">{L`Сетки героев`}</div>
        <button className="modal-close" id="modalCloseBtn" aria-label={L`Закрыть`} onClick={onClose}>
          <span className="ms">close</span>
        </button>
      </div>
      <div className="modal-sub"><span>{L`Герои по проценту побед, по атрибутам и по частоте пиков этого патча, прямо в выборе героя.`}</span></div>
      <div className="studio-opts-rows">
        <GridRows initial={initial} onChange={onChange} />
      </div>
    </div>
  );
}

/* A draft that updates a mod already in the catalog (d.replaces set), drawn instead of the
 * five-step DraftWizard.tsx: the name, the category, the credits and the tags are the catalog's
 * already, so all an update needs is a new VPK and a new picture. On the left the mod as the catalog
 * lists it now, on the right the three things to do, numbered.
 *
 * The catalog takes an update as one file in place of the mod (creator_upload.rs sends mode=update
 * and refuses more than one style), and it wants a fresh preview with it every time. Readiness is the
 * core's own, d.missing and d.problems, as everywhere in this window. */
import type { ReactNode } from 'react';
import { Picture } from '../ui/Picture.tsx';
import { Dropdown } from '../ui/Dropdown.tsx';
import type { CreatorActions, CreatorModel, PublishedMod } from './CreatorModal.tsx';
import type { CreatorDraft } from '../api/creator.ts';

function Block({ n, done, title, children }: { n: number; done: boolean; title: string; children: ReactNode }) {
  return (
    <section className={`creator-upd-block${done ? ' done' : ''}`}>
      <div className="creator-upd-head">
        <span className="creator-step-dot">{done ? <span className="ms">check</span> : n}</span>
        <h3 className="creator-step-title">{title}</h3>
      </div>
      {children}
    </section>
  );
}

/** Why the send button is off, in words, or null when it is on. */
function blocked(d: CreatorDraft, m: CreatorModel): string | null {
  if (!m.uploader) return L`В этой сборке нет ключа загрузки в каталог`;
  if (!m.consent.accepted) return L`Сначала прими условия загрузки`;
  if (d.missing.length || d.problems.length) return L`Сначала прикрепи то, чего не хватает`;
  return null;
}

export function UpdatePanel({ d, m, target, actions }: { d: CreatorDraft; m: CreatorModel; target: PublishedMod | null; actions: CreatorActions }) {
  const style = d.styles[0];
  const hasVpk = !!style?.vpk;
  const hasPic = !!style?.picture;
  const ready = !d.missing.length && !d.problems.length;
  const why = blocked(d, m);
  const name = target?.name || d.replaces?.name || d.name;
  const needsHero = m.heroCats.includes(d.category) && !d.hero;
  return (
    <div className="creator-grid creator-upd">
      <aside className="creator-side">
        {/* the mod as the catalog lists it today: this is what the update replaces */}
        <div className="creator-card" aria-label={L`Сейчас в каталоге`}>
          {target?.preview ? <Picture url={target.preview} cls="creator-card-pic" fallback="image" lazy={false} /> : <div className="creator-card-pic"><span className="ms">image</span></div>}
          <div className="creator-card-name">{name}</div>
          <div className="creator-card-meta">
            <span className="text-meta">{target?.categoryLabel || m.categories.find((c) => c.value === d.category)?.label || d.category}</span>
            {target?.date && <span className="text-meta">{target.date}</span>}
          </div>
        </div>
        <div className="modal-note">{L`Сейчас в каталоге. Обновление заменит этот мод под тем же названием, когда его примут.`}</div>
        {target && target.styles > 1 && (
          <div className="creator-check"><div className="creator-check-row"><span className="ms">info</span>
            <span>{L`Каталог принимает обновление одним файлом: он заменит основной стиль`}</span></div></div>
        )}
        {target && (
          <button className="btn btn-ghost btn-sm" onClick={() => actions.openInCatalog(target.key)}>
            <span className="ms">open_in_new</span>{L`Открыть в каталоге`}</button>
        )}
        <button className="btn btn-ghost btn-sm creator-delete" id="creatorDeleteBtn" disabled={m.busy} onClick={() => actions.remove(d.id)}>
          <span className="ms">delete</span>{L`Удалить черновик`}</button>
      </aside>

      <div className="creator-wizard creator-upd-steps">
        <Block n={1} done={hasVpk} title={L`Новый VPK`}>
          <button type="button" className={`creator-drop${hasVpk ? ' done' : ''}`} id="creatorUpdVpk" disabled={m.busy} onClick={() => actions.attach(d.id, 0, 'vpk')}>
            <span className="ms creator-drop-icon">{hasVpk ? 'task' : 'upload_file'}</span>
            <span className="creator-drop-title">{hasVpk ? L`VPK выбран` : L`Выбрать VPK`}</span>
            <span className="creator-drop-sub">{hasVpk ? L`Нажми, чтобы заменить` : L`Файл .vpk новой версии мода`}</span>
          </button>
        </Block>
        <Block n={2} done={hasPic} title={L`Картинка`}>
          <button type="button" className={`creator-drop creator-drop-pic${hasPic ? ' done' : ''}`} id="creatorUpdPic" disabled={m.busy} onClick={() => actions.attach(d.id, 0, 'picture')}>
            {d.pictures[0] ? <img src={d.pictures[0]} alt="" /> : <span className="ms creator-drop-icon">{hasPic ? 'image' : 'add_photo_alternate'}</span>}
            <span className="creator-drop-title">{hasPic ? L`Превью выбрано` : L`Выбрать превью`}</span>
            <span className="creator-drop-sub">{/* the upload refuses a clip as the preview (creator.rs ready_styles); a GIF gives its first frame */}
            {L`PNG, JPG, WebP или GIF (первый кадр). Видео каталог не примет`}</span>
          </button>
          <p className="creator-step-desc">{L`Каталог берёт новое превью с каждым обновлением: покажи, как мод выглядит теперь.`}</p>
        </Block>
        <Block n={3} done={false} title={L`Отправка`}>
          {needsHero && m.heroes.length > 0 && (
            <Dropdown id="creatorUpdHero" icon="person" label={L`Герой`} value={d.hero} first={L`Выбери героя`}
              options={m.heroes.map((hero) => ({ value: hero, label: hero }))} onPick={(hero) => actions.change(d.id, { hero })} />
          )}
          <div className={`creator-check${ready ? ' ok' : ''}`}>
            {ready
              ? <div className="creator-check-row"><span className="ms">verified</span><span>{L`Готов к отправке`}</span></div>
              : (
                <>
                  {d.missing.length > 0 && <div className="creator-check-row"><span className="ms">info</span><span>{L`Не хватает: ${d.missing.join(', ')}`}</span></div>}
                  {d.problems.length > 0 && <div className="creator-check-row"><span className="ms">rule</span><span>{L`Для каталога нужно: ${d.problems.join(', ')}`}</span></div>}
                </>
              )}
          </div>
          <div className="creator-send">
            <button className="btn btn-primary" id="creatorUploadBtn" disabled={m.busy || !!why} title={why || undefined} onClick={() => actions.upload(d.id)}>
              <span className="ms">cloud_upload</span>{L`Отправить обновление`}</button>
          </div>
          {why && <p className="text-meta creator-hint"><span className="ms">info</span>{why}</p>}
        </Block>
      </div>
    </div>
  );
}

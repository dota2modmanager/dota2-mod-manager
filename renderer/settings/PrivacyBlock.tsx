/* Settings → Privacy: the usage statistics (crates/mm-core/src/app/telemetry.rs) and the download
 * count, side by side, because they are the two things the app reports. Each switch says what goes
 * in the words of the thing itself; "Show what is sent" opens the exact JSON. */
import { useState } from 'react';
import { state } from '../core/store.ts';
import { toast } from '../ui/toast.ts';
import { confirmDialog } from '../ui/dialog.ts';
import { showPing } from '../ui/telemetry.ts';
import { Toggle } from './Toggle.tsx';
import { Row } from './parts.tsx';

export function PrivacyRows({ countDownloads, onCountDownloads }: { countDownloads: boolean; onCountDownloads: () => void }) {
  const [on, setOn] = useState(state.settings?.telemetry !== false);
  const [autoCrash, setAutoCrash] = useState(state.settings?.crashAutoSend !== false);
  const flipCrash = async () => {
    state.settings = await window.api.settings.set('crashAutoSend', !autoCrash);
    setAutoCrash(state.settings?.crashAutoSend !== false);
  };
  const label = L`Анонимная статистика`;
  const flip = async () => {
    state.settings = await window.api.settings.set('telemetry', !on);
    setOn(state.settings?.telemetry !== false);
  };
  const newId = async () => {
    if (!await confirmDialog(L`Сменить номер установки? Всё, что уже отправлено, больше нельзя будет связать с этим компьютером.`, { okLabel: L`Сменить`, danger: false })) return;
    await window.api.telemetry.newId();
    toast(L`Номер установки сменён`);
  };
  return (
    <>
      <Row id="telemetryRow" label={label}
        hint={L`Раз в день: версия, система, язык, сколько модов и какие из каталога, какими функциями пользовались. Без имени, Discord ID, путей и названий твоих модов.`}>
        <Toggle id="telemetryToggle" on={on} label={label} onClick={() => { void flip(); }} />
      </Row>
      <Row label={L`Что отправляется`} hint={L`Ровно тот JSON, который уйдёт следующим.`}>
        <button className="btn btn-sm" id="telemetryShowBtn" onClick={() => { void showPing(); }}><span className="ms">data_object</span>{L`Показать`}</button>
      </Row>
      <Row label={L`Номер установки`} hint={L`Случайный, ни к чему не привязан. Новый номер отвязывает всё, что уже отправлено.`}>
        <button className="btn btn-sm" id="telemetryNewIdBtn" onClick={() => { void newId(); }}><span className="ms">autorenew</span>{L`Сменить`}</button>
      </Row>
      <Row label={L`Отчёты о падениях без вопроса`}
        hint={L`Если приложение упадёт, при следующем запуске уйдёт короткий отчёт: текст ошибки, версия, система, моды из каталога и конец журнала без путей к твоей папке. Выключишь - будем спрашивать.`}>
        <Toggle id="crashAutoSendToggle" on={autoCrash} label={L`Отчёты о падениях без вопроса`} onClick={() => { void flipCrash(); }} />
      </Row>
      <Row label={L`Считать мои скачивания`}
        hint={L`Когда ставишь мод из каталога, приложение сообщает счётчику каталога его название, и больше ничего. Из этого счётчика и цифры скачиваний на карточках.`}>
        <Toggle id="countDownloadsToggle" on={countDownloads} label={L`Считать мои скачивания`} onClick={onCountDownloads} />
      </Row>
    </>
  );
}

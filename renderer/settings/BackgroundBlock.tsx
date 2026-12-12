/* "Работа в фоне" in Settings (crates/mm-core/src/app/tray.rs): start with Windows and hide in the tray on close, so
 * the app is there to put the game back when a Dota update lands. Read from the settings on every
 * draw; the switch writes at once, and main moves the tray and the sign-in entry with it. */
import { useState } from 'react';
import { state } from '../core/store.ts';
import { Toggle } from './Toggle.tsx';
import { Row } from './parts.tsx';
import { setRunInBackground } from './background.ts';

export function BackgroundRow() {
  const on = state.settings?.runInBackground !== false;
  const [busy, setBusy] = useState(false);
  const flip = async () => {
    if (busy) return;
    setBusy(true);
    try {
      state.settings = await setRunInBackground(!on);
    } finally {
      setBusy(false);
    }
  };
  // macOS has a menu bar where Windows has a tray, and opens apps at login (src-tauri/src/window.rs sets the flag)
  const mac = document.documentElement.dataset.platform === 'macos';
  const label = mac ? L`Открывать при входе в систему и прятать в строку меню` : L`Запускать вместе с Windows и сворачивать в трей`;
  return (
    <Row id="backgroundBlock" label={label}
      more={mac ? L`Когда Дота обновляется, приложение возвращает моды и таблицу предметов на место, но только пока оно запущено. Если обновление пришло при закрытом приложении, игра из Steam может выдать ошибку или запуститься без модов. С этой настройкой приложение открывается без окна при входе в macOS, а красная кнопка прячет его в строку меню: оттуда оно следит за обновлениями и за вылетами после «Играть». Выйти совсем можно из меню его значка в строке меню.` : L`Когда Дота обновляется, приложение возвращает моды и таблицу предметов на место, но только пока оно запущено. Если обновление пришло при закрытом приложении, игра из Steam может выдать ошибку или запуститься без модов. С этой настройкой приложение стартует вместе с Windows без окна, а крестик прячет его в трей: оттуда оно следит за обновлениями и за вылетами после «Играть». Выйти совсем можно правым кликом по значку в трее.`}>
      <Toggle id="backgroundToggle" on={on} label={label} disabled={busy} onClick={() => { void flip(); }} />
    </Row>
  );
}

/* Whether the player has the hero preview drawn by Dota's own shaders. This window's, kept between starts. */
const CHOICE = 'preview3dGame';

export const gameChosen = (): boolean => { try { return localStorage.getItem(CHOICE) === '1'; } catch { return false; } };

export const chooseGame = (on: boolean): void => {
  try { localStorage.setItem(CHOICE, on ? '1' : '0'); } catch { /* private storage: chosen for this run only */ }
};

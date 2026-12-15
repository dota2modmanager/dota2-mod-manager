/* Whether the player has the hero preview drawn by Dota's own shaders: on unless they turned it off.
 * This window's, kept between starts. */
const CHOICE = 'preview3dGame';
/** Set once the player has seen why Dota's shaders could not be used, so it is not put up every time. */
const TOLD = 'preview3dGameTold';

const read = (key: string): string | null => { try { return localStorage.getItem(key); } catch { return null; } };
const write = (key: string, value: string): void => {
  try { localStorage.setItem(key, value); } catch { /* private storage: for this run only */ }
};

export const gameChosen = (): boolean => read(CHOICE) !== '0';

export const chooseGame = (on: boolean): void => write(CHOICE, on ? '1' : '0');

export const toldWhy = (): boolean => read(TOLD) === '1';

export const tellWhy = (): void => write(TOLD, '1');

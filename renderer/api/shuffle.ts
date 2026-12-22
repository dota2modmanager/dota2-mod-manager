/* The shuffle as the window asks for it (src/ipc-shuffle.ts). */

/** The lists by group (`slot:courier`), and why ReShuffle cannot be pressed now, if it cannot. */
export interface ShuffleState {
  groups: Record<string, { ids: string[]; on: boolean }>;
  refusal: string | null;
}

/** An answer to a change: the lists as they are after it, and for a roll how many groups got another look, or that its build was cancelled. */
type Changed = { ok?: true; error?: string; rolled?: number; cancelled?: true } & Partial<ShuffleState>;

export interface ShuffleApi {
  state: () => Promise<ShuffleState>;
  member: (group: string, ids: string | string[], member: boolean) => Promise<Changed>;
  /** `all` is Shuffle all: these looks into the list with the switch on, and one of them on a group with nothing equipped */
  setSwitch: (group: string, on: boolean, all?: string[]) => Promise<Changed>;
  roll: (group?: string) => Promise<Changed>;
  /** other looks were put on; 'lists': read the lists again; 'refusal': a build started or ended, which is when ReShuffle greys and comes back */
  onChanged: (cb: (what?: 'lists' | 'refusal') => void) => void;
}

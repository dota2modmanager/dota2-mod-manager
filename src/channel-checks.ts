/* The building blocks of the channels' argument checks (src/channel-args.ts, src/channel-cloud-args.ts):
 * each is a function of the value that says why it does not fit, or null when it does.
 */

/** Why a value does not fit, or null when it does. */
export type Check = (v: unknown) => string | null;

/** A refusal that says what was expected. */
export const fail = (what: string) => `expected ${what}`;

/** A string of min-max UTF-16 units. */
export const str = (max: number, min = 0): Check => (v) =>
  typeof v === 'string' && v.length >= min && v.length <= max ? null : fail(`a string of ${min}-${max} characters`);
/** true or false. */
export const bool: Check = (v) => (typeof v === 'boolean' ? null : fail('true or false'));
/** A finite number from min to max. */
export const num = (min: number, max: number): Check => (v) =>
  typeof v === 'number' && Number.isFinite(v) && v >= min && v <= max ? null : fail(`a number from ${min} to ${max}`);
/** One of these values exactly. */
export const oneOf = (...allowed: unknown[]): Check => (v) => (allowed.includes(v) ? null : fail(`one of ${allowed.join(', ')}`));
/** Nothing, or what the check takes. */
export const optional = (c: Check): Check => (v) => (v === undefined || v === null ? null : c(v));
/** What any of these checks takes. */
export const either = (...cs: Check[]): Check => (v) => (cs.some((c) => c(v) === null) ? null : cs.map((c) => c(v)).join(' or '));
/** A list of at most max items, each checked. */
export const list = (of: Check, max: number): Check => (v) => {
  if (!Array.isArray(v)) return fail('a list');
  if (v.length > max) return fail(`at most ${max} items`);
  for (let i = 0; i < v.length; i++) {
    const bad = of(v[i]);
    if (bad) return `item ${i}: ${bad}`;
  }
  return null;
};
/** A plain object with these keys and no others; a key whose check allows undefined may be missing. */
export const shape = (fields: Record<string, Check>): Check => (v) => {
  if (!v || typeof v !== 'object' || Array.isArray(v)) return fail('an object');
  for (const key of Object.keys(v)) if (!(key in fields)) return `unexpected key ${key}`;
  for (const [key, c] of Object.entries(fields)) {
    const bad = c((v as Record<string, unknown>)[key]);
    if (bad) return `${key}: ${bad}`;
  }
  return null;
};
/** Bytes (an ArrayBuffer or a view), at most max. */
export const bytes = (max: number): Check => (v) => {
  const size = v instanceof ArrayBuffer ? v.byteLength : ArrayBuffer.isView(v) ? v.byteLength : -1;
  return size >= 0 && size <= max ? null : fail(`bytes, at most ${max}`);
};
/** Anything JSON can say, up to a size: the window's own layout notes. */
/** An object by hero id (a lowercase game name), at most 300 of them, each value checked. */
export const byHero = (of: Check): Check => (v) => {
  if (!v || typeof v !== 'object' || Array.isArray(v)) return fail('an object');
  const entries = Object.entries(v);
  if (entries.length > 300) return fail('at most 300 heroes');
  for (const [hero, value] of entries) {
    if (!/^[a-z0-9_]{1,64}$/.test(hero)) return `hero ${hero.slice(0, 60)}: expected a hero id`;
    const bad = of(value);
    if (bad) return `${hero}: ${bad}`;
  }
  return null;
};
/** Anything JSON can say, up to a size. */
export const json = (max: number): Check => (v) => {
  try {
    const text = JSON.stringify(v);
    return text !== undefined && text.length <= max ? null : fail(`JSON of at most ${max} characters`);
  } catch { return fail('JSON'); }
};

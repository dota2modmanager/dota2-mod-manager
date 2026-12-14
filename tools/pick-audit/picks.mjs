/**
 * The picks the audit builds (tools/pick-audit.mjs), as the library records the window writes for
 * them (src/schema-cosmetics.ts pickCosmetic): slot, item, and the style as an effect "style-N".
 *
 * - every item of every slot the builder offers a hero, in each of its styles, alone;
 * - a persona's own items with the persona picked, as the window only offers them then;
 * - an arcana with a base (src/arcana-bases.ts), in each style a base is for, with each item of the
 *   hero for a slot whose stock path the base has a file at: a base goes on only with its arcana,
 *   and its files and the pick's meet there. Planetfall's Weapon and Bracers under Planetfall's
 *   base were the stock totem and bracers in game (2026-12-14).
 */

/**
 * @typedef {{ id: string, name: string, categoryId: string, files: never[], enabled: boolean, slot: string, itemId: string, effectId?: string }} PickRecord
 * @typedef {{ key: string, hero: string, focus: PickRecord, records: PickRecord[], context: string | null, combo?: true, name?: string, style?: number }} AuditPick
 */

/**
 * A library record of the item builder, as the window writes it.
 * @param {string} slot  @param {string | number} itemId  @param {number} [style]
 * @returns {PickRecord}
 */
export function pickRecord(slot, itemId, style = 0) {
  return {
    id: `audit:${slot}:${itemId}:${style}`, name: `audit:${slot}:${itemId}:${style}`, categoryId: 'cosmetic', files: [], enabled: true,
    slot, itemId: String(itemId), ...(style > 0 ? { effectId: `style-${style}` } : {}),
  };
}

/** The styles a pick is built in: each the builder offers, or the first alone. @param {{ styles?: string[] }} option */
const stylesOf = (option) => (option.styles?.length > 1 ? option.styles.map((_, i) => i) : [0]);

/**
 * Every pick to build.
 * @param {import('../../src/item-builder-slots.ts').ItemSlot[]} slots  the builder's offer (itemSlots)
 * @param {object} o
 * @param {readonly import('../../src/arcana-bases.ts').ArcanaBase[]} o.bases  the arcana bases
 * @param {(id: string) => Set<string> | null} o.basePaths  the compiled paths a base has files at, null when it is not here
 * @param {(itemId: string) => string | null} o.stockPath  the compiled model path of a stock item
 * @param {(hero: string) => boolean} [o.hero]  which heroes to build
 * @param {(itemId: string) => boolean} [o.item]  which items to build (the arcanas of a combination go in anyway)
 * @param {boolean} [o.combos]  the arcanas with each item over their base
 * @returns {AuditPick[]}
 */
export function auditPicks(slots, { bases, basePaths, stockPath, hero = () => true, item = () => true, combos = true }) {
  const out = [];
  const slotOf = (h, id) => slots.find((s) => s.heroIds.includes(h) && s.options.some((o) => o.id === id));
  for (const s of slots) {
    const h = s.heroIds[0];
    if (!s.heroIds.some(hero)) continue;
    // a persona's own slot is offered with the persona on: its first persona with a base
    const selector = s.persona?.part ? slots.find((x) => x.persona && !x.persona.part && x.heroIds.includes(h)) : null;
    const persona = selector?.options.find((o) => bases.some((b) => b.persona && b.item === o.id));
    if (s.persona?.part && !persona) continue;
    for (const o of s.options) {
      if (!item(o.id)) continue;
      for (const style of stylesOf(o)) {
        const focus = pickRecord(s.slot, o.id, style);
        const records = persona ? [pickRecord(selector.slot, persona.id), focus] : [focus];
        out.push({ key: `${s.slot}:${o.id}:${style}${persona ? `+${persona.id}` : ''}`, hero: h, focus, records, context: persona ? `${persona.name} on` : null });
      }
    }
  }
  if (!combos) return out;
  for (const b of bases) {
    if (b.persona || !hero(b.hero)) continue;
    const paths = basePaths(b.id);
    const at = slotOf(b.hero, b.item);
    if (!paths || !at) continue;
    const arcana = at.options.find((o) => o.id === b.item);
    for (const style of b.styles ?? stylesOf(arcana)) {
      const worn = pickRecord(at.slot, b.item, style);
      for (const s of slots) {
        if (s === at || s.persona || s.abilityFx || !s.heroIds.includes(b.hero)) continue;
        const under = stockPath(s.targetId);
        for (const o of s.options) {
          if (!item(o.id) || !(b.parts.includes(o.id) || (under && paths.has(under)))) continue;
          // in its first style, and in the arcana's where it has as many: an arcana's pieces come in its styles
          for (const st of new Set([0, ...(style > 0 && (o.styles?.length ?? 0) > style ? [style] : [])])) {
            const focus = pickRecord(s.slot, o.id, st);
            out.push({ key: `${b.id}:${style}:${s.slot}:${o.id}:${st}`, hero: b.hero, focus, records: [worn, focus], combo: true, context: `${arcana.name}${style ? ` style ${style}` : ''} (base ${b.id})` });
          }
        }
      }
    }
  }
  return out;
}

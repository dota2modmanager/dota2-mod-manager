/* What a `.vcs` file says about its shader besides the code: the switches and which of them need
 * each other, the variables, and where each variant keeps them (main's mm-render tables.rs). */
import { numberOf, type Kv3Block, type Kv3Node } from './kv3.ts';

/** Reading numbers and strings out of one KV3 object. */
export class Fields {
  /** The block the node is in. */
  readonly kv: Kv3Block;
  /** The object read. */
  readonly node: Kv3Node;
  constructor(kv: Kv3Block, node: Kv3Node) { this.kv = kv; this.node = node; }

  private get(name: string): Kv3Node | undefined {
    return this.node.kind === 'object' ? this.node.members.get(name) : undefined;
  }

  /** The items of a list member; throws where there is none. */
  list(name: string): Fields[] {
    const n = this.get(name);
    if (!n) throw new Error(`no ${name}`);
    return (n.kind === 'array' ? n.items : []).map((node) => new Fields(this.kv, node));
  }

  /** An object member, or undefined. */
  child(name: string): Fields | undefined {
    const n = this.get(name);
    return n && new Fields(this.kv, n);
  }

  /** A number member, truncated toward zero; throws where there is none. */
  number(name: string): number {
    const v = this.numberOf(this.get(name));
    if (v === undefined) throw new Error(`no ${name}`);
    return Math.trunc(v);
  }

  /** A list of numbers, empty where there is no such list. */
  floats(name: string): number[] {
    const n = this.get(name);
    if (n?.kind !== 'array') return [];
    return n.items.map((x) => this.numberOf(x)).filter((v): v is number => v !== undefined);
  }

  /** floats, each truncated toward zero. */
  numbers(name: string): number[] {
    return this.floats(name).map(Math.trunc);
  }

  /** A string member, '' where there is none. */
  text(name: string): string {
    const n = this.get(name);
    return n?.kind === 'string' ? n.value : '';
  }

  /** This node as a string, '' if it is not one. */
  asText(): string {
    return this.node.kind === 'string' ? this.node.value : '';
  }

  /** A blob member with bytes in it. */
  blob(name: string): Buffer | undefined {
    const n = this.get(name);
    return n?.kind === 'blob' && n.data.length ? n.data : undefined;
  }

  private numberOf(n: Kv3Node | undefined): number | undefined {
    if (n?.kind === 'number') return numberOf(this.kv, n);
    if (n?.kind === 'other' && n.value !== undefined) return n.value;
    return undefined;
  }
}

/** One switch: its name, the values it was compiled for and its weight in the variant's number. */
export interface Combo {
  name: string;
  min: number;
  max: number;
  weight: number;
  /** The material's switch (`F_...`) that sets it, by place in the shader's feature list. */
  feature: number | null;
}

/** The switches listed under `name`. */
export function combos(root: Fields, name: string): Combo[] {
  return root.list(name).map((c) => {
    const feature = c.number('m_iFeatureIndex');
    return { name: c.text('m_szName'), min: c.number('m_nMin'), max: c.number('m_nMax'), weight: c.number('m_nComboIndexValue'), feature: feature >= 0 ? feature : null };
  });
}

/** What the switches ask of each other: `switch` works only with each of `needs` set to the value
 *  it names or, with null, to any but zero; or no more than `count` of `of` are on at once. */
export type Rule =
  | { kind: 'requires'; switch: string; needs: [string, number | null][] }
  | { kind: 'atMost'; count: number; of: string[] };

/** The rules listed under `name`, over the shader's static and dynamic switches. */
export function rules(root: Fields, name: string, fixed: Combo[], dynamic: Combo[]): Rule[] {
  const out: Rule[] = [];
  for (const rule of root.list(name)) {
    const kinds = rule.list('m_argTypeArray').map((f) => f.asText());
    const values = rule.numbers('m_argValueArray');
    const args: [string, number | null][] = [];
    for (const [k, at] of rule.numbers('m_argIndexArray').entries()) {
      if (at < 0) break;
      const c = (kinds[k] === 'VFX_RULE_TYPE_DYNAMIC' ? dynamic : fixed)[at];
      if (!c) throw new Error('a rule about a switch the shader does not have');
      const v = values[k];
      args.push([c.name, v !== undefined && v >= 0 ? v : null]);
    }
    const kind = rule.text('m_rule');
    if (kind === 'VFX_RULE_REQUIRES' && args.length) {
      const [[sw]] = args.splice(0, 1);
      out.push({ kind: 'requires', switch: sw, needs: args });
    } else if (kind === 'VFX_RULE_ALLOW_NUM') {
      const n = rule.numbers('m_nExtraRuleData')[0];
      out.push({ kind: 'atMost', count: n === undefined ? 1 : Math.max(0, n), of: args.map((a) => a[0]) });
    }
  }
  return out;
}

/** Turns off what the rules do not allow, in place. One switch off can take another with it, so
 *  this goes round until nothing changes. Of too many at once the ones the rule names first stay. */
export function settle(on: [string, number][], given: Rule[]): void {
  for (let round = 0; round <= on.length; round++) {
    const value = (name: string) => on.find((s) => s[0] === name)?.[1] ?? 0;
    const off = new Set<string>();
    for (const rule of given) {
      if (rule.kind === 'requires') {
        if (!rule.needs.every(([n, v]) => (v === null ? value(n) !== 0 : value(n) === v))) off.add(rule.switch);
      } else {
        for (const n of rule.of.filter((x) => value(x) !== 0).slice(rule.count)) off.add(n);
      }
    }
    let changed = false;
    for (const s of on) if (s[1] !== 0 && off.has(s[0])) { s[1] = 0; changed = true; }
    if (!changed) break;
  }
}

/** Where a variable goes: the kind of register the file gives it. */
export type Register = 'integer' | 'float' | 'texture' | 'sampler' | 'other';

/** One of the shader's variables. */
export interface Variable {
  name: string;
  register: Register;
  /** How many numbers a constant has. */
  components: number;
  default: [number, number, number, number];
  /** The name the game's code supplies it by, '' for a parameter of the material. */
  fromCode: string;
  /** The program that works its value out (src/render3d-expression.ts). */
  expression: Buffer | null;
  /** For a texture, that it holds sRGB colour; for a sampler's state, which state it is. */
  bits: number;
}

const REGISTERS: Record<number, Register> = { 1: 'integer', 3: 'float', 4: 'texture', 6: 'sampler' };
/** The variable's value comes from the game's code, under `m_pSourceString`. */
const FROM_CODE = 1;

/** The shader's variables, in the order places count them. */
export function variables(root: Fields): Variable[] {
  return root.list('m_variableDescriptionArray').map((v) => {
    let given = v.floats('m_flDefault');
    if (!given.length) given = v.floats('m_intDefault');
    const def: [number, number, number, number] = [0, 0, 0, 0];
    for (let i = 0; i < 4 && i < given.length; i++) def[i] = Math.fround(given[i]);
    return {
      name: v.text('m_szName'),
      register: REGISTERS[v.number('m_registerType')] ?? 'other',
      components: Math.min(64, Math.max(0, v.number('m_nRegisterElements'))),
      default: def,
      fromCode: v.number('m_sourceType') === FROM_CODE ? v.text('m_pSourceString') : '',
      expression: v.blob('m_pCompiledExpression') ?? null,
      bits: v.number('m_nTypeSpecificBits') & 0xffff,
    };
  });
}

/** What a vertex shader takes of a vertex, by the name and number the mesh files use. */
export interface Input { semantic: string; index: number }

/** The lists of vertex fields the variants of a vertex shader take. */
export function signatures(root: Fields): Input[][] {
  const lists = root.child('m_vsInputSignatureArray');
  if (lists?.node.kind !== 'array') return [];
  return lists.node.items.map((list) => (list.kind === 'array' ? list.items : []).map((node) => {
    const f = new Fields(root.kv, node);
    let index = 0;
    try { index = f.number('m_nD3DSemanticIndex'); } catch { /* absent: the first */ }
    return { semantic: f.text('m_pD3DSemanticName'), index };
  }));
}

/** A variable a variant uses, its descriptor set, and its place there: a float's number in the
 *  constant buffer, or a slot. null for a parameter that only feeds an expression. */
export interface Place { variable: number; set: number; at: number | null }

/** A place as `m_indexAndRegisterOffsetArray` packs it: set in the top 4 bits, variable in the next 12, register in the low 16. */
export function unpackPlace(packed: number): Place {
  const p = packed >>> 0;
  const at = p & 0xffff;
  return { variable: (p >>> 16) & 0xfff, set: p >>> 28, at: at === 0xffff ? null : at };
}

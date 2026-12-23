//! Source 2's older introspection format (NTRO): a file's NTRO block describes the C structs and
//! enums laid out in its DATA block, and its RERL block names the external resources those structs
//! refer to by 64-bit id.
//!
//! `read` turns an NTRO file into the same `kv3::Block` tree `kv3::read` produces, with DATA kept
//! as `buffers[0]` so every number is a `Cell` into it (matching `kv3::Block::number_of`, 64-bit
//! masks and `particle_spec::kv_json`) and byte blocks stored in `blobs`. `read_data` picks KV3
//! when DATA carries a KV3 magic and NTRO otherwise, so KV3 files follow the exact path they always
//! have.

use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;

use crate::kv3::{self, Block, Cell, Node, Value};
use crate::resource;

const MAX_DEPTH: usize = 32;
const MAX_STRUCTS: usize = 4096;
const MAX_FIELDS: usize = 4096;
const MAX_INDIRECTIONS: usize = 16;
const MAX_ENUMS: usize = 4096;
const MAX_ENUM_VALUES: usize = 16384;
const MAX_NODES: usize = 2_000_000;

/// Old NTRO field names that KV3 files name differently: `(struct, old_field) -> kv3_field`.
const FIELD_RENAMES: &[(&str, &str, &str)] = &[
    // KV3 materials name every parameter's value `m_value`.
    ("MaterialParamInt_t", "m_nValue", "m_value"),
    ("MaterialParamFloat_t", "m_flValue", "m_value"),
    ("MaterialParamTexture_t", "m_pValue", "m_value"),
];

/// NTRO cannot tell `CUtlBinaryBlock` apart from `CUtlVector<uint8>` (both are type 11 with array
/// indirection 4). Byte vectors default to `Value::Blob`; fields listed here stay numeric arrays
/// because KV3 readers index them element by element.
const BYTE_ARRAYS: &[(&str, &str)] = &[("PermModelData_t", "m_refLODGroupMasks")];

/// Old NTRO enum member names that gained a prefix in KV3: `(enum, old_name) -> kv3_name`.
const ENUM_NAMES: &[(&str, &str, &str)] = &[
    ("BundleType_t", "BUNDLE_TYPE_NONE", "MORPH_BUNDLE_TYPE_NONE"),
    ("BundleType_t", "BUNDLE_TYPE_POSITION_SPEED", "MORPH_BUNDLE_TYPE_POSITION_SPEED"),
    ("BundleType_t", "BUNDLE_TYPE_NORMAL_WRINKLE", "MORPH_BUNDLE_TYPE_NORMAL_WRINKLE"),
];

/// Old `FlexOp_t::m_OpCode` is a raw `i32` in NTRO, while KV3 stores its `FLEX_OP_*` enum name.
fn flex_op_name(code: i32) -> Option<&'static str> {
    Some(match code {
        1 => "FLEX_OP_CONST",
        2 => "FLEX_OP_FETCH1",
        3 => "FLEX_OP_FETCH2",
        4 => "FLEX_OP_ADD",
        5 => "FLEX_OP_SUB",
        6 => "FLEX_OP_MUL",
        7 => "FLEX_OP_DIV",
        8 => "FLEX_OP_NEG",
        9 => "FLEX_OP_EXP",
        10 => "FLEX_OP_OPEN",
        11 => "FLEX_OP_CLOSE",
        12 => "FLEX_OP_COMMA",
        13 => "FLEX_OP_MAX",
        14 => "FLEX_OP_MIN",
        15 => "FLEX_OP_2WAY_0",
        16 => "FLEX_OP_2WAY_1",
        17 => "FLEX_OP_NWAY",
        18 => "FLEX_OP_COMBO",
        19 => "FLEX_OP_DOMINATE",
        20 => "FLEX_OP_DME_LOWER_EYELID",
        21 => "FLEX_OP_DME_UPPER_EYELID",
        22 => "FLEX_OP_SQRT",
        23 => "FLEX_OP_REMAPVALCLAMPED",
        24 => "FLEX_OP_SIN",
        25 => "FLEX_OP_COS",
        26 => "FLEX_OP_ABS",
        _ => return None,
    })
}

/// The tree of a compiled resource's DATA block: KV3 when DATA starts with a KV3 magic, else NTRO
/// when the file carries an NTRO manifest, else the error `kv3::read` gives.
pub fn read_data(file: &[u8]) -> Result<Block, String> {
    let data = resource::data_block(file).map_err(|e| e.to_string())?;
    if kv3::is_kv3(data) {
        return kv3::read(data).map_err(|e| e.to_string());
    }
    if resource::blocks(file).map_err(|e| e.to_string())?.iter().any(|b| b.name == "NTRO") {
        return read(file);
    }
    kv3::read(data).map_err(|e| e.to_string())
}

/// Read an NTRO-described resource file into a `kv3::Block`.
pub fn read(file: &[u8]) -> Result<Block, String> {
    let ntro = resource::data(file, "NTRO", 0).map_err(|e| e.to_string())?;
    let data = resource::data_block(file).map_err(|e| e.to_string())?;
    let refs = resource::reference_ids(file).map_err(|e| e.to_string())?;
    let schema = parse_manifest(ntro)?;
    let root_id = schema.root.ok_or_else(|| "ntro: manifest has no structs".to_string())?;
    let mut reader = Reader {
        schema: &schema,
        data,
        refs: &refs,
        blobs: Vec::new(),
        active_ptrs: Vec::new(),
        nodes_left: MAX_NODES,
    };
    let root = reader.read_struct(root_id, 0, 0)?;
    Ok(Block::from_ntro(root, data.to_vec(), reader.blobs))
}

struct Schema {
    root: Option<u32>,
    structs: HashMap<u32, StructDef>,
    enums: HashMap<u32, EnumDef>,
}

struct StructDef {
    name: String,
    disc_size: usize,
    base_id: u32,
    fields: Vec<FieldDef>,
}

struct FieldDef {
    name: String,
    count: usize,
    offset: usize,
    indirections: Vec<u8>,
    type_data: u32,
    field_type: i16,
}

struct EnumDef {
    name: String,
    values: HashMap<i32, String>,
}

fn u16_at(b: &[u8], at: usize) -> Result<u16, String> {
    let end = at.checked_add(2).ok_or("ntro: offset overflow")?;
    let s = b.get(at..end).ok_or("ntro: unexpected end of block")?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}

fn i16_at(b: &[u8], at: usize) -> Result<i16, String> {
    u16_at(b, at).map(|v| v as i16)
}

fn u32_at(b: &[u8], at: usize) -> Result<u32, String> {
    let end = at.checked_add(4).ok_or("ntro: offset overflow")?;
    let s = b.get(at..end).ok_or("ntro: unexpected end of block")?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn i32_at(b: &[u8], at: usize) -> Result<i32, String> {
    u32_at(b, at).map(|v| v as i32)
}

fn u64_at(b: &[u8], at: usize) -> Result<u64, String> {
    let end = at.checked_add(8).ok_or("ntro: offset overflow")?;
    let s = b.get(at..end).ok_or("ntro: unexpected end of block")?;
    Ok(u64::from_le_bytes(s.try_into().unwrap()))
}

fn rel_at(base: usize, rel: i32, len: usize) -> Result<usize, String> {
    let target = base.checked_add_signed(rel as isize).ok_or("ntro: offset out of range")?;
    if target > len {
        return Err("ntro: offset past end of block".into());
    }
    Ok(target)
}

fn cstr(b: &[u8], at: usize) -> Result<String, String> {
    let rest = b.get(at..).ok_or("ntro: string offset past end of block")?;
    let end = memchr::memchr(0, rest).ok_or("ntro: unterminated string")?;
    Ok(String::from_utf8_lossy(&rest[..end]).into_owned())
}

fn checked_span(base: usize, count: usize, stride: usize, len: usize, what: &str) -> Result<(), String> {
    let bytes = count.checked_mul(stride).ok_or_else(|| format!("ntro: {what} size overflow"))?;
    let end = base.checked_add(bytes).ok_or_else(|| format!("ntro: {what} offset overflow"))?;
    if end > len {
        return Err(format!("ntro: {what} runs past end of block"));
    }
    Ok(())
}

fn parse_manifest(b: &[u8]) -> Result<Schema, String> {
    let _version = u32_at(b, 0)?;
    let struct_count = u32_at(b, 8)? as usize;
    let enum_count = u32_at(b, 16)? as usize;
    if struct_count > MAX_STRUCTS || enum_count > MAX_ENUMS {
        return Err("ntro: manifest count out of range".into());
    }
    let mut structs = HashMap::with_capacity(struct_count);
    let mut root = None;
    if struct_count > 0 {
        let list = rel_at(4, i32_at(b, 4)?, b.len())?;
        checked_span(list, struct_count, 40, b.len(), "struct table")?;
        for i in 0..struct_count {
            let (id, def) = parse_struct(b, list + i * 40)?;
            if i == 0 {
                root = Some(id);
            }
            structs.insert(id, def);
        }
    }
    let mut enums = HashMap::with_capacity(enum_count);
    if enum_count > 0 {
        let list = rel_at(12, i32_at(b, 12)?, b.len())?;
        checked_span(list, enum_count, 28, b.len(), "enum table")?;
        for i in 0..enum_count {
            let (id, def) = parse_enum(b, list + i * 28)?;
            enums.insert(id, def);
        }
    }
    Ok(Schema { root, structs, enums })
}

fn parse_struct(b: &[u8], s: usize) -> Result<(u32, StructDef), String> {
    let id = u32_at(b, s + 4)?;
    let name = cstr(b, rel_at(s + 8, i32_at(b, s + 8)?, b.len())?)?;
    let disc_size = usize::from(u16_at(b, s + 20)?);
    let base_id = u32_at(b, s + 24)?;
    let field_count = u32_at(b, s + 32)? as usize;
    if field_count > MAX_FIELDS {
        return Err("ntro: field count out of range".into());
    }
    let mut fields = Vec::with_capacity(field_count);
    if field_count > 0 {
        let list = rel_at(s + 28, i32_at(b, s + 28)?, b.len())?;
        checked_span(list, field_count, 24, b.len(), "field table")?;
        for j in 0..field_count {
            fields.push(parse_field(b, list + j * 24)?);
        }
    }
    Ok((id, StructDef { name, disc_size, base_id, fields }))
}

fn parse_field(b: &[u8], f: usize) -> Result<FieldDef, String> {
    let name = cstr(b, rel_at(f, i32_at(b, f)?, b.len())?)?;
    let count = usize::try_from(i16_at(b, f + 4)?).map_err(|_| "ntro: negative field count")?;
    let offset = usize::try_from(i16_at(b, f + 6)?).map_err(|_| "ntro: negative field offset")?;
    let ind_count = u32_at(b, f + 12)? as usize;
    if ind_count > MAX_INDIRECTIONS {
        return Err("ntro: indirection count out of range".into());
    }
    let indirections = if ind_count > 0 {
        let at = rel_at(f + 8, i32_at(b, f + 8)?, b.len())?;
        checked_span(at, ind_count, 1, b.len(), "indirection table")?;
        b[at..at + ind_count].to_vec()
    } else {
        Vec::new()
    };
    let type_data = u32_at(b, f + 16)?;
    let field_type = i16_at(b, f + 20)?;
    Ok(FieldDef { name, count, offset, indirections, type_data, field_type })
}

fn parse_enum(b: &[u8], e: usize) -> Result<(u32, EnumDef), String> {
    let id = u32_at(b, e + 4)?;
    let name = cstr(b, rel_at(e + 8, i32_at(b, e + 8)?, b.len())?)?;
    let val_count = u32_at(b, e + 24)? as usize;
    if val_count > MAX_ENUM_VALUES {
        return Err("ntro: enum value count out of range".into());
    }
    let mut values = HashMap::with_capacity(val_count);
    if val_count > 0 {
        let list = rel_at(e + 20, i32_at(b, e + 20)?, b.len())?;
        checked_span(list, val_count, 8, b.len(), "enum values")?;
        for j in 0..val_count {
            let p = list + j * 8;
            let vname = cstr(b, rel_at(p, i32_at(b, p)?, b.len())?)?;
            values.insert(i32_at(b, p + 4)?, vname);
        }
    }
    Ok((id, EnumDef { name, values }))
}

struct Reader<'a> {
    schema: &'a Schema,
    data: &'a [u8],
    refs: &'a HashMap<u64, String>,
    blobs: Vec<Vec<u8>>,
    /// Active pointer dereferences on the current call stack, to catch cycles at once.
    active_ptrs: Vec<(usize, i16, u32, usize)>,
    nodes_left: usize,
}

impl<'a> Reader<'a> {
    fn take_node(&mut self, value: Value) -> Result<Node, String> {
        self.nodes_left = self.nodes_left.checked_sub(1).ok_or("ntro: node limit exceeded")?;
        Ok(Node::new(value))
    }

    fn cell_node(&mut self, ty: u8, offset: usize, width: u8, signed: bool, float: bool) -> Result<Node, String> {
        checked_span(offset, 1, usize::from(width), self.data.len(), "scalar")?;
        self.take_node(Value::Number {
            ty,
            cell: Some(Cell { buffer: 0, offset: offset as u32, width, signed, float }),
            type_at: None,
            raw: None,
        })
    }

    fn float_vec(&mut self, at: usize, count: usize) -> Result<Node, String> {
        checked_span(at, count, 4, self.data.len(), "vector")?;
        let mut items = Vec::with_capacity(count);
        for k in 0..count {
            items.push(self.cell_node(19, at + k * 4, 4, true, true)?);
        }
        self.take_node(Value::Array { items, element: None, ty: 8 })
    }

    fn prim_size(&self, ft: i16, type_data: u32) -> Result<usize, String> {
        Ok(match ft {
            1 => self.schema.structs.get(&type_data).ok_or("ntro: unknown struct id")?.disc_size,
            2 | 4 | 14 | 15 | 18 | 28 | 31 => 4,
            3 | 16 | 17 | 21 => 8,
            10 | 11 | 30 => 1,
            12 | 13 => 2,
            22 => 12,
            23 | 25 | 27 => 16,
            33 | 36 | 44 => 48,
            40 => 32,
            _ => return Err(format!("ntro: unknown field type {ft}")),
        })
    }

    fn elem_size(&self, field: &FieldDef, inds: &[u8]) -> Result<usize, String> {
        if let Some(&ind) = inds.first() {
            return match ind {
                3 => Ok(4),
                4 => Ok(8),
                _ => Err(format!("ntro: unknown indirection {ind}")),
            };
        }
        let unit = self.prim_size(field.field_type, field.type_data)?;
        if field.count > 0 {
            unit.checked_mul(field.count).ok_or_else(|| "ntro: fixed array size overflow".into())
        } else {
            Ok(unit)
        }
    }

    fn read_struct(&mut self, id: u32, at: usize, depth: usize) -> Result<Node, String> {
        if depth >= MAX_DEPTH {
            return Err("ntro: maximum nesting depth exceeded".into());
        }
        let s = self.schema.structs.get(&id).ok_or("ntro: unknown struct id")?;
        checked_span(at, 1, s.disc_size, self.data.len(), "struct")?;
        let chain = self.inheritance_chain(id)?;
        let mut members = IndexMap::new();
        for sid in chain {
            let def = &self.schema.structs[&sid];
            for field in &def.fields {
                let fat = at.checked_add(field.offset).ok_or("ntro: field offset overflow")?;
                let val = self.read_field(&def.name, field, fat, &field.indirections, depth + 1)?;
                let key = renamed_field(&def.name, &field.name);
                members.insert(key.to_string(), val);
            }
        }
        normalize_struct(&s.name, &mut members);
        self.take_node(Value::Object(members.into()))
    }

    /// Base structs first, derived last, refusing cycles.
    fn inheritance_chain(&self, id: u32) -> Result<Vec<u32>, String> {
        let mut chain = Vec::new();
        let mut seen = HashSet::new();
        let mut cur = id;
        while cur != 0 {
            if !seen.insert(cur) {
                return Err("ntro: struct inheritance loop".into());
            }
            let s = self.schema.structs.get(&cur).ok_or("ntro: unknown base struct id")?;
            chain.push(cur);
            cur = s.base_id;
        }
        chain.reverse();
        Ok(chain)
    }

    fn read_field(
        &mut self,
        struct_name: &str,
        field: &FieldDef,
        at: usize,
        inds: &[u8],
        depth: usize,
    ) -> Result<Node, String> {
        if depth >= MAX_DEPTH {
            return Err("ntro: maximum nesting depth exceeded".into());
        }
        if let Some((&ind, rest)) = inds.split_first() {
            return match ind {
                3 => self.read_pointer(struct_name, field, at, rest, depth),
                4 => self.read_array(struct_name, field, at, rest, depth),
                _ => Err(format!("ntro: unknown indirection {ind}")),
            };
        }
        if field.count > 0 {
            let stride = self.prim_size(field.field_type, field.type_data)?;
            if stride == 0 {
                return Err("ntro: fixed array of zero-sized elements".into());
            }
            checked_span(at, field.count, stride, self.data.len(), "fixed array")?;
            let mut items = Vec::with_capacity(field.count);
            for k in 0..field.count {
                items.push(self.read_prim(struct_name, field, at + k * stride, depth)?);
            }
            return self.take_node(Value::Array { items, element: None, ty: 8 });
        }
        self.read_prim(struct_name, field, at, depth)
    }

    fn read_pointer(
        &mut self,
        struct_name: &str,
        field: &FieldDef,
        at: usize,
        rest: &[u8],
        depth: usize,
    ) -> Result<Node, String> {
        let rel = i32_at(self.data, at)?;
        if rel == 0 {
            return self.take_node(Value::Other { ty: 1, value: None });
        }
        let target = rel_at(at, rel, self.data.len())?;
        let key = (target, field.field_type, field.type_data, rest.len());
        if self.active_ptrs.contains(&key) {
            return Err("ntro: pointer loop".into());
        }
        self.active_ptrs.push(key);
        let res = self.read_field(struct_name, field, target, rest, depth + 1);
        self.active_ptrs.pop();
        res
    }

    fn read_array(
        &mut self,
        struct_name: &str,
        field: &FieldDef,
        at: usize,
        rest: &[u8],
        depth: usize,
    ) -> Result<Node, String> {
        let rel = i32_at(self.data, at)?;
        let count = u32_at(self.data, at + 4)? as usize;
        if rest.is_empty() && field.field_type == 11 && !is_byte_array(struct_name, &field.name) {
            let bytes = if count == 0 {
                Vec::new()
            } else {
                let base = rel_at(at, rel, self.data.len())?;
                checked_span(base, count, 1, self.data.len(), "blob")?;
                self.data[base..base + count].to_vec()
            };
            let idx = self.blobs.len();
            self.blobs.push(bytes);
            return self.take_node(Value::Blob(idx));
        }
        if count == 0 {
            return self.take_node(Value::Array { items: Vec::new(), element: None, ty: 8 });
        }
        let stride = self.elem_size(field, rest)?;
        if stride == 0 {
            return Err("ntro: array of zero-sized elements".into());
        }
        let base = rel_at(at, rel, self.data.len())?;
        checked_span(base, count, stride, self.data.len(), "array")?;
        let mut items = Vec::with_capacity(count);
        for k in 0..count {
            items.push(self.read_field(struct_name, field, base + k * stride, rest, depth + 1)?);
        }
        self.take_node(Value::Array { items, element: None, ty: 8 })
    }

    fn read_prim(&mut self, struct_name: &str, field: &FieldDef, at: usize, depth: usize) -> Result<Node, String> {
        match field.field_type {
            1 => self.read_struct(field.type_data, at, depth + 1),
            2 => {
                let raw = i32_at(self.data, at)?;
                if let Some(en) = self.schema.enums.get(&field.type_data) {
                    if let Some(name) = en.values.get(&raw) {
                        let mapped = renamed_enum(&en.name, name);
                        return self.take_node(Value::Str(mapped.to_string()));
                    }
                }
                self.cell_node(11, at, 4, true, false)
            }
            3 => {
                let id = u64_at(self.data, at)?;
                let name = if id == 0 { String::new() } else { self.refs.get(&id).cloned().unwrap_or_default() };
                self.take_node(Value::Str(name))
            }
            4 | 31 => {
                let rel = i32_at(self.data, at)?;
                let s = if rel == 0 { String::new() } else { cstr(self.data, rel_at(at, rel, self.data.len())?)? };
                self.take_node(Value::Str(s))
            }
            10 => self.cell_node(22, at, 1, true, false),
            11 => self.cell_node(23, at, 1, false, false),
            12 => self.cell_node(20, at, 2, true, false),
            13 => self.cell_node(21, at, 2, false, false),
            14 => {
                if struct_name == "FlexOp_t" && field.name == "m_OpCode" {
                    if let Some(name) = flex_op_name(i32_at(self.data, at)?) {
                        return self.take_node(Value::Str(name.to_string()));
                    }
                }
                self.cell_node(11, at, 4, true, false)
            }
            15 => self.cell_node(12, at, 4, false, false),
            16 => self.cell_node(3, at, 8, true, false),
            17 => self.cell_node(4, at, 8, false, false),
            18 => self.cell_node(19, at, 4, true, true),
            21 => self.float_vec(at, 2),
            22 => self.float_vec(at, 3),
            23 | 25 | 27 => self.float_vec(at, 4),
            28 => {
                checked_span(at, 4, 1, self.data.len(), "color")?;
                let mut items = Vec::with_capacity(4);
                for k in 0..4 {
                    items.push(self.cell_node(23, at + k, 1, false, false)?);
                }
                self.take_node(Value::Array { items, element: None, ty: 8 })
            }
            30 => {
                let byte = *self.data.get(at).ok_or("ntro: unexpected end of block")?;
                let ty = if byte != 0 { 13 } else { 14 };
                self.take_node(Value::Other { ty, value: None })
            }
            33 | 36 | 44 => self.float_vec(at, 12),
            40 => self.float_vec(at, 8),
            ft => Err(format!("ntro: unknown field type {ft}")),
        }
    }
}

fn renamed_field<'a>(struct_name: &str, field_name: &'a str) -> &'a str {
    FIELD_RENAMES.iter().find(|(s, f, _)| *s == struct_name && *f == field_name).map_or(field_name, |(_, _, to)| *to)
}

fn is_byte_array(struct_name: &str, field_name: &str) -> bool {
    BYTE_ARRAYS.iter().any(|(s, f)| *s == struct_name && *f == field_name)
}

fn renamed_enum<'a>(enum_name: &str, value_name: &'a str) -> &'a str {
    ENUM_NAMES.iter().find(|(e, v, _)| *e == enum_name && *v == value_name).map_or(value_name, |(_, _, to)| *to)
}

/// Reshape the few old cloth structs whose layout changed when Valve moved them to KV3.
fn normalize_struct(struct_name: &str, members: &mut IndexMap<String, Node>) {
    let arr = |items: Vec<Node>| Node::new(Value::Array { items, element: None, ty: 8 });
    match struct_name {
        // NTRO stores 8 flat u16s `[a0..a3, b0..b3]`; KV3 stores `[[a0..a3], [b0..b3]]`.
        "FeSimdRodConstraint_t" => {
            if let Some(Node { value: Value::Array { items, .. }, .. }) = members.get("nNode") {
                if items.len() == 8 {
                    let next = arr(vec![arr(items[..4].to_vec()), arr(items[4..8].to_vec())]);
                    members.insert("nNode".into(), next);
                }
            }
        }
        // NTRO splits `vCenter` (vec3) and `flRadius` (f32); KV3 packs `[x, y, z, r]` as `vSphere`.
        "FeSphereRigid_t" => {
            if let (Some(c), Some(r)) = (members.get("vCenter"), members.get("flRadius")) {
                if c.items().len() == 3 {
                    let mut v = c.items().to_vec();
                    v.push(r.clone());
                    members.insert("vSphere".into(), arr(v));
                }
            }
        }
        "FeTaperedCapsuleRigid_t" => {
            if let (Some(cs), Some(rs)) = (members.get("vCenter"), members.get("flRadius")) {
                if cs.items().len() == 2 && rs.items().len() == 2 {
                    let mut ends = Vec::with_capacity(2);
                    for i in 0..2 {
                        let mut v = cs.items()[i].items().to_vec();
                        v.push(rs.items()[i].clone());
                        ends.push(arr(v));
                    }
                    members.insert("vSphere".into(), arr(ends));
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct ManifestBuilder {
        structs: Vec<TestStruct>,
        enums: Vec<TestEnum>,
    }

    struct TestStruct {
        id: u32,
        name: String,
        size: u16,
        base_id: u32,
        fields: Vec<TestField>,
    }

    struct TestField {
        name: String,
        count: i16,
        offset: i16,
        inds: Vec<u8>,
        type_data: u32,
        field_type: i16,
    }

    struct TestEnum {
        id: u32,
        name: String,
        values: Vec<(String, i32)>,
    }

    impl ManifestBuilder {
        fn new() -> Self {
            Self { structs: Vec::new(), enums: Vec::new() }
        }

        fn build(&self) -> Vec<u8> {
            let mut b = vec![0u8; 20];
            b[0..4].copy_from_slice(&4u32.to_le_bytes());
            let mut strings: Vec<(usize, String)> = Vec::new();

            let s_start = b.len();
            put_rel(&mut b, 4, s_start);
            b[8..12].copy_from_slice(&(self.structs.len() as u32).to_le_bytes());
            b.resize(s_start + self.structs.len() * 40, 0);

            for (i, s) in self.structs.iter().enumerate() {
                let at = s_start + i * 40;
                b[at + 4..at + 8].copy_from_slice(&s.id.to_le_bytes());
                strings.push((at + 8, s.name.clone()));
                b[at + 20..at + 22].copy_from_slice(&s.size.to_le_bytes());
                b[at + 24..at + 28].copy_from_slice(&s.base_id.to_le_bytes());
                let f_start = b.len();
                put_rel(&mut b, at + 28, f_start);
                b[at + 32..at + 36].copy_from_slice(&(s.fields.len() as u32).to_le_bytes());
                b.resize(f_start + s.fields.len() * 24, 0);
                for (j, f) in s.fields.iter().enumerate() {
                    let p = f_start + j * 24;
                    strings.push((p, f.name.clone()));
                    b[p + 4..p + 6].copy_from_slice(&f.count.to_le_bytes());
                    b[p + 6..p + 8].copy_from_slice(&f.offset.to_le_bytes());
                    if !f.inds.is_empty() {
                        let ind_at = b.len();
                        put_rel(&mut b, p + 8, ind_at);
                        b[p + 12..p + 16].copy_from_slice(&(f.inds.len() as u32).to_le_bytes());
                        b.extend_from_slice(&f.inds);
                    }
                    b[p + 16..p + 20].copy_from_slice(&f.type_data.to_le_bytes());
                    b[p + 20..p + 22].copy_from_slice(&f.field_type.to_le_bytes());
                }
            }

            let e_start = b.len();
            put_rel(&mut b, 12, e_start);
            b[16..20].copy_from_slice(&(self.enums.len() as u32).to_le_bytes());
            b.resize(e_start + self.enums.len() * 28, 0);
            for (i, e) in self.enums.iter().enumerate() {
                let at = e_start + i * 28;
                b[at + 4..at + 8].copy_from_slice(&e.id.to_le_bytes());
                strings.push((at + 8, e.name.clone()));
                let v_start = b.len();
                put_rel(&mut b, at + 20, v_start);
                b[at + 24..at + 28].copy_from_slice(&(e.values.len() as u32).to_le_bytes());
                b.resize(v_start + e.values.len() * 8, 0);
                for (j, (vn, vv)) in e.values.iter().enumerate() {
                    let p = v_start + j * 8;
                    strings.push((p, vn.clone()));
                    b[p + 4..p + 8].copy_from_slice(&vv.to_le_bytes());
                }
            }

            for (at, s) in strings {
                let pos = b.len();
                put_rel(&mut b, at, pos);
                b.extend_from_slice(s.as_bytes());
                b.push(0);
            }
            b
        }
    }

    fn put_rel(b: &mut [u8], at: usize, target: usize) {
        let rel = (target as isize - at as isize) as i32;
        b[at..at + 4].copy_from_slice(&rel.to_le_bytes());
    }

    fn field(name: &str, offset: i16, field_type: i16, type_data: u32, inds: &[u8], count: i16) -> TestField {
        TestField { name: name.into(), count, offset, inds: inds.to_vec(), type_data, field_type }
    }

    fn rerl_block(paths: &[&str]) -> Vec<u8> {
        let mut empty = 8u32.to_le_bytes().to_vec();
        empty.extend_from_slice(&0u32.to_le_bytes());
        let tmp = resource::made(&[("RERL", empty)]);
        let names: Vec<String> = paths.iter().map(|s| (*s).to_string()).collect();
        let with = resource::set_references(&tmp, &names).unwrap();
        resource::data(&with, "RERL", 0).unwrap().to_vec()
    }

    #[test]
    fn all_types_and_mappings_round_trip() {
        let mut m = ManifestBuilder::new();
        m.enums.push(TestEnum {
            id: 200,
            name: "BundleType_t".into(),
            values: vec![("BUNDLE_TYPE_POSITION_SPEED".into(), 1), ("BUNDLE_TYPE_NORMAL_WRINKLE".into(), 2)],
        });
        m.structs.push(TestStruct {
            id: 1,
            name: "Root_t".into(),
            size: 284,
            base_id: 2,
            fields: vec![
                field("f_i8", 8, 10, 0, &[], 0),
                field("f_u8", 9, 11, 0, &[], 0),
                field("f_i16", 10, 12, 0, &[], 0),
                field("f_u16", 12, 13, 0, &[], 0),
                field("f_u32", 16, 15, 0, &[], 0),
                field("f_i64", 20, 16, 0, &[], 0),
                field("f_u64", 28, 17, 0, &[], 0),
                field("f_f32", 36, 18, 0, &[], 0),
                field("f_str", 40, 31, 0, &[], 0),
                field("f_ref", 44, 3, 0, &[], 0),
                field("f_enum", 52, 2, 200, &[], 0),
                field("f_vec2", 56, 21, 0, &[], 0),
                field("f_vec3", 64, 22, 0, &[], 0),
                field("f_vec4", 76, 23, 0, &[], 0),
                field("f_quat", 92, 25, 0, &[], 0),
                field("f_fltx4", 108, 27, 0, &[], 0),
                field("f_color", 124, 28, 0, &[], 0),
                field("f_mat", 128, 33, 0, &[], 0),
                field("f_xform", 176, 40, 0, &[], 0),
                field("f_four", 208, 44, 0, &[], 0),
                field("f_fixed", 256, 12, 0, &[], 2),
                field("f_ptr", 260, 1, 3, &[3], 0),
                field("f_null", 264, 1, 3, &[3], 0),
                field("f_blob", 268, 11, 0, &[4], 0),
                field("f_arr", 276, 14, 0, &[4], 0),
            ],
        });
        m.structs.push(TestStruct {
            id: 2,
            name: "Base_t".into(),
            size: 8,
            base_id: 0,
            fields: vec![field("f_base_i32", 0, 14, 0, &[], 0), field("f_bool", 4, 30, 0, &[], 0)],
        });
        m.structs.push(TestStruct {
            id: 3,
            name: "FlexOp_t".into(),
            size: 4,
            base_id: 0,
            fields: vec![field("m_OpCode", 0, 14, 0, &[], 0)],
        });

        let mut d = vec![0u8; 284];
        d[0..4].copy_from_slice(&(-7i32).to_le_bytes());
        d[4] = 1;
        d[8] = (-5i8) as u8;
        d[9] = 200;
        d[10..12].copy_from_slice(&(-300i16).to_le_bytes());
        d[12..14].copy_from_slice(&50000u16.to_le_bytes());
        d[16..20].copy_from_slice(&3_000_000_000u32.to_le_bytes());
        d[20..28].copy_from_slice(&(-123456789i64).to_le_bytes());
        d[28..36].copy_from_slice(&0xffff_ffff_ffff_fffeu64.to_le_bytes());
        d[36..40].copy_from_slice(&1.5f32.to_le_bytes());
        let mesh_path = "models/test/a.vmesh";
        d[44..52].copy_from_slice(&resource::resource_id(mesh_path).to_le_bytes());
        d[52..56].copy_from_slice(&1i32.to_le_bytes());
        for (off, vals) in [
            (56usize, &[1.0f32, 2.0][..]),
            (64, &[3.0, 4.0, 5.0]),
            (76, &[6.0, 7.0, 8.0, 9.0]),
            (92, &[0.0, 0.0, 0.0, 1.0]),
            (108, &[10.0, 11.0, 12.0, 13.0]),
        ] {
            for (k, v) in vals.iter().enumerate() {
                d[off + k * 4..off + k * 4 + 4].copy_from_slice(&v.to_le_bytes());
            }
        }
        d[124..128].copy_from_slice(&[10, 20, 30, 255]);
        for k in 0..12 {
            d[128 + k * 4..132 + k * 4].copy_from_slice(&(k as f32).to_le_bytes());
            d[208 + k * 4..212 + k * 4].copy_from_slice(&((k + 100) as f32).to_le_bytes());
        }
        for k in 0..8 {
            d[176 + k * 4..180 + k * 4].copy_from_slice(&((k + 1) as f32).to_le_bytes());
        }
        d[256..258].copy_from_slice(&11i16.to_le_bytes());
        d[258..260].copy_from_slice(&22i16.to_le_bytes());

        let str_at = d.len();
        put_rel(&mut d, 40, str_at);
        d.extend_from_slice(b"hello\0");

        let child_at = d.len();
        put_rel(&mut d, 260, child_at);
        d.extend_from_slice(&2i32.to_le_bytes()); // FLEX_OP_FETCH1

        let blob_at = d.len();
        put_rel(&mut d, 268, blob_at);
        d[272..276].copy_from_slice(&3u32.to_le_bytes());
        d.extend_from_slice(&[0xde, 0xad, 0xbe]);

        let arr_at = d.len();
        put_rel(&mut d, 276, arr_at);
        d[280..284].copy_from_slice(&2u32.to_le_bytes());
        d.extend_from_slice(&100i32.to_le_bytes());
        d.extend_from_slice(&200i32.to_le_bytes());

        let file = resource::made(&[("RERL", rerl_block(&[mesh_path])), ("NTRO", m.build()), ("DATA", d)]);
        let kv = read_data(&file).unwrap();
        let num = |k: &str| kv.number_of(kv.root.get(k).unwrap()).unwrap();
        let vec_f = |k: &str| -> Vec<f64> {
            kv.root.get(k).unwrap().items().iter().map(|n| kv.number_of(n).unwrap()).collect()
        };

        assert_eq!(num("f_base_i32"), -7.0);
        assert!(matches!(kv.root.get("f_bool"), Some(Node { value: Value::Other { ty: 13, .. }, .. })));
        assert_eq!(num("f_i8"), -5.0);
        assert_eq!(num("f_u8"), 200.0);
        assert_eq!(num("f_i16"), -300.0);
        assert_eq!(num("f_u16"), 50000.0);
        assert_eq!(num("f_u32"), 3_000_000_000.0);
        assert_eq!(num("f_i64"), -123456789.0);
        assert_eq!(num("f_f32"), 1.5);
        // 64-bit mask preserves all bits in the backing buffer
        let Value::Number { cell: Some(c), .. } = kv.root.get("f_u64").unwrap().value else { panic!() };
        assert_eq!(u64::from_le_bytes(kv.buffers[0][c.range()].try_into().unwrap()), u64::MAX - 1);
        assert_eq!(kv.root.get("f_str").and_then(Node::as_str), Some("hello"));
        assert_eq!(kv.root.get("f_ref").and_then(Node::as_str), Some(mesh_path));
        assert_eq!(kv.root.get("f_enum").and_then(Node::as_str), Some("MORPH_BUNDLE_TYPE_POSITION_SPEED"));
        assert_eq!(vec_f("f_vec2"), [1.0, 2.0]);
        assert_eq!(vec_f("f_vec3"), [3.0, 4.0, 5.0]);
        assert_eq!(vec_f("f_vec4"), [6.0, 7.0, 8.0, 9.0]);
        assert_eq!(vec_f("f_quat"), [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(vec_f("f_fltx4"), [10.0, 11.0, 12.0, 13.0]);
        assert_eq!(vec_f("f_color"), [10.0, 20.0, 30.0, 255.0]);
        assert_eq!(vec_f("f_mat").len(), 12);
        assert_eq!(vec_f("f_xform"), [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
        assert_eq!(vec_f("f_four").len(), 12);
        assert_eq!(vec_f("f_fixed"), [11.0, 22.0]);
        assert_eq!(kv.root.get("f_ptr").and_then(|n| n.get("m_OpCode")).and_then(Node::as_str), Some("FLEX_OP_FETCH1"));
        assert!(matches!(kv.root.get("f_null"), Some(Node { value: Value::Other { ty: 1, .. }, .. })));
        let Value::Blob(bi) = kv.root.get("f_blob").unwrap().value else { panic!("expected blob") };
        assert_eq!(kv.blobs[bi], [0xde, 0xad, 0xbe]);
        assert_eq!(vec_f("f_arr"), [100.0, 200.0]);
    }

    #[test]
    fn lod_masks_stay_a_number_array_not_a_blob() {
        let mut m = ManifestBuilder::new();
        m.structs.push(TestStruct {
            id: 1,
            name: "PermModelData_t".into(),
            size: 8,
            base_id: 0,
            fields: vec![field("m_refLODGroupMasks", 0, 11, 0, &[4], 0)],
        });
        let mut d = vec![0u8; 8];
        put_rel(&mut d, 0, 8);
        d[4..8].copy_from_slice(&2u32.to_le_bytes());
        d.extend_from_slice(&[1, 255]);
        let file = resource::made(&[("NTRO", m.build()), ("DATA", d)]);
        let kv = read(&file).unwrap();
        let vals: Vec<f64> =
            kv.root.get("m_refLODGroupMasks").unwrap().items().iter().map(|n| kv.number_of(n).unwrap()).collect();
        assert_eq!(vals, [1.0, 255.0]);
    }

    #[test]
    fn truncated_file_never_panics() {
        let mut m = ManifestBuilder::new();
        m.structs.push(TestStruct {
            id: 1,
            name: "A".into(),
            size: 8,
            base_id: 0,
            fields: vec![field("s", 0, 31, 0, &[], 0), field("n", 4, 14, 0, &[], 0)],
        });
        let mut d = vec![0u8; 8];
        put_rel(&mut d, 0, 8);
        d.extend_from_slice(b"abc\0");
        let file = resource::made(&[("NTRO", m.build()), ("DATA", d)]);
        assert!(read(&file).is_ok());
        for cut in 0..file.len() {
            assert!(read(&file[..cut]).is_err(), "cut at {cut} should fail");
        }
    }

    #[test]
    fn pointer_loop_is_refused() {
        let mut m = ManifestBuilder::new();
        m.structs.push(TestStruct {
            id: 1,
            name: "Node_t".into(),
            size: 8,
            base_id: 0,
            fields: vec![field("val", 0, 14, 0, &[], 0), field("next", 4, 1, 1, &[3], 0)],
        });
        let mut d = vec![0u8; 8];
        // `next` at offset 4 points back to offset 0 (rel = -4)
        d[4..8].copy_from_slice(&(-4i32).to_le_bytes());
        let file = resource::made(&[("NTRO", m.build()), ("DATA", d)]);
        let err = read(&file).unwrap_err();
        assert!(err.contains("pointer loop"), "unexpected error: {err}");
    }

    #[test]
    fn huge_counts_do_not_allocate_and_are_refused() {
        // 1. Huge array count in DATA (2 billion i32s)
        let mut m = ManifestBuilder::new();
        m.structs.push(TestStruct {
            id: 1,
            name: "Big_t".into(),
            size: 8,
            base_id: 0,
            fields: vec![field("items", 0, 14, 0, &[4], 0)],
        });
        let mut d = vec![0u8; 16];
        put_rel(&mut d, 0, 8);
        d[4..8].copy_from_slice(&2_000_000_000u32.to_le_bytes());
        let file = resource::made(&[("NTRO", m.build()), ("DATA", d)]);
        assert!(read(&file).is_err());

        // 2. Zero-sized struct array with a huge count
        let mut m2 = ManifestBuilder::new();
        m2.structs.push(TestStruct {
            id: 1,
            name: "BigZero_t".into(),
            size: 8,
            base_id: 0,
            fields: vec![field("items", 0, 1, 2, &[4], 0)],
        });
        m2.structs.push(TestStruct { id: 2, name: "Empty_t".into(), size: 0, base_id: 0, fields: vec![] });
        let mut d2 = vec![0u8; 8];
        d2[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        let file2 = resource::made(&[("NTRO", m2.build()), ("DATA", d2)]);
        assert!(read(&file2).is_err());

        // 3. Huge struct count in NTRO header
        let mut bad_ntro = vec![0u8; 20];
        bad_ntro[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        let file3 = resource::made(&[("NTRO", bad_ntro), ("DATA", vec![0; 8])]);
        assert!(read(&file3).is_err());
    }

    #[test]
    fn kv3_data_goes_straight_to_kv3_reader() {
        let file = resource::made(&[("DATA", resource::made_kv3(&[("m_name", "models/hero.vmdl")]))]);
        let kv = read_data(&file).unwrap();
        assert_eq!(kv.root.get("m_name").and_then(Node::as_str), Some("models/hero.vmdl"));
    }

    #[test]
    fn inheritance_loop_is_refused() {
        let mut m = ManifestBuilder::new();
        m.structs.push(TestStruct { id: 1, name: "A".into(), size: 4, base_id: 2, fields: vec![] });
        m.structs.push(TestStruct { id: 2, name: "B".into(), size: 4, base_id: 1, fields: vec![] });
        let file = resource::made(&[("NTRO", m.build()), ("DATA", vec![0; 4])]);
        assert!(read(&file).unwrap_err().contains("inheritance loop"));
    }

    #[test]
    #[ignore]
    fn samples_under_env_all_read() {
        let Ok(root) = std::env::var("MM_TEST_NTRO") else { return };
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let p = entry.unwrap().path();
                if p.is_dir() {
                    walk(&p, out);
                } else {
                    out.push(p);
                }
            }
        }
        let mut files = Vec::new();
        walk(std::path::Path::new(&root), &mut files);
        let mut count = 0usize;
        for p in files {
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
            if !matches!(ext, "vmdl_c" | "vmesh_c" | "vagrp_c" | "vanim_c" | "vseq_c" | "vphys_c" | "vmorf_c") {
                continue;
            }
            let bytes = std::fs::read(&p).unwrap();
            let kv = read_data(&bytes).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            assert!(matches!(kv.root.value, Value::Object(_)), "{}: root not an object", p.display());
            count += 1;
        }
        assert!(count > 0);
        println!("read {count} sample resource files cleanly");
    }
}

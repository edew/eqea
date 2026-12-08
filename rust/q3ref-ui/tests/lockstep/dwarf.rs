//! The globals of the C reference module and their types, from its DWARF
//! (build.rs compiles it with -g), as the map for comparing two modules'
//! state: every global and static variable of the module (function-local
//! statics too) is laid out as a list of cells, plain bytes (runs of
//! scalars: ints, floats, chars, enums) and pointers, with the padding
//! left out. The Rust module keeps the C's layouts (repr(C)) and names, so
//! the same cells are read from its copy of each variable.
//!
//! A pointer cell is compared by what it points at, so two address spaces
//! compare: NULL; a function, by name; a `char *`, by the string; another
//! data pointer, by the variable it points into and the offset (or, for an
//! anonymous constant, by the bytes of the pointed-to type).

#![allow(dead_code)]

use std::collections::HashMap;
use std::path::Path;

use gimli::{AttributeValue, EndianSlice, LittleEndian};

type R<'a> = EndianSlice<'a, LittleEndian>;

/// One type, resolved (typedefs, const and volatile looked through).
#[derive(Clone, Debug)]
pub enum T {
    /// a scalar of n bytes (int, float, char, enum, bool ...)
    Scalar { size: u64, float: bool, chr: bool },
    Ptr(PtrTo),
    Struct { name: String, size: u64, fields: Vec<(String, u64, usize)> },
    /// compared as plain bytes
    Union { size: u64 },
    Array { elem: usize, n: u64 },
    /// a type with no size (void, a function)
    Void,
}

#[derive(Clone, Copy, Debug)]
pub enum PtrTo {
    Char,
    Func,
    Void,
    /// a typed data pointer
    Data(usize),
}

/// A variable of the C module.
#[derive(Clone, Debug)]
pub struct Var {
    pub name: String,
    /// the source file's stem ("ui_menu")
    pub file: String,
    /// the function a function-local static is in
    pub func: Option<String>,
    pub external: bool,
    /// address in the C module, relative to the load bias
    pub addr: u64,
    pub ty: usize,
}

impl Var {
    /// The name both modules' variables are matched by: the name for an
    /// external variable, else "file::name" or "file::function::name".
    pub fn key(&self) -> String {
        if self.external {
            return self.name.clone();
        }
        match &self.func {
            Some(f) => format!("{}::{f}::{}", self.file, self.name),
            None => format!("{}::{}", self.file, self.name),
        }
    }
}

/// One cell of a variable's layout.
#[derive(Clone, Copy, Debug)]
pub enum Cell {
    /// plain bytes [off, off + len)
    Bytes(u64, u64),
    /// a pointer at off
    Ptr(u64, PtrTo),
}

pub struct Types {
    pub types: Vec<T>,
    pub vars: Vec<Var>,
}

struct Die {
    tag: gimli::DwTag,
    depth: isize,
    parent: Option<usize>,
    name: Option<String>,
    ty: Option<usize>,
    /// DW_AT_type as a unit offset, before resolution
    ty_off: Option<usize>,
    byte_size: Option<u64>,
    member_off: Option<u64>,
    count: Option<u64>,
    encoding: Option<gimli::DwAte>,
    addr: Option<u64>,
    declaration: bool,
    external: bool,
    spec: Option<usize>,
}

fn sections(file: &[u8]) -> HashMap<String, (usize, usize)> {
    fn rd<T: Copy>(b: &[u8], off: usize) -> T {
        unsafe { std::ptr::read_unaligned(b.as_ptr().add(off) as *const T) }
    }
    let shoff: u64 = rd(file, 0x28);
    let shentsize: u16 = rd(file, 0x3a);
    let shnum: u16 = rd(file, 0x3c);
    let shstrndx: u16 = rd(file, 0x3e);
    let sh = |i: usize| -> (u32, u64, u64) {
        let o = shoff as usize + i * shentsize as usize;
        (rd(file, o), rd(file, o + 0x18), rd(file, o + 0x20))
    };
    let (_, stroff, _) = sh(shstrndx as usize);
    let mut m = HashMap::new();
    for i in 0..shnum as usize {
        let (n, off, size) = sh(i);
        let s = &file[stroff as usize + n as usize..];
        let e = s.iter().position(|&c| c == 0).unwrap();
        m.insert(String::from_utf8_lossy(&s[..e]).to_string(), (off as usize, size as usize));
    }
    m
}

impl Types {
    pub fn read(path: &Path) -> Types {
        let file = std::fs::read(path).unwrap();
        let secs = sections(&file);
        let load = |id: gimli::SectionId| -> Result<R, gimli::Error> {
            Ok(match secs.get(id.name()) {
                Some(&(o, s)) => EndianSlice::new(&file[o..o + s], LittleEndian),
                None => EndianSlice::new(&[], LittleEndian),
            })
        };
        let dwarf = gimli::Dwarf::load(load).unwrap();
        let mut out = Types { types: Vec::new(), vars: Vec::new() };
        let mut units = dwarf.units();
        while let Some(header) = units.next().unwrap() {
            let unit = dwarf.unit(header).unwrap();
            out.read_unit(&dwarf, &unit);
        }
        out
    }

    fn read_unit(&mut self, dwarf: &gimli::Dwarf<R>, unit: &gimli::Unit<R>) {
        let mut dies: Vec<Die> = Vec::new();
        let mut by_off: HashMap<usize, usize> = HashMap::new();
        let mut stack: Vec<usize> = Vec::new();
        let mut depth: isize = 0;
        let mut cu_name = String::new();
        let mut cursor = unit.entries();
        while let Some((delta, e)) = cursor.next_dfs().unwrap() {
            depth += delta;
            while let Some(&top) = stack.last() {
                if dies[top].depth >= depth {
                    stack.pop();
                } else {
                    break;
                }
            }
            let mut d = Die {
                tag: e.tag(),
                depth,
                parent: stack.last().copied(),
                name: None,
                ty: None,
                ty_off: None,
                byte_size: None,
                member_off: None,
                count: None,
                encoding: None,
                addr: None,
                declaration: false,
                external: false,
                spec: None,
            };
            let mut attrs = e.attrs();
            while let Some(a) = attrs.next().unwrap() {
                match a.name() {
                    gimli::DW_AT_name => {
                        if let Ok(s) = dwarf.attr_string(unit, a.value()) {
                            d.name = Some(s.to_string_lossy().to_string());
                        }
                    }
                    gimli::DW_AT_type => {
                        if let AttributeValue::UnitRef(o) = a.value() {
                            d.ty_off = Some(o.0);
                        }
                    }
                    gimli::DW_AT_specification | gimli::DW_AT_abstract_origin => {
                        if let AttributeValue::UnitRef(o) = a.value() {
                            d.spec = Some(o.0);
                        }
                    }
                    gimli::DW_AT_byte_size => d.byte_size = a.udata_value(),
                    gimli::DW_AT_data_member_location => d.member_off = a.udata_value(),
                    gimli::DW_AT_upper_bound => d.count = a.sdata_value().map(|v| (v + 1).max(0) as u64),
                    gimli::DW_AT_count => d.count = a.udata_value(),
                    gimli::DW_AT_encoding => {
                        if let AttributeValue::Encoding(x) = a.value() {
                            d.encoding = Some(x);
                        }
                    }
                    gimli::DW_AT_declaration => d.declaration = true,
                    gimli::DW_AT_external => d.external = true,
                    gimli::DW_AT_location => {
                        if let AttributeValue::Exprloc(expr) = a.value() {
                            let mut ops = expr.operations(unit.encoding());
                            if let Ok(Some(op)) = ops.next() {
                                match op {
                                    gimli::Operation::Address { address } => d.addr = Some(address),
                                    gimli::Operation::AddressIndex { index } => {
                                        d.addr = dwarf.address(unit, index).ok();
                                    }
                                    _ => {}
                                }
                                // only a plain address: not DW_OP_addr; DW_OP_stack_value ...
                                if !matches!(ops.next(), Ok(None)) {
                                    d.addr = None;
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            if d.tag == gimli::DW_TAG_compile_unit {
                cu_name = d.name.clone().unwrap_or_default();
            }
            let i = dies.len();
            by_off.insert(e.offset().0, i);
            dies.push(d);
            stack.push(i);
        }
        for d in dies.iter_mut() {
            d.ty = d.ty_off.and_then(|o| by_off.get(&o).copied());
        }
        let file = Path::new(&cu_name).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let mut memo: HashMap<usize, usize> = HashMap::new();
        for i in 0..dies.len() {
            if dies[i].tag != gimli::DW_TAG_variable || dies[i].addr.is_none() {
                continue;
            }
            // the definition may name its declaration (DW_AT_specification)
            let mut name = dies[i].name.clone();
            let mut ty = dies[i].ty;
            let mut external = dies[i].external;
            if let Some(s) = dies[i].spec.and_then(|o| by_off.get(&o).copied()) {
                name = name.or(dies[s].name.clone());
                ty = ty.or(dies[s].ty);
                external |= dies[s].external;
            }
            let (Some(name), Some(ty)) = (name, ty) else { continue };
            // a function-local static: the enclosing subprogram
            let mut func = None;
            let mut p = dies[i].parent;
            while let Some(pi) = p {
                if dies[pi].tag == gimli::DW_TAG_subprogram {
                    let mut n = dies[pi].name.clone();
                    if n.is_none() {
                        if let Some(s) = dies[pi].spec.and_then(|o| by_off.get(&o).copied()) {
                            n = dies[s].name.clone();
                        }
                    }
                    func = n;
                    break;
                }
                p = dies[pi].parent;
            }
            let t = self.resolve(&dies, ty, &mut memo);
            self.vars.push(Var { name, file: file.clone(), func, external, addr: dies[i].addr.unwrap(), ty: t });
        }
    }

    fn resolve(&mut self, dies: &[Die], i: usize, memo: &mut HashMap<usize, usize>) -> usize {
        if let Some(&t) = memo.get(&i) {
            return t;
        }
        let d = &dies[i];
        let tag = d.tag;
        // typedef, const, volatile: the type they name
        if tag == gimli::DW_TAG_typedef || tag == gimli::DW_TAG_const_type || tag == gimli::DW_TAG_volatile_type {
            let t = match d.ty {
                Some(n) => self.resolve(dies, n, memo),
                None => self.push(T::Void),
            };
            memo.insert(i, t);
            return t;
        }
        // reserve the slot first (structs refer to themselves through pointers)
        let slot = self.push(T::Void);
        memo.insert(i, slot);
        let t = match tag {
            gimli::DW_TAG_base_type | gimli::DW_TAG_enumeration_type => {
                let enc = d.encoding;
                T::Scalar {
                    size: d.byte_size.unwrap_or(4),
                    float: enc == Some(gimli::DW_ATE_float),
                    chr: enc == Some(gimli::DW_ATE_signed_char) || enc == Some(gimli::DW_ATE_unsigned_char),
                }
            }
            gimli::DW_TAG_pointer_type => {
                let to = match d.ty {
                    None => PtrTo::Void,
                    Some(n) => {
                        let mut m = n;
                        // look through typedef/const/volatile for char and functions
                        loop {
                            let t = dies[m].tag;
                            if (t == gimli::DW_TAG_typedef || t == gimli::DW_TAG_const_type || t == gimli::DW_TAG_volatile_type)
                                && dies[m].ty.is_some()
                            {
                                m = dies[m].ty.unwrap();
                            } else {
                                break;
                            }
                        }
                        let dm = &dies[m];
                        if dm.tag == gimli::DW_TAG_subroutine_type {
                            PtrTo::Func
                        } else if dm.tag == gimli::DW_TAG_base_type
                            && (dm.encoding == Some(gimli::DW_ATE_signed_char) || dm.encoding == Some(gimli::DW_ATE_unsigned_char))
                        {
                            PtrTo::Char
                        } else if matches!(dm.tag, gimli::DW_TAG_typedef | gimli::DW_TAG_const_type | gimli::DW_TAG_volatile_type) {
                            PtrTo::Void
                        } else {
                            PtrTo::Data(self.resolve(dies, m, memo))
                        }
                    }
                };
                T::Ptr(to)
            }
            gimli::DW_TAG_structure_type => {
                let mut fields = Vec::new();
                for (j, c) in dies.iter().enumerate().skip(i + 1) {
                    if c.depth <= d.depth {
                        break;
                    }
                    if c.parent == Some(i) && c.tag == gimli::DW_TAG_member {
                        let ft = match c.ty {
                            Some(n) => self.resolve(dies, n, memo),
                            None => self.push(T::Void),
                        };
                        let _ = j;
                        fields.push((c.name.clone().unwrap_or_default(), c.member_off.unwrap_or(0), ft));
                    }
                }
                T::Struct { name: d.name.clone().unwrap_or_default(), size: d.byte_size.unwrap_or(0), fields }
            }
            gimli::DW_TAG_union_type => T::Union { size: d.byte_size.unwrap_or(0) },
            gimli::DW_TAG_array_type => {
                let elem = match d.ty {
                    Some(n) => self.resolve(dies, n, memo),
                    None => self.push(T::Void),
                };
                // the subranges, outermost first
                let mut dims = Vec::new();
                for c in dies.iter().skip(i + 1) {
                    if c.depth <= d.depth {
                        break;
                    }
                    if c.tag == gimli::DW_TAG_subrange_type && c.depth == d.depth + 1 {
                        dims.push(c.count.unwrap_or(0));
                    }
                }
                let mut t = elem;
                for &n in dims.iter().skip(1).rev() {
                    t = self.push(T::Array { elem: t, n });
                }
                T::Array { elem: t, n: dims.first().copied().unwrap_or(0) }
            }
            _ => T::Void,
        };
        self.types[slot] = t;
        slot
    }

    fn push(&mut self, t: T) -> usize {
        self.types.push(t);
        self.types.len() - 1
    }

    pub fn size(&self, t: usize) -> u64 {
        match &self.types[t] {
            T::Scalar { size, .. } => *size,
            T::Ptr(_) => 8,
            T::Struct { size, .. } => *size,
            T::Union { size } => *size,
            T::Array { elem, n } => self.size(*elem) * n,
            T::Void => 0,
        }
    }

    /// The cells of a value of type t at offset base, appended to out
    /// (adjacent byte cells merged).
    pub fn cells(&self, t: usize, base: u64, out: &mut Vec<Cell>) {
        match &self.types[t] {
            T::Scalar { size, .. } => push_bytes(out, base, *size),
            T::Union { size } => push_bytes(out, base, *size),
            T::Ptr(p) => out.push(Cell::Ptr(base, *p)),
            T::Struct { fields, .. } => {
                for (_, off, ft) in fields {
                    self.cells(*ft, base + off, out);
                }
            }
            T::Array { elem, n } => {
                let es = self.size(*elem);
                if self.plain(*elem) {
                    // no padding, no pointers: one run
                    push_bytes(out, base, es * n);
                } else {
                    for k in 0..*n {
                        self.cells(*elem, base + k * es, out);
                    }
                }
            }
            T::Void => {}
        }
    }

    /// A type that is all scalars with no padding.
    fn plain(&self, t: usize) -> bool {
        match &self.types[t] {
            T::Scalar { .. } => true,
            T::Array { elem, .. } => self.plain(*elem),
            T::Struct { size, fields, .. } => {
                let mut at = 0;
                for (_, off, ft) in fields {
                    if *off != at || !self.plain(*ft) {
                        return false;
                    }
                    at = off + self.size(*ft);
                }
                at == *size
            }
            _ => false,
        }
    }

    /// A field of a struct type: its offset and type.
    pub fn field(&self, t: usize, name: &str) -> (u64, usize) {
        match &self.types[t] {
            T::Struct { fields, .. } => {
                for (n, off, ft) in fields {
                    if n == name {
                        return (*off, *ft);
                    }
                }
                panic!("no field {name}")
            }
            _ => panic!("field {name} of a non-struct"),
        }
    }

    /// The type a pointer type points to.
    pub fn pointee(&self, t: usize) -> usize {
        match &self.types[t] {
            T::Ptr(PtrTo::Data(x)) => *x,
            _ => panic!("not a typed data pointer"),
        }
    }

    /// The array's element type.
    pub fn elem(&self, t: usize) -> usize {
        match &self.types[t] {
            T::Array { elem, .. } => *elem,
            _ => panic!("not an array"),
        }
    }

    pub fn var(&self, key: &str) -> &Var {
        self.vars.iter().find(|v| v.key() == key).unwrap_or_else(|| panic!("no variable {key}"))
    }

    /// The path of the scalar at off in a value of type t ("menu.items[3]"),
    /// and the type of that scalar.
    pub fn path_at(&self, t: usize, off: u64) -> (String, usize) {
        match &self.types[t] {
            T::Struct { fields, .. } => {
                for (name, foff, ft) in fields {
                    let fs = self.size(*ft);
                    if off >= *foff && off < foff + fs.max(1) {
                        let (p, st) = self.path_at(*ft, off - foff);
                        return (format!(".{name}{p}"), st);
                    }
                }
                (format!("+{off}"), t)
            }
            T::Array { elem, .. } => {
                let es = self.size(*elem).max(1);
                let (p, st) = self.path_at(*elem, off % es);
                (format!("[{}]{p}", off / es), st)
            }
            _ => {
                if off == 0 {
                    (String::new(), t)
                } else {
                    (format!("+{off}"), t)
                }
            }
        }
    }
}

fn push_bytes(out: &mut Vec<Cell>, off: u64, len: u64) {
    if len == 0 {
        return;
    }
    if let Some(Cell::Bytes(o, l)) = out.last_mut() {
        if *o + *l == off {
            *l += len;
            return;
        }
    }
    out.push(Cell::Bytes(off, len));
}

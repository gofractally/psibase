//! Decode LLVM DWARF before inserting probes. All PCs are offsets from the
//! original code section. The transformed module is for a disposable run only.
use gimli::{self as g, AttributeValue as A, EndianSlice, LittleEndian, Operation};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use wasm_encoder::{
    self as w, Instruction as I,
    reencode::{self, Reencode},
};
use wasmparser::{Operator, Parser, Payload, ValType as V};
type Reader<'a> = EndianSlice<'a, LittleEndian>;
type Dwarf<'a> = g::Dwarf<Reader<'a>>;
type Unit<'a> = g::Unit<Reader<'a>>;
type Err = reencode::Error<String>;

#[derive(Clone, Serialize, Default)]
struct Place {
    path: String,
    line: u32,
    column: u32,
}
#[derive(Clone, Serialize, Default)]
struct Ty {
    name: String,
    size: usize,
    kind: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    members: Vec<(String, usize, Ty)>,
}
#[derive(Clone, Serialize, Default)]
struct Variable {
    name: String,
    ty: Ty,
    location: Vec<(String, i64)>,
    start: u64,
    end: u64,
    decl: u64,
    param: bool,
}
#[derive(Clone, Serialize, Default)]
struct Procedure {
    name: String,
    base: Vec<(String, i64)>,
    locals: Vec<Variable>,
}
#[derive(Serialize)]
struct Site {
    #[serde(flatten)]
    place: Place,
    pc: u64,
    function: usize,
}
#[derive(Default, Serialize)]
struct Index {
    sites: Vec<Site>,
    functions: Vec<Procedure>,
    #[serde(skip)]
    lines: BTreeMap<u64, Place>,
    #[serde(skip)]
    ranges: BTreeMap<u64, (u64, usize)>,
}
fn text<'a>(dw: &Dwarf<'a>, u: &Unit<'a>, attr: Option<A<Reader<'a>>>) -> Option<String> {
    let s = dw.attr_string(u, attr?).ok()?;
    Some(s.to_string_lossy().into_owned())
}
fn ty<'a>(dw: &Dwarf<'a>, u: &Unit<'a>, attr: Option<A<Reader<'a>>>, depth: u32) -> Option<Ty> {
    if depth > 9 {
        return None;
    }
    let A::UnitRef(off) = attr? else { return None };
    let entry = u.entry(off).ok()?;
    let attr = |name| entry.attr_value(name).ok().flatten();
    let name = text(dw, u, attr(g::DW_AT_name)).unwrap_or_default();
    let size = attr(g::DW_AT_byte_size)
        .and_then(|x| x.udata_value())
        .unwrap_or(0) as usize;
    let mut t = Ty {
        name,
        size,
        ..Default::default()
    };
    t.kind = match entry.tag() {
        g::DW_TAG_typedef
        | g::DW_TAG_const_type
        | g::DW_TAG_volatile_type
        | g::DW_TAG_restrict_type => {
            let mut x = ty(dw, u, attr(g::DW_AT_type), depth + 1)?;
            if !t.name.is_empty() {
                x.name = t.name
            }
            return Some(x);
        }
        g::DW_TAG_pointer_type | g::DW_TAG_reference_type | g::DW_TAG_rvalue_reference_type => {
            if t.name.is_empty() {
                t.name = "pointer".into()
            }
            t.size = 4;
            "pointer"
        }
        g::DW_TAG_structure_type | g::DW_TAG_class_type
            if depth < 2
                || (depth < 9
                    && [
                        "String",
                        "Vec<u8,",
                        "RawVec<",
                        "RawVecInner<",
                        "NonNull<",
                        "Unique<",
                    ]
                    .iter()
                    .any(|prefix| t.name.starts_with(prefix))) =>
        {
            let mut tree = u.entries_tree(Some(off)).ok()?;
            let mut iter = tree.root().ok()?.children();
            while let Ok(Some(child)) = iter.next() {
                let m = child.entry();
                if m.tag() != g::DW_TAG_member {
                    continue;
                }
                let Some(pos) = m
                    .attr_value(g::DW_AT_data_member_location)
                    .ok()
                    .flatten()
                    .and_then(|x| x.udata_value())
                else {
                    continue;
                };
                let mn = text(dw, u, m.attr_value(g::DW_AT_name).ok()?).unwrap_or_default();
                if let Some(field) = ty(dw, u, m.attr_value(g::DW_AT_type).ok()?, depth + 1) {
                    t.members.push((mn, pos as usize, field));
                }
                if t.members.len() >= 12 {
                    break;
                }
            }
            "struct"
        }
        g::DW_TAG_base_type => match attr(g::DW_AT_encoding) {
            Some(A::Encoding(g::DW_ATE_float)) => "float",
            Some(A::Encoding(g::DW_ATE_signed | g::DW_ATE_signed_char)) => "int",
            Some(A::Encoding(g::DW_ATE_boolean)) => "bool",
            _ => "uint",
        },
        g::DW_TAG_enumeration_type => "uint",
        _ => "unknown",
    }
    .into();
    Some(t)
}
fn ops(enc: g::Encoding, loc: g::Expression<Reader>) -> Vec<(String, i64)> {
    let mut e = loc.operations(enc);
    let mut v = Vec::new();
    while let Ok(Some(op)) = e.next() {
        let pair = match op {
            Operation::WasmLocal { index } => ("local", index as i64),
            Operation::WasmGlobal { index } => ("global", index as i64),
            Operation::FrameOffset { offset } => ("frame", offset),
            Operation::Address { address } => ("value", address as i64),
            Operation::UnsignedConstant { value } => ("value", value as i64),
            Operation::SignedConstant { value } => ("value", value),
            Operation::PlusConstant { value } => ("add", value as i64),
            Operation::Deref { size, .. } => ("deref", size as i64),
            Operation::StackValue => ("direct", 0),
            _ => return vec![],
        };
        v.push((pair.0.into(), pair.1));
    }
    v
}
fn matching(paths: &[String], full: &str) -> Option<String> {
    paths
        .iter()
        .filter(|p| {
            full == *p
                || full
                    .strip_suffix(p.as_str())
                    .is_some_and(|s| s.ends_with('/'))
        })
        .max_by_key(|p| p.len())
        .cloned()
}
fn map_unit<'a>(dw: &Dwarf<'a>, u: &Unit<'a>, paths: &[String], idx: &mut Index) -> g::Result<()> {
    let Some(lines) = u.line_program.clone() else {
        return Ok(());
    };
    let mut names = BTreeMap::new();
    let h = lines.header();
    for i in 0..=h.file_names().len() as u64 {
        let Some(f) = h.file(i) else { continue };
        let Some(file) = text(dw, u, Some(f.path_name())) else {
            continue;
        };
        let dir = text(dw, u, f.directory(h)).unwrap_or_default();
        let full = format!("{dir}/{file}");
        if let Some(p) = matching(paths, &full) {
            names.insert(i, p);
        }
    }
    if names.is_empty() {
        return Ok(());
    }
    let mut rows = lines.rows();
    let mut selected = BTreeSet::new();
    while let Some((_, r)) = rows.next_row()? {
        let Some(path) = names.get(&r.file_index()) else {
            continue;
        };
        if r.end_sequence()
            || r.address() == 0
            || r.address() >= u32::MAX as u64
            || (!r.is_stmt() && !r.prologue_end())
        {
            continue;
        }
        let Some(n) = r.line() else { continue };
        let column = match r.column() {
            g::ColumnType::Column(c) => c.get() as u32,
            _ => 0,
        };
        if column == 0 && !r.prologue_end() {
            continue;
        }
        let pc = r.address();
        selected.insert(pc);
        idx.lines.insert(
            pc,
            Place {
                path: path.clone(),
                line: n.get() as u32,
                column,
            },
        );
    }
    if selected.is_empty() {
        return Ok(());
    }
    let mut it = u.entries();
    let mut depth = 0isize;
    let mut active = None;
    let mut scopes: Vec<(isize, u64, u64)> = vec![];
    while let Some((delta, e)) = it.next_dfs()? {
        depth += delta;
        while scopes.last().is_some_and(|s| s.0 >= depth) {
            scopes.pop();
        }
        if scopes.is_empty() {
            active = None
        }
        // C++ methods commonly put names and types on the declaration.
        // Inlined Rust arguments can do the same on the abstract instance.
        let attr = |tag| e.attr_value(tag).ok().flatten();
        let inherited = |tag| {
            attr(tag).or_else(|| {
                let A::UnitRef(off) =
                    attr(g::DW_AT_specification).or_else(|| attr(g::DW_AT_abstract_origin))?
                else {
                    return None;
                };
                u.entry(off).ok()?.attr_value(tag).ok()?
            })
        };
        let name = || text(dw, u, inherited(g::DW_AT_name)).unwrap_or_default();
        match e.tag() {
            g::DW_TAG_subprogram => {
                active = None;
                let mut ranges = dw.die_ranges(u, e)?;
                while let Some(r) = ranges.next()? {
                    if r.begin >= r.end || selected.range(r.begin..r.end).next().is_none() {
                        continue;
                    }
                    let base = if let Some(A::Exprloc(expr)) = attr(g::DW_AT_frame_base) {
                        ops(u.encoding(), expr)
                    } else {
                        vec![]
                    };
                    let number = idx.functions.len();
                    idx.functions.push(Procedure {
                        name: name(),
                        base,
                        locals: Vec::new(),
                    });
                    idx.ranges.insert(r.begin, (r.end, number));
                    active = Some(number);
                    scopes.push((depth, r.begin, r.end));
                    break;
                }
            }
            g::DW_TAG_lexical_block | g::DW_TAG_inlined_subroutine if active.is_some() => {
                if let Some(r) = dw.die_ranges(u, e)?.next()? {
                    scopes.push((depth, r.begin, r.end))
                }
            }
            g::DW_TAG_formal_parameter | g::DW_TAG_variable if active.is_some() => {
                let Some(&(_, start, end)) = scopes.last() else {
                    continue;
                };
                let name = name();
                if name.is_empty() || name.starts_with("__") || name.len() > 120 {
                    continue;
                }
                let Some(vty) = ty(dw, u, inherited(g::DW_AT_type), 0) else {
                    continue;
                };
                let proc = &mut idx.functions[active.unwrap()];
                if proc.locals.len() >= 128 {
                    continue;
                }
                let v = Variable {
                    name,
                    ty: vty,
                    start,
                    end,
                    decl: attr(g::DW_AT_decl_line)
                        .and_then(|x| x.udata_value())
                        .unwrap_or(0),
                    param: e.tag() == g::DW_TAG_formal_parameter,
                    ..Default::default()
                };
                match attr(g::DW_AT_location) {
                    Some(A::Exprloc(expr)) => proc.locals.push(Variable {
                        location: ops(u.encoding(), expr),
                        ..v
                    }),
                    Some(loc) => {
                        if let Some(mut list) = dw.attr_locations(u, loc)? {
                            while let Some(l) = list.next()? {
                                proc.locals.push(Variable {
                                    location: ops(u.encoding(), l.data),
                                    start: start.max(l.range.begin),
                                    end: end.min(l.range.end),
                                    ..v.clone()
                                });
                                if proc.locals.len() >= 128 {
                                    break;
                                }
                            }
                        }
                    }
                    None => proc.locals.push(v),
                }
            }
            _ => {}
        }
    }
    Ok(())
}
// One synchronous import takes a site number, a local index or event tag,
// and the raw Wasm bits. Only the locals named by DWARF are read.
struct Probes {
    idx: Index,
    code: usize,
    imported: u32,
    hook_type: u32,
    has_imports: bool,
    signatures: Vec<wasmparser::FuncType>,
    funcs: Vec<usize>,
    next: usize,
}
fn marker(f: &mut w::Function, hook: u32, site: i32, kind: i32) {
    f.instruction(&I::I32Const(site))
        .instruction(&I::I32Const(kind))
        .instruction(&I::I64Const(0))
        .instruction(&I::Call(hook));
}
impl Reencode for Probes {
    type Error = String;
    fn function_index(&mut self, i: u32) -> Result<u32, Err> {
        Ok(i + u32::from(i >= self.imported))
    }
    fn parse_type_section(
        &mut self,
        t: &mut w::TypeSection,
        r: wasmparser::TypeSectionReader<'_>,
    ) -> Result<(), Err> {
        reencode::utils::parse_type_section(self, t, r)?;
        self.hook_type = t.len();
        t.ty()
            .function([w::ValType::I32, w::ValType::I32, w::ValType::I64], []);
        Ok(())
    }
    fn parse_import_section(
        &mut self,
        t: &mut w::ImportSection,
        r: wasmparser::ImportSectionReader<'_>,
    ) -> Result<(), Err> {
        reencode::utils::parse_import_section(self, t, r)?;
        t.import(
            "env",
            "__pside_debug",
            w::EntityType::Function(self.hook_type),
        );
        Ok(())
    }
    fn intersperse_section_hook(
        &mut self,
        m: &mut w::Module,
        after: Option<w::SectionId>,
        _before: Option<w::SectionId>,
    ) -> Result<(), Err> {
        if !self.has_imports && after == Some(w::SectionId::Type) {
            let mut t = w::ImportSection::new();
            t.import(
                "env",
                "__pside_debug",
                w::EntityType::Function(self.hook_type),
            );
            m.section(&t);
        }
        Ok(())
    }
    fn parse_custom_section(
        &mut self,
        _: &mut w::Module,
        _: wasmparser::CustomSectionReader<'_>,
    ) -> Result<(), Err> {
        Ok(())
    }
    fn parse_function_body(
        &mut self,
        out: &mut w::CodeSection,
        body: wasmparser::FunctionBody<'_>,
    ) -> Result<(), Err> {
        let sig = self.signatures[self.funcs[self.next]].clone();
        self.next += 1;
        let start = (body.range().start - self.code) as u64;
        let end = (body.range().end - self.code) as u64;
        let Some((&pc, _)) = self.idx.lines.range(start..end).next() else {
            return reencode::utils::parse_function_body(self, out, body);
        };
        let Some((_, &(limit, func))) = self
            .idx
            .ranges
            .range(..=pc)
            .next_back()
            .filter(|(_, v)| pc < v.0)
        else {
            return reencode::utils::parse_function_body(self, out, body);
        };
        let info = &self.idx.functions[func];
        let mut regs = BTreeSet::new();
        for (op, k) in info
            .base
            .iter()
            .chain(info.locals.iter().flat_map(|v| v.location.iter()))
        {
            if op == "local" {
                regs.insert(*k as usize);
            }
        }
        let mut kinds = sig.params().to_vec();
        for x in body.get_locals_reader()? {
            let (n, k) = x?;
            if kinds.len() + n as usize > 100_000 {
                return Err(Err::UserError("Too many locals".into()));
            }
            kinds.resize(kinds.len() + n as usize, k);
        }
        let mut f = self.new_function_with_parsed_locals(&body)?;
        let hook = self.imported;
        marker(&mut f, hook, func as i32, -1);
        let block = match sig.results() {
            [] => Some(w::BlockType::Empty),
            [kind] => Some(w::BlockType::Result(self.val_type(*kind)?)),
            _ => None,
        };
        // An outer block makes a branch to the implicit function label run
        // the same epilogue as fallthrough. Explicit returns leave directly.
        if let Some(b) = block {
            f.instruction(&I::Block(b));
        }
        let mut r = body.get_operators_reader()?;
        while !r.eof() {
            let p = (r.original_position() - self.code) as u64;
            let op = r.read()?;
            if let Some(place) = self.idx.lines.get(&p).filter(|_| p < limit) {
                let site = self.idx.sites.len() as i32;
                self.idx.sites.push(Site {
                    place: place.clone(),
                    pc: p,
                    function: func,
                });
                for &k in &regs {
                    let ext = match kinds.get(k) {
                        Some(V::I32) => Some(I::I64ExtendI32U),
                        Some(V::I64) => None,
                        Some(V::F32) => Some(I::I32ReinterpretF32),
                        Some(V::F64) => Some(I::I64ReinterpretF64),
                        _ => continue,
                    };
                    f.instruction(&I::I32Const(site))
                        .instruction(&I::I32Const(k as i32))
                        .instruction(&I::LocalGet(k as u32));
                    if let Some(a) = ext {
                        f.instruction(&a);
                    }
                    if kinds[k] == V::F32 {
                        f.instruction(&I::I64ExtendI32U);
                    }
                    f.instruction(&I::Call(hook));
                }
                marker(&mut f, hook, site, -3);
            }
            if r.eof() {
                if block.is_some() {
                    f.instruction(&I::End);
                }
                marker(&mut f, hook, func as i32, -2);
            } else if matches!(
                op,
                Operator::Return
                    | Operator::ReturnCall { .. }
                    | Operator::ReturnCallIndirect { .. }
                    | Operator::ReturnCallRef { .. }
            ) {
                marker(&mut f, hook, func as i32, -2);
            }
            f.instruction(&self.instruction(op)?);
        }
        out.function(&f);
        Ok(())
    }
}
fn instrument(bytes: &[u8], paths: &[String]) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut sections = BTreeMap::new();
    let mut p = Probes {
        idx: Index::default(),
        code: 0,
        imported: 0,
        hook_type: 0,
        has_imports: false,
        signatures: vec![],
        funcs: vec![],
        next: 0,
    };
    wasmparser::Validator::new().validate_all(bytes)?;
    for item in Parser::new(0).parse_all(bytes) {
        match item? {
            Payload::CustomSection(s) => {
                sections.insert(s.name(), s.data());
            }
            Payload::CodeSectionStart { range, .. } => p.code = range.start,
            Payload::TypeSection(s) => {
                for t in s.into_iter_err_on_gc_types() {
                    p.signatures.push(t?);
                }
            }
            Payload::FunctionSection(s) => {
                for f in s {
                    p.funcs.push(f? as usize);
                }
            }
            Payload::ImportSection(s) => {
                p.has_imports = true;
                for imp in s.into_imports() {
                    let imp = imp?;
                    if imp.name == "__pside_debug" {
                        return Err("Reserved debugger import".into());
                    }
                    if matches!(imp.ty, wasmparser::TypeRef::Func(_)) {
                        p.imported += 1;
                    }
                }
            }
            _ => {}
        }
    }
    let dwarf = Dwarf::load(|id| {
        Ok::<_, g::Error>(Reader::new(
            sections.get(id.name()).copied().unwrap_or_default(),
            LittleEndian,
        ))
    })?;
    let mut units = dwarf.units();
    while let Some(h) = units.next()? {
        let unit = dwarf.unit(h)?;
        map_unit(&dwarf, &unit, paths, &mut p.idx)?;
    }
    let mut module = w::Module::new();
    p.parse_core_module(&mut module, Parser::new(0), bytes)
        .map_err(|e| e.to_string())?;
    if p.idx.sites.is_empty() {
        return Err("No executable project lines found in this module's DWARF".into());
    }
    let mut result = vec![0u8; 4];
    serde_json::to_writer(&mut result, &p.idx)?;
    let position = result.len() as u32;
    result[..4].copy_from_slice(&position.to_le_bytes());
    result.extend(module.finish());
    Ok(result)
}
// A fresh, single-use instance decodes one bounded compiler output. Keep all
// pointers inside Wasm and return one buffer with JSON followed by the module.
#[unsafe(no_mangle)]
pub extern "C" fn allocate(n: usize) -> *mut u8 {
    vec![0; n].leak().as_mut_ptr()
}
/// # Safety
/// The host must provide the initialized, contiguous allocation from
/// `allocate(n)` with `split <= n`. One instance serves one compilation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn probe(ptr: *const u8, n: usize, split: usize) -> u64 {
    let buf = unsafe { std::slice::from_raw_parts(ptr, n) };
    let result = (|| {
        let paths = serde_json::from_slice::<Vec<String>>(&buf[..split])?;
        instrument(&buf[split..], &paths)
    })();
    let bytes = result
        .unwrap_or_else(|e| [vec![0; 4], e.to_string().into_bytes()].concat())
        .leak();
    (bytes.len() as u64) << 32 | bytes.as_ptr() as u64
}

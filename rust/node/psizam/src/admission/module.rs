//! psizam's `binary_parser` over a module's sections, statement for
//! statement, under `NativeVMOptions`.
//!
//! Source: `psizam/detail/parser.hpp` (`parse_module` and the `parse_*`
//! functions it calls; line numbers in comments are of psizam 412cf0b),
//! `psizam/execution_profile.hpp`, `psizam/types.hpp`.
//!
//! What is behind a proposal switch that `NativeVMOptions` turns off is not
//! ported: the switch's refusal is.

use crate::admission::body;
use crate::admission::claim::Notes;
use crate::admission::options::{policy, VmOptions};
use crate::admission::reader::{check, Fail, Ptr, R};
use crate::admission::writer::Writer;
use crate::admission::EXTERNREF_NOT_ENABLED;

pub(crate) const I32: u8 = 0x7f;
pub(crate) const I64: u8 = 0x7e;
pub(crate) const F32: u8 = 0x7d;
pub(crate) const F64: u8 = 0x7c;
pub(crate) const V128: u8 = 0x7b;
pub(crate) const FUNCREF: u8 = 0x70;
pub(crate) const EXTERNREF: u8 = 0x6f;
pub(crate) const EXNREF: u8 = 0x69;
/// `types::pseudo`: the empty block type.
pub(crate) const PSEUDO: u8 = 0x40;

const OP_END: u8 = 0x0b;
const OP_GET_GLOBAL: u8 = 0x23;
const OP_I32_CONST: u8 = 0x41;
const OP_I64_CONST: u8 = 0x42;
const OP_F32_CONST: u8 = 0x43;
const OP_F64_CONST: u8 = 0x44;
const OP_REF_NULL: u8 = 0xd0;
const OP_REF_FUNC: u8 = 0xd2;
const OP_VECTOR_PREFIX: u8 = 0xfd;

// execution_profile.hpp
const EXECUTION_PROFILE_SECTION: &[u8] = b"psizam.execution";
const MEMORY16_P16_V1: u32 = 0x0010_1001;
const MEMORY16_P32_V1: u32 = 0x0020_1001;
pub(crate) const MEMORY16_ADDRESS_MASK: u32 = 0xffff;

pub(crate) fn is_memory16_profile(profile: u32) -> bool {
    profile == MEMORY16_P16_V1 || profile == MEMORY16_P32_V1
}

/// `get_size_for_type` (parser.hpp:29)
pub(crate) fn size_for_type(ty: u8) -> u32 {
    match ty {
        I32 | F32 => 4,
        I64 | F64 | FUNCREF | EXTERNREF | EXNREF => 8,
        V128 => 16,
        _ => 0,
    }
}

/// `max_func_local_bytes_checker` over a function's parameters
/// (parser.hpp:112): the bytes they take of the stack, held to `limit` as
/// each is added. What the count of a body's locals and operands starts
/// from.
pub(crate) fn param_bytes(params: &[u8], limit: u32) -> R<u32> {
    let mut local_bytes: u32 = 0;
    if policy::COUNT_PARAMS {
        for &param in params {
            let bytes = size_for_type(param);
            local_bytes = local_bytes.wrapping_add(bytes);
            check(
                local_bytes <= limit && local_bytes >= bytes,
                "local variable limit exceeded",
            )?;
        }
    }
    Ok(local_bytes)
}

/// NO CODE WRITES THE REFERENCE TYPE `externref`
/// (gofractally/psibase#3420). THE NODE'S OWN RULE, asked of every code, a
/// service's and a claim's, and no part of psizam's parser, which takes the
/// type wherever it takes funcref.
///
/// It is asked WHEREVER A MODULE WRITES A TYPE, of the type that is
/// written: a parameter and a result of a function type, a global, a group
/// of locals (whatever its count), the type of a block, of a loop and of
/// an `if`, the type a `select` states, the type of a table's elements,
/// the type an element segment states, and the type `ref.null` is the null
/// of, in a function and in a constant expression. With none of those a
/// module has no value of the type: no host function takes or gives one,
/// and a module imports nothing but functions.
///
/// Why: such a value could be the null alone, so the type buys an author
/// nothing; and the engine keeps what an external reference refers to in a
/// collected heap, which a node's engines are made without. A module with
/// a global of the type asks a pool of the node for such a heap, and the
/// pool has none.
pub(crate) fn no_externref(ty: u8) -> R<()> {
    check(ty != EXTERNREF, EXTERNREF_NOT_ENABLED)
}

/// The value types the parser accepts in a function type's parameters, a
/// global and a local: exnref only with exception handling, which is off.
/// (`externref` is among them, as in psizam: [`no_externref`] is asked
/// beside this.)
fn is_value_type(ty: u8) -> bool {
    ty == I32
        || ty == I64
        || ty == F32
        || ty == F64
        || ty == FUNCREF
        || ty == EXTERNREF
        || (ty == EXNREF && policy::EXCEPTION_HANDLING)
        || (ty == V128 && policy::SIMD)
}

#[derive(Debug, Default)]
pub(crate) struct FuncType {
    pub params: Vec<u8>,
    pub results: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExternalKind {
    Function,
    Table,
    Memory,
    Global,
}

#[derive(Debug)]
pub(crate) struct Import<'a> {
    pub module: &'a [u8],
    pub field: &'a [u8],
    pub kind: ExternalKind,
    /// The type index of a function import.
    pub func_type: u32,
}

#[derive(Debug)]
pub(crate) struct Export<'a> {
    pub field: &'a [u8],
    /// The byte of the export's kind: 0 is a function.
    pub kind: u8,
    pub index: u32,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Table {
    pub element_type: u8,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Memory {
    pub initial: u32,
    pub has_maximum: bool,
    pub maximum: u32,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Global {
    pub content_type: u8,
    pub mutable: bool,
}

/// A function body as `parse_function_body` leaves it for the code pass.
pub(crate) struct Body {
    /// (count, type) of each group of locals.
    pub locals: Vec<(u32, u8)>,
    /// Where the instructions begin and how many bytes they are.
    pub start: usize,
    pub size: u32,
    /// `max_func_local_bytes_checker::_count` after parameters and locals.
    pub local_bytes: u32,
}

/// What psizam's `module` holds that admission reads.
#[derive(Default)]
pub(crate) struct Module<'a> {
    pub types: Vec<FuncType>,
    pub imports: Vec<Import<'a>>,
    /// The type index of each function the module defines.
    pub functions: Vec<u32>,
    pub tables: Vec<Table>,
    pub memories: Vec<Memory>,
    pub globals: Vec<Global>,
    pub exports: Vec<Export<'a>>,
    /// The reference type of each element segment.
    pub elements: Vec<u8>,
    /// The number of function bodies (`code.size()`).
    pub code: usize,
    /// The number of data segments (`data.size()`).
    pub data: usize,
    pub datacount: Option<u32>,
    pub execution_profile: u32,
    pub imported_functions: u32,
    pub imported_globals: u32,
    /// `_declared_functions`: referenced outside the bodies.
    pub declared_functions: Vec<bool>,
    /// `byte_stack_usage` of each body, in order.
    pub costs: Vec<u32>,
    /// What `max_branch_local_pairs` limits, for each body.
    pub pairs: Vec<u64>,
}

impl<'a> Module<'a> {
    /// `get_functions_total()`
    pub(crate) fn functions_total(&self) -> u32 {
        // Both are bounded by the module's size, far below 2^32.
        self.imported_functions
            .wrapping_add(self.functions.len() as u32)
    }

    /// `get_function_type_index(index)`
    fn function_type_index(&self, index: u32) -> R<u32> {
        if index < self.imported_functions {
            let mut function = 0u32;
            for entry in &self.imports {
                if entry.kind == ExternalKind::Function {
                    if function == index {
                        return Ok(entry.func_type);
                    }
                    function += 1;
                }
            }
            return Err(Fail::Psizam("imported function index out of range"));
        }
        let local = (index - self.imported_functions) as usize;
        check(local < self.functions.len(), "function index out of range")?;
        Ok(self.functions[local])
    }

    /// `get_function_type(index)`: `types.at(...)` throws `std::out_of_range`
    /// for a type index that is not there. (Not reachable: every type index
    /// is checked when it is read.)
    pub(crate) fn function_type(&self, index: u32) -> R<&FuncType> {
        let type_index = self.function_type_index(index)?;
        self.types
            .get(type_index as usize)
            .ok_or_else(|| Fail::Other("vector".into()))
    }

    /// `declare_function(index)`
    fn declare_function(&mut self, index: u32) {
        let index = index as usize;
        if index >= self.declared_functions.len() {
            self.declared_functions.resize(index + 1, false);
        }
        self.declared_functions[index] = true;
    }
}

/// `read_execution_profile` (execution_profile.hpp): the section envelopes
/// are scanned for `psizam.execution` custom sections before anything else is
/// parsed, the header included.
fn read_execution_profile(wasm: &[u8]) -> R<u32> {
    check(wasm.len() >= 8, "truncated wasm header")?;
    let mut pos: usize = 8;
    fn u32_at(wasm: &[u8], pos: &mut usize, end: usize) -> R<u32> {
        let mut value: u32 = 0;
        for i in 0..5u32 {
            check(*pos < end, "truncated section length")?;
            let b = wasm[*pos];
            *pos += 1;
            check(i < 4 || (b & 0xf0) == 0, "section length overflow")?;
            value |= u32::from(b & 0x7f) << (7 * i);
            if b & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(Fail::Psizam("section length overflow"))
    }
    let mut profile: u32 = 0;
    while pos < wasm.len() {
        let id = wasm[pos];
        pos += 1;
        let len = u32_at(wasm, &mut pos, wasm.len())? as usize;
        check(len <= wasm.len() - pos, "truncated section")?;
        let end = pos + len;
        if id == 0 {
            let name_len = u32_at(wasm, &mut pos, end)? as usize;
            check(name_len <= end - pos, "truncated custom section name")?;
            let name = &wasm[pos..pos + name_len];
            pos += name_len;
            if name == EXECUTION_PROFILE_SECTION {
                check(
                    pos < end && (end - pos) % 4 == 0,
                    "invalid psizam.execution payload",
                )?;
                while pos < end {
                    let next = u32::from_le_bytes([
                        wasm[pos],
                        wasm[pos + 1],
                        wasm[pos + 2],
                        wasm[pos + 3],
                    ]);
                    pos += 4;
                    check(
                        is_memory16_profile(next),
                        "unsupported psizam.execution profile",
                    )?;
                    check(
                        profile == 0 || profile == next,
                        "conflicting psizam.execution profiles",
                    )?;
                    profile = next;
                }
            }
        }
        pos = end;
    }
    Ok(profile)
}

/// `make_section_order()` (parser.hpp:410): the position of each section id
/// in the order sections must appear; a custom section has none.
const SECTION_ORDER: [u8; 14] = {
    let mut result = [0u8; 14];
    // type, import, function, table, memory, tag, global, export, start,
    // element, data count, code, data
    let order = [1usize, 2, 3, 4, 5, 13, 6, 7, 8, 9, 12, 10, 11];
    let mut i = 0;
    while i < order.len() {
        result[order[i]] = i as u8 + 1;
        i += 1;
    }
    result
};

pub(crate) struct Parser<'a, 'o> {
    pub options: &'o VmOptions,
    pub module: Module<'a>,
    /// `_globals_checker._counter`
    mutable_global_bytes: u32,
    bodies: Vec<Body>,
    /// Whether `normalize_types()` has run (`!fast_functions.empty()` is
    /// what the C++ asks; it has the same answer wherever it is asked).
    normalized: bool,
    /// If set, the two pair limits are not applied (`nativeBranchLocalPairs`).
    measure_only: bool,
    /// `enable_tail_calls`: the code version has the tail-call instructions.
    tail_calls: bool,
    /// No part of the port: what was read that the code a claim names may
    /// not hold (`claim.rs`). Nothing here reads it.
    pub notes: Notes,
}

impl<'a, 'o> Parser<'a, 'o> {
    pub(crate) fn new(options: &'o VmOptions, measure_only: bool, tail_calls: bool) -> Self {
        Parser {
            options,
            module: Module::default(),
            mutable_global_bytes: 0,
            bodies: Vec::new(),
            normalized: false,
            measure_only,
            tail_calls,
            notes: Notes::default(),
        }
    }

    /// `parse_module` (parser.hpp:419)
    pub(crate) fn parse_module(&mut self, wasm: &'a [u8]) -> R<()> {
        let sz = wasm.len();
        let mut code = Ptr::new(wasm, 0, sz);
        self.module.execution_profile = read_execution_profile(wasm)?;
        // `memory_mode` is guarded, so the profile is only what the module says.
        check(
            code.raw(4)? == [0x00, 0x61, 0x73, 0x6d],
            "magic number did not match",
        )?;
        check(
            code.raw(4)? == [0x01, 0x00, 0x00, 0x00],
            "version number did not match",
        )?;
        let mut highest_section_id: u8 = 0;
        loop {
            if code.offset() == sz {
                break;
            }
            let id = code.next()?;
            let len = code.varuint32()?;
            check((id as usize) < SECTION_ORDER.len(), "invalid section id")?;
            check(
                id == 0 || SECTION_ORDER[id as usize] > highest_section_id,
                "section out of order",
            )?;
            highest_section_id = highest_section_id.max(SECTION_ORDER[id as usize]);
            let section_guard = code.shrink(len as usize)?; // scoped_consume_items
            match id {
                0 => self.parse_custom(&mut code)?,
                1 => self.parse_type_section(&mut code)?,
                2 => self.parse_import_section(&mut code)?,
                3 => {
                    self.parse_function_section(&mut code)?;
                    self.normalize_types()?;
                }
                4 => self.parse_table_section(&mut code)?,
                5 => self.parse_memory_section(&mut code)?,
                6 => self.parse_global_section(&mut code)?,
                7 => {
                    self.parse_export_section(&mut code)?;
                    self.validate_exports()?;
                }
                8 => self.parse_start_section(&mut code)?,
                9 => {
                    if !self.normalized && self.module.imported_functions > 0 {
                        self.normalize_types()?;
                    }
                    self.parse_element_section(&mut code)?;
                }
                10 => self.parse_code_section(wasm, &mut code)?,
                11 => self.parse_data_section(&mut code)?,
                12 => self.module.datacount = Some(code.varuint32()?),
                // 13, the tag section: it belongs to exception handling also
                // when it is empty (parser.hpp:3602).
                _ => {
                    check(policy::EXCEPTION_HANDLING, "Exception handling not enabled")?;
                    return Err(Fail::Other(
                        "psinode-admission: exception handling is not ported".into(),
                    ));
                }
            }
            code.finish_consume(section_guard)?;
        }
        check(
            self.module.code == self.module.functions.len(),
            "code section must have the same size as the function section",
        )?;
        if let Some(datacount) = self.module.datacount {
            check(
                datacount as usize == self.module.data,
                "data count and data section have inconsistent lengths",
            )?;
        }
        if is_memory16_profile(self.module.execution_profile) {
            let fixed = self.module.memories.len() == 1 && {
                let memory = &self.module.memories[0];
                memory.initial == 1 && memory.has_maximum && memory.maximum == 1
            };
            check(fixed, "memory16-v1 requires one fixed 64 KiB wasm32 memory")?;
        }
        Ok(())
    }

    // ------------------------------------------------------------- names

    /// `validate_utf8_code_point` (parser.hpp:318)
    fn validate_utf8_code_point(code: &mut Ptr<'a>) -> R<u32> {
        const BAD: &str = "invalid utf8 encoding";
        let ch = code.next()?;
        if ch < 0x80 {
            Ok(1)
        } else if ch < 0xe0 {
            check((ch & 0xc0) == 0xc0, BAD)?;
            let b2 = code.next()?;
            check((b2 & 0xc0) == 0x80, BAD)?;
            let code_point = (u32::from(ch - 0xc0) << 6) + u32::from(b2 - 0x80);
            check((0x80..0x800).contains(&code_point), BAD)?;
            Ok(2)
        } else if ch < 0xf0 {
            let b2 = code.next()?;
            check((b2 & 0xc0) == 0x80, BAD)?;
            let b3 = code.next()?;
            check((b3 & 0xc0) == 0x80, BAD)?;
            let code_point =
                (u32::from(ch - 0xe0) << 12) + (u32::from(b2 - 0x80) << 6) + u32::from(b3 - 0x80);
            check(
                (0x800..0xd800).contains(&code_point) || (0xe000..0x10000).contains(&code_point),
                BAD,
            )?;
            Ok(3)
        } else if ch < 0xf8 {
            let b2 = code.next()?;
            check((b2 & 0xc0) == 0x80, BAD)?;
            let b3 = code.next()?;
            check((b3 & 0xc0) == 0x80, BAD)?;
            let b4 = code.next()?;
            check((b4 & 0xc0) == 0x80, BAD)?;
            let code_point = (u32::from(ch - 0xf0) << 18)
                + (u32::from(b2 - 0x80) << 12)
                + (u32::from(b3 - 0x80) << 6)
                + u32::from(b4 - 0x80);
            check((0x10000..0x110000).contains(&code_point), BAD)?;
            Ok(4)
        } else {
            Err(Fail::Psizam(BAD))
        }
    }

    /// `parse_utf8_string` (parser.hpp:371)
    fn parse_utf8_string(code: &mut Ptr<'a>, max_size: u32) -> R<&'a [u8]> {
        let len = code.varuint32()?;
        check(len <= max_size, "name too long")?;
        let guard = code.shrink(len as usize)?;
        let result = code.rest();
        let mut bytes = len;
        while bytes != 0 {
            let cp_size = Self::validate_utf8_code_point(code)?;
            check(
                cp_size <= bytes,
                "UTF-8 code point extends past string boundary",
            )?;
            bytes -= cp_size;
        }
        code.restore(guard);
        Ok(result)
    }

    // ---------------------------------------------------- custom sections

    /// `parse_custom` (parser.hpp:544). `parse_custom_section_name` is not an
    /// option of the node's, so the name section is skipped like any other.
    fn parse_custom(&mut self, code: &mut Ptr<'a>) -> R<()> {
        let section_name = Self::parse_utf8_string(code, 0xffff_ffff)?;
        if section_name == b"metadata.code.branch_hint" {
            Self::parse_branch_hints_section(code)
        } else {
            code.advance(code.remaining())
        }
    }

    /// `parse_branch_hints_section` (parser.hpp:603): the hints are read and
    /// not otherwise checked, but a section that does not read is refused.
    fn parse_branch_hints_section(code: &mut Ptr<'a>) -> R<()> {
        let num_funcs = code.varuint32()?;
        check(
            num_funcs as usize <= code.remaining(),
            "branch hint func count exceeds section",
        )?;
        for _ in 0..num_funcs {
            let _func_idx = code.varuint32()?;
            let num_hints = code.varuint32()?;
            check(
                num_hints as usize <= code.remaining(),
                "branch hint count exceeds section",
            )?;
            for _ in 0..num_hints {
                let _offset = code.varuint32()?;
                let _value = code.next()?;
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------ sections

    /// The start of `parse_section_impl` (parser.hpp:3390).
    fn section_count(code: &mut Ptr<'a>, max_elements: u32) -> R<u32> {
        let count = code.varuint32()?;
        check(
            count <= max_elements,
            "number of section elements exceeded limit",
        )?;
        check(
            count as usize <= code.remaining(),
            "element count exceeds remaining section bytes",
        )?;
        Ok(count)
    }

    fn parse_type_section(&mut self, code: &mut Ptr<'a>) -> R<()> {
        let count = Self::section_count(code, self.options.max_type_section_elements)?;
        // `elems.resize(count)` replaces nothing: a second type section is
        // refused before it is read (section out of order).
        self.module.types = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let ty = Self::parse_func_type(code)?;
            self.notes.value_types(&ty.params);
            self.notes.value_types(&ty.results);
            self.module.types.push(ty);
        }
        Ok(())
    }

    /// `parse_func_type` (parser.hpp:839)
    fn parse_func_type(code: &mut Ptr<'a>) -> R<FuncType> {
        let form = code.next()?;
        check(form == 0x60, "invalid function type")?;
        let param_count = code.varuint32()?;
        check(
            param_count as usize <= code.remaining(),
            "param count exceeds section",
        )?;
        let mut params = Vec::with_capacity(param_count as usize);
        for _ in 0..param_count {
            let pt = code.next()?;
            check(is_value_type(pt), "invalid function param type")?;
            no_externref(pt)?;
            params.push(pt);
        }
        let return_count = code.varuint32()?;
        check(
            return_count as usize <= code.remaining(),
            "return count exceeds section",
        )?;
        check(
            return_count <= 16,
            "function return count exceeds implementation limit (16)",
        )?;
        let mut results = Vec::with_capacity(return_count as usize);
        let mut return_bytes: u32 = 0;
        for _ in 0..return_count {
            let rt = code.next()?;
            check(is_value_type(rt), "invalid function return type")?;
            no_externref(rt)?;
            results.push(rt);
            return_bytes += if rt == V128 { 16 } else { 8 };
        }
        check(
            return_bytes <= 128,
            "function multi-value return byte size exceeds implementation limit (128)",
        )?;
        Ok(FuncType { params, results })
    }

    fn parse_import_section(&mut self, code: &mut Ptr<'a>) -> R<()> {
        let count = Self::section_count(code, self.options.max_import_section_elements)?;
        for _ in 0..count {
            self.parse_import_entry(code)?;
        }
        Ok(())
    }

    /// `parse_import_entry` (parser.hpp:625)
    fn parse_import_entry(&mut self, code: &mut Ptr<'a>) -> R<()> {
        let module = Self::parse_utf8_string(code, self.options.max_symbol_bytes)?;
        let field = Self::parse_utf8_string(code, self.options.max_symbol_bytes)?;
        let kind = code.next()?;
        let mut func_type = 0;
        let kind = match kind {
            0 => {
                func_type = code.varuint32()?;
                check(
                    (func_type as usize) < self.module.types.len(),
                    "Invalid function type",
                )?;
                self.module.imported_functions += 1;
                ExternalKind::Function
            }
            1 => {
                let table = self.parse_table_type(code)?;
                self.module.tables.push(table);
                ExternalKind::Table
            }
            2 => {
                let memory = self.parse_memory_type(code)?;
                check(
                    (self.module.memories.len() as u64)
                        < u64::from(self.options.max_memory_section_elements),
                    "only one memory is permitted",
                )?;
                self.module.memories.push(memory);
                ExternalKind::Memory
            }
            3 => {
                let ct = code.next()?;
                check(is_value_type(ct), "invalid global content type")?;
                no_externref(ct)?;
                let mutable = code.varuint1()?;
                self.module.globals.push(Global {
                    content_type: ct,
                    mutable,
                });
                self.module.imported_globals += 1;
                ExternalKind::Global
            }
            4 => {
                check(policy::EXCEPTION_HANDLING, "Exception handling not enabled")?;
                return Err(Fail::Other(
                    "psinode-admission: exception handling is not ported".into(),
                ));
            }
            _ => return Err(Fail::Psizam("unsupported import kind")),
        };
        self.module.imports.push(Import {
            module,
            field,
            kind,
            func_type,
        });
        Ok(())
    }

    fn parse_function_section(&mut self, code: &mut Ptr<'a>) -> R<()> {
        let count = Self::section_count(code, self.options.max_function_section_elements)?;
        self.module.functions = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let type_index = code.varuint32()?;
            self.module.functions.push(type_index);
        }
        Ok(())
    }

    /// `normalize_types` (parser.hpp:877): what admission can see of it is
    /// its check of the function section's type indexes.
    fn normalize_types(&mut self) -> R<()> {
        self.normalized = true;
        for &type_index in &self.module.functions {
            check(
                (type_index as usize) < self.module.types.len(),
                "function type index out of range",
            )?;
        }
        Ok(())
    }

    /// `parse_flags` (parser.hpp:682)
    fn parse_flags(code: &mut Ptr<'a>) -> R<u8> {
        check(code.peek()? <= 0x03, "invalid flags")?;
        code.next()
    }

    /// `parse_reftype` (parser.hpp:694)
    fn parse_reftype(code: &mut Ptr<'a>) -> R<u8> {
        let b = code.next()?;
        no_externref(b)?;
        if b == FUNCREF || b == EXTERNREF {
            return Ok(b);
        }
        if b == 0x64 || b == 0x63 {
            check(policy::TYPED_REFERENCES, "typed references not enabled")?;
            return Err(Fail::Other(
                "psinode-admission: typed references are not ported".into(),
            ));
        }
        Err(Fail::Psizam("table must have type funcref or externref"))
    }

    /// `parse_table_type` (parser.hpp:712)
    fn parse_table_type(&mut self, code: &mut Ptr<'a>) -> R<Table> {
        if code.peek()? == 0x40 {
            code.bump()?;
            check(
                code.peek()? == 0x00,
                "expected 0x00 after 0x40 in table type",
            )?;
            // A table with an initialiser came with typed function references.
            check(policy::TYPED_REFERENCES, "typed references not enabled")?;
            return Err(Fail::Other(
                "psinode-admission: typed references are not ported".into(),
            ));
        }
        let element_type = Self::parse_reftype(code)?;
        let raw_flags = Self::parse_flags(code)?;
        check(raw_flags <= 0x01, "invalid table limits flags")?;
        let initial = code.varuint32()?;
        if raw_flags != 0 {
            let maximum = code.varuint32()?;
            check(initial <= maximum, "table max size less than min size")?;
        }
        check(
            initial <= self.options.max_table_elements,
            "table size exceeds limit",
        )?;
        Ok(Table { element_type })
    }

    fn parse_table_section(&mut self, code: &mut Ptr<'a>) -> R<()> {
        // `max_section_elements` is not a member of the configuration: no limit.
        let count = Self::section_count(code, 0xffff_ffff)?;
        for _ in 0..count {
            let table = self.parse_table_type(code)?;
            self.module.tables.push(table);
        }
        Ok(())
    }

    /// `parse_memory_type` (parser.hpp:764)
    fn parse_memory_type(&mut self, code: &mut Ptr<'a>) -> R<Memory> {
        let raw_flags = code.next()?;
        check(raw_flags <= 0x07, "invalid memory flags")?;
        check(
            !is_memory16_profile(self.module.execution_profile) || (raw_flags & 0x02) == 0,
            "memory16 requires unshared memory",
        )?;
        let is_memory64 = (raw_flags & 0x04) != 0;
        check(!is_memory64 || policy::MEMORY64, "memory64 not enabled")?;
        let has_maximum = (raw_flags & 0x01) != 0;
        let initial = code.varuint32()?;
        check(
            initial <= self.options.max_pages,
            "initial memory out of range",
        )?;
        check(initial <= 65536, "initial memory out of range")?;
        if raw_flags & 0x02 != 0 {
            check(raw_flags & 0x01 != 0, "shared memory requires maximum")?;
        }
        let mut maximum = 0;
        if has_maximum {
            maximum = code.varuint32()?;
            check(maximum >= initial, "maximum must be at least minimum")?;
            check(maximum <= 65536, "maximum memory out of range")?;
        }
        Ok(Memory {
            initial,
            has_maximum,
            maximum,
        })
    }

    fn parse_memory_section(&mut self, code: &mut Ptr<'a>) -> R<()> {
        let count = code.varuint32()?;
        let limit = self.options.max_memory_section_elements;
        check(count <= limit, "number of section elements exceeded limit")?;
        check(
            self.module.memories.len() as u64 + u64::from(count) <= u64::from(limit),
            "only one memory is permitted",
        )?;
        for _ in 0..count {
            let memory = self.parse_memory_type(code)?;
            self.module.memories.push(memory);
        }
        Ok(())
    }

    fn parse_global_section(&mut self, code: &mut Ptr<'a>) -> R<()> {
        let count = Self::section_count(code, self.options.max_global_section_elements)?;
        let base = self.module.globals.len();
        // `elems.resize(base + count)`: a constant expression's global.get is
        // checked against `idx`, the index of the global being read, so
        // nothing of the globals not yet read is seen.
        for i in 0..count as usize {
            let global = self.parse_global_variable(code, (base + i) as u32)?;
            self.module.globals.push(global);
        }
        Ok(())
    }

    /// `parse_global_variable` (parser.hpp:747)
    fn parse_global_variable(&mut self, code: &mut Ptr<'a>, idx: u32) -> R<Global> {
        let ct = code.next()?;
        check(is_value_type(ct), "invalid global content type")?;
        no_externref(ct)?;
        self.notes.value_type(ct);
        let mutable = code.varuint1()?;
        if mutable {
            // `max_mutable_globals_checker::on_mutable_global` (parser.hpp:57)
            let size = size_for_type(ct);
            self.mutable_global_bytes = self.mutable_global_bytes.wrapping_add(size);
            check(
                self.mutable_global_bytes <= self.options.max_mutable_global_bytes
                    && self.mutable_global_bytes >= size,
                "mutable globals exceeded limit",
            )?;
        }
        self.parse_init_expr(code, ct, idx)?;
        Ok(Global {
            content_type: ct,
            mutable,
        })
    }

    fn parse_export_section(&mut self, code: &mut Ptr<'a>) -> R<()> {
        let count = Self::section_count(code, self.options.max_export_section_elements)?;
        self.module.exports = Vec::with_capacity(count as usize);
        for _ in 0..count {
            self.parse_export_entry(code)?;
        }
        Ok(())
    }

    /// `parse_export_entry` (parser.hpp:818)
    fn parse_export_entry(&mut self, code: &mut Ptr<'a>) -> R<()> {
        let field = Self::parse_utf8_string(code, self.options.max_symbol_bytes)?;
        let kind = code.next()?;
        let index = code.varuint32()?;
        match kind {
            0 => {
                check(
                    index < self.module.functions_total(),
                    "function export out of range",
                )?;
                self.module.declare_function(index);
            }
            1 => check(
                (index as usize) < self.module.tables.len(),
                "table export out of range",
            )?,
            2 => check(
                (index as usize) < self.module.memories.len(),
                "memory export out of range",
            )?,
            3 => check(
                (index as usize) < self.module.globals.len(),
                "global export out of range",
            )?,
            // There are no tags: the tag section is refused.
            4 => return Err(Fail::Psizam("tag export out of range")),
            _ => return Err(Fail::Psizam("Unknown export kind")),
        }
        self.module.exports.push(Export { field, kind, index });
        Ok(())
    }

    /// `validate_exports` (parser.hpp:3632)
    fn validate_exports(&self) -> R<()> {
        let mut names: Vec<&[u8]> = self.module.exports.iter().map(|e| e.field).collect();
        names.sort_unstable();
        check(
            names.windows(2).all(|pair| pair[0] != pair[1]),
            "duplicate export name",
        )
    }

    /// The start section (parser.hpp:3470). `defer_start` only says who calls
    /// the function, not whether the module is admitted.
    fn parse_start_section(&mut self, code: &mut Ptr<'a>) -> R<()> {
        let start = code.varuint32()?;
        let ft = self.module.function_type(start)?;
        check(
            ft.results.is_empty() && ft.params.is_empty(),
            "wrong type for start",
        )
    }

    fn parse_element_section(&mut self, code: &mut Ptr<'a>) -> R<()> {
        let count = Self::section_count(code, self.options.max_element_section_elements)?;
        self.module.elements = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let ty = self.parse_elem_segment(code)?;
            self.module.elements.push(ty);
        }
        Ok(())
    }

    /// `parse_elem_segment` (parser.hpp:918); returns the segment's type.
    fn parse_elem_segment(&mut self, code: &mut Ptr<'a>) -> R<u8> {
        let mut table: Option<Table> = None;
        let flags = code.varuint32()?;
        check(flags == 0 || policy::BULK_MEMORY, "Bulk memory not enabled")?;
        check(flags <= 7, "Illegal flags for elem")?;
        let index = if flags == 2 || flags == 6 {
            code.varuint32()?
        } else {
            0
        };
        if (flags & 1) == 0 {
            self.parse_init_expr(code, I32, self.module.globals.len() as u32)?;
            check(
                (index as usize) < self.module.tables.len(),
                "wrong table in elem",
            )?;
            table = Some(self.module.tables[index as usize]);
        }
        let mut elem_reftype = FUNCREF;
        if flags == 1 || flags == 2 || flags == 3 {
            let elemkind = code.next()?;
            check(elemkind == 0x00, "elemkind must be funcref")?;
        } else if flags == 5 || flags == 6 || flags == 7 {
            elem_reftype = Self::parse_reftype(code)?;
        }
        if let Some(table) = table {
            // No table is non-null: that needs typed references.
            check(elem_reftype == table.element_type, "type mismatch")?;
        }
        let size = code.varuint32()?;
        check(
            size <= self.options.max_element_segment_elements,
            "elem segment too large",
        )?;
        check(
            size as usize <= code.remaining(),
            "elem count exceeds remaining bytes",
        )?;
        if flags & 4 != 0 {
            for _ in 0..size {
                self.parse_elem_expr(code, elem_reftype)?;
            }
        } else {
            for _ in 0..size {
                let index = code.varuint32()?;
                check(
                    index < self.module.functions_total(),
                    "elem for undefined function",
                )?;
                self.module.declare_function(index);
            }
        }
        Ok(elem_reftype)
    }

    /// `parse_elem_expr` (parser.hpp:983)
    fn parse_elem_expr(&mut self, code: &mut Ptr<'a>, expected_reftype: u8) -> R<()> {
        let opcode = code.next()?;
        match opcode {
            OP_REF_NULL => {
                let ty = code.peek()?;
                no_externref(ty)?;
                check(ty == FUNCREF || ty == EXTERNREF, "Unknown type for elem")?;
                check(ty == expected_reftype, "type mismatch")?;
                code.bump()?;
            }
            OP_REF_FUNC => {
                check(expected_reftype == FUNCREF, "type mismatch")?;
                let index = code.varuint32()?;
                check(
                    index < self.module.functions_total(),
                    "elem for undefined function",
                )?;
                self.module.declare_function(index);
            }
            OP_GET_GLOBAL => {
                let global_idx = code.varuint32()?;
                check(
                    (global_idx as usize) < self.module.globals.len(),
                    "global.get index out of range in elem",
                )?;
                check(
                    policy::CONST_DEFINED_GLOBALS || global_idx < self.module.imported_globals,
                    "global.get of a defined global in a constant expression is not enabled",
                )?;
                let global = self.module.globals[global_idx as usize];
                check(
                    !global.mutable,
                    "global.get in a constant expression must reference an immutable global",
                )?;
                check(global.content_type == expected_reftype, "type mismatch")?;
            }
            _ => {
                return Err(Fail::Psizam(
                    "elem expression can only accept ref.null, ref.func, and global.get",
                ))
            }
        }
        check(code.next()? == OP_END, "no end op found")
    }

    /// `parse_init_expr` (parser.hpp:1030): one constant instruction and
    /// `end`. More than one instruction is the extended-const proposal.
    fn parse_init_expr(&mut self, code: &mut Ptr<'a>, ty: u8, max_global_idx: u32) -> R<()> {
        let opcode = code.next()?;
        let mut global_idx = 0u32;
        match opcode {
            OP_I32_CONST => {
                code.varint32()?;
            }
            OP_I64_CONST => {
                code.varint64()?;
            }
            OP_F32_CONST => {
                code.raw(4)?;
                check(ty == F32, "expected f32 initializer")?;
            }
            OP_F64_CONST => {
                code.raw(8)?;
                check(ty == F64, "expected f64 initializer")?;
            }
            OP_VECTOR_PREFIX => {
                check(policy::SIMD, "SIMD not enabled")?;
                check(
                    code.varuint32()? == crate::admission::tables::V128_CONST,
                    "Expected v128.const",
                )?;
                code.raw(16)?;
                check(ty == V128, "expected v128 initializer")?;
            }
            OP_REF_NULL => {
                check(
                    ty == FUNCREF || ty == EXTERNREF,
                    "expected reference type for ref.null",
                )?;
                let heap = code.peek()?;
                no_externref(heap)?;
                // A null of the other reference type is not a value of this one.
                check(
                    (heap != FUNCREF && heap != EXTERNREF) || heap == ty,
                    "type mismatch",
                )?;
                check(
                    heap == FUNCREF || heap == EXTERNREF || policy::TYPED_REFERENCES,
                    "typed references not enabled",
                )?;
                code.bump()?;
            }
            OP_REF_FUNC => {
                let func_idx = code.varuint32()?;
                check(ty == FUNCREF, "expected funcref for ref.func")?;
                check(
                    func_idx < self.module.functions_total(),
                    "ref.func of an undefined function",
                )?;
                self.module.declare_function(func_idx);
            }
            OP_GET_GLOBAL => {
                global_idx = code.varuint32()?;
                check(
                    global_idx < max_global_idx,
                    "global.get in init must reference an already-declared global",
                )?;
                check(
                    policy::CONST_DEFINED_GLOBALS || global_idx < self.module.imported_globals,
                    "global.get of a defined global in a constant expression is not enabled",
                )?;
                check(
                    !self.module.globals[global_idx as usize].mutable,
                    "global.get in init must reference an immutable global",
                )?;
            }
            _ => return Err(Fail::Psizam("invalid opcode in constant expression")),
        }
        if code.peek()? == OP_END {
            match opcode {
                OP_I32_CONST => check(ty == I32, "expected i32 initializer")?,
                OP_I64_CONST => check(ty == I64, "expected i64 initializer")?,
                OP_GET_GLOBAL => check(
                    self.module.globals[global_idx as usize].content_type == ty,
                    "type mismatch",
                )?,
                _ => {}
            }
            return code.bump();
        }
        check(
            policy::EXTENDED_CONST,
            "extended constant expressions not enabled",
        )?;
        Err(Fail::Other(
            "psinode-admission: extended constant expressions are not ported".into(),
        ))
    }

    fn parse_data_section(&mut self, code: &mut Ptr<'a>) -> R<()> {
        let count = Self::section_count(code, self.options.max_data_section_elements)?;
        for _ in 0..count {
            self.parse_data_segment(code)?;
        }
        self.module.data = count as usize;
        if let Some(datacount) = self.module.datacount {
            check(datacount == count, "data count does not match data")?;
        }
        Ok(())
    }

    /// `parse_data_segment` (parser.hpp:3354)
    fn parse_data_segment(&mut self, code: &mut Ptr<'a>) -> R<()> {
        let globals = self.module.globals.len() as u32;
        let index = code.varuint32()?;
        if index == 0 || !policy::BULK_MEMORY {
            self.parse_init_expr(code, I32, globals)?;
            check(!self.module.memories.is_empty(), "data requires memory")?;
        } else if index == 1 {
            // passive
        } else if index == 2 {
            let memory = code.varuint32()?;
            self.parse_init_expr(code, I32, globals)?;
            check(
                (memory as usize) < self.module.memories.len(),
                "Data uses nonexistent memory",
            )?;
        } else {
            return Err(Fail::Psizam("Unexpected flag for data"));
        }
        let len = code.varuint32()?;
        check(
            len <= self.options.max_data_segment_bytes,
            "data segment too large.",
        )?;
        // `max_linear_memory_init` is not a member of the configuration, so
        // "out-of-bounds data section" cannot be reported.
        code.raw(len as usize)?;
        Ok(())
    }

    // ---------------------------------------------------------------- code

    fn parse_code_section(&mut self, wasm: &'a [u8], code: &mut Ptr<'a>) -> R<()> {
        let count = Self::section_count(code, self.options.max_function_section_elements)?;
        self.bodies = Vec::with_capacity(count as usize);
        for idx in 0..count as usize {
            let body = self.parse_function_body(code, idx)?;
            self.bodies.push(body);
        }
        self.module.code = count as usize;
        check(
            self.module.code == self.module.functions.len(),
            "code section must have the same size as the function section",
        )?;
        self.write_code_out(wasm)
    }

    /// `parse_function_body` (parser.hpp:1150): the locals, and where the
    /// instructions are.
    fn parse_function_body(&mut self, code: &mut Ptr<'a>, idx: usize) -> R<Body> {
        let mut size = code.varuint32()?;
        check(
            size <= self.options.max_code_bytes,
            "Function body too large",
        )?;
        let before = code.offset();
        let local_cnt = code.varuint32()?;
        // `max_local_sets` is not a member of the configuration: no limit.
        // (The C++ allocates `local_cnt` entries here. The first pass has
        // already refused a body whose groups do not fit in it.)
        check(
            idx < self.module.functions.len(),
            "function index out of range",
        )?;
        let ft = self
            .module
            .types
            .get(self.module.functions[idx] as usize)
            .ok_or_else(|| Fail::Other("vector".into()))?;
        // `max_func_local_bytes_checker` (parser.hpp:112)
        let limit = self.options.max_func_local_bytes;
        let mut local_bytes = param_bytes(&ft.params, limit)?;
        let mut locals = Vec::new();
        for _ in 0..local_cnt {
            let count = code.varuint32()?;
            let ty = code.next()?;
            check(is_value_type(ty), "invalid local type")?;
            no_externref(ty)?;
            self.notes.value_type(ty);
            if policy::COUNT_LOCALS {
                // `on_local`: the product is 64-bit, the counter 32-bit.
                let bytes = u64::from(size_for_type(ty)) * u64::from(count);
                local_bytes = (u64::from(local_bytes).wrapping_add(bytes)) as u32;
                check(
                    local_bytes <= limit && u64::from(local_bytes) >= bytes,
                    "local variable limit exceeded",
                )?;
            }
            locals.push((count, ty));
        }
        // `fb.size -= code.offset() - before`, in 32 bits.
        size = (size as usize).wrapping_sub(code.offset() - before) as u32;
        let guard = code.shrink(size as usize)?;
        let start = code.position();
        // `code += fb.size - 1`, in 32 bits: an empty body asks for 2^32 - 1.
        code.advance(size.wrapping_sub(1) as usize)?;
        check(
            code.peek()? == OP_END,
            "failed parsing function body, expected 'end'",
        )?;
        code.bump()?;
        code.restore(guard);
        Ok(Body {
            locals,
            start,
            size,
            local_bytes,
        })
    }

    /// `write_code_out` (parser.hpp:3506): every body is validated, in order,
    /// through the admission's code writer.
    fn write_code_out(&mut self, wasm: &'a [u8]) -> R<()> {
        let mut writer = Writer::new(
            self.options,
            self.module.imported_functions,
            self.measure_only,
        );
        let bodies = std::mem::take(&mut self.bodies);
        let mut costs = Vec::with_capacity(bodies.len());
        let mut pairs = Vec::with_capacity(bodies.len());
        for (i, body) in bodies.iter().enumerate() {
            let type_index = *self
                .module
                .functions
                .get(i)
                .ok_or_else(|| Fail::Other("vector".into()))?;
            let ft = self
                .module
                .types
                .get(type_index as usize)
                .ok_or_else(|| Fail::Other("vector".into()))?;
            let cost = body::validate(
                &self.module,
                self.options,
                self.tail_calls,
                wasm,
                body,
                ft,
                &mut writer,
                &mut self.notes,
            )?;
            pairs.push(writer.emit_epilogue(i as u32)?);
            costs.push(cost);
        }
        self.module.costs = costs;
        self.module.pairs = pairs;
        Ok(())
    }
}

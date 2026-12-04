//! The first pass of admission, over the module's declarations:
//! `psibase::validateNativeWasm` (`PsizamPolicy.cpp`), statement for
//! statement.
//!
//! It applies every limit of the configuration that needs no instruction
//! decoded, and refuses the resource and import models the host interface
//! does not have. It reads loosely: it does not check that a section is used
//! up, skips sections it does not know, and reads a repeated section again.
//! psizam's parser (the second pass) is what refuses those.

use crate::admission::options::VmOptions;

type P<T> = Result<T, String>;

fn exceeds(member: &str, actual: u64, limit: u32) -> String {
    format!("native WASM exceeds {member}: {actual} is more than {limit}")
}

/// `PSIBASE_VM_LIMIT(options, member, actual)`
macro_rules! limit {
    ($options:expr, $member:ident, $actual:expr) => {{
        let value: u64 = $actual;
        if value > u64::from($options.$member) {
            return Err(exceeds(stringify!($member), value, $options.$member));
        }
    }};
}

struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, size: usize) -> P<&'a [u8]> {
        if size > self.bytes.len() {
            return Err("truncated native WASM declaration".into());
        }
        let (head, tail) = self.bytes.split_at(size);
        self.bytes = tail;
        Ok(head)
    }

    fn byte(&mut self) -> P<u8> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> P<u32> {
        let mut value: u32 = 0;
        let mut shift = 0;
        while shift < 35 {
            let b = self.byte()?;
            if shift == 28 && (b & 0xf0) != 0 {
                return Err("native WASM integer overflow".into());
            }
            value |= u32::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return Ok(value);
            }
            shift += 7;
        }
        Err("invalid native WASM integer".into())
    }

    /// A LEB128 integer of any width, not interpreted.
    fn skip_integer(&mut self) -> P<()> {
        for _ in 0..10 {
            if self.byte()? & 0x80 == 0 {
                return Ok(());
            }
        }
        Err("invalid native WASM integer".into())
    }

    fn name(&mut self) -> P<u32> {
        let size = self.u32()?;
        self.take(size as usize)?;
        Ok(size)
    }

    /// A value type as one byte; the two-byte forms belong to typed function
    /// references, which are off.
    fn value_type(&mut self) -> P<()> {
        let ty = self.byte()?;
        if ty == 0x63 || ty == 0x64 {
            return Err("native WASM does not support typed function references".into());
        }
        Ok(())
    }

    /// A constant expression: this pass only has to get past it.
    fn constant_expression(&mut self) -> P<()> {
        let invalid = || -> P<()> { Err("invalid native WASM constant expression".into()) };
        match self.byte()? {
            // i32.const, i64.const, global.get, ref.func
            0x41 | 0x42 | 0x23 | 0xd2 => self.skip_integer()?,
            0x43 => {
                self.take(4)?;
            }
            0x44 => {
                self.take(8)?;
            }
            0xd0 => self.skip_integer()?,
            0xfd => {
                if self.u32()? != 12 {
                    return invalid();
                }
                self.take(16)?;
            }
            _ => return invalid(),
        }
        loop {
            match self.byte()? {
                0x0b => return Ok(()),
                0x41 | 0x42 | 0x23 => self.skip_integer()?,
                0x6a | 0x6b | 0x6c | 0x7c | 0x7d | 0x7e => {}
                _ => return invalid(),
            }
        }
    }
}

#[derive(Clone, Copy)]
struct FunctionType {
    params: u32,
    results: u32,
}

/// `validateNativeWasm(code, options)`. The error is the C++ exception's
/// message.
pub(crate) fn validate(code: &[u8], options: &VmOptions) -> P<()> {
    limit!(options, max_module_bytes, code.len() as u64);
    let mut input = Reader { bytes: code };
    const HEADER: [u8; 8] = [0, b'a', b's', b'm', 1, 0, 0, 0];
    if input.take(HEADER.len())? != HEADER {
        return Err("invalid native WASM header".into());
    }
    let mut types: Vec<FunctionType> = Vec::new();
    // The type index of every function, imported ones first.
    let mut functions: Vec<u32> = Vec::new();
    let mut imported: u32 = 0;
    // wasmparser's "effective type size" of the module's imports and exports.
    let mut type_size: u64 = 1;

    fn function(types: &[FunctionType], functions: &[u32], index: u64) -> Option<FunctionType> {
        let type_index = *functions.get(usize::try_from(index).ok()?)?;
        types.get(type_index as usize).copied()
    }
    macro_rules! entity {
        ($type:expr) => {{
            type_size += match $type {
                Some(t) => 2 + u64::from(t.params) + u64::from(t.results),
                None => 1,
            };
            limit!(options, max_type_size, type_size);
        }};
    }

    while !input.bytes.is_empty() {
        let id = input.byte()?;
        let length = input.u32()?;
        let mut section = Reader {
            bytes: input.take(length as usize)?,
        };
        match id {
            0 => {
                limit!(options, max_symbol_bytes, u64::from(section.name()?));
            }
            1 => {
                let count = section.u32()?;
                limit!(options, max_type_section_elements, u64::from(count));
                types.reserve((count as usize).min(section.bytes.len()));
                for _ in 0..count {
                    if section.byte()? != 0x60 {
                        return Err("native WASM types must be function types".into());
                    }
                    let params = section.u32()?;
                    limit!(options, max_function_params, u64::from(params));
                    for _ in 0..params {
                        section.value_type()?;
                    }
                    let results = section.u32()?;
                    limit!(options, max_function_results, u64::from(results));
                    for _ in 0..results {
                        section.value_type()?;
                    }
                    types.push(FunctionType { params, results });
                }
            }
            2 => {
                let count = section.u32()?;
                limit!(options, max_import_section_elements, u64::from(count));
                for _ in 0..count {
                    limit!(options, max_symbol_bytes, u64::from(section.name()?));
                    limit!(options, max_symbol_bytes, u64::from(section.name()?));
                    if section.byte()? != 0 {
                        return Err("native WASM permits function imports only".into());
                    }
                    functions.push(section.u32()?);
                    imported = imported.wrapping_add(1);
                    entity!(function(&types, &functions, functions.len() as u64 - 1));
                }
            }
            3 => {
                let count = section.u32()?;
                limit!(options, max_function_section_elements, u64::from(count));
                functions.reserve((count as usize).min(section.bytes.len()));
                for _ in 0..count {
                    functions.push(section.u32()?);
                }
            }
            4 | 5 => {
                let count = section.u32()?;
                if id == 4 {
                    limit!(options, max_table_section_elements, u64::from(count));
                } else {
                    limit!(options, max_memory_section_elements, u64::from(count));
                }
                // The host interface addresses one table and one memory,
                // whatever the configuration says.
                if count > 1 {
                    return Err("native WASM permits one table and one memory".into());
                }
                if count != 0 {
                    if id == 4 && section.byte()? != 0x70 {
                        return Err("native WASM requires a funcref table".into());
                    }
                    let flags = section.u32()?;
                    if flags > 1 {
                        return Err(
                            "native WASM does not support shared or memory64 resources".into()
                        );
                    }
                    let initial = section.u32()?;
                    if id == 4 {
                        limit!(options, max_table_elements, u64::from(initial));
                    } else {
                        limit!(options, max_pages, u64::from(initial));
                    }
                    if flags != 0 {
                        let maximum = section.u32()?;
                        if maximum < initial || (id == 5 && maximum > 65536) {
                            return Err("invalid native WASM resource maximum".into());
                        }
                    }
                }
            }
            6 => {
                let count = section.u32()?;
                limit!(options, max_global_section_elements, u64::from(count));
                for _ in 0..count {
                    section.value_type()?;
                    section.byte()?;
                    section.constant_expression()?;
                }
            }
            7 => {
                let count = section.u32()?;
                limit!(options, max_export_section_elements, u64::from(count));
                for _ in 0..count {
                    limit!(options, max_symbol_bytes, u64::from(section.name()?));
                    let kind = section.byte()?;
                    let index = section.u32()?;
                    if kind == 0 {
                        entity!(function(&types, &functions, u64::from(index)));
                    } else {
                        entity!(None::<FunctionType>);
                    }
                }
            }
            9 => {
                let count = section.u32()?;
                limit!(options, max_element_section_elements, u64::from(count));
                for _ in 0..count {
                    let flags = section.u32()?;
                    if flags > 7 {
                        return Err("invalid native WASM element segment".into());
                    }
                    let active = flags & 1 == 0;
                    let explicitly = flags & 2 != 0;
                    let expressions = flags & 4 != 0;
                    if active {
                        if explicitly {
                            section.u32()?; // table index
                        }
                        section.constant_expression()?;
                    }
                    if !active || explicitly {
                        // An element kind (0) or a reference type.
                        if expressions {
                            section.value_type()?;
                        } else {
                            section.byte()?;
                        }
                    }
                    let items = section.u32()?;
                    limit!(options, max_element_segment_elements, u64::from(items));
                    for _ in 0..items {
                        if expressions {
                            section.constant_expression()?;
                        } else {
                            section.u32()?;
                        }
                    }
                }
            }
            10 => {
                let count = section.u32()?;
                for i in 0..count {
                    let size = section.u32()?;
                    limit!(options, max_code_bytes, u64::from(size));
                    let mut body = Reader {
                        bytes: section.take(size as usize)?,
                    };
                    let mut locals: u64 = 0;
                    // `imported + i` is 32-bit arithmetic in C++.
                    if let Some(ty) =
                        function(&types, &functions, u64::from(imported.wrapping_add(i)))
                    {
                        locals = u64::from(ty.params);
                    }
                    let groups = body.u32()?;
                    for _ in 0..groups {
                        locals += u64::from(body.u32()?);
                        body.value_type()?;
                        limit!(options, max_function_locals, locals);
                    }
                    limit!(options, max_function_locals, locals);
                }
            }
            11 => {
                let count = section.u32()?;
                limit!(options, max_data_section_elements, u64::from(count));
                for _ in 0..count {
                    let flags = section.u32()?;
                    if flags > 2 {
                        return Err("invalid native WASM data segment".into());
                    }
                    if flags == 2 {
                        section.u32()?; // memory index
                    }
                    if flags != 1 {
                        section.constant_expression()?;
                    }
                    let size = section.u32()?;
                    limit!(options, max_data_segment_bytes, u64::from(size));
                    section.take(size as usize)?;
                }
            }
            13 => {
                return Err("native WASM exception tags are not supported".into());
            }
            _ => {}
        }
    }
    Ok(())
}

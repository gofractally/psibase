//! Deterministic stack accounting: attaching the cost of each function to a
//! module, for the fork's compiler to enforce (`Config::psizam_stack_meter`).
//!
//! A port of `psizam/wasmtime/shim/src/stack_meter.rs`. The budget travels as
//! a hidden argument of every wasm function; a function traps with a stack
//! overflow if less remains than it costs, and passes the difference to what
//! it calls. The costs are psizam's (`psizam::admission::Admitted::costs`).
//!
//! THE ONE PLACE EVERY ROAD TO THE COMPILER PASSES ([`with_costs`], under
//! `EngineHandle::compile_metered`), and so the place where what an author
//! wrote and admission did not judge is kept from the compiler
//! (gofractally/psibase#3420): the module is handed on WITHOUT ITS AUTHOR'S
//! CUSTOM SECTIONS, but for `psizam.execution`, and with the node's own two
//! after everything it holds.
//!
//! It is also where A TAIL CALL TO A FUNCTION OF ANOTHER TYPE BECOMES A CALL
//! AND A RETURN (`doc/consensus/tail-calls.md`, section 4;
//! [`as_calls_and_returns`]): no road to the compiler has one compiled as a
//! tail call. Nothing else about the module changes.

use wasmparser::{FuncType, Operator, Parser, Payload, TypeRef};

/// One little-endian `u32` per defined function, in order. The compiler
/// takes the costs of the last section of this name, and refuses a module
/// in which any section of the name has another length: the module it is
/// handed holds the node's and no other ([`with_costs`]).
pub const COSTS_SECTION: &str = "psizam.stack-costs";

/// The custom section in which a module's author names the profile it is
/// built for. Admission reads it and judges it.
pub const EXECUTION_SECTION: &str = "psizam.execution";

/// The empty custom section by which a metered module has its start function
/// held back until the host has set a budget
/// (`Instance::psizam_deferred_start`).
pub const DEFER_START_SECTION: &str = "psizam.defer-start";

fn leb(mut n: usize, out: &mut Vec<u8>) {
    loop {
        let byte = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn append_custom(out: &mut Vec<u8>, name: &str, data: &[u8]) {
    let mut name_len = Vec::new();
    leb(name.len(), &mut name_len);
    out.push(0);
    leb(name_len.len() + name.len() + data.len(), out);
    out.extend_from_slice(&name_len);
    out.extend_from_slice(name.as_bytes());
    out.extend_from_slice(data);
}

/// A LEB128 `u32` at `at`: the number, and where the byte after it is.
/// (Padded forms are read as admission reads them.)
fn leb_u32(bytes: &[u8], mut at: usize) -> Result<(usize, usize), String> {
    let mut number = 0u64;
    for shift in [0, 7, 14, 21, 28] {
        let byte = *bytes.get(at).ok_or("a number runs past the module")?;
        at += 1;
        number |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return match u32::try_from(number) {
                Ok(number) => Ok((number as usize, at)),
                Err(_) => Err("a number is over 32 bits".to_string()),
            };
        }
    }
    Err("a number is longer than five bytes".to_string())
}

/// THE MODULE WITHOUT THE CUSTOM SECTIONS ITS AUTHOR WROTE, BUT FOR
/// `psizam.execution` (gofractally/psibase#3420).
///
/// Code is judged before it is compiled, and no step of the compiler is
/// part of the judgment. A custom section is bytes that admission does not
/// judge (it reads a section's name, and of two sections the content:
/// `psizam.execution`, and `metadata.code.branch_hint`, which it holds to
/// its form). The engine's compiler reads custom sections by their names:
/// it refuses a module that has a `webidl-bindings` or a
/// `wasm-interface-types`; it holds every `psizam.stack-costs` to the
/// number of the module's functions; it takes `psizam.defer-start`; it
/// reads `name` on every engine; and where an engine is set to, it reads
/// the `.debug_` sections and `metadata.code.branch_hint`. So that none of
/// it is ever a node's answer, the compiler is handed none of it: every
/// section of id 0 is left out, whatever its name, but the one that
/// admission judged and the run needs. Every other section is handed on
/// as it is, in its place.
///
/// What is stored, and the id of code, are of the module as its author
/// wrote it: this is of what a compiler is handed, and of nothing else.
fn without_authors_sections(wasm: &[u8], room: usize) -> Result<Vec<u8>, String> {
    let header = wasm.get(..8).ok_or("a module is shorter than its header")?;
    let mut out = Vec::with_capacity(wasm.len() + room);
    out.extend_from_slice(header);
    let mut at = 8;
    while at < wasm.len() {
        let id = wasm[at];
        let (size, content) = leb_u32(wasm, at + 1)?;
        let end = content
            .checked_add(size)
            .filter(|end| *end <= wasm.len())
            .ok_or("a section runs past the module")?;
        let handed_on = if id == 0 {
            let (length, name) = leb_u32(&wasm[..end], content)?;
            let name_end = name
                .checked_add(length)
                .filter(|name_end| *name_end <= end)
                .ok_or("the name of a custom section runs past the section")?;
            &wasm[name..name_end] == EXECUTION_SECTION.as_bytes()
        } else {
            true
        };
        if handed_on {
            out.extend_from_slice(&wasm[at..end]);
        }
        at = end;
    }
    Ok(out)
}

/// A tail-call instruction: where its opcode is in the module, and where
/// the byte after its operands is.
struct TailCall {
    at: usize,
    after: usize,
}

/// A body of the code section that holds a tail call to a function of
/// another type: where its size is written, where its content begins and
/// ends, and those tail calls in their order.
struct Body {
    size_at: usize,
    start: usize,
    end: usize,
    of_another_type: Vec<TailCall>,
}

/// What [`with_costs`] reads of the module it hands on.
struct Read {
    /// The number of functions the module defines.
    functions: usize,
    /// Where the content of the code section begins and ends.
    code: Option<(usize, usize)>,
    /// The bodies with a tail call to a function of another type.
    bodies: Vec<Body>,
}

/// THE TAIL CALLS TO A FUNCTION OF ANOTHER TYPE, body by body
/// (`doc/consensus/tail-calls.md`, section 4). A tail call takes the place
/// of the function that makes it only where the function called has that
/// function's own type: the same parameters and the same results, each in
/// the same order, under whatever index the type is written. The arguments
/// then go where the calling function's own were, and no engine needs room
/// for more. Every other tail call is a call followed by a return.
///
/// The type of the function called is, for `return_call`, that of the
/// function named, imported or defined, and for `return_call_indirect` the
/// type the instruction names. Every instruction of every body is read,
/// reached or not.
fn read(wasm: &[u8]) -> Result<Read, String> {
    let said = |e: wasmparser::BinaryReaderError| e.to_string();
    let place = |at: u64| usize::try_from(at).map_err(|_| "a place is past what a machine holds");
    let mut types: Vec<FuncType> = Vec::new();
    // The type index of each function, the imported ones first
    let mut function_types: Vec<u32> = Vec::new();
    let mut functions = 0usize;
    let mut code = None;
    let mut bodies = Vec::new();
    // The body that is read next: its number among those the module
    // defines, and where its size is written
    let (mut number, mut size_at) = (0usize, 0usize);
    for payload in Parser::new(0).parse_all(wasm) {
        match payload.map_err(said)? {
            Payload::TypeSection(section) => {
                for ty in section.into_iter_err_on_gc_types() {
                    types.push(ty.map_err(said)?);
                }
            }
            Payload::ImportSection(section) => {
                for import in section.into_imports() {
                    if let TypeRef::Func(ty) | TypeRef::FuncExact(ty) = import.map_err(said)?.ty {
                        function_types.push(ty);
                    }
                }
            }
            Payload::FunctionSection(section) => {
                functions += section.count() as usize;
                for ty in section {
                    function_types.push(ty.map_err(said)?);
                }
            }
            Payload::CodeSectionStart {
                unchecked_range, ..
            } => {
                let (start, end) = (place(unchecked_range.start)?, place(unchecked_range.end)?);
                code = Some((start, end));
                size_at = leb_u32(wasm, start)?.1;
            }
            Payload::CodeSectionEntry(body) => {
                let (start, end) = (place(body.range().start)?, place(body.range().end)?);
                if leb_u32(wasm, size_at)? != (end - start, start) {
                    return Err("a function body is not where its size says".to_string());
                }
                let type_of = |index: u32| {
                    types
                        .get(index as usize)
                        .ok_or("a type index is out of range")
                };
                let type_of_function = |index: usize| {
                    function_types
                        .get(index)
                        .ok_or("a function index is out of range")
                        .and_then(|ty| type_of(*ty))
                };
                let imported = function_types
                    .len()
                    .checked_sub(functions)
                    .ok_or("a function has no type")?;
                let own = type_of_function(imported + number)?;
                let mut of_another_type = Vec::new();
                let mut operators = body.get_operators_reader().map_err(said)?;
                while !operators.eof() {
                    let (operator, at) = operators.read_with_offset().map_err(said)?;
                    let called = match operator {
                        Operator::ReturnCall { function_index } => {
                            type_of_function(function_index as usize)?
                        }
                        Operator::ReturnCallIndirect { type_index, .. } => type_of(type_index)?,
                        _ => continue,
                    };
                    if called != own {
                        of_another_type.push(TailCall {
                            at: place(at)?,
                            after: place(operators.original_position())?,
                        });
                    }
                }
                if !of_another_type.is_empty() {
                    bodies.push(Body {
                        size_at,
                        start,
                        end,
                        of_another_type,
                    });
                }
                number += 1;
                size_at = end;
            }
            _ => {}
        }
    }
    Ok(Read {
        functions,
        code,
        bodies,
    })
}

/// The module with each tail call of `bodies` written as a call and a
/// return: `return_call x` as `call x`, `return`; `return_call_indirect y t`
/// as `call_indirect y t`, `return`. A body that holds one is a byte longer
/// for each, and its size and the size of the code section say so. Every
/// other byte of the module is as it was.
fn as_calls_and_returns(
    wasm: Vec<u8>,
    code: Option<(usize, usize)>,
    bodies: &[Body],
) -> Result<Vec<u8>, String> {
    let (Some((content, end)), false) = (code, bodies.is_empty()) else {
        return Ok(wasm);
    };
    // Where the section begins: its id, before its size
    let mut section = 8;
    loop {
        let (size, begins) = leb_u32(&wasm, section + 1)?;
        if begins == content {
            break;
        }
        section = begins + size;
    }
    let mut made = Vec::with_capacity(end - content + 2 * bodies.len());
    let mut copied = content;
    for body in bodies {
        made.extend_from_slice(&wasm[copied..body.size_at]);
        let mut written = Vec::with_capacity(body.end - body.start + body.of_another_type.len());
        let mut from = body.start;
        for call in &body.of_another_type {
            written.extend_from_slice(&wasm[from..call.at]);
            written.push(match wasm[call.at] {
                0x12 => 0x10,
                0x13 => 0x11,
                _ => return Err("a tail call is not where it was read".to_string()),
            });
            written.extend_from_slice(&wasm[call.at + 1..call.after]);
            written.push(0x0f);
            from = call.after;
        }
        written.extend_from_slice(&wasm[from..body.end]);
        leb(written.len(), &mut made);
        made.extend_from_slice(&written);
        copied = body.end;
    }
    made.extend_from_slice(&wasm[copied..end]);
    let mut out = Vec::with_capacity(wasm.len() + made.len() - (end - content) + 5);
    out.extend_from_slice(&wasm[..section]);
    out.push(10);
    leb(made.len(), &mut out);
    out.extend_from_slice(&made);
    out.extend_from_slice(&wasm[end..]);
    Ok(out)
}

/// Returns `wasm` as the compiler is handed it: without the custom sections
/// its author wrote but for `psizam.execution` ([`without_authors_sections`]),
/// with each tail call to a function of another type as a call and a return
/// ([`as_calls_and_returns`]), with the stack cost of each of its defined
/// functions attached and its start function deferred (`with_costs(wasm,
/// Some(costs))` of the shim; the node never compiles an unmetered module).
pub fn with_costs(wasm: &[u8], costs: &[u32]) -> Result<Vec<u8>, String> {
    let out = without_authors_sections(wasm, costs.len() * 4 + 64)?;
    // (what is handed on is what is read: a section that is left out is
    // read by no parser of the engine's, here or in a compiler)
    let Read {
        functions,
        code,
        bodies,
    } = read(&out)?;
    if costs.len() != functions {
        return Err(format!(
            "{} stack costs for {} functions",
            costs.len(),
            functions
        ));
    }
    let mut out = as_calls_and_returns(out, code, &bodies)?;
    // The host sets budgets as u32; a cost beyond this can never be met.
    if costs.iter().any(|cost| *cost >= 1 << 31) {
        return Err("function stack cost is too large".to_string());
    }
    let data: Vec<u8> = costs.iter().flat_map(|cost| cost.to_le_bytes()).collect();
    append_custom(&mut out, COSTS_SECTION, &data);
    append_custom(&mut out, DEFER_START_SECTION, &[]);
    Ok(out)
}

/// Returns `wasm` as an unmetered module (`with_costs(wasm, None)` of the
/// shim): every function costs nothing and the start function runs at
/// instantiation as usual. The node never compiles one; `psitest` compiles
/// its test module this way (`programs/psitest/main.cpp`, `test_module`).
/// That module is neither a claim's code nor a service's, and it is handed
/// on with what its author wrote, the names of its functions among it, for
/// the developer whose test it is.
pub fn unmetered(wasm: &[u8]) -> Result<Vec<u8>, String> {
    let mut functions = 0usize;
    for payload in Parser::new(0).parse_all(wasm) {
        if let Payload::FunctionSection(section) = payload.map_err(|e| e.to_string())? {
            functions += section.count() as usize;
        }
    }
    let mut out = wasm.to_vec();
    append_custom(&mut out, COSTS_SECTION, &vec![0u8; functions * 4]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EMPTY: [u8; 8] = [0, 97, 115, 109, 1, 0, 0, 0];

    #[test]
    fn sections_are_appended_and_nothing_else_changes() {
        // (module (func) (func))
        let mut wasm = EMPTY.to_vec();
        wasm.extend_from_slice(&[
            1, 4, 1, 0x60, 0, 0, 3, 3, 2, 0, 0, 10, 7, 2, 2, 0, 11, 2, 0, 11,
        ]);
        let out = with_costs(&wasm, &[16, 0x01020304]).unwrap();
        assert_eq!(&out[..wasm.len()], &wasm[..]);
        let mut expected = vec![0, 27, 18];
        expected.extend_from_slice(b"psizam.stack-costs");
        expected.extend_from_slice(&[16, 0, 0, 0, 4, 3, 2, 1]);
        expected.extend_from_slice(&[0, 19, 18]);
        expected.extend_from_slice(b"psizam.defer-start");
        assert_eq!(&out[wasm.len()..], &expected[..]);
        // What comes out is still a module, with the two sections last.
        let names: Vec<String> = Parser::new(0)
            .parse_all(&out)
            .filter_map(|p| match p.unwrap() {
                Payload::CustomSection(s) => Some(s.name().to_string()),
                _ => None,
            })
            .collect();
        assert_eq!(names, [COSTS_SECTION, DEFER_START_SECTION]);
    }

    /// A custom section, as a module holds it.
    fn custom(name: &str, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        append_custom(&mut out, name, data);
        out
    }

    /// NO CUSTOM SECTION OF AN AUTHOR'S IS HANDED ON, BUT
    /// `psizam.execution`. A module of two functions with a custom section
    /// before, between and after its sections: the two of which the
    /// compiler refuses a module, an author's own costs and an author's own
    /// word to hold the start function back, names, debugging information,
    /// branch hints, a list of features, the profile twice, and a section
    /// whose name is of 100,001 bytes, one more than the engine's parser
    /// takes for a name. (Admission holds the name of a custom section to
    /// the limit for a symbol, whose ceiling is those 100,000, so no
    /// admitted module has one. This place does not lean on that: the
    /// functions are counted in the module as it is handed on, and no
    /// parser of the engine's is given a section that is left out.) What
    /// comes out is the module's own sections in their order, with the
    /// profile where it stood each time, and then the node's two.
    #[test]
    fn no_custom_section_of_an_authors_is_handed_on_but_the_profile() {
        let types: &[u8] = &[1, 4, 1, 0x60, 0, 0];
        let functions: &[u8] = &[3, 3, 2, 0, 0];
        let code: &[u8] = &[10, 7, 2, 2, 0, 11, 2, 0, 11];
        let profile = custom(EXECUTION_SECTION, &[0x01, 0x10, 0x10, 0x00]);
        let authored = [
            &EMPTY[..],
            &custom("webidl-bindings", b""),
            types,
            &profile,
            &custom(COSTS_SECTION, &[0, 0, 0, 0x40]),
            functions,
            &custom("wasm-interface-types", b"anything"),
            &custom(DEFER_START_SECTION, b"x"),
            code,
            &custom("name", b"names"),
            &custom(".debug_info", b"debugging"),
            &custom("metadata.code.branch_hint", &[0]),
            &profile,
            &custom("target_features", &[0]),
            &custom("psizam.execution.", b"a name that only begins so"),
            &custom("", b"no name at all"),
        ]
        .concat();
        let wasm = [&authored[..], &custom(&"n".repeat(100_001), b"")].concat();
        let expected = [
            &EMPTY[..],
            types,
            &profile,
            functions,
            code,
            &profile,
            &custom(COSTS_SECTION, &[16, 0, 0, 0, 32, 0, 0, 0]),
            &custom(DEFER_START_SECTION, &[]),
        ]
        .concat();
        assert_eq!(with_costs(&wasm, &[16, 32]).unwrap(), expected);
        // (the module of a tester program is no code of a chain: it keeps
        // what its author wrote, the names of its functions among it, and
        // the engine's parser reads it as it is)
        assert_eq!(
            &unmetered(&authored).unwrap()[..authored.len()],
            &authored[..]
        );
        assert!(unmetered(&wasm).is_err());
    }

    /// A module whose sections cannot be told apart is handed to no
    /// compiler: a section that says it is longer than the module, and a
    /// custom section whose name is longer than the section.
    #[test]
    fn a_module_whose_sections_cannot_be_read_is_refused() {
        let mut long = EMPTY.to_vec();
        long.extend_from_slice(&[0, 9, 1, b'x']);
        assert!(with_costs(&long, &[]).is_err());
        let mut name = EMPTY.to_vec();
        name.extend_from_slice(&[0, 2, 5, b'x']);
        assert!(with_costs(&name, &[]).is_err());
    }

    /// What the compiler is handed of a module, without the node's two
    /// sections after it.
    fn handed_on(wasm: &[u8], functions: usize) -> Vec<u8> {
        let mut out = with_costs(wasm, &vec![16; functions]).unwrap();
        let node = custom(COSTS_SECTION, &[16, 0, 0, 0].repeat(functions)).len()
            + custom(DEFER_START_SECTION, &[]).len();
        out.truncate(out.len() - node);
        out
    }

    /// A module of nine functions around one host function of two
    /// parameters. As an author wrote it: `tail` is `return_call`,
    /// `tail_indirect` is `return_call_indirect`, and `then` is nothing. As
    /// the compiler is handed it: `call`, `call_indirect`, and `return`.
    fn of_two_types(tail: &str, tail_indirect: &str, then: &str) -> Vec<u8> {
        // (the body of `$long` is 127 bytes as written: its size is of two
        // bytes once the tail call in it is a call and a return)
        let nops = "nop ".repeat(119);
        wat::parse_str(format!(
            r#"(module
  (type $unary (func (param i32) (result i32)))
  (type $unary_again (func (param i32) (result i32)))
  (type $binary (func (param i32 i32) (result i32)))
  (import "env" "host" (func $host (type $binary)))
  (table 1 funcref)
  (func $same (type $unary)
    local.get 0
    return_call $under_another_index)
  (func $under_another_index (type $unary_again)
    local.get 0
    return_call $same)
  (func $same_as_the_host (type $binary)
    local.get 0
    local.get 1
    return_call $host)
  (func $same_through_the_table (type $unary)
    local.get 0
    i32.const 0
    return_call_indirect (type $unary_again))
  (func $another (type $unary)
    local.get 0
    local.get 0
    {tail} $host {then})
  (func $another_through_the_table (type $binary)
    local.get 0
    local.get 1
    {tail_indirect} (type $unary) {then})
  (func $twice_and_in_a_block (type $unary)
    (block (result i64)
      local.get 0
      local.get 0
      {tail} $host {then})
    drop
    local.get 0
    i32.const 0
    i32.const 0
    {tail_indirect} (type $binary) {then})
  (func $never_reached (type $unary)
    unreachable
    local.get 0
    local.get 0
    {tail} $host {then})
  (func $long (type $unary)
    {nops}
    local.get 0
    local.get 0
    {tail} $host {then}))"#
        ))
        .unwrap()
    }

    /// A TAIL CALL TO A FUNCTION OF ANOTHER TYPE IS HANDED ON AS A CALL AND
    /// A RETURN, AND NO OTHER IS (`doc/consensus/tail-calls.md`, section
    /// 4). Of the same type, and left as they are: a function of the type
    /// under the same index and under another index, the host function,
    /// and the type named for a call through the table. Of another type:
    /// named and through the table, twice in one body and inside a block,
    /// where the code is never reached, and in a body whose size takes a
    /// byte more for it.
    #[test]
    fn a_tail_call_to_a_function_of_another_type_is_handed_on_as_a_call_and_a_return() {
        // (the names an author's tool writes are handed to no compiler)
        let names_gone = |wasm: Vec<u8>| without_authors_sections(&wasm, 0).unwrap();
        let written = of_two_types("return_call", "return_call_indirect", "");
        let handed = names_gone(of_two_types("call", "call_indirect", "return"));
        assert_eq!(handed.len(), names_gone(written.clone()).len() + 6 + 1);
        assert_eq!(handed_on(&written, 9), handed);
        // What holds none of another type is handed on byte for byte
        assert_eq!(handed_on(&handed, 9), handed);
    }

    /// The sizes of the code section and of a body may be written longer
    /// than they need be: what is handed on has each as its number.
    #[test]
    fn a_size_written_long_is_read_and_written_as_its_number() {
        // (func (param i32) return_call 1) (func)
        let types: &[u8] = &[1, 8, 2, 0x60, 1, 0x7f, 0, 0x60, 0, 0];
        let functions: &[u8] = &[3, 3, 2, 0, 1];
        let long = |n: u8| [n | 0x80, 0x80, 0x80, 0x80, 0];
        let written = [
            &EMPTY[..],
            types,
            functions,
            &[10],
            &long(13),
            &[2],
            &long(4),
            &[0, 0x12, 1, 0x0b],
            &[2, 0, 0x0b],
        ]
        .concat();
        let handed = [
            &EMPTY[..],
            types,
            functions,
            &[10, 10, 2],
            &[5, 0, 0x10, 1, 0x0f, 0x0b],
            &[2, 0, 0x0b],
        ]
        .concat();
        assert_eq!(handed_on(&written, 2), handed);
    }

    #[test]
    fn an_unmetered_module_has_zero_costs_and_no_deferred_start() {
        let mut wasm = EMPTY.to_vec();
        wasm.extend_from_slice(&[
            1, 4, 1, 0x60, 0, 0, 3, 3, 2, 0, 0, 10, 7, 2, 2, 0, 11, 2, 0, 11,
        ]);
        let out = unmetered(&wasm).unwrap();
        let mut expected = vec![0, 27, 18];
        expected.extend_from_slice(b"psizam.stack-costs");
        expected.extend_from_slice(&[0; 8]);
        assert_eq!(&out[wasm.len()..], &expected[..]);
    }

    #[test]
    fn the_number_of_costs_is_the_number_of_functions() {
        assert_eq!(
            with_costs(&EMPTY, &[16]).unwrap_err(),
            "1 stack costs for 0 functions"
        );
        assert!(with_costs(&EMPTY, &[]).is_ok());
    }

    #[test]
    fn a_long_section_has_a_multi_byte_length() {
        let mut wasm = EMPTY.to_vec();
        // 100 functions of type 0.
        wasm.extend_from_slice(&[1, 4, 1, 0x60, 0, 0, 3, 101, 100]);
        wasm.extend(std::iter::repeat_n(0, 100));
        // And their bodies: 1 + 100 * 3 = 301 bytes.
        wasm.extend_from_slice(&[10, 0xad, 0x02, 100]);
        for _ in 0..100 {
            wasm.extend_from_slice(&[2, 0, 11]);
        }
        let out = with_costs(&wasm, &[16; 100]).unwrap();
        // 1 + 18 + 400 = 419 = 0xa3 0x03
        assert_eq!(&out[wasm.len()..wasm.len() + 4], &[0, 0xa3, 0x03, 18]);
    }
}

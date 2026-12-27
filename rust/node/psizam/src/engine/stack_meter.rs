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
//! after everything it holds. Nothing else about the module changes.

use wasmparser::{Parser, Payload};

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

/// Returns `wasm` as the compiler is handed it: without the custom sections
/// its author wrote but for `psizam.execution` ([`without_authors_sections`]),
/// with the stack cost of each of its defined functions attached and its
/// start function deferred (`with_costs(wasm, Some(costs))` of the shim; the
/// node never compiles an unmetered module).
pub fn with_costs(wasm: &[u8], costs: &[u32]) -> Result<Vec<u8>, String> {
    let mut out = without_authors_sections(wasm, costs.len() * 4 + 64)?;
    // (the functions are counted in what is handed on: a section that is
    // left out is read by no parser of the engine's, here or in a compiler)
    let mut functions = 0usize;
    for payload in Parser::new(0).parse_all(&out) {
        if let Payload::FunctionSection(section) = payload.map_err(|e| e.to_string())? {
            functions += section.count() as usize;
        }
    }
    if costs.len() != functions {
        return Err(format!(
            "{} stack costs for {} functions",
            costs.len(),
            functions
        ));
    }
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

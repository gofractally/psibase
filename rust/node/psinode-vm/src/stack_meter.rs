//! Deterministic stack accounting: attaching the cost of each function to a
//! module, for the fork's compiler to enforce (`Config::psizam_stack_meter`).
//!
//! A port of `psizam/wasmtime/shim/src/stack_meter.rs`. The budget travels as
//! a hidden argument of every wasm function; a function traps with a stack
//! overflow if less remains than it costs, and passes the difference to what
//! it calls. The costs are psizam's (`psinode_admission::Admitted::costs`).
//!
//! Nothing else about the module changes: the two custom sections are
//! appended after everything the module contains.

use wasmparser::{Parser, Payload};

/// One little-endian `u32` per defined function, in order. The compiler reads
/// the last section of this name, so one already in the module has no effect.
pub const COSTS_SECTION: &str = "psizam.stack-costs";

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

/// Returns `wasm` with the stack cost of each of its defined functions
/// attached and its start function deferred (`with_costs(wasm, Some(costs))`
/// of the shim; the node never compiles an unmetered module).
pub fn with_costs(wasm: &[u8], costs: &[u32]) -> Result<Vec<u8>, String> {
    let mut functions = 0usize;
    for payload in Parser::new(0).parse_all(wasm) {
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
    let mut out = wasm.to_vec();
    append_custom(&mut out, COSTS_SECTION, &data);
    append_custom(&mut out, DEFER_START_SECTION, &[]);
    Ok(out)
}

/// Returns `wasm` as an unmetered module (`with_costs(wasm, None)` of the
/// shim): every function costs nothing and the start function runs at
/// instantiation as usual. The node never compiles one; `psitest` compiles
/// its test module this way (`programs/psitest/main.cpp`, `test_module`).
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

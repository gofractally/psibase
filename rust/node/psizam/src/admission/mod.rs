//! The wasm admission check of a psibase node: whether a module may be
//! installed and run, decided from its bytes and the chain's wasm
//! configuration alone, so that every node decides alike.
//!
//! This is a port of the C++ node's check, not a new one. The C++ decides
//! with `psibase::admitNativeWasm` (`libraries/psibase/native/src/
//! PsizamPolicy.cpp`): a first pass over the module's declarations
//! (`validateNativeWasm`), then psizam's parser and validator under
//! `NativeVMOptions` with a code writer that measures what the parser has no
//! option for, then the rules for a service (imports and entry points). Each
//! of those is reproduced here statement for statement, psizam's departures
//! from the WebAssembly specification included, because the C++ is what the
//! live network runs. `NOTES.md` lists the rules and where each comes from,
//! and what the differential test against the C++ covers.
//!
//! ```
//! use psizam::admission::{admit, least_stack_of_entry, VmOptions};
//!
//! // (module (func (export "called") (param i64 i64 i64 i32 i32)))
//! let wasm = [
//!     0, 97, 115, 109, 1, 0, 0, 0, // header
//!     1, 9, 1, 96, 5, 126, 126, 126, 127, 127, 0, // types
//!     3, 2, 1, 0, // functions
//!     7, 10, 1, 6, 99, 97, 108, 108, 101, 100, 0, 0, // exports
//!     10, 4, 1, 2, 0, 11, // code
//! ];
//! let admitted = admit(&wasm, &VmOptions::default()).unwrap();
//! assert_eq!(admitted.entry_points.start, None);
//! assert_eq!(admitted.entry_points.called, Some(0));
//! // The stack cost of each function: its parameters' bytes plus 16. This
//! // one has nothing else, so it is the least `called` can cost.
//! assert_eq!(admitted.costs, [48]);
//! assert_eq!(least_stack_of_entry("called"), Some(48));
//!
//! let refusal = admit(&wasm[..wasm.len() - 1], &VmOptions::default()).unwrap_err();
//! assert_eq!(refusal.reason, "truncated native WASM declaration");
//! ```

// The decision is plain safe Rust over the standard library alone.
// tests/no_dependencies.rs holds the module to the second half.
#![forbid(unsafe_code)]

mod body;
mod claim;
mod host;
mod module;
mod options;
mod prepass;
mod reader;
mod tables;
mod writer;

use std::fmt;

pub use self::host::{
    entry_type, least_stack_of_entry, EntryPoints, HostFunction, DEBUG_HOST_FUNCTION,
    HOST_FUNCTIONS, LOCAL_HOST_FUNCTIONS,
};
pub use self::options::{AboveCeiling, Member, UnderFloor, VmOptions};

use self::reader::Fail;

/// Which rule is applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// The chain's rule for service code (`admitNativeWasm`, `allowLocal`
    /// false): what a transaction that sets code is checked with, on a
    /// chain whose debug status is not set: `writeConsole` is refused.
    Chain,
    /// The chain's rule on a chain whose debug status is set (host-api.md,
    /// section 6): the same, with `writeConsole`.
    DebugChain,
    /// The same, also accepting the host functions of node-local services
    /// (`allowLocal` true). Never for code a transaction puts on chain.
    Local,
    /// Admission without the rules for a service: no check of imports or
    /// entry points (`admitNativeModule`). For tools that probe the limits.
    Module,
}

/// The float profile a code version (`CodeRow::vmVersion`) executes under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloatProfile {
    /// Version 0: the strict WebAssembly deterministic profile.
    Strict,
    /// Versions 1 and 2: the deterministic performance profile (fused
    /// relaxed_madd).
    Performance,
}

/// The code version that is version 1 with the tail-call instructions
/// (`doc/consensus/tail-calls.md`).
pub const VM_VERSION_TAIL_CALLS: u8 = 2;

/// Whether code of this version may hold `return_call` and
/// `return_call_indirect`: `NativeVMOptions::enable_tail_calls` for the
/// version.
pub fn admits_tail_calls(vm_version: u8) -> bool {
    vm_version == VM_VERSION_TAIL_CALLS
}

impl FloatProfile {
    /// `nativeFloatProfile(vmVersion)`: a version this node does not know
    /// has none, and its code is refused.
    pub fn of_vm_version(vm_version: u8) -> Option<FloatProfile> {
        match vm_version {
            0 => Some(FloatProfile::Strict),
            1 | VM_VERSION_TAIL_CALLS => Some(FloatProfile::Performance),
            _ => None,
        }
    }
}

/// What admission learns about a module it admits (`NativeAdmission`, plus
/// the measure the C++ computes and does not return).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Admitted {
    /// psizam's stack byte cost of each function the module defines, in
    /// order: what a metered compile needs. A call takes this much from
    /// `max_stack_bytes`.
    pub costs: Vec<u32>,
    /// Empty for [`Scope::Module`].
    pub entry_points: EntryPoints,
    /// What `max_branch_local_pairs` limits, for each function the module
    /// defines (`nativeBranchLocalPairs`).
    pub branch_local_pairs: Vec<u64>,
    /// The number of imported functions: `costs[i]` is of function
    /// `imported_functions + i` of the function index space.
    pub imported_functions: u32,
    pub float_profile: FloatProfile,
}

/// Where admission stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// The configuration or the code version cannot be used at all
    /// (`NativeVMOptions`' constructor).
    Configuration,
    /// The first pass, over the declarations (`validateNativeWasm`).
    Declarations,
    /// psizam's parser and validator, and admission's code writer.
    Parser,
    /// The rules for a service: imports and entry points.
    Service,
    /// The rule for the code a claim names, asked of what the stages
    /// above admitted ([`admit_for_a_claim`]): the module holds a float,
    /// a vector or an atomic operator.
    Claim,
}

/// A module that is not admitted. `reason` is the message of the C++
/// exception for the same module (the differential test holds the two
/// equal), but only the refusal itself is a consensus matter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub stage: Stage,
    pub reason: String,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.reason)
    }
}

impl std::error::Error for Refusal {}

/// psizam's words for a tail-call instruction in code of a version that
/// has none. The reason of that refusal is these words twice, as every
/// refusal of the parser is.
pub(crate) const TAIL_CALLS_NOT_ENABLED: &str = "tail calls not enabled";

/// The words for the reference type `externref` in a module
/// ([`module::no_externref`]). The reason of that refusal is these words
/// twice, as every refusal of the parser is. They are this node program's
/// and no words of psizam: the rule is the node's own.
pub(crate) const EXTERNREF_NOT_ENABLED: &str = "externref not enabled";

impl Refusal {
    /// Whether the module was refused for a tail-call instruction
    /// (`return_call`, `return_call_indirect`) under a version that has
    /// none: the first thing in it that admission refused. A node asks
    /// where code is named by its hash, which is judged by the rules of
    /// version 0 whatever version it is stored under
    /// (`doc/consensus/tail-calls.md`, section 1).
    pub fn is_for_a_tail_call(&self) -> bool {
        self.stage == Stage::Parser
            && self
                .reason
                .strip_prefix(TAIL_CALLS_NOT_ENABLED)
                .and_then(|rest| rest.strip_prefix(": "))
                == Some(TAIL_CALLS_NOT_ENABLED)
    }
}

/// The chain's admission rule for service code under `options`, for code
/// version 0: [`admit_with`] with [`Scope::Chain`].
pub fn admit(wasm: &[u8], options: &VmOptions) -> Result<Admitted, Refusal> {
    admit_with(wasm, options, 0, Scope::Chain)
}

/// `admitNativeWasm(code, options, vmVersion, allowLocal)` and
/// `admitNativeModule(code, options, vmVersion)`.
///
/// Reads nothing but its arguments and the fixed tables of this crate. Does
/// not panic and does not allocate more than a small multiple of the
/// module's size, whatever the bytes are, for a configuration at or below
/// its ceilings ([`VmOptions::check_ceilings`]; like the C++, this function
/// does not apply the ceilings itself).
pub fn admit_with(
    wasm: &[u8],
    options: &VmOptions,
    vm_version: u8,
    scope: Scope,
) -> Result<Admitted, Refusal> {
    run(wasm, options, vm_version, scope, false).map(|(admitted, _)| admitted)
}

/// [`admit_with`] FOR THE CODE A CLAIM NAMES, which is held to one rule
/// more (`doc/consensus/claims.md`, section 7): it holds no float and no
/// vector, in a type or in an operator, and no atomic operator. A claim's
/// run is counted, and the count weighs none of them.
///
/// The rule is asked of what admission admitted: a module admission
/// refuses is refused in admission's words, whatever else it holds. Its
/// own refusal is of the stage [`Stage::Claim`], and says the first thing
/// found, by its bytes, and that a claim's code may hold none.
pub fn admit_for_a_claim(
    wasm: &[u8],
    options: &VmOptions,
    vm_version: u8,
    scope: Scope,
) -> Result<Admitted, Refusal> {
    let (admitted, found) = run(wasm, options, vm_version, scope, false)?;
    match found {
        None => Ok(admitted),
        Some(found) => Err(Refusal {
            stage: Stage::Claim,
            reason: format!("{found}: a claim's code may hold none"),
        }),
    }
}

/// `nativeBranchLocalPairs`: [`Scope::Module`] admission, except that
/// `max_branch_local_pairs` and `max_module_branch_local_pairs` are not
/// applied, so that a module above them can be measured.
pub fn branch_local_pairs(
    wasm: &[u8],
    options: &VmOptions,
    vm_version: u8,
) -> Result<Admitted, Refusal> {
    run(wasm, options, vm_version, Scope::Module, true).map(|(admitted, _)| admitted)
}

/// The parser's refusals for the limits the first pass leaves to it, by the
/// member of the configuration they enforce (`limitOf`, `PsizamPolicy.cpp`).
fn limit_of(detail: &str) -> &'static str {
    match detail {
        "mutable globals exceeded limit" => "native WASM exceeds max_mutable_global_bytes: ",
        "local variable limit exceeded" => "native WASM exceeds max_func_local_bytes: ",
        "nested structures validation failure" => "native WASM exceeds max_nested_structures: ",
        "Too many labels in br_table" => "native WASM exceeds max_br_table_elements: ",
        _ => "",
    }
}

/// THE FIRST STAGE OF ADMISSION, WHICH READS NO BYTE OF ANY MODULE
/// (`NativeVMOptions`' constructor): whether code can be admitted under
/// this configuration and code version at all. What it refuses it refuses
/// for every module. [`admit_with`] begins with it; a caller that must
/// know before it has a module asks it by itself (a node, of the limits a
/// claim's code is loaded under: doc/consensus/claims-build.md, 4.3, B2c).
pub fn check_configuration(options: &VmOptions, vm_version: u8) -> Result<FloatProfile, Refusal> {
    let refuse = |reason: &str| Refusal {
        stage: Stage::Configuration,
        reason: reason.into(),
    };
    let Some(float_profile) = FloatProfile::of_vm_version(vm_version) else {
        return Err(refuse("vmVersion is not supported"));
    };
    if options.max_pages > 65536 {
        return Err(refuse("native WASM policy exceeds memory32 page limit"));
    }
    if options.max_stack_bytes > i32::MAX as u32 {
        return Err(refuse(
            "native WASM stack policy exceeds signed code-offset limit",
        ));
    }
    Ok(float_profile)
}

fn run(
    wasm: &[u8],
    options: &VmOptions,
    vm_version: u8,
    scope: Scope,
    measure_only: bool,
) -> Result<(Admitted, Option<claim::Found>), Refusal> {
    let refuse = |stage, reason: String| Refusal { stage, reason };

    let float_profile = check_configuration(options, vm_version)?;

    prepass::validate(wasm, options).map_err(|reason| refuse(Stage::Declarations, reason))?;

    let mut parser = module::Parser::new(options, measure_only, admits_tail_calls(vm_version));
    parser.parse_module(wasm).map_err(|fail| match fail {
        // psizam reports the reason separately from the kind of error, and
        // both are the message.
        Fail::Psizam(detail) => refuse(
            Stage::Parser,
            format!("{}{}: {}", limit_of(detail), detail, detail),
        ),
        Fail::Other(reason) => refuse(Stage::Parser, reason),
    })?;
    let found = parser.notes.first();
    let module = parser.module;

    let mut entry_points = EntryPoints::default();
    if scope != Scope::Module {
        host::check_imports(&module, scope == Scope::Local, scope != Scope::Chain)
            .map_err(|reason| refuse(Stage::Service, reason))?;
        entry_points =
            host::entry_points(&module).map_err(|reason| refuse(Stage::Service, reason))?;
    }
    let admitted = Admitted {
        costs: module.costs,
        entry_points,
        branch_local_pairs: module.pairs,
        imported_functions: module.imported_functions,
        float_profile,
    };
    Ok((admitted, found))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leb(mut n: u32) -> Vec<u8> {
        let mut out = Vec::new();
        loop {
            let b = (n & 0x7f) as u8;
            n >>= 7;
            if n == 0 {
                out.push(b);
                return out;
            }
            out.push(b | 0x80);
        }
    }

    /// A module of one function `() -> ()` with these instructions (and the
    /// final end), and `locals` i64 locals.
    fn module(locals: u32, code: &[u8]) -> Vec<u8> {
        let mut body = if locals == 0 {
            vec![0]
        } else {
            [vec![1], leb(locals), vec![0x7e]].concat()
        };
        body.extend(code);
        body.push(0x0b);
        let mut out = b"\0asm\x01\0\0\0".to_vec();
        out.extend([1, 4, 1, 0x60, 0, 0, 3, 2, 1, 0, 10]);
        out.extend(leb(body.len() as u32
            + 1
            + leb(body.len() as u32).len() as u32));
        out.push(1);
        out.extend(leb(body.len() as u32));
        out.extend(body);
        out
    }

    fn cost(locals: u32, code: &[u8]) -> u32 {
        admit_with(
            &module(locals, code),
            &VmOptions::default(),
            0,
            Scope::Module,
        )
        .expect("admitted")
        .costs[0]
    }

    /// The stack cost of a function, in psizam's accounting: 16, plus the
    /// most bytes its parameters, locals and operands take at once.
    #[test]
    fn stack_costs() {
        assert_eq!(cost(0, &[]), 16);
        assert_eq!(cost(3, &[]), 16 + 24);
        // i32.const 0, i64.const 0, drop, drop
        assert_eq!(cost(0, &[0x41, 0, 0x42, 0, 0x1a, 0x1a]), 16 + 12);
        // v128.const, drop
        assert_eq!(
            cost(1, &[&[0xfd, 0x0c][..], &[0; 16], &[0x1a]].concat()),
            16 + 8 + 16
        );
        // ref.null func, drop: a reference is 8 bytes
        assert_eq!(cost(0, &[0xd0, 0x70, 0x1a]), 16 + 8);
    }

    /// THE LEAST AN ENTRY POINT COSTS OF THE STACK IS WHAT THE ACCOUNTING
    /// GIVES A FUNCTION OF ITS TYPE WITH NOTHING IN IT: the fixed part of
    /// every function and the bytes of its parameters. Seen against a
    /// module that is admitted: its `called`, with no local and an empty
    /// body, costs what [`least_stack_of_entry`] says, and one local or
    /// one operand more costs more. The figures are pinned: a chain's
    /// limits are held to them (doc/consensus/claims-build.md, 4.3, B2d).
    #[test]
    fn the_least_an_entry_point_costs_of_the_stack() {
        // (module (func (export "called") (param i64 i64 i64 i32 i32) BODY))
        let called = |locals: &[u8], code: &[u8]| {
            let body = [locals, code, &[0x0b]].concat();
            let wasm = [
                &[0, 97, 115, 109, 1, 0, 0, 0][..],
                &[1, 9, 1, 0x60, 5, 0x7e, 0x7e, 0x7e, 0x7f, 0x7f, 0],
                &[3, 2, 1, 0],
                &[7, 10, 1, 6, 99, 97, 108, 108, 101, 100, 0, 0],
                &[10, body.len() as u8 + 2, 1, body.len() as u8],
                &body,
            ]
            .concat();
            admit(&wasm, &VmOptions::default()).expect("admitted").costs[0]
        };
        let least = least_stack_of_entry("called").expect("an entry point");
        assert_eq!(called(&[0], &[]), least);
        // one local of 32 bits; i32.const 0, drop
        assert_eq!(called(&[1, 1, 0x7f], &[]), least + 4);
        assert_eq!(called(&[0], &[0x41, 0, 0x1a]), least + 4);
        assert_eq!(least, 48);
        for name in ["processTransaction", "serve", "recv", "close"] {
            assert_eq!(least_stack_of_entry(name), Some(24), "{name}");
        }
        assert_eq!(least_stack_of_entry("start"), Some(24));
        assert_eq!(least_stack_of_entry("psibase_alloc"), Some(20));
        assert_eq!(least_stack_of_entry("run"), None);
        // (a function with no parameter: the fixed part alone)
        assert_eq!(body::least_stack_cost(&[]).ok(), Some(cost(0, &[])));
    }

    /// Three properties of psizam's accounting around unreachable code that
    /// a validator written from the specification would not have. They are
    /// part of the consensus rule as it stands (NOTES.md, "Risks").
    #[test]
    fn stack_costs_around_unreachable_code() {
        // Operands of unreachable code are not counted:
        // unreachable, then 100 x i64.const 0, 100 x drop.
        let pushes = [[0x42u8, 0].repeat(100), vec![0x1a; 100]].concat();
        assert_eq!(cost(0, &[&[0x00][..], &pushes].concat()), 16);
        // Operands a branch discards stay counted for the rest of the
        // function: three times (block, i64.const 0, br 0, end).
        assert_eq!(
            cost(0, &[0x02, 0x40, 0x42, 0, 0x0c, 0, 0x0b].repeat(3)),
            16 + 24
        );
        // Two instructions that end reachable code in one block (here br 0,
        // br 0) change nothing for the code after the block. (They used to
        // stop the count for the rest of the function: the 100 i64 below,
        // live at once, cost nothing.)
        let after = [&[0x02, 0x40, 0x0c, 0, 0x0c, 0, 0x0b][..], &pushes].concat();
        assert_eq!(cost(0, &after), 16 + 800);
        // The same pushes without the block in front of them.
        assert_eq!(cost(0, &pushes), 16 + 800);
    }

    #[test]
    fn code_versions() {
        let wasm = module(0, &[]);
        let options = VmOptions::default();
        assert_eq!(
            admit_with(&wasm, &options, 1, Scope::Module)
                .unwrap()
                .float_profile,
            FloatProfile::Performance
        );
        // Version 2 is version 1 with tail calls (tests/tail_calls.rs).
        assert_eq!(
            admit_with(&wasm, &options, 2, Scope::Module)
                .unwrap()
                .float_profile,
            FloatProfile::Performance
        );
        assert!(!admits_tail_calls(0) && !admits_tail_calls(1) && admits_tail_calls(2));
        for unknown in [3, 4, 255] {
            let refusal = admit_with(&wasm, &options, unknown, Scope::Module).unwrap_err();
            assert_eq!(
                (refusal.stage, refusal.reason.as_str()),
                (Stage::Configuration, "vmVersion is not supported")
            );
            assert!(!admits_tail_calls(unknown));
        }
        // A module that is not a service: no called.
        let refusal = admit(&wasm, &options).unwrap_err();
        assert_eq!(
            (refusal.stage, refusal.reason.as_str()),
            (
                Stage::Service,
                "native WASM must export called, a function (i64, i64, i64, i32, i32) -> ()"
            )
        );
        // Measured without the pair limits.
        assert_eq!(
            branch_local_pairs(&wasm, &options, 0)
                .unwrap()
                .branch_local_pairs,
            [0]
        );
    }
}

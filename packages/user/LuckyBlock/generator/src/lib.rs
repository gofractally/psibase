//! THE PROGRAM OF A LUCKYBLOCK ROUND, made from the round's seed.
//!
//! A round's work is one function of 64 bits, `F(input) -> (low, high)`,
//! different in every round. Its definition is a [`Plan`]: 33 to 63
//! helpers, each a shuffled sequence of fourteen steps with constants of
//! its own, and five constants for the page loops. Everything in a plan
//! is drawn from the seed and nothing else.
//!
//! What `F` does with a plan (the reference, [`reference::Reference`],
//! says it line by line; [`generate`] emits the same thing as wasm):
//!
//! 1. Fill a page of 65,536 bytes from the input.
//! 2. Twice: 48 rounds of every helper in the plan's order, each helper
//!    reading and writing the page; after one round, chosen by the state,
//!    the SHA-256 of the whole page is written into the page and mixed
//!    into the state; then a sweep that rewrites every word of the page.
//! 3. Fold the final value of every word into the two words of the answer.
//!
//! Every loop has a fixed count: the time of `F` does not depend on its
//! input. A divisor is never zero, an address never leaves the page, and
//! the only floating point is the square root of a whole number below
//! 65,536, which IEEE 754 fixes to the last bit.
//!
//! THE PROGRAM is a wasm module a chain can install as ordinary code and
//! `call` (doc/consensus/host-api.md):
//!
//! - it imports `env.setRetval` and nothing else: no database, no clock,
//!   no call, no hash from the node. SHA-256 is wasm inside the module;
//! - `psibase_alloc(size)` answers the one place arguments go, or traps
//!   when they are more than [`MAX_INPUTS`] inputs;
//! - `called(sender, service, method, args, len)` takes 1 to
//!   [`MAX_INPUTS`] inputs of 8 bytes and returns 16 bytes for each,
//!   `low` then `high`, little-endian, in the order given. It looks at
//!   neither the sender nor the method: it is a function, and whoever
//!   asks is told the same;
//! - nothing is kept between two calls: a run fills the page before it
//!   reads it, and the one variable (`high` of the last run) is written
//!   before it is read;
//! - `run(input) -> low` and `output_hi() -> high` are the same function
//!   for a caller that is not a chain (the page's miner).
//!
//! THE SEED IS A HASH'S OUTPUT (the mining service's, of the round). It
//! is taken as the generator's state as it is, with no hash here.

mod emit;
pub mod reference;
mod sha;

pub const SEED_SIZE: usize = 32;

const MIN_HELPERS: u32 = 33;
const MAX_HELPERS: u32 = 63;
const PASSES: u32 = 2;
const ROUNDS_PER_PASS: u32 = 48;
const PAGE_BYTES: u32 = 65_536;
const WORDS: u32 = PAGE_BYTES / 8;
const WORD_MASK: u32 = PAGE_BYTES - 8;
const DIGEST_MASK: u32 = PAGE_BYTES - 32;

/// The inputs one call may carry.
pub const MAX_INPUTS: usize = 64;
pub const INPUT_BYTES: usize = 8;
pub const OUTPUT_BYTES: usize = 16;

/// No program is larger. Checked on every program made, and the test
/// `every_size_of_plan_is_within_the_limit` makes one of each size.
pub const MAX_PROGRAM_BYTES: usize = 33 * 1024;

/// xoshiro256**, started from the seed's four words.
struct Recipe([u64; 4]);

impl Recipe {
    fn new(seed: &[u8; SEED_SIZE]) -> Self {
        let mut state = [0u64; 4];
        for (word, bytes) in state.iter_mut().zip(seed.chunks_exact(8)) {
            *word = u64::from_le_bytes(bytes.try_into().unwrap());
        }
        if state == [0; 4] {
            state[0] = 1;
        }
        Self(state)
    }

    fn next(&mut self) -> u64 {
        let [a, b, c, d] = self.0;
        let result = b.wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let d = d ^ b;
        self.0 = [a ^ d, b ^ c ^ a, c ^ a ^ (b << 17), d.rotate_left(45)];
        result
    }

    fn shuffle<T>(&mut self, values: &mut [T]) {
        for i in (1..values.len()).rev() {
            let j = (self.next() % (i + 1) as u64) as usize;
            values.swap(i, j);
        }
    }

    /// A constant whose two top bits differ: such a number takes ten
    /// bytes as a wasm immediate, whatever it is, so a program's size
    /// depends on its count of helpers and on nothing else.
    fn wide(&mut self) -> i64 {
        let bits = self.next();
        let high = (bits >> 63) ^ 1;
        ((bits & !(1 << 62)) | (high << 62)) as i64
    }
}

/// What a helper does to its value `x`, once each, in a shuffled order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Add,
    Multiply,
    Rotate,
    Shift,
    Bits,
    SignedDivide,
    UnsignedRemainder,
    Narrow,
    Choose,
    Branch,
    Read,
    Update,
    Float32,
    Float64,
}

const STEPS: [Step; 14] = [
    Step::Add,
    Step::Multiply,
    Step::Rotate,
    Step::Shift,
    Step::Bits,
    Step::SignedDivide,
    Step::UnsignedRemainder,
    Step::Narrow,
    Step::Choose,
    Step::Branch,
    Step::Read,
    Step::Update,
    Step::Float32,
    Step::Float64,
];

/// One step of a helper: `x ^= mask`, then `step` with `salt`.
#[derive(Clone, Copy, Debug)]
pub struct Turn {
    pub mask: i64,
    pub step: Step,
    pub salt: i64,
}

impl Turn {
    /// The step's shift or rotation: odd, 1 to 63.
    pub fn shift(&self) -> u32 {
        1 + (self.salt & 62) as u32
    }
}

/// A round's function, as data. [`generate`] and
/// [`reference::Reference`] both work from it.
#[derive(Clone, Debug)]
pub struct Plan {
    pub helpers: Vec<[Turn; 14]>,
    /// The order the helpers run in, each once a round.
    pub order: Vec<u32>,
    /// `high = input ^ start`.
    pub start: i64,
    /// The fill: `next = rotl(next * fill.0 + fill.1, 27)`, `fill.0` odd.
    pub fill: (i64, i64),
    /// The sweep's multiplier, odd.
    pub sweep: i64,
    /// The fold's multiplier, odd.
    pub fold: i64,
}

impl Plan {
    pub fn new(seed: &[u8; SEED_SIZE]) -> Self {
        let mut recipe = Recipe::new(seed);
        let count = MIN_HELPERS + (recipe.next() % u64::from(MAX_HELPERS - MIN_HELPERS + 1)) as u32;
        let helpers = (0..count)
            .map(|_| {
                let mut steps = STEPS;
                recipe.shuffle(&mut steps);
                steps.map(|step| Turn {
                    mask: recipe.wide(),
                    step,
                    salt: recipe.wide(),
                })
            })
            .collect();
        let mut order: Vec<_> = (0..count).collect();
        recipe.shuffle(&mut order);
        Plan {
            helpers,
            order,
            start: recipe.wide(),
            fill: (recipe.wide() | 1, recipe.wide()),
            sweep: recipe.wide() | 1,
            fold: recipe.wide() | 1,
        }
    }
}

/// The round's program: a wasm module (see the head of this file).
pub fn generate(seed: &[u8; SEED_SIZE]) -> Vec<u8> {
    let program = emit::module(&Plan::new(seed));
    assert!(program.len() <= MAX_PROGRAM_BYTES);
    program
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A seed whose plan has `helpers` helpers: the count is the first
    /// number drawn, which for a seed of one word is a function of it.
    fn seed_with(helpers: u32) -> [u8; SEED_SIZE] {
        (0u64..)
            .map(|n| {
                let mut seed = [0; SEED_SIZE];
                seed[8..16].copy_from_slice(&n.to_le_bytes());
                seed
            })
            .find(|seed| Plan::new(seed).helpers.len() as u32 == helpers)
            .unwrap()
    }

    #[test]
    fn a_plan_is_its_seed_and_nothing_else() {
        let seed = [7; SEED_SIZE];
        assert_eq!(generate(&seed), generate(&seed));
        let mut other = seed;
        other[31] ^= 1;
        assert_ne!(generate(&seed), generate(&other));
        // The seed of all zeros is a state the generator cannot start
        // from: it is taken as the state with a one in it.
        let mut one = [0; SEED_SIZE];
        one[0] = 1;
        assert_eq!(generate(&[0; SEED_SIZE]), generate(&one));
    }

    #[test]
    fn every_helper_has_each_step_once() {
        let plan = Plan::new(&[9; SEED_SIZE]);
        assert!((MIN_HELPERS..=MAX_HELPERS).contains(&(plan.helpers.len() as u32)));
        for helper in &plan.helpers {
            for step in STEPS {
                assert_eq!(helper.iter().filter(|turn| turn.step == step).count(), 1);
            }
        }
        let mut order = plan.order.clone();
        order.sort();
        assert_eq!(order, (0..plan.helpers.len() as u32).collect::<Vec<_>>());
        for odd in [plan.fill.0, plan.sweep, plan.fold] {
            assert_eq!(odd & 1, 1);
        }
    }

    #[test]
    fn every_size_of_plan_is_within_the_limit() {
        // A program's size is its count of helpers and nothing else
        // (`Recipe::wide`): 19,078 bytes with 33, 459 more for each.
        let mut largest = 0;
        for helpers in MIN_HELPERS..=MAX_HELPERS {
            let program = generate(&seed_with(helpers));
            assert_eq!(
                program.len(),
                19_078 + 459 * (helpers - MIN_HELPERS) as usize
            );
            largest = largest.max(program.len());
        }
        // The limit is not slack to grow into: a program of the largest
        // plan is within 2 KiB of it.
        assert!(largest <= MAX_PROGRAM_BYTES && largest + 2048 > MAX_PROGRAM_BYTES);
    }

    #[test]
    fn a_program_is_valid_wasm_of_the_first_version() {
        use wasmparser::{Validator, WasmFeatures};
        for helpers in [MIN_HELPERS, 48, MAX_HELPERS] {
            let program = generate(&seed_with(helpers));
            // Nothing past the first version of wasm but mutable
            // globals: no bulk memory, no sign-extension operators, no
            // multiple values, no reference types.
            Validator::new_with_features(WasmFeatures::MUTABLE_GLOBAL | WasmFeatures::FLOATS)
                .validate_all(&program)
                .unwrap();
        }
    }

    #[test]
    fn a_program_imports_set_retval_and_exports_the_entry() {
        use wasmparser::{ExternalKind, Parser, Payload, TypeRef};
        let program = generate(&[3; SEED_SIZE]);
        let mut imports = Vec::new();
        let mut exports = Vec::new();
        let mut memories = Vec::new();
        for payload in Parser::new(0).parse_all(&program) {
            match payload.unwrap() {
                Payload::ImportSection(section) => {
                    for import in section {
                        let import = import.unwrap();
                        assert!(matches!(import.ty, TypeRef::Func(_)));
                        imports.push(format!("{}.{}", import.module, import.name));
                    }
                }
                Payload::ExportSection(section) => {
                    for export in section {
                        let export = export.unwrap();
                        exports.push((export.name.to_string(), export.kind));
                    }
                }
                Payload::MemorySection(section) => {
                    for memory in section {
                        let memory = memory.unwrap();
                        memories.push((memory.initial, memory.maximum));
                    }
                }
                Payload::StartSection { .. } => panic!("a program has no start function"),
                _ => {}
            }
        }
        assert_eq!(imports, ["env.setRetval"]);
        assert_eq!(
            exports,
            [
                ("memory".to_string(), ExternalKind::Memory),
                ("called".to_string(), ExternalKind::Func),
                ("psibase_alloc".to_string(), ExternalKind::Func),
                ("run".to_string(), ExternalKind::Func),
                ("output_hi".to_string(), ExternalKind::Func),
            ]
        );
        // Two pages, and it can never grow.
        assert_eq!(memories, [(2, Some(2))]);
    }
}

//! Deterministic generation and metering for the experiment's v3 workload.

mod batch;
use sha2::{Digest, Sha256};
use wasm_encoder::{
    BlockType, CodeSection, ConstExpr, EntityType, ExportKind, ExportSection, Function,
    FunctionSection, GlobalSection, GlobalType, ImportSection, Instruction, MemArg, MemorySection,
    MemoryType, Module, TypeSection, ValType,
};

pub const SEED_SIZE: usize = 32;
pub const MIN_CODE_SIZE: usize = 16 * 1024;
pub const MAX_CODE_SIZE: usize = 32 * 1024;
pub const MAX_MODULE_SIZE: usize = 34 * 1024;
pub const MAX_GAS: i32 = 2_000_000;

const MIN_HELPERS: u32 = 33;
const MAX_HELPERS: u32 = 63;
// Each pass interleaves generated code with a complete, data-dependent
// traversal. A fresh fill on every invocation also repairs any interrupted run.
const PASSES: i32 = 2;
const ROUNDS_PER_PASS: i32 = 48;
const PAGE_BYTES: i32 = 65_536;
const WORDS: i32 = PAGE_BYTES / 8;
const WORD_MASK: i32 = PAGE_BYTES - 8;
// The workload's only import is env.sha256. The service ABI adds three.
const SHA256: u32 = 0;
const GET_CURRENT_ACTION: u32 = 1;
const GET_RESULT: u32 = 2;
const SET_RETVAL: u32 = 3;
const GAS_USED: u32 = 0;
const COMPLETED: u32 = 1;
const OUTPUT_HI: u32 = 2;
const GAS_BUDGET: u32 = 3;
const OUT_OF_GAS: u32 = 4;

/// v3 preserves the v2 helper stream for matched seed and size comparisons.
struct Recipe([u64; 4]);

impl Recipe {
    fn new(seed: &[u8; SEED_SIZE]) -> Self {
        let digest = Sha256::new()
            .chain_update(b"psibase-wasm-pow/generator/v2\0")
            .chain_update(seed)
            .finalize();
        let mut state = std::array::from_fn(|i| {
            u64::from_le_bytes(digest[8 * i..8 * (i + 1)].try_into().unwrap())
        });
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

    // Complement the second bit when needed so the two top bits differ.
    // This keeps wide immediates exactly ten bytes in signed LEB128.
    fn wide(&mut self) -> i64 {
        let bits = self.next();
        let high = (bits >> 63) ^ 1;
        ((bits & !(1 << 62)) | (high << 62)) as i64
    }
}

/// The emitted module imports only env.sha256 and exports one fixed page.
/// All loops use fixed countdowns independent of the input and page contents.
pub fn generate(seed: &[u8; SEED_SIZE]) -> Vec<u8> {
    build(seed, None, false)
}

/// Emit a Psibase service running the same metered workload as `generate`.
/// Only `verifier` may call `method` with the baked-in seed and one LE u64
/// work input. The raw result contains lo, hi, gas used and gas limit.
pub fn generate_service(seed: &[u8; SEED_SIZE], verifier: u64, method: u64) -> Vec<u8> {
    build(seed, Some((verifier, method)), false)
}

/// The computation for verify-wasm. Its second page holds the entire batch.
pub fn generate_batch(seed: &[u8; SEED_SIZE]) -> Vec<u8> {
    build(seed, Some((0, 0)), true)
}

fn build(seed: &[u8; SEED_SIZE], service: Option<(u64, u64)>, is_batch: bool) -> Vec<u8> {
    use ValType::{I32, I64};

    let mut recipe = Recipe::new(seed);
    let helpers = MIN_HELPERS + (recipe.next() % u64::from(MAX_HELPERS - MIN_HELPERS + 1)) as u32;
    let mut types = TypeSection::new();
    types.ty().function([I64], [I64]);
    types.ty().function([I64, I32], [I64]);
    types.ty().function([], [I32]);

    types.ty().function([], [I64]);
    types.ty().function([I32, I32, I32], []);
    let mut imports = ImportSection::new();
    imports.import("env", "sha256", EntityType::Function(4));
    if service.is_some() {
        types.ty().function([I32, I32, I32], [I32]);
        types.ty().function([I32, I32], []);
        types.ty().function([I64], []);
        types.ty().function([I64, I64], []);
        imports.import("env", "getCurrentAction", EntityType::Function(2));
        imports.import("env", "getResult", EntityType::Function(5));
        imports.import("env", "setRetval", EntityType::Function(6));
    }
    let mut functions = FunctionSection::new();
    let mut code = CodeSection::new();
    let helper_costs: Vec<_> = (0..helpers)
        .map(|_| {
            let (helper, gas) = make_helper(&mut recipe);
            functions.function(0);
            code.function(&helper);
            gas
        })
        .collect();
    let mut order: Vec<_> = (0..helpers).collect();
    recipe.shuffle(&mut order);

    let (run, limit) = make_run(&helper_costs, &order, &mut recipe, imports.len());
    assert!(limit <= MAX_GAS);
    functions.function(1);
    code.function(&run);

    let mut exports = ExportSection::new();
    let run_index = imports.len() + helpers;
    exports.export("memory", ExportKind::Memory, 0);
    use Instruction::*;
    if let Some((verifier, method)) = service {
        let mut start = Function::new([]);
        start.instruction(&End);
        functions.function(7);
        code.function(&start);
        exports.export("start", ExportKind::Func, run_index + 1);
        functions.function(8);
        if is_batch {
            code.function(&batch::called(seed, run_index, limit));
        } else {
            code.function(&make_called(seed, verifier, method, run_index, limit));
        }
        exports.export("called", ExportKind::Func, run_index + 2);
    } else {
        exports.export("run", ExportKind::Func, run_index);
        for (i, (name, read)) in [
            ("gas_used", GlobalGet(GAS_USED)),
            ("completed", GlobalGet(COMPLETED)),
            ("gas_limit", I32Const(limit)),
        ]
        .into_iter()
        .enumerate()
        {
            let mut function = Function::new([]);
            emit(&mut function, [read, End]);
            functions.function(2);
            code.function(&function);
            exports.export(name, ExportKind::Func, run_index + i as u32 + 1);
        }
        functions.function(3);
        let mut output_hi = Function::new([]);
        emit(&mut output_hi, [GlobalGet(OUTPUT_HI), End]);
        code.function(&output_hi);
        exports.export("output_hi", ExportKind::Func, run_index + 4);
        // The code section's function count takes one byte.
        debug_assert!(code.len() < 128);
        assert!((MIN_CODE_SIZE..=MAX_CODE_SIZE).contains(&(code.byte_len() + 1)));
    }

    let mut memory = MemorySection::new();
    let pages = if is_batch { 2 } else { 1 };
    memory.memory(MemoryType {
        minimum: pages,
        maximum: Some(pages),
        memory64: false,
        shared: false,
        page_size_log2: None,
    });
    let mut globals = GlobalSection::new();
    for _ in [GAS_USED, COMPLETED] {
        globals.global(
            GlobalType {
                val_type: I32,
                mutable: true,
                shared: false,
            },
            &ConstExpr::i32_const(0),
        );
    }
    globals.global(
        GlobalType {
            val_type: I64,
            mutable: true,
            shared: false,
        },
        &ConstExpr::i64_const(0),
    );
    for _ in [GAS_BUDGET, OUT_OF_GAS] {
        globals.global(
            GlobalType {
                val_type: I32,
                mutable: true,
                shared: false,
            },
            &ConstExpr::i32_const(0),
        );
    }

    let mut module = Module::new();
    module
        .section(&types)
        .section(&imports)
        .section(&functions)
        .section(&memory)
        .section(&globals)
        .section(&exports)
        .section(&code);
    let bytes = module.finish();
    debug_assert!(bytes.len() <= MAX_MODULE_SIZE);
    bytes
}

fn emit<const N: usize>(function: &mut Function, instructions: [Instruction<'_>; N]) -> i32 {
    for instruction in instructions {
        function.instruction(&instruction);
    }
    N as i32
}

// Locals in run. The two helper parameters have their own local numbers.
const LOW: u32 = 0;
const FUEL: u32 = 1;
const REMAINING: u32 = 2;
const CHARGE: u32 = 3;
const HIGH: u32 = 4;
const NEXT: u32 = 5;
const PASSES_LEFT: u32 = 6;
const PTR: u32 = 7;
const STRIDE: u32 = 8;
const CHECKPOINT: u32 = 9;

const fn address(align: u32) -> MemArg {
    MemArg {
        offset: 0,
        align,
        memory_index: 0,
    }
}

fn make_called(
    seed: &[u8; SEED_SIZE],
    verifier: u64,
    method: u64,
    run: u32,
    limit: i32,
) -> Function {
    use Instruction::*;
    const RECEIVER: u32 = 0;
    const SENDER: u32 = 1;
    const ACTION_LEN: i32 = 73;
    let trap_if = [If(BlockType::Empty), Unreachable, End];
    let mut f = Function::new([]);
    emit(&mut f, [LocalGet(SENDER), I64Const(verifier as i64), I64Ne]);
    emit(&mut f, trap_if.clone());
    emit(
        &mut f,
        [Call(GET_CURRENT_ACTION), I32Const(ACTION_LEN), I32Ne],
    );
    emit(&mut f, trap_if.clone());
    emit(
        &mut f,
        [
            I32Const(0),
            I32Const(ACTION_LEN),
            I32Const(0),
            Call(GET_RESULT),
            I32Const(ACTION_LEN),
            I32Ne,
        ],
    );
    emit(&mut f, trap_if.clone());

    // Packed Action starts with the fixed length. The sender, service and
    // method are only four-byte aligned. rawData follows its offset at 28.
    for offset in [0, 28] {
        emit(
            &mut f,
            [I32Const(offset), I32Load(address(2)), I32Const(28), I32Ne],
        );
        emit(&mut f, trap_if.clone());
    }
    for (offset, expected) in [
        (4, LocalGet(SENDER)),
        (12, LocalGet(RECEIVER)),
        (20, I64Const(method as i64)),
    ] {
        emit(
            &mut f,
            [I32Const(offset), I64Load(address(2)), expected, I64Ne],
        );
        emit(&mut f, trap_if.clone());
    }
    // The evaluate action has a one-byte fixed-size prefix, then the
    // 32-byte seed and 8-byte input without padding.
    emit(
        &mut f,
        [I32Const(32), I32Load8U(address(0)), I32Const(40), I32Ne],
    );
    emit(&mut f, trap_if.clone());
    for (i, word) in seed.chunks_exact(8).enumerate() {
        let value = i64::from_le_bytes(word.try_into().unwrap());
        emit(
            &mut f,
            [
                I32Const(33 + i as i32 * 8),
                I64Load(address(0)),
                I64Const(value),
                I64Ne,
            ],
        );
        emit(&mut f, trap_if.clone());
    }

    // Load the input before the normal fill overwrites the action. Keep
    // the low lane on the stack until the metered workload has completed.
    emit(
        &mut f,
        [
            I32Const(0),
            I32Const(65),
            I64Load(address(0)),
            I32Const(limit),
            Call(run),
            GlobalGet(COMPLETED),
            I32Eqz,
        ],
    );
    emit(&mut f, trap_if);
    emit(
        &mut f,
        [
            I64Store(address(3)),
            I32Const(8),
            GlobalGet(OUTPUT_HI),
            I64Store(address(3)),
            I32Const(16),
            GlobalGet(GAS_USED),
            I32Store(address(2)),
            I32Const(20),
            I32Const(limit),
            I32Store(address(2)),
            I32Const(0),
            I32Const(24),
            Call(SET_RETVAL),
            End,
        ],
    );
    f
}

fn precharge(function: &mut Function, cost: i32) {
    use Instruction::*;
    emit(
        function,
        [
            GlobalGet(GAS_USED),
            I32Const(cost),
            I32Add,
            LocalTee(CHARGE),
            LocalGet(FUEL),
            I32GtU,
            If(BlockType::Empty),
            I64Const(0),
            Return,
            End,
            LocalGet(CHARGE),
            GlobalSet(GAS_USED),
        ],
    );
}

// No branches or calls are allowed inside the fixed-cost prefix or body.
// Charge the full phase before the first memory access. REMAINING is
// independent of both addresses and input, so it always counts down to zero.
fn page_loop<const P: usize, const B: usize>(
    function: &mut Function,
    prefix: [Instruction<'_>; P],
    body: [Instruction<'_>; B],
) -> i32 {
    use Instruction::*;
    let setup = [I32Const(WORDS), LocalSet(REMAINING)];
    let tail = [
        LocalGet(REMAINING),
        I32Const(1),
        I32Sub,
        LocalTee(REMAINING),
        BrIf(0),
    ];
    let cost = (P + setup.len()) as i32 + WORDS * (B + tail.len()) as i32;
    precharge(function, cost);
    emit(function, prefix);
    emit(function, setup);
    function.instruction(&Loop(BlockType::Empty));
    emit(function, body);
    emit(function, tail);
    function.instruction(&End);
    cost
}

// The host hashes the original page before overwriting the selected
// 32-byte slot. Consume all four digest words immediately, in addition to
// retaining the write in the page for subsequent lookups and the fold.
fn checkpoint(function: &mut Function) -> i32 {
    use Instruction::*;
    let word = |offset| {
        I64Load(MemArg {
            offset,
            ..address(3)
        })
    };
    let body = [
        I32Const(0),
        I32Const(PAGE_BYTES),
        LocalGet(LOW),
        I32WrapI64,
        I32Const(PAGE_BYTES - 32),
        I32And,
        LocalTee(PTR),
        Call(SHA256),
        LocalGet(LOW),
        LocalGet(PTR),
        word(0),
        I64Xor,
        LocalGet(PTR),
        word(8),
        I64Add,
        LocalSet(LOW),
        LocalGet(HIGH),
        LocalGet(PTR),
        word(16),
        I64Xor,
        LocalGet(PTR),
        word(24),
        I64Add,
        LocalSet(HIGH),
    ];
    // One unit per hashed byte, plus one per emitted operation. The fixed
    // round selector is part of the outer loop control, like its countdown.
    let cost = PAGE_BYTES + body.len() as i32;
    emit(
        function,
        [
            LocalGet(REMAINING),
            LocalGet(CHECKPOINT),
            I32Eq,
            If(BlockType::Empty),
        ],
    );
    precharge(function, cost);
    emit(function, body);
    function.instruction(&End);
    cost
}

fn make_run(
    costs: &[GasCharge],
    order: &[u32],
    recipe: &mut Recipe,
    first_helper: u32,
) -> (Function, i32) {
    use Instruction::*;
    let mut function = Function::new([(2, ValType::I32), (2, ValType::I64), (4, ValType::I32)]);
    emit(
        &mut function,
        [
            I32Const(0),
            GlobalSet(GAS_USED),
            I32Const(0),
            GlobalSet(COMPLETED),
            I32Const(0),
            GlobalSet(OUT_OF_GAS),
            LocalGet(FUEL),
            GlobalSet(GAS_BUDGET),
            I64Const(0),
            GlobalSet(OUTPUT_HI),
            LocalGet(LOW),
            I64Const(recipe.wide()),
            I64Xor,
            LocalSet(HIGH),
        ],
    );

    // Expand the trial input and per-module constants into a stream of
    // 8192 words. Each word depends on the preceding word. No loads from
    // the previous nonce's page or external data segments are needed.
    let fill = page_loop(
        &mut function,
        [I32Const(0), LocalSet(PTR), LocalGet(HIGH), LocalSet(NEXT)],
        [
            LocalGet(PTR),
            LocalGet(NEXT),
            I64Const(recipe.wide() | 1),
            I64Mul,
            I64Const(recipe.wide()),
            I64Add,
            I64Const(27),
            I64Rotl,
            LocalTee(NEXT),
            I64Store(address(3)),
            LocalGet(PTR),
            I32Const(8),
            I32Add,
            LocalSet(PTR),
        ],
    );

    emit(
        &mut function,
        [
            I32Const(PASSES),
            LocalSet(PASSES_LEFT),
            Loop(BlockType::Empty),
            // Choose exactly one round per pass. The first selector depends
            // on the seeded nonce, the second on the first pass's result.
            LocalGet(HIGH),
            I32WrapI64,
            I32Const(ROUNDS_PER_PASS),
            I32RemU,
            I32Const(1),
            I32Add,
            LocalSet(CHECKPOINT),
            I32Const(ROUNDS_PER_PASS),
            LocalSet(REMAINING),
            Loop(BlockType::Empty),
        ],
    );
    for &helper in order {
        precharge(&mut function, costs[helper as usize].base);
        emit(
            &mut function,
            [
                // (low, high) <- (high, low xor helper(high)).
                LocalGet(LOW),
                LocalGet(HIGH),
                Call(first_helper + helper),
                I64Xor,
                LocalSet(NEXT),
                GlobalGet(OUT_OF_GAS),
                If(BlockType::Empty),
                I64Const(0),
                Return,
                End,
                LocalGet(HIGH),
                LocalSet(LOW),
                LocalGet(NEXT),
                LocalSet(HIGH),
            ],
        );
    }
    let checkpoint_cost = checkpoint(&mut function);
    emit(
        &mut function,
        [
            LocalGet(REMAINING),
            I32Const(1),
            I32Sub,
            LocalTee(REMAINING),
            BrIf(0),
            End,
        ],
    );

    // Each sweep uses a state-dependent start and an odd stride in words.
    // Thus every position in a power-of-two page is updated exactly once,
    // including on nonces whose indirect reads happen to collide. A second
    // address depends on the current word and the preceding mixed result.
    let sweep = page_loop(
        &mut function,
        [
            LocalGet(HIGH),
            I32WrapI64,
            I32Const(WORD_MASK),
            I32And,
            LocalSet(PTR),
            LocalGet(LOW),
            I32WrapI64,
            I32Const(WORD_MASK),
            I32And,
            I32Const(8),
            I32Or,
            LocalSet(STRIDE),
        ],
        [
            LocalGet(PTR),
            LocalGet(PTR),
            I64Load(address(3)),
            LocalTee(NEXT),
            LocalGet(LOW),
            I64Add,
            I64Const(recipe.wide() | 1),
            I64Mul,
            I64Const(29),
            I64Rotl,
            LocalGet(NEXT),
            LocalGet(HIGH),
            I64Xor,
            I32WrapI64,
            I32Const(WORD_MASK),
            I32And,
            I64Load(address(3)),
            I64Xor,
            LocalGet(HIGH),
            I64Add,
            LocalTee(NEXT),
            I64Store(address(3)),
            LocalGet(HIGH),
            LocalSet(LOW),
            LocalGet(NEXT),
            LocalSet(HIGH),
            LocalGet(PTR),
            LocalGet(STRIDE),
            I32Add,
            I32Const(WORD_MASK),
            I32And,
            LocalSet(PTR),
        ],
    );
    emit(
        &mut function,
        [
            LocalGet(PASSES_LEFT),
            I32Const(1),
            I32Sub,
            LocalTee(PASSES_LEFT),
            BrIf(0),
            End,
        ],
    );

    // Consume the *final* value of every word, even if no later helper
    // happened to load it. Each update is one-to-one on the two lanes for
    // a fixed word (odd multiplier, rotate, add, swap).
    let fold = page_loop(
        &mut function,
        [I32Const(0), LocalSet(PTR)],
        [
            LocalGet(LOW),
            LocalGet(PTR),
            I64Load(address(3)),
            I64Xor,
            I64Const(recipe.wide() | 1),
            I64Mul,
            I64Const(31),
            I64Rotl,
            LocalGet(HIGH),
            I64Add,
            LocalSet(NEXT),
            LocalGet(HIGH),
            LocalSet(LOW),
            LocalGet(NEXT),
            LocalSet(HIGH),
            LocalGet(PTR),
            I32Const(8),
            I32Add,
            LocalSet(PTR),
        ],
    );
    emit(
        &mut function,
        [
            I32Const(1),
            GlobalSet(COMPLETED),
            LocalGet(HIGH),
            GlobalSet(OUTPUT_HI),
            LocalGet(LOW),
            End,
        ],
    );
    let round = costs.iter().map(|gas| gas.base + gas.extra).sum::<i32>();
    let limit = fill + PASSES * (ROUNDS_PER_PASS * round + checkpoint_cost + sweep) + fold;
    (function, limit)
}

#[derive(Clone, Copy)]
enum Step {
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

struct GasCharge {
    // Dispatch, shared work, and the cheaper branch arm.
    base: i32,
    // Additional work if the more expensive arm is selected.
    extra: i32,
}

fn make_helper(recipe: &mut Recipe) -> (Function, GasCharge) {
    use Instruction::*;
    // Local 0 is the work value. The injected arm check uses local 1.
    let mut function = Function::new([(1, ValType::I32), (1, ValType::I64)]);
    let mut steps = STEPS;
    recipe.shuffle(&mut steps);
    let mut gas = GasCharge {
        base: 1 + emit(&mut function, [LocalGet(0)]),
        extra: 0,
    };
    for step in steps {
        gas.base += emit(
            &mut function,
            [I64Const(recipe.wide()), I64Xor, LocalTee(0)],
        );
        let charge = emit_step(&mut function, step, recipe);
        gas.base += charge.base;
        gas.extra += charge.extra;
    }
    emit(&mut function, [End]);
    (function, gas)
}

fn emit_step(function: &mut Function, step: Step, recipe: &mut Recipe) -> GasCharge {
    use Instruction::*;
    let salt = recipe.wide();
    let shift = 1 + i64::from((salt & 62) as u8);
    // The stack holds one copy of x, with another in local 0. Every step
    // replaces the stack copy with one i64. Extra operands are consumed here.
    let base = match step {
        Step::Add => emit(function, [I64Const(salt), I64Add]),
        Step::Multiply => emit(function, [I64Const(salt | 1), I64Mul]),
        Step::Rotate => emit(function, [I64Const(shift), I64Rotl]),
        Step::Shift => emit(
            function,
            [
                LocalGet(0),
                I64Const(shift),
                if salt < 0 { I64ShrS } else { I64ShrU },
                I64Xor,
            ],
        ),
        Step::Bits => emit(
            function,
            [
                LocalGet(0),
                match salt.rem_euclid(3) {
                    0 => I64Clz,
                    1 => I64Ctz,
                    _ => I64Popcnt,
                },
                I64Const(salt | 1),
                I64Mul,
                I64Xor,
            ],
        ),
        Step::SignedDivide | Step::UnsignedRemainder => emit(
            function,
            [
                LocalGet(0),
                LocalGet(0),
                I64Const(32),
                I64Rotr,
                I64Const(0xffff),
                I64And,
                I64Const(3),
                I64Or, // The divisor is positive: no zero or signed overflow.
                if matches!(step, Step::SignedDivide) {
                    I64DivS
                } else {
                    I64RemU
                },
                I64Xor,
            ],
        ),
        Step::Narrow => emit(
            function,
            [
                LocalGet(0),
                I32WrapI64,
                I32Const(shift as i32),
                I32Rotr,
                if salt < 0 {
                    I64ExtendI32S
                } else {
                    I64ExtendI32U
                },
                I64Xor,
            ],
        ),
        Step::Choose => emit(
            function,
            [
                I64Const(salt),
                LocalGet(0),
                I64Const(shift),
                I64Rotr,
                LocalGet(0),
                I32WrapI64,
                I32Const(1),
                I32And,
                Select,
                I64Add,
            ],
        ),
        Step::Branch => return emit_branch(function, salt, shift),
        Step::Read => emit(
            function,
            [
                LocalGet(0),
                I32WrapI64,
                I32Const(WORD_MASK),
                I32And,
                match salt.rem_euclid(3) {
                    0 => I64Load(address(3)),
                    1 => I64Load32S(address(2)),
                    _ => I64Load16U(address(1)),
                },
                I64Add,
            ],
        ),
        // Preserve writes across helpers and rounds. The old value affects
        // both the new word and the current helper's return value.
        Step::Update => emit(
            function,
            [
                LocalGet(0),
                I32WrapI64,
                I32Const(WORD_MASK),
                I32And,
                LocalTee(1),
                LocalGet(1),
                I64Load(address(3)),
                LocalGet(0),
                I64Add,
                I64Const(shift),
                I64Rotl,
                LocalTee(2),
                I64Store(address(3)),
                LocalGet(2),
                I64Xor,
            ],
        ),
        Step::Float32 | Step::Float64 => {
            // Finite, nonnegative normal numbers or +0 throughout. The input
            // is a u16, so neither conversion nor sqrt can produce a NaN.
            let f32 = matches!(step, Step::Float32);
            emit(
                function,
                [
                    LocalGet(0),
                    I32WrapI64,
                    I32Const(0xffff),
                    I32And,
                    if f32 { F32ConvertI32U } else { F64ConvertI32U },
                    if f32 { F32Sqrt } else { F64Sqrt },
                ],
            ) + if f32 {
                emit(function, [I32ReinterpretF32, I64ExtendI32U, I64Xor])
            } else {
                emit(function, [I64ReinterpretF64, I64Xor])
            }
        }
    };
    GasCharge { base, extra: 0 }
}

fn emit_branch(function: &mut Function, salt: i64, shift: i64) -> GasCharge {
    use Instruction::*;
    let cheap = [LocalGet(0), I64Const(salt), I64Add];
    let expensive = [
        LocalGet(0),
        I64Const(salt | 1),
        I64Mul,
        I64Const(shift),
        I64Rotr,
        I64Const(salt),
        I64Add,
    ];
    let extra = (expensive.len() - cheap.len()) as i32;
    let base = emit(
        function,
        [
            LocalGet(0),
            I32WrapI64,
            I32Const(1),
            I32And,
            If(BlockType::Result(ValType::I64)),
        ],
    ) + emit(function, cheap);
    emit(
        function,
        [
            Else,
            GlobalGet(GAS_USED),
            I32Const(extra),
            I32Add,
            LocalTee(1),
            GlobalGet(GAS_BUDGET),
            I32GtU,
            If(BlockType::Empty),
            I32Const(1),
            GlobalSet(OUT_OF_GAS),
            I64Const(0),
            Return,
            End,
            LocalGet(1),
            GlobalSet(GAS_USED),
        ],
    );
    emit(function, expensive);
    emit(function, [End, I64Xor]);
    // Count the final XOR. Else, End and the injected guard carry no charge.
    GasCharge {
        base: base + 1,
        extra,
    }
}

// The browser owns one instance per worker. Seed and output regions have
// stable addresses. Copy the output before the next call to generate().
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
mod browser {
    use super::*;
    use std::ptr::{addr_of, addr_of_mut};

    static mut SEED: [u8; SEED_SIZE] = [0; SEED_SIZE];
    static mut MODULE: [u8; MAX_MODULE_SIZE] = [0; MAX_MODULE_SIZE];
    // Separate from the generated program's single page. Browsers without
    // Wasm promise integration can still service env.sha256 synchronously.
    static mut CHECKPOINT_PAGE: [u8; PAGE_BYTES as usize] = [0; PAGE_BYTES as usize];

    #[unsafe(no_mangle)]
    extern "C" fn checkpoint_ptr() -> *mut u8 {
        addr_of_mut!(CHECKPOINT_PAGE).cast()
    }

    #[unsafe(no_mangle)]
    extern "C" fn checkpoint_hash() {
        // Single-threaded worker. Finish reading all input before writing
        // the digest over the first 32 bytes of the same staging buffer.
        unsafe {
            let page = std::slice::from_raw_parts(checkpoint_ptr(), PAGE_BYTES as usize);
            let digest = Sha256::digest(page);
            checkpoint_ptr().copy_from_nonoverlapping(digest.as_ptr(), digest.len());
        }
    }

    #[unsafe(no_mangle)]
    extern "C" fn seed_ptr() -> *mut u8 {
        addr_of_mut!(SEED).cast()
    }

    #[unsafe(no_mangle)]
    extern "C" fn module_ptr() -> *const u8 {
        addr_of!(MODULE).cast()
    }

    #[unsafe(export_name = "generate")]
    extern "C" fn generate_from_memory() -> usize {
        // This ABI is single-threaded and does not retain borrowed memory.
        let seed = unsafe { addr_of!(SEED).read() };
        let bytes = generate(&seed);
        if bytes.len() > MAX_MODULE_SIZE {
            return 0;
        }
        // The newly allocated vector and static output buffer do not overlap.
        unsafe {
            addr_of_mut!(MODULE)
                .cast::<u8>()
                .copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
        }
        bytes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_module_matches_v3_before_service_support() {
        // WasmPow's public test ticket. Adding host imports to the service
        // must not renumber the browser module's helpers.
        let hash = Sha256::digest(generate(&[1; SEED_SIZE]));
        assert_eq!(
            format!("{hash:x}"),
            "d97be4e6d95532ca8672d29fe83644a305c5a720ea2081554cab5e94dc9a03a9"
        );
    }

    #[test]
    fn service_generation_is_bounded_and_binds_the_caller_and_method() {
        let seed = [1; SEED_SIZE];
        let service = generate_service(&seed, 123, 456);
        assert_eq!(service, generate_service(&seed, 123, 456));
        assert_ne!(service, generate_service(&seed, 124, 456));
        assert_ne!(service, generate_service(&seed, 123, 457));
        // Varying the first byte covers all 31 helper counts. Use long
        // immediates to include the full cost of the Psibase ABI wrapper.
        for prefix in 0..=u8::MAX {
            let mut seed = [0; SEED_SIZE];
            seed[0] = prefix;
            let module = generate_service(&seed, i64::MAX as u64, i64::MIN as u64);
            assert!(module.len() <= MAX_MODULE_SIZE);
        }
    }
}

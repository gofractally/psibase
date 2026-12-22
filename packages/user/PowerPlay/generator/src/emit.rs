//! A plan as a wasm module. Each function here has its plain Rust twin in
//! `reference.rs`: a change to one is a change to the other, and the
//! mining service's tests run the two against each other on a chain.

use crate::sha;
use crate::{
    Plan, Step, Turn, DIGEST_MASK, INPUT_BYTES, MAX_INPUTS, PAGE_BYTES, PASSES, ROUNDS_PER_PASS,
    WORDS, WORD_MASK,
};
use wasm_encoder::{
    BlockType, CodeSection, ConstExpr, DataSection, EntityType, ExportKind, ExportSection,
    Function, FunctionSection, GlobalSection, GlobalType, ImportSection, Instruction, MemArg,
    MemorySection, MemoryType, Module, TypeSection, ValType,
};
use Instruction::*;

// The second page: where arguments are put, where the answer is built,
// and SHA-256's table of constants. The first page is the work's own.
const ARGS: u32 = PAGE_BYTES;
const OUT: u32 = ARGS + (MAX_INPUTS * INPUT_BYTES) as u32;

// Types.
const HELPER: u32 = 0; // (i64) -> i64, and `run`
const WORD: u32 = 1; // () -> i64
const HASH: u32 = 2; // (i32)
const RETVAL: u32 = 3; // (i32, i32)
const ALLOC: u32 = 4; // (i32) -> i32
const CALLED: u32 = 5; // (i64, i64, i64, i32, i32)

// Functions: the import, the hash, the helpers, then the rest.
const SET_RETVAL: u32 = 0;
const SHA256: u32 = 1;
const FIRST_HELPER: u32 = 2;

/// The one variable: `high` of the last run.
const HIGH_OUT: u32 = 0;

pub(crate) fn emit<const N: usize>(function: &mut Function, instructions: [Instruction<'_>; N]) {
    for instruction in instructions {
        function.instruction(&instruction);
    }
}

pub(crate) const fn at(offset: u64, align: u32) -> MemArg {
    MemArg {
        offset,
        align,
        memory_index: 0,
    }
}

pub(crate) fn module(plan: &Plan) -> Vec<u8> {
    use ValType::{I32, I64};
    let helpers = plan.helpers.len() as u32;
    let run = FIRST_HELPER + helpers;

    let mut types = TypeSection::new();
    types.function([I64], [I64]);
    types.function([], [I64]);
    types.function([I32], []);
    types.function([I32, I32], []);
    types.function([I32], [I32]);
    types.function([I64, I64, I64, I32, I32], []);

    let mut imports = ImportSection::new();
    imports.import("env", "setRetval", EntityType::Function(RETVAL));

    let mut functions = FunctionSection::new();
    let mut code = CodeSection::new();
    functions.function(HASH);
    code.function(&sha::page_hash());
    for turns in &plan.helpers {
        functions.function(HELPER);
        code.function(&helper(turns));
    }
    functions.function(HELPER);
    code.function(&make_run(plan));
    functions.function(WORD);
    code.function(&output_hi());
    functions.function(ALLOC);
    code.function(&alloc());
    functions.function(CALLED);
    code.function(&called(run));

    let mut memory = MemorySection::new();
    memory.memory(MemoryType {
        minimum: 2,
        maximum: Some(2),
        memory64: false,
        shared: false,
        page_size_log2: None,
    });

    let mut globals = GlobalSection::new();
    globals.global(
        GlobalType {
            val_type: I64,
            mutable: true,
            shared: false,
        },
        &ConstExpr::i64_const(0),
    );

    let mut exports = ExportSection::new();
    exports.export("memory", ExportKind::Memory, 0);
    exports.export("called", ExportKind::Func, run + 3);
    exports.export("psibase_alloc", ExportKind::Func, run + 2);
    exports.export("run", ExportKind::Func, run);
    exports.export("output_hi", ExportKind::Func, run + 1);

    let mut data = DataSection::new();
    data.active(0, &ConstExpr::i32_const(sha::TABLE as i32), sha::table());

    let mut module = Module::new();
    module
        .section(&types)
        .section(&imports)
        .section(&functions)
        .section(&memory)
        .section(&globals)
        .section(&exports)
        .section(&code)
        .section(&data);
    module.finish()
}

/// `high` of the last run.
fn output_hi() -> Function {
    let mut f = Function::new([]);
    emit(&mut f, [GlobalGet(HIGH_OUT), End]);
    f
}

/// Where the node puts a call's arguments: one place. More inputs than a
/// call may carry is a trap, before anything is copied.
fn alloc() -> Function {
    let mut f = Function::new([]);
    emit(
        &mut f,
        [
            LocalGet(0),
            I32Const((MAX_INPUTS * INPUT_BYTES) as i32),
            I32GtU,
            If(BlockType::Empty),
            Unreachable,
            End,
            I32Const(ARGS as i32),
            End,
        ],
    );
    f
}

/// The entry: `run` for each input of the arguments, 16 bytes of answer
/// for each.
fn called(run: u32) -> Function {
    const ARGS_AT: u32 = 3;
    const LEN: u32 = 4;
    const DONE: u32 = 5;
    const ANSWER: u32 = 6;
    let mut f = Function::new([(2, ValType::I32)]);
    emit(
        &mut f,
        [
            // At least one input, and whole inputs only.
            LocalGet(LEN),
            I32Eqz,
            LocalGet(LEN),
            I32Const(INPUT_BYTES as i32 - 1),
            I32And,
            I32Or,
            If(BlockType::Empty),
            Unreachable,
            End,
            Loop(BlockType::Empty),
            // An answer is twice its input's size: it is at twice the
            // input's distance.
            I32Const(OUT as i32),
            LocalGet(DONE),
            I32Const(1),
            I32Shl,
            I32Add,
            LocalTee(ANSWER),
            LocalGet(ARGS_AT),
            LocalGet(DONE),
            I32Add,
            I64Load(at(0, 0)),
            Call(run),
            I64Store(at(0, 0)),
            LocalGet(ANSWER),
            GlobalGet(HIGH_OUT),
            I64Store(at(8, 0)),
            LocalGet(DONE),
            I32Const(INPUT_BYTES as i32),
            I32Add,
            LocalTee(DONE),
            LocalGet(LEN),
            I32LtU,
            BrIf(0),
            End,
            I32Const(OUT as i32),
            LocalGet(LEN),
            I32Const(1),
            I32Shl,
            Call(SET_RETVAL),
            End,
        ],
    );
    f
}

// Locals of `run`. 0 is the input, and is `low` from then on.
const LOW: u32 = 0;
const REMAINING: u32 = 1;
const PASSES_LEFT: u32 = 2;
const PTR: u32 = 3;
const STRIDE: u32 = 4;
const CHECKPOINT: u32 = 5;
const HIGH: u32 = 6;
const NEXT: u32 = 7;

/// A loop over every word of the page: `REMAINING` counts them down, so
/// the count depends on nothing the loop reads.
fn page_loop<const P: usize, const B: usize>(
    function: &mut Function,
    prefix: [Instruction<'_>; P],
    body: [Instruction<'_>; B],
) {
    emit(function, prefix);
    emit(
        function,
        [
            I32Const(WORDS as i32),
            LocalSet(REMAINING),
            Loop(BlockType::Empty),
        ],
    );
    emit(function, body);
    emit(
        function,
        [
            LocalGet(REMAINING),
            I32Const(1),
            I32Sub,
            LocalTee(REMAINING),
            BrIf(0),
            End,
        ],
    );
}

fn make_run(plan: &Plan) -> Function {
    let mut f = Function::new([(5, ValType::I32), (2, ValType::I64)]);
    emit(
        &mut f,
        [LocalGet(LOW), I64Const(plan.start), I64Xor, LocalSet(HIGH)],
    );

    // THE FILL: every word from the one before it. Nothing of an earlier
    // run is read: a run starts from its input alone.
    page_loop(
        &mut f,
        [I32Const(0), LocalSet(PTR), LocalGet(HIGH), LocalSet(NEXT)],
        [
            LocalGet(PTR),
            LocalGet(NEXT),
            I64Const(plan.fill.0),
            I64Mul,
            I64Const(plan.fill.1),
            I64Add,
            I64Const(27),
            I64Rotl,
            LocalTee(NEXT),
            I64Store(at(0, 3)),
            LocalGet(PTR),
            I32Const(8),
            I32Add,
            LocalSet(PTR),
        ],
    );

    emit(
        &mut f,
        [
            I32Const(PASSES as i32),
            LocalSet(PASSES_LEFT),
            Loop(BlockType::Empty),
            // The round after which the page is hashed: one a pass,
            // chosen by the state the pass starts from.
            LocalGet(HIGH),
            I32WrapI64,
            I32Const(ROUNDS_PER_PASS as i32),
            I32RemU,
            I32Const(1),
            I32Add,
            LocalSet(CHECKPOINT),
            I32Const(ROUNDS_PER_PASS as i32),
            LocalSet(REMAINING),
            Loop(BlockType::Empty),
        ],
    );
    for &helper in &plan.order {
        emit(
            &mut f,
            [
                // (low, high) <- (high, low ^ helper(high)).
                LocalGet(LOW),
                LocalGet(HIGH),
                Call(FIRST_HELPER + helper),
                I64Xor,
                LocalSet(NEXT),
                LocalGet(HIGH),
                LocalSet(LOW),
                LocalGet(NEXT),
                LocalSet(HIGH),
            ],
        );
    }
    emit(
        &mut f,
        [
            // THE CHECKPOINT: the hash of the whole page, written into
            // the page at a place the state chooses and mixed into both
            // words of the state.
            LocalGet(REMAINING),
            LocalGet(CHECKPOINT),
            I32Eq,
            If(BlockType::Empty),
            LocalGet(LOW),
            I32WrapI64,
            I32Const(DIGEST_MASK as i32),
            I32And,
            LocalTee(PTR),
            Call(SHA256),
            LocalGet(LOW),
            LocalGet(PTR),
            I64Load(at(0, 3)),
            I64Xor,
            LocalGet(PTR),
            I64Load(at(8, 3)),
            I64Add,
            LocalSet(LOW),
            LocalGet(HIGH),
            LocalGet(PTR),
            I64Load(at(16, 3)),
            I64Xor,
            LocalGet(PTR),
            I64Load(at(24, 3)),
            I64Add,
            LocalSet(HIGH),
            End,
            LocalGet(REMAINING),
            I32Const(1),
            I32Sub,
            LocalTee(REMAINING),
            BrIf(0),
            End,
        ],
    );

    // THE SWEEP: from a word the state chooses, by a stride that is an
    // odd number of words, so every word of the page is rewritten once.
    // Each takes a second word, chosen by the first and the state.
    page_loop(
        &mut f,
        [
            LocalGet(HIGH),
            I32WrapI64,
            I32Const(WORD_MASK as i32),
            I32And,
            LocalSet(PTR),
            LocalGet(LOW),
            I32WrapI64,
            I32Const(WORD_MASK as i32),
            I32And,
            I32Const(8),
            I32Or,
            LocalSet(STRIDE),
        ],
        [
            LocalGet(PTR),
            LocalGet(PTR),
            I64Load(at(0, 3)),
            LocalTee(NEXT),
            LocalGet(LOW),
            I64Add,
            I64Const(plan.sweep),
            I64Mul,
            I64Const(29),
            I64Rotl,
            LocalGet(NEXT),
            LocalGet(HIGH),
            I64Xor,
            I32WrapI64,
            I32Const(WORD_MASK as i32),
            I32And,
            I64Load(at(0, 3)),
            I64Xor,
            LocalGet(HIGH),
            I64Add,
            LocalTee(NEXT),
            I64Store(at(0, 3)),
            LocalGet(HIGH),
            LocalSet(LOW),
            LocalGet(NEXT),
            LocalSet(HIGH),
            LocalGet(PTR),
            LocalGet(STRIDE),
            I32Add,
            I32Const(WORD_MASK as i32),
            I32And,
            LocalSet(PTR),
        ],
    );
    emit(
        &mut f,
        [
            LocalGet(PASSES_LEFT),
            I32Const(1),
            I32Sub,
            LocalTee(PASSES_LEFT),
            BrIf(0),
            End,
        ],
    );

    // THE FOLD: the final value of every word, whether or not a helper
    // happened to read it.
    page_loop(
        &mut f,
        [I32Const(0), LocalSet(PTR)],
        [
            LocalGet(LOW),
            LocalGet(PTR),
            I64Load(at(0, 3)),
            I64Xor,
            I64Const(plan.fold),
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
        &mut f,
        [LocalGet(HIGH), GlobalSet(HIGH_OUT), LocalGet(LOW), End],
    );
    f
}

/// A helper. Local 0 is `x`; 1 holds an address and 2 a word.
fn helper(turns: &[Turn; 14]) -> Function {
    let mut f = Function::new([(1, ValType::I32), (1, ValType::I64)]);
    f.instruction(&LocalGet(0));
    for turn in turns {
        emit(&mut f, [I64Const(turn.mask), I64Xor, LocalTee(0)]);
        step(&mut f, turn);
    }
    f.instruction(&End);
    f
}

/// One step. `x` is on the stack and in local 0; the step leaves one
/// word in the stack's place.
fn step(f: &mut Function, turn: &Turn) {
    let salt = turn.salt;
    let shift = i64::from(turn.shift());
    match turn.step {
        Step::Add => emit(f, [I64Const(salt), I64Add]),
        Step::Multiply => emit(f, [I64Const(salt | 1), I64Mul]),
        Step::Rotate => emit(f, [I64Const(shift), I64Rotl]),
        Step::Shift => emit(
            f,
            [
                LocalGet(0),
                I64Const(shift),
                if salt < 0 { I64ShrS } else { I64ShrU },
                I64Xor,
            ],
        ),
        Step::Bits => emit(
            f,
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
            f,
            [
                LocalGet(0),
                LocalGet(0),
                I64Const(32),
                I64Rotr,
                I64Const(0xffff),
                I64And,
                I64Const(3),
                // The divisor is 3 to 65,535: never zero, and no signed
                // division overflows by it.
                I64Or,
                if turn.step == Step::SignedDivide {
                    I64DivS
                } else {
                    I64RemU
                },
                I64Xor,
            ],
        ),
        Step::Narrow => emit(
            f,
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
            f,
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
        Step::Branch => emit(
            f,
            [
                LocalGet(0),
                I32WrapI64,
                I32Const(1),
                I32And,
                If(BlockType::Result(ValType::I64)),
                LocalGet(0),
                I64Const(salt),
                I64Add,
                Else,
                LocalGet(0),
                I64Const(salt | 1),
                I64Mul,
                I64Const(shift),
                I64Rotr,
                I64Const(salt),
                I64Add,
                End,
                I64Xor,
            ],
        ),
        Step::Read => emit(
            f,
            [
                LocalGet(0),
                I32WrapI64,
                I32Const(WORD_MASK as i32),
                I32And,
                match salt.rem_euclid(3) {
                    0 => I64Load(at(0, 3)),
                    1 => I64Load32S(at(0, 2)),
                    _ => I64Load16U(at(0, 1)),
                },
                I64Add,
            ],
        ),
        // A write stays in the page for every later helper and round,
        // and what was there goes into this helper's value.
        Step::Update => emit(
            f,
            [
                LocalGet(0),
                I32WrapI64,
                I32Const(WORD_MASK as i32),
                I32And,
                LocalTee(1),
                LocalGet(1),
                I64Load(at(0, 3)),
                LocalGet(0),
                I64Add,
                I64Const(shift),
                I64Rotl,
                LocalTee(2),
                I64Store(at(0, 3)),
                LocalGet(2),
                I64Xor,
            ],
        ),
        // The square root of a whole number below 65,536: never a NaN,
        // never a subnormal, and one right answer in IEEE 754.
        Step::Float32 => emit(
            f,
            [
                LocalGet(0),
                I32WrapI64,
                I32Const(0xffff),
                I32And,
                F32ConvertI32U,
                F32Sqrt,
                I32ReinterpretF32,
                I64ExtendI32U,
                I64Xor,
            ],
        ),
        Step::Float64 => emit(
            f,
            [
                LocalGet(0),
                I32WrapI64,
                I32Const(0xffff),
                I32And,
                F64ConvertI32U,
                F64Sqrt,
                I64ReinterpretF64,
                I64Xor,
            ],
        ),
    }
}

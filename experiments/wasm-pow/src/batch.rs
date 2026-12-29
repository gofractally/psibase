//! A whole batch is one deterministic computation. Page zero is exactly
//! the browser workload. Page one keeps the ticket and aggregate outside
//! the page the workload rewrites and hashes on each run.
use super::*;
use Instruction::*;
const IN: i32 = PAGE_BYTES;
const PRE: i32 = IN + 1024;
const FINAL: i32 = IN + 1152;
const DIGEST: i32 = IN + 1280;
const OUT: i32 = IN + 1344;
const BEST: i32 = OUT + 62;
const INPUT_DOMAIN: &[u8] = b"psibase-wasm-pow/share-input/v1\0";
const FINAL_DOMAIN: &[u8] = b"psibase-wasm-pow/share-final/v1\0";
const COPY: Instruction<'static> = MemoryCopy {
    src_mem: 0,
    dst_mem: 0,
};
const EMPTY: BlockType = BlockType::Empty;

fn reject(f: &mut Function) {
    emit(f, [If(EMPTY), Unreachable, End]);
}

fn prefix(f: &mut Function, addr: i32, domain: &[u8]) -> i32 {
    for (i, part) in domain.chunks(8).enumerate() {
        let mut word = [0; 8];
        word[..part.len()].copy_from_slice(part);
        emit(
            f,
            [
                I32Const(addr + 8 * i as i32),
                I64Const(i64::from_le_bytes(word)),
                I64Store(address(0)),
            ],
        );
    }
    let ticket = addr + domain.len() as i32;
    emit(f, [I32Const(ticket), I32Const(IN), I32Const(49), COPY]);
    ticket + 49
}

// Compute the largest w <= 10,000,000 with (H+1)*w <= 10,000*2^(256-d).
// Multiply the low 28 bytes in base 256, retaining the carry and whether
// any discarded digit was nonzero. The high word times w fits in 56 bits.
fn score(f: &mut Function) {
    const LO: u32 = 5;
    const HI: u32 = 6;
    const MID: u32 = 7;
    const I: u32 = 8;
    const REM: u32 = 9;
    const ACC: u32 = 12;
    const TOP: u32 = 13;
    const TARGET: u32 = 14;
    emit(f, [I64Const(0), LocalSet(TOP)]);
    for i in 0..4 {
        emit(
            f,
            [
                LocalGet(TOP),
                I64Const(8),
                I64Shl,
                I32Const(DIGEST + i),
                I64Load8U(address(0)),
                I64Or,
                LocalSet(TOP),
            ],
        );
    }
    emit(
        f,
        [
            I64Const(10_000),
            I64Const(32),
            I32Const(IN + 32),
            I64Load8U(address(0)),
            I64Sub,
            I64Shl,
            LocalSet(TARGET),
            I32Const(0),
            LocalSet(LO),
            I32Const(10_000_001),
            LocalSet(HI),
            Loop(EMPTY),
            LocalGet(LO),
            LocalGet(HI),
            I32Add,
            I32Const(1),
            I32ShrU,
            LocalTee(MID),
            I64ExtendI32U,
            LocalSet(ACC),
            I32Const(0),
            LocalSet(REM),
            I32Const(DIGEST + 31),
            LocalSet(I),
            Loop(EMPTY),
            LocalGet(I),
            I64Load8U(address(0)),
            LocalGet(MID),
            I64ExtendI32U,
            I64Mul,
            LocalGet(ACC),
            I64Add,
            LocalTee(ACC),
            I32WrapI64,
            I32Const(255),
            I32And,
            LocalGet(REM),
            I32Or,
            LocalSet(REM),
            LocalGet(ACC),
            I64Const(8),
            I64ShrU,
            LocalSet(ACC),
            LocalGet(I),
            I32Const(1),
            I32Sub,
            LocalTee(I),
            I32Const(DIGEST + 4),
            I32GeU,
            BrIf(0),
            End,
            LocalGet(TOP),
            LocalGet(MID),
            I64ExtendI32U,
            I64Mul,
            LocalGet(ACC),
            I64Add,
            LocalTee(ACC),
            LocalGet(TARGET),
            I64LtU,
            LocalGet(ACC),
            LocalGet(TARGET),
            I64Eq,
            LocalGet(REM),
            I32Eqz,
            I32And,
            I32Or,
            If(EMPTY),
            LocalGet(MID),
            LocalSet(LO),
            Else,
            LocalGet(MID),
            LocalSet(HI),
            End,
            LocalGet(HI),
            LocalGet(LO),
            I32Sub,
            I32Const(1),
            I32GtU,
            BrIf(0),
            End,
            LocalGet(LO),
            I32Const(10_000),
            I32LtU,
        ],
    );
    reject(f);
    emit(
        f,
        [
            I32Const(OUT + 50),
            I32Const(OUT + 50),
            I32Load(address(0)),
            LocalGet(LO),
            I32Add,
            I32Store(address(0)),
        ],
    );
}

pub(super) fn called(seed: &[u8; 32], run: u32, limit: i32) -> Function {
    // 0,1 are the synthetic receiver and sender. Locals 5..9 and 12..14
    // are temporary values for the integer reward calculation.
    const N: u32 = 2;
    const INDEX: u32 = 3;
    const OFFSET: u32 = 4;
    const J: u32 = 8;
    const NONCE: u32 = 10;
    const PRIOR: u32 = 11;
    let mut f = Function::new([(8, ValType::I32), (5, ValType::I64)]);
    // Require exactly a ticket followed by 1..100 eight-byte nonces.
    emit(
        &mut f,
        [
            Call(GET_CURRENT_ACTION),
            LocalTee(N),
            I32Const(57),
            I32LtU,
            LocalGet(N),
            I32Const(849),
            I32GtU,
            I32Or,
            LocalGet(N),
            I32Const(49),
            I32Sub,
            I32Const(7),
            I32And,
            I32Or,
        ],
    );
    reject(&mut f);
    emit(
        &mut f,
        [
            I32Const(IN),
            LocalGet(N),
            I32Const(0),
            Call(GET_RESULT),
            LocalGet(N),
            I32Ne,
        ],
    );
    reject(&mut f);
    for (i, word) in seed.chunks_exact(8).enumerate() {
        emit(
            &mut f,
            [
                I32Const(IN + 8 * i as i32),
                I64Load(address(3)),
                I64Const(i64::from_le_bytes(word.try_into().unwrap())),
                I64Ne,
            ],
        );
        reject(&mut f);
    }
    emit(
        &mut f,
        [
            I32Const(IN + 32),
            I32Load8U(address(0)),
            I32Const(4),
            I32Sub,
            I32Const(20),
            I32GtU,
            I32Const(IN + 33),
            I64Load(address(0)),
            I64Eqz,
            I32Or,
        ],
    );
    reject(&mut f);
    let a = prefix(&mut f, PRE, INPUT_DOMAIN);
    let b = prefix(&mut f, FINAL, FINAL_DOMAIN);
    emit(
        &mut f,
        [
            I32Const(OUT),
            I32Const(IN),
            I32Const(49),
            COPY,
            I32Const(OUT + 49),
            LocalGet(N),
            I32Const(49),
            I32Sub,
            I32Const(3),
            I32ShrU,
            LocalTee(N),
            I32Store8(address(0)),
            I32Const(BEST),
            I32Const(255),
            I32Const(32),
            MemoryFill(0),
            Loop(EMPTY),
            I32Const(IN + 49),
            LocalGet(INDEX),
            I32Const(3),
            I32Shl,
            I32Add,
            LocalTee(OFFSET),
            I64Load(address(0)),
            LocalSet(NONCE),
            LocalGet(INDEX),
            If(EMPTY),
            LocalGet(NONCE),
            LocalGet(PRIOR),
            I64LeU,
        ],
    );
    reject(&mut f);
    emit(
        &mut f,
        [
            End,
            LocalGet(NONCE),
            LocalSet(PRIOR),
            I32Const(a),
            LocalGet(NONCE),
            I64Store(address(0)),
            I32Const(b),
            LocalGet(NONCE),
            I64Store(address(0)),
            I32Const(PRE),
            I32Const(a + 8 - PRE),
            I32Const(DIGEST),
            Call(SHA256),
            I32Const(b + 8),
            I32Const(DIGEST + 24),
            I64Load(address(3)),
            I32Const(limit),
            Call(run),
            I64Store(address(0)),
            GlobalGet(COMPLETED),
            I32Eqz,
        ],
    );
    reject(&mut f);
    emit(
        &mut f,
        [
            I32Const(b + 16),
            GlobalGet(OUTPUT_HI),
            I64Store(address(0)),
            I32Const(b + 24),
            GlobalGet(GAS_USED),
            I32Store(address(0)),
            I32Const(FINAL),
            I32Const(b + 28 - FINAL),
            I32Const(DIGEST),
            Call(SHA256),
        ],
    );
    score(&mut f);
    // Big-endian lexicographic minimum, keeping the smaller nonce on equality.
    emit(
        &mut f,
        [
            I32Const(0),
            LocalSet(J),
            Block(EMPTY),
            Loop(EMPTY),
            LocalGet(J),
            I32Const(DIGEST),
            I32Add,
            I32Load8U(address(0)),
            LocalGet(J),
            I32Const(BEST),
            I32Add,
            I32Load8U(address(0)),
            I32Ne,
            If(EMPTY),
            LocalGet(J),
            I32Const(DIGEST),
            I32Add,
            I32Load8U(address(0)),
            LocalGet(J),
            I32Const(BEST),
            I32Add,
            I32Load8U(address(0)),
            I32LtU,
            If(EMPTY),
            I32Const(BEST),
            I32Const(DIGEST),
            I32Const(32),
            COPY,
            I32Const(OUT + 54),
            LocalGet(NONCE),
            I64Store(address(0)),
            End,
            Br(2),
            End,
            LocalGet(J),
            I32Const(1),
            I32Add,
            LocalTee(J),
            I32Const(32),
            I32LtU,
            BrIf(0),
            End,
            End,
            LocalGet(INDEX),
            I32Const(1),
            I32Add,
            LocalTee(INDEX),
            LocalGet(N),
            I32LtU,
            BrIf(0),
            End,
            I32Const(OUT),
            I32Const(94),
            Call(SET_RETVAL),
            End,
        ],
    );
    f
}

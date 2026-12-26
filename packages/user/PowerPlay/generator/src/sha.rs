//! SHA-256 OF THE WORK'S PAGE, as wasm inside the program.
//!
//! One message length only: the 65,536 bytes of the first page, which is
//! 1,024 blocks and then one block of padding that is always the same.
//! The state is in locals until the end, so the digest may be written
//! into the page it is the hash of.
//!
//! A block's sixteen words are sixteen locals, extended in place for the
//! later rounds; the rounds are written out sixteen at a time, where the
//! eight working variables come back to their own locals, and run four
//! times over a table of the 64 constants (the module's one data segment,
//! which nothing writes).

use crate::emit::{at, emit};
use crate::PAGE_BYTES;
use wasm_encoder::{BlockType, Function, Instruction, ValType};
use Instruction::*;

/// Where the table of constants is: in the second page, past the
/// arguments and the answer.
pub(crate) const TABLE: u32 = PAGE_BYTES + 2048;

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

const INIT: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

/// The table's bytes: each constant as wasm loads a word.
pub(crate) fn table() -> Vec<u8> {
    K.iter().flat_map(|k| k.to_le_bytes()).collect()
}

// Locals. 0 is where the digest goes.
const DEST: u32 = 0;
const STATE: u32 = 1; // 8
const WORKING: u32 = 9; // 8: a to h
const BLOCK: u32 = 17; // 16
const PTR: u32 = 33;
const TABLE_AT: u32 = 34;
const TMP: u32 = 35;

/// The word on the stack with its four bytes in the other order.
fn swap(f: &mut Function) {
    emit(
        f,
        [
            LocalTee(TMP),
            I32Const(8),
            I32Rotl,
            I32Const(0x00ff_00ff),
            I32And,
            LocalGet(TMP),
            I32Const(8),
            I32Rotr,
            I32Const(0xff00_ff00_u32 as i32),
            I32And,
            I32Or,
        ],
    );
}

/// `rotr(x, a) ^ rotr(x, b) ^ last(x, c)` of a local.
fn sigma(f: &mut Function, x: u32, a: i32, b: i32, c: i32, last: Instruction<'static>) {
    emit(
        f,
        [
            LocalGet(x),
            I32Const(a),
            I32Rotr,
            LocalGet(x),
            I32Const(b),
            I32Rotr,
            I32Xor,
            LocalGet(x),
            I32Const(c),
        ],
    );
    emit(f, [last, I32Xor]);
}

/// Round `r` of sixteen. The working variables are not moved: the local
/// that was `h` is the next round's `a`, and so on round.
fn round(f: &mut Function, r: u32) {
    let v = |role: u32| WORKING + (role + 8 - r % 8) % 8;
    let (a, b, c, d, e, ff, g, h) = (v(0), v(1), v(2), v(3), v(4), v(5), v(6), v(7));
    // t = h + S1(e) + Ch(e, f, g) + K + W
    f.instruction(&LocalGet(h));
    sigma(f, e, 6, 11, 25, I32Rotr);
    emit(
        f,
        [
            I32Add,
            LocalGet(g),
            LocalGet(e),
            LocalGet(ff),
            LocalGet(g),
            I32Xor,
            I32And,
            I32Xor,
            I32Add,
            LocalGet(TABLE_AT),
            I32Load(at(u64::from(4 * r), 2)),
            I32Add,
            LocalGet(BLOCK + r),
            I32Add,
            LocalTee(TMP),
            // d += t
            LocalGet(d),
            I32Add,
            LocalSet(d),
            // h = t + S0(a) + Maj(a, b, c)
            LocalGet(TMP),
        ],
    );
    sigma(f, a, 2, 13, 22, I32Rotr);
    emit(
        f,
        [
            I32Add,
            LocalGet(a),
            LocalGet(b),
            I32And,
            LocalGet(c),
            LocalGet(a),
            LocalGet(b),
            I32Or,
            I32And,
            I32Or,
            I32Add,
            LocalSet(h),
        ],
    );
}

/// The word sixteen rounds on, in the place of the word it replaces:
/// `w[r] += s0(w[r + 1]) + w[r + 9] + s1(w[r + 14])`, places taken round.
fn extend(f: &mut Function, r: u32) {
    let w = |n: u32| BLOCK + (r + n) % 16;
    f.instruction(&LocalGet(w(0)));
    sigma(f, w(1), 7, 18, 3, I32ShrU);
    emit(f, [I32Add, LocalGet(w(9)), I32Add]);
    sigma(f, w(14), 17, 19, 10, I32ShrU);
    emit(f, [I32Add, LocalSet(w(0))]);
}

/// `(dest)`: writes the SHA-256 of the first page at `dest`.
pub(crate) fn page_hash() -> Function {
    let mut f = Function::new([(35, ValType::I32)]);
    for (i, word) in INIT.iter().enumerate() {
        emit(&mut f, [I32Const(*word as i32), LocalSet(STATE + i as u32)]);
    }
    // A block at a time, and after the page's last the padding: the bit
    // that ends a message, and the message's length in bits (524,288).
    emit(
        &mut f,
        [
            Loop(BlockType::Empty),
            LocalGet(PTR),
            I32Const(PAGE_BYTES as i32),
            I32Eq,
            If(BlockType::Empty),
            I32Const(0x8000_0000_u32 as i32),
            LocalSet(BLOCK),
        ],
    );
    for r in 1..15 {
        emit(&mut f, [I32Const(0), LocalSet(BLOCK + r)]);
    }
    emit(
        &mut f,
        [I32Const(8 * PAGE_BYTES as i32), LocalSet(BLOCK + 15), Else],
    );
    for r in 0..16 {
        emit(&mut f, [LocalGet(PTR), I32Load(at(u64::from(4 * r), 2))]);
        swap(&mut f);
        f.instruction(&LocalSet(BLOCK + r));
    }
    f.instruction(&End);
    for i in 0..8 {
        emit(&mut f, [LocalGet(STATE + i), LocalSet(WORKING + i)]);
    }
    emit(
        &mut f,
        [
            I32Const(TABLE as i32),
            LocalSet(TABLE_AT),
            Loop(BlockType::Empty),
        ],
    );
    for r in 0..16 {
        round(&mut f, r);
    }
    emit(
        &mut f,
        [
            LocalGet(TABLE_AT),
            I32Const(64),
            I32Add,
            LocalTee(TABLE_AT),
            I32Const(TABLE as i32 + 256),
            I32Ne,
            If(BlockType::Empty),
        ],
    );
    for r in 0..16 {
        extend(&mut f, r);
    }
    emit(&mut f, [Br(1), End, End]);
    for i in 0..8 {
        emit(
            &mut f,
            [
                LocalGet(STATE + i),
                LocalGet(WORKING + i),
                I32Add,
                LocalSet(STATE + i),
            ],
        );
    }
    emit(
        &mut f,
        [
            LocalGet(PTR),
            I32Const(64),
            I32Add,
            LocalTee(PTR),
            I32Const(PAGE_BYTES as i32 + 64),
            I32Ne,
            BrIf(0),
            End,
        ],
    );
    for i in 0..8 {
        emit(&mut f, [LocalGet(DEST), LocalGet(STATE + i)]);
        swap(&mut f);
        f.instruction(&I32Store(at(u64::from(4 * i), 2)));
    }
    f.instruction(&End);
    f
}

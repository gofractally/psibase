//! THE SAME SUM IN PLAIN RUST: what a round's program answers, worked
//! from the plan with no wasm. It is what the program is tested against
//! (the mining service's chain tests run both on the same inputs), and
//! what a test uses to find a share without running a program.
//!
//! Two things are deliberately not taken from the machine it runs on:
//! the hash is the caller's (a service's test passes the node's), and a
//! square root is worked in whole numbers ([`root`]), so a float unit
//! that rounded differently would show as a difference from the program,
//! not as an agreement with it.

use crate::{
    Plan, Step, Turn, DIGEST_MASK, OUTPUT_BYTES, PASSES, ROUNDS_PER_PASS, SEED_SIZE, WORDS,
    WORD_MASK,
};

/// Not yet worked out. No square root has these bits.
const UNKNOWN: u64 = u64::MAX;

/// A round's function. `hash` is SHA-256.
pub struct Reference<H> {
    plan: Plan,
    hash: H,
    page: Vec<u8>,
    /// The square roots worked so far, by the number: as a double's
    /// bits, and as a single's.
    doubles: Vec<u64>,
    singles: Vec<u64>,
}

/// `floor(sqrt(n))`, and what is left: `n - root * root`.
fn whole_root(n: u128) -> (u128, u128) {
    let mut left = n;
    let mut root = 0u128;
    let mut bit = 1u128 << 126;
    while bit > n {
        bit >>= 2;
    }
    while bit != 0 {
        if left >= root + bit {
            left -= root + bit;
            root = (root >> 1) + bit;
        } else {
            root >>= 1;
        }
        bit >>= 2;
    }
    (root, left)
}

/// The square root of `x` (below 65,536) as IEEE 754 defines it, to the
/// nearest number with a mantissa of `precision` bits: the mantissa with
/// its leading one, and the exponent of that one.
///
/// The root of a whole number is whole or irrational, so it is never
/// half way between two neighbours and "nearest" needs no tie rule.
pub fn root(x: u32, precision: u32) -> (u64, u32) {
    assert!(x != 0 && x < 65_536);
    let exponent = (31 - x.leading_zeros()) / 2;
    // sqrt(x) * 2^(precision - 1 - exponent), which is below
    // 2^precision, as the whole root of a number 2 * that many bits up.
    let (mantissa, left) = whole_root(u128::from(x) << (2 * (precision - 1 - exponent)));
    // Above mantissa + 1/2 exactly when what is left is above the mantissa.
    (mantissa as u64 + u64::from(left > mantissa), exponent)
}

/// `f64.sqrt` of `x`, as bits.
pub fn root_double(x: u32) -> u64 {
    if x == 0 {
        return 0;
    }
    let (mantissa, exponent) = root(x, 53);
    (u64::from(exponent + 1023) << 52) | (mantissa & ((1 << 52) - 1))
}

/// `f32.sqrt` of `x`, as bits.
pub fn root_single(x: u32) -> u32 {
    if x == 0 {
        return 0;
    }
    let (mantissa, exponent) = root(x, 24);
    ((exponent + 127) << 23) | (mantissa as u32 & ((1 << 23) - 1))
}

fn get64(page: &[u8], at: u32) -> u64 {
    let at = at as usize;
    u64::from_le_bytes(page[at..at + 8].try_into().unwrap())
}

fn put64(page: &mut [u8], at: u32, word: u64) {
    let at = at as usize;
    page[at..at + 8].copy_from_slice(&word.to_le_bytes());
}

impl<H: Fn(&[u8]) -> [u8; 32]> Reference<H> {
    pub fn new(seed: &[u8; SEED_SIZE], hash: H) -> Self {
        Reference {
            plan: Plan::new(seed),
            hash,
            page: vec![0; (WORDS * 8) as usize],
            doubles: vec![UNKNOWN; 65_536],
            singles: vec![UNKNOWN; 65_536],
        }
    }

    fn helper(&mut self, helper: u32, value: u64) -> u64 {
        let turns: [Turn; 14] = self.plan.helpers[helper as usize];
        let page = &mut self.page;
        let mut s = value;
        for turn in turns {
            let x = s ^ turn.mask as u64;
            let salt = turn.salt as u64;
            let odd = salt | 1;
            let shift = turn.shift();
            let divisor = (x.rotate_right(32) & 0xffff) | 3;
            let place = x as u32 & WORD_MASK;
            let small = x as u32 & 0xffff;
            s = match turn.step {
                Step::Add => x.wrapping_add(salt),
                Step::Multiply => x.wrapping_mul(odd),
                Step::Rotate => x.rotate_left(shift),
                Step::Shift => {
                    x ^ if turn.salt < 0 {
                        ((x as i64) >> shift) as u64
                    } else {
                        x >> shift
                    }
                }
                Step::Bits => {
                    let count = match turn.salt.rem_euclid(3) {
                        0 => x.leading_zeros(),
                        1 => x.trailing_zeros(),
                        _ => x.count_ones(),
                    };
                    x ^ u64::from(count).wrapping_mul(odd)
                }
                Step::SignedDivide => x ^ ((x as i64) / divisor as i64) as u64,
                Step::UnsignedRemainder => x ^ (x % divisor),
                Step::Narrow => {
                    let narrow = (x as u32).rotate_right(shift % 32);
                    x ^ if turn.salt < 0 {
                        narrow as i32 as i64 as u64
                    } else {
                        u64::from(narrow)
                    }
                }
                Step::Choose => x.wrapping_add(if x & 1 != 0 {
                    salt
                } else {
                    x.rotate_right(shift)
                }),
                Step::Branch => {
                    x ^ if x & 1 != 0 {
                        x.wrapping_add(salt)
                    } else {
                        x.wrapping_mul(odd).rotate_right(shift).wrapping_add(salt)
                    }
                }
                Step::Read => {
                    let word = get64(page, place);
                    x.wrapping_add(match turn.salt.rem_euclid(3) {
                        0 => word,
                        1 => word as u32 as i32 as i64 as u64,
                        _ => u64::from(word as u16),
                    })
                }
                Step::Update => {
                    let new = get64(page, place).wrapping_add(x).rotate_left(shift);
                    put64(page, place, new);
                    x ^ new
                }
                Step::Float32 => {
                    let known = &mut self.singles[small as usize];
                    if *known == UNKNOWN {
                        *known = u64::from(root_single(small));
                    }
                    x ^ *known
                }
                Step::Float64 => {
                    let known = &mut self.doubles[small as usize];
                    if *known == UNKNOWN {
                        *known = root_double(small);
                    }
                    x ^ *known
                }
            };
        }
        s
    }

    /// `F(input)`: `(low, high)`.
    pub fn run(&mut self, input: u64) -> (u64, u64) {
        let mut low = input;
        let mut high = input ^ self.plan.start as u64;

        // The fill.
        let (multiplier, addend) = (self.plan.fill.0 as u64, self.plan.fill.1 as u64);
        let mut next = high;
        for word in 0..WORDS {
            next = next
                .wrapping_mul(multiplier)
                .wrapping_add(addend)
                .rotate_left(27);
            put64(&mut self.page, word * 8, next);
        }

        for _ in 0..PASSES {
            let checkpoint = high as u32 % ROUNDS_PER_PASS + 1;
            for remaining in (1..=ROUNDS_PER_PASS).rev() {
                for i in 0..self.plan.order.len() {
                    let next = low ^ self.helper(self.plan.order[i], high);
                    low = high;
                    high = next;
                }
                if remaining == checkpoint {
                    let at = low as u32 & DIGEST_MASK;
                    let digest = (self.hash)(&self.page);
                    self.page[at as usize..at as usize + 32].copy_from_slice(&digest);
                    let page = &self.page;
                    low = (low ^ get64(page, at)).wrapping_add(get64(page, at + 8));
                    high = (high ^ get64(page, at + 16)).wrapping_add(get64(page, at + 24));
                }
            }

            // The sweep.
            let sweep = self.plan.sweep as u64;
            let page = &mut self.page;
            let mut at = high as u32 & WORD_MASK;
            let stride = (low as u32 & WORD_MASK) | 8;
            for _ in 0..WORDS {
                let word = get64(page, at);
                let other = get64(page, (word ^ high) as u32 & WORD_MASK);
                let next = (word.wrapping_add(low).wrapping_mul(sweep).rotate_left(29) ^ other)
                    .wrapping_add(high);
                put64(page, at, next);
                low = high;
                high = next;
                at = (at + stride) & WORD_MASK;
            }
        }

        // The fold.
        let fold = self.plan.fold as u64;
        for word in 0..WORDS {
            let next = (low ^ get64(&self.page, word * 8))
                .wrapping_mul(fold)
                .rotate_left(31)
                .wrapping_add(high);
            low = high;
            high = next;
        }
        (low, high)
    }

    /// What the program's entry returns for these inputs.
    pub fn call(&mut self, inputs: &[u64]) -> Vec<u8> {
        let mut answer = Vec::with_capacity(inputs.len() * OUTPUT_BYTES);
        for &input in inputs {
            let (low, high) = self.run(input);
            answer.extend_from_slice(&low.to_le_bytes());
            answer.extend_from_slice(&high.to_le_bytes());
        }
        answer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every square root a program can take, against this machine's own
    /// float unit: the whole-number working is IEEE 754's answer.
    #[test]
    fn a_root_in_whole_numbers_is_the_float_units() {
        for x in 0..65_536u32 {
            assert_eq!(root_double(x), f64::from(x).sqrt().to_bits(), "{x}");
            assert_eq!(root_single(x), (x as f32).sqrt().to_bits(), "{x}");
        }
    }

    #[test]
    fn a_whole_root_is_the_largest_whose_square_fits() {
        for n in (0..100_000u128).chain([u128::MAX >> 8, (1 << 120) - 1, 1 << 119]) {
            let (root, left) = whole_root(n);
            assert_eq!(root * root + left, n);
            assert!(left <= 2 * root);
        }
    }

    /// A stand-in for the hash: the reference's own working is what is
    /// looked at here, and the chain tests give it the real one.
    fn mix(page: &[u8]) -> [u8; 32] {
        let mut state = [0x9e37_79b9_7f4a_7c15_u64; 4];
        for (i, chunk) in page.chunks_exact(8).enumerate() {
            let word = u64::from_le_bytes(chunk.try_into().unwrap());
            state[i % 4] = (state[i % 4] ^ word)
                .wrapping_mul(0x1000_0000_01b3)
                .rotate_left(23);
        }
        let mut out = [0; 32];
        for (bytes, word) in out.chunks_exact_mut(8).zip(state) {
            bytes.copy_from_slice(&word.to_le_bytes());
        }
        out
    }

    #[test]
    fn a_run_keeps_nothing_of_the_run_before() {
        let seed = [5; SEED_SIZE];
        let mut one = Reference::new(&seed, mix);
        let first = one.run(1);
        let second = one.run(2);
        assert_ne!(first, second);
        // The same two, the other way round, and each on a new page.
        assert_eq!(one.run(1), first);
        assert_eq!(Reference::new(&seed, mix).run(2), second);
        assert_eq!(
            one.call(&[2, 1]),
            [second.0, second.1, first.0, first.1]
                .iter()
                .flat_map(|word| word.to_le_bytes())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn the_answer_depends_on_the_seed_the_input_and_the_hash() {
        let mut a = Reference::new(&[5; SEED_SIZE], mix);
        let mut b = Reference::new(&[6; SEED_SIZE], mix);
        let mut c = Reference::new(&[5; SEED_SIZE], |page: &[u8]| {
            let mut digest = mix(page);
            digest[0] ^= 1;
            digest
        });
        let answer = a.run(77);
        assert_ne!(answer, a.run(78));
        assert_ne!(answer, b.run(77));
        assert_ne!(answer, c.run(77));
    }
}

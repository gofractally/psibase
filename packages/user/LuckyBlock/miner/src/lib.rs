//! THE PAGE'S MINER: `minewasm`'s `/miner.wasm`, one instance in each
//! background thread of LuckyBlock's page.
//!
//! It does two things, and the page does the rest:
//!
//! 1. IT MAKES A ROUND'S PROGRAM from the round's seed ([`make`]), with
//!    the code the mining service makes it with on chain
//!    (`luckyblock-generator`). The page compares the program's SHA-256
//!    with what the round says, compiles it, and starts this module once
//!    more with the program's `run` and `output_hi` as its two imports.
//! 2. IT TRIES NONCES ([`search`]). For each: the input the round's
//!    program is given, the program's answer, and the try's digest, byte
//!    for byte as the service works them (`luckyblock_core::Ticket`). A
//!    digest with the round's difficulty in leading zero bits is a win.
//!
//! The module imports the round's two functions (`round.run`,
//! `round.output_hi`) and nothing else. An instance that only makes
//! programs is given two that are never called.
//!
//! NOTHING HERE DECIDES WHAT A WIN IS WORTH OR WHETHER IT IS TAKEN: the
//! service checks every win by calling the round's installed program.

use luckyblock_generator::{generate, SEED_SIZE};
use std::cell::RefCell;

/// A ticket: the round's seed (32), its difficulty (1), and the account
/// the tries are made for, as a number, least significant byte first (8).
pub const TICKET_BYTES: usize = 41;
/// What the message of a try's input, and of its digest, begins with.
pub const INPUT: &[u8] = b"luckyblock/share-input/v1\0";
pub const FINAL: &[u8] = b"luckyblock/share-final/v1\0";
/// The wins one [`search`] keeps: what one `submit` carries.
pub const MAX_WINS: usize = 16;
/// One result: the nonce, least significant byte first (8), and the digest (32).
pub const RESULT_BYTES: usize = 40;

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

/// One compression: the state after a block of 64 bytes.
fn compress(state: &mut [u32; 8], block: &[u8]) {
    let mut w = [0u32; 64];
    for (word, bytes) in w.iter_mut().zip(block.chunks_exact(4)) {
        *word = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ (!e & g);
        let t1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(K[i])
            .wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let t2 = s0.wrapping_add(maj);
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }
    for (word, add) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *word = word.wrapping_add(add);
    }
}

/// SHA-256. (A try's two messages are 75 and 91 bytes; the round's
/// program is what a try's time goes to, not this.)
pub fn sha256(message: &[u8]) -> [u8; 32] {
    let mut state = INIT;
    let mut blocks = message.chunks_exact(64);
    for block in &mut blocks {
        compress(&mut state, block);
    }
    // The rest, a one bit, zeros, and the length in bits: one block or two.
    let rest = blocks.remainder();
    let mut last = [0u8; 128];
    last[..rest.len()].copy_from_slice(rest);
    last[rest.len()] = 0x80;
    let end = if rest.len() < 56 { 64 } else { 128 };
    last[end - 8..end].copy_from_slice(&(message.len() as u64 * 8).to_be_bytes());
    for block in last[..end].chunks_exact(64) {
        compress(&mut state, block);
    }
    let mut digest = [0u8; 32];
    for (bytes, word) in digest.chunks_exact_mut(4).zip(state) {
        bytes.copy_from_slice(&word.to_be_bytes());
    }
    digest
}

/// The longest message of a try: the domain, the ticket, the nonce, and
/// the program's two words.
const MESSAGE: usize = 26 + TICKET_BYTES + 24;

fn message(domain: &[u8], ticket: &[u8; TICKET_BYTES], nonce: u64) -> ([u8; MESSAGE], usize) {
    let mut bytes = [0u8; MESSAGE];
    let mut at = 0;
    for part in [domain, ticket.as_slice(), nonce.to_le_bytes().as_slice()] {
        bytes[at..at + part.len()].copy_from_slice(part);
        at += part.len();
    }
    (bytes, at)
}

/// What the round's program is given for a nonce.
pub fn input_of(ticket: &[u8; TICKET_BYTES], nonce: u64) -> u64 {
    let (bytes, len) = message(INPUT, ticket, nonce);
    let digest = sha256(&bytes[..len]);
    u64::from_le_bytes(digest[24..].try_into().unwrap())
}

/// A try's digest, from what the program answered.
pub fn digest_of(ticket: &[u8; TICKET_BYTES], nonce: u64, low: u64, high: u64) -> [u8; 32] {
    let (mut bytes, len) = message(FINAL, ticket, nonce);
    bytes[len..len + 8].copy_from_slice(&low.to_le_bytes());
    bytes[len + 8..len + 16].copy_from_slice(&high.to_le_bytes());
    sha256(&bytes[..len + 16])
}

/// Whether a digest begins with `difficulty` zero bits.
pub fn wins(digest: &[u8; 32], difficulty: u8) -> bool {
    let whole = usize::from(difficulty / 8);
    let rest = difficulty % 8;
    whole <= 32
        && digest[..whole.min(32)].iter().all(|byte| *byte == 0)
        && (rest == 0 || (whole < 32 && digest[whole] >> (8 - rest) == 0))
}

/// What one [`search_with`] came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Results {
    /// The nonces tried.
    pub tried: u32,
    /// The wins kept, in the order found (which is ascending by nonce).
    pub found: u32,
    /// The smallest digest of the nonces tried and its nonce, then each
    /// win kept: [`RESULT_BYTES`] bytes each.
    pub bytes: [u8; RESULT_BYTES * (1 + MAX_WINS)],
}

impl Default for Results {
    fn default() -> Self {
        Results {
            tried: 0,
            found: 0,
            bytes: [0; RESULT_BYTES * (1 + MAX_WINS)],
        }
    }
}

fn put(results: &mut Results, at: usize, nonce: u64, digest: &[u8; 32]) {
    let entry = &mut results.bytes[at * RESULT_BYTES..(at + 1) * RESULT_BYTES];
    entry[..8].copy_from_slice(&nonce.to_le_bytes());
    entry[8..].copy_from_slice(digest);
}

/// Tries the nonces `first`, `first + 1`, ... with `round` as the round's
/// program: at most `tries` of them, stopping at the largest nonce there
/// is and when [`MAX_WINS`] wins are kept.
pub fn search_with(
    ticket: &[u8; TICKET_BYTES],
    first: u64,
    tries: u32,
    mut round: impl FnMut(u64) -> (u64, u64),
) -> Results {
    let mut results = Results::default();
    let difficulty = ticket[32];
    let mut best = ([0xff; 32], first);
    for nonce in (first..=u64::MAX).take(tries as usize) {
        let (low, high) = round(input_of(ticket, nonce));
        let digest = digest_of(ticket, nonce, low, high);
        results.tried += 1;
        if results.tried == 1 || digest < best.0 {
            best = (digest, nonce);
        }
        if wins(&digest, difficulty) {
            results.found += 1;
            let at = results.found as usize;
            put(&mut results, at, nonce, &digest);
            if at == MAX_WINS {
                break;
            }
        }
    }
    put(&mut results, 0, best.1, &best.0);
    results
}

// ------------------------------------------------------------ the page's side

#[derive(Default)]
struct Miner {
    seed: [u8; SEED_SIZE],
    program: Vec<u8>,
    ticket: Vec<u8>,
    results: Results,
}

thread_local! {
    static MINER: RefCell<Miner> = RefCell::new(Miner {
        ticket: vec![0; TICKET_BYTES],
        ..Miner::default()
    });
}

#[cfg(target_family = "wasm")]
#[link(wasm_import_module = "round")]
extern "C" {
    /// The round's program: `F(input)`'s low word, and the high word of
    /// the last run.
    fn run(input: u64) -> u64;
    fn output_hi() -> u64;
}

/// Where the page writes a round's seed (32 bytes) before [`make`].
#[no_mangle]
pub extern "C" fn seed() -> *mut u8 {
    MINER.with(|m| m.borrow_mut().seed.as_mut_ptr())
}

/// Makes the program of the round whose seed is at [`seed`]. Its length;
/// its bytes are at [`program`].
#[no_mangle]
pub extern "C" fn make() -> u32 {
    MINER.with(|m| {
        let mut m = m.borrow_mut();
        m.program = generate(&m.seed);
        m.program.len() as u32
    })
}

#[no_mangle]
pub extern "C" fn program() -> *const u8 {
    MINER.with(|m| m.borrow().program.as_ptr())
}

/// Where the page writes the ticket ([`TICKET_BYTES`] bytes) before [`search`].
#[no_mangle]
pub extern "C" fn ticket() -> *mut u8 {
    MINER.with(|m| m.borrow_mut().ticket.as_mut_ptr())
}

/// Tries at most `tries` nonces from `first` on with the round's program
/// this instance was started with. The nonces tried; the wins kept are
/// counted by [`found`] and written at [`results`].
#[cfg(target_family = "wasm")]
#[no_mangle]
pub extern "C" fn search(first: u64, tries: u32) -> u32 {
    MINER.with(|m| {
        let mut m = m.borrow_mut();
        let ticket: [u8; TICKET_BYTES] = m.ticket[..].try_into().unwrap();
        m.results = search_with(&ticket, first, tries, |input| unsafe {
            let low = run(input);
            (low, output_hi())
        });
        m.results.tried
    })
}

/// The wins the last [`search`] kept: at most [`MAX_WINS`].
#[no_mangle]
pub extern "C" fn found() -> u32 {
    MINER.with(|m| m.borrow().results.found)
}

/// The last [`search`]'s results: the smallest digest of the nonces tried
/// with its nonce, then each win kept, [`RESULT_BYTES`] bytes each.
#[no_mangle]
pub extern "C" fn results() -> *const u8 {
    MINER.with(|m| m.borrow().results.bytes.as_ptr())
}

#[cfg(test)]
mod tests {
    use super::*;
    use luckyblock_core::{weight, Ticket};
    use luckyblock_generator::reference::Reference;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[test]
    fn the_hash_is_sha_256() {
        assert_eq!(
            hex(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // Around each place the padding changes shape, against a second
        // message whose digest the standard gives (a million 'a').
        let million = vec![b'a'; 1_000_000];
        assert_eq!(
            hex(&sha256(&million)),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
        for len in [55, 56, 63, 64, 65, 119, 120, 127, 128] {
            let message = vec![0x5a; len];
            // The same hash, a block at a time by another road: the length
            // goes in the last eight bytes of a padded copy.
            let mut padded = message.clone();
            padded.push(0x80);
            while padded.len() % 64 != 56 {
                padded.push(0);
            }
            padded.extend_from_slice(&(len as u64 * 8).to_be_bytes());
            let mut state = INIT;
            for block in padded.chunks_exact(64) {
                compress(&mut state, block);
            }
            let by_hand: Vec<u8> = state.iter().flat_map(|word| word.to_be_bytes()).collect();
            assert_eq!(sha256(&message).to_vec(), by_hand, "{len}");
        }
    }

    fn ticket(difficulty: u8) -> Ticket {
        let mut seed = [0; 32];
        for (at, byte) in seed.iter_mut().enumerate() {
            *byte = (at as u8).wrapping_mul(37) ^ 0xc3;
        }
        Ticket {
            seed,
            difficulty,
            owner: 0x0123_4567_89ab_cdef,
        }
    }

    /// A stand-in for a round's program: cheap, and different for every input.
    fn stand_in(input: u64) -> (u64, u64) {
        let low = input.wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(23);
        (low, low ^ input.rotate_right(11))
    }

    #[test]
    fn a_try_is_worked_as_the_service_works_it() {
        let rules = ticket(9);
        let bytes = rules.bytes();
        assert_eq!(bytes.len(), TICKET_BYTES);
        assert_eq!(
            (INPUT, FINAL),
            (luckyblock_core::INPUT, luckyblock_core::FINAL)
        );
        for nonce in [0, 1, 2, 77, u64::from(u32::MAX), u64::MAX] {
            assert_eq!(input_of(&bytes, nonce), rules.input(nonce), "{nonce}");
            let (low, high) = stand_in(nonce);
            assert_eq!(
                digest_of(&bytes, nonce, low, high),
                rules.digest(nonce, low, high),
                "{nonce}"
            );
        }
    }

    #[test]
    fn a_win_is_what_the_rules_give_a_weight() {
        for difficulty in [0u8, 1, 4, 7, 8, 9, 12, 16, 31, 32, 33, 64] {
            // Digests on each side of the line, and far from it.
            let mut digests = vec![[0u8; 32], [0xff; 32]];
            for bit in 0..=usize::from(difficulty.min(250)) + 2 {
                let mut digest = [0u8; 32];
                digest[bit / 8] = 0x80 >> (bit % 8);
                digests.push(digest);
                let mut below = digest;
                for byte in below[bit / 8 + 1..].iter_mut() {
                    *byte = 0xff;
                }
                digests.push(below);
            }
            for digest in digests {
                assert_eq!(
                    wins(&digest, difficulty),
                    weight(&digest, difficulty) != 0,
                    "{difficulty} {}",
                    hex(&digest)
                );
            }
        }
    }

    #[test]
    fn a_search_keeps_the_wins_the_rules_find_and_the_smallest_digest() {
        let rules = ticket(6);
        let bytes = rules.bytes();
        let (first, tries) = (1_000u64, 2_000u32);
        let results = search_with(&bytes, first, tries, stand_in);
        // The same nonces by the rules.
        let all: Vec<(u64, [u8; 32])> = (first..first + u64::from(tries))
            .map(|nonce| {
                let (low, high) = stand_in(rules.input(nonce));
                (nonce, rules.digest(nonce, low, high))
            })
            .collect();
        let won: Vec<&(u64, [u8; 32])> = all
            .iter()
            .filter(|(_, digest)| weight(digest, rules.difficulty) != 0)
            .collect();
        // (One try in 64 wins: far more than sixteen in 2,000.)
        assert!(won.len() > MAX_WINS);
        assert_eq!(results.found as usize, MAX_WINS);
        // It stopped at the sixteenth win.
        let last = won[MAX_WINS - 1].0;
        assert_eq!(u64::from(results.tried), last - first + 1);
        let entry = |at: usize| {
            let bytes = &results.bytes[at * RESULT_BYTES..(at + 1) * RESULT_BYTES];
            (
                u64::from_le_bytes(bytes[..8].try_into().unwrap()),
                <[u8; 32]>::try_from(&bytes[8..]).unwrap(),
            )
        };
        for (at, win) in won.iter().take(MAX_WINS).enumerate() {
            assert_eq!(entry(at + 1), **win, "{at}");
        }
        let best = all[..results.tried as usize]
            .iter()
            .min_by_key(|(_, digest)| *digest)
            .unwrap();
        assert_eq!(entry(0), *best);

        // Nothing wins: every nonce is tried, and the smallest digest is said.
        let hard = ticket(40).bytes();
        let results = search_with(&hard, 5, 300, stand_in);
        assert_eq!((results.tried, results.found), (300, 0));
        // The nonces end at the largest there is.
        let results = search_with(&hard, u64::MAX - 2, 300, stand_in);
        assert_eq!(results.tried, 3);
        let none = search_with(&hard, 0, 0, stand_in);
        assert_eq!((none.tried, none.found), (0, 0));
    }

    #[test]
    fn a_win_found_with_the_rounds_own_sum_is_a_win_by_the_rules() {
        // The round's function itself (the reference the program is held
        // to), with this module's hash as its hash.
        let rules = ticket(3);
        let mut round = Reference::new(&rules.seed, sha256);
        let results = search_with(&rules.bytes(), 0, 64, |input| round.run(input));
        assert!(results.found > 0);
        let mut again = Reference::new(&rules.seed, sha256);
        for at in 1..=results.found as usize {
            let entry = &results.bytes[at * RESULT_BYTES..(at + 1) * RESULT_BYTES];
            let nonce = u64::from_le_bytes(entry[..8].try_into().unwrap());
            let (low, high) = again.run(rules.input(nonce));
            let digest = rules.digest(nonce, low, high);
            assert_eq!(&entry[8..], &digest);
            assert_ne!(weight(&digest, rules.difficulty), 0);
        }
    }

    #[test]
    fn the_program_made_is_the_generators() {
        let seed_bytes = ticket(1).seed;
        unsafe { std::slice::from_raw_parts_mut(seed(), SEED_SIZE) }.copy_from_slice(&seed_bytes);
        let len = make() as usize;
        let made = unsafe { std::slice::from_raw_parts(program(), len) };
        assert_eq!(made, generate(&seed_bytes).as_slice());
    }
}

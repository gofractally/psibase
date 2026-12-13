//! THE PAGE'S MINER (gofractally/psibase#2506; psi.md "Mining in the
//! browser"): the double SHA-256 of an 80-byte header for a run of
//! nonces, compared with a target. One instance in each background
//! thread of the page.
//!
//! Everything in a header but its time (bytes 68..72) and nonce (76..80)
//! is fixed for a commitment, and both lie in the header's second
//! 64-byte block: THE STATE AFTER THE FIRST BLOCK IS COMPUTED ONCE
//! ([`prepare`]) and each nonce costs two compressions, not three.
//!
//! The module imports nothing. The page writes the header (80 bytes) and
//! the target (32 bytes, most significant first) at [`buffer`], calls
//! [`prepare`], then [`scan`] for runs of nonces.
#![cfg_attr(target_family = "wasm", no_std)]

#[cfg(target_family = "wasm")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}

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

/// One compression: the state after `block` (16 big-endian words).
#[inline(always)]
pub fn compress(state: &[u32; 8], block: &[u32; 16]) -> [u32; 8] {
    let mut w = [0u32; 64];
    w[..16].copy_from_slice(block);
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
    let s = state;
    [
        s[0].wrapping_add(a),
        s[1].wrapping_add(b),
        s[2].wrapping_add(c),
        s[3].wrapping_add(d),
        s[4].wrapping_add(e),
        s[5].wrapping_add(f),
        s[6].wrapping_add(g),
        s[7].wrapping_add(h),
    ]
}

/// A header and a target, ready for nonces.
#[derive(Clone, Copy)]
pub struct Work {
    /// The state after the header's first 64 bytes.
    pub mid: [u32; 8],
    /// The header's bytes 64..76 as three big-endian words: the end of
    /// the merkle root, the time, the bits.
    pub tail: [u32; 3],
    /// The target as eight words, most significant first.
    pub target: [u32; 8],
}

fn be(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

impl Work {
    pub fn new(header: &[u8; 80], target: &[u8; 32]) -> Work {
        let mut first = [0u32; 16];
        for (i, word) in first.iter_mut().enumerate() {
            *word = be(header, 4 * i);
        }
        let mut t = [0u32; 8];
        for (i, word) in t.iter_mut().enumerate() {
            *word = be(target, 4 * i);
        }
        Work {
            mid: compress(&INIT, &first),
            tail: [be(header, 64), be(header, 68), be(header, 72)],
            target: t,
        }
    }

    /// Whether the header with this nonce (as the number the header's
    /// last four bytes are, little-endian) meets the target.
    #[inline(always)]
    pub fn meets(&self, nonce: u32) -> bool {
        // The second block: 16 bytes of header, the padding, the length (640 bits).
        let mut second = [0u32; 16];
        second[0] = self.tail[0];
        second[1] = self.tail[1];
        second[2] = self.tail[2];
        second[3] = nonce.swap_bytes();
        second[4] = 0x8000_0000;
        second[15] = 640;
        let first_hash = compress(&self.mid, &second);
        // The hash of that hash: 32 bytes, the padding, the length (256 bits).
        let mut third = [0u32; 16];
        third[..8].copy_from_slice(&first_hash);
        third[8] = 0x8000_0000;
        third[15] = 256;
        let hash = compress(&INIT, &third);
        // The hash is a number whose LAST byte is the most significant:
        // its words from the last to the first, each byte-swapped.
        for i in 0..8 {
            let word = hash[7 - i].swap_bytes();
            if word != self.target[i] {
                return word < self.target[i];
            }
        }
        true
    }

    /// The first nonce from `start` on, of `count`, that meets the
    /// target; or nothing. The nonces wrap past 2^32.
    pub fn scan(&self, start: u32, count: u32) -> Option<u32> {
        let mut nonce = start;
        for _ in 0..count {
            if self.meets(nonce) {
                return Some(nonce);
            }
            nonce = nonce.wrapping_add(1);
        }
        None
    }
}

// ---------------------------------------------------------------------
// The module's face to the page.

static mut BUFFER: [u8; 112] = [0; 112];
static mut WORK: Work = Work {
    mid: [0; 8],
    tail: [0; 3],
    target: [0; 8],
};

/// Where the page writes the header (80 bytes) and then the target (32
/// bytes, most significant first).
#[no_mangle]
pub extern "C" fn buffer() -> *mut u8 {
    core::ptr::addr_of_mut!(BUFFER) as *mut u8
}

/// Takes the header and the target at [`buffer`].
#[no_mangle]
pub extern "C" fn prepare() {
    // SAFETY: one thread; the page calls nothing else meanwhile.
    unsafe {
        let bytes = &*core::ptr::addr_of!(BUFFER);
        let header: &[u8; 80] = bytes[..80].try_into().unwrap_unchecked();
        let target: &[u8; 32] = bytes[80..].try_into().unwrap_unchecked();
        *core::ptr::addr_of_mut!(WORK) = Work::new(header, target);
    }
}

/// Tries `count` nonces from `start`. Answers the nonce that meets the
/// target, or -1.
#[no_mangle]
pub extern "C" fn scan(start: u32, count: u32) -> i64 {
    // SAFETY: as `prepare`.
    let work = unsafe { *core::ptr::addr_of!(WORK) };
    work.scan(start, count).map_or(-1, i64::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mining_core::{meets, sha256, sha256d};

    fn header(seed: u8) -> [u8; 80] {
        let mut h = [0u8; 80];
        for (i, b) in h.iter_mut().enumerate() {
            *b = (i as u8).wrapping_mul(31).wrapping_add(seed);
        }
        h
    }

    #[test]
    fn one_compression_is_sha256() {
        // "abc": one block.
        let mut block = [0u32; 16];
        block[0] = 0x61626380;
        block[15] = 24;
        let state = compress(&INIT, &block);
        let bytes: Vec<u8> = state.iter().flat_map(|w| w.to_be_bytes()).collect();
        assert_eq!(bytes, sha256(b"abc"));
    }

    #[test]
    fn every_nonce_agrees_with_the_services_own_check() {
        // A target one hash in 64 meets: over 5000 nonces and three
        // headers, the miner says "meets" exactly where the double hash
        // the service computes is at most the target.
        let mut target = [0xffu8; 32];
        target[0] = 0x03;
        let mut found = 0;
        for seed in 0..3u8 {
            let mut h = header(seed);
            let work = Work::new(&h, &target);
            for nonce in
                (0..5000u32).map(|n| n.wrapping_mul(0x9e37_79b9).wrapping_add(u32::from(seed)))
            {
                h[76..].copy_from_slice(&nonce.to_le_bytes());
                let expect = meets(&sha256d(&h), &target);
                assert_eq!(work.meets(nonce), expect, "seed {seed} nonce {nonce}");
                found += u32::from(expect);
            }
        }
        assert!((150..330).contains(&found), "{found} of 15000 at one in 64");
    }

    #[test]
    fn the_comparison_is_exact_at_the_target() {
        // The target set to a header's own hash, as a number: met; one less: not.
        let h = header(9);
        let mut as_number = sha256d(&h);
        as_number.reverse();
        let nonce = u32::from_le_bytes(h[76..].try_into().unwrap());
        assert!(Work::new(&h, &as_number).meets(nonce));
        let mut less = as_number;
        for byte in less.iter_mut().rev() {
            let (v, borrow) = byte.overflowing_sub(1);
            *byte = v;
            if !borrow {
                break;
            }
        }
        assert!(!Work::new(&h, &less).meets(nonce));
        assert!(Work::new(&h, &[0xff; 32]).meets(nonce));
        assert!(!Work::new(&h, &[0; 32]).meets(nonce));
    }

    #[test]
    fn scan_through_the_modules_face() {
        let mut target = [0xffu8; 32];
        target[0] = 0;
        target[1] = 0x3f;
        let mut h = header(4);
        unsafe {
            let at = buffer();
            core::ptr::copy_nonoverlapping(h.as_ptr(), at, 80);
            core::ptr::copy_nonoverlapping(target.as_ptr(), at.add(80), 32);
        }
        prepare();
        let nonce = scan(0xffff_ff00, 200_000);
        assert!(nonce >= 0, "one in 1024 over 200000 nonces");
        h[76..].copy_from_slice(&(nonce as u32).to_le_bytes());
        assert!(meets(&sha256d(&h), &target));
        // It is the FIRST from the start (the run wraps past 2^32).
        let before = (nonce as u32).wrapping_sub(0xffff_ff00);
        assert_eq!(Work::new(&h, &target).scan(0xffff_ff00, before), None);
        assert_eq!(scan(nonce as u32 + 1, 0), -1);
    }
}

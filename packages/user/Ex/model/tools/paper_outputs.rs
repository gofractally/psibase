//! Writes `vectors/clock-functions.txt`: the outputs of the PAPER MODEL's own
//! `dirfee.rs` (with its `wide.rs`), compiled as it is and included by path.
//! Not part of the crate (cargo does not build this folder); it has no
//! dependency. The two paths below are relative to this file: they expect the paper
//! model's checkout, named `exchange-model`, beside this repository's checkout. Then:
//!
//!     rustc --edition 2021 -C opt-level=2 -C overflow-checks=on -o <somewhere>/paper-outputs tools/paper_outputs.rs
//!     <somewhere>/paper-outputs > ../vectors/clock-functions.txt
//!
//! `tests/clock.rs` then recomputes every line with the port in `src/clock.rs`.

#![allow(dead_code)]
#[path = "../../../../../../exchange-model/packages/user/Exchange/margin-model/src/dirfee.rs"]
mod dirfee;
#[path = "../../../../../../exchange-model/packages/user/Exchange/margin-model/src/wide.rs"]
mod wide;
use dirfee::*;

struct Digest(u64);
impl Digest {
    fn new() -> Digest {
        Digest(0xcbf29ce484222325)
    }
    fn line(&mut self, s: &str) {
        for b in s.bytes().chain(std::iter::once(b'\n')) {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(0x100000001b3);
        }
    }
}

fn main() {
    println!(
        "# The outputs of the PAPER MODEL's own functions, from its own source compiled as it is:"
    );
    println!("# exchange-model/packages/user/Exchange/margin-model/src/dirfee.rs (log2_q32, exp2_q32, exp2_int, decay,");
    println!("# pow_q64, ema) with src/wide.rs (isqrt). Written 2026-12-18 by a scratch program that includes the two");
    println!("# files by path; never typed. model/tests/clock.rs compares the port in model/src/clock.rs with every line;");
    println!("# another build of the service runs its own functions over the same inputs and compares the same lines.");
    println!("# A digest is FNV-1a 64 over the lines named, each ending in a newline.");
    println!("#");
    println!("# 1. The inputs of the paper model's own test `logs_and_powers_against_floats`: its xorshift stream from");
    println!("#    0x9e3779b97f4a7c15, 20,000 rounds, each giving v (for log2_q32) and e (for exp2_q32, exp2_int).");
    println!("#    Digest lines: `v log2_q32(v)`; `e m whole`; `e exp2_int(e, 2^64-1)`. A sample every 100th round:");
    println!("#    sample <round> <v> <log2_q32(v)> <e> <m> <whole> <exp2_int(e, 2^64-1)>");
    let mut s = 0x9e3779b97f4a7c15u64;
    let (mut d1, mut d2, mut d3) = (Digest::new(), Digest::new(), Digest::new());
    let mut samples = vec![];
    for i in 0..20_000 {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        let v = (s >> (s % 60)) as u128 + 1;
        let l = log2_q32(v);
        let e = (s % (40u64 << 32)) as i128 - (8i128 << 32);
        let (m, w) = exp2_q32(e);
        let x = exp2_int(e, u64::MAX as u128);
        d1.line(&format!("{v} {l}"));
        d2.line(&format!("{e} {m} {w}"));
        d3.line(&format!("{e} {x}"));
        if i % 100 == 0 {
            samples.push(format!("sample {i} {v} {l} {e} {m} {w} {x}"));
        }
    }
    println!("stream log2 {}", d1.0);
    println!("stream exp2 {}", d2.0);
    println!("stream exp2int {}", d3.0);
    for l in samples {
        println!("{l}");
    }
    println!("#");
    println!("# 2. Its exact checks at whole powers, n = 0..99: whole <n> <log2_q32(2^n)> <exp2_int(n << 32, 2^128-1)>");
    for n in 0..100u32 {
        println!(
            "whole {n} {} {}",
            log2_q32(1u128 << n),
            exp2_int((n as i128) << 32, u128::MAX)
        );
    }
    println!("#");
    println!("# 3. Its windows and gaps (w in 1, 2, 60, 3600, 86400, 2^40; n in 0, 1, 2, 7, 1000, 123456), and the");
    println!("#    exchange's own window 600 with gaps 1, 600 and a year: pow <w> <n> <decay(w)> <pow_q64(decay(w), n)>");
    for w in [1u64, 2, 60, 3600, 86_400, 1 << 40] {
        let g = decay(w);
        for n in [0u64, 1, 2, 7, 1000, 123_456] {
            println!("pow {w} {n} {g} {}", pow_q64(g, n));
        }
    }
    for n in [1u64, 600, 31_536_000] {
        println!("pow 600 {n} {} {}", decay(600), pow_q64(decay(600), n));
    }
    println!("#");
    println!("# 4. NOT the paper model's inputs (it has no test of these): exp2_int past 2^62 and its clamp, and ema as");
    println!("#    its model.rs:846 uses it. A stream of our own (xorshift64* from 0x2545F4914F6CDD1D, 20,000 rounds):");
    println!("#    digest lines `e max exp2_int(e, max)` and `avg to factor ema(avg, to, factor)`; a sample every 250th:");
    println!(
        "#    big <round> <e> <max> <exp2_int(e, max)>     ema <round> <avg> <to> <factor> <ema>"
    );
    let mut r = 0x2545F4914F6CDD1Du64;
    let mut next = || {
        r ^= r >> 12;
        r ^= r << 25;
        r ^= r >> 27;
        r.wrapping_mul(0x2545_F491_4F6C_DD1D)
    };
    let (mut d4, mut d5) = (Digest::new(), Digest::new());
    let mut samples = vec![];
    for i in 0..20_000 {
        let e = (next() % (140u64 << 32)) as i128 - (4i128 << 32);
        let max = if next() % 2 == 0 {
            u64::MAX as u128
        } else {
            u128::MAX
        };
        let x = exp2_int(e, max);
        d4.line(&format!("{e} {max} {x}"));
        // Averages are log2 prices in Q48, within 2^55 either way.
        let avg = (next() % (1u64 << 56)) as i64 - (1i64 << 55);
        let to = if next() % 4 == 0 {
            avg + (next() % 2001) as i64 - 1000
        } else {
            (next() % (1u64 << 56)) as i64 - (1i64 << 55)
        };
        let w = [1u64, 2, 60, 600, 3600, 86_400][(next() % 6) as usize];
        let n = [0u64, 1, 2, 7, 600, 1000, 86_400, 31_536_000][(next() % 8) as usize];
        let factor = pow_q64(decay(w), n);
        let a = ema(avg, to, factor);
        d5.line(&format!("{avg} {to} {factor} {a}"));
        if i % 250 == 0 {
            samples.push(format!("big {i} {e} {max} {x}"));
            samples.push(format!("ema {i} {avg} {to} {factor} {a}"));
        }
    }
    println!("stream big {}", d4.0);
    println!("stream ema {}", d5.0);
    for l in samples {
        println!("{l}");
    }
    println!("#");
    println!("# 5. NOT the paper model's inputs: the edges. Around every power of two, and the largest values:");
    println!("#    edge log2 <v> <log2_q32(v)>; around the whole parts where exp2_int changes its way, under both");
    println!("#    limits: edge exp2 <e> <max> <exp2_int(e, max)>; windows whose 2^64 / w does not divide evenly");
    println!("#    (9, 18 and 27 leave more than half): edge pow <w> <n> <decay(w)> <pow_q64(decay(w), n)>");
    for k in [1u32, 2, 3, 31, 32, 33, 62, 63, 64, 65, 100, 126, 127] {
        for v in [(1u128 << k) - 1, 1u128 << k, (1u128 << k) + 1] {
            println!("edge log2 {v} {}", log2_q32(v));
        }
    }
    for v in [
        3u128,
        5,
        10,
        100,
        1_000_000,
        u64::MAX as u128,
        u128::MAX,
        13043817825332782212,
        13043817825332782213,
    ] {
        println!("edge log2 {v} {}", log2_q32(v));
    }
    for whole in [
        -2i128, -1, 0, 1, 61, 62, 63, 64, 65, 125, 126, 127, 128, 200,
    ] {
        for e in [
            (whole << 32) - 1,
            whole << 32,
            (whole << 32) + 1,
            (whole << 32) + 0x8000_0000,
            (whole << 32) + 0xFFFF_FFFF,
        ] {
            for max in [u64::MAX as u128, u128::MAX] {
                println!("edge exp2 {e} {max} {}", exp2_int(e, max));
            }
        }
    }
    for w in [3u64, 7, 9, 18, 27, 599, 601, 86_399] {
        for n in [1u64, 2, 3, 600, 86_400] {
            println!("edge pow {w} {n} {} {}", decay(w), pow_q64(decay(w), n));
        }
    }
}

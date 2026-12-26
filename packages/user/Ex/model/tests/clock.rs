//! The port of the paper model's `dirfee.rs` (src/clock.rs) against the
//! paper model's own outputs on its own inputs: every line and every digest
//! of `vectors/clock-functions.txt`, which a program that includes the paper
//! model's source by path wrote. Nothing here is typed from the port.

mod common;
use ex_model::clock::{
    decay, ema, exp2_int, exp2_q32, log2_q32, pow_q64, rate, schedule, slow_after, slow_at, stops,
    surcharge, Schedule,
};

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

/// The lines of the table as THIS crate's functions give them, in the
/// table's order (the comment lines left out).
fn ours() -> Vec<String> {
    let mut out = vec![];
    // 1. The paper model's test `logs_and_powers_against_floats`: its stream.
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
    out.push(format!("stream log2 {}", d1.0));
    out.push(format!("stream exp2 {}", d2.0));
    out.push(format!("stream exp2int {}", d3.0));
    out.extend(samples);
    // 2. Its exact checks at whole powers.
    for n in 0..100u32 {
        out.push(format!(
            "whole {n} {} {}",
            log2_q32(1u128 << n),
            exp2_int((n as i128) << 32, u128::MAX)
        ));
    }
    // 3. Its windows and gaps, and the exchange's own window.
    for w in [1u64, 2, 60, 3600, 86_400, 1 << 40] {
        let g = decay(w);
        for n in [0u64, 1, 2, 7, 1000, 123_456] {
            out.push(format!("pow {w} {n} {g} {}", pow_q64(g, n)));
        }
    }
    for n in [1u64, 600, 31_536_000] {
        out.push(format!(
            "pow 600 {n} {} {}",
            decay(600),
            pow_q64(decay(600), n)
        ));
    }
    // 4. Not the paper model's inputs: exp2_int past 2^62 and `ema`.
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
    out.push(format!("stream big {}", d4.0));
    out.push(format!("stream ema {}", d5.0));
    out.extend(samples);
    // 5. The edges (ours): around the powers of two, around the whole parts
    // where exp2_int changes its way, windows that 2^64 does not divide by.
    for k in [1u32, 2, 3, 31, 32, 33, 62, 63, 64, 65, 100, 126, 127] {
        for v in [(1u128 << k) - 1, 1u128 << k, (1u128 << k) + 1] {
            out.push(format!("edge log2 {v} {}", log2_q32(v)));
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
        out.push(format!("edge log2 {v} {}", log2_q32(v)));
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
                out.push(format!("edge exp2 {e} {max} {}", exp2_int(e, max)));
            }
        }
    }
    for w in [3u64, 7, 9, 18, 27, 599, 601, 86_399] {
        for n in [1u64, 2, 3, 600, 86_400] {
            out.push(format!(
                "edge pow {w} {n} {} {}",
                decay(w),
                pow_q64(decay(w), n)
            ));
        }
    }
    out
}

/// Every line of the paper model's table, in order: 100,000 inputs under
/// the five digests, the sampled rounds, the whole powers, the powers and
/// the edges.
#[test]
fn the_port_gives_the_paper_models_outputs_on_its_own_inputs() {
    let text = std::fs::read_to_string(common::dir().join("clock-functions.txt"))
        .expect("vectors/clock-functions.txt");
    let theirs: Vec<&str> = text
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .collect();
    let ours = ours();
    for (i, (a, b)) in theirs.iter().zip(ours.iter()).enumerate() {
        assert_eq!(
            a, b,
            "line {i} of the table: the paper model's, then the port's"
        );
    }
    assert_eq!(
        theirs.len(),
        ours.len(),
        "the table and the port's run differ in length"
    );
    assert!(
        theirs.iter().filter(|l| l.starts_with("stream ")).count() == 5 && theirs.len() > 730,
        "the table was cut short: {} lines",
        theirs.len()
    );
}

/// Typed, and worked out outside the port: C2's figures of the usual pool.
/// log2(100) = 6.643856189774724..., times 2^32 = 28,535,145,055.26: the
/// average at `createMarket` is 28,535,145,055 << 16.
#[test]
fn the_average_of_the_usual_pool_and_its_steps() {
    // The paper model's logarithm is within one unit of the last place.
    assert!(
        (log2_q32(100) - 28_535_145_055).abs() <= 1,
        "{}",
        log2_q32(100)
    );
    assert_eq!(
        slow_at(1_000_000_000, 100_000_000_000),
        28_535_145_055i64 << 16
    );
    assert_eq!(
        slow_at(1_000_000_000, 100_000_000_000),
        1_870_079_266_324_480
    );
    // Against floats, to the last digits a double holds: a pool that moved
    // to price 105 pulls an average of 100 by 1 - (1 - 1/600)^dt of the way
    // (the paper model's `decay`: a 600th of the distance a second).
    let (from, to) = (
        slow_at(1_000_000_000, 100_000_000_000),
        slow_at(1_000_000_000, 105_000_000_000),
    );
    for dt in [1u32, 10, 600, 6000] {
        let got = slow_after(from, 1_000_000_000, 105_000_000_000, 600, dt);
        let want =
            from as f64 + (to - from) as f64 * (1.0 - (1.0 - 1.0 / 600.0f64).powi(dt as i32));
        assert!(
            (got as f64 - want).abs() < (to - from) as f64 * 1e-9 + 2.0,
            "dt {dt}: {got} against {want}"
        );
        assert!(got > from && got <= to);
    }
    // No time, no step; a year, the pool's own.
    assert_eq!(
        slow_after(from, 1_000_000_000, 105_000_000_000, 600, 0),
        from
    );
    assert_eq!(
        slow_after(from, 1_000_000_000, 105_000_000_000, 600, 31_536_000),
        to
    );
}

/// 9b's limit in the tested form, on the tested model's own figures (its vectors
/// `tested-limit-buy` and `tested-limit-sell`, step 0; CONTRACT-NOTES.md, 19 Dec 23:57, B):
/// the first pool of the tested streams, 1,000,000,000 base and 150,000,000,000 quote, at
/// its own average and the tested 50,000. A sell's pool leg stops with 1,025,313,763 base
/// in the pool, a buy's with 153,797,064,531 quote. Twice as far (BandTwice's reading), and
/// at 0 the reserves at the average's own price (the logarithm and the power round down).
#[test]
fn the_limit_is_the_tested_reserve() {
    let (x, y) = (1_000_000_000u64, 150_000_000_000u64);
    let k = x as u128 * y as u128;
    assert_eq!(
        stops(k, slow_at(x, y), 50_000),
        [1_025_313_763, 153_797_064_531]
    );
    assert_eq!(
        stops(k, slow_at(x, y), 100_000),
        [1_051_268_313, 157_690_247_062]
    );
    assert_eq!(stops(k, slow_at(x, y), 0), [999_999_999, 149_999_999_994]);
    // The usual pool of this model's vectors, 1,000,000,000 base and 100,000,000,000 quote.
    let (x, y) = (1_000_000_000u64, 100_000_000_000u64);
    assert_eq!(
        stops(x as u128 * y as u128, slow_at(x, y), 50_000),
        [1_025_313_763, 102_531_376_354]
    );
}

/// THE SURCHARGE AND THE BANDS, figure for figure (the judge holds the same functions to the
/// tested model's own schedule on its own pool, average and deviation).
#[test]
fn the_surcharge_grows_by_bands_to_its_cap() {
    let by = |outer| surcharge(1_000, outer, 30_000);
    assert_eq!(
        [1, 4, 5, 6, 7, 8, 12, 16, 20, 23, 24, 200].map(by),
        [0, 0, 189, 414, 681, 1_000, 3_000, 7_000, 15_000, 25_908, 30_000, 30_000]
    );
    // Fee and surcharge together, under the cap; under a cap that is under the fee, the fee
    // (until 22 Dec, 17:12 the cap: 2,000; `no_band_pays_less_than_the_markets_fee` below).
    assert_eq!(
        [
            rate(1_000, 4, 30_000),
            rate(1_000, 8, 30_000),
            rate(1_000, 24, 30_000),
            rate(3_000, 1, 2_000),
            rate(400_000, 9, 900_000)
        ],
        [1_000, 2_000, 30_000, 3_000, 500_000]
    );
    // The usual pool at its average, one deviation at its floor (2,500 * 6,196), a buy.
    let (x, y) = (1_000_000_000u64, 100_000_000_000u64);
    let k = x as u128 * y as u128;
    let sc = schedule(k, slow_at(x, y), 15_490_000, (1_000, 30_000, 50_000), false);
    // No surcharge within one deviation of the average (0.125% of the reserve); the cap is
    // reached 5.75 deviations out, 0.72% of the reserve; the stop lies beyond.
    assert_eq!(
        (
            sc.bands.len(),
            sc.bands[1],
            sc.bands[2],
            sc.bands[20],
            sc.stop
        ),
        (
            21,
            (100_125_071_528, 1_189),
            (100_156_363_845, 1_414),
            (100_721_300_879, 30_000),
            Some(102_531_376_354)
        )
    );
    assert_eq!(sc.at(sc.bands[1].0 - 1), (1_000, Some(sc.bands[1].0)));
    assert_eq!(sc.at(sc.bands[1].0), (sc.bands[1].1, Some(sc.bands[2].0)));
    assert_eq!(sc.at(u64::MAX), (30_000, None));
    // A sell: the same bands over the base reserve.
    let sell = schedule(k, slow_at(x, y), 15_490_000, (1_000, 30_000, 0), true);
    assert_eq!((sell.bands[1], sell.stop), ((1_001_250_715, 1_189), None));
    assert_eq!(Schedule::flat(1_000).at(7), (1_000, None));
}

/// THE MARKET'S FEE IS THE LEAST A BAND PAYS (the owner, 22 Dec, 17:12: "a trade never pays
/// less than the market's fee. Wherever the fee is under the cap this is the same as
/// tested."): the larger of the fee and (fee plus surcharge, held to the cap). These are the
/// functions the service's action and the query service's quote lay their bands out with.
/// Planted by hand in `src/clock.rs` (the least taken out; the larger of the fee and the
/// cap in its place): CONTRACT-NOTES.md, the section of 22 Dec, 17:12, has each red line.
#[test]
fn no_band_pays_less_than_the_markets_fee() {
    // A fee of 5% under the default cap of 3%: the fee in every band, near and far (the
    // tested figure alone was the cap, 30,000, in each of them).
    assert_eq!(
        [1, 4, 5, 8, 24, 200].map(|outer| rate(50_000, outer, 30_000)),
        [50_000; 6]
    );
    // A cap set to nothing, or anywhere under the fee: the fee (the tested figure alone was
    // 0, and 400).
    assert_eq!(
        [1, 5, 24].map(|outer| (rate(1_000, outer, 0), rate(1_000, outer, 400))),
        [(1_000, 1_000); 3]
    );
    // A fee AT the cap pays the cap, which is the fee: no band can pay more.
    assert_eq!(
        [1, 5, 24].map(|outer| rate(30_000, outer, 30_000)),
        [30_000; 3]
    );
    // A fee one under the cap is the tested figure: the fee, then the cap as soon as a band
    // has any surcharge (29,999 * 0.1892 = 5,676 over the fee in the fifth band).
    assert_eq!(
        [1, 4, 5, 24].map(|outer| rate(29_999, outer, 30_000)),
        [29_999, 29_999, 30_000, 30_000]
    );
    // The bands of such a market are the fee alone at every reserve, on both sides; the
    // speed limit's stop is where it was.
    let (x, y) = (1_000_000_000u64, 100_000_000_000u64);
    let k = x as u128 * y as u128;
    for base_in in [false, true] {
        let sc = schedule(k, slow_at(x, y), 15_490_000, (50_000, 30_000, 0), base_in);
        assert_eq!(sc.bands, vec![(0, 50_000)], "fee over the cap");
        let sc = schedule(k, slow_at(x, y), 15_490_000, (1_000, 0, 0), base_in);
        assert_eq!(sc.bands, vec![(0, 1_000)], "no cap at all");
    }
    let sc = schedule(
        k,
        slow_at(x, y),
        15_490_000,
        (50_000, 30_000, 50_000),
        false,
    );
    assert_eq!(sc.stop, Some(102_531_376_354));
}

/// Part 1 (d): THE GRID. Within 1% of the average a price may use all ten bits of its
/// mantissa; one fewer for each doubling of the distance; never under four.
#[test]
fn the_grid_is_coarser_far_from_the_average() {
    use ex_model::clock::{grid_bits, on_grid, slow_price_q48};
    use ex_model::math::Price;
    let slow = slow_at(1_000_000_000, 100_000_000_000);
    // The average as a price with 48 binary places: 100, to the port's last places.
    let s = slow_price_q48(slow);
    assert!(s.abs_diff(100 << 48) < 1 << 26, "{s}");
    let at = |m: u16, x: i8| grid_bits(Price { m, x }, slow);
    // m / 8: 100.125 (0.125% away), 101.5, 103, 105.5, 110, 120.
    assert_eq!(
        [801, 812, 824, 844, 880, 960].map(|m| at(m, -3)),
        [10, 9, 8, 7, 6, 5]
    );
    // 140 and 400: never under four.
    assert_eq!([at(560, -2), at(800, -1)], [4, 4]);
    // Under the average the distance is a part of the average too: 94.5 and 50.
    assert_eq!([at(756, -3), at(800, -4)], [7, 4]);
    // On the grid: the mantissa's last 10 - bits bits are zero.
    let on = |m: u16, bits| on_grid(Price { m, x: -3 }, bits);
    assert!(on(801, 10) && !on(801, 9));
    assert!(!on(844, 7) && on(844, 8) && on(848, 7));
}

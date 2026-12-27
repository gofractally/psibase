//! The rule through the crate's public calls: the figures it was given
//! with, what must hold whatever is bought and whenever, and every
//! refusal. The exact numbers of each call are the shared vectors'
//! (`vectors.rs`).

use psibase_name_price::*;

const S: Settings = DEFAULT_SETTINGS;
const DAY: u64 = 86_400;
const WEEK: u64 = 7 * DAY;
/// One token of 4 decimal places.
const T: u64 = 10_000;

/// A token of 6 decimal places, five bands, another trigger, step and
/// gift, other powers of the letters' part.
const SIX_PLACES: Settings = Settings {
    rule: Rule {
        shared_from: 5,
        likeliness_power: 2,
        length_power: 2,
    },
    base: 1_000_000,
    bands: &[
        BandSettings {
            period: 30 * 86_400,
            target: 3,
            start: 50_000_000_000,
        },
        BandSettings {
            period: 7 * 86_400,
            target: 10,
            start: 6_000_000_000,
        },
        BandSettings {
            period: 86_400,
            target: 50,
            start: 400_000_000,
        },
        BandSettings {
            period: 86_400,
            target: 400,
            start: 20_000_000,
        },
        BandSettings {
            period: 3_600,
            target: 1_000,
            start: 3_000_000,
        },
    ],
    trigger: (3, 2),
    step: (3, 2),
    gift_times: 10,
};

/// The largest pairs a setting holds: a correction moves a price by 1/254.
const SMALL_STEPS: Settings = Settings {
    rule: Rule {
        shared_from: 3,
        likeliness_power: 1,
        length_power: 0,
    },
    base: 7,
    bands: &[
        BandSettings {
            period: 10,
            target: 5,
            start: 1_000,
        },
        BandSettings {
            period: 7,
            target: 3,
            start: 500,
        },
        BandSettings {
            period: 3,
            target: 2_000,
            start: 70_000,
        },
    ],
    trigger: (255, 254),
    step: (255, 254),
    gift_times: 255,
};

/// Every name in one band, in the smallest numbers there are.
const ONE_BAND: Settings = Settings {
    rule: Rule {
        shared_from: 1,
        ..DEFAULT_RULE
    },
    base: 1,
    bands: &[BandSettings {
        period: 1,
        target: 1,
        start: 1,
    }],
    trigger: (2, 1),
    step: (2, 1),
    gift_times: 1,
};

/// A step of 1: no correction moves a price.
const NO_STEP: Settings = Settings { step: (1, 1), ..S };

const ALL: [Settings; 5] = [S, SIX_PLACES, SMALL_STEPS, ONE_BAND, NO_STEP];

/// A band as it opens at `now`.
fn opened(settings: &Settings, band: usize, now: u32) -> Row {
    Row {
        began: now,
        sold: 0,
        price: settings.bands[band - 1].start,
    }
}

/// A name of the band, whatever its letters add.
fn a_name(band: usize) -> String {
    "a".repeat(band)
}

/// The band's standing price at `now`.
fn standing(settings: &Settings, band: usize, row: Row, now: u64) -> u64 {
    band_price(settings, band as u8, row, now, Place::Plain).unwrap()
}

/// The band's lowest price: what a row that holds 0 stands at.
fn lowest(settings: &Settings, band: usize) -> u64 {
    let nothing = Row {
        began: 0,
        sold: 0,
        price: 0,
    };
    standing(settings, band, nothing, 0)
}

/// Whether the `count`th sale of a period brings the early correction.
fn brings_the_correction(settings: &Settings, band: usize, count: u32) -> bool {
    let row = Row {
        sold: count - 1,
        ..opened(settings, band, 0)
    };
    let (_, after) = buy(settings, row, &a_name(band), 0, u64::MAX).unwrap();
    after.sold == 0
}

/// A fixed sequence, so a failure can be found again.
fn sequence(mut seed: u64) -> impl FnMut() -> u64 {
    move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    }
}

// ---------- the figures the rule was given with ----------

#[test]
fn the_settings_by_default_can_be_used() {
    for settings in &ALL {
        assert_eq!(settings.check(), Ok(()));
    }
    // The periods and targets of the defaults: 120 days and four weeks for the two slowest bands, so that none
    // aims at fewer than 4 names; a week for the rest.
    assert_eq!(
        DEFAULT_BANDS.map(|b| (b.period as u64, b.target)),
        [
            (120 * DAY, 4),
            (4 * WEEK, 4),
            (WEEK, 7),
            (WEEK, 14),
            (WEEK, 168),
            (WEEK, 2_030),
            (WEEK, 25_200),
            (WEEK, 577_374)
        ]
    );
    assert_eq!(DEFAULT_BANDS[7].start, DEFAULT_BASE);
    assert_eq!(
        (DEFAULT_TRIGGER, DEFAULT_STEP, DEFAULT_GIFT_TIMES),
        ((5, 4), (2, 1), 4)
    );
}

/// THE FAULT it keeps out: a band given the lowest price of the next
/// length, or of the one before.
#[test]
fn the_lowest_price_of_each_band() {
    // (8 - L)^2 tokens, and one for the shared band.
    assert_eq!(
        [1, 2, 3, 4, 5, 6, 7, 8].map(|band| lowest(&S, band)),
        [49 * T, 36 * T, 25 * T, 16 * T, 9 * T, 4 * T, T, T]
    );
    assert_eq!(
        [1, 2, 3, 4, 5].map(|band| lowest(&SIX_PLACES, band)),
        [16_000_000, 9_000_000, 4_000_000, 1_000_000, 1_000_000]
    );
    assert_eq!([1, 2, 3].map(|band| lowest(&SMALL_STEPS, band)), [28, 7, 7]);
    assert_eq!(lowest(&ONE_BAND, 1), 1);
    // It holds at every quote, whatever the row holds: one unit under it, and at it.
    for settings in &ALL {
        for band in 1..=settings.bands.len() {
            let floor = lowest(settings, band);
            for price in [0, 1, floor - 1, floor] {
                let row = Row {
                    began: 0,
                    sold: 0,
                    price,
                };
                let (said, brought) = quote(settings, row, &a_name(band), 0).unwrap();
                assert_eq!((said.base, brought.price), (floor, floor));
            }
            let over = Row {
                began: 0,
                sold: 0,
                price: floor + 1,
            };
            assert_eq!(standing(settings, band, over, 0), floor + 1);
        }
    }
}

/// THE FAULT it keeps out: a correction that rounds up or to the nearest
/// (the sixth figure of five letters is 116,562.5 before it is rounded),
/// or a price let under its lowest.
#[test]
fn nobody_buys() {
    let weeks = |band: usize, most: u64| -> Vec<u64> {
        (0..=most)
            .map(|n| standing(&S, band, opened(&S, band, 0), n * WEEK))
            .collect()
    };
    // Five letters: 373 -> 186.5 -> 93.25 -> 46.62 -> 23.31 -> 11.66 -> 9, its lowest, after six weeks.
    assert_eq!(
        weeks(5, 8),
        [3_730_000, 1_865_000, 932_500, 466_250, 233_125, 116_562, 90_000, 90_000, 90_000]
    );
    // Six letters: 51.8 -> 25.9 -> 12.95 -> 6.47 -> 4. Seven: 7.2 -> 3.6 -> 1.8 -> 1.
    assert_eq!(
        weeks(6, 5),
        [518_000, 259_000, 129_500, 64_750, 40_000, 40_000]
    );
    assert_eq!(weeks(7, 4), [72_000, 36_000, 18_000, 10_000, 10_000]);
    // The shared band opens at its lowest and stays.
    assert_eq!(weeks(8, 2), [T, T, T]);
    // Within a period nothing changes; one and two letters have periods of 120 days and four weeks.
    for (band, period) in [(1, 120 * DAY), (2, 4 * WEEK), (3, WEEK), (8, WEEK)] {
        let row = opened(&S, band, 0);
        assert_eq!(standing(&S, band, row, period - 1), row.price);
        let (said, brought) = quote(&S, row, &a_name(band), period - 1).unwrap();
        assert_eq!((brought, said.until), (row, period));
        let (said, brought) = quote(&S, row, &a_name(band), period).unwrap();
        assert_eq!((brought.began as u64, said.until), (period, 2 * period));
    }
    // Years with nobody buying are one step, and leave every band at its lowest, in its current period.
    for settings in [S, SIX_PLACES, SMALL_STEPS, ONE_BAND] {
        for band in 1..=settings.bands.len() {
            let period = settings.bands[band - 1].period as u64;
            let (_, brought) = quote(
                &settings,
                opened(&settings, band, 7),
                &a_name(band),
                u32::MAX as u64,
            )
            .unwrap();
            assert_eq!(brought.price, lowest(&settings, band));
            assert_eq!(brought.sold, 0);
            assert_eq!((brought.began as u64 - 7) % period, 0);
            assert!(u32::MAX as u64 - (brought.began as u64) < period);
        }
    }
    // With a step of 1 no price moves, and the periods pass all the same.
    let (_, brought) = quote(&NO_STEP, opened(&NO_STEP, 5, 0), "alice", u32::MAX as u64).unwrap();
    assert_eq!(
        (brought.price, brought.began as u64),
        (3_730_000, u32::MAX as u64 / WEEK * WEEK)
    );
}

/// THE FAULT it keeps out: the plain ratio in place of its root (twice
/// the correction), or a root or a division rounded another way.
#[test]
fn a_periods_end() {
    let end = |sold: u32| {
        let row = Row {
            began: 0,
            sold,
            price: 3_730_000,
        };
        standing(&S, 5, row, WEEK)
    };
    // Sold exactly its target of 168: the price stands. Just under the trigger: +11.8%.
    assert_eq!(end(168), 3_730_000);
    assert_eq!(end(209), 4_160_325);
    // A quarter of the target and less: halved. Four times and more: doubled. Between: the root.
    assert_eq!(
        [0, 41, 42, 43].map(end),
        [1_865_000, 1_865_000, 1_865_000, 1_887_071]
    );
    assert_eq!([84, 126].map(end), [2_637_508, 3_230_274]);
    assert_eq!(
        [671, 672, 673, u32::MAX].map(end),
        [7_454_447, 7_460_000, 7_460_000, 7_460_000]
    );
}

/// A period sold exactly at its target never changes the price, whatever
/// the price and the settings.
#[test]
fn a_period_sold_at_its_target_keeps_its_price() {
    let mut next = sequence(0x1234_5678_9abc_def1);
    for settings in &ALL {
        for band in 1..=settings.bands.len() {
            let BandSettings { period, target, .. } = settings.bands[band - 1];
            let floor = lowest(settings, band);
            for i in 0..2_000 {
                let price = match i {
                    0 => floor,
                    1 => PRICE_MOST,
                    _ => floor + (next() >> (next() % 64)) % (PRICE_MOST - floor + 1),
                };
                let row = Row {
                    began: 9,
                    sold: target,
                    price,
                };
                let (_, brought) = quote(settings, row, &a_name(band), 9 + period as u64).unwrap();
                assert_eq!(
                    brought,
                    Row {
                        began: 9 + period,
                        sold: 0,
                        price
                    }
                );
            }
        }
    }
}

/// THE FAULT it keeps out: the trigger at another ratio than 1.25 (the
/// 210th name of 168 brings it, not the 209th and not the 252nd), the
/// plain ratio in place of its root, and a period that does not begin
/// anew at the early correction.
#[test]
fn the_early_correction() {
    let five = "9wv9j"; // (its letters add nothing)
    assert!(brings_the_correction(&S, 5, 210) && !brings_the_correction(&S, 5, 209));
    // (4 x 210 = 5 x 168 exactly. The other bands: the first count that is 5/4 of the target or more.)
    for (settings, counts) in [
        (S, &[5, 5, 9, 18, 210, 2_538, 31_500, 721_718][..]),
        (SIX_PLACES, &[5, 15, 75, 600, 1_500][..]),
        (SMALL_STEPS, &[6, 4, 2_008][..]),
        (ONE_BAND, &[2][..]),
    ] {
        for (i, &count) in counts.iter().enumerate() {
            assert!(brings_the_correction(&settings, i + 1, count), "{i}");
            assert!(!brings_the_correction(&settings, i + 1, count - 1), "{i}");
        }
    }
    let last = Row {
        began: 0,
        sold: 209,
        price: 3_730_000,
    };
    let at = |now: u64| buy(&S, last, five, now, u64::MAX).unwrap();
    // The name that reaches the trigger is itself sold at the price before; the correction holds from the next.
    for now in [0, 1, 302_400, 604_799] {
        let (paid, after) = at(now);
        assert_eq!((paid.total, paid.base), (3_730_000, 3_730_000));
        assert_eq!((after.began as u64, after.sold), (now, 0));
    }
    // On day 6: +20.8%. At mid-week: +58%. Within 2.19 days: doubled. In the last second: +11.8%.
    assert_eq!(at(6 * DAY).1.price, 4_504_402);
    assert_eq!(at(WEEK / 2).1.price, 5_897_647);
    assert_eq!(at(189_000).1.price, 7_460_000);
    assert_eq!(at(189_001).1.price, 7_459_980);
    assert_eq!(at(0).1.price, 7_460_000);
    assert_eq!(at(1).1.price, 7_460_000);
    assert_eq!(at(604_799).1.price, 4_170_270);
    // One sale below it there is no correction.
    let under = Row { sold: 208, ..last };
    assert_eq!(
        buy(&S, under, five, 302_400, u64::MAX).unwrap().1,
        Row { sold: 209, ..last }
    );
    // A NEW PERIOD BEGINS AT THE EARLY CORRECTION: the old period's end changes nothing, the new one's does.
    let (_, after) = at(WEEK / 2);
    let (said, brought) = quote(&S, after, five, WEEK).unwrap();
    assert_eq!((brought, said.until), (after, WEEK / 2 + WEEK));
    let (_, brought) = quote(&S, after, five, WEEK / 2 + WEEK - 1).unwrap();
    assert_eq!(brought, after);
    let (_, brought) = quote(&S, after, five, WEEK / 2 + WEEK).unwrap();
    assert_eq!(
        brought,
        Row {
            began: (WEEK / 2 + WEEK) as u32,
            sold: 0,
            price: 5_897_647 / 2
        }
    );
}

/// 840 names of five letters bought at once: the 210th, 420th, 630th and
/// 840th each bring the early correction, so 210 each at 373, 746, 1,492
/// and 2,984 tokens: 1,174,950 tokens.
#[test]
fn a_flood_is_met_within_the_names_it_takes_to_reach_the_trigger() {
    let mut row = opened(&S, 5, 0);
    let mut paid = vec![];
    for _ in 0..840 {
        let (said, after) = buy(&S, row, "9wv9j", 0, u64::MAX).unwrap();
        paid.push(said.total);
        row = after;
    }
    for (i, &total) in paid.iter().enumerate() {
        assert_eq!(total, 373 * T << (i / 210), "{i}");
    }
    assert_eq!(paid.iter().sum::<u64>(), 1_174_950 * T);
    assert_eq!(
        row,
        Row {
            began: 0,
            sold: 0,
            price: 5_968 * T
        }
    );
    // Nobody buys after it: back at the lowest price ten weeks on.
    assert_eq!(standing(&S, 5, row, 10 * WEEK), 9 * T);
}

// ---------- what holds whatever is bought, and whenever ----------

/// No sequence of sales and idle time takes a price under its band's
/// lowest, or leaves a row the next call cannot take.
#[test]
fn no_price_goes_under_its_lowest() {
    let mut next = sequence(0x0fed_cba9_8765_4321);
    for settings in &ALL {
        for band in 1..=settings.bands.len() {
            let BandSettings { period, .. } = settings.bands[band - 1];
            let floor = lowest(settings, band);
            let name = a_name(band);
            for walk in 0..20 {
                let mut row = opened(settings, band, 0);
                let mut now = 0u64;
                for _ in 0..400 {
                    // Mostly sales, sometimes many at once; and time that passes: none, a little, or periods.
                    now += match next() % 8 {
                        0..=3 => 0,
                        4..=5 => next() % (period as u64 / 50 + 2),
                        6 => next() % (period as u64 + 1),
                        _ => next() % (3 * period as u64 + 1),
                    };
                    if now > u32::MAX as u64 {
                        break;
                    }
                    let after = if walk % 4 == 3 && next() % 3 == 0 {
                        quote(settings, row, &name, now).map(|(_, brought)| brought)
                    } else {
                        buy(settings, row, &name, now, u64::MAX).map(|(_, after)| after)
                    };
                    match after {
                        Ok(after) => {
                            assert!(after.price >= floor && after.price <= PRICE_MOST);
                            assert!(after.began as u64 <= now && after.began >= row.began);
                            row = after;
                        }
                        // (A flood of the smallest band doubles past the largest price: a period's end and the
                        // early correction after it are each at most a doubling.)
                        Err(error) => {
                            assert_eq!(error, Error::Overflow);
                            assert!(row.price > PRICE_MOST / 4);
                            break;
                        }
                    }
                }
            }
        }
    }
}

/// Bringing a row up in one step is bringing it up period by period, and
/// by way of any times between.
#[test]
fn brought_up_in_one_step_is_brought_up_period_by_period() {
    let mut next = sequence(0x9e37_79b9_7f4a_7c15);
    for settings in &ALL {
        for band in 1..=settings.bands.len() {
            let BandSettings {
                period,
                target,
                start,
            } = settings.bands[band - 1];
            let name = a_name(band);
            for i in 0..140 {
                let row = Row {
                    began: (next() % 1_000) as u32,
                    sold: match i % 4 {
                        0 => 0,
                        1 => target,
                        _ => (next() % (3 * target as u64 + 2)) as u32,
                    },
                    price: match i % 3 {
                        0 => start,
                        1 => next() % (4 * start + 1),
                        _ => next() >> 1 >> (next() % 63),
                    },
                };
                let periods = [0, 1, 2, 3, 5, 70, 200][i % 7];
                let now = row.began as u64 + periods * period as u64 + next() % period as u64;
                let at_once = quote(settings, row, &name, now);
                // Period by period, to each period's end and to its last second.
                let mut by_periods = Ok(row);
                for n in 1..=periods {
                    let end = row.began as u64 + n * period as u64;
                    for to in [end - 1, end] {
                        by_periods = by_periods
                            .and_then(|row| quote(settings, row, &name, to).map(|(_, row)| row));
                    }
                }
                by_periods =
                    by_periods.and_then(|row| quote(settings, row, &name, now).map(|(_, row)| row));
                assert_eq!(at_once.map(|(_, row)| row), by_periods, "{row:?} {now}");
            }
        }
    }
}

/// A quote writes nothing: asked again of the row it brought up, or of the
/// row as it was, it says the same; and the buy that follows it sells at
/// what it said.
#[test]
fn a_quote_writes_nothing_and_the_buy_that_follows_is_at_its_price() {
    let mut next = sequence(0x5851_f42d_4c95_7f2d);
    for settings in &ALL {
        for band in 1..=settings.bands.len() {
            let BandSettings {
                period,
                target,
                start,
            } = settings.bands[band - 1];
            for name in [a_name(band), "s".repeat(band)] {
                for _ in 0..200 {
                    let row = Row {
                        began: 50,
                        sold: (next() % (target as u64 + 1)) as u32,
                        price: start + next() % (start + 1),
                    };
                    let now = 50 + next() % (3 * period as u64);
                    let (said, brought) = quote(settings, row, &name, now).unwrap();
                    assert_eq!(quote(settings, row, &name, now), Ok((said, brought)));
                    assert_eq!(quote(settings, brought, &name, now), Ok((said, brought)));
                    assert_eq!(said.total, said.base + said.added);
                    assert_eq!(said.until, brought.began as u64 + period as u64);
                    assert!(said.added <= said.base && said.band as usize == band);
                    // The buy: the same quote, from the row as it was and from the row brought up.
                    let (paid, after) = buy(settings, row, &name, now, said.total).unwrap();
                    assert_eq!(paid, said);
                    assert_eq!(
                        buy(settings, brought, &name, now, said.total),
                        Ok((paid, after))
                    );
                    // One unit under what it costs is refused, and says both figures.
                    assert_eq!(
                        buy(settings, row, &name, now, said.total - 1),
                        Err(Error::TooDear {
                            total: said.total,
                            most: said.total - 1
                        })
                    );
                }
            }
        }
    }
}

// ---------- a band's price at a place, and the least gift ----------

/// THE FAULT it keeps out: the likeliest name taken for the cheaper end,
/// or an "average" that is not midway.
#[test]
fn a_bands_price_at_a_place() {
    use Place::{Average, Most, Plain};
    let at =
        |band: usize, place| band_price(&S, band as u8, opened(&S, band, 0), 0, place).unwrap();
    // The figures other services charge by, at the opening prices by default.
    assert_eq!(at(6, Most), 1_036_000);
    assert_eq!((at(4, Plain), at(4, Average)), (26_830_000, 30_183_750));
    assert_eq!((at(7, Plain), at(7, Average)), (72_000, 81_000));
    assert_eq!(
        (at(8, Plain), at(8, Average), at(8, Most)),
        (10_000, 11_458, 20_000)
    );
    // A single letter has no letters' part: every place is the standing price.
    assert_eq!(
        [at(1, Plain), at(1, Average), at(1, Most)],
        [1_000_000 * T; 3]
    );
    // Most is what the band's likeliest name is quoted at, and Plain what its least likely is.
    for (band, likeliest, plainest) in [
        (2, "ma", "9j"),
        (3, "ang", "9lj"),
        (4, "mang", "9u5j"),
        (5, "shang", "9wv9j"),
        (6, "manang", "9u6u5j"),
        (7, "shanang", "9lq6u5j"),
        (8, "mananang", "9u6u6u5j"),
    ] {
        let row = opened(&S, band, 0);
        assert_eq!(
            quote(&S, row, likeliest, 0).unwrap().0.total,
            at(band, Most)
        );
        assert_eq!(
            quote(&S, row, plainest, 0).unwrap().0.total,
            at(band, Plain)
        );
    }
    // More letters than the shared length are the shared band; none is no band.
    for letters in [9, 24, 25, 255] {
        assert_eq!(
            band_price(&S, letters, opened(&S, 8, 0), 0, Average),
            Ok(11_458)
        );
    }
    assert_eq!(
        band_price(&S, 0, opened(&S, 8, 0), 0, Plain),
        Err(Error::Letters)
    );
    // Whatever the row and the time: Plain <= Average <= Most <= 2 x Plain; Most is exactly twice Plain but for
    // single letters; and the row is brought up first, its lowest price held.
    let mut next = sequence(0x2545_f491_4f6c_dd1d);
    for settings in &ALL {
        for band in 1..=settings.bands.len() {
            let BandSettings {
                period,
                target,
                start,
            } = settings.bands[band - 1];
            for i in 0..300 {
                let row = Row {
                    began: 3,
                    sold: (next() % (2 * target as u64 + 1)) as u32,
                    price: match i % 3 {
                        0 => next() % (2 * start),
                        1 => start,
                        _ => next() >> 2 >> (next() % 62),
                    },
                };
                let now = 3 + next() % (4 * period as u64);
                let prices = [Plain, Average, Most]
                    .map(|place| band_price(settings, band as u8, row, now, place));
                let Ok((said, _)) = quote(settings, row, &a_name(band), now) else {
                    assert_eq!(prices, [Err(Error::Overflow); 3]);
                    continue;
                };
                let [plain, average, most] = prices.map(Result::unwrap);
                assert_eq!(plain, said.base);
                assert!(plain <= average && average <= most && most <= 2 * plain);
                assert_eq!(most, if band == 1 { plain } else { 2 * plain });
            }
        }
    }
}

/// THE FAULT it keeps out: a gift worked from the row as it was written
/// (a stale price, or one under the band's lowest), the times left out,
/// or another path than `band_price`.
#[test]
fn the_least_gift_of_an_invite() {
    // By default, as the shared band opens: 4 x 1.1458 tokens.
    assert_eq!(gift_least(&S, opened(&S, 8, 0), 0), Ok(45_832));
    let mut next = sequence(0x1357_9bdf_0246_8ace);
    for settings in &ALL {
        let shared = settings.bands.len();
        let BandSettings {
            period,
            target,
            start,
        } = settings.bands[shared - 1];
        for i in 0..300 {
            let row = Row {
                began: 3,
                sold: (next() % (2 * target as u64 + 1)) as u32,
                price: match i % 3 {
                    0 => next() % (2 * start),
                    1 => 40 * start,
                    _ => next() >> 4 >> (next() % 60),
                },
            };
            let now = 3 + next() % (4 * period as u64);
            let one = band_price(settings, shared as u8, row, now, Place::Average).unwrap();
            assert_eq!(
                gift_least(settings, row, now),
                one.checked_mul(settings.gift_times as u64)
                    .ok_or(Error::Overflow),
                "{row:?} {now}"
            );
        }
    }
    // A row last written weeks ago is brought up first: 4 tokens falls to its lowest in two weeks.
    let row = Row {
        began: 0,
        sold: 0,
        price: 4 * T,
    };
    assert_eq!(
        [0, WEEK - 1, WEEK, 2 * WEEK, 3 * WEEK].map(|now| gift_least(&S, row, now).unwrap()),
        [183_332, 183_332, 91_664, 45_832, 45_832]
    );
    // A row under the band's lowest price gives the gift of the lowest price.
    let under = Row { price: 1, ..row };
    assert_eq!(gift_least(&S, under, 0), Ok(45_832));
    // A gift that 64 bits do not hold is an error, not the most they hold.
    let most = Row {
        price: PRICE_MOST,
        ..row
    };
    assert_eq!(gift_least(&S, most, 0), Err(Error::Overflow));
    assert_eq!(gift_least(&ONE_BAND, most, 0), Ok(PRICE_MOST));
}

// ---------- errors, not prices ----------

/// Every call of the crate, with one row and one name.
fn every_call(settings: &Settings, row: Row, name: &str, now: u64) -> [Result<(), Error>; 5] {
    [
        settings.check(),
        quote(settings, row, name, now).map(|_| ()),
        buy(settings, row, name, now, u64::MAX).map(|_| ()),
        band_price(settings, name.len() as u8, row, now, Place::Average).map(|_| ()),
        gift_least(settings, row, now).map(|_| ()),
    ]
}

/// THE FAULT it keeps out: settings that cannot be used giving a price.
/// Each rule of the settings, broken alone, is said by every call.
#[test]
fn settings_that_cannot_be_used_are_an_error_of_every_call() {
    let row = opened(&S, 8, 0);
    let band = |band: usize, changed: fn(&mut BandSettings)| -> Vec<BandSettings> {
        let mut bands = DEFAULT_BANDS.to_vec();
        changed(&mut bands[band - 1]);
        bands
    };
    let broken: Vec<(Error, Settings, Vec<BandSettings>)> = vec![
        (
            Error::SharedFrom,
            Settings {
                rule: Rule {
                    shared_from: 0,
                    ..DEFAULT_RULE
                },
                ..S
            },
            vec![],
        ),
        (
            Error::SharedFrom,
            Settings {
                rule: Rule {
                    shared_from: 25,
                    ..DEFAULT_RULE
                },
                ..S
            },
            [DEFAULT_BANDS[0]; 25].to_vec(),
        ),
        (Error::Bands, S, DEFAULT_BANDS[1..].to_vec()),
        (Error::Bands, S, [DEFAULT_BANDS[0]; 9].to_vec()),
        (Error::Bands, S, vec![]),
        (
            Error::Base,
            Settings { base: 0, ..S },
            DEFAULT_BANDS.to_vec(),
        ),
        (
            Error::Trigger,
            Settings {
                trigger: (5, 5),
                ..S
            },
            DEFAULT_BANDS.to_vec(),
        ),
        (
            Error::Trigger,
            Settings {
                trigger: (4, 5),
                ..S
            },
            DEFAULT_BANDS.to_vec(),
        ),
        (
            Error::Trigger,
            Settings {
                trigger: (5, 0),
                ..S
            },
            DEFAULT_BANDS.to_vec(),
        ),
        (
            Error::Step,
            Settings { step: (1, 2), ..S },
            DEFAULT_BANDS.to_vec(),
        ),
        (
            Error::Step,
            Settings { step: (2, 0), ..S },
            DEFAULT_BANDS.to_vec(),
        ),
        (
            Error::GiftTimes,
            Settings { gift_times: 0, ..S },
            DEFAULT_BANDS.to_vec(),
        ),
        (Error::Period, S, band(3, |b| b.period = 0)),
        (Error::Target, S, band(6, |b| b.target = 0)),
        // (The count that brings the early correction, 5/4 of the target, is one over what a row holds.)
        (Error::Target, S, band(8, |b| b.target = 3_435_973_837)),
        // (An opening price one unit under the band's own lowest, and one over the largest price.)
        (Error::Start, S, band(1, |b| b.start = 49 * T - 1)),
        (Error::Start, S, band(5, |b| b.start = 9 * T - 1)),
        (Error::Start, S, band(8, |b| b.start = T - 1)),
        (Error::Start, S, band(2, |b| b.start = PRICE_MOST + 1)),
    ];
    for (error, settings, bands) in &broken {
        let settings = Settings { bands, ..*settings };
        assert_eq!(
            every_call(&settings, row, "mananang", 0),
            [Err(*error); 5],
            "{error:?}"
        );
        // (The settings are judged first: before the name, the row and the time.)
        let bad = Row {
            began: 9,
            sold: 0,
            price: u64::MAX,
        };
        assert_eq!(quote(&settings, bad, "A", 0).unwrap_err(), *error);
    }
    // At the edge each is taken: the opening price at the band's lowest and at the largest price, the count
    // that brings the early correction at the most a row holds, a step of exactly 1.
    let taken = [
        (S, band(1, |b| b.start = 49 * T)),
        (S, band(8, |b| b.start = T)),
        (S, band(2, |b| b.start = PRICE_MOST)),
        (S, band(8, |b| b.target = 3_435_973_836)),
        (Settings { step: (1, 1), ..S }, DEFAULT_BANDS.to_vec()),
        (
            Settings {
                step: (255, 1),
                ..S
            },
            DEFAULT_BANDS.to_vec(),
        ),
        (
            Settings {
                trigger: (255, 254),
                ..S
            },
            DEFAULT_BANDS.to_vec(),
        ),
    ];
    for (settings, bands) in &taken {
        let settings = Settings { bands, ..*settings };
        assert_eq!(every_call(&settings, row, "mananang", 0), [Ok(()); 5]);
    }
}

#[test]
fn a_row_a_time_or_a_name_that_cannot_be_worked_with() {
    let row = opened(&S, 8, 1_000);
    let calls = |row: Row, name: &str, now: u64| {
        let [_, quote, buy, band_price, gift_least] = every_call(&S, row, name, now);
        [quote, buy, band_price, gift_least]
    };
    // A time before the period began, or past what a row's `began` holds.
    assert_eq!(calls(row, "mananang", 999), [Err(Error::Time); 4]);
    assert_eq!(calls(row, "mananang", 1_000), [Ok(()); 4]);
    assert_eq!(calls(row, "mananang", u32::MAX as u64), [Ok(()); 4]);
    assert_eq!(
        calls(row, "mananang", u32::MAX as u64 + 1),
        [Err(Error::Time); 4]
    );
    assert_eq!(calls(row, "mananang", u64::MAX), [Err(Error::Time); 4]);
    // A row that holds more than the largest price. (At it, a gift of 4 times it does not fit.)
    let most = Row {
        price: PRICE_MOST,
        ..row
    };
    assert_eq!(
        calls(most, "mananang", 1_000),
        [Ok(()), Ok(()), Ok(()), Err(Error::Overflow)]
    );
    assert_eq!(
        quote(&S, most, "mananang", 1_000).unwrap().0.total,
        u64::MAX - 1
    );
    let over = Row {
        price: PRICE_MOST + 1,
        ..row
    };
    assert_eq!(calls(over, "mananang", 1_000), [Err(Error::Row); 4]);
    assert_eq!(calls(over, "mananang", 999), [Err(Error::Row); 4]);
    // A correction past the largest price is an error, and nothing is sold; under it the sale stands.
    let full = Row {
        sold: 721_717,
        ..most
    };
    assert_eq!(
        buy(&S, full, "mananang", 1_000, u64::MAX),
        Err(Error::Overflow)
    );
    assert_eq!(
        quote(&S, full, "mananang", 1_000 + WEEK),
        Err(Error::Overflow)
    );
    let half = Row {
        price: PRICE_MOST / 2,
        ..full
    };
    assert_eq!(
        buy(&S, half, "mananang", 1_000, u64::MAX).unwrap().1.price,
        PRICE_MOST - 1
    );
    // What is not an account name; and what the crate does not judge.
    for name in [
        "",
        "-a",
        "a-",
        "a--b",
        "A",
        "a_b",
        "a.b",
        "alice+1",
        "#0123456789abc",
        "aaaaaaaaaaaaaaaaaaaaaaaaa",
    ] {
        assert_eq!(quote(&S, row, name, 1_000), Err(Error::Name), "{name}");
        assert_eq!(
            buy(&S, row, name, 1_000, u64::MAX),
            Err(Error::Name),
            "{name}"
        );
    }
    for name in ["x-admin", "0", "a-0", "aaaaaaaaaaaaaaaaaaaaaaaa"] {
        assert!(quote(&S, row, name, 1_000).is_ok(), "{name}");
    }
}

/// THE FAULT it keeps out: an argument that makes a call panic, wrap or
/// hang. Rows, times and names of every kind, the ends of every range
/// among them; a call answers, and an answer is within its bounds.
#[test]
fn no_argument_makes_a_call_panic() {
    let mut next = sequence(0x0123_4567_89ab_cdef);
    let ends = [
        0,
        1,
        2,
        u32::MAX as u64 - 1,
        u32::MAX as u64,
        u32::MAX as u64 + 1,
        PRICE_MOST - 1,
        PRICE_MOST,
        PRICE_MOST + 1,
        u64::MAX - 1,
        u64::MAX,
    ];
    let names = [
        "",
        "a",
        "9",
        "ma",
        "bob",
        "9u5j",
        "alice",
        "wallet",
        "x-admin",
        "mananang",
        "A",
        "man120000000000000000000",
        "aaaaaaaaaaaaaaaaaaaaaaaaa",
    ];
    let mut answered = 0;
    for settings in &ALL {
        // (Fewer where a correction moves a price by 1/254: a row nobody bought from takes thousands of periods
        // to its lowest price, one by one.)
        let rounds = if settings.step == (255, 254) {
            300
        } else {
            4_000
        };
        for _ in 0..rounds {
            let mut any = |wide: bool| {
                if next() % 3 == 0 {
                    ends[(next() % ends.len() as u64) as usize]
                } else if wide {
                    next() >> (next() % 64)
                } else {
                    next() % 5_000_000
                }
            };
            let row = Row {
                began: any(false) as u32,
                sold: any(false) as u32,
                price: any(true),
            };
            let name = names[(any(false) % names.len() as u64) as usize];
            let (now, most) = (any(false).wrapping_add(row.began as u64 / 2), any(true));
            if let Ok((said, brought)) = quote(settings, row, name, now) {
                answered += 1;
                assert!(
                    said.base <= PRICE_MOST
                        && said.total >= said.base
                        && brought.began as u64 <= now
                );
                match buy(settings, row, name, now, most) {
                    Ok((paid, after)) => {
                        assert!(paid == said && paid.total <= most && after.price <= PRICE_MOST)
                    }
                    Err(Error::TooDear {
                        total,
                        most: agreed,
                    }) => {
                        assert!(total == said.total && agreed == most && total > most)
                    }
                    Err(error) => assert_eq!(error, Error::Overflow),
                }
            }
            for letters in [0, 1, 4, 8, 255] {
                for place in [Place::Plain, Place::Average, Place::Most] {
                    if let Ok(price) = band_price(settings, letters, row, now, place) {
                        assert!(price >= 1);
                    }
                }
            }
            let _ = gift_least(settings, row, now);
        }
    }
    assert!(answered > 1_000, "{answered}");
}

/// Each error has its own fixed text, and what costs too much says both
/// figures. (The texts themselves are the shared vectors'.)
#[test]
fn every_error_has_its_own_text() {
    let all = [
        Error::SharedFrom,
        Error::Bands,
        Error::Base,
        Error::Trigger,
        Error::Step,
        Error::GiftTimes,
        Error::Period,
        Error::Target,
        Error::Start,
        Error::Name,
        Error::Letters,
        Error::Row,
        Error::Time,
        Error::Overflow,
        Error::TooDear { total: 7, most: 6 },
    ];
    for (i, a) in all.iter().enumerate() {
        assert!(!a.text().is_empty());
        for b in &all[i + 1..] {
            assert_ne!(a.text(), b.text());
        }
        match a {
            Error::TooDear { .. } => assert_eq!(a.to_string(), format!("{}: 7 > 6", a.text())),
            _ => assert_eq!(a.to_string(), a.text()),
        }
    }
    assert_eq!(Error::Name.text(), "not an account name");
}

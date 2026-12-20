//! live-2.md over the stage 2 vector files: a picture built from one read
//! (at the start, and again in the middle) and then ONLY events 8, 10, 12,
//! 14, 15 (for `lost`), 16 and 17 equals a fresh read after every step, and a person's exit
//! (derivation 7) worked out from events 12 and 14 is the service's.

mod common;
#[path = "common/picture2.rs"]
mod picture2;
use ex_model::fault::{Fault, Faults};
use ex_model::stage2::Event2;
use ex_model::vector;
use picture2::{earned160, limbs, muldiv, Picture2};
use serde_json::Value;
use std::collections::BTreeMap;

/// Plays a vector; the first place where a picture and the model part.
fn play(v: &Value, faults: Faults) -> Result<(BTreeMap<u8, u32>, [u32; 2]), String> {
    let mut m = vector::setup(v).unwrap();
    m.faults = faults;
    let steps = v["steps"].as_array().unwrap();
    let mut pictures = vec![Picture2::read(&m)];
    for (i, step) in steps.iter().enumerate() {
        if i == steps.len() / 2 && i > 0 {
            pictures.push(Picture2::read(&m));
        }
        let sender = step["sender"].as_str().unwrap();
        let act = vector::action(step["action"].as_str().unwrap(), &step["args"]).unwrap();
        m.at_block(i as u32 + 1);
        let Ok((next, out)) = m.step(step["time"].as_u64().unwrap() as u32, sender, &act) else {
            continue;
        };
        m = next;
        for p in pictures.iter_mut() {
            p.step(&out);
            p.agrees(&m).map_err(|t| format!("step {i}: {t}"))?;
        }
    }
    Ok((pictures[0].applied.clone(), pictures[0].derived))
}

fn stage2() -> Vec<(String, Value)> {
    common::all()
        .into_iter()
        .filter(|(_, v)| ex_model::vector2::is_stage2(v))
        .collect()
}

#[test]
fn a_picture_kept_by_stage_2_events_equals_a_fresh_read_in_every_vector() {
    let mut applied: BTreeMap<u8, u32> = BTreeMap::new();
    let mut derived = [0, 0];
    let all = stage2();
    for (name, v) in &all {
        let (a, d) = play(v, Faults::NONE).unwrap_or_else(|t| panic!("{name}: {t}"));
        for (k, n) in a {
            *applied.entry(k).or_default() += n;
        }
        derived = [derived[0] + d[0], derived[1] + d[1]];
    }
    println!("events applied by number: {applied:?}; exits derived: {} in an open generation, {} in a closed one", derived[0], derived[1]);
    // Not a walk over vectors that send nothing: every event this build has
    // was applied, and exits were derived in both kinds of generation.
    for number in [8u8, 10, 12, 14, 16, 17] {
        assert!(
            applied.get(&number).copied().unwrap_or(0) > 0,
            "no event {number} in any stage 2 vector"
        );
    }
    assert!(derived[0] > 0 && derived[1] > 0, "{derived:?}");
}

/// No vanity: each fault in the events is found by the picture.
#[test]
fn the_picture_finds_a_fault_in_the_stage_2_events() {
    for (fault, name, expected) in [
        (
            Fault::QueueEventDifference,
            "events-2-every-event",
            "queue generations",
        ),
        (
            Fault::PositionEventMissing,
            "events-2-every-event",
            "position",
        ),
        (Fault::ClockEventOnlyOnMove, "events-2-every-event", "clock"),
        // K1's turn is pictured from event 8 (run 5, the decision on K1's order).
        (Fault::TurnNotSaid, "turn-long-short", "clock"),
        // (`lost` is pictured from event 15 alone; event 7 does not carry it. Since 19 Dec no
        // vector reaches LOST: a trade's pool leg leaves the reserve its floor above what is
        // lent, so the reserve takes a whole loss. The plant LostUntold is held by
        // tests/hand2.rs on a state set by hand; no vector pictures a `lost` over 0.)
        // 2e: a level's lend figures are pictured from event 9, an order's from event 11.
        (
            Fault::LendEventsMissing,
            "lend-earn-settle",
            "(event 9): pictured None",
        ),
    ] {
        let trouble = play(&common::file(name), Faults::one(fault)).expect_err(name);
        assert!(trouble.contains(expected), "{fault:?}: {trouble}");
    }
}

/// Derivation 7 with typed numbers, from the events of `exit-queue-pin`
/// alone: alice's stake of 50,000,000 * 2^32 units (event 14) and the
/// queue after the pinned slice (event 12: QR 49,965,278, the same QS,
/// acc floor(34,722 * 2^128 / 50,000,000) and floor(3,472,200 * 2^128 /
/// 50,000,000): `qacc` counts 2^-160 of an atom a unit).
#[test]
fn a_leaver_follows_the_queue_from_event_12_alone() {
    let v = common::file("exit-queue-pin");
    let mut m = vector::setup(&v).unwrap();
    let (mut stake, mut queue) = (0u128, (0u64, 0u128, [[0u64; 4]; 2]));
    for step in v["steps"].as_array().unwrap().iter().take(4) {
        let act = vector::action(step["action"].as_str().unwrap(), &step["args"]).unwrap();
        let (next, out) = m
            .step(
                step["time"].as_u64().unwrap() as u32,
                step["sender"].as_str().unwrap(),
                &act,
            )
            .unwrap();
        m = next;
        for e in out.more.events {
            match e {
                Event2::ExitChanged { stake: s, .. } => stake = s,
                Event2::QueueChanged { qr, qs, acc, .. } => queue = (qr, qs, acc.map(limbs)),
                _ => {}
            }
        }
    }
    assert_eq!(stake, 214_748_364_800_000_000);
    assert_eq!((queue.0, queue.1), (49_965_278, 214_748_364_800_000_000));
    // 236,305,686,884,576,506,567,505,862,384,917,116 = 0x2d82c3_6c7c0a47_8ff65d5a_3a4e3a7c... in limbs of 64 bits:
    let typed = |decimal: &str| {
        decimal.bytes().fold([0u64; 4], |v, digit| {
            let mut carry = (digit - b'0') as u128;
            v.map(|limb| {
                let t = limb as u128 * 10 + carry;
                carry = t >> 64;
                t as u64
            })
        })
    };
    assert_eq!(
        queue.2,
        [
            typed("236305686884576506567505862384917116"),
            typed("23630568688457650656750586238491711676")
        ]
    );
    // waiting = floor(stake * QR / QS); claimable = floor(stake * acc / 2^160).
    assert_eq!(muldiv(stake, queue.0 as u128, queue.1), 49_965_278);
    assert_eq!(
        [
            earned160(stake, queue.2[0], [0; 4]),
            earned160(stake, queue.2[1], [0; 4])
        ],
        [Some(34_721), Some(3_472_199)]
    );
    // The arithmetic by limbs is the plain one where the plain one fits.
    // 2^40 units * (6 * 2^20 * 2^128) / 2^160 = 6 * 2^28; with 2^100 units it is 6 * 2^88, no amount.
    assert_eq!(
        earned160(1 << 40, [0, 0, 7 << 20, 0], [0, 0, 1 << 20, 0]),
        Some(6 << 28)
    );
    assert_eq!(
        earned160(1 << 100, [0, 0, 7 << 20, 0], [0, 0, 1 << 20, 0]),
        None
    );
    // A borrow across limbs: 2^64 - 1. Times 2^97 units, over 2^160: 2 - 2^-63; times 2^96: under 1.
    assert_eq!(earned160(1 << 97, [0, 1, 0, 0], [1, 0, 0, 0]), Some(1));
    assert_eq!(earned160(1 << 96, [0, 1, 0, 0], [1, 0, 0, 0]), Some(0));
    assert_eq!(earned160(3, [0, 0, 0, 1], [0, 0, 0, 1]), Some(0));
    assert_eq!(earned160(1, [0; 4], [1, 0, 0, 0]), None);
    // The division by parts is the plain one where the plain one fits.
    assert_eq!(
        muldiv(123_456_789_012_345, 987_654_321, 1_000_003),
        123_456_789_012_345u128 * 987_654_321 / 1_000_003
    );
    assert_eq!(
        muldiv(u128::MAX >> 1, u128::MAX >> 1, 1 << 127),
        (u128::MAX >> 1) - 1
    );
}

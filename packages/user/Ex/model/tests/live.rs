//! live.md over the vector files: a picture built from one read (at the
//! start, and again in the middle) and then only the events of the steps
//! that follow equals a fresh read after every step.

mod common;
#[path = "common/picture.rs"]
mod picture;
use ex_model::fault::{Fault, Faults};
use ex_model::model::Event;
use ex_model::vector;
use picture::{derive, MyOrder, Picture};
use serde_json::Value;

/// Plays a vector; the first place where a picture and the model part.
fn play(v: &Value, faults: Faults) -> Result<(usize, usize), String> {
    let mut m = vector::setup(v).unwrap();
    m.faults = faults;
    let steps = v["steps"].as_array().unwrap();
    let mut pictures = vec![Picture::read(&m)];
    let (mut events, mut compared) = (0, 0);
    for (i, step) in steps.iter().enumerate() {
        if i == steps.len() / 2 && i > 0 {
            pictures.push(Picture::read(&m));
        }
        let sender = step["sender"].as_str().unwrap();
        let act = vector::action(step["action"].as_str().unwrap(), &step["args"]).unwrap();
        m.at_block(i as u32 + 1);
        let Ok((next, out)) = m.step(step["time"].as_u64().unwrap() as u32, sender, &act) else {
            continue;
        };
        m = next;
        events += out.events.len();
        for p in pictures.iter_mut() {
            p.step(sender, &act, &out)
                .and_then(|_| p.agrees(&m))
                .map_err(|t| format!("step {i}: {t}"))?;
            compared += p.orders.len();
        }
    }
    Ok((events, compared))
}

#[test]
fn a_picture_kept_by_events_equals_a_fresh_read_in_every_vector() {
    let (mut events, mut compared) = (0, 0);
    for (name, v) in common::all() {
        let (e, c) = play(&v, Faults::NONE).unwrap_or_else(|t| panic!("{name}: {t}"));
        events += e;
        compared += c;
    }
    assert!(
        events > 3000 && compared > 2000,
        "{events} events applied, {compared} maker figures derived"
    );
}

/// No vanity: each fault in the events is found by the picture, in the
/// vector made for it.
#[test]
fn the_picture_finds_a_fault_in_the_events() {
    for (fault, name, expected) in [
        (
            Fault::ClosedLevelEventMissing,
            "events-closed-generation",
            "generation",
        ),
        (
            Fault::BalanceEventDifference,
            "events-enter-conversion",
            "balance of",
        ),
        (Fault::EnterNoTraded, "events-enter-conversion", "the tape"),
    ] {
        let trouble = play(&common::file(name), Faults::one(fault)).expect_err(name);
        assert!(trouble.contains(expected), "{fault:?}: {trouble}");
    }
}

/// live.md section 3 with typed numbers (`events-closed-generation`):
/// dave's 4,000,000 shares of 10,000,000 in a generation sold down to
/// R = 100, from the levelChanged of the take alone.
#[test]
fn a_maker_follows_a_fill_from_level_changed_alone() {
    let v = common::run("events-closed-generation");
    let level = |step: usize, nth: usize| {
        let e = v["steps"][step]["expect"]["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["name"] == "levelChanged")
            .nth(nth)
            .unwrap()["fields"]
            .clone();
        (
            common::num(&e[5]) as u64,
            common::num(&e[6]),
            common::num(&e[7]),
            e[8].as_bool().unwrap(),
            e[4].as_u64().unwrap(),
        )
    };
    let dave = MyOrder {
        account: "dave".into(),
        at: (1, 1, 801, -3, 0),
        s: 4_000_000,
        acc0: 0,
        taken: 0,
    };
    let bob = MyOrder {
        account: "bob".into(),
        at: (1, 1, 801, -3, 0),
        s: 6_000_000,
        acc0: 0,
        taken: 0,
    };
    // The take of 9,999,900 at 100.125 paid the level 1,001,239,988.
    let (r, s, acc, open, g) = level(4, 0);
    assert_eq!((r, s, open, g), (100, 10_000_000, true, 0));
    assert_eq!(acc, (1_001_239_988u128 << 64) / 10_000_000);
    // floor(4,000,000 * 100 / 10,000,000) = 40 and floor(0.4 * 1,001,239,988) = 400,495,995.
    assert_eq!(derive(&dave, (r, s, acc, open)), (40, 400_495_995));
    assert_eq!(derive(&bob, (r, s, acc, open)), (60, 600_743_992));
    // Alice's joining order closes generation 0 and opens generation 1: two events.
    assert_eq!(level(5, 0), (100, 10_000_000, acc, false, 0));
    assert_eq!(level(5, 1), (50_000, 50_000, 0, true, 1));
    // Bob's cancel in the closed generation: its figures again, unchanged
    // (frozen at the close), so dave still derives 40 and 400,495,995.
    assert_eq!(level(6, 0), (100, 10_000_000, acc, false, 0));
    assert_eq!(
        common::transfers(&v, 6),
        vec![
            common::t("ex.ex.19.4315743009", "ex.bob.16.0", 1, "60"),
            common::t("ex.ex.22.1", "ex.bob.16.0", 2, "600743992")
        ]
    );
    assert_eq!(
        common::transfers(&v, 7)[0],
        common::t("ex.ex.22.1", "ex.dave.16.0", 2, "400495995")
    );
    assert_eq!(
        common::transfers(&v, 7)[1],
        common::t("ex.ex.19.4315743009", "ex.dave.16.0", 1, "40")
    );
    // List 13 (iii): the swept closed generation says so once, R 0, S 0,
    // not open; a picture drops it.
    let gone: Vec<_> = v["steps"][7]["expect"]["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["name"] == "levelChanged")
        .collect();
    assert_eq!(gone.len(), 1);
    assert_eq!(level(7, 0), (0, 0, acc, false, 0));
}

/// Events 0, 3, 5, 6 as list (8) writes them, with typed values.
#[test]
fn the_new_events_and_fields() {
    let v = common::run("events-report-config");
    let events = |step: usize| -> Vec<(String, Value)> {
        v["steps"][step]["expect"]["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| (e["name"].as_str().unwrap().to_string(), e["fields"].clone()))
            .collect()
    };
    let j = |text: &str| serde_json::from_str::<Value>(text).unwrap();
    // Rule 0: the balance whether the row was opened by this action or not.
    assert_eq!(
        events(0),
        vec![("balanceChanged".to_string(), j(r#"["erin", 1, "0"]"#))]
    );
    assert_eq!(events(1), events(0));
    // Rule 13: nothing for a row that is not open; the balance, absolute, after a deposit and a withdrawal.
    assert!(events(2).is_empty() && v["steps"][2]["expect"]["refused"].is_null());
    assert!(
        events(3).is_empty() && events(5).is_empty(),
        "a person's own transfer is not an action of ex"
    );
    assert_eq!(
        events(4),
        vec![("balanceChanged".to_string(), j(r#"["erin", 1, "300"]"#))]
    );
    assert_eq!(
        events(6),
        vec![("balanceChanged".to_string(), j(r#"["erin", 1, "200"]"#))]
    );
    assert_eq!(common::refused(&v, 7), "no token");
    // Event 0: (market, base, quote, feePpm, shareToken, basePrecision, sidePoolOf).
    assert_eq!(
        events(8)[0],
        ("marketCreated".to_string(), j("[1, 1, 2, 1000, 3, 4, 0]"))
    );
    assert_eq!(
        events(9)[0],
        ("marketCreated".to_string(), j("[2, 3, 2, 3000, 4, 4, 1]"))
    );
    assert_eq!(
        events(10)[0],
        ("marketCreated".to_string(), j("[3, 1, 3, 0, 5, 4, 1]"))
    );
    // E8: base, quote, then the share token, after everything else.
    let names: Vec<String> = events(9).into_iter().map(|e| e.0).collect();
    assert_eq!(
        names,
        [
            "marketCreated",
            "poolChanged",
            "balanceChanged",
            "balanceChanged",
            "balanceChanged"
        ]
    );
    assert_eq!(
        events(9)[2..],
        [
            (
                "balanceChanged".to_string(),
                j(r#"["alice", 3, "999000000"]"#)
            ),
            (
                "balanceChanged".to_string(),
                j(r#"["alice", 2, "9899800000000"]"#)
            ),
            (
                "balanceChanged".to_string(),
                j(r#"["alice", 4, "1000000"]"#)
            )
        ]
    );
    // Rule 11.
    assert_eq!(common::refused(&v, 11), "not owner");
    assert_eq!(events(12), vec![("configChanged".to_string(), j("[5]"))]);

    // Rule 4: `traded` from an entry whose conversion traded, and only then.
    let v = common::run("events-enter-conversion");
    let traded = |step: usize| {
        v["steps"][step]["expect"]["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["name"] == "traded")
            .map(|e| e["fields"].clone())
    };
    assert_eq!(traded(1), None);
    let r = common::result(&v, 4);
    let t = traded(4).expect("the conversion traded");
    assert_eq!(
        (t[1].as_u64(), &t[2], &t[3], &t[4]),
        (
            Some(0),
            &r["bought"]["base"],
            &r["sold"]["quote"],
            &r["fee"]
        )
    );
    assert_eq!(
        (common::num(&t[5]) + 1001, t[6].as_u64()),
        (common::num(&t[2]), Some(1)),
        "1,001 from bob's ask, the rest from the pool"
    );
    let t = traded(5).expect("the conversion traded");
    let r = common::result(&v, 5);
    assert_eq!(
        (t[1].as_u64(), &t[2], &t[3]),
        (Some(1), &r["sold"]["base"], &r["bought"]["quote"])
    );
}

/// `seq` = block << 32 | the number of the trade in the block, over the
/// whole service: two trades in one block, on two markets, are 0 and 1.
#[test]
fn the_sequence_of_trades() {
    let mut m = common::state("events-report-config", 13);
    let take = |market| ex_model::Action::Take {
        market,
        mode: 0,
        side: 0,
        amount: 1000,
        worst_price: ex_model::Ratio {
            quote: u64::MAX,
            base: 1,
        },
        at_least: 0,
    };
    let seq = |out: &ex_model::Outcome| {
        out.events.iter().find_map(|e| {
            if let Event::Traded { seq, .. } = e {
                Some(*seq)
            } else {
                None
            }
        })
    };
    m.at_block(7);
    let a = m.apply(1, "alice", &take(1)).unwrap();
    // A refused action and one that does not trade use no number.
    assert!(m.apply(1, "alice", &take(9)).is_err());
    m.apply(1, "alice", &ex_model::Action::Report { token: 1 })
        .unwrap();
    let b = m.apply(1, "alice", &take(3)).unwrap();
    m.at_block(7);
    let c = m.apply(1, "alice", &take(1)).unwrap();
    m.at_block(9);
    let d = m.apply(1, "alice", &take(1)).unwrap();
    assert_eq!(
        [seq(&a), seq(&b), seq(&c), seq(&d)],
        [
            Some(7 << 32),
            Some(7 << 32 | 1),
            Some(7 << 32 | 2),
            Some(9 << 32)
        ]
    );
}

/// Rule 3's proxy clause, which no chain can reach (Tokens creates no
/// proxied token with the three settings): held here, in the model only.
/// And the ledger refuses, at set-up, what Tokens would refuse.
#[test]
fn what_tokens_would_not_create() {
    use ex_model::ledger::{flags, terms};
    use ex_model::{Action, Address, Ledger, Model, Token};
    let token = |precision, flags, may_proxy| Token {
        precision,
        flags,
        may_proxy,
        issuer: "issuer".into(),
        supply: 0,
        denies_ex: false,
    };
    let mut l = Ledger::default();
    assert!(l.create(1, token(8, flags::LISTABLE, 0)).is_ok());
    assert!(l
        .create(2, token(9, flags::LISTABLE, 0))
        .unwrap_err()
        .contains("precision"));
    assert!(l
        .create(2, token(4, flags::LISTABLE, flags::PROXY_ACCEPT))
        .unwrap_err()
        .contains("proxied"));
    assert!(l
        .create(2, token(4, flags::UNFREEZABLE, flags::PROXY_TRANSFER))
        .unwrap_err()
        .contains("proxied"));
    assert!(l.create(2, token(4, 0, flags::PROXY_TRANSFER)).is_ok());
    // A token's whole supply fits a u64.
    assert!(l
        .issue(&Address::spot("alice"), 1, u64::MAX - 5, terms::SPOT)
        .is_ok());
    assert!(l.issue(&Address::spot("bob"), 1, 5, terms::SPOT).is_ok());
    assert_eq!(
        l.issue(&Address::spot("bob"), 1, 1, terms::SPOT)
            .unwrap_err(),
        "token 1: max issued supply exceeded"
    );
    // The vector reader goes through the same door.
    let mut v = common::file("create-precisions");
    v["tokens"][2]["precision"] = 18.into();
    assert!(vector::setup(&v).unwrap_err().contains("precision 18"));
    let mut v = common::file("rejected-listing");
    v["tokens"][2]["flags"] = 7.into();
    assert!(vector::setup(&v).unwrap_err().contains("proxied"));
    assert!(common::file("rejected-proxy-rule")["modelOnly"].is_string());
    let mut v = common::file("rounding-wide-shares");
    v["funds"][2]["spot"] = (3u64 << 62).to_string().into();
    assert!(vector::setup(&v)
        .unwrap_err()
        .contains("max issued supply exceeded"));

    // The clause itself, on a ledger built past the door.
    let mut l = Ledger::default();
    for (id, proxy) in [
        (1, 0),
        (2, 0),
        (5, flags::PROXY_ACCEPT),
        (6, flags::PROXY_TRANSFER),
        (7, 4),
    ] {
        l.tokens.insert(id, token(4, flags::LISTABLE, proxy));
        l.accepted.insert(id);
        l.fund(&Address::spot("alice"), id, 10_000_000, terms::SPOT);
    }
    let m = Model::new(l);
    let create = |base, quote| Action::CreateMarket {
        base,
        quote,
        base_amount: 1_000_000,
        quote_amount: 1_000_000,
        fee_ppm: 1000,
    };
    assert_eq!(
        m.step(1, "alice", &create(5, 2)).unwrap_err(),
        "token not listable"
    );
    assert_eq!(
        m.step(1, "alice", &create(1, 6)).unwrap_err(),
        "token not listable"
    );
    assert!(
        m.step(1, "alice", &create(7, 2)).is_ok(),
        "a proxy right other than TRANSFER and ACCEPT is not the rule's"
    );
    assert!(m.step(1, "alice", &create(1, 2)).is_ok());
}

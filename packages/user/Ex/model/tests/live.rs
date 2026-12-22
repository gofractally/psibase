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
        events > 1500 && compared > 2000,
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
    // (What the generation is due and how many orders it has, as the event says them.)
    let due = |step: usize, nth: usize| {
        let e = v["steps"][step]["expect"]["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["name"] == "levelChanged")
            .nth(nth)
            .unwrap()["fields"]
            .clone();
        (common::num(&e[9]) as u64, e[10].as_u64().unwrap() as u32)
    };
    let dave = MyOrder {
        account: "dave".into(),
        at: (1, 1, 801, -3, 0),
        s: 4_000_000,
        acc0: 0,
    };
    let bob = MyOrder {
        account: "bob".into(),
        at: (1, 1, 801, -3, 0),
        s: 6_000_000,
        acc0: 0,
    };
    // The take of 9,999,900 at 100.125 paid the level 1,001,239,988.
    let (r, s, acc, open, g) = level(4, 0);
    assert_eq!((r, s, open, g), (100, 10_000_000, true, 0));
    assert_eq!(acc, (1_001_239_988u128 << 64) / 10_000_000);
    // floor(4,000,000 * 100 / 10,000,000) = 40 and floor(0.4 * 1,001,239,988) = 400,495,995:
    // two orders share the generation, each by its shares.
    assert_eq!(due(4, 0), (1_001_239_988, 2));
    assert_eq!(
        derive(&dave, (r, s, acc, open), due(4, 0)),
        (40, 400_495_995)
    );
    assert_eq!(
        derive(&bob, (r, s, acc, open), due(4, 0)),
        (60, 600_743_992)
    );
    // Alice's joining order closes generation 0 and opens generation 1: two events.
    assert_eq!(level(5, 0), (100, 10_000_000, acc, false, 0));
    assert_eq!(level(5, 1), (50_000, 50_000, 0, true, 1));
    // Bob's cancel in the closed generation: its R, S and acc again,
    // unchanged (frozen at the close). What it is due and how many orders
    // it has are never frozen: bob was paid 600,743,992 and is gone.
    assert_eq!(level(6, 0), (100, 10_000_000, acc, false, 0));
    assert_eq!(due(5, 0), (1_001_239_988, 2));
    assert_eq!(due(6, 0), (400_495_996, 1));
    assert_eq!(
        common::transfers(&v, 6),
        vec![
            common::t("ex.ex.19.4315743009", "ex.bob.16.0", 1, "60"),
            common::t("ex.ex.22.1", "ex.bob.16.0", 2, "600743992")
        ]
    );
    // Dave is then ALONE in the generation and is paid ALL that is left
    // of its `due` (point 6, 3): 1,001,239,988 - 600,743,992 = 400,495,996,
    // the 400,495,995 by his shares and the atom the two roundings left.
    // SHOWN = PAID: the event of bob's leaving says that `due` and that
    // one order is left, so what dave derives is what he is then paid.
    let (r, s, acc, open, _) = level(6, 0);
    assert_eq!(
        derive(&dave, (r, s, acc, open), due(6, 0)),
        (40, 400_495_996)
    );
    assert_eq!(
        common::transfers(&v, 7)[0],
        common::t("ex.ex.22.1", "ex.dave.16.0", 2, "400495996")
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

/// Events 0, 3, 6 as list (8) writes them, with typed values.
#[test]
fn the_new_events_and_fields() {
    let v = common::run("events-open-config");
    let events = |step: usize| -> Vec<(String, Value)> {
        v["steps"][step]["expect"]["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| (e["name"].as_str().unwrap().to_string(), e["fields"].clone()))
            .collect()
    };
    let j = |text: &str| serde_json::from_str::<Value>(text).unwrap();
    // Rule 0: `open` says nothing, whether it opened the row or not; and a person's own transfer is not an action of ex.
    // (A balance is the token service's to say: `ex` has no event for it.)
    assert!((0..4)
        .all(|step| events(step).is_empty() && v["steps"][step]["expect"]["refused"].is_null()));
    assert_eq!(common::refused(&v, 4), "no token");
    // Event 0: (market, base, quote, feePpm, shareToken, basePrecision, sidePoolOf,
    // quotePrecision, baseName, quoteName); the two names always, empty when none was given.
    assert_eq!(
        events(5)[0],
        (
            "marketCreated".to_string(),
            j(r#"[1, 1, 2, 1000, 3, 4, 0, 4, "", ""]"#)
        )
    );
    assert_eq!(
        events(6)[0],
        (
            "marketCreated".to_string(),
            j(r#"[2, 3, 2, 3000, 4, 4, 1, 4, "", ""]"#)
        )
    );
    assert_eq!(
        events(7)[0],
        (
            "marketCreated".to_string(),
            j(r#"[3, 1, 3, 0, 5, 4, 1, 4, "", ""]"#)
        )
    );
    // A market's creation says the market and its pool, and nothing of anybody's balance.
    let names: Vec<String> = events(6).into_iter().map(|e| e.0).collect();
    assert_eq!(names, ["marketCreated", "poolChanged"]);
    // Rule 11.
    assert_eq!(common::refused(&v, 8), "not owner");
    // (Both figures of the configuration: the level limit set, the least take as it stands.)
    assert_eq!(
        events(9),
        vec![("configChanged".to_string(), j(r#"[5, "10000"]"#))]
    );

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

/// LIST (17): every transfer of a trade names it, and nothing else does.
/// `data.t` is the `seq` the action's `traded` carries: of a take, of a
/// placing that traded (its rest too) and of an entry that converted. A
/// transfer of anything else (a creation, a placing that did not trade, a
/// cancel, a claim, an entry in the pool's own proportion) names none.
/// And THE HOLE the join found (`history-two-takes-one-second`): in a
/// market with no fee, dave's take wholly from a level and, in the same
/// second, his take wholly from the pool are equal in every figure their
/// transfers carry but `t`.
#[test]
fn every_transfer_of_a_trade_names_it_and_no_other_does() {
    let v = common::run("history-two-takes-one-second");
    let named = |v: &Value, step: usize| -> Vec<Option<u128>> {
        common::expect(v, step)["transfers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["data"].get("t").map(common::num))
            .collect()
    };
    let seq = |v: &Value, step: usize| {
        common::expect(v, step)["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["name"] == "traded")
            .map(|e| common::num(&e["fields"][9]))
    };
    // Carol's take; dave's two; erin's sale; frank's placing that traded, with its rest.
    for (step, transfers) in [(2, 4), (3, 2), (4, 2), (5, 2), (6, 5)] {
        let t = seq(&v, step).expect("the action traded");
        assert_eq!(named(&v, step), vec![Some(t); transfers], "step {step}");
    }
    assert_eq!(
        common::expect(&v, 6)["transfers"][4]["data"]["w"],
        "place",
        "the rest of a placing that traded names the trade"
    );
    // The creation, a placing that did not trade, a cancel, two claims: no trade, no `t`.
    for (step, transfers) in [(0, 3), (1, 1), (7, 1), (8, 1), (9, 1)] {
        assert_eq!(
            (seq(&v, step), named(&v, step)),
            (None, vec![None; transfers]),
            "step {step}"
        );
    }
    // The hole: the same second, the same figures; the first from the level alone, the second from the pool alone.
    let (first, second) = (common::result(&v, 3), common::result(&v, 5));
    assert_eq!(
        (
            v["steps"][3]["time"].clone(),
            v["steps"][3]["sender"].clone()
        ),
        (
            v["steps"][5]["time"].clone(),
            v["steps"][5]["sender"].clone()
        )
    );
    assert_eq!(
        (&first["base"], &first["quote"], &first["fee"]),
        (&second["base"], &second["quote"], &second["fee"])
    );
    assert_eq!(
        (
            first["levels"].as_u64(),
            second["levels"].as_u64(),
            common::num(&first["fee"])
        ),
        (Some(1), Some(0), 0)
    );
    let legs = |step: usize| -> Vec<Vec<Value>> {
        common::expect(&v, step)["transfers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| {
                ["w", "mk", "s", "o", "b", "q"]
                    .iter()
                    .map(|k| t["data"][*k].clone())
                    .collect()
            })
            .collect()
    };
    let four: Vec<Vec<Value>> = legs(3).into_iter().chain(legs(5)).collect();
    assert_eq!(
        four.iter()
            .map(|l| l[0].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["fill", "pay", "pay", "fill"],
        "the four follow one another as ONE take's would"
    );
    assert!(
        four.iter().all(|l| l[1..] == four[0][1..]),
        "equal in market, side, order, base and quote"
    );
    assert_ne!(seq(&v, 3), seq(&v, 5), "two trades, two numbers");

    // An entry: one that converted names its trade in every transfer; one in the pool's own proportion names none.
    let v = common::run("events-enter-conversion");
    assert_eq!(
        (seq(&v, 1), named(&v, 1).iter().flatten().count()),
        (None, 0)
    );
    for step in [4, 5] {
        let t = seq(&v, step).expect("the conversion traded");
        assert!(
            !named(&v, step).is_empty() && named(&v, step).iter().all(|n| *n == Some(t)),
            "step {step}: {:?}",
            named(&v, step)
        );
    }
}

/// `seq` = block << 32 | the number of the trade in the block, over the
/// whole service: two trades in one block, on two markets, are 0 and 1.
#[test]
fn the_sequence_of_trades() {
    let mut m = common::state("events-open-config", 10);
    // (Takes of 1,000 atoms: under the default least take, which is not what is looked at here.)
    m.min_take = 1;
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
    m.apply(1, "alice", &ex_model::Action::Open { token: 1 })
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
        base_name: String::new(),
        quote_name: String::new(),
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

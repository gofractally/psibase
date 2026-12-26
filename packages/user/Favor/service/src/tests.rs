use super::*;
use psibase::account;
fn line(id: u64, a: AccountNumber, b: AccountNumber) -> Line {
    let (low, high, _) = pair_key(favor_core::USD, a, b);
    Line {
        id,
        unit: favor_core::USD,
        low,
        high,
        low_limit: 1000,
        high_limit: 1000,
        // Each takes whatever the other extends: what is extended decides
        // (the tests of the acceptance set these themselves).
        low_accept: routing::MAX_AMOUNT,
        high_accept: routing::MAX_AMOUNT,
        balance: 0,
        low_fee: 10000,
        high_fee: 10000,
        low_forward: true,
        high_forward: true,
        low_class: class::OWN,
        high_class: class::OWN,
        room_into_low: 0,
        room_into_high: 0,
        revision: 1,
    }
}
fn sample() -> (Envelope, Vec<Line>) {
    let a = account!("alice");
    let b = account!("bob");
    let c = account!("carol");
    let lines = vec![line(1, a, b), line(2, b, c)];
    let context = Context {
        epoch: 1,
        payer: a.value,
        payee: c.value,
        unit: favor_core::USD.0,
        amount: 100,
        total: 101,
        expires_at: 123,
        reference: *b"sample-reference",
        request: None,
    };
    let encoded = Envelope::seal(
        &[42; 32],
        context,
        &[
            (
                a.value,
                Hop {
                    line: 1,
                    amount: 101,
                    revision: 1,
                    end: false,
                },
            ),
            (
                b.value,
                Hop {
                    line: 2,
                    amount: 100,
                    revision: 1,
                    end: true,
                },
            ),
        ],
        &[17; crypto::RANDOM],
    )
    .unwrap();
    (Envelope::parse(&encoded).unwrap(), lines)
}
fn validate(e: &Envelope, lines: &[Line]) -> Result<Vec<Transfer>, &'static str> {
    validate_route(e, &[42; 32], |id| {
        lines.iter().find(|l| l.id == id).cloned()
    })
}
#[test]
fn execution_reads_only_route_rows() {
    let (e, lines) = sample();
    let mut reads = 0;
    let t = validate_route(&e, &[42; 32], |id| {
        reads += 1;
        lines.iter().find(|l| l.id == id).cloned()
    })
    .unwrap();
    assert_eq!(reads, 2);
    assert_eq!(t.len(), 2);
    assert_eq!(t[0].amount - t[1].amount, 1);
}
#[test]
fn changed_line_settings_invalidate_quote() {
    let (e, mut lines) = sample();
    lines[1].revision += 1;
    assert!(validate(&e, &lines).is_err());
}
#[test]
fn insufficient_current_capacity_invalidates_quote() {
    let (e, mut lines) = sample();
    lines[0].low_limit = 0;
    lines[0].high_limit = 0;
    assert!(validate(&e, &lines).is_err());
}
#[test]
fn forwarding_pause_invalidates_quote() {
    let (e, mut lines) = sample();
    lines[1].low_forward = false;
    lines[1].high_forward = false;
    assert!(validate(&e, &lines).is_err());
}
#[test]
fn current_fees_are_verified_even_with_same_revision() {
    let (e, mut lines) = sample();
    lines[1].low_fee = 20000;
    lines[1].high_fee = 20000;
    assert!(validate(&e, &lines).is_err());
}
#[test]
fn unit_substitution_rejected() {
    // A way sealed in one unit is never applied to a tie in another.
    let (e, mut lines) = sample();
    lines[1].unit = favor_core::BTC;
    assert!(validate(&e, &lines).is_err());
    let (e, mut lines) = sample();
    lines[0].unit = favor_core::EUR;
    assert!(validate(&e, &lines).is_err());
}
#[test]
fn missing_row_is_generic_failure() {
    let (e, lines) = sample();
    assert_eq!(validate(&e, &lines[..1]).unwrap_err(), INVALID);
}
#[test]
fn one_sided_good_will_and_a_favor_returned() {
    let a = account!("alice");
    let b = account!("bob");
    let mut l = line(1, a, b);
    l.low_limit = 100;
    l.high_limit = 0;
    assert_eq!(capacity(&l, l.low), 0);
    assert_eq!(capacity(&l, l.high), 100);
    l.balance = 5;
    assert_eq!(capacity(&l, l.low), 5);
    assert_eq!(capacity(&l, l.high), 95);
    l.low_limit = 0;
    assert_eq!(capacity(&l, l.high), 0);
    assert_eq!(capacity(&l, l.low), 5);
}
/// What is in effect is the smaller of what one extends and what the
/// other accepts: an offer nobody accepted carries nothing, accepting a
/// part makes that part the room, and what stands stays usable the other
/// way whatever is accepted.
#[test]
fn what_is_in_effect_is_the_smaller_of_the_offer_and_the_acceptance() {
    let a = account!("alice");
    let b = account!("bob");
    let mut l = line(1, a, b);
    let (low, high) = (l.low, l.high);
    // The low side extends 1000; the high side has accepted nothing.
    l.low_limit = 1000;
    l.high_limit = 0;
    l.high_accept = 0;
    assert_eq!(in_effect(&l, high), 0);
    assert_eq!(capacity(&l, high), 0);
    assert_eq!(capacity(&l, low), 0);
    // It accepts 300: that much is in effect, and no more.
    l.high_accept = 300;
    assert_eq!(in_effect(&l, high), 300);
    assert_eq!(capacity(&l, high), 300);
    assert_eq!(capacity(&l, low), 0);
    // Accepting more than is extended adds nothing.
    l.high_accept = routing::MAX_AMOUNT;
    assert_eq!(capacity(&l, high), 1000);
    // With 200 standing in the low side's favor: the high side has 100
    // left of the 300 it accepts, and the low side can be shown 200 back.
    l.high_accept = 300;
    l.balance = 200;
    assert_eq!(capacity(&l, high), 100);
    assert_eq!(capacity(&l, low), 200);
    // Lowered below what stands: nothing more, and what stands is kept
    // (the room is never below nothing).
    l.high_accept = 50;
    assert_eq!(capacity(&l, high), 0);
    assert_eq!(capacity(&l, low), 200);
    // The low side's acceptance is about what the HIGH side extends.
    l.high_limit = 400;
    l.low_accept = 10;
    assert_eq!(in_effect(&l, low), 10);
    assert_eq!(capacity(&l, low), 210);
}
/// The class of a side that has not acted follows the account's own ties
/// with the other, in any unit; a side that acted or was put aside keeps
/// its class.
#[test]
fn a_side_that_has_not_acted_is_classed_by_the_accounts_own_ties() {
    let a = account!("alice");
    let b = account!("bob");
    let mut usd = line(1, a, b);
    usd.low_class = class::OWN;
    usd.high_class = class::OFFERED_BY_OTHERS;
    let mut rows = vec![usd.clone()];
    reclassed(&mut rows);
    assert_eq!(rows[0].high_class, class::OFFERED_BY_OTHERS);
    // The high side has a tie of its own with the low one in another
    // unit: the offer is one of somebody it knows.
    let mut hour = line(2, a, b);
    hour.unit = favor_core::HOUR;
    hour.low_class = class::OFFERED;
    hour.high_class = class::OWN;
    let mut rows = vec![usd.clone(), hour.clone()];
    reclassed(&mut rows);
    assert_eq!(rows[0].high_class, class::OFFERED);
    assert_eq!(rows[0].low_class, class::OWN);
    assert_eq!(rows[1].low_class, class::OFFERED);
    assert_eq!(rows[1].high_class, class::OWN);
    // That tie gone, it is an offer of somebody else again.
    let mut rows = vec![rows[0].clone()];
    reclassed(&mut rows);
    assert_eq!(rows[0].high_class, class::OFFERED_BY_OTHERS);
    // What was put aside stays put aside either way.
    usd.high_class = class::ASIDE;
    let mut rows = vec![usd, hour];
    reclassed(&mut rows);
    assert_eq!(rows[0].high_class, class::ASIDE);
}
#[test]
fn rejects_authenticated_but_invalid_route_structure() {
    let (e, lines) = sample();
    let a = e.context.payer;
    let b = account!("bob").value;
    for hops in [
        vec![(
            a,
            Hop {
                line: 1,
                amount: 101,
                revision: 1,
                end: true,
            },
        )],
        vec![
            (
                a,
                Hop {
                    line: 1,
                    amount: 100,
                    revision: 1,
                    end: false,
                },
            ),
            (
                b,
                Hop {
                    line: 2,
                    amount: 100,
                    revision: 1,
                    end: true,
                },
            ),
        ],
        vec![
            (
                a,
                Hop {
                    line: 1,
                    amount: 101,
                    revision: 1,
                    end: false,
                },
            ),
            (
                b,
                Hop {
                    line: 1,
                    amount: 100,
                    revision: 1,
                    end: true,
                },
            ),
        ],
    ] {
        let encoded =
            Envelope::seal(&[42; 32], e.context.clone(), &hops, &[7; crypto::RANDOM]).unwrap();
        assert!(validate(&Envelope::parse(&encoded).unwrap(), &lines).is_err());
    }
}
#[test]
fn crypto_benchmark_seven_hops() {
    let names = [
        account!("alice").value,
        account!("bob").value,
        account!("carol").value,
        account!("dan").value,
        account!("erin").value,
        account!("frank").value,
        account!("grace").value,
    ];
    let mut c = sample().0.context;
    c.payee = account!("heidi").value;
    c.total = 100;
    let hops: Vec<_> = names
        .iter()
        .enumerate()
        .map(|(i, n)| {
            (
                *n,
                Hop {
                    line: i as u64 + 1,
                    amount: 100,
                    revision: 1,
                    end: i == 6,
                },
            )
        })
        .collect();
    let encoded = Envelope::seal(&[42; 32], c, &hops, &[17; crypto::RANDOM]).unwrap();
    let envelope = Envelope::parse(&encoded).unwrap();
    let start = std::time::Instant::now();
    for _ in 0..1000 {
        envelope.authenticate(&[42; 32]).unwrap();
        for (i, n) in names.iter().enumerate() {
            std::hint::black_box(envelope.open(&[42; 32], *n, i).unwrap());
        }
    }
    eprintln!("Seven-hop authentication + decryption: {:?} per payment (native debug; WASM benchmark separately required)",start.elapsed()/1000);
}

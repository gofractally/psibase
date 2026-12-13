//! CANCELLING AN ISSUANCE (`ONE-TRANSFER-DESIGN.md`, section of that
//! name), held: who may cancel and when; that from then on nothing of
//! the token moves, for anybody, its issuer included; and the sweep:
//! who, when, how much at a time, what each item removed does to the
//! token's totals, when the record goes, and that nothing is stranded
//! once it has.

use crate::actions::{Action, SweepItem};
use crate::events::{Audience, Event};
use crate::ledger::{Addr, IconType, Ledger};
use crate::model::{MemLedger, SERVICE, SYMBOLS};
use crate::view::snapshot;
use crate::{
    proxy, terms, token_flag, Account, Amount, Error, Holder, State, Tid, MAX_CANCEL_DAYS,
    MAX_SWEEP,
};
use std::collections::BTreeSet;

const ISSUER: Account = 10;
const ALICE: Account = 11;
const BOB: Account = 12;
const STRANGER: Account = 13;
const DAY: u32 = 86_400;
/// A kind ALICE offers.
const POCKET: u8 = 40;

fn own(account: Account) -> Addr {
    Addr::own(account)
}

fn transfer(token: Tid, from: Addr, to: Addr, amount: Amount) -> Action {
    Action::Transfer {
        token,
        from,
        to,
        amount,
        memo: "m".into(),
        data: Vec::new(),
        flags: 0,
        terms: 0,
    }
}

/// A token of ISSUER's with rows of every sort: balances (one empty),
/// an escrow, a transfer that waits, an offer, a holder record, an icon,
/// a symbol, and something retired.
fn world(flags: u8, may_proxy: u8) -> (MemLedger, Tid) {
    let mut l = MemLedger::default();
    l.accounts
        .extend([ISSUER, ALICE, BOB, STRANGER, SERVICE, SYMBOLS]);
    l.files.insert([1; 32], 100);
    let t = l
        .push(
            ISSUER,
            &Action::Create {
                precision: 0,
                max_issued: 10_000,
                flags,
                may_proxy,
            },
        )
        .unwrap()
        .unwrap();
    l.push(
        ISSUER,
        &Action::Mint {
            token: t,
            amount: 1_000,
            memo: String::new(),
        },
    )
    .unwrap();
    l.push(ALICE, &Action::Accept { token: t }).unwrap();
    l.push(
        ALICE,
        &Action::SetState {
            token: t,
            state: State::Accept,
        },
    )
    .unwrap();
    l.push(BOB, &Action::Accept { token: t }).unwrap();
    l.push(ISSUER, &transfer(t, own(ISSUER), own(ALICE), 300))
        .unwrap();
    // (BOB asks: this one waits, held under the issuer.)
    l.push(ISSUER, &transfer(t, own(ISSUER), own(BOB), 50))
        .unwrap();
    l.push(
        ALICE,
        &Action::SetOffer {
            token: t,
            kind: POCKET,
            terms: Some(terms::DEFAULT | terms::KEEP_ZERO),
        },
    )
    .unwrap();
    l.push(
        ALICE,
        &transfer(t, own(ALICE), Addr::escrow(ALICE, BOB, POCKET), 20),
    )
    .unwrap();
    l.push(
        ALICE,
        &Action::Burn {
            token: t,
            amount: 30,
            memo: String::new(),
        },
    )
    .unwrap();
    if may_proxy & proxy::ACCEPT != 0 {
        l.push(
            ISSUER,
            &Action::SetHolder {
                token: t,
                account: STRANGER,
                holder: Some(Holder::Rejected),
            },
        )
        .unwrap();
    }
    l.push(
        ISSUER,
        &Action::SetIcon {
            token: t,
            hash: [1; 32],
            kind: IconType::Png,
        },
    )
    .unwrap();
    l.push(
        SYMBOLS,
        &Action::SetSymbol {
            token: t,
            symbol: 700,
        },
    )
    .unwrap();
    l.check(t);
    l.events.clear();
    (l, t)
}

fn plain() -> (MemLedger, Tid) {
    world(0, 0)
}

fn waiting(l: &MemLedger, t: Tid) -> Addr {
    l.escrows(t)
        .into_iter()
        .map(|(addr, _)| addr)
        .find(Addr::is_pending)
        .unwrap()
}

fn sweep(token: Tid, items: &[SweepItem]) -> Action {
    Action::Sweep {
        token,
        items: items.to_vec(),
    }
}

#[test]
fn only_the_issuer_cancels_where_it_kept_the_right_for_at_most_thirty_days_and_for_good() {
    let (mut l, t) = plain();
    for sender in [ALICE, STRANGER, SERVICE] {
        assert_eq!(
            l.push(sender, &Action::Cancel { token: t, days: 0 }),
            Err(Error::NotOwner)
        );
    }
    assert_eq!(
        l.push(ISSUER, &Action::Cancel { token: 99, days: 0 }),
        Err(Error::TokenNotFound)
    );
    assert_eq!(
        l.push(
            ISSUER,
            &Action::Cancel {
                token: t,
                days: MAX_CANCEL_DAYS + 1
            }
        ),
        Err(Error::BadDays)
    );
    assert_eq!(
        l.push(
            ISSUER,
            &Action::Cancel {
                token: t,
                days: 255
            }
        ),
        Err(Error::BadDays)
    );
    assert!(l.token(t).unwrap().live());
    // The record keeps the time from which anyone may sweep; everybody
    // is told.
    let before = l.token(t).unwrap();
    l.push(ISSUER, &Action::Cancel { token: t, days: 30 })
        .unwrap();
    let deadline = l.time + 30 * DAY;
    assert_eq!(
        l.token(t).unwrap(),
        crate::ledger::Token {
            cancelled: deadline,
            ..before
        }
    );
    assert_eq!(
        l.take_events(),
        vec![(Audience::Public, Event::Cancelled { token: t, deadline })]
    );
    // FOR GOOD: there is no second cancel (which could move the
    // deadline), and nothing takes it back.
    assert_eq!(
        l.push(ISSUER, &Action::Cancel { token: t, days: 0 }),
        Err(Error::Cancelled)
    );
    assert_eq!(l.token(t).unwrap().cancelled, deadline);
    l.check(t);

    // THE RIGHT GIVEN UP: at creation, or later, for good.
    let (mut l, t) = world(token_flag::UNCANCELLABLE, 0);
    assert_eq!(
        l.push(ISSUER, &Action::Cancel { token: t, days: 0 }),
        Err(Error::Uncancellable)
    );
    let (mut l, t) = plain();
    let index = token_flag::index(token_flag::UNCANCELLABLE);
    l.push(
        ISSUER,
        &Action::SetTokenConf {
            token: t,
            index,
            enabled: true,
        },
    )
    .unwrap();
    assert_eq!(
        l.push(
            ISSUER,
            &Action::SetTokenConf {
                token: t,
                index,
                enabled: false
            }
        ),
        Err(Error::OneWayFlag)
    );
    assert_eq!(
        l.push(ISSUER, &Action::Cancel { token: t, days: 0 }),
        Err(Error::Uncancellable)
    );
    assert!(l.token(t).unwrap().live());
    // Zero days: anyone may sweep from this very block. (The mark is
    // never 0, which means "live".)
    let (mut l, t) = plain();
    l.time = 0;
    l.push(ISSUER, &Action::Cancel { token: t, days: 0 })
        .unwrap();
    assert!(!l.token(t).unwrap().live());
}

/// One of every action there is, with arguments that a live token would
/// not refuse for their shape.
fn every_action(l: &MemLedger, t: Tid, sender: Account) -> Vec<Action> {
    let pocket = Addr::escrow(ALICE, BOB, POCKET);
    let held = waiting(l, t);
    let moved = |from, to| transfer(t, from, to, 1);
    let based = |from, to| Action::BaseTransfer {
        token: t,
        from,
        to,
        amount: 1,
        memo: String::new(),
        data: Vec::new(),
        flags: 0,
        terms: 0,
    };
    vec![
        Action::Mint {
            token: t,
            amount: 1,
            memo: String::new(),
        },
        Action::Burn {
            token: t,
            amount: 1,
            memo: String::new(),
        },
        moved(own(sender), own(if sender == ALICE { BOB } else { ALICE })),
        moved(own(ALICE), own(ISSUER)),
        moved(pocket, own(BOB)),
        moved(held, own(BOB)),
        moved(held, own(ISSUER)),
        moved(own(sender), Addr::retired(ISSUER)),
        Action::Transfer {
            token: t,
            from: own(sender),
            to: pocket,
            amount: 1,
            memo: String::new(),
            data: Vec::new(),
            flags: 0,
            terms: terms::DEFAULT | terms::KEEP_ZERO,
        },
        Action::Accept { token: t },
        Action::SetHolder {
            token: t,
            account: BOB,
            holder: None,
        },
        Action::SetHolder {
            token: t,
            account: BOB,
            holder: Some(Holder::Approved),
        },
        Action::SetState {
            token: t,
            state: State::Reject,
        },
        Action::SetOffer {
            token: t,
            kind: POCKET,
            terms: None,
        },
        Action::SetOffer {
            token: t,
            kind: POCKET + 1,
            terms: Some(terms::DEFAULT),
        },
        Action::SetOrder {
            token: t,
            addr: own(sender),
            on: true,
            terms: None,
        },
        Action::SetOrder {
            token: t,
            addr: pocket,
            on: false,
            terms: None,
        },
        Action::Freeze {
            token: t,
            addr: own(ALICE),
            frozen: true,
        },
        Action::Freeze {
            token: t,
            addr: own(ALICE),
            frozen: false,
        },
        Action::SetTokenConf {
            token: t,
            index: 0,
            enabled: true,
        },
        Action::SetTokenConf {
            token: t,
            index: 2,
            enabled: true,
        },
        Action::SetIcon {
            token: t,
            hash: [1; 32],
            kind: IconType::Png,
        },
        Action::RemoveIcon { token: t },
        Action::SetProxies {
            token: t,
            proxies: 0,
        },
        Action::SetProxies {
            token: t,
            proxies: proxy::TRANSFER,
        },
        Action::GiveUpProxy {
            token: t,
            bits: proxy::ALL,
        },
        based(own(ALICE), own(ISSUER)),
        based(own(ISSUER), own(ALICE)),
        Action::BaseSetOrder {
            token: t,
            addr: own(ISSUER),
            on: true,
            terms: None,
        },
        Action::BaseSetOffer {
            token: t,
            kind: POCKET,
            terms: Some(terms::DEFAULT),
        },
        Action::IssuerEvent {
            token: t,
            from: own(ALICE),
            to: own(BOB),
            amount: 1,
            memo: String::new(),
            data: Vec::new(),
        },
        Action::Cancel { token: t, days: 0 },
        Action::Cancel { token: t, days: 30 },
    ]
}

#[test]
fn after_the_cancel_every_action_of_the_token_is_refused_for_everybody_the_issuer_included() {
    // A plain token, and one that proxies everything (its base actions
    // and its handler are of no use either: nobody is even asked).
    for may_proxy in [0, proxy::ALL] {
        let flags = if may_proxy != 0 {
            token_flag::ISSUER_SEES_ALL
        } else {
            0
        };
        let (mut l, t) = world(flags, may_proxy);
        if may_proxy != 0 {
            l.push(
                ISSUER,
                &Action::SetProxies {
                    token: t,
                    proxies: proxy::ALL,
                },
            )
            .unwrap();
            l.issuer_services.insert(
                ISSUER,
                crate::model::Handler::new(|_, _, ask| panic!("asked {ask:?}")),
            );
        }
        l.push(ISSUER, &Action::Cancel { token: t, days: 5 })
            .unwrap();
        l.events.clear();
        let before = l.state.clone();
        for sender in [ISSUER, ALICE, BOB, STRANGER, SERVICE] {
            for action in every_action(&l, t, sender) {
                assert_eq!(
                    l.push(sender, &action),
                    Err(Error::Cancelled),
                    "{sender}: {action:?}"
                );
            }
        }
        // The symbol service puts no symbol on it, and may take off the
        // one it has (the symbol is the symbol service's to free).
        assert_eq!(
            l.push(
                SYMBOLS,
                &Action::SetSymbol {
                    token: t,
                    symbol: 701
                }
            ),
            Err(Error::Cancelled)
        );
        assert_eq!(l.state, before);
        assert!(l.events.is_empty() && l.asked.is_empty());
        l.push(
            SYMBOLS,
            &Action::SetSymbol {
                token: t,
                symbol: 0,
            },
        )
        .unwrap();
        assert_eq!(l.token(t).unwrap().symbol, 0);
        // READS STILL ANSWER: what was held is shown until it is swept.
        // (Where reads were proxied the issuer's service would be asked;
        // not here.)
        if may_proxy == 0 {
            assert_eq!(l.read(ALICE, t, &own(ALICE)), Ok(250));
            assert_eq!(l.read(BOB, t, &Addr::escrow(ALICE, BOB, POCKET)), Ok(20));
            assert_eq!(l.read(ISSUER, t, &Addr::retired(ISSUER)), Ok(30));
            assert_eq!(l.read(STRANGER, t, &own(ALICE)), Err(Error::Unauthorized));
        }
        l.check(t);
        // Other tokens go on: creating one still works, with a new number.
        let next = l
            .push(
                ISSUER,
                &Action::Create {
                    precision: 0,
                    max_issued: 1,
                    flags: 0,
                    may_proxy: 0,
                },
            )
            .unwrap()
            .unwrap();
        assert_eq!(next, t + 1);
        l.push(
            ISSUER,
            &Action::Mint {
                token: next,
                amount: 1,
                memo: String::new(),
            },
        )
        .unwrap();
    }
}

#[test]
fn a_cancelled_token_is_swept_by_its_issuer_at_once_and_by_anyone_from_the_deadline() {
    let (mut l, t) = plain();
    let row = [SweepItem::Row(own(BOB))];
    // A live token is not swept, by anybody; nor one that never was.
    for sender in [ISSUER, STRANGER] {
        assert_eq!(l.push(sender, &sweep(t, &row)), Err(Error::NotCancelled));
        assert_eq!(
            l.push(sender, &sweep(t, &[SweepItem::Record])),
            Err(Error::NotCancelled)
        );
        assert_eq!(
            l.push(sender, &sweep(t + 1, &row)),
            Err(Error::TokenNotFound)
        );
        assert_eq!(l.push(sender, &sweep(0, &row)), Err(Error::TokenNotFound));
    }
    l.push(ISSUER, &Action::Cancel { token: t, days: 3 })
        .unwrap();
    let deadline = l.token(t).unwrap().cancelled;
    assert_eq!(deadline, l.time + 3 * DAY);
    // Before the deadline: the issuer, and nobody else, a holder of the
    // very row neither.
    l.time = deadline - 1;
    for sender in [STRANGER, BOB, ALICE, SERVICE] {
        assert_eq!(
            l.push(sender, &sweep(t, &row)),
            Err(Error::NotYet),
            "{sender}"
        );
        assert_eq!(
            l.push(sender, &sweep(t, &[])),
            Err(Error::NotYet),
            "{sender}"
        );
    }
    assert!(l.row(t, &own(BOB)).is_some());
    l.push(ISSUER, &sweep(t, &row)).unwrap();
    assert_eq!(l.row(t, &own(BOB)), None);
    // From the deadline: anyone.
    l.time = deadline;
    l.push(STRANGER, &sweep(t, &[SweepItem::Row(own(ALICE))]))
        .unwrap();
    assert_eq!(l.row(t, &own(ALICE)), None);
    l.time = deadline + 400 * DAY;
    l.push(
        BOB,
        &sweep(t, &[SweepItem::Row(Addr::escrow(ALICE, BOB, POCKET))]),
    )
    .unwrap();
    l.check(t);

    // A BOUNDED BATCH: no more than `MAX_SWEEP` items in one call,
    // whether or not they are there.
    let many: Vec<SweepItem> = (0..=MAX_SWEEP as u64)
        .map(|i| SweepItem::Row(own(1_000 + i)))
        .collect();
    assert_eq!(l.push(ISSUER, &sweep(t, &many)), Err(Error::TooManyRows));
    l.push(ISSUER, &sweep(t, &many[..MAX_SWEEP])).unwrap();
    // What is not a row is not named.
    assert_eq!(
        l.push(ISSUER, &sweep(t, &[SweepItem::Row(Addr::retired(ISSUER))])),
        Err(Error::BadAddress)
    );
    assert_eq!(
        l.push(ISSUER, &sweep(t, &[SweepItem::Row(Addr::unissued(ISSUER))])),
        Err(Error::BadAddress)
    );
    assert_eq!(
        l.push(
            ISSUER,
            &sweep(t, &[SweepItem::Row(Addr::tagged(ALICE, ALICE, 0, 9))])
        ),
        Err(Error::BadAddress)
    );
}

#[test]
fn each_row_swept_lowers_what_is_issued_and_the_record_goes_when_no_funds_are_left() {
    let (mut l, t) = world(token_flag::ISSUER_SEES_ALL, proxy::ACCEPT);
    let pocket = Addr::escrow(ALICE, BOB, POCKET);
    let held = waiting(&l, t);
    let mut alice = snapshot(&l, ALICE, 0, &BTreeSet::new());
    l.push(ISSUER, &Action::Cancel { token: t, days: 0 })
        .unwrap();
    let deadline = l.token(t).unwrap().cancelled;
    // 1000 issued, 30 retired: 970 in rows.
    assert_eq!((l.totals(t).issued, l.totals(t).retired), (1_000, 30));
    assert_eq!(
        l.state
            .accepted
            .iter()
            .filter(|(token, _)| *token == t)
            .count(),
        3
    );
    l.take_events();

    // A row with funds: gone, with what it held; `issued` is lowered by
    // it, so the token's sum still holds. Its parties are told, and
    // everybody the new supply. An item that is not there is nothing.
    l.push(
        STRANGER,
        &sweep(
            t,
            &[
                SweepItem::Row(pocket),
                SweepItem::Row(pocket),
                SweepItem::Row(own(STRANGER)),
            ],
        ),
    )
    .unwrap();
    assert_eq!((l.row(t, &pocket), l.totals(t).issued), (None, 980));
    assert!(!l.state.by_trustee.contains(&(t, pocket)));
    l.check(t);
    let emitted = l.take_events();
    assert_eq!(
        emitted,
        vec![
            (
                Audience::of(&[ALICE, BOB]),
                Event::Swept {
                    token: t,
                    addr: pocket
                }
            ),
            (
                Audience::Public,
                Event::Supply {
                    token: t,
                    issued: 980,
                    retired: 30
                }
            ),
        ]
    );
    assert!(alice.apply_block(
        1,
        &[
            Event::Cancelled { token: t, deadline },
            emitted[0].1.clone(),
            emitted[1].1.clone()
        ]
    ));
    assert_eq!(alice.tokens[&t].cancelled, deadline);
    // A sweep that removes nothing writes nothing and tells nobody.
    let before = l.state.clone();
    l.push(
        STRANGER,
        &sweep(
            t,
            &[
                SweepItem::Row(pocket),
                SweepItem::Holder(BOB),
                SweepItem::Offer {
                    trustee: BOB,
                    kind: POCKET,
                },
            ],
        ),
    )
    .unwrap();
    assert_eq!(l.state, before);
    assert!(l.take_events().is_empty());

    // THE RECORD stays while funds are left, whoever asks; a refused
    // sweep keeps nothing of what it did before the refusal.
    for sender in [ISSUER, STRANGER] {
        assert_eq!(
            l.push(
                sender,
                &sweep(t, &[SweepItem::Row(held), SweepItem::Record])
            ),
            Err(Error::FundsLeft)
        );
    }
    assert_eq!(l.state, before);

    // An offer and a holder record: removed, and said as their ordinary
    // events say it.
    l.push(
        BOB,
        &sweep(
            t,
            &[
                SweepItem::Offer {
                    trustee: ALICE,
                    kind: POCKET,
                },
                SweepItem::Holder(STRANGER),
            ],
        ),
    )
    .unwrap();
    assert_eq!(
        (l.offer(ALICE, t, POCKET), l.holder(t, STRANGER)),
        (None, None)
    );
    assert_eq!(
        l.take_events(),
        vec![
            (
                Audience::Public,
                Event::OfferSet {
                    trustee: ALICE,
                    token: t,
                    kind: POCKET,
                    terms: None
                }
            ),
            (
                Audience::of(&[ISSUER, STRANGER]),
                Event::HolderSet {
                    token: t,
                    account: STRANGER,
                    issuer: ISSUER,
                    holder: 0
                }
            ),
        ]
    );
    // (For the next part: put both back as they were, and one row of
    // nothing.)
    l.state.offers.insert((ALICE, t, POCKET), terms::DEFAULT);
    l.state.holders.insert((t, STRANGER), Holder::Rejected);

    // The rows with funds and the record, in one call: the record last,
    // when what is issued is what was retired. With it go the totals,
    // the icon and its file's name, and the issuer's list entry. BOB's
    // balance, which holds nothing, is left behind.
    assert!(l.state.links.contains_key(&t));
    let funded = [
        SweepItem::Row(held),
        SweepItem::Row(own(ALICE)),
        SweepItem::Row(own(ISSUER)),
        SweepItem::Record,
    ];
    // (The record named before the rows that still hold funds: refused.)
    assert_eq!(
        l.push(
            STRANGER,
            &sweep(t, &[funded[3], funded[0], funded[1], funded[2]])
        ),
        Err(Error::FundsLeft)
    );
    l.push(STRANGER, &sweep(t, &funded)).unwrap();
    assert_eq!(l.token(t), None);
    assert!(!l.state.totals.contains_key(&t));
    assert_eq!(l.icon(t), None);
    assert!(!l.state.links.contains_key(&t));
    assert!(!l.state.issued.contains(&(ISSUER, t)));
    // (The list of who accepted loses each account as its balance goes.)
    assert_eq!(
        l.state
            .accepted
            .iter()
            .filter(|(token, _)| *token == t)
            .map(|(_, a)| *a)
            .collect::<Vec<_>>(),
        vec![BOB]
    );
    l.check(t);
    let emitted = l.take_events();
    assert_eq!(
        emitted,
        vec![
            (
                Audience::of(&[ISSUER, BOB]),
                Event::Swept {
                    token: t,
                    addr: held
                }
            ),
            (
                Audience::of(&[ALICE]),
                Event::Swept {
                    token: t,
                    addr: own(ALICE)
                }
            ),
            (
                Audience::of(&[ISSUER]),
                Event::Swept {
                    token: t,
                    addr: own(ISSUER)
                }
            ),
            (Audience::Public, Event::TokenRemoved { token: t }),
        ]
    );
    // The view follows: ALICE holds nothing of the token and knows no
    // such token.
    let mine: Vec<Event> = emitted
        .iter()
        .filter(|(audience, _)| audience.includes(Some(ALICE)))
        .map(|(_, e)| e.clone())
        .collect();
    assert!(alice.apply_block(2, &mine));
    let fresh = snapshot(&l, ALICE, 2, &BTreeSet::new());
    assert_eq!((&alice.rows, &alice.tokens), (&fresh.rows, &fresh.tokens));
    assert!(alice.rows.is_empty() && !alice.tokens.contains_key(&t));

    // NOTHING IS STRANDED once the record is gone: what is still stored
    // under the number (a row that holds nothing, an offer, a holder
    // record) is swept by ANYONE, at once.
    assert_eq!(
        l.push(ISSUER, &Action::Cancel { token: t, days: 0 }),
        Err(Error::TokenNotFound)
    );
    assert_eq!(
        l.push(BOB, &transfer(t, own(BOB), own(ALICE), 1)),
        Err(Error::TokenNotFound)
    );
    assert_eq!(
        l.push(STRANGER, &sweep(t, &[SweepItem::Record])),
        Err(Error::TokenNotFound)
    );
    l.time = 5;
    l.push(
        STRANGER,
        &sweep(
            t,
            &[
                SweepItem::Row(own(BOB)),
                SweepItem::Offer {
                    trustee: ALICE,
                    kind: POCKET,
                },
                SweepItem::Holder(STRANGER),
            ],
        ),
    )
    .unwrap();
    assert_eq!(
        l.take_events(),
        vec![
            (
                Audience::of(&[BOB]),
                Event::Swept {
                    token: t,
                    addr: own(BOB)
                }
            ),
            (
                Audience::Public,
                Event::OfferSet {
                    trustee: ALICE,
                    token: t,
                    kind: POCKET,
                    terms: None
                }
            ),
            // (There is no issuer to tell any more.)
            (
                Audience::of(&[STRANGER]),
                Event::HolderSet {
                    token: t,
                    account: STRANGER,
                    issuer: 0,
                    holder: 0
                }
            ),
        ]
    );
    assert!(l.rows_of(t).is_empty());
    assert_eq!(
        Event::HolderSet {
            token: t,
            account: STRANGER,
            issuer: 0,
            holder: 0
        }
        .parties(),
        vec![STRANGER],
        "an event to nobody's account"
    );
    assert!(
        l.state.offers.is_empty()
            && l.state.holders.is_empty()
            && l.state.accepted.is_empty()
            && l.state.by_trustee.is_empty()
    );
    l.check(t);
    // A number that was never a token is not swept: only one the counter
    // has passed.
    assert_eq!(
        l.push(STRANGER, &sweep(t + 1, &[SweepItem::Row(own(BOB))])),
        Err(Error::TokenNotFound)
    );
    assert_eq!(
        l.push(STRANGER, &sweep(0, &[SweepItem::Row(own(BOB))])),
        Err(Error::TokenNotFound)
    );
    // THE NUMBER IS NEVER USED AGAIN: the next token gets a new one.
    let next = l
        .push(
            ALICE,
            &Action::Create {
                precision: 0,
                max_issued: 1,
                flags: 0,
                may_proxy: 0,
            },
        )
        .unwrap()
        .unwrap();
    assert_eq!(next, t + 1);
    assert_eq!(l.token(t), None);
}

#[test]
fn a_token_with_nothing_issued_is_swept_to_its_record_at_once() {
    let mut l = MemLedger::default();
    l.accounts.extend([ISSUER, ALICE]);
    let t = l
        .push(
            ISSUER,
            &Action::Create {
                precision: 0,
                max_issued: 5,
                flags: 0,
                may_proxy: 0,
            },
        )
        .unwrap()
        .unwrap();
    l.push(ISSUER, &Action::Cancel { token: t, days: 30 })
        .unwrap();
    assert_eq!(
        l.push(ALICE, &sweep(t, &[SweepItem::Record])),
        Err(Error::NotYet)
    );
    // (The record first, the issuer's empty balance after it, in one
    // call: once the record is gone the rest is anybody's.)
    l.push(ISSUER, &sweep(t, &[SweepItem::Record, SweepItem::Record]))
        .unwrap_err();
    l.push(
        ISSUER,
        &sweep(t, &[SweepItem::Record, SweepItem::Row(own(ISSUER))]),
    )
    .unwrap();
    assert_eq!(
        l.state,
        crate::model::State {
            config: l.state.config,
            ..Default::default()
        }
    );
    assert_eq!(l.state.config.last_token, t);
}

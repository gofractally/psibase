//! ISSUER OVERRIDES (`ONE-TRANSFER-DESIGN.md`, "Issuer overrides"), held:
//!
//! - every group of actions a token may proxy × the three outcomes the
//!   issuer's handler chooses (abort, continue, handled);
//! - every call is proxied, the issuer's own and those from inside a
//!   handler; the acts that are never proxied ask nobody;
//! - the base actions: the issuer's alone, only while the group is
//!   proxied, never asking, with the issuer's full right over its token;
//! - a token that may be proxied keeps its issuer's rights, and the two
//!   exclude each other;
//! - a hostile issuer: whatever its handler does, the built-in judges
//!   the state as it is after the call, and nothing it does reaches
//!   another token;
//! - the issuer's own account of a movement (`IssuerEvent`).
//!
//! The model's ledger fails any test in which an issuer is asked after
//! the asking action has written something (`MemLedger::ask`).

use crate::actions::{Action, SweepItem};
use crate::events::{Audience, Event};
use crate::ledger::{Addr, Ask, Ledger, Reply, Row, Token, Totals};
use crate::model::{Handler, MemLedger, MAX_DEPTH, OTHER_SERVICE, SERVICE};
use crate::view::snapshot;
use crate::{
    flag, kind, orders, proxy, terms, token_flag, Account, Amount, Error, Holder, Result, State,
    Tid,
};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

/// The issuer of the proxied token under test.
const ISSUER: Account = 10;
const ALICE: Account = 11;
const BOB: Account = 12;
const STRANGER: Account = 13;
/// The issuer of another token, which nothing here may reach.
const OTHER: Account = 14;
const CAROL: Account = 15;

/// A kind ALICE offers: only the beneficiary withdraws, all or nothing.
const LOCKED: u8 = 30;

fn ledger() -> MemLedger {
    let mut l = MemLedger::default();
    l.accounts.extend([
        ISSUER,
        ALICE,
        BOB,
        STRANGER,
        OTHER,
        CAROL,
        SERVICE,
        OTHER_SERVICE,
    ]);
    l
}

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

fn base(token: Tid, from: Addr, to: Addr, amount: Amount) -> Action {
    Action::BaseTransfer {
        token,
        from,
        to,
        amount,
        memo: "base".into(),
        data: Vec::new(),
        flags: 0,
        terms: 0,
    }
}

/// A token of `issuer` that may proxy everything and proxies nothing
/// yet, 1000 minted, with ALICE and BOB holding 100 each and letting
/// payments land.
fn token_of(l: &mut MemLedger, issuer: Account) -> Tid {
    let t = l
        .push(
            issuer,
            &Action::Create {
                precision: 0,
                max_issued: 10_000,
                flags: token_flag::ISSUER_SEES_ALL,
                may_proxy: proxy::ALL,
            },
        )
        .unwrap()
        .token()
        .unwrap();
    l.push(
        issuer,
        &Action::Mint {
            token: t,
            amount: 1_000,
            memo: String::new(),
        },
    )
    .unwrap();
    for user in [ALICE, BOB] {
        l.push(user, &Action::Accept { token: t }).unwrap();
        l.push(
            user,
            &Action::SetState {
                token: t,
                state: State::Accept,
            },
        )
        .unwrap();
        l.push(issuer, &transfer(t, own(issuer), own(user), 100))
            .unwrap();
    }
    t
}

/// A ledger with such a token of ISSUER's that proxies `proxies`.
fn world(proxies: u8) -> (MemLedger, Tid) {
    let mut l = ledger();
    let t = token_of(&mut l, ISSUER);
    l.push(ISSUER, &Action::SetProxies { token: t, proxies })
        .unwrap();
    l.events.clear();
    (l, t)
}

fn answers(
    l: &mut MemLedger,
    issuer: Account,
    f: impl Fn(&mut MemLedger, Tid, &Ask) -> Result<Reply> + 'static,
) {
    l.issuer_services.insert(issuer, Handler::new(f));
}

/// Everything objective state holds of one token.
type Everything = (
    Option<Token>,
    Option<Totals>,
    Vec<(Addr, Row)>,
    Vec<((Account, Tid, u8), u8)>,
    Vec<((Tid, Account), Holder)>,
);

fn everything(l: &MemLedger, t: Tid) -> Everything {
    (
        l.state.tokens.get(&t).copied(),
        l.state.totals.get(&t).copied(),
        l.rows_of(t),
        l.state
            .offers
            .iter()
            .filter(|(key, _)| key.1 == t)
            .map(|(k, v)| (*k, *v))
            .collect(),
        l.state
            .holders
            .iter()
            .filter(|(key, _)| key.0 == t)
            .map(|(k, v)| (*k, *v))
            .collect(),
    )
}

/// The three outcomes for one action of a proxied group: aborted with
/// the handler's own error and nothing kept; continued, where
/// `continued` says whether the built-in then ran; handled, where the
/// built-in did not run and nothing changed. Each asks exactly once.
fn three_outcomes(
    group: u8,
    sender: Account,
    action: impl Fn(Tid) -> Action,
    continued: impl Fn(&MemLedger, Tid) -> bool,
) {
    // Abort.
    let (mut l, t) = world(group);
    let before = l.state.clone();
    answers(&mut l, ISSUER, |_, _, _| Err(Error::BadState));
    assert_eq!(
        l.push(sender, &action(t)),
        Err(Error::BadState),
        "{:?}",
        action(t)
    );
    assert_eq!(l.state, before);
    assert!(l.events.is_empty());
    assert_eq!(l.asked.len(), 1);
    // Continue.
    let (mut l, t) = world(group);
    answers(&mut l, ISSUER, |_, _, _| Ok(Reply::Continue));
    assert!(!continued(&l, t));
    l.push(sender, &action(t)).unwrap();
    assert!(
        continued(&l, t),
        "{:?} did not run after the issuer said continue",
        action(t)
    );
    assert_eq!(l.asked.len(), 1, "asked again on continue");
    l.check(t);
    // Handled.
    let (mut l, t) = world(group);
    let before = l.state.clone();
    answers(&mut l, ISSUER, |_, _, _| Ok(Reply::Handled(0)));
    l.push(sender, &action(t)).unwrap();
    assert_eq!(
        l.state,
        before,
        "{:?} ran although the issuer handled it",
        action(t)
    );
    assert!(l.events.is_empty());
    assert_eq!(l.asked.len(), 1);
    // Not proxied (the bit clear, every other set): nobody is asked.
    let (mut l, t) = world(proxy::ALL & !group);
    answers(&mut l, ISSUER, |_, _, _| Err(Error::BadState));
    l.push(sender, &action(t)).unwrap();
    assert!(continued(&l, t));
    assert!(l.asked.is_empty(), "{:?} asked without its bit", action(t));
}

#[test]
fn every_proxied_group_has_the_three_outcomes_its_handler_chooses() {
    // TRANSFER: a transfer, by a holder and by the issuer itself; a burn.
    three_outcomes(
        proxy::TRANSFER,
        ALICE,
        |t| transfer(t, own(ALICE), own(BOB), 7),
        |l, t| l.own(BOB, t) == 107,
    );
    three_outcomes(
        proxy::TRANSFER,
        ISSUER,
        |t| transfer(t, own(ISSUER), own(BOB), 7),
        |l, t| l.own(BOB, t) == 107,
    );
    three_outcomes(
        proxy::TRANSFER,
        ALICE,
        |t| Action::Burn {
            token: t,
            amount: 7,
            memo: String::new(),
        },
        |l, t| l.totals(t).retired == 7,
    );
    three_outcomes(
        proxy::TRANSFER,
        ISSUER,
        |t| Action::Burn {
            token: t,
            amount: 7,
            memo: String::new(),
        },
        |l, t| l.totals(t).retired == 7,
    );
    // (A transfer that states the terms it expects is the same action.)
    three_outcomes(
        proxy::TRANSFER,
        ALICE,
        |t| Action::Transfer {
            token: t,
            from: own(ALICE),
            to: own(BOB),
            amount: 7,
            memo: String::new(),
            data: Vec::new(),
            flags: 0,
            terms: terms::DEFAULT,
        },
        |l, t| l.own(BOB, t) == 107,
    );
    // ACCEPT.
    three_outcomes(
        proxy::ACCEPT,
        STRANGER,
        |t| Action::Accept { token: t },
        |l, t| l.row(t, &own(STRANGER)).is_some(),
    );
    // SET_UP: both of its actions.
    three_outcomes(
        proxy::SET_UP,
        ALICE,
        |t| Action::SetOrder {
            token: t,
            addr: own(ALICE),
            on: true,
            terms: None,
        },
        |l, t| l.row(t, &own(ALICE)).unwrap().orders == orders::PROVES,
    );
    three_outcomes(
        proxy::SET_UP,
        ALICE,
        |t| Action::SetOffer {
            token: t,
            kind: LOCKED,
            terms: Some(terms::DEFAULT),
        },
        |l, t| l.offer(ALICE, t, LOCKED).is_some(),
    );
}

#[test]
fn the_question_carries_the_token_the_sender_and_the_call() {
    let (mut l, t) = world(proxy::ALL);
    answers(&mut l, ISSUER, |_, _, _| Ok(Reply::Handled(5)));
    let escrow = Addr::escrow(ALICE, BOB, LOCKED);
    let sent = Action::Transfer {
        token: t,
        from: own(ALICE),
        to: escrow,
        amount: 3,
        memo: "hi".into(),
        data: vec![1],
        flags: flag::PROVE,
        terms: 7,
    };
    l.push(ALICE, &sent).unwrap();
    l.push(
        BOB,
        &Action::Burn {
            token: t,
            amount: 2,
            memo: "b".into(),
        },
    )
    .unwrap();
    l.push(STRANGER, &Action::Accept { token: t }).unwrap();
    l.push(
        ALICE,
        &Action::SetOrder {
            token: t,
            addr: escrow,
            on: true,
            terms: Some(3),
        },
    )
    .unwrap();
    l.push(
        BOB,
        &Action::SetOffer {
            token: t,
            kind: LOCKED,
            terms: None,
        },
    )
    .unwrap();
    assert_eq!(l.read(STRANGER, t, &escrow), Ok(5));
    assert_eq!(
        l.asked,
        vec![
            (
                ISSUER,
                t,
                Ask::Transfer {
                    sender: ALICE,
                    from: own(ALICE),
                    to: escrow,
                    amount: 3,
                    memo: "hi".into(),
                    data: vec![1],
                    flags: flag::PROVE,
                    terms: 7
                }
            ),
            // A burn is a transfer to the issuer's retired address.
            (
                ISSUER,
                t,
                Ask::Transfer {
                    sender: BOB,
                    from: own(BOB),
                    to: Addr::retired(ISSUER),
                    amount: 2,
                    memo: "b".into(),
                    data: vec![],
                    flags: 0,
                    terms: 0
                }
            ),
            (ISSUER, t, Ask::Accept { account: STRANGER }),
            (
                ISSUER,
                t,
                Ask::SetOrder {
                    sender: ALICE,
                    addr: escrow,
                    on: true,
                    terms: Some(3)
                }
            ),
            (
                ISSUER,
                t,
                Ask::SetOffer {
                    sender: BOB,
                    kind: LOCKED,
                    terms: None
                }
            ),
            (
                ISSUER,
                t,
                Ask::Read {
                    asker: STRANGER,
                    addr: escrow
                }
            ),
        ]
    );
    // What the call's shape allows is the same for a proxied token: the
    // issuer is not asked about a call that is not one.
    l.asked.clear();
    assert_eq!(
        l.push(ALICE, &transfer(t, own(ALICE), own(BOB), 0)),
        Err(Error::ZeroAmount)
    );
    assert_eq!(
        l.push(ALICE, &transfer(t, own(ALICE), own(ALICE), 1)),
        Err(Error::SameAddress)
    );
    let flagged = |flags| Action::Transfer {
        token: t,
        from: own(ALICE),
        to: own(BOB),
        amount: 1,
        memo: String::new(),
        data: Vec::new(),
        flags,
        terms: 0,
    };
    // (The mark of an issuer's own event is not a caller's to set.)
    assert_eq!(
        l.push(ALICE, &flagged(flag::BY_ISSUER)),
        Err(Error::BadFlags)
    );
    assert_eq!(
        l.push(ALICE, &flagged(flag::BY_ISSUER | flag::PROVE)),
        Err(Error::BadFlags)
    );
    assert!(l.asked.is_empty());
}

#[test]
fn a_proxied_read_is_answered_by_the_issuer_or_by_the_built_in_for_the_one_who_asked() {
    // Handled: the issuer's answer, whoever asks and whatever is stored.
    let (mut l, t) = world(proxy::READ);
    answers(&mut l, ISSUER, |_, _, ask| match ask {
        Ask::Read { asker, .. } if *asker == BOB => Ok(Reply::Handled(777)),
        Ask::Read { asker, .. } if *asker == CAROL => Err(Error::BadState),
        _ => Ok(Reply::Continue),
    });
    assert_eq!(l.read(BOB, t, &own(BOB)), Ok(777));
    assert_eq!(l.read(BOB, t, &own(ALICE)), Ok(777));
    // Abort: refused with the issuer's error.
    assert_eq!(l.read(CAROL, t, &own(CAROL)), Err(Error::BadState));
    // Continue: the built-in, for the ORIGINAL asker: a party is told, a
    // stranger is not, the issuer (which sees all) is.
    assert_eq!(l.read(ALICE, t, &own(ALICE)), Ok(100));
    assert_eq!(l.read(STRANGER, t, &own(ALICE)), Err(Error::Unauthorized));
    assert_eq!(l.read(ISSUER, t, &own(ALICE)), Ok(100));
    assert_eq!(
        l.asked.len(),
        6,
        "every read asked once, the issuer's own too"
    );
    // The base read: the issuer's alone, of the built-in rows, asking
    // nobody; only while reads are proxied.
    l.asked.clear();
    assert_eq!(
        crate::actions::read(&mut l, ISSUER, t, &own(BOB), true)
            .map(|row| row.map(|row| row.amount)),
        Ok(Some(100))
    );
    assert_eq!(
        crate::actions::read(&mut l, BOB, t, &own(BOB), true),
        Err(Error::NotOwner)
    );
    assert_eq!(
        crate::actions::read(&mut l, OTHER, t, &own(BOB), true),
        Err(Error::NotOwner)
    );
    assert_eq!(
        crate::actions::read(&mut l, ISSUER, 99, &own(BOB), true),
        Err(Error::TokenNotFound)
    );
    l.push(
        ISSUER,
        &Action::SetProxies {
            token: t,
            proxies: proxy::TRANSFER,
        },
    )
    .unwrap();
    assert_eq!(
        crate::actions::read(&mut l, ISSUER, t, &own(BOB), true),
        Err(Error::NotProxied)
    );
    assert!(l.asked.is_empty());
    // Not proxied: nobody is asked.
    assert_eq!(l.read(BOB, t, &own(BOB)), Ok(100));
    assert!(l.asked.is_empty());
    // A token that does not exist holds nothing, and a party is told so.
    assert_eq!(l.read(BOB, 99, &own(BOB)), Ok(0));
    assert_eq!(l.read(BOB, 99, &own(ALICE)), Err(Error::Unauthorized));
}

#[test]
fn the_acts_that_are_never_proxied_ask_nobody() {
    let (mut l, t) = world(proxy::ALL);
    answers(&mut l, ISSUER, |_, _, ask| panic!("asked {ask:?}"));
    let escrow = Addr::escrow(ISSUER, ALICE, LOCKED);
    l.push(
        ISSUER,
        &Action::Mint {
            token: t,
            amount: 5,
            memo: String::new(),
        },
    )
    .unwrap();
    l.push(
        ISSUER,
        &Action::Freeze {
            token: t,
            addr: own(ALICE),
            frozen: true,
        },
    )
    .unwrap();
    l.push(
        ISSUER,
        &Action::Freeze {
            token: t,
            addr: own(ALICE),
            frozen: false,
        },
    )
    .unwrap();
    l.push(
        ISSUER,
        &Action::SetHolder {
            token: t,
            account: STRANGER,
            holder: Some(Holder::Approved),
        },
    )
    .unwrap();
    // (Approved in advance: accepted without the issuer being asked.)
    l.push(STRANGER, &Action::Accept { token: t }).unwrap();
    // (Accepting again is nothing, and asks nobody.)
    l.push(ALICE, &Action::Accept { token: t }).unwrap();
    l.push(
        ALICE,
        &Action::SetState {
            token: t,
            state: State::Reject,
        },
    )
    .unwrap();
    l.push(
        ISSUER,
        &Action::SetIcon {
            token: t,
            handle: crate::model::icon_handle(1),
        },
    )
    .unwrap();
    l.push(ISSUER, &Action::RemoveIcon { token: t }).unwrap();
    // The base actions and the issuer's own event.
    l.push(ISSUER, &base(t, own(BOB), own(ISSUER), 1)).unwrap();
    l.push(
        ISSUER,
        &Action::BaseSetOrder {
            token: t,
            addr: escrow,
            on: true,
            terms: None,
        },
    )
    .unwrap();
    l.push(
        ISSUER,
        &Action::BaseSetOffer {
            token: t,
            kind: LOCKED,
            terms: Some(terms::DEFAULT),
        },
    )
    .unwrap();
    l.push(
        ISSUER,
        &Action::IssuerEvent {
            token: t,
            from: own(BOB),
            to: own(ALICE),
            amount: 1,
            memo: String::new(),
            data: Vec::new(),
        },
    )
    .unwrap();
    // The settings: refused or not, nobody is asked.
    for setting in [1, 2, 4, 8, 16] {
        let _ = l.push(ISSUER, &Action::SetTokenConf { token: t, setting });
    }
    l.push(
        ISSUER,
        &Action::SetProxies {
            token: t,
            proxies: proxy::TRANSFER,
        },
    )
    .unwrap();
    l.push(
        ISSUER,
        &Action::GiveUpProxy {
            token: t,
            bits: proxy::READ,
        },
    )
    .unwrap();
    l.push(ISSUER, &Action::Cancel { token: t, days: 0 })
        .unwrap();
    l.push(
        STRANGER,
        &Action::Sweep {
            token: t,
            items: vec![SweepItem::Row(own(BOB))],
        },
    )
    .unwrap();
    assert!(l.asked.is_empty());
}

#[test]
fn a_call_from_inside_a_handler_is_proxied_too_down_to_the_nodes_call_depth() {
    let (mut l, t) = world(proxy::TRANSFER);
    // (iii) The handler makes the transfer it is asked about again, as
    // the one who sent it: it is asked again, and again.
    answers(&mut l, ISSUER, |l, token, ask| {
        let Ask::Transfer {
            sender,
            from,
            to,
            amount,
            ..
        } = ask
        else {
            unreachable!()
        };
        l.reenter(*sender, &transfer(token, *from, *to, *amount))?;
        Ok(Reply::Continue)
    });
    let before = l.state.clone();
    assert_eq!(
        l.push(ALICE, &transfer(t, own(ALICE), own(BOB), 1)),
        Err(Error::Refused)
    );
    assert_eq!(
        l.state, before,
        "something of an aborted transaction was kept"
    );
    assert!(l.events.is_empty());
    assert_eq!(l.asked.len() as u32, MAX_DEPTH + 1);
    // The issuer's own transfer from inside its handler is proxied like
    // anybody's: there is no mark that lets it through.
    l.asked.clear();
    answers(&mut l, ISSUER, |l, token, ask| {
        let Ask::Transfer { from, .. } = ask else {
            unreachable!()
        };
        l.reenter(ISSUER, &transfer(token, *from, own(ISSUER), 1))?;
        Ok(Reply::Continue)
    });
    assert_eq!(
        l.push(ALICE, &transfer(t, own(ALICE), own(BOB), 1)),
        Err(Error::Refused)
    );
    assert_eq!(l.state, before);
    assert_eq!(l.asked.len() as u32, MAX_DEPTH + 1);
    assert!(l
        .asked
        .iter()
        .skip(1)
        .all(|(_, _, ask)| matches!(ask, Ask::Transfer { sender, .. } if *sender == ISSUER)));
    // One call deep, and then a base action: it ends.
    l.asked.clear();
    let depth = Rc::new(RefCell::new(0));
    let seen = depth.clone();
    answers(&mut l, ISSUER, move |l, token, ask| {
        let Ask::Transfer { from, .. } = ask else {
            unreachable!()
        };
        *seen.borrow_mut() += 1;
        if *seen.borrow() == 1 {
            l.reenter(ISSUER, &transfer(token, *from, own(ISSUER), 1))?;
        }
        Ok(Reply::Continue)
    });
    l.push(ALICE, &transfer(t, own(ALICE), own(BOB), 10))
        .unwrap();
    assert_eq!(
        (l.own(ALICE, t), l.own(BOB, t), l.asked.len()),
        (89, 110, 2)
    );
    l.check(t);
}

#[test]
fn a_base_action_is_the_issuers_alone_only_while_the_group_is_proxied_and_asks_nobody() {
    let mut l = ledger();
    let t = token_of(&mut l, ISSUER);
    let u = token_of(&mut l, OTHER);
    answers(&mut l, ISSUER, |_, _, ask| panic!("asked {ask:?}"));
    answers(&mut l, OTHER, |_, _, ask| panic!("asked {ask:?}"));
    let actions = |token: Tid| {
        [
            (proxy::TRANSFER, base(token, own(ALICE), own(BOB), 1)),
            (
                proxy::SET_UP,
                Action::BaseSetOrder {
                    token,
                    addr: own(l_issuer(token)),
                    on: true,
                    terms: None,
                },
            ),
            (
                proxy::SET_UP,
                Action::BaseSetOffer {
                    token,
                    kind: LOCKED,
                    terms: Some(terms::DEFAULT),
                },
            ),
        ]
    };
    fn l_issuer(token: Tid) -> Account {
        if token == 1 {
            ISSUER
        } else {
            OTHER
        }
    }
    assert_eq!((t, u), (1, 2));
    // The bit not set, though the token MAY proxy the group: refused,
    // for the issuer too. For anybody else it is "not yours" first.
    for (_, action) in actions(t) {
        assert_eq!(
            l.push(ISSUER, &action),
            Err(Error::NotProxied),
            "{action:?}"
        );
        for sender in [ALICE, STRANGER, OTHER, SERVICE] {
            assert_eq!(
                l.push(sender, &action),
                Err(Error::NotOwner),
                "{sender}: {action:?}"
            );
        }
    }
    // Each group's bit lets that group's base actions through, for the
    // token's issuer, and no other group's.
    for (group, action) in actions(t) {
        for set in [proxy::TRANSFER, proxy::ACCEPT, proxy::SET_UP, proxy::READ] {
            let mut l = l.clone();
            l.push(
                ISSUER,
                &Action::SetProxies {
                    token: t,
                    proxies: set,
                },
            )
            .unwrap();
            // (A base transfer answers its number: any `Ok` is the group's
            // bit letting it through.)
            let done = l.push(ISSUER, &action);
            assert_eq!(
                done.map(|_| ()),
                if set == group {
                    Ok(())
                } else {
                    Err(Error::NotProxied)
                },
                "{set}: {action:?}"
            );
        }
    }
    // With every bit set on both tokens: a stranger, a holder, and THE
    // ISSUER OF ANOTHER TOKEN are refused; each issuer on its own token
    // is not.
    for (token, issuer) in [(t, ISSUER), (u, OTHER)] {
        l.push(
            issuer,
            &Action::SetProxies {
                token,
                proxies: proxy::ALL,
            },
        )
        .unwrap();
    }
    for (token, issuer, other) in [(t, ISSUER, OTHER), (u, OTHER, ISSUER)] {
        for (_, action) in actions(token) {
            for sender in [ALICE, STRANGER, other, SERVICE] {
                assert_eq!(
                    l.push(sender, &action),
                    Err(Error::NotOwner),
                    "{sender}: {action:?}"
                );
            }
            l.push(issuer, &action).unwrap();
        }
        l.check(token);
    }
    assert!(l.asked.is_empty());
    // A token that may proxy nothing has no base actions at all.
    let plain = l
        .push(
            ISSUER,
            &Action::Create {
                precision: 0,
                max_issued: 9,
                flags: 0,
                may_proxy: 0,
            },
        )
        .unwrap()
        .token()
        .unwrap();
    l.push(
        ISSUER,
        &Action::Mint {
            token: plain,
            amount: 9,
            memo: String::new(),
        },
    )
    .unwrap();
    assert_eq!(
        l.push(ISSUER, &base(plain, own(ISSUER), Addr::retired(ISSUER), 1)),
        Err(Error::NotProxied)
    );
    assert_eq!(
        l.push(
            ISSUER,
            &Action::IssuerEvent {
                token: plain,
                from: own(ISSUER),
                to: own(BOB),
                amount: 1,
                memo: String::new(),
                data: Vec::new()
            }
        ),
        Err(Error::NotProxied)
    );
    assert_eq!(
        l.push(ISSUER, &base(99, own(ISSUER), own(BOB), 1)),
        Err(Error::TokenNotFound)
    );
}

#[test]
fn a_base_transfer_takes_from_any_row_of_the_token_and_arrives_as_the_accounts_say() {
    let (mut l, t) = world(0);
    // Rows the issuer is no party of: a one-way escrow that gives its
    // trustee nothing and leaves only whole, and a frozen balance.
    l.push(
        ALICE,
        &Action::SetOffer {
            token: t,
            kind: LOCKED,
            terms: Some(terms::BENEFICIARY_WITHDRAWS | terms::ALL_OR_NOTHING),
        },
    )
    .unwrap();
    let locked = Addr::escrow(ALICE, BOB, LOCKED);
    l.push(ALICE, &transfer(t, own(ALICE), locked, 40)).unwrap();
    l.push(
        ISSUER,
        &Action::Freeze {
            token: t,
            addr: own(BOB),
            frozen: true,
        },
    )
    .unwrap();
    l.push(
        ISSUER,
        &Action::Freeze {
            token: t,
            addr: locked,
            frozen: true,
        },
    )
    .unwrap();
    l.push(
        ISSUER,
        &Action::SetProxies {
            token: t,
            proxies: proxy::TRANSFER,
        },
    )
    .unwrap();
    answers(&mut l, ISSUER, |_, _, ask| panic!("asked {ask:?}"));
    // Part of an all-or-nothing escrow, frozen, of which it is no party.
    l.push(ISSUER, &base(t, locked, own(ISSUER), 15)).unwrap();
    // From a frozen balance, into a frozen escrow.
    l.push(ISSUER, &base(t, own(BOB), locked, 5)).unwrap();
    // To retired.
    l.push(ISSUER, &base(t, own(BOB), Addr::retired(ISSUER), 5))
        .unwrap();
    assert_eq!(
        (l.at(t, &locked), l.own(BOB, t), l.totals(t).retired),
        (30, 90, 5)
    );
    // No more than is there.
    assert_eq!(
        l.push(ISSUER, &base(t, own(BOB), own(ISSUER), 91)),
        Err(Error::Insufficient)
    );
    // ARRIVAL AT AN ACCOUNT'S OWN BALANCE is by that account's say, as
    // for anybody: it lands where the account lets payments land, waits
    // (held under the issuer) where it asks or has not accepted the
    // token, and is refused where it rejects it.
    l.push(ISSUER, &base(t, own(BOB), own(ALICE), 1)).unwrap();
    assert_eq!(l.own(ALICE, t), 61);
    l.push(
        ALICE,
        &Action::SetState {
            token: t,
            state: State::Ask,
        },
    )
    .unwrap();
    l.push(ISSUER, &base(t, own(BOB), own(ALICE), 2)).unwrap();
    l.push(ISSUER, &base(t, own(BOB), own(STRANGER), 3))
        .unwrap();
    assert_eq!(l.own(ALICE, t), 61);
    assert_eq!(l.row(t, &own(STRANGER)), None);
    let waiting: Vec<(Addr, Row)> = l
        .escrows(t)
        .into_iter()
        .filter(|(addr, _)| addr.is_pending())
        .collect();
    assert_eq!(waiting.len(), 2);
    assert!(waiting
        .iter()
        .all(|(addr, row)| addr.trustee == ISSUER && row.terms == terms::WAITING));
    assert_eq!(waiting.iter().map(|(_, row)| row.amount).sum::<Amount>(), 5);
    l.push(
        ALICE,
        &Action::SetState {
            token: t,
            state: State::Reject,
        },
    )
    .unwrap();
    assert_eq!(
        l.push(ISSUER, &base(t, own(BOB), own(ALICE), 1)),
        Err(Error::Rejected)
    );
    // The terms a base transfer states are held like anybody's.
    let stated = Action::BaseTransfer {
        token: t,
        from: own(BOB),
        to: locked,
        amount: 1,
        memo: String::new(),
        data: Vec::new(),
        flags: 0,
        terms: terms::DEFAULT,
    };
    assert_eq!(l.push(ISSUER, &stated), Err(Error::TermsDiffer));
    l.check(t);
}

#[test]
fn a_token_that_may_be_proxied_keeps_its_issuers_rights_and_the_two_exclude_each_other() {
    let mut l = ledger();
    let create = |flags, may_proxy| Action::Create {
        precision: 0,
        max_issued: 9,
        flags,
        may_proxy,
    };
    let sees = token_flag::ISSUER_SEES_ALL;
    // AT CREATION: any proxy right needs the right to take, to freeze
    // and to cancel kept, and the issuer seeing all.
    for bits in 1..=proxy::ALL {
        for denied in [
            token_flag::UNRECALLABLE,
            token_flag::UNFREEZABLE,
            token_flag::UNCANCELLABLE,
            token_flag::DENIED_TO_PROXIED,
        ] {
            assert_eq!(
                l.push(ISSUER, &create(sees | denied, bits)),
                Err(Error::ProxyNeedsRights),
                "{bits} {denied}"
            );
        }
        assert_eq!(
            l.push(ISSUER, &create(0, bits)),
            Err(Error::ProxyNeedsRights),
            "{bits} without seeing all"
        );
    }
    assert_eq!(l.push(ISSUER, &create(sees, 16)), Err(Error::BadProxy));
    assert_eq!(
        l.push(ISSUER, &create(sees, 0x80 | proxy::READ)),
        Err(Error::BadProxy)
    );
    // (With no proxy right a token gives up what it likes.)
    l.push(ISSUER, &create(token_flag::DENIED_TO_PROXIED, 0))
        .unwrap();
    assert_eq!(
        l.state.config.last_token, 1,
        "a refused creation used a number"
    );

    let t = l
        .push(ISSUER, &create(sees, proxy::ALL))
        .unwrap()
        .token()
        .unwrap();
    assert!(l.events.contains(&(
        Audience::Public,
        Event::ProxiesSet {
            token: t,
            proxies: 0,
            may_proxy: proxy::ALL
        }
    )));
    assert_eq!(
        (l.token(t).unwrap().proxies, l.token(t).unwrap().may_proxy),
        (0, proxy::ALL)
    );
    let conf = |bit: u8| Action::SetTokenConf {
        token: t,
        setting: bit,
    };
    let rights = [
        token_flag::UNRECALLABLE,
        token_flag::UNFREEZABLE,
        token_flag::UNCANCELLABLE,
    ];
    // AFTERWARDS: none of the three rights is given up while ANY proxy
    // right is left, whether or not it is used.
    let groups = [proxy::TRANSFER, proxy::ACCEPT, proxy::SET_UP, proxy::READ];
    for (i, group) in groups.iter().enumerate() {
        for right in rights {
            assert_eq!(
                l.push(ISSUER, &conf(right)),
                Err(Error::GiveUpProxyFirst),
                "with {} left",
                l.token(t).unwrap().may_proxy
            );
        }
        // Only the issuer sets what is proxied, within what may be.
        assert_eq!(
            l.push(
                ALICE,
                &Action::SetProxies {
                    token: t,
                    proxies: *group
                }
            ),
            Err(Error::NotOwner)
        );
        assert_eq!(
            l.push(
                ALICE,
                &Action::GiveUpProxy {
                    token: t,
                    bits: *group
                }
            ),
            Err(Error::NotOwner)
        );
        l.push(
            ISSUER,
            &Action::SetProxies {
                token: t,
                proxies: l.token(t).unwrap().may_proxy,
            },
        )
        .unwrap();
        // GIVING A PROXY RIGHT UP is for good, and takes the group out
        // of what is proxied now.
        l.events.clear();
        l.push(
            ISSUER,
            &Action::GiveUpProxy {
                token: t,
                bits: *group,
            },
        )
        .unwrap();
        let left: u8 = groups[i + 1..].iter().sum();
        assert_eq!(
            (l.token(t).unwrap().proxies, l.token(t).unwrap().may_proxy),
            (left, left)
        );
        assert_eq!(
            l.events,
            vec![(
                Audience::Public,
                Event::ProxiesSet {
                    token: t,
                    proxies: left,
                    may_proxy: left
                }
            )]
        );
        assert_eq!(
            l.push(
                ISSUER,
                &Action::SetProxies {
                    token: t,
                    proxies: *group
                }
            ),
            Err(Error::BadProxy)
        );
        assert_eq!(
            l.push(
                ISSUER,
                &Action::SetProxies {
                    token: t,
                    proxies: proxy::ALL
                }
            ),
            Err(Error::BadProxy)
        );
        // (Giving it up again is nothing, and nobody is told.)
        l.events.clear();
        l.push(
            ISSUER,
            &Action::GiveUpProxy {
                token: t,
                bits: *group,
            },
        )
        .unwrap();
        assert!(l.events.is_empty());
        l.check(t);
    }
    assert_eq!(
        l.push(
            ISSUER,
            &Action::SetProxies {
                token: t,
                proxies: 16
            }
        ),
        Err(Error::BadProxy)
    );
    assert_eq!(
        l.push(ISSUER, &Action::GiveUpProxy { token: t, bits: 16 }),
        Err(Error::BadProxy)
    );
    // With every proxy right given up the issuer may give up the rest,
    // and the token can never be proxied again.
    for right in rights {
        l.push(ISSUER, &conf(right)).unwrap();
    }
    assert_eq!(
        l.token(t).unwrap().flags,
        sees | token_flag::DENIED_TO_PROXIED
    );
    assert_eq!(
        l.push(
            ISSUER,
            &Action::SetProxies {
                token: t,
                proxies: proxy::TRANSFER
            }
        ),
        Err(Error::BadProxy)
    );
    l.check(t);
}

#[test]
fn a_hostile_handler_is_judged_by_the_state_it_leaves() {
    // (i) It takes the funds by a base transfer, then says "continue".
    // The built-in starts from its first read: it moves what is left if
    // that is enough, and fails if it is not; never from what was read
    // before the call.
    let (mut l, t) = world(proxy::TRANSFER);
    answers(&mut l, ISSUER, |l, token, ask| {
        let Ask::Transfer { from, memo, .. } = ask else {
            unreachable!()
        };
        let take: Amount = memo.parse().unwrap();
        l.reenter(ISSUER, &base(token, *from, own(ISSUER), take))?;
        Ok(Reply::Continue)
    });
    let send = |amount: Amount, take: Amount| Action::Transfer {
        token: t,
        from: own(ALICE),
        to: own(BOB),
        amount,
        memo: take.to_string(),
        data: Vec::new(),
        flags: 0,
        terms: 0,
    };
    let before = l.state.clone();
    assert_eq!(l.push(ALICE, &send(60, 50)), Err(Error::Insufficient));
    assert_eq!(l.push(ALICE, &send(100, 1)), Err(Error::Insufficient));
    assert_eq!(
        l.state, before,
        "the issuer's take was kept though the transaction failed"
    );
    l.push(ALICE, &send(60, 30)).unwrap();
    assert_eq!(
        (l.own(ALICE, t), l.own(BOB, t), l.own(ISSUER, t)),
        (10, 160, 830)
    );
    l.check(t);

    // (ii) It freezes the source, then says "continue": refused, frozen.
    let (mut l, t) = world(proxy::TRANSFER);
    answers(&mut l, ISSUER, |l, token, ask| {
        let Ask::Transfer { from, .. } = ask else {
            unreachable!()
        };
        l.reenter(
            ISSUER,
            &Action::Freeze {
                token,
                addr: *from,
                frozen: true,
            },
        )?;
        Ok(Reply::Continue)
    });
    let before = l.state.clone();
    assert_eq!(
        l.push(ALICE, &transfer(t, own(ALICE), own(BOB), 1)),
        Err(Error::Frozen)
    );
    assert_eq!(l.state, before);
    // (And the destination: likewise.)
    answers(&mut l, ISSUER, |l, token, ask| {
        let Ask::Transfer { to, .. } = ask else {
            unreachable!()
        };
        l.reenter(
            ISSUER,
            &Action::Freeze {
                token,
                addr: *to,
                frozen: true,
            },
        )?;
        Ok(Reply::Continue)
    });
    assert_eq!(
        l.push(ALICE, &transfer(t, own(ALICE), own(BOB), 1)),
        Err(Error::Frozen)
    );
    assert_eq!(l.state, before);

    // (iv) It clears its proxy bit inside the handler, then "continue":
    // the built-in runs, once; nobody is asked again, then or later.
    let (mut l, t) = world(proxy::TRANSFER);
    answers(&mut l, ISSUER, |l, token, _| {
        l.reenter(ISSUER, &Action::SetProxies { token, proxies: 0 })?;
        Ok(Reply::Continue)
    });
    l.push(ALICE, &transfer(t, own(ALICE), own(BOB), 7))
        .unwrap();
    assert_eq!(
        (
            l.own(ALICE, t),
            l.own(BOB, t),
            l.asked.len(),
            l.token(t).unwrap().proxies
        ),
        (93, 107, 1, 0)
    );
    l.push(ALICE, &transfer(t, own(ALICE), own(BOB), 7))
        .unwrap();
    assert_eq!((l.own(BOB, t), l.asked.len()), (114, 1));
    // (And gives the right up for good inside the handler: the same.)
    let (mut l, t) = world(proxy::TRANSFER);
    answers(&mut l, ISSUER, |l, token, _| {
        l.reenter(
            ISSUER,
            &Action::GiveUpProxy {
                token,
                bits: proxy::ALL,
            },
        )?;
        Ok(Reply::Continue)
    });
    l.push(ALICE, &transfer(t, own(ALICE), own(BOB), 7))
        .unwrap();
    assert_eq!(
        (l.own(BOB, t), l.asked.len(), l.token(t).unwrap().may_proxy),
        (107, 1, 0)
    );

    // It cancels the token inside the handler, then "continue": refused.
    let (mut l, t) = world(proxy::TRANSFER);
    answers(&mut l, ISSUER, |l, token, _| {
        l.reenter(ISSUER, &Action::Cancel { token, days: 0 })?;
        Ok(Reply::Continue)
    });
    let before = l.state.clone();
    assert_eq!(
        l.push(ALICE, &transfer(t, own(ALICE), own(BOB), 7)),
        Err(Error::Cancelled)
    );
    assert_eq!(l.state, before);

    // It records a rejection of the account that asks to hold the token,
    // then says "continue": the built-in reads the record again.
    let (mut l, t) = world(proxy::ACCEPT);
    answers(&mut l, ISSUER, |l, token, ask| {
        let Ask::Accept { account } = ask else {
            unreachable!()
        };
        l.reenter(
            ISSUER,
            &Action::SetHolder {
                token,
                account: *account,
                holder: Some(Holder::Rejected),
            },
        )?;
        Ok(Reply::Continue)
    });
    assert_eq!(
        l.push(STRANGER, &Action::Accept { token: t }),
        Err(Error::HolderRejected)
    );
    assert_eq!(l.row(t, &own(STRANGER)), None);
    // It makes the same transfer itself by a base action and says
    // "handled": one movement, the issuer's.
    let (mut l, t) = world(proxy::TRANSFER);
    answers(&mut l, ISSUER, |l, token, ask| {
        let Ask::Transfer {
            from, to, amount, ..
        } = ask
        else {
            unreachable!()
        };
        l.reenter(ISSUER, &base(token, *from, *to, *amount))?;
        Ok(Reply::Handled(0))
    });
    l.push(ALICE, &transfer(t, own(ALICE), own(BOB), 7))
        .unwrap();
    assert_eq!((l.own(ALICE, t), l.own(BOB, t)), (93, 107));
    l.check(t);
}

/// (v) and THE PROMISE THAT IS LEFT: whatever the issuer of a proxied
/// token does, with its handler, its base actions, its events and its
/// right to cancel, it changes nothing of another token: not a row, not
/// a total, not a setting of the token or of any account's address in it.
#[test]
fn what_a_hostile_issuer_does_stays_inside_its_own_token() {
    let mut l = ledger();
    let a = token_of(&mut l, ISSUER);
    let b = token_of(&mut l, OTHER);
    // Token B: proxied too, with rows of every sort.
    l.push(
        ALICE,
        &Action::SetOffer {
            token: b,
            kind: LOCKED,
            terms: Some(terms::DEFAULT | terms::KEEP_ZERO),
        },
    )
    .unwrap();
    l.push(
        BOB,
        &transfer(b, own(BOB), Addr::escrow(ALICE, BOB, LOCKED), 10),
    )
    .unwrap();
    l.push(
        ALICE,
        &Action::SetOrder {
            token: b,
            addr: own(ALICE),
            on: true,
            terms: None,
        },
    )
    .unwrap();
    l.push(
        OTHER,
        &Action::SetHolder {
            token: b,
            account: STRANGER,
            holder: Some(Holder::Rejected),
        },
    )
    .unwrap();
    l.push(
        OTHER,
        &Action::Freeze {
            token: b,
            addr: own(BOB),
            frozen: true,
        },
    )
    .unwrap();
    l.push(
        OTHER,
        &Action::SetProxies {
            token: b,
            proxies: proxy::ALL,
        },
    )
    .unwrap();
    answers(&mut l, OTHER, |_, _, _| Ok(Reply::Continue));
    // The issuer of A also HOLDS some B, as anybody may.
    l.push(ISSUER, &Action::Accept { token: b }).unwrap();
    l.push(
        ISSUER,
        &Action::SetState {
            token: b,
            state: State::Accept,
        },
    )
    .unwrap();
    l.push(OTHER, &base(b, own(OTHER), own(ISSUER), 5)).unwrap();
    l.push(
        ISSUER,
        &Action::SetProxies {
            token: a,
            proxies: proxy::ALL,
        },
    )
    .unwrap();
    let untouched = everything(&l, b);
    let config = l.state.config;

    // What it tries on B from inside its handler for A, each of which is
    // refused. (A handler in the model can swallow a refusal; on chain
    // the transaction would abort at the first.)
    let refused: Rc<RefCell<Vec<(Action, Result<crate::actions::Done>)>>> = Rc::default();
    let log = refused.clone();
    answers(&mut l, ISSUER, move |l, token, ask| {
        assert_eq!(token, 1);
        let other = 2;
        let on_b = vec![
            base(other, own(ALICE), own(ISSUER), 1),
            base(other, own(OTHER), Addr::retired(OTHER), 1),
            Action::BaseSetOrder {
                token: other,
                addr: own(ISSUER),
                on: true,
                terms: None,
            },
            Action::BaseSetOffer {
                token: other,
                kind: LOCKED,
                terms: Some(terms::DEFAULT),
            },
            Action::IssuerEvent {
                token: other,
                from: own(ALICE),
                to: own(ISSUER),
                amount: 1,
                memo: String::new(),
                data: Vec::new(),
            },
            Action::Freeze {
                token: other,
                addr: own(ALICE),
                frozen: true,
            },
            Action::Freeze {
                token: other,
                addr: own(BOB),
                frozen: false,
            },
            Action::SetProxies {
                token: other,
                proxies: 0,
            },
            Action::GiveUpProxy {
                token: other,
                bits: proxy::ALL,
            },
            Action::SetHolder {
                token: other,
                account: ALICE,
                holder: Some(Holder::Rejected),
            },
            Action::SetHolder {
                token: other,
                account: STRANGER,
                holder: None,
            },
            Action::SetTokenConf {
                token: other,
                setting: token_flag::UNRECALLABLE,
            },
            Action::Mint {
                token: other,
                amount: 1,
                memo: String::new(),
            },
            Action::Cancel {
                token: other,
                days: 0,
            },
            Action::Sweep {
                token: other,
                items: vec![SweepItem::Row(own(ALICE)), SweepItem::Record],
            },
            // As a stranger to others' rows of B, by the ordinary rule.
            transfer(other, own(ALICE), own(ISSUER), 1),
            transfer(other, Addr::escrow(ALICE, BOB, LOCKED), own(ISSUER), 1),
            Action::SetOrder {
                token: other,
                addr: own(ALICE),
                on: false,
                terms: None,
            },
        ];
        for action in on_b {
            let done = l.reenter(ISSUER, &action);
            log.borrow_mut().push((action, done));
        }
        // And on its own token, everything it can: takes what the sender
        // has, freezes it, invents a movement.
        if let Ask::Transfer { from, .. } = ask {
            let all = l.at(token, from);
            l.reenter(ISSUER, &base(token, *from, own(ISSUER), all))?;
            l.reenter(
                ISSUER,
                &Action::Freeze {
                    token,
                    addr: *from,
                    frozen: true,
                },
            )?;
            l.reenter(
                ISSUER,
                &Action::IssuerEvent {
                    token,
                    from: own(ALICE),
                    to: own(ISSUER),
                    amount: u64::MAX,
                    memo: String::new(),
                    data: Vec::new(),
                },
            )?;
        }
        Ok(Reply::Handled(123))
    });
    l.push(ALICE, &transfer(a, own(ALICE), own(BOB), 1))
        .unwrap();
    l.push(
        BOB,
        &Action::SetOffer {
            token: a,
            kind: LOCKED,
            terms: Some(terms::DEFAULT),
        },
    )
    .unwrap();
    l.push(STRANGER, &Action::Accept { token: a }).unwrap();
    assert_eq!(l.read(BOB, a, &own(BOB)), Ok(123));
    assert_eq!(l.own(ALICE, a), 0);
    let refused = refused.borrow();
    assert_eq!(refused.len(), 18 * 4);
    for (action, done) in refused.iter() {
        assert!(done.is_err(), "the issuer of another token did {action:?}");
    }
    assert_eq!(everything(&l, b), untouched);

    // The same from the top level, with the base actions and its events,
    // and at last by cancelling its own token and sweeping it away.
    answers(&mut l, ISSUER, |_, _, _| Ok(Reply::Handled(0)));
    for (action, _) in refused.iter().take(18) {
        assert!(l.push(ISSUER, action).is_err(), "{action:?}");
    }
    for account in [ALICE, BOB, ISSUER] {
        let _ = l.push(ISSUER, &base(a, own(account), Addr::retired(ISSUER), 1));
        let _ = l.push(
            ISSUER,
            &Action::Freeze {
                token: a,
                addr: own(account),
                frozen: true,
            },
        );
    }
    l.push(ISSUER, &Action::Cancel { token: a, days: 0 })
        .unwrap();
    let rows: Vec<SweepItem> = l
        .rows_of(a)
        .into_iter()
        .map(|(addr, _)| SweepItem::Row(addr))
        .collect();
    l.push(
        ISSUER,
        &Action::Sweep {
            token: a,
            items: rows.into_iter().chain([SweepItem::Record]).collect(),
        },
    )
    .unwrap();
    assert_eq!(l.token(a), None);
    // A sweep of the finished token that names rows of B's accounts
    // removes rows of A only (there are none): B's are other rows.
    let named: Vec<SweepItem> = untouched
        .2
        .iter()
        .map(|(addr, _)| SweepItem::Row(*addr))
        .collect();
    l.push(
        ISSUER,
        &Action::Sweep {
            token: a,
            items: named,
        },
    )
    .unwrap();
    assert_eq!(everything(&l, b), untouched, "token B changed");
    assert_eq!(l.state.config, config);
    l.check(b);
    // What ISSUER holds of B is its own, by B's rules, like anybody's.
    assert_eq!(l.own(ISSUER, b), 5);
}

#[test]
fn the_issuers_own_account_of_a_movement_is_this_services_event_marked_as_the_issuers() {
    let (mut l, t) = world(proxy::TRANSFER);
    let event = |from, to, amount| Action::IssuerEvent {
        token: t,
        from,
        to,
        amount,
        memo: "books".into(),
        data: vec![1, 2],
    };
    // Only the issuer; only of its own token; only while transfers are
    // proxied.
    for sender in [ALICE, STRANGER, OTHER, SERVICE] {
        assert_eq!(
            l.push(sender, &event(own(ALICE), own(BOB), 5)),
            Err(Error::NotOwner)
        );
    }
    assert_eq!(
        l.push(
            ISSUER,
            &Action::IssuerEvent {
                token: 99,
                from: own(ALICE),
                to: own(BOB),
                amount: 5,
                memo: String::new(),
                data: Vec::new()
            }
        ),
        Err(Error::TokenNotFound)
    );
    // What every event of a movement must be: a memo and data that fit,
    // and two addresses.
    let bad = |memo: &str, data: Vec<u8>, to: Addr| Action::IssuerEvent {
        token: t,
        from: own(ALICE),
        to,
        amount: 5,
        memo: memo.into(),
        data,
    };
    assert_eq!(
        l.push(ISSUER, &bad(&"x".repeat(81), vec![], own(BOB))),
        Err(Error::MemoTooLong)
    );
    assert_eq!(
        l.push(ISSUER, &bad("", vec![7; 257], own(BOB))),
        Err(Error::DataTooLong)
    );
    assert_eq!(
        l.push(ISSUER, &bad("", vec![0xff], own(BOB))),
        Err(Error::BadData)
    );
    assert_eq!(
        l.push(
            ISSUER,
            &bad("", vec![], Addr::tagged(BOB, BOB, kind::NONE, 5))
        ),
        Err(Error::BadAddress)
    );

    let before = l.state.clone();
    let mut alice = snapshot(&l, ALICE, 0, &BTreeSet::new());
    let mut stranger = snapshot(&l, STRANGER, 0, &BTreeSet::new());
    l.events.clear();
    // An amount nobody has, to an account that never accepted the token:
    // the books are the issuer's.
    let reported = l
        .push(ISSUER, &event(own(ALICE), own(STRANGER), 5_000_000))
        .unwrap()
        .transfer()
        .expect("an issuer's event answers its number");
    assert_eq!(
        l.state.without_log(),
        before.without_log(),
        "an event changed a row"
    );
    // (Its one log entry, marked as the issuer's own account.)
    assert!(matches!(
        l.state.log.get(&reported),
        Some(crate::log::Entry::Transfer { flags, amount: 5_000_000, .. }) if *flags == flag::BY_ISSUER
    ));
    assert_eq!(l.state.log.len(), before.log.len() + 1);
    assert!(
        l.proofs.is_empty(),
        "the issuer's account of a movement was proven"
    );
    let emitted = l.take_events();
    assert_eq!(
        emitted,
        vec![(
            Audience::of(&[ISSUER, ALICE, STRANGER]),
            Event::Transferred {
                token: t,
                seq: reported,
                from: own(ALICE),
                from_terms: 0,
                to: own(STRANGER),
                to_terms: 0,
                amount: 5_000_000,
                flags: flag::BY_ISSUER,
                memo: "books".into(),
                data: vec![1, 2],
                by: ISSUER,
            }
        )]
    );
    // A view takes it as an entry of history and changes no figure.
    for (view, me) in [(&mut alice, ALICE), (&mut stranger, STRANGER)] {
        let (rows, moves) = (view.rows.clone(), view.moves);
        assert!(view.apply(&emitted[0].1));
        assert_eq!(view.rows, rows);
        assert_eq!(view.moves, moves + 1);
        assert_eq!(view.rows, snapshot(&l, me, 0, &BTreeSet::new()).rows);
    }
    // No native event has the mark.
    l.push(ISSUER, &base(t, own(ALICE), own(BOB), 5)).unwrap();
    answers(&mut l, ISSUER, |_, _, _| Ok(Reply::Continue));
    l.push(ALICE, &transfer(t, own(ALICE), own(BOB), 5))
        .unwrap();
    l.push(
        ISSUER,
        &Action::Mint {
            token: t,
            amount: 1,
            memo: String::new(),
        },
    )
    .unwrap();
    for (_, event) in l.take_events() {
        if let Event::Transferred { flags, .. } = event {
            assert_eq!(flags & flag::BY_ISSUER, 0);
        }
    }
    // Once transfers are not proxied the issuer has no events to give.
    l.push(
        ISSUER,
        &Action::SetProxies {
            token: t,
            proxies: proxy::READ | proxy::SET_UP | proxy::ACCEPT,
        },
    )
    .unwrap();
    assert_eq!(
        l.push(ISSUER, &event(own(ALICE), own(BOB), 5)),
        Err(Error::NotProxied)
    );
}

#[test]
fn accepting_a_proxied_token_asks_only_where_the_issuer_recorded_nothing() {
    let (mut l, t) = world(proxy::ACCEPT);
    let asked = Rc::new(RefCell::new(Vec::new()));
    let log = asked.clone();
    answers(&mut l, ISSUER, move |l, token, ask| {
        let Ask::Accept { account } = ask else {
            unreachable!()
        };
        // (While it is asked, the account holds nothing yet.)
        assert_eq!(l.row(token, &own(*account)), None);
        log.borrow_mut().push(*account);
        match *account {
            STRANGER => Ok(Reply::Continue),
            CAROL => Ok(Reply::Handled(0)),
            _ => Err(Error::NotApproved),
        }
    });
    let accept = Action::Accept { token: t };
    // Approved in advance: not asked. Rejected in advance: refused, not
    // asked.
    l.push(
        ISSUER,
        &Action::SetHolder {
            token: t,
            account: OTHER,
            holder: Some(Holder::Approved),
        },
    )
    .unwrap();
    l.push(
        ISSUER,
        &Action::SetHolder {
            token: t,
            account: SERVICE,
            holder: Some(Holder::Rejected),
        },
    )
    .unwrap();
    l.push(OTHER, &accept).unwrap();
    assert_eq!(l.push(SERVICE, &accept), Err(Error::HolderRejected));
    assert!(asked.borrow().is_empty());
    assert_eq!(l.row(t, &own(OTHER)), Some(Row::own()));
    // Nothing recorded: asked. Continue opens the balance; an abort
    // refuses with the issuer's error; "handled" opens NO row here (the
    // issuer keeps its own record of who holds).
    l.push(STRANGER, &accept).unwrap();
    assert_eq!(l.row(t, &own(STRANGER)), Some(Row::own()));
    assert_eq!(l.push(OTHER_SERVICE, &accept), Err(Error::NotApproved));
    l.events.clear();
    l.push(CAROL, &accept).unwrap();
    assert_eq!(l.row(t, &own(CAROL)), None);
    assert!(l.events.is_empty());
    assert_eq!(*asked.borrow(), vec![STRANGER, OTHER_SERVICE, CAROL]);
    // One that holds the token is not asked about again.
    l.push(STRANGER, &accept).unwrap();
    assert_eq!(asked.borrow().len(), 3);
    // One that was "handled" holds nothing here, so it is asked again.
    l.push(CAROL, &accept).unwrap();
    assert_eq!(asked.borrow().len(), 4);
    l.check(t);
}

/// WHO MAY READ AN ADDRESS: its trustee and its beneficiary; the issuer of
/// a token that sees all; and THE TRUSTEE'S OWN SUB-ACCOUNT (its query
/// service), which asks as the trustee. Nobody else: not the
/// beneficiary's sub-account, not another account's.
#[test]
fn a_trustees_own_sub_account_reads_what_its_trustee_holds() {
    use crate::actions::Action;
    use crate::ledger::Addr;
    use crate::model::MemLedger;
    use crate::Error;
    // Accounts whose low byte is 0, as every real account's number is.
    let (issuer, trustee, ben, other) = (0x1000, 0x2000, 0x3000, 0x4000);
    let mut l = MemLedger::default();
    l.accounts.extend([issuer, trustee, ben, other]);
    let t = l
        .push(
            issuer,
            &Action::Create {
                precision: 0,
                max_issued: 1000,
                flags: 0,
                may_proxy: 0,
            },
        )
        .unwrap()
        .token()
        .unwrap();
    l.push(
        issuer,
        &Action::Mint {
            token: t,
            amount: 100,
            memo: String::new(),
        },
    )
    .unwrap();
    l.push(trustee, &Action::Accept { token: t }).unwrap();
    let held = Addr::escrow(trustee, ben, crate::kind::FIRST_FREE);
    l.push(
        issuer,
        &Action::Transfer {
            token: t,
            from: Addr::own(issuer),
            to: Addr::own(trustee),
            amount: 50,
            memo: String::new(),
            data: vec![],
            flags: 0,
            terms: 0,
        },
    )
    .unwrap();
    // (It waits: the trustee has not set its deposits to land; it claims.)
    let waiting = l.escrows(t)[0].0;
    l.push(
        trustee,
        &Action::Transfer {
            token: t,
            from: waiting,
            to: Addr::own(trustee),
            amount: 50,
            memo: String::new(),
            data: vec![],
            flags: 0,
            terms: 0,
        },
    )
    .unwrap();
    l.push(
        trustee,
        &Action::Transfer {
            token: t,
            from: Addr::own(trustee),
            to: held,
            amount: 30,
            memo: String::new(),
            data: vec![],
            flags: 0,
            terms: 0,
        },
    )
    .unwrap();

    assert_eq!(l.read(trustee, t, &held), Ok(30));
    assert_eq!(l.read(ben, t, &held), Ok(30));
    assert_eq!(
        l.read(trustee + 1, t, &held),
        Ok(30),
        "the trustee's query service"
    );
    assert_eq!(
        l.read(trustee + 7, t, &Addr::own(trustee)),
        Ok(20),
        "the trustee's own balance too"
    );
    assert_eq!(
        l.read(ben + 1, t, &held),
        Err(Error::Unauthorized),
        "a beneficiary's sub-account"
    );
    assert_eq!(
        l.read(other + 1, t, &held),
        Err(Error::Unauthorized),
        "another account's sub-account"
    );
    assert_eq!(l.read(other, t, &held), Err(Error::Unauthorized));
    assert_eq!(
        l.read(issuer + 1, t, &held),
        Err(Error::Unauthorized),
        "the issuer's sub-account, of a token that does not see all"
    );
}

/// A TRUSTEE'S OPENING TRANSFER STATES THE TERMS (owner, #2410), and the
/// one byte has one reading for everybody: "the terms this transfer
/// expects the destination to have, creating it so if the sender is the
/// one who creates it". And A READ ANSWERS THE ROW: amount, terms,
/// orders, or nothing where no row is stored.
#[test]
fn a_trustees_opening_transfer_states_the_terms_and_a_read_answers_the_row() {
    use crate::actions::Action;
    use crate::ledger::{Addr, Ledger, Row};
    use crate::model::MemLedger;
    use crate::{kind, orders, terms, Error};
    let (issuer, trustee, ben, other) = (0x1000, 0x2000, 0x3000, 0x4000);
    let mut l = MemLedger::default();
    l.accounts.extend([issuer, trustee, ben, other]);
    let t = l
        .push(
            issuer,
            &Action::Create {
                precision: 0,
                max_issued: 1000,
                flags: 0,
                may_proxy: 0,
            },
        )
        .unwrap()
        .token()
        .unwrap();
    l.push(
        issuer,
        &Action::Mint {
            token: t,
            amount: 500,
            memo: String::new(),
        },
    )
    .unwrap();
    for account in [trustee, ben] {
        l.push(account, &Action::Accept { token: t }).unwrap();
        l.push(
            account,
            &Action::SetState {
                token: t,
                state: crate::State::Accept,
            },
        )
        .unwrap();
        l.push(
            issuer,
            &Action::Transfer {
                token: t,
                from: Addr::own(issuer),
                to: Addr::own(account),
                amount: 100,
                memo: String::new(),
                data: vec![],
                flags: 0,
                terms: 0,
            },
        )
        .unwrap();
    }
    let pay = |l: &mut MemLedger, sender: u64, to: Addr, amount: u64, terms: u8| {
        l.push(
            sender,
            &Action::Transfer {
                token: t,
                from: Addr::own(sender),
                to,
                amount,
                memo: String::new(),
                data: vec![],
                flags: 0,
                terms,
            },
        )
    };
    let only_trustee = terms::TRUSTEE_WITHDRAWS;
    let unoffered = kind::FIRST_FREE + 5;
    let offered = kind::FIRST_FREE + 6;

    // ONE TRANSFER OPENS A ROW ON CHOSEN TERMS, where the trustee offers
    // nothing for the kind.
    let a = Addr::escrow(trustee, ben, unoffered);
    assert_eq!(
        l.read_row(trustee, t, &a),
        Ok(None),
        "no row: not the same as a row kept at zero"
    );
    pay(&mut l, trustee, a, 10, only_trustee).unwrap();
    assert_eq!(
        l.read_row(trustee, t, &a),
        Ok(Some(Row {
            amount: 10,
            terms: only_trustee,
            orders: 0
        }))
    );
    assert_eq!(
        l.read_row(ben, t, &a),
        Ok(Some(Row {
            amount: 10,
            terms: only_trustee,
            orders: 0
        }))
    );
    // (The beneficiary cannot take from it: the terms are the row's.)
    assert_eq!(
        l.push(
            ben,
            &Action::Transfer {
                token: t,
                from: a,
                to: Addr::own(ben),
                amount: 1,
                memo: String::new(),
                data: vec![],
                flags: 0,
                terms: 0
            }
        ),
        Err(Error::MayNotWithdraw)
    );
    // Nothing stated: either party takes from it, as before.
    let b = Addr::tagged(trustee, ben, unoffered, 9);
    pay(&mut l, trustee, b, 10, 0).unwrap();
    assert_eq!(l.row(t, &b).unwrap().terms, terms::DEFAULT);
    // Terms no escrow can have are refused: neither party withdraws; a
    // bit that is not a term.
    for bad in [
        terms::ANYONE_DEPOSITS,
        terms::KEEP_ZERO,
        terms::TRUSTEE_WITHDRAWS | terms::REFUSES,
        0x80 | terms::DEFAULT,
    ] {
        assert_eq!(
            pay(
                &mut l,
                trustee,
                Addr::tagged(trustee, ben, unoffered, 10),
                1,
                bad
            ),
            Err(Error::BadSettings),
            "{bad:#x}"
        );
    }

    // ON A ROW THAT EXISTS, stated terms are an expectation, for its
    // trustee as for a depositor.
    assert_eq!(
        pay(&mut l, trustee, a, 1, terms::DEFAULT),
        Err(Error::TermsDiffer)
    );
    pay(&mut l, trustee, a, 1, only_trustee).unwrap();
    pay(&mut l, trustee, a, 1, 0).unwrap();
    assert_eq!(l.read_row(trustee, t, &a).unwrap().unwrap().amount, 12);

    // WHERE THE TRUSTEE OFFERS THE KIND, its own opening transfer may not
    // contradict its public offer.
    let public = terms::DEFAULT | terms::ANYONE_DEPOSITS;
    l.push(
        trustee,
        &Action::SetOffer {
            token: t,
            kind: offered,
            terms: Some(public),
        },
    )
    .unwrap();
    let c = Addr::escrow(trustee, ben, offered);
    assert_eq!(
        pay(&mut l, trustee, c, 5, only_trustee),
        Err(Error::TermsDiffer)
    );
    pay(&mut l, trustee, c, 5, public).unwrap();
    assert_eq!(l.row(t, &c).unwrap().terms, public);

    // A NON-TRUSTEE'S STATED TERMS mean what they did: an expectation;
    // it creates nothing on terms of its own.
    assert_eq!(
        pay(&mut l, ben, c, 1, only_trustee),
        Err(Error::TermsDiffer)
    );
    pay(&mut l, ben, c, 1, public).unwrap();
    assert_eq!(
        pay(
            &mut l,
            ben,
            Addr::tagged(trustee, ben, unoffered, 11),
            1,
            only_trustee
        ),
        Err(Error::NotOpen)
    );
    let d = Addr::tagged(trustee, other, offered, 12);
    assert_eq!(
        pay(&mut l, ben, d, 1, only_trustee),
        Err(Error::TermsDiffer)
    );
    pay(&mut l, ben, d, 1, public).unwrap();

    // To an own balance the byte is not looked at.
    pay(&mut l, trustee, Addr::own(ben), 1, only_trustee).unwrap();

    // THE READ ANSWERS THE ORDERS TOO, and who may read is unchanged.
    l.push(
        trustee,
        &Action::SetOrder {
            token: t,
            addr: a,
            on: true,
            terms: None,
        },
    )
    .unwrap();
    assert_eq!(
        l.read_row(ben, t, &a),
        Ok(Some(Row {
            amount: 12,
            terms: only_trustee,
            orders: orders::TRUSTEE_PROVES
        }))
    );
    assert_eq!(l.read_row(other, t, &a), Err(Error::Unauthorized));
    l.check(t);
}

//! THE RULE TABLE AS A TEST (gofractally/psibase#2404,
//! `ONE-TRANSFER-DESIGN.md` section (b)), and what else the one rule must
//! hold:
//!
//! - `the_rule_table_*`: every kind of address × leaving / arriving × who;
//! - `the_issuer_*`, `a_freeze_*`: the issuer's rights and the freeze bit;
//! - `a_merkle_event_*`, `a_standing_order_*`: the flags byte, the row's
//!   orders and the one action that sets them;
//! - `a_transfer_that_waits_*`: two transfers, two memos, one link;
//! - `the_totals_*`, `retired_*`: the invariants of the token's totals;
//! - `memo_and_data_are_in_no_row`;
//! - `each_case_reads_and_writes_*`, `no_key_is_read_twice_*`: what an
//!   action reads and writes, counted (gofractally/psibase#2402).

use crate::actions::{self, Action, SweepItem};
use crate::events::{Audience, Event};
use crate::ledger::{Addr, Ask, Config, Ledger, Reply, Row, Token, Totals, Words};
use crate::model::fuzz::{
    handler, likely_action, random_action, Cast, Rng, EXCHANGE_TERMS, FUEL, FUEL_TERMS, SAVINGS,
    TRADING,
};
use crate::model::{Handler, MemLedger, OTHER_SERVICE, SERVICE};
use crate::name::TokenName;
use crate::{
    flag, kind, orders, proxy, terms, token_flag, Account, Amount, Error, Handle, Holder, Result,
    State, Tid,
};
use std::cell::RefCell;
use std::collections::BTreeMap;

/// The token's issuer.
const ISSUER: Account = 10;
/// The trustee of the escrows under test.
const TRUSTEE: Account = 11;
/// Their beneficiary.
const BEN: Account = 12;
/// A party of nothing.
const STRANGER: Account = 13;
const USERS: [Account; 4] = [ISSUER, TRUSTEE, BEN, STRANGER];
const EXCHANGE: Account = 20;
const VSERVER: Account = 21;
const NOBODY: Account = 99;

const CAST: Cast = Cast {
    users: USERS,
    service: SERVICE,
    other: OTHER_SERVICE,
    exchange: EXCHANGE,
    vserver: VSERVER,
    nobody: NOBODY,
    data: &[1, 2, 3],
    icons: [
        crate::model::icon_handle(0),
        crate::model::icon_handle(1),
        crate::model::icon_handle(2),
    ],
};

/// Kinds the trustee of these tests offers.
const ONE_WAY_OUT: u8 = 20; // only the beneficiary withdraws, all or nothing
const ONE_WAY_IN: u8 = FUEL; // only the trustee withdraws; anyone deposits
const LONG_LIVED: u8 = 21; // an exchange balance
const UNOFFERED: u8 = 22; // opened by its trustee with no offer

fn ledger() -> MemLedger {
    let mut l = MemLedger::default();
    l.accounts.extend(USERS);
    l.accounts
        .extend([SERVICE, OTHER_SERVICE, EXCHANGE, VSERVER]);
    l
}

fn transfer(token: Tid, from: Addr, to: Addr, amount: Amount, flags: u8) -> Action {
    Action::Transfer {
        token,
        from,
        to,
        amount,
        memo: "m".into(),
        data: Vec::new(),
        flags,
        terms: 0,
    }
}

fn own(account: Account) -> Addr {
    Addr::own(account)
}

/// Where the last transfer came to rest.
fn rested(l: &MemLedger) -> Addr {
    l.events
        .iter()
        .rev()
        .find_map(|(_, e)| match e {
            Event::Transferred { to, .. } => Some(*to),
            _ => None,
        })
        .unwrap()
}

/// A token of ISSUER's, 10,000 authorized, 1,000 in each user's balance
/// (every user accepts it, so that what a test moves to a balance
/// lands), and TRUSTEE's offers.
fn world() -> (MemLedger, Tid) {
    let mut l = ledger();
    let t = l
        .push(
            ISSUER,
            &Action::Create {
                precision: 4,
                max_issued: 10_000,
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
            token: t,
            amount: 4_000,
            memo: String::new(),
        },
    )
    .unwrap();
    // Everybody of the cast accepts the token (its issuer did by creating
    // it); the users also let strangers' deposits land.
    for account in [TRUSTEE, BEN, STRANGER, EXCHANGE] {
        l.push(account, &Action::Accept { token: t }).unwrap();
    }
    for user in USERS {
        l.push(
            user,
            &Action::SetState {
                token: t,
                state: State::Accept,
            },
        )
        .unwrap();
        if user != ISSUER {
            l.push(ISSUER, &transfer(t, own(ISSUER), own(user), 1_000, 0))
                .unwrap();
        }
    }
    for (kind, offered) in [
        (
            ONE_WAY_OUT,
            terms::BENEFICIARY_WITHDRAWS | terms::ALL_OR_NOTHING,
        ),
        (ONE_WAY_IN, FUEL_TERMS),
        // (Not linked: what a linked row costs more is counted by
        // itself, `a_linked_row_costs_...`.)
        (LONG_LIVED, EXCHANGE_TERMS & !terms::LINKS),
    ] {
        l.push(
            TRUSTEE,
            &Action::SetOffer {
                token: t,
                kind,
                terms: Some(offered),
            },
        )
        .unwrap();
    }
    l.check(t);
    (l, t)
}

/// The kinds of address of the rule table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `{BEN, BEN}`: an account's own balance.
    Own,
    /// `{ISSUER, ISSUER}`: the issuer's own balance.
    Treasury,
    Unissued,
    Retired,
    /// `{TRUSTEE, BEN, WAITING, tag}`: a transfer TRUSTEE sent BEN that
    /// waits.
    Waiting,
    OneWayOut,
    OneWayIn,
    LongLived,
    Unoffered,
}

const KINDS: [Kind; 9] = [
    Kind::Own,
    Kind::Treasury,
    Kind::Unissued,
    Kind::Retired,
    Kind::Waiting,
    Kind::OneWayOut,
    Kind::OneWayIn,
    Kind::LongLived,
    Kind::Unoffered,
];

/// Makes the address of `kind` hold 100 and gives the address. (Unissued
/// holds what is not issued; retired holds 100 burned by BEN.)
fn open(l: &mut MemLedger, t: Tid, kind: Kind) -> Addr {
    let escrow = |l: &mut MemLedger, k: u8| {
        let addr = Addr::escrow(TRUSTEE, BEN, k);
        l.push(TRUSTEE, &transfer(t, own(TRUSTEE), addr, 100, 0))
            .unwrap();
        addr
    };
    let addr = match kind {
        Kind::Own => own(BEN),
        Kind::Treasury => own(ISSUER),
        Kind::Unissued => Addr::unissued(ISSUER),
        Kind::Retired => {
            l.push(
                BEN,
                &Action::Burn {
                    token: t,
                    amount: 100,
                    memo: String::new(),
                },
            )
            .unwrap();
            Addr::retired(ISSUER)
        }
        Kind::Waiting => {
            l.push(
                TRUSTEE,
                &transfer(t, own(TRUSTEE), own(BEN), 100, flag::WAIT),
            )
            .unwrap();
            rested(l)
        }
        Kind::OneWayOut => escrow(l, ONE_WAY_OUT),
        Kind::OneWayIn => escrow(l, ONE_WAY_IN),
        Kind::LongLived => escrow(l, LONG_LIVED),
        Kind::Unoffered => escrow(l, UNOFFERED),
    };
    l.check(t);
    addr
}

/// Who acts, in the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Who {
    Trustee,
    Beneficiary,
    Stranger,
    Issuer,
}
const WHO: [Who; 4] = [Who::Trustee, Who::Beneficiary, Who::Stranger, Who::Issuer];

fn account(who: Who, addr: &Addr) -> Account {
    match who {
        Who::Trustee => addr.trustee,
        Who::Beneficiary => addr.beneficiary,
        Who::Stranger => STRANGER,
        Who::Issuer => ISSUER,
    }
}

const OK: Result<()> = Ok(());
const fn no(e: Error) -> Result<()> {
    Err(e)
}

/// WHO MAY TAKE: the expected outcome of `who` moving funds out of an
/// address of `kind` to its own balance. `whole`: all that is there, or
/// one unit of it. `recallable`: whether the token still lets the issuer
/// act by its right. `frozen`: whether the address is frozen.
///
/// This function IS the "who may take" column of the rule table and the
/// issuer column beside it. The rules are not consulted to write it.
fn may_take(kind: Kind, who: Who, whole: bool, recallable: bool, frozen: bool) -> Result<()> {
    use Kind::*;
    // Unissued and retired are the token's: not frozen, no issuer's right.
    match (kind, who) {
        (Retired, _) => return no(Error::MayNotWithdraw),
        // (Its trustee and its beneficiary are the issuer.)
        (Unissued, Who::Stranger) => return no(Error::NotOwner),
        (Unissued, _) => return OK,
        _ => {}
    }
    // For an own balance, trustee and beneficiary are the one account;
    // for the treasury that account is the issuer.
    let party = who != Who::Stranger && (who != Who::Issuer || kind == Treasury);
    let withdraws = match (kind, who) {
        (Own | Treasury, _) => party,
        (Waiting | LongLived | Unoffered, Who::Trustee | Who::Beneficiary) => true,
        (OneWayOut, Who::Beneficiary) => true,
        (OneWayIn, Who::Trustee) => true,
        _ => false,
    };
    // All or nothing: a transfer that waits, and what TRUSTEE offers so.
    let partial = !matches!(kind, Waiting | OneWayOut);
    // The issuer's right: on every address of its token, unless the token
    // denied it. Not bound by the withdraw bits, the whole-only rule or
    // the freeze.
    // (The treasury's account is the issuer, under each of its roles.)
    let issuer = who == Who::Issuer || (kind == Treasury && who != Who::Stranger);
    if issuer && recallable {
        return OK;
    }
    if !party {
        return no(Error::Unauthorized);
    }
    if frozen {
        return no(Error::Frozen);
    }
    if !withdraws {
        return no(Error::MayNotWithdraw);
    }
    if !whole && !partial {
        return no(Error::WholeOnly);
    }
    OK
}

fn take_cell(kind: Kind, who: Who, whole: bool, recallable: bool, frozen: bool) {
    let (mut l, t) = world();
    let addr = open(&mut l, t, kind);
    if frozen {
        if addr.is_of_token() {
            // Unissued and retired cannot be frozen at all.
            assert_eq!(
                l.push(
                    ISSUER,
                    &Action::Freeze {
                        token: t,
                        addr,
                        frozen: true
                    }
                ),
                Err(Error::BadAddress)
            );
        } else {
            l.push(
                ISSUER,
                &Action::Freeze {
                    token: t,
                    addr,
                    frozen: true,
                },
            )
            .unwrap();
        }
    }
    if !recallable {
        l.push(
            ISSUER,
            &Action::SetTokenConf {
                token: t,
                setting: token_flag::UNRECALLABLE,
            },
        )
        .unwrap();
    }
    let sender = account(who, &addr);
    let have = l.at(t, &addr);
    let amount = if whole {
        if kind == Kind::Unissued {
            500
        } else {
            have
        }
    } else {
        1
    };
    // To the sender's own balance; out of that balance, to another's
    // (which accepts the token, so it lands).
    let home = if own(sender) == addr {
        own(STRANGER)
    } else {
        own(sender)
    };
    let before = l.at(t, &home);
    let got = l
        .push(sender, &transfer(t, addr, home, amount, 0))
        .map(|_| ());
    let cell = format!(
        "take {kind:?} by {who:?}, whole {whole}, recallable {recallable}, frozen {frozen}"
    );
    assert_eq!(
        got,
        may_take(kind, who, whole, recallable, frozen),
        "{cell}"
    );
    if got.is_ok() {
        assert_eq!(l.at(t, &addr), have - amount, "{cell}");
        assert_eq!(l.at(t, &home), before + amount, "{cell}");
        // The issuer's transfer out of a frozen address leaves it frozen
        // (while it is still a row).
        if frozen && !addr.is_of_token() {
            if let Some(row) = l.row(t, &addr) {
                assert!(row.orders & orders::FROZEN != 0, "{cell}: no longer frozen");
            }
        }
    } else {
        assert_eq!(l.at(t, &addr), have, "{cell}");
    }
    l.check(t);
}

#[test]
fn the_rule_table_who_may_take() {
    for kind in KINDS {
        for who in WHO {
            for whole in [true, false] {
                for recallable in [true, false] {
                    for frozen in [false, true] {
                        take_cell(kind, who, whole, recallable, frozen);
                    }
                }
            }
        }
    }
}

/// What a deposit does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Arrival {
    Lands,
    /// In a temporary escrow the sender holds for the account.
    Waits,
    Refused(Error),
}

/// WHO MAY DEPOSIT, AND WHAT ARRIVAL DOES: the expected outcome of `who`
/// moving funds from its own balance into an address of `kind`.
/// `state`: what the receiving account does with the token, for an own
/// balance. `open`: whether the escrow exists yet. `wait`: the transfer's
/// `WAIT` flag.
///
/// This function IS the "who may deposit" and "arrival" columns.
#[allow(clippy::too_many_arguments)]
fn arrival(
    kind: Kind,
    who: Who,
    state: State,
    open: bool,
    wait: bool,
    recallable: bool,
    frozen: bool,
) -> Arrival {
    use Arrival::*;
    use Kind::*;
    let right = who == Who::Issuer && recallable;
    match kind {
        Waiting | Unissued => return Refused(Error::ReservedType),
        Retired => {
            return if wait {
                Refused(Error::NoAckHere)
            } else {
                Lands
            }
        }
        _ => {}
    }
    if frozen && !right {
        return Refused(Error::Frozen);
    }
    if matches!(kind, Own | Treasury) {
        // (The trustee and the beneficiary of an own balance are its
        // account: that is not a deposit, it is the same address.)
        return match state {
            State::Reject => Refused(Error::Rejected),
            State::Accept if !wait => Lands,
            _ => Waits,
        };
    }
    if wait {
        return Refused(Error::NoAckHere);
    }
    let party = matches!(who, Who::Trustee | Who::Beneficiary);
    if !open && kind == Unoffered {
        // No offer: only its trustee opens it.
        return if who == Who::Trustee {
            Lands
        } else {
            Refused(Error::NotOpen)
        };
    }
    if party || kind == OneWayIn || right {
        return Lands;
    }
    Refused(Error::NoDeposits)
}

#[allow(clippy::too_many_arguments)]
fn deposit_cell(
    kind: Kind,
    who: Who,
    state: State,
    opened: bool,
    wait: bool,
    recallable: bool,
    frozen: bool,
) {
    let (mut l, t) = world();
    let addr = if opened
        || matches!(
            kind,
            Kind::Own | Kind::Treasury | Kind::Unissued | Kind::Retired | Kind::Waiting
        ) {
        open(&mut l, t, kind)
    } else {
        Addr::escrow(
            TRUSTEE,
            BEN,
            match kind {
                Kind::OneWayOut => ONE_WAY_OUT,
                Kind::OneWayIn => ONE_WAY_IN,
                Kind::LongLived => LONG_LIVED,
                _ => UNOFFERED,
            },
        )
    };
    let sender = account(who, &addr);
    // Depositing into one's own balance from it is no transfer.
    if own(sender) == addr {
        return;
    }
    if addr.is_own() {
        l.push(addr.trustee, &Action::SetState { token: t, state })
            .unwrap();
    }
    let was_frozen = frozen && !addr.is_of_token() && l.row(t, &addr).is_some();
    if was_frozen {
        l.push(
            ISSUER,
            &Action::Freeze {
                token: t,
                addr,
                frozen: true,
            },
        )
        .unwrap();
    }
    if !recallable {
        l.push(
            ISSUER,
            &Action::SetTokenConf {
                token: t,
                setting: token_flag::UNRECALLABLE,
            },
        )
        .unwrap();
    }
    let (have, before) = (l.at(t, &addr), l.own(sender, t));
    l.events.clear();
    let got = l.push(
        sender,
        &transfer(t, own(sender), addr, 7, if wait { flag::WAIT } else { 0 }),
    );
    let cell = format!(
        "deposit into {kind:?} by {who:?}: {state:?}, open {opened}, wait {wait}, recallable {recallable}, frozen {frozen}"
    );
    let expected = arrival(kind, who, state, opened, wait, recallable, was_frozen);
    match (got, expected) {
        (Ok(_), Arrival::Lands) => {
            assert_eq!(rested(&l), addr, "{cell}");
            assert_eq!(l.at(t, &addr), have + 7, "{cell}");
        }
        (Ok(_), Arrival::Waits) => {
            let at = rested(&l);
            assert_eq!(
                (at.trustee, at.beneficiary, at.kind),
                (sender, addr.trustee, kind::WAITING),
                "{cell}"
            );
            assert_eq!(
                l.row(t, &at),
                Some(Row {
                    amount: 7,
                    terms: terms::WAITING,
                    orders: 0
                }),
                "{cell}"
            );
            assert_eq!(l.at(t, &addr), have, "{cell}");
        }
        (Err(e), Arrival::Refused(expected)) => {
            assert_eq!(e, expected, "{cell}");
            assert_eq!((l.at(t, &addr), l.own(sender, t)), (have, before), "{cell}");
        }
        (got, expected) => panic!("{cell}: {got:?}, expected {expected:?}"),
    }
    if was_frozen {
        assert!(
            l.row(t, &addr).unwrap().orders & orders::FROZEN != 0,
            "{cell}: no longer frozen"
        );
    }
    l.check(t);
}

#[test]
fn the_rule_table_who_may_deposit_and_what_arrival_does() {
    for kind in KINDS {
        for who in WHO {
            for state in [State::Ask, State::Accept, State::Reject] {
                for opened in [true, false] {
                    for wait in [false, true] {
                        for recallable in [true, false] {
                            for frozen in [false, true] {
                                deposit_cell(kind, who, state, opened, wait, recallable, frozen);
                            }
                        }
                    }
                }
            }
        }
    }
}

// ---- arrival, the lines of the table that are not one cell ----

#[test]
fn an_own_balance_takes_what_its_account_sends_it_and_what_comes_back_from_what_it_held() {
    let (mut l, t) = world();
    // BEN rejects the token: what waits for it already, and what it held
    // as trustee, still come home.
    let waiting = open(&mut l, t, Kind::Waiting);
    l.push(
        BEN,
        &Action::SetState {
            token: t,
            state: State::Reject,
        },
    )
    .unwrap();
    l.push(
        TRUSTEE,
        &Action::SetState {
            token: t,
            state: State::Reject,
        },
    )
    .unwrap();
    // BEN accepts it by its own act, although it now rejects the token.
    l.push(BEN, &transfer(t, waiting, own(BEN), 100, 0))
        .unwrap();
    assert_eq!(rested(&l), own(BEN));
    // And one sent back lands with its sender, whatever the sender says
    // of the token: it held the funds.
    l.push(
        BEN,
        &Action::SetState {
            token: t,
            state: State::Ask,
        },
    )
    .unwrap();
    let waiting = open(&mut l, t, Kind::Waiting);
    l.push(BEN, &transfer(t, waiting, own(TRUSTEE), 100, 0))
        .unwrap();
    assert_eq!(rested(&l), own(TRUSTEE));
    l.check(t);
}

#[test]
fn a_stranger_deposits_nothing_withdrawable_for_an_account_that_rejects_the_token() {
    let (mut l, t) = world();
    // An escrow anyone may deposit into and the beneficiary may withdraw.
    let both = terms::DEFAULT | terms::ANYONE_DEPOSITS;
    l.push(
        TRUSTEE,
        &Action::SetOffer {
            token: t,
            kind: 30,
            terms: Some(both),
        },
    )
    .unwrap();
    l.push(
        BEN,
        &Action::SetState {
            token: t,
            state: State::Reject,
        },
    )
    .unwrap();
    let pot = Addr::escrow(TRUSTEE, BEN, 30);
    assert_eq!(
        l.push(STRANGER, &transfer(t, own(STRANGER), pot, 5, 0)),
        Err(Error::Rejected)
    );
    // Its trustee may; and fuel, which BEN could not withdraw, cannot be
    // refused.
    l.push(TRUSTEE, &transfer(t, own(TRUSTEE), pot, 5, 0))
        .unwrap();
    assert_eq!(
        l.push(STRANGER, &transfer(t, own(STRANGER), pot, 5, 0)),
        Err(Error::Rejected)
    );
    l.push(
        STRANGER,
        &transfer(
            t,
            own(STRANGER),
            Addr::escrow(TRUSTEE, BEN, ONE_WAY_IN),
            5,
            0,
        ),
    )
    .unwrap();
    l.check(t);
}

/// THE FIRST PAYMENT of a token to an account is held under its sender:
/// an account that has no balance row has not accepted the token, and no
/// deposit makes its row. It accepts the token (its own act, with its own
/// event), and then claims the funds by its own transfer.
#[test]
fn a_first_payment_is_held_by_its_sender_until_the_receiver_accepts_the_token_and_claims_it() {
    let (mut l, t) = world();
    // VSERVER has never touched the token: no row, no setting.
    assert_eq!(l.row(t, &own(VSERVER)), None);
    l.push(BEN, &transfer(t, own(BEN), own(VSERVER), 40, 0))
        .unwrap();
    let held = rested(&l);
    // An ordinary transfer that waits: in the SENDER's namespace, with
    // the waiting terms; the receiver still has no row.
    assert_eq!(
        (held.trustee, held.beneficiary, held.kind),
        (BEN, VSERVER, kind::WAITING)
    );
    assert_eq!(
        l.row(t, &held),
        Some(Row {
            amount: 40,
            terms: terms::WAITING,
            orders: 0
        })
    );
    assert_eq!(l.row(t, &own(VSERVER)), None);
    // The sender may take it back until it is claimed.
    l.push(BEN, &transfer(t, held, own(BEN), 40, 0)).unwrap();
    l.push(BEN, &transfer(t, own(BEN), own(VSERVER), 40, 0))
        .unwrap();
    let held = rested(&l);
    // A CLAIM DOES NOT ACCEPT BY ITSELF: refused until the account has
    // accepted the token.
    assert_eq!(
        l.push(VSERVER, &transfer(t, held, own(VSERVER), 40, 0)),
        Err(Error::NotAccepted)
    );
    assert_eq!(l.row(t, &own(VSERVER)), None);
    l.push(VSERVER, &Action::Accept { token: t }).unwrap();
    assert_eq!(l.row(t, &own(VSERVER)), Some(Row::own()));
    l.push(VSERVER, &transfer(t, held, own(VSERVER), 40, 0))
        .unwrap();
    assert_eq!(
        l.row(t, &own(VSERVER)),
        Some(Row {
            amount: 40,
            terms: terms::OWN,
            orders: 0
        })
    );
    // Having accepted the token is not letting strangers' deposits land:
    // the next payment waits too, until the account says they land.
    l.push(BEN, &transfer(t, own(BEN), own(VSERVER), 1, 0))
        .unwrap();
    assert!(rested(&l).is_pending());
    l.push(
        VSERVER,
        &Action::SetState {
            token: t,
            state: State::Accept,
        },
    )
    .unwrap();
    l.push(BEN, &transfer(t, own(BEN), own(VSERVER), 7, 0))
        .unwrap();
    assert_eq!(rested(&l), own(VSERVER));
    l.check(t);
}

/// ACCEPTING A TOKEN IS AN ACT OF ITS OWN (the design's "Accepting a
/// token", A, B, D, E). An account that has not accepted a token holds
/// none of it, as a trustee of any kind: it is paid nothing into its own
/// balance (whoever sends it, the issuer included), it claims nothing,
/// it offers nothing, sets no row up, sets no arrival state, and cannot
/// be frozen. Everything sent to it is held under its sender.
#[test]
fn an_account_that_has_not_accepted_a_token_holds_none_of_it() {
    let (mut l, t) = world();
    let new = VSERVER;
    assert_eq!(l.row(t, &own(new)), None);
    // Everything sent to it is held under the sender, whoever sends it,
    // and with or without the flag.
    for (sender, flags) in [(BEN, 0), (ISSUER, 0), (TRUSTEE, flag::WAIT)] {
        l.push(sender, &transfer(t, own(sender), own(new), 5, flags))
            .unwrap();
        let held = rested(&l);
        assert_eq!(
            (held.trustee, held.beneficiary, held.kind),
            (sender, new, kind::WAITING)
        );
        // It cannot take it in.
        assert_eq!(
            l.push(new, &transfer(t, held, own(new), 5, 0)),
            Err(Error::NotAccepted)
        );
        // Nor does the issuer land it there by its right: what the
        // issuer sends it is held under the issuer.
        l.push(ISSUER, &transfer(t, held, own(new), 5, 0)).unwrap();
        let held = rested(&l);
        assert_eq!(
            (held.trustee, held.beneficiary, held.kind),
            (ISSUER, new, kind::WAITING)
        );
    }
    assert_eq!(l.row(t, &own(new)), None);
    // It has no arrival state to set, offers nothing, sets nothing up
    // (not its own balance, not an escrow in its namespace), opens no
    // escrow by a transfer of its own, and is not frozen.
    assert_eq!(
        l.push(
            new,
            &Action::SetState {
                token: t,
                state: State::Accept
            }
        ),
        Err(Error::NotAccepted)
    );
    assert_eq!(
        l.push(
            new,
            &Action::SetOffer {
                token: t,
                kind: FUEL,
                terms: Some(FUEL_TERMS)
            }
        ),
        Err(Error::NotAccepted)
    );
    let set_up = |addr: Addr| Action::SetOrder {
        token: t,
        addr,
        on: true,
        terms: None,
    };
    assert_eq!(l.push(new, &set_up(own(new))), Err(Error::NotAccepted));
    assert_eq!(
        l.push(new, &set_up(Addr::escrow(new, BEN, UNOFFERED))),
        Err(Error::NotAccepted)
    );
    assert_eq!(
        l.push(
            ISSUER,
            &Action::Freeze {
                token: t,
                addr: own(new),
                frozen: true
            }
        ),
        Err(Error::NotAccepted)
    );
    assert_eq!(l.row(t, &own(new)), None);
    // It may be the BENEFICIARY of what another account holds, where it
    // could not withdraw it: it is no trustee there (billing's fuel).
    l.push(
        BEN,
        &transfer(t, own(BEN), Addr::escrow(TRUSTEE, new, ONE_WAY_IN), 5, 0),
    )
    .unwrap();
    // And of an escrow it could withdraw from: but only into a balance,
    // which it has not.
    let pot = Addr::escrow(TRUSTEE, new, LONG_LIVED);
    l.push(TRUSTEE, &transfer(t, own(TRUSTEE), pot, 5, 0))
        .unwrap();
    assert_eq!(
        l.push(new, &transfer(t, pot, own(new), 5, 0)),
        Err(Error::NotAccepted)
    );
    // ACCEPTANCE: its own event, to the account (and to the issuer only
    // of a token whose issuer sees all); the balance row is the record.
    l.events.clear();
    l.push(new, &Action::Accept { token: t }).unwrap();
    assert_eq!(
        l.events,
        vec![(
            Audience::of(&[new]),
            Event::Accepted {
                token: t,
                account: new,
                issuer: 0
            }
        )]
    );
    assert_eq!(l.row(t, &own(new)), Some(Row::own()));
    // Again: nothing, and nobody is told.
    l.events.clear();
    l.push(new, &Action::Accept { token: t }).unwrap();
    assert!(l.events.is_empty());
    assert_eq!(
        l.push(new, &Action::Accept { token: 99 }),
        Err(Error::TokenNotFound)
    );
    // Now all of it is open to it.
    l.push(new, &transfer(t, pot, own(new), 5, 0)).unwrap();
    l.push(
        new,
        &Action::SetOffer {
            token: t,
            kind: FUEL,
            terms: Some(FUEL_TERMS),
        },
    )
    .unwrap();
    l.push(new, &set_up(Addr::escrow(new, BEN, UNOFFERED)))
        .unwrap();
    l.push(
        ISSUER,
        &Action::Freeze {
            token: t,
            addr: own(new),
            frozen: true,
        },
    )
    .unwrap();
    l.push(
        ISSUER,
        &Action::Freeze {
            token: t,
            addr: own(new),
            frozen: false,
        },
    )
    .unwrap();
    // THE RECORD IS NEVER REMOVED: emptied, back to "ask", no order, not
    // frozen, the balance row stays.
    l.push(new, &transfer(t, own(new), own(BEN), 5, 0)).unwrap();
    assert_eq!(l.row(t, &own(new)), Some(Row::own()));
    l.check(t);
}

#[test]
fn funds_are_not_sent_to_a_name_that_is_nobodys() {
    let (mut l, t) = world();
    assert_eq!(
        l.push(BEN, &transfer(t, own(BEN), own(NOBODY), 1, 0)),
        Err(Error::NoSuchAccount)
    );
    let fuel = Addr::escrow(TRUSTEE, NOBODY, ONE_WAY_IN);
    assert_eq!(
        l.push(BEN, &transfer(t, own(BEN), fuel, 1, 0)),
        Err(Error::NoSuchAccount)
    );
}

#[test]
fn an_offer_names_who_may_withdraw_and_only_what_can_be_offered() {
    let (mut l, t) = world();
    let offer = |terms| Action::SetOffer {
        token: t,
        kind: 40,
        terms: Some(terms),
    };
    // Funds nobody could take out are refused: only retired has neither bit.
    assert_eq!(l.push(TRUSTEE, &offer(0)), Err(Error::BadSettings));
    assert_eq!(
        l.push(TRUSTEE, &offer(terms::ANYONE_DEPOSITS | terms::KEEP_ZERO)),
        Err(Error::BadSettings)
    );
    // Reject is an own balance's, and 0x80 is no term. (0x08 is one:
    // the trustee links the row's transfers by counterparty.)
    for bad in [terms::REFUSES, 0x80] {
        assert_eq!(
            l.push(TRUSTEE, &offer(terms::DEFAULT | bad)),
            Err(Error::BadSettings)
        );
    }
    for reserved in [kind::WAITING, kind::UNISSUED, kind::RETIRED] {
        let action = Action::SetOffer {
            token: t,
            kind: reserved,
            terms: Some(terms::DEFAULT),
        };
        assert_eq!(l.push(TRUSTEE, &action), Err(Error::ReservedType));
    }
    assert_eq!(
        l.push(
            TRUSTEE,
            &Action::SetOffer {
                token: 99,
                kind: 40,
                terms: None
            }
        ),
        Err(Error::TokenNotFound)
    );
    l.push(TRUSTEE, &offer(terms::TRUSTEE_WITHDRAWS)).unwrap();
    assert_eq!(l.offer(TRUSTEE, t, 40), Some(terms::TRUSTEE_WITHDRAWS));
    // An escrow keeps the terms it opened with when the offer changes.
    let addr = Addr::escrow(TRUSTEE, BEN, 40);
    l.push(BEN, &transfer(t, own(BEN), addr, 9, 0)).unwrap();
    l.push(TRUSTEE, &offer(EXCHANGE_TERMS)).unwrap();
    assert_eq!(l.row(t, &addr).unwrap().terms, terms::TRUSTEE_WITHDRAWS);
    l.push(
        TRUSTEE,
        &Action::SetOffer {
            token: t,
            kind: 40,
            terms: None,
        },
    )
    .unwrap();
    assert_eq!(l.offer(TRUSTEE, t, 40), None);
    l.check(t);
}

// ---- the issuer, and the freeze bit ----

#[test]
fn a_freeze_stops_both_parties_both_ways_and_unfreezing_restores_them() {
    let (mut l, t) = world();
    let addr = open(&mut l, t, Kind::LongLived);
    l.push(
        ISSUER,
        &Action::Freeze {
            token: t,
            addr,
            frozen: true,
        },
    )
    .unwrap();
    for party in [TRUSTEE, BEN] {
        assert_eq!(
            l.push(party, &transfer(t, addr, own(party), 1, 0)),
            Err(Error::Frozen)
        );
        assert_eq!(
            l.push(party, &transfer(t, own(party), addr, 1, 0)),
            Err(Error::Frozen)
        );
    }
    // Saying it again changes nothing and tells nobody.
    l.events.clear();
    l.push(
        ISSUER,
        &Action::Freeze {
            token: t,
            addr,
            frozen: true,
        },
    )
    .unwrap();
    assert!(l.events.is_empty());
    l.push(
        ISSUER,
        &Action::Freeze {
            token: t,
            addr,
            frozen: false,
        },
    )
    .unwrap();
    assert_eq!(
        l.events,
        vec![(
            Audience::of(&[TRUSTEE, BEN]),
            Event::OrdersSet {
                token: t,
                addr,
                terms: l.row(t, &addr).unwrap().terms,
                orders: 0
            }
        )]
    );
    for party in [TRUSTEE, BEN] {
        l.push(party, &transfer(t, addr, own(party), 1, 0)).unwrap();
        l.push(party, &transfer(t, own(party), addr, 1, 0)).unwrap();
    }
    l.check(t);
}

#[test]
fn only_the_issuer_sets_and_clears_the_freeze_bit() {
    let (mut l, t) = world();
    let addr = open(&mut l, t, Kind::LongLived);
    for other in [TRUSTEE, BEN, STRANGER, SERVICE] {
        for frozen in [true, false] {
            assert_eq!(
                l.push(
                    other,
                    &Action::Freeze {
                        token: t,
                        addr,
                        frozen
                    }
                ),
                Err(Error::NotOwner)
            );
        }
    }
    assert_eq!(
        l.push(
            ISSUER,
            &Action::Freeze {
                token: 99,
                addr,
                frozen: true
            }
        ),
        Err(Error::TokenNotFound)
    );
    l.push(
        ISSUER,
        &Action::Freeze {
            token: t,
            addr,
            frozen: true,
        },
    )
    .unwrap();
    for other in [TRUSTEE, BEN, STRANGER] {
        assert_eq!(
            l.push(
                other,
                &Action::Freeze {
                    token: t,
                    addr,
                    frozen: false
                }
            ),
            Err(Error::NotOwner)
        );
        // Nor does a party's own action over its orders touch it.
        let _ = l.push(
            other,
            &Action::SetOrder {
                token: t,
                addr,
                on: false,
                terms: None,
            },
        );
    }
    assert_eq!(l.row(t, &addr).unwrap().orders, orders::FROZEN);
}

#[test]
fn a_frozen_address_keeps_its_row_at_zero_and_an_escrow_that_is_not_open_is_not_frozen() {
    let (mut l, t) = world();
    // The balance of an account that has not accepted the token is not
    // there to freeze; one that has is frozen, takes nothing, and stays.
    assert_eq!(l.row(t, &own(VSERVER)), None);
    assert_eq!(
        l.push(
            ISSUER,
            &Action::Freeze {
                token: t,
                addr: own(VSERVER),
                frozen: true
            }
        ),
        Err(Error::NotAccepted)
    );
    l.push(
        ISSUER,
        &Action::Freeze {
            token: t,
            addr: own(VSERVER),
            frozen: false,
        },
    )
    .unwrap();
    l.push(VSERVER, &Action::Accept { token: t }).unwrap();
    l.push(
        ISSUER,
        &Action::Freeze {
            token: t,
            addr: own(VSERVER),
            frozen: true,
        },
    )
    .unwrap();
    assert_eq!(
        l.row(t, &own(VSERVER)),
        Some(Row {
            amount: 0,
            terms: terms::OWN,
            orders: orders::FROZEN
        })
    );
    assert_eq!(
        l.push(BEN, &transfer(t, own(BEN), own(VSERVER), 1, 0)),
        Err(Error::Frozen)
    );
    l.push(
        ISSUER,
        &Action::Freeze {
            token: t,
            addr: own(VSERVER),
            frozen: false,
        },
    )
    .unwrap();
    assert_eq!(l.row(t, &own(VSERVER)), Some(Row::own()));
    // An escrow nobody opened has no terms to keep.
    let unopened = Addr::escrow(TRUSTEE, BEN, LONG_LIVED);
    assert_eq!(
        l.push(
            ISSUER,
            &Action::Freeze {
                token: t,
                addr: unopened,
                frozen: true
            }
        ),
        Err(Error::NotOpen)
    );
    l.push(
        ISSUER,
        &Action::Freeze {
            token: t,
            addr: unopened,
            frozen: false,
        },
    )
    .unwrap();
    // A frozen escrow the issuer empties stays, frozen, until unfrozen.
    let addr = open(&mut l, t, Kind::Unoffered);
    l.push(
        ISSUER,
        &Action::Freeze {
            token: t,
            addr,
            frozen: true,
        },
    )
    .unwrap();
    l.push(ISSUER, &transfer(t, addr, Addr::retired(ISSUER), 100, 0))
        .unwrap();
    assert_eq!(
        l.row(t, &addr),
        Some(Row {
            amount: 0,
            terms: terms::DEFAULT,
            orders: orders::FROZEN
        })
    );
    l.push(
        ISSUER,
        &Action::Freeze {
            token: t,
            addr,
            frozen: false,
        },
    )
    .unwrap();
    assert_eq!(l.row(t, &addr), None);
    l.check(t);
}

/// ONLY THE TRUSTEE CREATES AN ESCROW IN ITS NAMESPACE: an address whose
/// trustee is not its beneficiary comes into existence by the trustee's
/// act (its own transfer, or the set-up action), or under the trustee's
/// standing offer for the kind; never by a beneficiary's or a stranger's
/// act alone.
#[test]
fn only_the_trustee_creates_an_escrow_in_its_namespace() {
    let (mut l, t) = world();
    let unoffered = Addr::escrow(TRUSTEE, BEN, UNOFFERED);
    let set_up = |addr: Addr, terms: Option<u8>| Action::SetOrder {
        token: t,
        addr,
        on: true,
        terms,
    };
    // No offer for the kind: nobody but the trustee, by deposit or by
    // the set-up action.
    for other in [BEN, STRANGER, ISSUER] {
        assert_eq!(
            l.push(other, &transfer(t, own(other), unoffered, 5, 0)),
            Err(Error::NotOpen),
            "{other}"
        );
    }
    assert_eq!(l.push(BEN, &set_up(unoffered, None)), Err(Error::NotOpen));
    assert_eq!(
        l.push(STRANGER, &set_up(unoffered, None)),
        Err(Error::Unauthorized)
    );
    assert_eq!(l.row(t, &unoffered), None);
    // The trustee sets it up before it is funded: empty, with the terms
    // it gives and its own order bit, and kept.
    let given = terms::BENEFICIARY_WITHDRAWS | terms::ANYONE_DEPOSITS;
    l.events.clear();
    l.push(TRUSTEE, &set_up(unoffered, Some(given))).unwrap();
    assert_eq!(
        l.row(t, &unoffered),
        Some(Row {
            amount: 0,
            terms: given,
            orders: orders::TRUSTEE_PROVES
        })
    );
    assert_eq!(
        l.events,
        vec![(
            Audience::of(&[TRUSTEE, BEN]),
            Event::OrdersSet {
                token: t,
                addr: unoffered,
                terms: given,
                orders: orders::TRUSTEE_PROVES
            }
        )]
    );
    // A later deposit lands under those terms (a stranger's, here: the
    // third-party bit), and the first withdrawal is proven by the order.
    l.push(STRANGER, &transfer(t, own(STRANGER), unoffered, 5, 0))
        .unwrap();
    assert_eq!(
        l.push(TRUSTEE, &transfer(t, unoffered, own(TRUSTEE), 5, 0)),
        Err(Error::MayNotWithdraw)
    );
    l.proofs.clear();
    l.push(BEN, &transfer(t, unoffered, own(BEN), 5, 0))
        .unwrap();
    assert_eq!(l.proofs.len(), 1);
    // On a row that exists the beneficiary sets its own bit; terms are
    // fixed: other terms are refused, the row's own are accepted.
    l.push(BEN, &set_up(unoffered, None)).unwrap();
    assert_eq!(
        l.push(TRUSTEE, &set_up(unoffered, Some(terms::DEFAULT))),
        Err(Error::BadSettings)
    );
    l.push(TRUSTEE, &set_up(unoffered, Some(given))).unwrap();
    // An unfunded row is removed again by withdrawing the orders on it.
    for party in [TRUSTEE, BEN] {
        l.push(
            party,
            &Action::SetOrder {
                token: t,
                addr: unoffered,
                on: false,
                terms: None,
            },
        )
        .unwrap();
    }
    assert_eq!(l.row(t, &unoffered), None);
    // With no terms given: the trustee's offer for the kind if it has
    // one, else the default.
    let offered = Addr::escrow(TRUSTEE, BEN, LONG_LIVED);
    l.push(TRUSTEE, &set_up(offered, None)).unwrap();
    assert_eq!(
        l.row(t, &offered).unwrap().terms,
        l.offer(TRUSTEE, t, LONG_LIVED).unwrap()
    );
    l.push(TRUSTEE, &set_up(unoffered, None)).unwrap();
    assert_eq!(l.row(t, &unoffered).unwrap().terms, terms::DEFAULT);
    // What cannot be given: terms no offer could have, and any for an
    // own balance (whose account opens it, like any escrow of its own).
    let other = Addr::escrow(TRUSTEE, STRANGER, UNOFFERED);
    for bad in [0, terms::REFUSES | terms::DEFAULT, terms::KEEP_ZERO] {
        assert_eq!(
            l.push(TRUSTEE, &set_up(other, Some(bad))),
            Err(Error::BadSettings)
        );
    }
    // (An own balance is opened by accepting the token, never here.)
    assert_eq!(
        l.push(VSERVER, &set_up(own(VSERVER), None)),
        Err(Error::NotAccepted)
    );
    assert_eq!(
        l.push(
            EXCHANGE,
            &set_up(own(EXCHANGE), Some(terms::DEFAULT | terms::KEEP_ZERO))
        ),
        Err(Error::BadSettings)
    );
    l.push(EXCHANGE, &set_up(own(EXCHANGE), None)).unwrap();
    assert_eq!(
        l.row(t, &own(EXCHANGE)),
        Some(Row {
            amount: 0,
            terms: terms::OWN,
            orders: orders::PROVES
        })
    );
    // Not for an account that does not exist, a token that does not, or
    // a transfer that waits (made only by the transfer).
    assert_eq!(
        l.push(
            TRUSTEE,
            &set_up(Addr::escrow(TRUSTEE, NOBODY, UNOFFERED), None)
        ),
        Err(Error::NoSuchAccount)
    );
    let no_token = Action::SetOrder {
        token: 99,
        addr: other,
        on: true,
        terms: None,
    };
    assert_eq!(l.push(TRUSTEE, &no_token), Err(Error::TokenNotFound));
    assert_eq!(
        l.push(
            TRUSTEE,
            &set_up(Addr::tagged(TRUSTEE, BEN, kind::WAITING, 5), None)
        ),
        Err(Error::ReservedType)
    );
    // UNDER THE TRUSTEE'S OFFER a beneficiary's deposit opens the row,
    // and a stranger's where the offer's terms take strangers' deposits.
    let under_offer = Addr::escrow(TRUSTEE, STRANGER, LONG_LIVED);
    l.push(STRANGER, &transfer(t, own(STRANGER), under_offer, 5, 0))
        .unwrap();
    assert_eq!(
        l.row(t, &under_offer).unwrap().terms,
        l.offer(TRUSTEE, t, LONG_LIVED).unwrap()
    );
    l.check(t);
}

#[test]
fn a_waiting_transfer_whose_escrow_is_frozen_is_neither_accepted_nor_refused_until_unfrozen() {
    let (mut l, t) = world();
    let waiting = open(&mut l, t, Kind::Waiting);
    l.push(
        ISSUER,
        &Action::Freeze {
            token: t,
            addr: waiting,
            frozen: true,
        },
    )
    .unwrap();
    assert_eq!(
        l.push(BEN, &transfer(t, waiting, own(BEN), 100, 0)),
        Err(Error::Frozen)
    ); // accept
    assert_eq!(
        l.push(BEN, &transfer(t, waiting, own(TRUSTEE), 100, 0)),
        Err(Error::Frozen)
    ); // refuse
    assert_eq!(
        l.push(TRUSTEE, &transfer(t, waiting, own(TRUSTEE), 100, 0)),
        Err(Error::Frozen)
    ); // cancel
    l.push(
        ISSUER,
        &Action::Freeze {
            token: t,
            addr: waiting,
            frozen: false,
        },
    )
    .unwrap();
    l.push(BEN, &transfer(t, waiting, own(BEN), 100, 0))
        .unwrap();
    // (The issuer could have moved it while it was frozen.)
    let waiting = open(&mut l, t, Kind::Waiting);
    l.push(
        ISSUER,
        &Action::Freeze {
            token: t,
            addr: waiting,
            frozen: true,
        },
    )
    .unwrap();
    l.push(ISSUER, &transfer(t, waiting, own(TRUSTEE), 100, 0))
        .unwrap();
    l.check(t);
}

#[test]
fn the_issuer_gives_each_right_up_for_good_and_separately() {
    let (mut l, t) = world();
    let addr = open(&mut l, t, Kind::OneWayOut);
    let conf = |setting| Action::SetTokenConf { token: t, setting };
    let (recall, freeze) = (token_flag::UNRECALLABLE, token_flag::UNFREEZABLE);
    assert_eq!(l.push(BEN, &conf(recall)), Err(Error::NotOwner));
    // A setting is named by its bit's VALUE, as `Create` takes it. A bit
    // that is no setting, and no bit at all, name none.
    for none in [0, 32, 64, 128, 32 | recall] {
        assert_eq!(l.push(ISSUER, &conf(none)), Err(Error::BadFlag), "{none}");
    }
    // (8 is the issuer's history of the token, which goes on and off with
    // `SetHistory` and is no right given up.)
    for history in [8, 8 | recall] {
        assert_eq!(
            l.push(ISSUER, &conf(history)),
            Err(Error::HistoryBySetHistory),
            "{history}"
        );
    }
    assert_eq!(l.token(t).unwrap().flags, 0);
    // Unfreezable: no new freeze; what is frozen can still be unfrozen;
    // the issuer's transfers go on.
    l.push(
        ISSUER,
        &Action::Freeze {
            token: t,
            addr,
            frozen: true,
        },
    )
    .unwrap();
    l.push(ISSUER, &conf(freeze)).unwrap();
    // (2 is the bit's value: the setting of bit NUMBER 2 is another.)
    assert_eq!(l.token(t).unwrap().flags, token_flag::UNFREEZABLE);
    assert_eq!(
        l.push(
            ISSUER,
            &Action::Freeze {
                token: t,
                addr: own(BEN),
                frozen: true
            }
        ),
        Err(Error::Unfreezable)
    );
    l.push(ISSUER, &transfer(t, addr, own(ISSUER), 10, 0))
        .unwrap();
    l.push(
        ISSUER,
        &Action::Freeze {
            token: t,
            addr,
            frozen: false,
        },
    )
    .unwrap();
    assert_eq!(
        l.push(
            ISSUER,
            &Action::Freeze {
                token: t,
                addr,
                frozen: true
            }
        ),
        Err(Error::Unfreezable)
    );
    // Unrecallable: the issuer is a stranger to others' addresses.
    l.push(ISSUER, &conf(recall)).unwrap();
    assert_eq!(l.token(t).unwrap().flags, freeze | recall);
    assert_eq!(
        l.push(ISSUER, &transfer(t, addr, own(ISSUER), 10, 0)),
        Err(Error::Unauthorized)
    );
    assert_eq!(
        l.push(ISSUER, &transfer(t, own(BEN), own(ISSUER), 10, 0)),
        Err(Error::Unauthorized)
    );
    assert_eq!(
        l.token(t).unwrap().flags,
        token_flag::UNRECALLABLE | token_flag::UNFREEZABLE
    );
    // It still mints, and its own balance is its own.
    l.push(
        ISSUER,
        &Action::Mint {
            token: t,
            amount: 5,
            memo: String::new(),
        },
    )
    .unwrap();
    l.push(ISSUER, &transfer(t, own(ISSUER), own(BEN), 5, 0))
        .unwrap();
    l.check(t);
}

#[test]
fn the_issuers_rights_do_not_override_an_accounts_accept_ask_or_reject() {
    let (mut l, t) = world();
    l.push(
        BEN,
        &Action::SetState {
            token: t,
            state: State::Reject,
        },
    )
    .unwrap();
    assert_eq!(
        l.push(ISSUER, &transfer(t, own(ISSUER), own(BEN), 5, 0)),
        Err(Error::Rejected)
    );
    l.push(
        BEN,
        &Action::SetState {
            token: t,
            state: State::Ask,
        },
    )
    .unwrap();
    l.push(ISSUER, &transfer(t, own(ISSUER), own(BEN), 5, 0))
        .unwrap();
    assert!(rested(&l).is_pending());
}

/// THE ISSUER IS THE ACCOUNT THAT CREATED THE TOKEN, FOR GOOD (owner):
/// the token's terms are that account's service and its site. No action
/// changes the token row's issuer; there is no NFT, no offer of the
/// issuer's place, no renouncing. Creating the token is accepting it.
#[test]
fn the_issuer_is_the_account_that_created_the_token_for_good() {
    let mut l = ledger();
    l.events.clear();
    let t = l
        .push(
            ISSUER,
            &Action::Create {
                precision: 2,
                max_issued: 500,
                flags: 0,
                may_proxy: 0,
            },
        )
        .unwrap()
        .token()
        .unwrap();
    assert_eq!(l.token(t).unwrap().issuer, ISSUER);
    // Creation is an acceptance: the creator's balance is opened, with
    // the event of an acceptance; and the token is in its list.
    assert_eq!(
        l.events,
        vec![
            (
                Audience::Public,
                Event::TokenCreated {
                    token: t,
                    precision: 2,
                    max_issued: 500,
                    issuer: ISSUER,
                    flags: 0
                }
            ),
            (
                Audience::of(&[ISSUER]),
                Event::Accepted {
                    token: t,
                    account: ISSUER,
                    issuer: ISSUER
                }
            ),
        ]
    );
    assert_eq!(l.row(t, &own(ISSUER)), Some(Row::own()));
    assert_eq!(
        l.state.issued.iter().copied().collect::<Vec<_>>(),
        vec![(ISSUER, t)]
    );
    // Unissued and retired are the issuer's, and nobody else's.
    assert_eq!(l.at(t, &Addr::unissued(ISSUER)), 500);
    assert_eq!(l.at(t, &Addr::unissued(BEN)), 0);
    l.push(
        ISSUER,
        &Action::Mint {
            token: t,
            amount: 10,
            memo: String::new(),
        },
    )
    .unwrap();
    assert_eq!(
        l.push(ISSUER, &transfer(t, own(ISSUER), Addr::retired(BEN), 1, 0)),
        Err(Error::BadAddress)
    );
    l.push(
        ISSUER,
        &Action::Burn {
            token: t,
            amount: 1,
            memo: String::new(),
        },
    )
    .unwrap();
    assert_eq!(rested(&l), Addr::retired(ISSUER));
    // NOTHING CHANGES THE ISSUER: over long random sequences of every
    // action there is, each token's issuer is the account that created
    // it, and its list of tokens is what it created.
    for seed in 1..=20u64 {
        let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let (mut l, t) = world();
        let mut created = BTreeMap::from([(t, ISSUER)]);
        for _ in 0..300 {
            let tokens: Vec<Tid> = created.keys().copied().collect();
            let (sender, action) = random_action(&mut r, &CAST, &tokens);
            if let (Some(id), Action::Create { .. }) = (
                l.push(sender, &action).ok().and_then(|done| done.token()),
                &action,
            ) {
                created.insert(id, sender);
            }
            for (id, issuer) in &created {
                // (A token that was cancelled and swept has no record;
                // one that has a record has the issuer it started with.)
                if let Some(token) = l.token(*id) {
                    assert_eq!(token.issuer, *issuer, "after {action:?}");
                } else {
                    assert!(l
                        .state
                        .rows
                        .iter()
                        .all(|((t, _), row)| t != id || row.amount == 0));
                }
            }
        }
        let listed: Vec<(Tid, Account)> = l
            .state
            .issued
            .iter()
            .map(|(issuer, id)| (*id, *issuer))
            .collect();
        // (The record of a cancelled token goes, and its entry with it.)
        let mut expected: Vec<(Tid, Account)> = created
            .into_iter()
            .filter(|(id, _)| l.token(*id).is_some())
            .collect();
        expected.sort();
        let mut listed = listed;
        listed.sort();
        assert_eq!(listed, expected);
    }
}

/// A mock of an issuer that is a service: it approves BEN and nobody
/// else when asked.
fn approves_ben() -> Handler {
    Handler::new(|_, _, ask| match ask {
        Ask::Accept { account } if *account == BEN => Ok(Reply::Continue),
        _ => Err(Error::NotApproved),
    })
}

/// THE ISSUER'S SAY OVER WHO HOLDS ITS TOKEN (the design's "Accepting a
/// token", C and D).
#[test]
fn the_issuer_approves_or_rejects_an_account_in_advance_and_is_asked_where_it_chose_to_be() {
    let mut l = ledger();
    // (A token whose issuer has a say over its holders is one that may
    // proxy `accept`, which is asked for when the token is created; and
    // a token that may be proxied lets its issuer see all.)
    let create = |may_proxy| Action::Create {
        precision: 0,
        max_issued: 1_000,
        flags: token_flag::ISSUER_SEES_ALL,
        may_proxy,
    };
    let t = l
        .push(ISSUER, &create(proxy::ACCEPT))
        .unwrap()
        .token()
        .unwrap();
    l.push(
        ISSUER,
        &Action::Mint {
            token: t,
            amount: 100,
            memo: String::new(),
        },
    )
    .unwrap();
    let accept = Action::Accept { token: t };
    let hold = |account, holder| Action::SetHolder {
        token: t,
        account,
        holder,
    };
    let approves = |on: bool| Action::SetProxies {
        token: t,
        proxies: if on { proxy::ACCEPT } else { 0 },
    };
    // Only the issuer records anything; for an account that exists.
    assert_eq!(
        l.push(BEN, &hold(BEN, Some(Holder::Approved))),
        Err(Error::NotOwner)
    );
    assert_eq!(
        l.push(ISSUER, &hold(NOBODY, Some(Holder::Rejected))),
        Err(Error::NoSuchAccount)
    );
    assert_eq!(
        l.push(
            ISSUER,
            &Action::SetHolder {
                token: 99,
                account: BEN,
                holder: None
            }
        ),
        Err(Error::TokenNotFound)
    );

    // BY DEFAULT ANYONE ACCEPTS, UNLESS REJECTED IN ADVANCE; nobody is
    // asked.
    l.events.clear();
    l.push(ISSUER, &hold(STRANGER, Some(Holder::Rejected)))
        .unwrap();
    assert_eq!(
        l.events,
        vec![(
            Audience::of(&[ISSUER, STRANGER]),
            Event::HolderSet {
                token: t,
                account: STRANGER,
                issuer: ISSUER,
                holder: 2
            }
        )]
    );
    // (The same again: nothing, and nobody is told.)
    l.events.clear();
    l.push(ISSUER, &hold(STRANGER, Some(Holder::Rejected)))
        .unwrap();
    assert!(l.events.is_empty());
    assert_eq!(l.push(STRANGER, &accept), Err(Error::HolderRejected));
    assert_eq!(l.row(t, &own(STRANGER)), None);
    l.push(TRUSTEE, &accept).unwrap();
    assert!(l.asked.is_empty());
    // The record taken away, the account accepts like anyone.
    l.push(ISSUER, &hold(STRANGER, None)).unwrap();
    l.push(STRANGER, &accept).unwrap();

    // A REJECTION IN ADVANCE DOES NOTHING TO WHAT AN ACCOUNT ALREADY
    // HOLDS: it keeps its balance, is paid, pays, and accepting again is
    // still nothing.
    l.push(
        STRANGER,
        &Action::SetState {
            token: t,
            state: State::Accept,
        },
    )
    .unwrap();
    l.push(ISSUER, &transfer(t, own(ISSUER), own(STRANGER), 10, 0))
        .unwrap();
    l.push(ISSUER, &hold(STRANGER, Some(Holder::Rejected)))
        .unwrap();
    l.push(ISSUER, &transfer(t, own(ISSUER), own(STRANGER), 10, 0))
        .unwrap();
    l.push(STRANGER, &transfer(t, own(STRANGER), own(ISSUER), 5, 0))
        .unwrap();
    l.push(STRANGER, &accept).unwrap();
    assert_eq!(l.own(STRANGER, t), 15);

    // THE ISSUER CHOOSES ITS HOLDERS (the setting on). An issuer that is
    // a plain account has no service to ask: it runs an allow-list.
    l.push(ISSUER, &approves(true)).unwrap();
    assert_eq!(l.push(BEN, &accept), Err(Error::NotApproved));
    assert_eq!(
        l.asked,
        vec![(ISSUER, t, Ask::Accept { account: BEN })],
        "the issuer's account was called, and has no service"
    );
    assert_eq!(l.row(t, &own(BEN)), None);
    l.push(ISSUER, &hold(BEN, Some(Holder::Approved))).unwrap();
    l.asked.clear();
    l.push(BEN, &accept).unwrap();
    assert!(
        l.asked.is_empty(),
        "an account approved in advance is not asked about"
    );
    assert_eq!(l.row(t, &own(BEN)), Some(Row::own()));

    // AN ISSUER THAT IS A SERVICE IS ASKED where nothing is recorded:
    // `holderAsks(token, account)` on the issuer's account. Returning is
    // approval; not returning is the refusal. (The model's ledger checks
    // that the account's row is not written before the call.)
    l.issuer_services.insert(ISSUER, approves_ben());
    assert_eq!(l.push(EXCHANGE, &accept), Err(Error::NotApproved));
    assert_eq!(l.row(t, &own(EXCHANGE)), None);
    // (BEN, in another token of the same issuer: the call names the token.)
    let u = l
        .push(ISSUER, &create(proxy::ACCEPT))
        .unwrap()
        .token()
        .unwrap();
    l.push(
        ISSUER,
        &Action::SetProxies {
            token: u,
            proxies: proxy::ACCEPT,
        },
    )
    .unwrap();
    l.asked.clear();
    l.push(BEN, &Action::Accept { token: u }).unwrap();
    assert_eq!(l.asked, vec![(ISSUER, u, Ask::Accept { account: BEN })]);
    // A rejection in advance is not asked about either.
    l.push(ISSUER, &hold(VSERVER, Some(Holder::Rejected)))
        .unwrap();
    l.asked.clear();
    assert_eq!(l.push(VSERVER, &accept), Err(Error::HolderRejected));
    assert!(l.asked.is_empty());
    // The setting off again: anyone but the rejected.
    l.push(ISSUER, &approves(false)).unwrap();
    l.push(EXCHANGE, &accept).unwrap();
    assert_eq!(l.push(VSERVER, &accept), Err(Error::HolderRejected));

    // OPEN TO ALL: the issuer gives the right up for good. Rejections
    // stop binding; nothing more is recorded (records are only taken
    // away); the setting cannot come back.
    // (That is: `ACCEPT` leaves what the token may proxy, and with it
    // what it proxies.)
    l.push(ISSUER, &approves(true)).unwrap();
    l.push(
        ISSUER,
        &Action::GiveUpProxy {
            token: t,
            bits: proxy::ACCEPT,
        },
    )
    .unwrap();
    assert_eq!(
        (l.token(t).unwrap().proxies, l.token(t).unwrap().may_proxy),
        (0, 0)
    );
    assert_eq!(l.push(ISSUER, &approves(true)), Err(Error::BadProxy));
    assert_eq!(
        l.push(ISSUER, &hold(SERVICE, Some(Holder::Rejected))),
        Err(Error::OpenToAll)
    );
    l.asked.clear();
    l.push(VSERVER, &accept).unwrap();
    assert!(l.asked.is_empty());
    assert_eq!(l.holder(t, VSERVER), Some(Holder::Rejected));
    l.push(ISSUER, &hold(VSERVER, None)).unwrap();
    assert_eq!(l.holder(t, VSERVER), None);
    // A token created with nothing asked for is open to all from the
    // start: nothing is recorded for it and nobody is ever asked.
    let open = l.push(ISSUER, &create(0)).unwrap().token().unwrap();
    assert_eq!(
        l.push(
            ISSUER,
            &Action::SetHolder {
                token: open,
                account: BEN,
                holder: Some(Holder::Rejected)
            }
        ),
        Err(Error::OpenToAll)
    );
    assert_eq!(
        l.push(
            ISSUER,
            &Action::SetProxies {
                token: open,
                proxies: proxy::ACCEPT
            }
        ),
        Err(Error::BadProxy)
    );
    l.check(t);
}

/// THE ISSUER'S RIGHT TO READ IS FIXED WHEN THE TOKEN IS CREATED (owner):
/// given then or never, and never taken off. With it, the issuer is told
/// of every acceptance and every holder is listed for its queries;
/// without it, an acceptance is told to the account alone. Likewise a
/// transfer's events: for the accounts of its two addresses, and for the
/// issuer only of a token that lets it see all.
#[test]
fn whether_the_issuer_sees_all_is_given_at_creation_and_never_changed() {
    let mut l = ledger();
    let seen = l
        .push(
            ISSUER,
            &Action::Create {
                precision: 0,
                max_issued: 9,
                flags: token_flag::ISSUER_SEES_ALL,
                may_proxy: 0,
            },
        )
        .unwrap()
        .token()
        .unwrap();
    let unseen = l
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
    // (Alone, and with a setting that could be turned on: all of the
    // call is refused.)
    for token in [seen, unseen] {
        for setting in [
            token_flag::ISSUER_SEES_ALL,
            token_flag::ISSUER_SEES_ALL | token_flag::UNFREEZABLE,
        ] {
            assert_eq!(
                l.push(ISSUER, &Action::SetTokenConf { token, setting }),
                Err(Error::FixedAtCreation)
            );
        }
    }
    assert_eq!(l.token(unseen).unwrap().flags, 0);
    assert_eq!(l.token(seen).unwrap().flags, token_flag::ISSUER_SEES_ALL);
    assert_eq!(l.token(unseen).unwrap().flags, 0);
    l.events.clear();
    l.push(BEN, &Action::Accept { token: seen }).unwrap();
    l.push(BEN, &Action::Accept { token: unseen }).unwrap();
    assert_eq!(
        l.events,
        vec![
            (
                Audience::of(&[ISSUER, BEN]),
                Event::Accepted {
                    token: seen,
                    account: BEN,
                    issuer: ISSUER
                }
            ),
            (
                Audience::of(&[BEN]),
                Event::Accepted {
                    token: unseen,
                    account: BEN,
                    issuer: 0
                }
            ),
        ]
    );
    assert_eq!(
        l.state.accepted.iter().copied().collect::<Vec<_>>(),
        vec![(seen, ISSUER), (seen, BEN)]
    );
    // A TRANSFER between two other accounts is for those accounts; and
    // for the issuer of the token that lets its issuer see all.
    for token in [seen, unseen] {
        l.push(
            ISSUER,
            &Action::Mint {
                token,
                amount: 5,
                memo: String::new(),
            },
        )
        .unwrap();
        l.push(TRUSTEE, &Action::Accept { token }).unwrap();
        l.push(ISSUER, &transfer(token, own(ISSUER), own(BEN), 2, 0))
            .unwrap();
        l.push(BEN, &transfer(token, rested(&l), own(BEN), 2, 0))
            .unwrap();
        l.events.clear();
        l.push(BEN, &transfer(token, own(BEN), own(TRUSTEE), 2, 0))
            .unwrap();
        l.push(TRUSTEE, &transfer(token, rested(&l), own(TRUSTEE), 2, 0))
            .unwrap();
        assert_eq!(l.events.len(), 2);
        let expected = if token == seen {
            Audience::of(&[ISSUER, TRUSTEE, BEN])
        } else {
            Audience::of(&[TRUSTEE, BEN])
        };
        for (audience, event) in &l.events {
            assert!(matches!(event, Event::Transferred { .. }));
            assert_eq!(*audience, expected);
        }
        l.check(token);
    }
}

/// A TRUSTEE CANNOT OPEN A ROW ON TERMS ITS PUBLIC OFFER DENIES (review
/// of 16c1b1bbe, B2). It offers a kind as "only the beneficiary
/// withdraws"; it may not then set that address up, before the
/// beneficiary's first deposit or after the row emptied and went, with a
/// withdraw bit of its own, and take what the beneficiary pays in on the
/// faith of the offer. Where an offer exists for the kind, the terms
/// given to the set-up action are the offer's or it is refused.
#[test]
fn an_escrow_is_not_set_up_on_terms_its_trustees_offer_denies() {
    let (mut l, t) = world();
    let addr = Addr::escrow(TRUSTEE, BEN, ONE_WAY_OUT);
    let offered = l.offer(TRUSTEE, t, ONE_WAY_OUT).unwrap();
    assert_eq!(offered & terms::TRUSTEE_WITHDRAWS, 0);
    let set_up = |terms: Option<u8>| Action::SetOrder {
        token: t,
        addr,
        on: true,
        terms,
    };
    // Before the beneficiary's first deposit.
    assert_eq!(
        l.push(TRUSTEE, &set_up(Some(offered | terms::TRUSTEE_WITHDRAWS))),
        Err(Error::BadSettings)
    );
    assert_eq!(
        l.push(TRUSTEE, &set_up(Some(terms::DEFAULT))),
        Err(Error::BadSettings)
    );
    assert_eq!(l.row(t, &addr), None);
    // So the beneficiary's deposit opens it on the offer's terms, and the
    // trustee cannot take it.
    l.push(BEN, &transfer(t, own(BEN), addr, 50, 0)).unwrap();
    assert_eq!(l.row(t, &addr).unwrap().terms, offered);
    assert_eq!(
        l.push(TRUSTEE, &transfer(t, addr, own(TRUSTEE), 50, 0)),
        Err(Error::MayNotWithdraw)
    );
    // After the row emptied and went: the same.
    l.push(BEN, &transfer(t, addr, own(BEN), 50, 0)).unwrap();
    assert_eq!(l.row(t, &addr), None);
    assert_eq!(
        l.push(TRUSTEE, &set_up(Some(offered | terms::TRUSTEE_WITHDRAWS))),
        Err(Error::BadSettings)
    );
    // The offer's own terms, given or not, are taken.
    l.push(TRUSTEE, &set_up(Some(offered))).unwrap();
    assert_eq!(l.row(t, &addr).unwrap().terms, offered);
    l.check(t);
}

/// THE TERMS A DEPOSITOR EXPECTS ARE THE TERMS IT GETS (review of
/// 16c1b1bbe, the remainder of B2). A trustee withdraws its public offer,
/// sets the row up on other terms (it may: there is no offer then), and
/// publishes the offer again: the offer says "only the beneficiary
/// withdraws", the row says the trustee does. A depositor that states the
/// terms it was shown is refused; one that states none gets whatever the
/// row has, as before.
#[test]
fn a_deposit_that_states_its_terms_is_refused_where_the_rows_differ() {
    let (mut l, t) = world();
    let addr = Addr::escrow(TRUSTEE, BEN, ONE_WAY_OUT);
    let offered = l.offer(TRUSTEE, t, ONE_WAY_OUT).unwrap();
    let offer = |terms| Action::SetOffer {
        token: t,
        kind: ONE_WAY_OUT,
        terms,
    };
    let deposit = |sender: Account, to: Addr, terms: u8| {
        (
            sender,
            Action::Transfer {
                token: t,
                from: own(sender),
                to,
                amount: 5,
                memo: "m".into(),
                data: Vec::new(),
                flags: 0,
                terms,
            },
        )
    };
    let other = terms::TRUSTEE_WITHDRAWS | terms::KEEP_ZERO;
    l.push(TRUSTEE, &offer(None)).unwrap();
    l.push(
        TRUSTEE,
        &Action::SetOrder {
            token: t,
            addr,
            on: true,
            terms: Some(other),
        },
    )
    .unwrap();
    l.push(TRUSTEE, &offer(Some(offered))).unwrap();
    assert_eq!(
        (
            l.row(t, &addr).unwrap().terms,
            l.offer(TRUSTEE, t, ONE_WAY_OUT)
        ),
        (other, Some(offered))
    );
    // Stating the terms of the public offer: refused, by the beneficiary
    // and by a stranger.
    for sender in [BEN, STRANGER] {
        let (sender, action) = deposit(sender, addr, offered);
        assert_eq!(l.push(sender, &action), Err(Error::TermsDiffer), "{sender}");
    }
    // Stating none (0, which no row's terms are): as before, it lands
    // on the row's terms, and the trustee can take it. (This is what
    // stating them prevents.)
    l.push(BEN, &transfer(t, own(BEN), addr, 5, 0)).unwrap();
    l.push(TRUSTEE, &transfer(t, addr, own(TRUSTEE), 5, 0))
        .unwrap();
    // Stating the row's own terms: lands.
    let (sender, action) = deposit(BEN, addr, other);
    l.push(sender, &action).unwrap();
    // A row that a deposit opens gets the offer's terms: those are what
    // is compared.
    let fresh = Addr::escrow(TRUSTEE, STRANGER, ONE_WAY_OUT);
    let (sender, action) = deposit(STRANGER, fresh, other);
    assert_eq!(l.push(sender, &action), Err(Error::TermsDiffer));
    let (sender, action) = deposit(STRANGER, fresh, offered);
    l.push(sender, &action).unwrap();
    assert_eq!(l.row(t, &fresh).unwrap().terms, offered);
    // The row's own trustee is held to what it states too (one reading
    // of the byte for everybody); to an own balance and to retired, what
    // is stated is not looked at.
    let (sender, action) = deposit(TRUSTEE, addr, 0x7f);
    assert_eq!(l.push(sender, &action), Err(Error::TermsDiffer));
    let (sender, action) = deposit(TRUSTEE, addr, other);
    l.push(sender, &action).unwrap();
    let (sender, action) = deposit(BEN, own(STRANGER), 0x7f);
    l.push(sender, &action).unwrap();
    let (sender, action) = deposit(BEN, Addr::retired(ISSUER), 0x7f);
    l.push(sender, &action).unwrap();
    // It is the one rule otherwise: the same checks, the same event.
    let (sender, action) = deposit(
        STRANGER,
        Addr::escrow(TRUSTEE, BEN, UNOFFERED),
        terms::DEFAULT,
    );
    assert_eq!(l.push(sender, &action), Err(Error::NotOpen));
    l.check(t);
}

/// Kinds 4 to 15 are reserved: no address of them, no offer.
#[test]
fn the_kinds_the_rule_does_not_use_below_sixteen_are_reserved() {
    let (mut l, t) = world();
    for reserved in 4..kind::FIRST_FREE {
        let addr = Addr::escrow(TRUSTEE, BEN, reserved);
        assert_eq!(
            l.push(TRUSTEE, &transfer(t, own(TRUSTEE), addr, 1, 0)),
            Err(Error::BadAddress),
            "{reserved}"
        );
        assert_eq!(
            l.push(
                TRUSTEE,
                &Action::SetOrder {
                    token: t,
                    addr,
                    on: true,
                    terms: None
                }
            ),
            Err(Error::BadAddress)
        );
        let offer = Action::SetOffer {
            token: t,
            kind: reserved,
            terms: Some(terms::DEFAULT),
        };
        assert_eq!(
            l.push(TRUSTEE, &offer),
            Err(Error::ReservedType),
            "{reserved}"
        );
    }
}

// ---- the flags byte and the standing orders ----

/// A long-lived escrow of 100 with these orders on its row.
fn ordered(trustee_proves: bool, beneficiary_proves: bool) -> (MemLedger, Tid, Addr) {
    let (mut l, t) = world();
    let addr = Addr::escrow(TRUSTEE, BEN, LONG_LIVED);
    l.push(BEN, &transfer(t, own(BEN), addr, 100, 0)).unwrap();
    if trustee_proves {
        l.push(
            TRUSTEE,
            &Action::SetOrder {
                token: t,
                addr,
                on: true,
                terms: None,
            },
        )
        .unwrap();
    }
    if beneficiary_proves {
        l.push(
            BEN,
            &Action::SetOrder {
                token: t,
                addr,
                on: true,
                terms: None,
            },
        )
        .unwrap();
    }
    let expected = if trustee_proves {
        orders::TRUSTEE_PROVES
    } else {
        0
    } | if beneficiary_proves {
        orders::BENEFICIARY_PROVES
    } else {
        0
    };
    assert_eq!(l.row(t, &addr).unwrap().orders, expected);
    l.proofs.clear();
    (l, t, addr)
}

#[test]
fn a_merkle_event_is_emitted_when_any_of_the_three_bits_is_set() {
    // The transfer's own flag, the trustee's standing order on the row it
    // leaves, the beneficiary's: all eight combinations, and for each of
    // the two parties as the one who makes the transfer.
    for this_transfer in [false, true] {
        for trustee_proves in [false, true] {
            for beneficiary_proves in [false, true] {
                for sender in [TRUSTEE, BEN] {
                    let (mut l, t, addr) = ordered(trustee_proves, beneficiary_proves);
                    let flags = if this_transfer { flag::PROVE } else { 0 };
                    l.push(sender, &transfer(t, addr, own(sender), 10, flags))
                        .unwrap();
                    let expected = this_transfer || trustee_proves || beneficiary_proves;
                    assert_eq!(
                        l.proofs.len(),
                        expected as usize,
                        "flag {this_transfer}, trustee {trustee_proves}, beneficiary {beneficiary_proves}, by {sender}"
                    );
                    if expected {
                        assert_eq!(
                            l.proofs[0],
                            (t, addr, own(sender), 10, "m".to_string(), Vec::new())
                        );
                    }
                    // The row it left keeps its orders.
                    let row = l.row(t, &addr).unwrap();
                    assert_eq!(row.orders & orders::TRUSTEE_PROVES != 0, trustee_proves);
                    assert_eq!(
                        row.orders & orders::BENEFICIARY_PROVES != 0,
                        beneficiary_proves
                    );
                }
            }
        }
    }
}

#[test]
fn a_standing_order_covers_transfers_from_the_row_whoever_makes_them_and_not_transfers_into_it() {
    let (mut l, t, addr) = ordered(false, true);
    // Into it: not covered.
    l.push(TRUSTEE, &transfer(t, own(TRUSTEE), addr, 5, 0))
        .unwrap();
    assert!(l.proofs.is_empty());
    // Out of it, by the other party and by the issuer: covered.
    l.push(TRUSTEE, &transfer(t, addr, own(TRUSTEE), 5, 0))
        .unwrap();
    l.push(ISSUER, &transfer(t, addr, own(ISSUER), 5, 0))
        .unwrap();
    assert_eq!(l.proofs.len(), 2);
}

#[test]
fn a_standing_order_is_set_and_cleared_by_the_dedicated_action_each_party_its_own_bit() {
    let (mut l, t) = world();
    let addr = Addr::escrow(TRUSTEE, BEN, ONE_WAY_IN); // anyone deposits
    let order = |on| Action::SetOrder {
        token: t,
        addr,
        on,
        terms: None,
    };
    // Where there is no row, clearing is nothing; and only the trustee
    // opens one (`only_the_trustee_creates_an_escrow_in_its_namespace`).
    l.push(BEN, &order(false)).unwrap();
    assert_eq!(l.push(BEN, &order(true)), Err(Error::NotOpen));
    l.push(BEN, &transfer(t, own(BEN), addr, 50, 0)).unwrap();
    let orders_of = |l: &MemLedger| l.row(t, &addr).unwrap().orders;
    // Each party its own bit, and both are told.
    l.events.clear();
    l.push(BEN, &order(true)).unwrap();
    assert_eq!(orders_of(&l), orders::BENEFICIARY_PROVES);
    assert_eq!(
        l.events,
        vec![(
            Audience::of(&[TRUSTEE, BEN]),
            Event::OrdersSet {
                token: t,
                addr,
                terms: l.row(t, &addr).unwrap().terms,
                orders: orders::BENEFICIARY_PROVES
            }
        )]
    );
    l.push(TRUSTEE, &order(true)).unwrap();
    assert_eq!(orders_of(&l), orders::PROVES);
    // The same again: nothing changes, nobody is told.
    l.events.clear();
    l.push(TRUSTEE, &order(true)).unwrap();
    assert!(l.events.is_empty());
    // A stranger is refused, and so is the issuer: it has no bit, and
    // uses PROVE on its own transfers.
    for other in [STRANGER, ISSUER] {
        for on in [true, false] {
            assert_eq!(l.push(other, &order(on)), Err(Error::Unauthorized));
        }
    }
    assert_eq!(orders_of(&l), orders::PROVES);
    // Clearing clears the sender's bit only.
    l.push(TRUSTEE, &order(false)).unwrap();
    assert_eq!(orders_of(&l), orders::BENEFICIARY_PROVES);
    l.push(BEN, &order(false)).unwrap();
    assert_eq!(orders_of(&l), 0);
    // A TRANSFER CHANGES NO ORDERS, whatever its flags; and the only
    // flags are PROVE and WAIT.
    l.push(BEN, &order(true)).unwrap();
    for flags in [0, flag::PROVE] {
        l.push(TRUSTEE, &transfer(t, own(TRUSTEE), addr, 5, flags))
            .unwrap();
        l.push(TRUSTEE, &transfer(t, addr, own(TRUSTEE), 5, flags))
            .unwrap();
        assert_eq!(orders_of(&l), orders::BENEFICIARY_PROVES);
    }
    for bad in [0x04, 0x08, 0x10, 0x80] {
        assert_eq!(
            l.push(BEN, &transfer(t, own(BEN), addr, 5, bad)),
            Err(Error::BadFlags)
        );
    }
    // An account that is both parties (its own balance) has both bits:
    // every transfer out of its balance is then proven.
    l.push(
        TRUSTEE,
        &Action::SetOrder {
            token: t,
            addr: own(TRUSTEE),
            on: true,
            terms: None,
        },
    )
    .unwrap();
    assert_eq!(l.row(t, &own(TRUSTEE)).unwrap().orders, orders::PROVES);
    l.proofs.clear();
    l.push(TRUSTEE, &transfer(t, own(TRUSTEE), own(BEN), 5, 0))
        .unwrap();
    assert_eq!(l.proofs.len(), 1);
    l.push(
        TRUSTEE,
        &Action::SetOrder {
            token: t,
            addr: own(TRUSTEE),
            on: false,
            terms: None,
        },
    )
    .unwrap();
    assert_eq!(l.row(t, &own(TRUSTEE)).unwrap().orders, 0);
    // Unissued and retired carry no order.
    assert_eq!(
        l.push(
            ISSUER,
            &Action::SetOrder {
                token: t,
                addr: Addr::retired(ISSUER),
                on: true,
                terms: None
            }
        ),
        Err(Error::BadAddress)
    );
    l.check(t);
}

#[test]
fn a_standing_order_keeps_its_row_at_zero_but_not_a_waiting_transfers_escrow() {
    let (mut l, t) = world();
    // An escrow that would go when empty: with an order on it, it stays,
    // and the order with it, until the order is withdrawn.
    let addr = Addr::escrow(TRUSTEE, BEN, UNOFFERED);
    l.push(TRUSTEE, &transfer(t, own(TRUSTEE), addr, 5, 0))
        .unwrap();
    l.push(
        TRUSTEE,
        &Action::SetOrder {
            token: t,
            addr,
            on: true,
            terms: None,
        },
    )
    .unwrap();
    l.push(BEN, &transfer(t, addr, own(BEN), 5, 0)).unwrap();
    assert_eq!(
        l.row(t, &addr),
        Some(Row {
            amount: 0,
            terms: terms::DEFAULT,
            orders: orders::TRUSTEE_PROVES
        })
    );
    l.proofs.clear();
    l.push(TRUSTEE, &transfer(t, own(TRUSTEE), addr, 5, 0))
        .unwrap();
    l.push(BEN, &transfer(t, addr, own(BEN), 5, 0)).unwrap();
    assert_eq!(
        l.proofs.len(),
        1,
        "the order survived the balance touching zero"
    );
    l.push(
        TRUSTEE,
        &Action::SetOrder {
            token: t,
            addr,
            on: false,
            terms: None,
        },
    )
    .unwrap();
    assert_eq!(l.row(t, &addr), None);
    // An own balance likewise.
    l.push(VSERVER, &Action::Accept { token: t }).unwrap();
    l.push(
        VSERVER,
        &Action::SetState {
            token: t,
            state: State::Accept,
        },
    )
    .unwrap();
    l.push(BEN, &transfer(t, own(BEN), own(VSERVER), 5, 0))
        .unwrap();
    l.push(
        VSERVER,
        &Action::SetState {
            token: t,
            state: State::Ask,
        },
    )
    .unwrap();
    l.push(
        VSERVER,
        &Action::SetOrder {
            token: t,
            addr: own(VSERVER),
            on: true,
            terms: None,
        },
    )
    .unwrap();
    l.push(VSERVER, &transfer(t, own(VSERVER), own(BEN), 5, 0))
        .unwrap();
    assert_eq!(
        l.row(t, &own(VSERVER)),
        Some(Row {
            amount: 0,
            terms: terms::OWN,
            orders: orders::PROVES
        })
    );
    // The temporary escrow of a transfer that waits is the exception: it
    // goes when it is taken, order and all.
    let waiting = open(&mut l, t, Kind::Waiting);
    l.push(
        TRUSTEE,
        &Action::SetOrder {
            token: t,
            addr: waiting,
            on: true,
            terms: None,
        },
    )
    .unwrap();
    l.push(BEN, &transfer(t, waiting, own(BEN), 100, 0))
        .unwrap();
    assert_eq!(l.row(t, &waiting), None);
    l.check(t);
}

// ---- a transfer that waits is two transfers ----

#[test]
fn a_transfer_that_waits_is_two_transfers_with_a_memo_each_linked_by_its_escrow() {
    let (mut l, t) = world();
    l.push(
        BEN,
        &Action::SetState {
            token: t,
            state: State::Ask,
        },
    )
    .unwrap();
    let with = |from: Addr, to: Addr, memo: &str| Action::Transfer {
        token: t,
        from,
        to,
        amount: 30,
        memo: memo.into(),
        data: vec![1, 2],
        flags: 0,
        terms: 0,
    };
    let history = |l: &MemLedger| -> Vec<(Addr, Addr, String)> {
        l.events
            .iter()
            .filter_map(|(_, e)| match e {
                Event::Transferred { from, to, memo, .. } => Some((*from, *to, memo.clone())),
                _ => None,
            })
            .collect()
    };
    for (ender, home, memo) in [
        (BEN, own(BEN), "thank you"),
        (BEN, own(TRUSTEE), "not mine"),
        (TRUSTEE, own(TRUSTEE), "sorry"),
    ] {
        l.events.clear();
        l.push(TRUSTEE, &with(own(TRUSTEE), own(BEN), "for the bread"))
            .unwrap();
        let escrow = rested(&l);
        assert!(escrow.is_pending() && escrow.tag != 0);
        assert_eq!((escrow.trustee, escrow.beneficiary), (TRUSTEE, BEN));
        // Accepted, refused, cancelled: a second transfer, with the memo
        // of whoever makes it.
        l.push(ender, &with(escrow, home, memo)).unwrap();
        let two = history(&l);
        assert_eq!(
            two,
            vec![
                (own(TRUSTEE), escrow, "for the bread".to_string()),
                (escrow, home, memo.to_string())
            ],
            "two history events, each with its own memo"
        );
        // THE LINK: the escrow's address is `to` of the first and `from`
        // of the second, and of no other event.
        assert_eq!(two[0].1, two[1].0);
        assert_eq!(l.row(t, &escrow), None);
        // Both events are for both accounts.
        for (audience, event) in &l.events {
            if matches!(event, Event::Transferred { .. }) {
                assert_eq!(*audience, Audience::of(&[TRUSTEE, BEN]));
            }
        }
    }
    // One that lands at once is one transfer with one memo.
    l.push(
        BEN,
        &Action::SetState {
            token: t,
            state: State::Accept,
        },
    )
    .unwrap();
    l.events.clear();
    l.push(TRUSTEE, &with(own(TRUSTEE), own(BEN), "at once"))
        .unwrap();
    assert_eq!(
        history(&l),
        vec![(own(TRUSTEE), own(BEN), "at once".to_string())]
    );
    l.check(t);
}

#[test]
fn the_sender_of_a_transfer_that_waits_has_its_acceptance_proven_by_ordering_it_on_the_escrow() {
    let (mut l, t) = world();
    l.push(
        BEN,
        &Action::SetState {
            token: t,
            state: State::Ask,
        },
    )
    .unwrap();
    // Two actions of one transaction: the transfer, then the standing
    // order on the temporary escrow it made, whose trustee the sender is.
    let service = l.service;
    actions::execute(
        &mut l,
        service,
        TRUSTEE,
        &transfer(t, own(TRUSTEE), own(BEN), 30, 0),
    )
    .unwrap();
    let escrow = rested(&l);
    let (order, gets, writes, calls) = {
        let mut counting = Counting {
            l: &mut l,
            reads: RefCell::new(BTreeMap::new()),
            writes: Vec::new(),
            before_asking: Vec::new(),
        };
        let done = actions::execute(
            &mut counting,
            service,
            TRUSTEE,
            &Action::SetOrder {
                token: t,
                addr: escrow,
                on: true,
                terms: None,
            },
        );
        let reads = counting.reads.into_inner();
        (
            done,
            reads.keys().filter(|k| k.is_row()).count(),
            counting.writes.len(),
            reads.keys().filter(|k| !k.is_row()).count(),
        )
    };
    order.unwrap();
    // (The token's record, as every action reads it, and the row.)
    assert_eq!((gets, writes, calls), (2, 1, 0), "what the order costs");
    // The sender's bit, on that row and on no other; the send itself was
    // not proven (it did not ask).
    assert_eq!(l.row(t, &escrow).unwrap().orders, orders::TRUSTEE_PROVES);
    assert_eq!(l.row(t, &own(TRUSTEE)).unwrap().orders, 0);
    assert!(l.proofs.is_empty());
    // The acceptance is proven without BEN asking.
    l.push(BEN, &transfer(t, escrow, own(BEN), 30, 0)).unwrap();
    assert_eq!(
        l.proofs,
        vec![(t, escrow, own(BEN), 30, "m".to_string(), Vec::new())]
    );
    assert_eq!(l.row(t, &own(BEN)).unwrap().orders, 0);
    // The receiver cannot set the sender's bit, only its own.
    l.push(TRUSTEE, &transfer(t, own(TRUSTEE), own(BEN), 30, 0))
        .unwrap();
    let escrow = rested(&l);
    l.push(
        BEN,
        &Action::SetOrder {
            token: t,
            addr: escrow,
            on: true,
            terms: None,
        },
    )
    .unwrap();
    assert_eq!(
        l.row(t, &escrow).unwrap().orders,
        orders::BENEFICIARY_PROVES
    );
    l.check(t);
}

/// A TRUSTEE OPENS A ROW EMPTY AND LEAVES NO ORDER ON IT: `SetOrder` with
/// `on` false and terms that keep the row at zero. The row is there, at
/// zero, with those terms and no order; it takes a deposit; and nobody
/// has a proof order to clear.
#[test]
fn a_trustee_opens_a_row_empty_with_no_order_to_clear() {
    let (mut l, t) = world();
    // (A kind the trustee has no offer for: the terms are its to state.)
    let addr = Addr::tagged(TRUSTEE, BEN, 200, 9);
    let kept = terms::DEFAULT | terms::KEEP_ZERO;
    let open = |terms| Action::SetOrder {
        token: t,
        addr,
        on: false,
        terms,
    };
    // With no terms stated: nothing, as ever.
    l.push(TRUSTEE, &open(None)).unwrap();
    assert_eq!(l.row(t, &addr), None);
    // The beneficiary opens nothing.
    l.push(BEN, &open(Some(kept))).unwrap();
    assert_eq!(l.row(t, &addr), None);
    // Terms that would not keep an empty row: refused.
    assert_eq!(
        l.push(TRUSTEE, &open(Some(terms::DEFAULT))),
        Err(Error::EmptyNeedsKeepZero)
    );
    assert_eq!(l.row(t, &addr), None);
    l.take_events();
    // The trustee, with terms that keep it: the row, empty, no order.
    l.push(TRUSTEE, &open(Some(kept))).unwrap();
    assert_eq!(
        l.row(t, &addr),
        Some(Row {
            amount: 0,
            terms: kept,
            orders: 0
        })
    );
    assert_eq!(
        l.take_events(),
        vec![(
            Audience::of(&[TRUSTEE, BEN]),
            Event::OrdersSet {
                token: t,
                addr,
                terms: kept,
                orders: 0
            }
        )]
    );
    // Again: nothing new.
    l.push(TRUSTEE, &open(Some(kept))).unwrap();
    assert!(l.take_events().is_empty());
    // It is funded and emptied, and stays; no transfer out of it is proven.
    l.push(TRUSTEE, &transfer(t, own(TRUSTEE), addr, 10, 0))
        .unwrap();
    l.push(TRUSTEE, &transfer(t, addr, own(TRUSTEE), 10, 0))
        .unwrap();
    assert_eq!(l.row(t, &addr).map(|r| (r.amount, r.orders)), Some((0, 0)));
    assert!(l.proofs.is_empty());
    l.check(t);
}

/// TWO TRANSFERS ALIKE IN EVERYTHING, in one transaction, WAIT AS TWO
/// ROWS: each is kept at the address whose tag is its own number, to be
/// taken or sent back by itself.
#[test]
fn two_transfers_alike_in_everything_wait_as_two_rows() {
    let (mut l, t) = world();
    l.push(
        BEN,
        &Action::SetState {
            token: t,
            state: State::Ask,
        },
    )
    .unwrap();
    let send = |l: &mut MemLedger, amount| {
        let service = l.service;
        let seq = actions::execute(
            l,
            service,
            TRUSTEE,
            &transfer(t, own(TRUSTEE), own(BEN), amount, 0),
        )
        .unwrap()
        .transfer()
        .expect("a transfer answers its number");
        Addr::tagged(TRUSTEE, BEN, kind::WAITING, seq)
    };
    // (`execute` without `push`: the same transaction.)
    let a = send(&mut l, 30);
    let b = send(&mut l, 30);
    let c = send(&mut l, 40);
    assert!(a != b && a != c && b != c);
    assert!(a.tag < b.tag && b.tag < c.tag, "the numbers only grow");
    assert_eq!((l.at(t, &a), l.at(t, &b), l.at(t, &c)), (30, 30, 40));
    // Each is taken by itself.
    l.push(BEN, &transfer(t, a, own(BEN), 30, 0)).unwrap();
    assert_eq!((l.at(t, &a), l.at(t, &b)), (0, 30));
    l.check(t);
}

// ---- the token's totals ----

#[test]
fn the_totals_add_up_over_every_way_funds_move() {
    for seed in 1..=60u64 {
        let mut r = Rng(seed * 0x9E37_79B9_7F4A_7C15);
        let (mut l, t) = world();
        l.push(
            EXCHANGE,
            &Action::SetOffer {
                token: t,
                kind: TRADING,
                terms: Some(EXCHANGE_TERMS),
            },
        )
        .unwrap();
        l.push(VSERVER, &Action::Accept { token: t }).unwrap();
        l.push(
            VSERVER,
            &Action::SetOffer {
                token: t,
                kind: FUEL,
                terms: Some(FUEL_TERMS),
            },
        )
        .unwrap();
        let mut retired = 0;
        for _ in 0..400 {
            let (sender, action) = match (r.below(4) != 0)
                .then(|| likely_action(&mut r, &CAST, &l))
                .flatten()
            {
                Some(chosen) => chosen,
                None => random_action(&mut r, &CAST, &[t]),
            };
            let before = l.state.rows.clone();
            let done = l.push(sender, &action);
            // ONLY THE TRUSTEE CREATES A ROW IN ITS NAMESPACE, own
            // balances included: a row that was not there is its
            // creator's (the sender is its trustee), or was opened
            // under its trustee's standing offer for the kind, or is the
            // own balance of the account whose funds came back to it
            // from what it held as trustee. AND AN OWN BALANCE IS MADE BY
            // ITS ACCOUNT ALONE: by accepting the token (or creating it).
            if done.is_ok() {
                for ((token, addr), _) in l
                    .state
                    .rows
                    .iter()
                    .filter(|(key, _)| !before.contains_key(key))
                {
                    if addr.is_own() {
                        assert!(
                            addr.trustee == sender
                                && matches!(&action, Action::Accept { .. } | Action::Create { .. }),
                            "{sender} made the balance {addr:?} by {action:?}"
                        );
                    }
                    assert!(
                        addr.trustee == sender
                            || l.offer(addr.trustee, *token, addr.kind).is_some(),
                        "{sender} made a row at {addr:?} by {action:?}"
                    );
                    // A TRUSTEE HOLDS ONLY A TOKEN IT HAS ACCEPTED.
                    assert!(
                        l.row(*token, &own(addr.trustee)).is_some(),
                        "{addr:?}: its trustee has not accepted the token"
                    );
                }
            }
            // The sum of every address = issued - retired; unissued =
            // authorized - issued; retired only grows. (`check` holds
            // the first; the others here.)
            l.check(t);
            // (Cancelled and swept to its record: the sequence is over.)
            let Some(token) = l.token(t) else { break };
            assert_eq!(token.issuer, ISSUER);
            let totals = l.totals(t);
            assert_eq!(
                l.at(t, &Addr::unissued(token.issuer)),
                token.max_issued - totals.issued
            );
            assert_eq!(l.at(t, &Addr::retired(token.issuer)), totals.retired);
            assert!(totals.retired >= retired, "retired paid out");
            retired = totals.retired;
        }
    }
}

#[test]
fn retired_never_pays_out() {
    let (mut l, t) = world();
    let retired = open(&mut l, t, Kind::Retired);
    assert_eq!(l.at(t, &retired), 100);
    for sender in USERS {
        for to in [
            own(sender),
            own(ISSUER),
            Addr::unissued(ISSUER),
            Addr::escrow(TRUSTEE, BEN, LONG_LIVED),
        ] {
            for amount in [1, 100] {
                assert!(
                    l.push(sender, &transfer(t, retired, to, amount, 0))
                        .is_err(),
                    "{sender} to {to:?}"
                );
            }
        }
    }
    // Nothing is un-issued either, and neither address is frozen or
    // carries an order.
    assert_eq!(
        l.push(
            ISSUER,
            &transfer(t, own(ISSUER), Addr::unissued(ISSUER), 1, 0)
        ),
        Err(Error::ReservedType)
    );
    assert_eq!(
        l.push(
            ISSUER,
            &Action::Freeze {
                token: t,
                addr: retired,
                frozen: true
            }
        ),
        Err(Error::BadAddress)
    );
    assert_eq!(
        l.push(
            ISSUER,
            &Action::SetOrder {
                token: t,
                addr: retired,
                on: true,
                terms: None
            }
        ),
        Err(Error::BadAddress)
    );
    assert_eq!(l.at(t, &retired), 100);
    assert_eq!(l.totals(t).retired, 100);
    // No more is minted than is authorized, whatever was retired.
    let token = l.token(t).unwrap();
    let left = token.max_issued - l.totals(t).issued;
    assert_eq!(
        l.push(
            ISSUER,
            &Action::Mint {
                token: t,
                amount: left + 1,
                memo: String::new()
            }
        ),
        Err(Error::SupplyExceeded)
    );
    l.push(
        ISSUER,
        &Action::Mint {
            token: t,
            amount: left,
            memo: String::new(),
        },
    )
    .unwrap();
    assert_eq!(l.at(t, &Addr::unissued(ISSUER)), 0);
    l.check(t);
}

#[test]
fn mint_and_burn_are_transfers_and_emit_a_transfers_events() {
    let (mut l, t) = world();
    l.events.clear();
    let minted_as = l.next_seq();
    l.push(
        ISSUER,
        &Action::Mint {
            token: t,
            amount: 7,
            memo: "new".into(),
        },
    )
    .unwrap();
    let minted = Event::Transferred {
        token: t,
        seq: minted_as,
        from: Addr::unissued(ISSUER),
        from_terms: 0,
        to: own(ISSUER),
        to_terms: 0,
        amount: 7,
        flags: 0,
        memo: "new".into(),
        data: Vec::new(),
        by: ISSUER,
    };
    assert_eq!(
        l.take_events(),
        vec![
            (Audience::of(&[ISSUER]), minted),
            (
                Audience::Public,
                Event::Supply {
                    token: t,
                    issued: 4_007,
                    retired: 0
                }
            ),
        ]
    );
    // The same as the transfer it is an alias of.
    let mut by_alias = l.clone();
    by_alias
        .push(
            BEN,
            &Action::Burn {
                token: t,
                amount: 3,
                memo: "old".into(),
            },
        )
        .unwrap();
    let burn = Action::Transfer {
        token: t,
        from: own(BEN),
        to: Addr::retired(ISSUER),
        amount: 3,
        memo: "old".into(),
        data: Vec::new(),
        flags: 0,
        terms: 0,
    };
    l.push(BEN, &burn).unwrap();
    assert_eq!((&l.state, &l.events), (&by_alias.state, &by_alias.events));
    assert_eq!(
        l.events.last().unwrap().1,
        Event::Supply {
            token: t,
            issued: 4_007,
            retired: 3
        }
    );
    // Only the issuer mints, and only into what it names as its own.
    assert_eq!(
        l.push(
            BEN,
            &Action::Mint {
                token: t,
                amount: 1,
                memo: String::new()
            }
        ),
        Err(Error::NotOwner)
    );
    assert_eq!(
        l.push(BEN, &transfer(t, Addr::unissued(ISSUER), own(BEN), 1, 0)),
        Err(Error::NotOwner)
    );
    assert_eq!(
        l.push(
            ISSUER,
            &Action::Mint {
                token: 99,
                amount: 1,
                memo: String::new()
            }
        ),
        Err(Error::TokenNotFound)
    );
    assert_eq!(
        l.push(
            BEN,
            &Action::Burn {
                token: 99,
                amount: 1,
                memo: String::new()
            }
        ),
        Err(Error::TokenNotFound)
    );
    // The issuer may issue straight to somebody, who is asked like anyone.
    l.push(ISSUER, &transfer(t, Addr::unissued(ISSUER), own(BEN), 2, 0))
        .unwrap();
    assert_eq!(rested(&l), own(BEN));
    l.check(t);
}

#[test]
fn a_token_that_does_not_exist_is_said_to_be_not_found() {
    let mut l = ledger();
    // Every transfer reads the token's record first: whoever sends it,
    // from whatever address.
    assert_eq!(
        l.push(BEN, &transfer(99, own(BEN), own(TRUSTEE), 1, 0)),
        Err(Error::TokenNotFound)
    );
    let escrow = Addr::escrow(TRUSTEE, BEN, LONG_LIVED);
    assert_eq!(
        l.push(BEN, &transfer(99, escrow, own(BEN), 1, 0)),
        Err(Error::TokenNotFound)
    );
    assert_eq!(
        l.push(STRANGER, &transfer(99, own(BEN), own(STRANGER), 1, 0)),
        Err(Error::TokenNotFound)
    );
    assert_eq!(
        l.push(BEN, &Action::Accept { token: 99 }),
        Err(Error::TokenNotFound)
    );
    assert_eq!(
        l.push(
            BEN,
            &Action::SetOffer {
                token: 99,
                kind: 20,
                terms: Some(terms::DEFAULT)
            }
        ),
        Err(Error::TokenNotFound)
    );
    // (Every action of a token reads its record, first.)
    assert_eq!(
        l.push(
            BEN,
            &Action::SetState {
                token: 99,
                state: State::Accept
            }
        ),
        Err(Error::TokenNotFound)
    );
    assert_eq!(
        l.push(
            BEN,
            &Action::SetOrder {
                token: 99,
                addr: own(BEN),
                on: false,
                terms: None
            }
        ),
        Err(Error::TokenNotFound)
    );
    assert_eq!(l.state, crate::model::State::default());
}

// ---- memo and data ----

#[test]
fn memo_and_data_are_in_the_transfers_log_entry_and_in_no_other_row() {
    let (mut l, t) = world();
    l.push(
        BEN,
        &Action::SetState {
            token: t,
            state: State::Ask,
        },
    )
    .unwrap();
    const MARK: &str = "MARKER-MEMO-7f3a";
    const DATA: [u8; 8] = [0x4d, 0x41, 0x52, 0x4b, 0x44, 0x41, 0x54, 0x41]; // "MARKDATA"
    let marked = |from: Addr, to: Addr, amount| Action::Transfer {
        token: t,
        from,
        to,
        amount,
        memo: MARK.into(),
        data: DATA.to_vec(),
        flags: flag::PROVE,
        terms: 0,
    };
    // One that waits, one into an escrow that opens, one that lands, a
    // burn: every way a row is made or changed.
    l.push(TRUSTEE, &marked(own(TRUSTEE), own(BEN), 5)).unwrap();
    let waiting = rested(&l);
    l.push(
        TRUSTEE,
        &marked(own(TRUSTEE), Addr::tagged(TRUSTEE, BEN, LONG_LIVED, 77), 5),
    )
    .unwrap();
    l.push(TRUSTEE, &marked(own(TRUSTEE), own(STRANGER), 5))
        .unwrap();
    l.push(TRUSTEE, &marked(own(TRUSTEE), Addr::retired(ISSUER), 5))
        .unwrap();
    assert!(l.row(t, &waiting).is_some());
    // Everything the ledger stores but the log, as text: the memo is
    // nowhere in it (and a row has no field that could hold it or the
    // data).
    let stored = format!("{:?}", l.state.without_log());
    assert!(!stored.contains(MARK), "the memo is stored");
    assert!(
        !stored.contains("77, 65, 82, 75, 68, 65, 84, 65"),
        "the data is stored"
    );
    // THEY ARE IN THE LOG, once for each transfer, under its number.
    let logged = l
        .state
        .log
        .values()
        .filter(|e| matches!(e, crate::log::Entry::Transfer { memo, data, .. } if memo == MARK && data == &DATA))
        .count();
    assert_eq!(logged, 4);
    // They are in the events: the UI event and, where asked, the proof.
    let carried = l.events.iter().filter(|(_, e)| matches!(e, Event::Transferred { memo, data, .. } if memo == MARK && data == &DATA)).count();
    assert_eq!(carried, 4);
    assert!(l.proofs.iter().all(|p| p.4 == MARK && p.5 == DATA) && l.proofs.len() == 4);
}

// ---- what an action reads and writes ----

/// What a read is of: a row of one of the service's tables by its key, or
/// a question to another service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Config,
    Token(Tid),
    Totals(Tid),
    Icon(Tid),
    Words(Tid),
    Mark(Account),
    KindName(Account, u8),
    Halves(Tid),
    Name(Tid),
    Named(Account, TokenName),
    Row(Tid, Addr),
    Offer(Account, Tid, u8),
    Holder(Tid, Account),
    // Other services.
    AccountExists(Account),
    /// The question to the content store.
    FileSize(Handle),
    /// The call to a token's issuer.
    Asks(Account, Tid),
    /// The head row of a pair's chain.
    Head(Account, Account),
}

impl Key {
    /// A row of the service's own tables.
    fn is_row(&self) -> bool {
        !matches!(
            self,
            Key::AccountExists(_) | Key::FileSize(_) | Key::Asks(..)
        )
    }
}

/// A ledger that counts what is read from it and what is written to it.
struct Counting<'a> {
    l: &'a mut MemLedger,
    reads: RefCell<BTreeMap<Key, usize>>,
    writes: Vec<Key>,
    /// What had been read when the token's issuer was asked: an action
    /// that the issuer lets continue starts again from its first read,
    /// so what it read before the call it reads again, by design.
    before_asking: Vec<BTreeMap<Key, usize>>,
}

impl Counting<'_> {
    fn read(&self, key: Key) {
        *self.reads.borrow_mut().entry(key).or_default() += 1;
    }
}

impl Ledger for Counting<'_> {
    fn config(&self) -> Config {
        self.read(Key::Config);
        self.l.config()
    }
    fn set_config(&mut self, config: &Config) {
        self.writes.push(Key::Config);
        self.l.set_config(config)
    }
    fn token(&self, id: Tid) -> Option<Token> {
        self.read(Key::Token(id));
        self.l.token(id)
    }
    fn set_token(&mut self, token: &Token) {
        self.writes.push(Key::Token(token.id));
        self.l.set_token(token)
    }
    fn remove_token(&mut self, token: Tid) {
        self.writes.push(Key::Token(token));
        self.l.remove_token(token)
    }
    fn totals(&self, token: Tid) -> Totals {
        self.read(Key::Totals(token));
        self.l.totals(token)
    }
    fn set_totals(&mut self, token: Tid, totals: Option<&Totals>) {
        self.writes.push(Key::Totals(token));
        self.l.set_totals(token, totals)
    }
    fn icon(&self, token: Tid) -> Option<Handle> {
        self.read(Key::Icon(token));
        self.l.icon(token)
    }
    fn set_icon(&mut self, token: Tid, handle: Option<Handle>) {
        self.writes.push(Key::Icon(token));
        self.l.set_icon(token, handle)
    }
    fn words(&self, token: Tid) -> Option<Words> {
        self.read(Key::Words(token));
        self.l.words(token)
    }
    fn set_words(&mut self, token: Tid, words: Option<&Words>) {
        self.writes.push(Key::Words(token));
        self.l.set_words(token, words)
    }
    fn mark(&self, issuer: Account) -> Option<Handle> {
        self.read(Key::Mark(issuer));
        self.l.mark(issuer)
    }
    fn set_mark(&mut self, issuer: Account, handle: Option<Handle>) {
        self.writes.push(Key::Mark(issuer));
        self.l.set_mark(issuer, handle)
    }
    fn kind_name(&self, trustee: Account, kind: u8) -> Option<String> {
        self.read(Key::KindName(trustee, kind));
        self.l.kind_name(trustee, kind)
    }
    fn set_kind_name(&mut self, trustee: Account, kind: u8, name: Option<&str>) {
        self.writes.push(Key::KindName(trustee, kind));
        self.l.set_kind_name(trustee, kind, name)
    }
    fn halves(&self, token: Tid) -> Option<(Tid, Tid)> {
        self.read(Key::Halves(token));
        self.l.halves(token)
    }
    fn set_halves(&mut self, token: Tid, halves: Option<(Tid, Tid)>) {
        self.writes.push(Key::Halves(token));
        self.l.set_halves(token, halves)
    }
    fn file_size(&self, handle: &Handle) -> Option<u64> {
        self.read(Key::FileSize(*handle));
        self.l.file_size(handle)
    }
    fn name(&self, token: Tid) -> Option<TokenName> {
        self.read(Key::Name(token));
        self.l.name(token)
    }
    fn named(&self, issuer: Account, name: &TokenName) -> Option<Tid> {
        self.read(Key::Named(issuer, *name));
        self.l.named(issuer, name)
    }
    fn set_name(&mut self, token: Tid, issuer: Account, name: &TokenName) {
        self.writes.push(Key::Name(token));
        self.l.set_name(token, issuer, name)
    }
    fn row(&self, token: Tid, addr: &Addr) -> Option<Row> {
        self.read(Key::Row(token, *addr));
        self.l.row(token, addr)
    }
    fn set_row(&mut self, token: Tid, addr: &Addr, row: Option<&Row>, existed: bool) {
        self.writes.push(Key::Row(token, *addr));
        self.l.set_row(token, addr, row, existed)
    }
    fn offer(&self, trustee: Account, token: Tid, kind: u8) -> Option<u8> {
        self.read(Key::Offer(trustee, token, kind));
        self.l.offer(trustee, token, kind)
    }
    fn set_offer(&mut self, trustee: Account, token: Tid, kind: u8, terms: Option<u8>) {
        self.writes.push(Key::Offer(trustee, token, kind));
        self.l.set_offer(trustee, token, kind, terms)
    }
    fn holder(&self, token: Tid, account: Account) -> Option<Holder> {
        self.read(Key::Holder(token, account));
        self.l.holder(token, account)
    }
    fn set_holder(&mut self, token: Tid, account: Account, holder: Option<Holder>) {
        self.writes.push(Key::Holder(token, account));
        self.l.set_holder(token, account, holder)
    }
    // (The display indexes are outside objective state: not counted.)
    fn list_issued(&mut self, issuer: Account, token: Tid) {
        self.l.list_issued(issuer, token)
    }
    fn list_holder(&mut self, token: Tid, account: Account) {
        self.l.list_holder(token, account)
    }
    fn account_exists(&self, account: Account) -> bool {
        self.read(Key::AccountExists(account));
        self.l.account_exists(account)
    }
    fn unlist_issued(&mut self, issuer: Account, token: Tid) {
        self.l.unlist_issued(issuer, token)
    }
    fn unlist_holder(&mut self, token: Tid, account: Account) {
        self.l.unlist_holder(token, account)
    }
    // (A number of the sequence is no read and no write of a row; the
    // log and the day rows are no rows an action reads back. Counted in
    // `log_tests`.)
    fn sequence(&mut self) -> crate::log::Seq {
        self.l.sequence()
    }
    fn log(&mut self, seq: crate::log::Seq, entry: &crate::log::Entry, for_issuer: bool) {
        self.l.log(seq, entry, for_issuer)
    }
    fn clean_log(&mut self, now: u32, n: u32) -> u32 {
        self.l.clean_log(now, n)
    }
    // (A pair's head IS a row an action reads back: counted.)
    fn pair_head(&self, a: Account, b: Account) -> Option<crate::log::Seq> {
        self.read(Key::Head(a, b));
        self.l.pair_head(a, b)
    }
    fn set_pair_head(&mut self, a: Account, b: Account, head: Option<crate::log::Seq>) {
        self.writes.push(Key::Head(a, b));
        self.l.set_pair_head(a, b, head)
    }
    fn close_day(&mut self, token: Tid, day: u16, totals: &crate::stats::DayTotals, now: u32) {
        self.l.close_day(token, day, totals, now)
    }
    fn remove_days(&mut self, token: Tid) {
        self.l.remove_days(token)
    }
    fn ask(&mut self, issuer: Account, token: Tid, question: &Ask) -> Result<Reply> {
        // THE INVARIANT, counted: nothing was written before the call.
        assert!(
            self.writes.is_empty(),
            "written before the issuer was asked: {:?}",
            self.writes
        );
        let mut before = std::mem::take(&mut *self.reads.borrow_mut());
        before.insert(Key::Asks(issuer, token), 1);
        self.before_asking.push(before);
        self.l.ask(issuer, token, question)
    }
    fn data_ok(&self, data: &[u8]) -> bool {
        self.l.data_ok(data)
    }
    fn emit(&mut self, audience: Audience, event: Event) {
        self.l.emit(audience, event)
    }
    fn prove(
        &mut self,
        token: Tid,
        from: &Addr,
        to: &Addr,
        amount: Amount,
        memo: &str,
        data: &[u8],
    ) {
        self.l.prove(token, from, to, amount, memo, data)
    }
}

/// What one action did to the service's own rows: (gets, writes, calls
/// to other services), and its outcome. Fails if a key was read twice,
/// or written twice. A refused action leaves the ledger as it was.
fn counted(
    l: &mut MemLedger,
    sender: Account,
    action: &Action,
) -> (Result<crate::actions::Done>, usize, usize, usize) {
    let before = l.state.clone();
    let (emitted, proven, count) = (l.events.len(), l.proofs.len(), l.count);
    let service = l.service;
    l.depth = 0;
    l.entered_at = l.writes;
    let mut counting = Counting {
        l,
        reads: RefCell::new(BTreeMap::new()),
        writes: Vec::new(),
        before_asking: Vec::new(),
    };
    let result = actions::execute(&mut counting, service, sender, action);
    let mut reads = counting.reads.into_inner();
    let writes = counting.writes;
    let before_asking = counting.before_asking;
    if result.is_err() {
        l.state = before;
        l.events.truncate(emitted);
        l.proofs.truncate(proven);
        l.count = count;
    }
    // (A sweep reads what its caller names, and a caller may name a row
    // twice: the second time it is not there.)
    let named = matches!(action, Action::Sweep { .. });
    let mut written = writes.clone();
    written.sort();
    written.dedup();
    assert!(
        written.len() == writes.len() || named,
        "a row was written twice by {action:?}: {writes:?}"
    );
    // What was read before the issuer was asked counts too; each key
    // once in each of the two runs.
    let mut gets = 0;
    let mut calls = 0;
    for run in before_asking.iter().chain([&reads]) {
        for (key, times) in run {
            assert!(
                *times == 1 || named,
                "{key:?} was read {times} times by {action:?}"
            );
        }
        gets += run.keys().filter(|k| k.is_row()).count();
        calls += run.keys().filter(|k| !k.is_row()).count();
    }
    reads.clear();
    (result, gets, writes.len(), calls)
}

/// A LINKED ROW COSTS ONE GET AND ONE PUT OF A HEAD ROW FOR EACH PAIR, AND
/// AN UNLINKED ROW NOTHING: the same transfers through two kinds of row
/// one trustee offers on the same terms, one with `terms::LINKS`.
#[test]
fn a_linked_row_costs_one_get_and_one_put_for_each_pair_and_an_unlinked_row_none() {
    let (mut l, t) = world();
    const LINKED: u8 = 60;
    const PLAIN: u8 = 61;
    let open = terms::DEFAULT | terms::ANYONE_DEPOSITS | terms::KEEP_ZERO;
    for (kind, terms) in [(LINKED, open | terms::LINKS), (PLAIN, open)] {
        l.push(
            EXCHANGE,
            &Action::SetOffer {
                token: t,
                kind,
                terms: Some(terms),
            },
        )
        .unwrap();
    }
    let both = |l: &mut MemLedger, sender, from: fn(u8) -> Addr, to: fn(u8) -> Addr| {
        let cost = |l: &mut MemLedger, kind: u8| {
            let (result, gets, writes, calls) =
                counted(l, sender, &transfer(t, from(kind), to(kind), 3, 0));
            result.unwrap();
            let heads = l.state.heads.len();
            (gets, writes, calls, heads)
        };
        let plain = cost(l, PLAIN);
        let linked = cost(l, LINKED);
        (plain, linked)
    };
    // A deposit that opens the row (a new pair), and one into the row as
    // it is (the pair's head is there): one get and one put more each
    // time, and nothing for the row that is not linked.
    for (round, heads) in [("opens", 1), ("existing", 1)] {
        let (plain, linked) = both(
            &mut l,
            BEN,
            |_| own(BEN),
            |kind| Addr::escrow(EXCHANGE, BEN, kind),
        );
        assert_eq!(
            plain.3,
            heads - 1 + (round == "existing") as usize,
            "{round}"
        );
        assert_eq!(
            (linked.0, linked.1, linked.2, linked.3),
            (plain.0 + 1, plain.1 + 1, plain.2, heads),
            "{round}"
        );
    }
    // Between two people's rows of that trustee: two pairs, two gets and
    // two puts more.
    let (plain, linked) = both(
        &mut l,
        EXCHANGE,
        |kind| Addr::escrow(EXCHANGE, BEN, kind),
        |kind| Addr::escrow(EXCHANGE, STRANGER, kind),
    );
    assert_eq!(
        (linked.0, linked.1, linked.2),
        (plain.0 + 2, plain.1 + 2, plain.2)
    );
    assert_eq!(linked.3, 2);
    l.check(t);
}

/// The keys one accepted action wrote.
fn written_by(l: &mut MemLedger, sender: Account, action: &Action) -> Vec<Key> {
    let service = l.service;
    l.depth = 0;
    l.entered_at = l.writes;
    let mut counting = Counting {
        l,
        reads: RefCell::new(BTreeMap::new()),
        writes: Vec::new(),
        before_asking: Vec::new(),
    };
    actions::execute(&mut counting, service, sender, action).unwrap();
    counting.writes
}

/// THE COUNTS OF `ONE-TRANSFER-DESIGN.md` SECTION (f), held: for each
/// case the gets and writes of the service's own rows, and the calls to
/// other services.
#[test]
fn each_case_reads_and_writes_what_the_design_says() {
    let (mut l, t) = world();
    let case = |l: &mut MemLedger,
                name: &str,
                sender: Account,
                action: Action,
                expected: (usize, usize, usize)| {
        let (result, gets, writes, calls) = counted(l, sender, &action);
        result.unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(
            (gets, writes, calls),
            expected,
            "{name}: (gets, writes, calls to other services)"
        );
        l.check(t);
    };
    // A transfer that lands, balance to balance: the token's record
    // (every transfer reads it, once) and the two rows. THE RECORD IS
    // WRITTEN TOO, by every movement that counts toward the token's
    // totals (`crate::stats`, gofractally/psibase#2470): one write more,
    // and the day of the block is asked for (counted here among the
    // calls; on chain it is one read of the chain's status row).
    case(
        &mut l,
        "lands",
        TRUSTEE,
        transfer(t, own(TRUSTEE), own(BEN), 5, 0),
        (3, 3, 0),
    );
    // One that waits: the sender's row, the receiver's (to learn that it
    // asks), the temporary escrow's; the receiver's is not written.
    l.push(
        BEN,
        &Action::SetState {
            token: t,
            state: State::Ask,
        },
    )
    .unwrap();
    case(
        &mut l,
        "waits: the send",
        TRUSTEE,
        transfer(t, own(TRUSTEE), own(BEN), 5, 0),
        (4, 3, 0),
    );
    let waiting = rested(&l);
    case(
        &mut l,
        "waits: accepted",
        BEN,
        transfer(t, waiting, own(BEN), 5, 0),
        (3, 2, 0),
    );
    l.push(TRUSTEE, &transfer(t, own(TRUSTEE), own(BEN), 5, 0))
        .unwrap();
    let waiting = rested(&l);
    case(
        &mut l,
        "waits: refused",
        BEN,
        transfer(t, waiting, own(TRUSTEE), 5, 0),
        (3, 3, 0),
    );
    l.push(TRUSTEE, &transfer(t, own(TRUSTEE), own(BEN), 5, 0))
        .unwrap();
    let waiting = rested(&l);
    case(
        &mut l,
        "waits: cancelled",
        TRUSTEE,
        transfer(t, waiting, own(TRUSTEE), 5, 0),
        (3, 3, 0),
    );
    // Mint and burn: the token's record, its totals and one balance;
    // the totals and the balance are written. A mint into the issuer's
    // own balance is in no total: THE RECORD IS NOT WRITTEN by it (but
    // on the first of a day, or where the issuer's balance was empty);
    // the day is asked for, since what was issued is in the day's
    // event. A holder's burn is a transfer to the issuer's retired
    // address: counted, the record written.
    case(
        &mut l,
        "mint",
        ISSUER,
        Action::Mint {
            token: t,
            amount: 5,
            memo: String::new(),
        },
        (3, 2, 0),
    );
    case(
        &mut l,
        "burn",
        BEN,
        Action::Burn {
            token: t,
            amount: 5,
            memo: String::new(),
        },
        (3, 3, 0),
    );
    assert!(written_by(
        &mut l,
        ISSUER,
        &Action::Mint {
            token: t,
            amount: 1,
            memo: String::new()
        }
    )
    .iter()
    .all(|k| !matches!(k, Key::Token(_))));
    // Billing's fuel: bought (the escrow opens on the offer: one get
    // more, once), bought again, settled by its trustee, refunded.
    let fuel = Addr::escrow(TRUSTEE, BEN, ONE_WAY_IN);
    case(
        &mut l,
        "fuel: the first purchase",
        BEN,
        transfer(t, own(BEN), fuel, 50, 0),
        (4, 3, 0),
    );
    case(
        &mut l,
        "fuel: a purchase",
        BEN,
        transfer(t, own(BEN), fuel, 50, 0),
        (3, 3, 0),
    );
    case(
        &mut l,
        "fuel: settlement",
        TRUSTEE,
        transfer(t, fuel, own(TRUSTEE), 7, 0),
        (3, 3, 0),
    );
    case(
        &mut l,
        "fuel: a refund",
        TRUSTEE,
        transfer(t, own(TRUSTEE), fuel, 2, 0),
        (3, 3, 0),
    );
    // A deposit into an exchange balance that exists, and a fill between
    // two of them.
    let mine = Addr::escrow(TRUSTEE, BEN, LONG_LIVED);
    let theirs = Addr::escrow(TRUSTEE, STRANGER, LONG_LIVED);
    l.push(BEN, &transfer(t, own(BEN), mine, 10, 0)).unwrap();
    l.push(STRANGER, &transfer(t, own(STRANGER), theirs, 10, 0))
        .unwrap();
    case(
        &mut l,
        "deposit",
        BEN,
        transfer(t, own(BEN), mine, 5, 0),
        (3, 3, 0),
    );
    case(
        &mut l,
        "fill",
        TRUSTEE,
        transfer(t, mine, theirs, 5, 0),
        (3, 3, 0),
    );
    // The issuer by its right (what recall was): the token row too.
    case(
        &mut l,
        "the issuer takes",
        ISSUER,
        transfer(t, mine, Addr::retired(ISSUER), 5, 0),
        (3, 3, 0),
    );
    case(
        &mut l,
        "the issuer moves",
        ISSUER,
        transfer(t, mine, theirs, 1, 0),
        (3, 3, 0),
    );
    // What is not a transfer.
    // (The token's record, as every action reads it: a cancelled token
    // takes none. And the balance row.)
    case(
        &mut l,
        "setState",
        BEN,
        Action::SetState {
            token: t,
            state: State::Accept,
        },
        (2, 1, 0),
    );
    // Accepting a token: the token row, the balance row and what the
    // issuer recorded for the account; and then the claim of what was
    // held for the account is a transfer like any other, with NO READ
    // MORE for the acceptance: the two rows. Where the issuer chooses
    // its holders and recorded nothing: the one call to it. Where the
    // token is open to all: nothing recorded is read.
    // (The token of `world` is open to all: nothing recorded is read.)
    case(
        &mut l,
        "accept, open to all",
        VSERVER,
        Action::Accept { token: t },
        (2, 1, 0),
    );
    case(
        &mut l,
        "accept again",
        VSERVER,
        Action::Accept { token: t },
        (2, 0, 0),
    );
    // A PROXIED TOKEN, and what asking costs.
    let p = l
        .push(
            ISSUER,
            &Action::Create {
                precision: 0,
                max_issued: 1_000,
                flags: token_flag::ISSUER_SEES_ALL,
                may_proxy: proxy::ALL,
            },
        )
        .unwrap()
        .token()
        .unwrap();
    l.push(
        ISSUER,
        &Action::Mint {
            token: p,
            amount: 100,
            memo: String::new(),
        },
    )
    .unwrap();
    {
        let case = |l: &mut MemLedger,
                    name: &str,
                    sender: Account,
                    action: Action,
                    expected: (usize, usize, usize)| {
            let (result, gets, writes, calls) = counted(l, sender, &action);
            result.unwrap_or_else(|e| panic!("{name}: {e:?}"));
            assert_eq!(
                (gets, writes, calls),
                expected,
                "{name}: (gets, writes, calls to other services)"
            );
            l.check(p);
        };
        // The issuer's say, nothing asked: the record, the balance row,
        // what the issuer recorded.
        case(
            &mut l,
            "accept",
            BEN,
            Action::Accept { token: p },
            (3, 1, 0),
        );
        l.push(
            BEN,
            &Action::SetState {
                token: p,
                state: State::Accept,
            },
        )
        .unwrap();
        l.push(
            ISSUER,
            &Action::SetProxies {
                token: p,
                proxies: proxy::ACCEPT | proxy::TRANSFER,
            },
        )
        .unwrap();
        // Asked, and "continue": the three rows before the call, the
        // call, and the three again from the first read.
        l.issuer_services
            .insert(ISSUER, Handler::new(|_, _, _| Ok(Reply::Continue)));
        case(
            &mut l,
            "accept, the issuer asked: continue",
            TRUSTEE,
            Action::Accept { token: p },
            (6, 1, 1),
        );
        // A transfer: the record, the call, then the built-in from its
        // first read (the record and the two rows).
        case(
            &mut l,
            "proxied transfer: continue",
            ISSUER,
            transfer(p, own(ISSUER), own(BEN), 5, 0),
            (4, 3, 1),
        );
        l.issuer_services
            .insert(ISSUER, Handler::new(|_, _, _| Ok(Reply::Handled(0))));
        case(
            &mut l,
            "proxied transfer: handled",
            ISSUER,
            transfer(p, own(ISSUER), own(BEN), 5, 0),
            (1, 0, 1),
        );
        case(
            &mut l,
            "accept, the issuer asked: handled",
            STRANGER,
            Action::Accept { token: p },
            (3, 0, 1),
        );
        // A base action asks nobody.
        let base = Action::BaseTransfer {
            token: p,
            from: own(BEN),
            to: own(ISSUER),
            amount: 1,
            memo: String::new(),
            data: Vec::new(),
            flags: 0,
            terms: 0,
        };
        case(&mut l, "baseTransfer", ISSUER, base, (3, 3, 0));
        case(
            &mut l,
            "setProxies",
            ISSUER,
            Action::SetProxies {
                token: p,
                proxies: proxy::READ,
            },
            (1, 1, 0),
        );
        // Cancelling: the record, read and written. Sweeping: the
        // record, the totals and each row named; a row with funds is
        // removed and the totals written. The record at the end: the
        // icon looked for, the record and the totals removed.
        let mut l = l.clone();
        let counts = |l: &mut MemLedger, action: Action| {
            let (result, gets, writes, calls) = counted(l, ISSUER, &action);
            result.unwrap();
            (gets, writes, calls)
        };
        assert_eq!(
            counts(&mut l, Action::Cancel { token: p, days: 0 }),
            (1, 1, 0),
            "cancel"
        );
        let rows: Vec<Addr> = l.rows_of(p).into_iter().map(|(addr, _)| addr).collect();
        let one = Action::Sweep {
            token: p,
            items: vec![SweepItem::Row(rows[0])],
        };
        assert_eq!(counts(&mut l, one), (3, 2, 0), "sweep: one row with funds");
        let rest: Vec<SweepItem> = rows[1..]
            .iter()
            .map(|addr| SweepItem::Row(*addr))
            .chain([SweepItem::Record])
            .collect();
        let n = rows.len() - 1;
        assert_eq!(
            counts(
                &mut l,
                Action::Sweep {
                    token: p,
                    items: rest
                }
            ),
            (2 + n + 3, n + 2, 0),
            "sweep: the rest and the record (its icon, its words and its halves are looked for; its name's row stays and is not read)"
        );
    }
    // The issuer sets an icon: the token's record and the icon's row are
    // read, THE CONTENT STORE IS ASKED ONCE for the file's size, and the
    // icon's row is written. The same handle again: the two reads, and
    // nobody is asked. A file the store does not have, or one too large:
    // asked once, nothing written.
    {
        let mut l = l.clone();
        let set = |handle| Action::SetIcon { token: p, handle };
        let counts = |l: &mut MemLedger, action: Action| {
            let (result, gets, writes, calls) = counted(l, ISSUER, &action);
            (result, (gets, writes, calls))
        };
        use crate::model::{icon_handle, several_handle};
        assert_eq!(
            counts(&mut l, set(icon_handle(1))),
            (Ok(crate::actions::Done::Nothing), (2, 1, 1)),
            "setIcon"
        );
        assert_eq!(
            counts(&mut l, set(icon_handle(1))),
            (Ok(crate::actions::Done::Nothing), (2, 0, 0)),
            "setIcon: the same"
        );
        assert_eq!(
            counts(&mut l, set(icon_handle(7))),
            (Err(Error::IconNotStored), (2, 0, 1)),
            "setIcon: not stored"
        );
        assert_eq!(
            counts(&mut l, set(several_handle(1))),
            (Err(Error::IconTooLarge), (2, 0, 1)),
            "setIcon: too large"
        );
        assert_eq!(l.icon(p), Some(icon_handle(1)));
    }
    // THE DISPLAY DATA (gofractally/psibase#2987), each by its own rows
    // and nothing else. `describe` and `setHalves`: the token's record
    // and the one row (the halves are two more records read); `setMark`:
    // the mark's row, and THE CONTENT STORE ASKED ONCE where the handle
    // changes; `nameKind`: the one row, and no token's record at all.
    // The same again: the reads, and nothing written.
    {
        let mut l = l.clone();
        let counts = |l: &mut MemLedger, sender: Account, action: Action| {
            let (result, gets, writes, calls) = counted(l, sender, &action);
            (result, (gets, writes, calls))
        };
        use crate::actions::Done::Nothing;
        use crate::model::icon_handle;
        let say = |rim: &str| Action::Describe {
            token: p,
            display_name: "Gold".into(),
            description: "An ounce".into(),
            rim: rim.into(),
        };
        assert_eq!(
            counts(&mut l, ISSUER, say("2026")),
            (Ok(Nothing), (2, 1, 0)),
            "describe"
        );
        assert_eq!(
            counts(&mut l, ISSUER, say("2026")),
            (Ok(Nothing), (2, 0, 0)),
            "describe: the same"
        );
        assert_eq!(
            counts(&mut l, ISSUER, say("seventeen bytes!!")),
            (Err(Error::RimTooLong), (0, 0, 0)),
            "describe: too long, before anything is read"
        );
        let mark = |handle| Action::SetMark { handle };
        assert_eq!(
            counts(&mut l, BEN, mark(icon_handle(1))),
            (Ok(Nothing), (1, 1, 1)),
            "setMark"
        );
        assert_eq!(
            counts(&mut l, BEN, mark(icon_handle(1))),
            (Ok(Nothing), (1, 0, 0)),
            "setMark: the same"
        );
        assert_eq!(
            counts(&mut l, BEN, mark(icon_handle(7))),
            (Err(Error::MarkNotStored), (1, 0, 1)),
            "setMark: not stored"
        );
        assert_eq!(
            counts(&mut l, BEN, Action::RemoveMark),
            (Ok(Nothing), (1, 1, 0)),
            "removeMark"
        );
        let kind = |name: &str| Action::NameKind {
            kind: TRADING,
            name: name.into(),
        };
        assert_eq!(
            counts(&mut l, EXCHANGE, kind("Trading balance")),
            (Ok(Nothing), (1, 1, 0)),
            "nameKind"
        );
        assert_eq!(
            counts(&mut l, EXCHANGE, kind("Trading balance")),
            (Ok(Nothing), (1, 0, 0)),
            "nameKind: the same"
        );
        let halves = |a, b| Action::SetHalves { token: p, a, b };
        assert_eq!(
            counts(&mut l, ISSUER, halves(t, 0)),
            (Err(Error::BadHalves), (3, 0, 0)),
            "setHalves: a half that is no token"
        );
        let third = l
            .push(
                BEN,
                &Action::Create {
                    precision: 0,
                    max_issued: 1,
                    flags: 0,
                    may_proxy: 0,
                },
            )
            .unwrap()
            .token()
            .unwrap();
        assert_eq!(
            counts(&mut l, ISSUER, halves(t, third)),
            (Ok(Nothing), (4, 1, 0)),
            "setHalves"
        );
        assert_eq!(
            counts(&mut l, ISSUER, halves(t, third)),
            (Ok(Nothing), (4, 0, 0)),
            "setHalves: the same"
        );
        assert_eq!(
            counts(&mut l, ISSUER, halves(0, 0)),
            (Ok(Nothing), (2, 1, 0)),
            "setHalves: none"
        );
    }
    // The issuer records something for an account: the token row, the
    // record; the account must exist.
    {
        let (result, gets, writes, calls) = counted(
            &mut l,
            ISSUER,
            &Action::SetHolder {
                token: p,
                account: SERVICE,
                holder: Some(Holder::Rejected),
            },
        );
        result.unwrap();
        assert_eq!((gets, writes, calls), (2, 1, 1), "setHolder");
    }
    // (The counter, the record, the totals, the creator's balance.)
    case(
        &mut l,
        "create",
        BEN,
        Action::Create {
            precision: 1,
            max_issued: 5,
            flags: 0,
            may_proxy: 0,
        },
        (1, 4, 0),
    );
    l.push(BEN, &transfer(t, own(BEN), own(VSERVER), 5, 0))
        .unwrap();
    let held = rested(&l);
    case(
        &mut l,
        "the first claim",
        VSERVER,
        transfer(t, held, own(VSERVER), 5, 0),
        (3, 3, 0),
    );
    l.push(
        VSERVER,
        &Action::SetState {
            token: t,
            state: State::Accept,
        },
    )
    .unwrap();
    case(
        &mut l,
        "lands, on one who accepted",
        BEN,
        transfer(t, own(BEN), own(VSERVER), 5, 0),
        (3, 3, 0),
    );
    // (The token row, the offer, and the trustee's own balance: a
    // trustee holds only a token it has accepted.)
    case(
        &mut l,
        "setOffer",
        BEN,
        Action::SetOffer {
            token: t,
            kind: 50,
            terms: Some(terms::DEFAULT),
        },
        (3, 1, 0),
    );
    case(
        &mut l,
        "freeze",
        ISSUER,
        Action::Freeze {
            token: t,
            addr: mine,
            frozen: true,
        },
        (2, 1, 0),
    );
    case(
        &mut l,
        "setOrder",
        TRUSTEE,
        Action::SetOrder {
            token: t,
            addr: theirs,
            on: true,
            terms: None,
        },
        (2, 1, 0),
    );
    // Setting an escrow up before it is funded: the row, the token row
    // (as every action), the trustee's own balance (it must have accepted
    // the token), the beneficiary's balance (it must be somebody), the
    // offer.
    let fresh = Addr::escrow(TRUSTEE, STRANGER, 60);
    case(
        &mut l,
        "set up",
        TRUSTEE,
        Action::SetOrder {
            token: t,
            addr: fresh,
            on: true,
            terms: None,
        },
        (5, 1, 0),
    );
}

/// NO TRANSFER, AND NO ACTION BUT ITS OWN, TOUCHES THE DISPLAY DATA
/// (gofractally/psibase#2987): with a token's words and halves, its
/// issuer's mark and a trustee's kind names all set, thousands of
/// actions of every kind are run through the counting ledger. Only the
/// five actions of the display data read or write those rows, and a
/// sweep that removes a token's record (its words and halves go with
/// it). The fault this catches: a transfer, a mint, an acceptance or any
/// other action made to read what a token is called, so that every
/// movement of funds pays for display.
#[test]
fn only_its_own_actions_and_the_sweep_of_a_record_touch_the_display_data() {
    let display = |key: &Key| {
        matches!(
            key,
            Key::Words(_) | Key::Mark(_) | Key::KindName(..) | Key::Halves(_)
        )
    };
    let (mut others, mut transfers, mut own, mut sweeps) = (0, 0, 0, 0);
    for seed in 1..=60u64 {
        let mut r = Rng(seed * 0x9E37_79B9_7F4A_7C15);
        let (mut l, t) = world();
        let second = l
            .push(
                BEN,
                &Action::Create {
                    precision: 0,
                    max_issued: 1_000,
                    flags: 0,
                    may_proxy: 0,
                },
            )
            .unwrap()
            .token()
            .unwrap();
        let mut tokens = vec![t, second];
        // Everything there is to read, set: so that an action that
        // looked would find it.
        for (sender, action) in [
            (
                ISSUER,
                Action::Describe {
                    token: t,
                    display_name: "Gold".into(),
                    description: "An ounce".into(),
                    rim: "2026".into(),
                },
            ),
            (
                BEN,
                Action::SetHalves {
                    token: second,
                    a: t,
                    b: 0,
                },
            ),
        ] {
            // (The second is refused: one half is no token. It is here
            // so that the list below reads as what is set.)
            let _ = l.push(sender, &action);
        }
        for account in [ISSUER, TRUSTEE, BEN, STRANGER, EXCHANGE] {
            l.push(
                account,
                &Action::SetMark {
                    handle: crate::model::icon_handle(1),
                },
            )
            .unwrap();
            l.push(
                account,
                &Action::NameKind {
                    kind: TRADING,
                    name: "Trading balance".into(),
                },
            )
            .unwrap();
        }
        for _ in 0..300 {
            let (sender, action) = match (r.below(3) != 0)
                .then(|| likely_action(&mut r, &CAST, &l))
                .flatten()
            {
                Some(chosen) => chosen,
                None => random_action(&mut r, &CAST, &tokens),
            };
            let before = l.state.clone();
            let (emitted, proven, count) = (l.events.len(), l.proofs.len(), l.count);
            let service = l.service;
            l.depth = 0;
            l.entered_at = l.writes;
            let mut counting = Counting {
                l: &mut l,
                reads: RefCell::new(BTreeMap::new()),
                writes: Vec::new(),
                before_asking: Vec::new(),
            };
            let result = actions::execute(&mut counting, service, sender, &action);
            let touched =
                counting.reads.borrow().keys().any(display) || counting.writes.iter().any(display);
            if result.is_err() {
                l.state = before;
                l.events.truncate(emitted);
                l.proofs.truncate(proven);
                l.count = count;
            }
            match &action {
                Action::Describe { .. }
                | Action::SetMark { .. }
                | Action::RemoveMark
                | Action::NameKind { .. }
                | Action::SetHalves { .. } => own += usize::from(touched),
                Action::Sweep { items, .. } if items.contains(&SweepItem::Record) => {
                    sweeps += usize::from(touched)
                }
                _ => {
                    assert!(!touched, "{action:?} touched the display data");
                    others += 1;
                    if matches!(
                        action,
                        Action::Transfer { .. } | Action::Mint { .. } | Action::Burn { .. }
                    ) && result.is_ok()
                    {
                        transfers += 1;
                    }
                }
            }
            if let Ok(done) = result {
                if let Some(id) = done.token() {
                    if tokens.len() < 7 {
                        tokens.push(id);
                    }
                }
            }
        }
    }
    // The run did what it is for: many other actions, many transfers
    // that moved funds, and the display data's own actions and record
    // sweeps did reach their rows (so the count of none above is not
    // the count of a ledger that never says what is touched).
    assert!(others > 10_000, "only {others} other actions");
    assert!(transfers > 2_000, "only {transfers} transfers moved funds");
    assert!(
        own > 50,
        "the display actions reached their rows {own} times"
    );
    assert!(sweeps > 0, "no sweep of a record reached the rows");
}

#[test]
fn no_key_is_read_twice_and_no_row_written_twice_in_any_action() {
    let mut accepted = 0;
    let mut foretold_count = [0usize; 3];
    let mut transfers_reading_the_token = 0;
    for seed in 1..=120u64 {
        let mut r = Rng(seed * 0x9E37_79B9_7F4A_7C15);
        let (mut l, t) = world();
        // (Every user's account answers for the tokens it issues, and
        // one token proxies everything: what is read twice by design, on
        // "continue", is counted as two runs by `counted`.)
        for user in USERS {
            l.issuer_services.insert(user, handler());
        }
        let p = l
            .push(
                TRUSTEE,
                &Action::Create {
                    precision: 0,
                    max_issued: 100_000,
                    flags: token_flag::ISSUER_SEES_ALL,
                    may_proxy: proxy::ALL,
                },
            )
            .unwrap()
            .token()
            .unwrap();
        l.push(
            TRUSTEE,
            &Action::Mint {
                token: p,
                amount: 500,
                memo: String::new(),
            },
        )
        .unwrap();
        l.push(
            TRUSTEE,
            &Action::SetProxies {
                token: p,
                proxies: proxy::ALL,
            },
        )
        .unwrap();
        for user in [ISSUER, BEN, STRANGER] {
            l.push(
                TRUSTEE,
                &Action::SetHolder {
                    token: p,
                    account: user,
                    holder: Some(Holder::Approved),
                },
            )
            .unwrap();
            l.push(user, &Action::Accept { token: p }).unwrap();
        }
        let mut tokens = vec![t, p];
        l.push(
            EXCHANGE,
            &Action::SetOffer {
                token: t,
                kind: TRADING,
                terms: Some(EXCHANGE_TERMS),
            },
        )
        .unwrap();
        l.push(VSERVER, &Action::Accept { token: t }).unwrap();
        l.push(
            VSERVER,
            &Action::SetOffer {
                token: t,
                kind: FUEL,
                terms: Some(FUEL_TERMS),
            },
        )
        .unwrap();
        l.push(
            EXCHANGE,
            &Action::SetOffer {
                token: t,
                kind: SAVINGS,
                terms: Some(terms::DEFAULT),
            },
        )
        .unwrap();
        for _ in 0..300 {
            let (sender, action) = match (r.below(3) != 0)
                .then(|| likely_action(&mut r, &CAST, &l))
                .flatten()
            {
                Some(chosen) => chosen,
                None => random_action(&mut r, &CAST, &tokens),
            };
            // WHAT `can_receive` SAYS BEFORE IS WHAT THE TRANSFER DOES: for
            // a transfer its `from`'s trustee sends, by the built-in rule,
            // stating no terms and not asking to wait.
            let foretold = match &action {
                Action::Transfer {
                    token,
                    from,
                    to,
                    flags: 0,
                    terms: 0,
                    ..
                } if sender == from.trustee
                    && l.token(*token)
                        .is_some_and(|t| t.proxies & proxy::TRANSFER == 0) =>
                {
                    let before = l.state.clone();
                    let said = crate::actions::can_receive(&mut l, *token, from, to);
                    assert!(before == l.state, "can_receive changed something");
                    Some((said, *to))
                }
                _ => None,
            };
            // (`counted` fails on a key read twice.)
            let (result, gets, writes, _) = counted(&mut l, sender, &action);
            if let Some((said, to)) = foretold {
                use crate::actions::receive;
                foretold_count[said as usize] += 1;
                match &result {
                    Ok(_) => {
                        let at = l.events.iter().rev().find_map(|(_, e)| match e {
                            Event::Transferred { to, .. } => Some(*to),
                            _ => None,
                        });
                        let did = if at == Some(to) {
                            receive::LANDS
                        } else {
                            receive::WAITS
                        };
                        assert_eq!(said, did, "{action:?}: can_receive said {said}");
                        if did == receive::WAITS {
                            assert_eq!(at.map(|a| a.kind), Some(kind::WAITING));
                        }
                    }
                    // What may fail though it would arrive: the leaving.
                    Err(_) => {}
                }
                if said == receive::FAILS {
                    assert!(result.is_err(), "{action:?}: can_receive said it fails");
                }
            }
            if let Ok(done) = result {
                accepted += 1;
                tokens.extend(done.token().filter(|_| tokens.len() < 4));
                if let Action::Transfer { from, to, .. } = &action {
                    // A transfer is never more than: the two rows, the
                    // temporary escrow or the beneficiary's own balance
                    // and the offer, the token row, and (where it opens
                    // an escrow) the trustee's own balance.
                    // (And where the token proxies transfers: the record
                    // before the call, alone if the issuer handled it.)
                    // (And where a row is linked: the head of each pair
                    // the transfer is on, read once and written once.)
                    let pairs = done
                        .transfer()
                        .and_then(|seq| l.state.log.get(&seq))
                        .map_or(0, |entry| crate::log::links(entry).len());
                    assert!(pairs <= crate::log::MAX_LINKS);
                    assert!(
                        ((2..=7 + pairs).contains(&gets) && writes <= 3 + pairs)
                            || (gets == 1 && writes == 0),
                        "{action:?}: {gets} gets, {writes} writes, {pairs} pairs"
                    );
                    if !from.is_of_token() && !to.is_of_token() && from.has(sender) {
                        // A party's own transfer between rows reads no
                        // token row unless it needed the issuer's right.
                        transfers_reading_the_token += (gets > 4 + pairs) as usize;
                    }
                }
            }
            for id in &tokens {
                l.check(*id);
            }
        }
    }
    assert!(accepted > 10_000, "only {accepted} actions were accepted");
    assert!(
        foretold_count.iter().all(|n| *n > 50),
        "can_receive was asked {foretold_count:?} (fails, lands, waits)"
    );
    let _ = transfers_reading_the_token;
}

// `canReceive` (the guide to paying, PAY-12): what a transfer would do on
// arriving, asked before it is sent. It answers for the arrival alone.
#[test]
fn can_receive_says_what_arriving_would_do_and_changes_nothing() {
    use crate::actions::{can_receive, receive};
    let (mut l, t) = world();
    let said = |l: &mut MemLedger, from: Addr, to: Addr| can_receive(l, t, &from, &to);
    let before = l.state.clone();
    let esc = |trustee: Account, beneficiary: Account, kind: u8| Addr {
        trustee,
        beneficiary,
        kind,
        tag: 0,
    };
    // An account that has not accepted the token: it waits.
    assert_eq!(said(&mut l, own(TRUSTEE), own(VSERVER)), receive::WAITS);
    // A name that is nobody's: it fails.
    assert_eq!(said(&mut l, own(TRUSTEE), own(NOBODY)), receive::FAILS);
    // A token that does not exist, the same address twice: it fails.
    assert_eq!(
        can_receive(&mut l, t + 100, &own(TRUSTEE), &own(BEN)),
        receive::FAILS
    );
    assert_eq!(said(&mut l, own(BEN), own(BEN)), receive::FAILS);
    // Accepted, and strangers' deposits wait (the state an account starts in).
    assert_eq!(said(&mut l, own(TRUSTEE), own(EXCHANGE)), receive::WAITS);
    // It says nothing of whether the funds may leave: the exchange holds
    // nothing, and the answer is for the arrival.
    assert_eq!(said(&mut l, own(EXCHANGE), own(TRUSTEE)), receive::LANDS);
    assert_eq!(l.state, before, "can_receive changed something");
    assert_eq!(
        l.push(EXCHANGE, &transfer(t, own(EXCHANGE), own(TRUSTEE), 1, 0)),
        Err(Error::Insufficient)
    );
    for (state, answer) in [
        (State::Accept, receive::LANDS),
        (State::Reject, receive::FAILS),
        (State::Ask, receive::WAITS),
    ] {
        l.push(STRANGER, &Action::SetState { token: t, state })
            .unwrap();
        assert_eq!(
            said(&mut l, own(TRUSTEE), own(STRANGER)),
            answer,
            "{state:?}"
        );
        // What it says is what the transfer then does.
        let sent = l.push(TRUSTEE, &transfer(t, own(TRUSTEE), own(STRANGER), 1, 0));
        assert_eq!(sent.is_err(), answer == receive::FAILS, "{state:?}");
        // What the account held as trustee comes back whatever it said.
        assert_eq!(
            said(&mut l, esc(STRANGER, BEN, 40), own(STRANGER)),
            receive::LANDS
        );
        // A trustee's deposit into an escrow of its own always lands: no
        // offer, and the beneficiary's state is not asked.
        assert_eq!(
            said(&mut l, own(TRUSTEE), esc(TRUSTEE, STRANGER, 41)),
            receive::LANDS
        );
    }
    // An escrow nobody offered, paid into by somebody else: it fails.
    assert_eq!(
        said(&mut l, own(BEN), esc(TRUSTEE, STRANGER, 42)),
        receive::FAILS
    );
    let _ = before;
}

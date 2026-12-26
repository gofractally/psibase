//! THE NUMBERS AND THE LOG (gofractally/psibase#2582), held:
//!
//! - every movement takes one number, numbers only grow, and a failed
//!   action gives its numbers back;
//! - a waiting transfer's tag is its number, and its entry is under it;
//! - every party has an entry once in each of its two lists; the issuer's
//!   list is kept only while it is on, on a token that sees all;
//! - an entry goes after the retention window, with all its index
//!   entries, at most two for each new entry and at most 64 by `CleanLog`;
//! - sweeps and token changes are logged.
//!
//! (That the log replayed gives every balance is held by
//! `MemLedger::check`, which every test of the rules calls.)

use crate::actions::{Action, Done, SweepItem};
use crate::ledger::{Addr, Ledger};
use crate::log::{self, Change, Entry, Seq};
use crate::model::MemLedger;
use crate::{flag, kind, proxy, token_flag, Account, Amount, Error, State, Tid};

const ISSUER: Account = 10;
const ALICE: Account = 11;
const BOB: Account = 12;
const CAROL: Account = 13;
const DAVE: Account = 14;
const DAY: u32 = 86_400;

fn own(account: Account) -> Addr {
    Addr::own(account)
}

fn pay(token: Tid, from: Addr, to: Addr, amount: Amount) -> Action {
    Action::Transfer {
        token,
        from,
        to,
        amount,
        memo: "m".into(),
        data: vec![1],
        flags: 0,
        terms: 0,
    }
}

/// A token of `ISSUER` with these settings, 1,000 minted, accepted by the
/// four users, whose balances take deposits (BOB's ask: what is sent to
/// it waits). ALICE holds 400.
fn world(flags: u8, may_proxy: u8) -> (MemLedger, Tid) {
    let mut l = MemLedger::default();
    l.accounts.extend([ISSUER, ALICE, BOB, CAROL, DAVE]);
    let t = l
        .push(
            ISSUER,
            &Action::Create {
                precision: 2,
                max_issued: 1_000_000,
                flags,
                may_proxy,
            },
        )
        .unwrap()
        .token()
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
    for account in [ALICE, BOB, CAROL, DAVE] {
        l.push(account, &Action::Accept { token: t }).unwrap();
    }
    for account in [ISSUER, ALICE, CAROL, DAVE] {
        l.push(
            account,
            &Action::SetState {
                token: t,
                state: State::Accept,
            },
        )
        .unwrap();
    }
    l.push(ISSUER, &pay(t, own(ISSUER), own(ALICE), 400))
        .unwrap();
    (l, t)
}

fn seq_of(done: crate::Result<Done>) -> Seq {
    done.unwrap().transfer().expect("the transfer's number")
}

/// The index entries of one number: how often each list has it.
fn listed(l: &MemLedger, seq: Seq) -> (Vec<Account>, Vec<(Account, Tid)>, Vec<Tid>) {
    let s = &l.state;
    (
        s.by_account
            .iter()
            .filter(|(_, n)| *n == seq)
            .map(|(a, _)| *a)
            .collect(),
        s.by_account_token
            .iter()
            .filter(|(_, _, n)| *n == seq)
            .map(|(a, t, _)| (*a, *t))
            .collect(),
        s.by_token
            .iter()
            .filter(|(_, n)| *n == seq)
            .map(|(t, _)| *t)
            .collect(),
    )
}

#[test]
fn every_movement_takes_one_number_and_they_only_grow() {
    let (mut l, t) = world(token_flag::ISSUER_SEES_ALL, proxy::TRANSFER);
    // (Near the world's own time: nothing of its log is expired.)
    let now = l.time + 60;
    l.begin_block(now, 0);
    let mut numbers: Vec<Seq> = Vec::new();
    let logged = |l: &MemLedger| l.state.log.len();
    let mut moved = |l: &mut MemLedger, sender: Account, action: Action| {
        let before = logged(l);
        let next = l.next_seq();
        let seq = seq_of(l.push(sender, &action));
        // ONE number, the next of the sequence, and one entry under it.
        assert_eq!(seq, next, "{action:?}");
        assert_eq!(l.next_seq(), next + 1, "{action:?}");
        assert_eq!(logged(l), before + 1, "{action:?}");
        assert!(matches!(
            l.state.log.get(&seq),
            Some(Entry::Transfer { .. })
        ));
        numbers.push(seq);
        seq
    };
    // A mint, a payment that lands, one that waits and is then taken, a
    // burn.
    moved(
        &mut l,
        ISSUER,
        Action::Mint {
            token: t,
            amount: 5,
            memo: String::new(),
        },
    );
    moved(&mut l, ALICE, pay(t, own(ALICE), own(CAROL), 10));
    let waits = moved(&mut l, ALICE, pay(t, own(ALICE), own(BOB), 20));
    let waiting = Addr::tagged(ALICE, BOB, kind::WAITING, waits);
    moved(&mut l, BOB, pay(t, waiting, own(BOB), 20));
    moved(
        &mut l,
        CAROL,
        Action::Burn {
            token: t,
            amount: 3,
            memo: String::new(),
        },
    );
    // A new block: the number's high half is its time, the count starts
    // again.
    l.begin_block(now + 6, 0);
    let later = moved(&mut l, ALICE, pay(t, own(ALICE), own(CAROL), 1));
    assert_eq!((log::seconds(later), later & 0xffff_ffff), (now + 6, 0));
    // A base transfer and the issuer's own account of a movement, while
    // the token routes transfers to its issuer.
    l.push(
        ISSUER,
        &Action::SetProxies {
            token: t,
            proxies: proxy::TRANSFER,
        },
    )
    .unwrap();
    moved(
        &mut l,
        ISSUER,
        Action::BaseTransfer {
            token: t,
            from: own(ISSUER),
            to: own(DAVE),
            amount: 2,
            memo: String::new(),
            data: Vec::new(),
            flags: 0,
            terms: 0,
        },
    );
    let reported = moved(
        &mut l,
        ISSUER,
        Action::IssuerEvent {
            token: t,
            from: own(ALICE),
            to: own(DAVE),
            amount: 9,
            memo: String::new(),
            data: Vec::new(),
        },
    );
    assert!(matches!(
        l.state.log.get(&reported),
        Some(Entry::Transfer { flags, .. }) if *flags == flag::BY_ISSUER
    ));
    assert!(
        numbers.windows(2).all(|pair| pair[0] < pair[1]),
        "{numbers:?}"
    );
    l.check(t);
}

#[test]
fn an_action_that_fails_gives_its_numbers_back() {
    let (mut l, t) = world(0, 0);
    l.begin_block(2_000_000_000, 0);
    let first = seq_of(l.push(ALICE, &pay(t, own(ALICE), own(CAROL), 1)));
    let (next, logged) = (l.next_seq(), l.state.log.len());
    // More than she has: the number it took is given back, and nothing
    // is logged.
    assert_eq!(
        l.push(ALICE, &pay(t, own(ALICE), own(CAROL), 1_000_000)),
        Err(Error::Insufficient)
    );
    assert_eq!((l.next_seq(), l.state.log.len()), (next, logged));
    let second = seq_of(l.push(ALICE, &pay(t, own(ALICE), own(CAROL), 1)));
    assert_eq!(second, first + 1);
}

#[test]
fn a_waiting_transfers_tag_is_its_number_and_its_entry_is_there() {
    let (mut l, t) = world(0, 0);
    let seq = seq_of(l.push(ALICE, &pay(t, own(ALICE), own(BOB), 20)));
    let waiting = Addr::tagged(ALICE, BOB, kind::WAITING, seq);
    assert_eq!(l.at(t, &waiting), 20);
    assert_eq!(
        l.state.log.get(&seq),
        Some(&Entry::Transfer {
            token: t,
            from: own(ALICE),
            to: waiting,
            amount: 20,
            flags: 0,
            by: ALICE,
            memo: "m".into(),
            data: vec![1],
            links: vec![],
        })
    );
    // No other waiting row of the two.
    let rows: Vec<Addr> = l
        .rows_of(t)
        .into_iter()
        .map(|(addr, _)| addr)
        .filter(Addr::is_pending)
        .collect();
    assert_eq!(rows, vec![waiting]);
}

#[test]
fn every_party_has_the_entry_once_in_each_of_its_lists() {
    let (mut l, t) = world(0, 0);
    const HELD: u8 = 40;
    let expect = |l: &mut MemLedger, sender: Account, action: Action, parties: &[Account]| {
        let seq = seq_of(l.push(sender, &action));
        let (accounts, with_token, of_token) = listed(l, seq);
        let mut parties = parties.to_vec();
        parties.sort_unstable();
        assert_eq!(accounts, parties, "{action:?}");
        assert_eq!(
            with_token,
            parties.iter().map(|a| (*a, t)).collect::<Vec<_>>(),
            "{action:?}"
        );
        // (The token keeps no history for its issuer.)
        assert!(of_token.is_empty(), "{action:?}");
    };
    // One account: a mint (both addresses are the issuer's), a burn by
    // the issuer.
    expect(
        &mut l,
        ISSUER,
        Action::Mint {
            token: t,
            amount: 5,
            memo: String::new(),
        },
        &[ISSUER],
    );
    expect(
        &mut l,
        ISSUER,
        Action::Burn {
            token: t,
            amount: 1,
            memo: String::new(),
        },
        &[ISSUER],
    );
    // A burn by somebody else: the burner and the issuer (the retired
    // address is the issuer's).
    expect(
        &mut l,
        ALICE,
        Action::Burn {
            token: t,
            amount: 1,
            memo: String::new(),
        },
        &[ALICE, ISSUER],
    );
    // Two accounts: balance to balance. (Trustee and beneficiary of an
    // own balance are one account: listed once.)
    expect(
        &mut l,
        ALICE,
        pay(t, own(ALICE), own(CAROL), 10),
        &[ALICE, CAROL],
    );
    // Three: out of her balance into what CAROL holds for DAVE.
    let offer = Action::SetOffer {
        token: t,
        kind: HELD,
        terms: Some(crate::terms::DEFAULT | crate::terms::ANYONE_DEPOSITS),
    };
    l.push(CAROL, &offer).unwrap();
    l.push(ALICE, &offer).unwrap();
    let held = Addr::escrow(CAROL, DAVE, HELD);
    expect(&mut l, CAROL, pay(t, own(CAROL), held, 5), &[CAROL, DAVE]);
    let hers = Addr::escrow(ALICE, BOB, HELD);
    expect(
        &mut l,
        ISSUER,
        pay(t, own(ISSUER), hers, 5),
        &[ISSUER, ALICE, BOB],
    );
    // Four: from what ALICE holds for BOB to what CAROL holds for DAVE.
    expect(
        &mut l,
        ALICE,
        pay(t, hers, held, 2),
        &[ALICE, BOB, CAROL, DAVE],
    );
    l.check(t);
}

#[test]
fn the_issuers_list_starts_when_it_is_turned_on_and_stops_when_off() {
    let (mut l, t) = world(token_flag::ISSUER_SEES_ALL, 0);
    let history = |on| Action::SetHistory { token: t, on };
    let of_token = |l: &MemLedger| -> Vec<Seq> {
        l.state
            .by_token
            .iter()
            .filter(|(token, _)| *token == t)
            .map(|(_, seq)| *seq)
            .collect()
    };
    // Off: nothing of the token is listed for its issuer, though it sees
    // all.
    let before = seq_of(l.push(ALICE, &pay(t, own(ALICE), own(CAROL), 1)));
    assert!(of_token(&l).is_empty());
    // On: the change that turned it on, and every entry from then; never
    // the ones before.
    l.take_events();
    l.push(ISSUER, &history(true)).unwrap();
    let flags = token_flag::ISSUER_SEES_ALL | token_flag::KEEPS_HISTORY;
    assert_eq!(l.token(t).unwrap().flags, flags);
    assert_eq!(
        l.take_events(),
        vec![(
            crate::events::Audience::Public,
            crate::events::Event::TokenFlagsSet { token: t, flags }
        )]
    );
    let on = *l.state.log.keys().last().unwrap();
    assert!(matches!(
        l.state.log[&on],
        Entry::Change {
            what: Change::HistoryOn,
            ..
        }
    ));
    let during = seq_of(l.push(ALICE, &pay(t, own(ALICE), own(CAROL), 1)));
    assert_eq!(of_token(&l), vec![on, during]);
    assert!(!of_token(&l).contains(&before));
    // On again: nothing new, nothing said.
    let entries = l.state.log.len();
    l.push(ISSUER, &history(true)).unwrap();
    assert_eq!(l.state.log.len(), entries);
    assert!(l.take_events().len() == 1, "only the transfer's event");
    // Off: the change that says so is the last one listed; what was
    // listed stays.
    l.push(ISSUER, &history(false)).unwrap();
    let off = *l.state.log.keys().last().unwrap();
    let after = seq_of(l.push(ALICE, &pay(t, own(ALICE), own(CAROL), 1)));
    assert_eq!(of_token(&l), vec![on, during, off]);
    assert!(!of_token(&l).contains(&after));
    assert_eq!(l.token(t).unwrap().flags, token_flag::ISSUER_SEES_ALL);
    l.check(t);
}

#[test]
fn set_history_is_the_issuers_and_only_on_a_token_that_sees_all() {
    let (mut l, sees) = world(token_flag::ISSUER_SEES_ALL, 0);
    let history = |token, on| Action::SetHistory { token, on };
    // Only the issuer.
    assert_eq!(l.push(ALICE, &history(sees, true)), Err(Error::NotOwner));
    assert_eq!(
        l.push(ISSUER, &history(99, true)),
        Err(Error::TokenNotFound)
    );
    // Not by `SetTokenConf`.
    assert_eq!(
        l.push(
            ISSUER,
            &Action::SetTokenConf {
                token: sees,
                setting: token_flag::KEEPS_HISTORY
            }
        ),
        Err(Error::HistoryBySetHistory)
    );
    assert_eq!(l.token(sees).unwrap().flags, token_flag::ISSUER_SEES_ALL);
    // A token whose issuer does not see all keeps none: not by
    // `SetHistory`, and not at creation.
    let create = |flags| Action::Create {
        precision: 0,
        max_issued: 10,
        flags,
        may_proxy: 0,
    };
    let private = l.push(ISSUER, &create(0)).unwrap().token().unwrap();
    assert_eq!(
        l.push(ISSUER, &history(private, true)),
        Err(Error::HistoryNeedsSeesAll)
    );
    assert_eq!(
        l.push(ISSUER, &create(token_flag::KEEPS_HISTORY)),
        Err(Error::HistoryNeedsSeesAll)
    );
    // With both at creation: listed from its first entry, the creation.
    let both = token_flag::KEEPS_HISTORY | token_flag::ISSUER_SEES_ALL;
    let kept = l.push(ISSUER, &create(both)).unwrap().token().unwrap();
    assert!(l.state.by_token.iter().any(|(token, seq)| *token == kept
        && matches!(
            l.state.log[seq],
            Entry::Change {
                what: Change::Created,
                value: 10,
                ..
            }
        )));
    // A cancelled token takes no change.
    l.push(
        ISSUER,
        &Action::Cancel {
            token: kept,
            days: 0,
        },
    )
    .unwrap();
    assert_eq!(l.push(ISSUER, &history(kept, false)), Err(Error::Cancelled));
}

/// A world whose log keeps an entry `retention` seconds, at time `at`.
fn short(retention: u32, at: u32) -> (MemLedger, Tid) {
    let (mut l, t) = world(token_flag::ISSUER_SEES_ALL | token_flag::KEEPS_HISTORY, 0);
    l.retention = retention;
    l.begin_block(at, 0);
    (l, t)
}

/// Every index entry names an entry that is in the log, and every entry
/// of the log has its index entries.
fn indexes_match(l: &MemLedger) {
    let s = &l.state;
    for (account, seq) in &s.by_account {
        assert!(
            s.log.contains_key(seq),
            "{account}/{seq} is listed and gone"
        );
    }
    for (account, token, seq) in &s.by_account_token {
        assert!(
            s.log.contains_key(seq),
            "{account}/{token}/{seq} is listed and gone"
        );
    }
    for (token, seq) in &s.by_token {
        assert!(s.log.contains_key(seq), "{token}/{seq} is listed and gone");
    }
    for (seq, entry) in &s.log {
        for account in log::accounts(entry) {
            assert!(s.by_account.contains(&(account, *seq)));
            assert!(s.by_account_token.contains(&(account, entry.token(), *seq)));
        }
    }
}

#[test]
fn an_expired_entry_goes_with_all_its_index_entries_and_no_other_does() {
    const KEPT: u32 = 100;
    let start = 2_000_000_000;
    let (mut l, t) = short(KEPT, start);
    // (What the world wrote before is far older: cleared first.)
    while l.push(ALICE, &Action::CleanLog { n: 64 }).unwrap() != Done::Cleaned(0) {}
    let old = seq_of(l.push(ALICE, &pay(t, own(ALICE), own(CAROL), 1)));
    l.begin_block(start + 1, 0);
    let newer = seq_of(l.push(ALICE, &pay(t, own(ALICE), own(CAROL), 1)));
    // One second before `old` is as old as the window: nothing goes.
    l.begin_block(start + KEPT - 1, 0);
    let third = seq_of(l.push(ALICE, &pay(t, own(ALICE), own(CAROL), 1)));
    assert!(l.state.log.contains_key(&old) && l.state.log.contains_key(&newer));
    // Exactly the window: `old` is expired, and the entry written now
    // removes it, with its entries in all three indexes. `newer`, one
    // second inside the window, stays.
    assert_eq!(
        log::first_kept(start + KEPT, KEPT),
        ((start + 1) as u64) << 32
    );
    l.begin_block(start + KEPT, 0);
    let fourth = seq_of(l.push(ALICE, &pay(t, own(ALICE), own(CAROL), 1)));
    assert!(!l.state.log.contains_key(&old));
    assert_eq!(listed(&l, old), (vec![], vec![], vec![]));
    for kept in [newer, third, fourth] {
        assert!(l.state.log.contains_key(&kept));
        assert_eq!(listed(&l, kept).0, vec![ALICE, CAROL]);
        assert_eq!(listed(&l, kept).2, vec![t]);
    }
    indexes_match(&l);
}

#[test]
fn each_new_entry_removes_at_most_two_oldest_first() {
    const KEPT: u32 = 100;
    let start = 2_000_000_000;
    let (mut l, t) = short(KEPT, start);
    while l.push(ALICE, &Action::CleanLog { n: 64 }).unwrap() != Done::Cleaned(0) {}
    let old: Vec<Seq> = (0..5)
        .map(|_| seq_of(l.push(ALICE, &pay(t, own(ALICE), own(CAROL), 1))))
        .collect();
    // All five are expired; one new entry removes the two oldest only.
    l.begin_block(start + 10 * KEPT, 0);
    let new = seq_of(l.push(ALICE, &pay(t, own(ALICE), own(CAROL), 1)));
    let left: Vec<Seq> = l.state.log.keys().copied().collect();
    assert_eq!(left, vec![old[2], old[3], old[4], new]);
    // The next removes two more; the one after it the last, and no live
    // one.
    l.push(ALICE, &pay(t, own(ALICE), own(CAROL), 1)).unwrap();
    assert_eq!(l.state.log.keys().next(), Some(&old[4]));
    l.push(ALICE, &pay(t, own(ALICE), own(CAROL), 1)).unwrap();
    assert_eq!(l.state.log.len(), 3);
    assert!(l.state.log.keys().all(|seq| *seq >= new));
    indexes_match(&l);
}

#[test]
fn clean_log_removes_at_most_n_at_most_64_only_expired_and_says_how_many() {
    const KEPT: u32 = 100;
    let start = 2_000_000_000;
    let (mut l, t) = short(u32::MAX, start);
    // 70 entries that will be expired, then 3 that will not.
    for _ in 0..70 {
        l.push(ALICE, &pay(t, own(ALICE), own(CAROL), 1)).unwrap();
    }
    l.begin_block(start + 10 * KEPT, 0);
    let live: Vec<Seq> = (0..3)
        .map(|_| seq_of(l.push(ALICE, &pay(t, own(ALICE), own(CAROL), 1))))
        .collect();
    l.retention = KEPT;
    let expired = l.state.log.len() - 3;
    let clean = |l: &mut MemLedger, n| match l.push(DAVE, &Action::CleanLog { n }).unwrap() {
        Done::Cleaned(gone) => gone,
        other => panic!("{other:?}"),
    };
    let count = l.count;
    // None asked for: none removed, nothing refused.
    assert_eq!(clean(&mut l, 0), 0);
    assert_eq!(l.state.log.len(), expired + 3);
    // (It takes a number, for the time, and logs nothing.)
    assert_eq!(l.count, count + 1);
    // One; then more than 64 asked for is 64.
    let oldest = *l.state.log.keys().next().unwrap();
    assert_eq!(clean(&mut l, 1), 1);
    assert!(!l.state.log.contains_key(&oldest));
    assert_eq!(clean(&mut l, 65), 64);
    assert_eq!(l.state.log.len(), expired + 3 - 65);
    // The rest of the expired ones, and never a live one: then none.
    assert_eq!(clean(&mut l, 64) as usize, expired - 65);
    assert_eq!(l.state.log.keys().copied().collect::<Vec<_>>(), live);
    assert_eq!(clean(&mut l, 64), 0);
    assert_eq!(l.state.log.len(), 3);
    indexes_match(&l);
}

#[test]
fn a_waiting_transfer_outlives_its_entry() {
    const KEPT: u32 = 100;
    let start = 2_000_000_000;
    let (mut l, t) = short(KEPT, start);
    let seq = seq_of(l.push(ALICE, &pay(t, own(ALICE), own(BOB), 20)));
    let waiting = Addr::tagged(ALICE, BOB, kind::WAITING, seq);
    l.begin_block(start + 10 * KEPT, 0);
    while l.push(DAVE, &Action::CleanLog { n: 64 }).unwrap() != Done::Cleaned(0) {}
    // The entry, with the sender's memo, is gone; the funds are there.
    assert!(!l.state.log.contains_key(&seq));
    assert_eq!(l.at(t, &waiting), 20);
    // And are taken as ever.
    let had = l.own(BOB, t);
    l.push(BOB, &pay(t, waiting, own(BOB), 20)).unwrap();
    assert_eq!((l.at(t, &waiting), l.own(BOB, t)), (0, had + 20));
}

#[test]
fn a_sweep_logs_each_row_that_held_funds() {
    let (mut l, t) = world(0, 0);
    l.push(ISSUER, &Action::Cancel { token: t, days: 0 })
        .unwrap();
    let before = l.state.log.len();
    // ALICE holds 400; BOB accepted and holds nothing.
    l.push(
        ISSUER,
        &Action::Sweep {
            token: t,
            items: vec![SweepItem::Row(own(ALICE)), SweepItem::Row(own(BOB))],
        },
    )
    .unwrap();
    let new: Vec<&Entry> = l.state.log.values().skip(before).collect();
    assert_eq!(
        new,
        vec![&Entry::Swept {
            token: t,
            addr: own(ALICE),
            amount: 400,
            by: ISSUER
        }]
    );
    let seq = *l.state.log.keys().last().unwrap();
    assert_eq!(listed(&l, seq).0, vec![ALICE]);
    l.check(t);
}

#[test]
fn a_token_change_is_logged_with_its_value() {
    let (mut l, t) = world(token_flag::ISSUER_SEES_ALL, proxy::ALL);
    let changes = |l: &MemLedger| -> Vec<(Change, u64, Account)> {
        l.state
            .log
            .values()
            .filter_map(|entry| match entry {
                Entry::Change {
                    token,
                    what,
                    value,
                    by,
                } if *token == t => Some((*what, *value, *by)),
                _ => None,
            })
            .collect()
    };
    assert_eq!(changes(&l), vec![(Change::Created, 1_000_000, ISSUER)]);
    let name = crate::name::TokenName::parse("gold").unwrap();
    let icon = crate::model::icon_handle(1);
    // (Two other tokens of the issuer's, for the halves.)
    let [one, two] = [(); 2].map(|_| {
        l.push(
            ISSUER,
            &Action::Create {
                precision: 0,
                max_issued: 1,
                flags: 0,
                may_proxy: 0,
            },
        )
        .unwrap()
        .token()
        .unwrap()
    });
    for action in [
        Action::SetName { token: t, name },
        Action::SetIcon {
            token: t,
            handle: icon,
        },
        Action::RemoveIcon { token: t },
        // (What the issuer says the token is, twice the same: one entry.
        // And the two tokens it stands for; none again is another.)
        Action::Describe {
            token: t,
            display_name: "Gold".into(),
            description: String::new(),
            rim: "2026".into(),
        },
        Action::Describe {
            token: t,
            display_name: "Gold".into(),
            description: String::new(),
            rim: "2026".into(),
        },
        Action::SetHalves {
            token: t,
            a: one,
            b: two,
        },
        Action::SetHalves {
            token: t,
            a: 0,
            b: 0,
        },
        Action::SetProxies {
            token: t,
            proxies: proxy::READ,
        },
        Action::GiveUpProxy {
            token: t,
            bits: proxy::ALL,
        },
        Action::SetTokenConf {
            token: t,
            setting: token_flag::UNFREEZABLE,
        },
    ] {
        l.push(ISSUER, &action).unwrap();
    }
    let now = l.time + 60;
    l.begin_block(now, 0);
    l.push(ISSUER, &Action::Cancel { token: t, days: 2 })
        .unwrap();
    assert_eq!(
        changes(&l)[1..],
        [
            (Change::Named, name.number(), ISSUER),
            (Change::IconSet, 0, ISSUER),
            (Change::IconRemoved, 0, ISSUER),
            (Change::Described, 0, ISSUER),
            (
                Change::HalvesSet,
                u64::from(one) | u64::from(two) << 32,
                ISSUER
            ),
            (Change::HalvesSet, 0, ISSUER),
            (
                Change::Proxies,
                u64::from(proxy::READ) | u64::from(proxy::ALL) << 8,
                ISSUER
            ),
            (Change::Proxies, 0, ISSUER),
            (
                Change::Settings,
                u64::from(token_flag::ISSUER_SEES_ALL | token_flag::UNFREEZABLE),
                ISSUER
            ),
            (Change::Cancelled, u64::from(now + 2 * DAY), ISSUER),
        ]
    );
    // Each under the issuer's account, in both of its lists.
    for (seq, entry) in &l.state.log {
        if matches!(entry, Entry::Change { .. }) {
            assert_eq!(listed(&l, *seq).0, vec![ISSUER]);
        }
    }
    // The record swept: `Removed`, and the token's day rows go.
    for account in [ISSUER, ALICE, BOB, CAROL, DAVE] {
        l.push(
            ISSUER,
            &Action::Sweep {
                token: t,
                items: vec![SweepItem::Row(own(account))],
            },
        )
        .unwrap();
    }
    l.push(
        ISSUER,
        &Action::Sweep {
            token: t,
            items: vec![SweepItem::Record],
        },
    )
    .unwrap();
    assert_eq!(changes(&l).last(), Some(&(Change::Removed, 0, ISSUER)));
    assert!(l.state.days.keys().all(|(token, _)| *token != t));
}

/// A TOKEN'S DAY ROWS: one for each day that closed, kept as long as the
/// log; each close removes up to two that are older.
#[test]
fn a_day_that_closes_is_a_row_and_old_days_go_two_at_a_close() {
    let (mut l, t) = world(0, 0);
    let day0 = 20_000u32;
    l.retention = 3 * DAY;
    let days = |l: &MemLedger| -> Vec<u16> {
        l.state
            .days
            .keys()
            .filter(|(token, _)| *token == t)
            .map(|(_, day)| *day)
            .collect()
    };
    // (The world's own movements were counted on the model's first day,
    // which closes with the first movement here.)
    let first = crate::stats::day_of(1_000_000);
    for n in 0..4 {
        l.begin_block((day0 + n) * DAY + 5, 0);
        l.push(ALICE, &pay(t, own(ALICE), own(CAROL), 1)).unwrap();
    }
    // Days 0, 1, 2 closed (and the first); the first is older than three
    // days and went with a later close.
    assert_eq!(
        days(&l),
        vec![day0 as u16, day0 as u16 + 1, day0 as u16 + 2]
    );
    assert!(!days(&l).contains(&first));
    let closed = l.state.days[&(t, day0 as u16 + 2)];
    // The world's own payment to ALICE, and one here each day.
    assert_eq!((closed.transfers, closed.issued), (4, 1_000));
    // Far later: one close removes two of the three, the next the last.
    l.begin_block((day0 + 100) * DAY, 0);
    l.push(ALICE, &pay(t, own(ALICE), own(CAROL), 1)).unwrap();
    assert_eq!(days(&l), vec![day0 as u16 + 2, day0 as u16 + 3]);
    l.begin_block((day0 + 101) * DAY, 0);
    l.push(ALICE, &pay(t, own(ALICE), own(CAROL), 1)).unwrap();
    assert_eq!(days(&l), vec![day0 as u16 + 100]);
}

// ---- the chains of pairs (`terms::LINKS`) ----

/// The kind CAROL (a trustee service, "ex") offers with linked rows, and
/// the one DAVE offers without.
const LINKED: u8 = 50;
const PLAIN: u8 = 51;

/// A world where CAROL offers rows of kind `LINKED` whose transfers she
/// links by counterparty, and DAVE rows of kind `PLAIN` on the same terms
/// without the link.
fn linked_world() -> (MemLedger, Tid) {
    let (mut l, t) = world(0, 0);
    let open = crate::terms::DEFAULT | crate::terms::ANYONE_DEPOSITS | crate::terms::KEEP_ZERO;
    for (trustee, kind, terms) in [
        (CAROL, LINKED, open | crate::terms::LINKS),
        (DAVE, PLAIN, open),
    ] {
        l.push(
            trustee,
            &Action::SetOffer {
                token: t,
                kind,
                terms: Some(terms),
            },
        )
        .unwrap();
    }
    (l, t)
}

/// The chain of two accounts as a reader walks it: from the pair's head,
/// each record naming the one before it, until the first of the chain or
/// a record that is no longer there.
fn chain(l: &MemLedger, x: Account, y: Account) -> Vec<Seq> {
    let pair = log::pair(x, y);
    let mut out = Vec::new();
    let mut next = l.state.heads.get(&pair).copied().unwrap_or(0);
    while next != 0 {
        let Some(entry) = l.state.log.get(&next) else {
            break;
        };
        out.push(next);
        next = log::links(entry)
            .iter()
            .find(|link| (link.a, link.b) == pair)
            .map_or(0, |link| link.prev);
    }
    out
}

fn pairs_of(l: &MemLedger, seq: Seq) -> Vec<(Account, Account)> {
    log::links(&l.state.log[&seq])
        .iter()
        .map(|link| (link.a, link.b))
        .collect()
}

#[test]
fn a_linked_rows_transfers_are_a_chain_for_each_pair_newest_first() {
    let (mut l, t) = linked_world();
    let hers = Addr::escrow(CAROL, ALICE, LINKED);
    let bobs = Addr::escrow(CAROL, BOB, LINKED);
    // Alice deposits with CAROL three times, BOB's funds go there in
    // between, and she takes some back: her chain with CAROL is hers
    // alone, newest first, with nothing skipped.
    let a1 = seq_of(l.push(ALICE, &pay(t, own(ALICE), hers, 10)));
    let b1 = seq_of(l.push(ISSUER, &pay(t, own(ISSUER), bobs, 5)));
    let a2 = seq_of(l.push(ALICE, &pay(t, own(ALICE), hers, 10)));
    let a3 = seq_of(l.push(ALICE, &pay(t, hers, own(ALICE), 4)));
    assert_eq!(chain(&l, ALICE, CAROL), vec![a3, a2, a1]);
    // (Either account of the pair reads the same chain.)
    assert_eq!(chain(&l, CAROL, ALICE), vec![a3, a2, a1]);
    // The first of a chain names none before it; each later one names
    // the one before.
    assert_eq!(
        l.state.log[&a1],
        Entry::Transfer {
            token: t,
            from: own(ALICE),
            to: hers,
            amount: 10,
            flags: 0,
            by: ALICE,
            memo: "m".into(),
            data: vec![1],
            links: vec![log::Link {
                a: ALICE,
                b: CAROL,
                prev: 0
            }],
        }
    );
    assert_eq!(log::links(&l.state.log[&a2])[0].prev, a1);
    assert_eq!(log::links(&l.state.log[&a3])[0].prev, a2);
    // The issuer's deposit for BOB is on the chains of CAROL with the
    // issuer and with BOB, and on no chain of alice's.
    assert_eq!(pairs_of(&l, b1), vec![(ISSUER, CAROL), (BOB, CAROL)]);
    assert_eq!(chain(&l, BOB, CAROL), vec![b1]);
    assert_eq!(
        l.state.heads.keys().copied().collect::<Vec<_>>(),
        vec![(ISSUER, CAROL), (ALICE, CAROL), (BOB, CAROL)]
    );
    l.check(t);
}

#[test]
fn an_unlinked_transfer_touches_no_head() {
    let (mut l, t) = linked_world();
    // Balance to balance; into and out of a row whose trustee does not
    // link; a transfer that waits and is taken: no head, no link.
    let theirs = Addr::escrow(DAVE, ALICE, PLAIN);
    let mut made = vec![
        seq_of(l.push(ALICE, &pay(t, own(ALICE), own(CAROL), 1))),
        seq_of(l.push(ALICE, &pay(t, own(ALICE), theirs, 5))),
        seq_of(l.push(ALICE, &pay(t, theirs, own(ALICE), 2))),
    ];
    let waits = seq_of(l.push(ALICE, &pay(t, own(ALICE), own(BOB), 3)));
    made.push(waits);
    made.push(seq_of(l.push(
        BOB,
        &pay(
            t,
            Addr::tagged(ALICE, BOB, kind::WAITING, waits),
            own(BOB),
            3,
        ),
    )));
    assert!(l.state.heads.is_empty(), "{:?}", l.state.heads);
    for seq in made {
        assert!(log::links(&l.state.log[&seq]).is_empty());
    }
    // (A pocket of CAROL's own under her linked kind has no other
    // account: no pair, no head.)
    let pocket = Addr::tagged(CAROL, CAROL, LINKED, 7);
    l.push(CAROL, &pay(t, own(CAROL), pocket, 1)).unwrap();
    assert!(l.state.heads.is_empty());
    l.check(t);
}

/// THE PAIRS OF A LINKED TRANSFER: the linked row's trustee with each
/// OTHER account of the transfer, and no pair of two accounts neither of
/// which is that trustee.
#[test]
fn a_move_within_one_trustee_is_on_the_chain_of_the_trustee_and_the_person() {
    let (mut l, t) = linked_world();
    let (hers, his) = (
        Addr::escrow(CAROL, ALICE, LINKED),
        Addr::escrow(CAROL, DAVE, LINKED),
    );
    l.push(ALICE, &pay(t, own(ALICE), hers, 50)).unwrap();
    // {ex, P} -> {ex, ex}: what CAROL holds for alice into CAROL's own
    // balance: the pair (alice, CAROL), once.
    let fee = seq_of(l.push(CAROL, &pay(t, hers, own(CAROL), 1)));
    assert_eq!(pairs_of(&l, fee), vec![(ALICE, CAROL)]);
    // {ex, P} -> {ex, Q}: three accounts: CAROL with each of the two
    // people, and NOT the two people with each other.
    let fill = seq_of(l.push(CAROL, &pay(t, hers, his, 7)));
    assert_eq!(pairs_of(&l, fill), vec![(ALICE, CAROL), (CAROL, DAVE)]);
    assert!(!l.state.heads.contains_key(&(ALICE, DAVE)));
    assert_eq!(chain(&l, ALICE, CAROL)[..2], [fill, fee]);
    assert_eq!(chain(&l, DAVE, CAROL), vec![fill]);
    // Into a row whose trustee does not link, out of one whose trustee
    // does: only the linking trustee's pairs.
    let out = seq_of(l.push(CAROL, &pay(t, hers, Addr::escrow(DAVE, BOB, PLAIN), 2)));
    assert_eq!(
        pairs_of(&l, out),
        vec![(ALICE, CAROL), (BOB, CAROL), (CAROL, DAVE)]
    );
    l.check(t);
}

#[test]
fn a_head_goes_with_the_record_it_points_at_and_a_walk_ends_at_the_first_missing_record() {
    const KEPT: u32 = 100;
    let (mut l, t) = linked_world();
    l.retention = KEPT;
    let start = 2_000_000_000;
    l.begin_block(start, 0);
    while l.push(BOB, &Action::CleanLog { n: 64 }).unwrap() != Done::Cleaned(0) {}
    let hers = Addr::escrow(CAROL, ALICE, LINKED);
    let old = seq_of(l.push(ALICE, &pay(t, own(ALICE), hers, 10)));
    l.begin_block(start + 50, 0);
    let mid = seq_of(l.push(ALICE, &pay(t, own(ALICE), hers, 10)));
    let new = seq_of(l.push(ALICE, &pay(t, own(ALICE), hers, 10)));
    assert_eq!(chain(&l, ALICE, CAROL), vec![new, mid, old]);
    // The oldest expires: the chain ends at the first missing record,
    // and the head (which points at the newest) stays.
    l.begin_block(start + KEPT, 0);
    assert_eq!(
        l.push(BOB, &Action::CleanLog { n: 64 }),
        Ok(Done::Cleaned(1))
    );
    assert_eq!(chain(&l, ALICE, CAROL), vec![new, mid]);
    assert_eq!(l.state.heads.get(&(ALICE, CAROL)), Some(&new));
    // (The record that named the expired one still names it.)
    assert_eq!(log::links(&l.state.log[&mid])[0].prev, old);
    // The rest expire: the head goes with the record it points at.
    l.begin_block(start + 50 + KEPT, 0);
    assert_eq!(
        l.push(BOB, &Action::CleanLog { n: 64 }),
        Ok(Done::Cleaned(2))
    );
    assert!(l.state.heads.is_empty(), "{:?}", l.state.heads);
    assert!(chain(&l, ALICE, CAROL).is_empty());
    // A new transfer of the pair starts a new chain.
    let again = seq_of(l.push(ALICE, &pay(t, own(ALICE), hers, 1)));
    assert_eq!(log::links(&l.state.log[&again])[0].prev, 0);
    assert_eq!(chain(&l, ALICE, CAROL), vec![again]);
}

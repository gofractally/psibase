//! WHO IS TOLD WHAT: the service's UI events, on a chain.
//!
//! Each action's events, what each says, and the EXACT accounts each is
//! sent to: an account is told only what its own next read of the query
//! service would have shown it. A favor by way of others stays as
//! private as its history is: one who passes it on is told the neighbour
//! before, the neighbour after and the two amounts, and nothing else of
//! it.
//!
//! An entry's number is its account's own: an event that is an entry of a
//! history (`Recorded`, `Returned`, `Invited`) is emitted once for each
//! account it is an entry for, to that account alone, with that account's
//! own number.
//!
//! These are a child of `contract_tests` for its fixture.
use super::*;
use favor_core::ui::{FavorUi, MAX_ACCOUNTS_ON_A_WAY, MAX_RECORDED_DATA};
use psio::pssz::BoundedString;

/// Who is sent an event (sorted), and what it says. Never "everybody"
/// but for `Ready`.
type Said = (Option<Vec<AccountNumber>>, FavorUi);

/// An event, the accounts it is sent to, and its data as it was emitted.
struct Raw {
    readers: Option<Vec<AccountNumber>>,
    event: FavorUi,
    data: Vec<u8>,
}

const NOTE: &str = "private coffee note";

fn readers(accounts: &[AccountNumber]) -> Option<Vec<AccountNumber>> {
    let mut accounts = accounts.to_vec();
    accounts.sort_by_key(|a| a.value);
    Some(accounts)
}
fn note(text: &str) -> BoundedString<256> {
    BoundedString(text.to_string())
}
/// Whether `data` holds this account's number anywhere (8 bytes,
/// little-endian, as an event packs one).
fn names(data: &[u8], account: AccountNumber) -> bool {
    data.windows(8).any(|w| w == account.value.to_le_bytes())
}
fn holds(data: &[u8], text: &str) -> bool {
    data.windows(text.len()).any(|w| w == text.as_bytes())
}

impl Fixture {
    /// The service's UI events since they were last taken, as emitted.
    fn raw(&self) -> Vec<Raw> {
        self.chain
            .take_events()
            .iter()
            .filter(|e| e.service == Wrapper::SERVICE)
            .map(|e| {
                assert_eq!(e.kind, 0, "favor emits UI events and no other");
                let event = unpack_event(&e.event).expect("a UI event");
                let mut readers = event.readers;
                if let Some(readers) = &mut readers {
                    assert!(
                        !readers.is_empty(),
                        "a UI event is never to nobody: it is kept nowhere"
                    );
                    readers.sort_by_key(|a| a.value);
                }
                Raw {
                    readers,
                    event: FavorUi::decode(event.r#type, &event.data).expect("a declared event"),
                    data: event.data,
                }
            })
            .collect()
    }
    /// The same: who is sent each, and what it says.
    fn said(&self) -> Vec<Said> {
        self.raw()
            .into_iter()
            .map(|raw| (raw.readers, raw.event))
            .collect()
    }
    fn receipt(&self, owner: AccountNumber, id: u64) -> Receipt {
        self.chain
            .open::<Receipt, Receipts>()
            .get_index_pk()
            .get(&(owner, id))
            .unwrap_or_else(|| panic!("no receipt {id} of {owner}"))
    }
    /// WHAT A `Recorded` SAYS IS WHAT ITS ACCOUNT'S HISTORY HAS: the
    /// receipt the account reads back through the query service, member
    /// for member. So the event tells its one reader nothing its next
    /// read would not, and nothing less.
    fn agrees_with_its_receipt(&self, raw: &Raw, payer: AccountNumber, payee: AccountNumber) {
        let FavorUi::Recorded {
            account,
            id,
            unit,
            time,
            from,
            received,
            to,
            sent,
            payer: said_payer,
            payee: said_payee,
            note,
            request: _,
        } = &raw.event
        else {
            panic!("{:?} is not a Recorded", raw.event)
        };
        assert_eq!(raw.readers, readers(&[*account]), "to its account alone");
        assert!(raw.data.len() <= MAX_RECORDED_DATA);
        let receipt = self.receipt(*account, *id);
        assert_eq!(
            (receipt.unit, receipt.time, receipt.received, receipt.sent),
            (*unit, *time, *received, *sent),
            "{account}"
        );
        assert_eq!(receipt.memo, note.0, "{account}");
        // The history names the other END to an end, and the neighbours
        // to one in between: so does the event, with the neighbour an
        // end's own tie moved with beside it.
        if *account == payer {
            assert_eq!(receipt.kind, Kind::ShownToYou.number());
            assert_eq!((receipt.incoming, receipt.outgoing), (None, Some(payee)));
            assert_eq!((*from, *said_payer, *said_payee), (None, None, Some(payee)));
            assert!(to.is_some());
        } else if *account == payee {
            assert_eq!(receipt.kind, Kind::ShownByYou.number());
            assert_eq!((receipt.incoming, receipt.outgoing), (Some(payer), None));
            assert_eq!((*to, *said_payer, *said_payee), (None, Some(payer), None));
            assert!(from.is_some());
        } else {
            assert_eq!(receipt.kind, Kind::PassedOn.number());
            assert_eq!((receipt.incoming, receipt.outgoing), (*from, *to));
            assert_eq!((*said_payer, *said_payee), (None, None));
            assert!(from.is_some() && to.is_some());
        }
    }
}

/// `set_line`: the two of the tie are told the tie WHOLE, as it stands
/// after the action, from the side of the one who set it. Nobody else.
#[test]
fn extending_good_will_tells_the_two_of_the_tie_the_tie_whole() {
    let f = Fixture::new();
    f.said();
    // A new tie: the other side is as the service begins one (nothing
    // extended, nothing kept, and nothing passed on: each side is its own
    // account's to set).
    f.ok(vec![Wrapper::pack_from(A).set_line(
        B,
        USD,
        5 * S,
        2_000,
        false,
    )]);
    assert_eq!(
        f.said(),
        [(
            readers(&[A, B]),
            FavorUi::Extended {
                by: A,
                to: B,
                unit: USD,
                by_limit: 5 * S,
                by_fee_ppm: 2_000,
                by_forwarding: false,
                to_limit: 0,
                to_fee_ppm: 0,
                to_forwarding: false,
                balance: 0,
            }
        )]
    );
    // The other sets its side: both sides, from its side.
    f.ok(vec![Wrapper::pack_from(B).set_line(
        A,
        USD,
        100 * S,
        30,
        true,
    )]);
    assert_eq!(
        f.said(),
        [(
            readers(&[A, B]),
            FavorUi::Extended {
                by: B,
                to: A,
                unit: USD,
                by_limit: 100 * S,
                by_fee_ppm: 30,
                by_forwarding: true,
                to_limit: 5 * S,
                to_fee_ppm: 2_000,
                to_forwarding: false,
                balance: 0,
            }
        )]
    );
    // With a favor on record (B has shown A 3): the standing is told
    // from the side of the one who set its side, to both.
    let q = f.preview(A, B, 3 * S, "tie-whole-01", None);
    f.ok(vec![q.action(A)]);
    f.said();
    f.ok(vec![Wrapper::pack_from(A).set_line(B, USD, S, 0, true)]);
    f.ok(vec![Wrapper::pack_from(B).set_line(A, USD, 2 * S, 0, true)]);
    let whole = |by, to, by_limit, to_limit, balance| {
        (
            readers(&[A, B]),
            FavorUi::Extended {
                by,
                to,
                unit: USD,
                by_limit,
                by_fee_ppm: 0,
                by_forwarding: true,
                to_limit,
                to_fee_ppm: if by == A { 30 } else { 0 },
                to_forwarding: true,
                balance,
            },
        )
    };
    assert_eq!(
        f.said(),
        [
            whole(A, B, S, 100 * S, -3 * S as i64),
            whole(B, A, 2 * S, S, 3 * S as i64),
        ]
    );
    // The same two in another unit are another tie, told as its own.
    f.ok(vec![Wrapper::pack_from(A).set_line(B, HOUR, 7, 0, true)]);
    let said = f.said();
    assert_eq!(said.len(), 1);
    assert!(
        matches!(
            said[0].1,
            FavorUi::Extended {
                unit: HOUR,
                by_limit: 7,
                to_limit: 0,
                balance: 0,
                ..
            }
        ),
        "{said:?}"
    );
}

/// `pay`, directly: each of the two is told its own part, alone, under
/// ITS OWN NUMBER (A has an entry already and B has none: the favor is
/// A's second entry and B's first).
#[test]
fn a_favor_recorded_directly_tells_each_of_the_two_its_own_part() {
    let f = Fixture::new();
    f.line(B, A, 100 * S, 0, true);
    f.line(C, A, 100 * S, 0, true);
    let q = f.preview(A, C, S, "direct-way-0", None);
    f.ok(vec![q.action(A)]);
    f.said();
    let q = f.preview(A, B, 3 * S, "direct-way-1", None);
    f.ok(vec![q.action(A)]);
    let raw = f.raw();
    assert_eq!(raw.len(), 2);
    let time = f.receipt(A, 2).time;
    assert_eq!(
        raw.iter()
            .map(|r| (r.readers.clone(), r.event.clone()))
            .collect::<Vec<_>>(),
        [
            (
                readers(&[A]),
                FavorUi::Recorded {
                    account: A,
                    id: 2,
                    unit: USD,
                    time,
                    from: None,
                    // (The favor's size, which A typed: no tie brought it.)
                    received: 3 * S,
                    to: Some(B),
                    sent: 3 * S,
                    payer: None,
                    payee: Some(B),
                    note: note(NOTE),
                    request: None,
                }
            ),
            (
                readers(&[B]),
                FavorUi::Recorded {
                    account: B,
                    id: 1,
                    unit: USD,
                    time,
                    from: Some(A),
                    received: 3 * S,
                    to: None,
                    sent: 0,
                    payer: Some(A),
                    payee: None,
                    note: note(NOTE),
                    request: None,
                }
            ),
        ]
    );
    for one in &raw {
        f.agrees_with_its_receipt(one, A, B);
    }
}

/// `pay` BY WAY OF OTHERS, THE LONGEST WAY THERE IS (seven steps, eight
/// accounts): exactly eight events, one to each account on the way and to
/// that account alone. One who passes the favor on is told the neighbour
/// before, the neighbour after and the two amounts: its event's data
/// names no other account of the way (not who began it, not who it is
/// for, no other step) and does not hold the note. An account that is
/// not on the way is sent nothing, and nothing is told to everybody.
#[test]
fn a_favor_by_way_of_others_tells_each_account_only_its_own_part() {
    let f = Fixture::new();
    let users = [
        A,
        B,
        C,
        D,
        account!("eve"),
        account!("frank"),
        account!("grace"),
        account!("heidi"),
        account!("ivan"),
    ];
    for user in &users[4..] {
        f.chain.new_account(*user).unwrap();
    }
    // Each extends the one before it good will, and keeps a hundredth of
    // what it passes on to the one after it: every amount on the way is
    // another, so a leg cannot be mistaken for another.
    for i in 1..users.len() {
        f.line(users[i], users[i - 1], 100 * S, 0, true);
    }
    for i in 1..users.len() - 1 {
        f.line(users[i], users[i + 1], 0, 10_000, true);
    }
    f.said();
    let (payer, payee, outsider) = (users[0], users[7], users[8]);
    let q = f.preview(payer, payee, S, "longest-way-1", None);
    assert!(q.fee > 0);
    f.ok(vec![q.action(payer)]);
    let raw = f.raw();

    // THE TOP: a way has at most seven steps, so one `pay` emits at most
    // eight events; this one, by the longest way, emits exactly eight.
    assert_eq!(MAX_ACCOUNTS_ON_A_WAY, 8);
    assert_eq!(raw.len(), MAX_ACCOUNTS_ON_A_WAY);

    // One to each account of the way, in the way's order, to it alone.
    for (i, one) in raw.iter().enumerate() {
        assert_eq!(one.readers, readers(&[users[i]]), "event {i}");
        f.agrees_with_its_receipt(one, payer, payee);
    }
    // Nobody off the way is sent anything, and nothing is told to everybody.
    assert!(raw
        .iter()
        .all(|one| one.readers.as_ref().is_some_and(|r| !r.contains(&outsider))));

    // What goes on from one is what reaches the next, and each one in
    // between keeps something: every amount on the way is another.
    let leg = |i: usize| match &raw[i].event {
        FavorUi::Recorded {
            from,
            received,
            to,
            sent,
            ..
        } => (*from, *received, *to, *sent),
        _ => unreachable!(),
    };
    // The one who recorded it is told the favor's size, which they typed,
    // beside what was put on their side: no tie brought it to them.
    assert_eq!(leg(0), (None, S, Some(users[1]), q.total));
    assert!(q.total > S, "those on the way keep a part");
    assert_eq!(leg(7), (Some(users[6]), S, None, 0));
    for i in 1..7 {
        let (from, received, to, sent) = leg(i);
        assert_eq!((from, to), (Some(users[i - 1]), Some(users[i + 1])));
        assert_eq!(
            received,
            leg(i - 1).3,
            "what reached {i} is what {} sent",
            i - 1
        );
        assert!(received > sent, "{i} keeps a part");
    }

    // ONE WHO PASSES IT ON IS TOLD NOTHING ELSE OF IT. Its event's bytes
    // name itself and its two neighbours and no other account of the
    // way, and hold neither the note nor the request.
    for i in 1..7 {
        let one = &raw[i];
        for (j, other) in users.iter().enumerate() {
            let near = j + 1 >= i && j <= i + 1;
            assert_eq!(
                names(&one.data, *other),
                near,
                "the event of {} (place {i}) and {other} (place {j})",
                users[i]
            );
        }
        assert!(!holds(&one.data, NOTE), "the note, to {}", users[i]);
        assert!(!holds(&one.data, "coffee"));
        match &one.event {
            FavorUi::Recorded {
                payer,
                payee,
                note,
                request,
                ..
            } => assert_eq!(
                (payer, payee, note.0.as_str(), request),
                (&None, &None, "", &None)
            ),
            _ => unreachable!(),
        }
    }
    // The two ends are told the other end and the note, and nothing of
    // the way but their own neighbour.
    for (i, told) in [(0, [0, 1, 7]), (7, [7, 6, 0])] {
        let one = &raw[i];
        assert!(holds(&one.data, NOTE));
        for (j, other) in users.iter().enumerate() {
            assert_eq!(
                names(&one.data, *other),
                told.contains(&j),
                "end {i} and place {j}"
            );
        }
    }
}

/// A request and the receiving setting are their owner's alone; the
/// request a favor used up is told to the one it was for, and not to
/// the one who recorded the favor.
#[test]
fn a_request_and_the_receiving_setting_are_told_to_their_owner_alone() {
    let f = Fixture::new();
    f.line(B, A, 100 * S, 0, true);
    f.said();

    f.ok(vec![Wrapper::pack_from(B).set_receiving(true)]);
    assert_eq!(
        f.said(),
        [(
            readers(&[B]),
            FavorUi::Receiving {
                account: B,
                request_only: true
            }
        )]
    );

    let expires = f.time() + 600;
    let secret = [9u8; 32];
    let name = crypto::secret_hash(&secret);
    f.said();
    f.ok(vec![Wrapper::pack_from(B).create_request(
        name,
        USD,
        2 * S,
        expires,
        Some(A),
    )]);
    assert_eq!(
        f.said(),
        [(
            readers(&[B]),
            FavorUi::Asked {
                account: B,
                request: name,
                unit: USD,
                amount: 2 * S,
                expires_at: expires,
                payer: Some(A),
            }
        )]
    );

    // The favor recorded against it: the one it was for is told the
    // request it used up; the one who recorded it is not (they hold its
    // secret, and the request is not theirs).
    let q = f.preview(A, B, 2 * S, "against-req-1", Some(&secret));
    f.said();
    f.ok(vec![q.action(A)]);
    let said = f.said();
    assert_eq!(said.len(), 2);
    let request_of = |one: &Said| match &one.1 {
        FavorUi::Recorded {
            account, request, ..
        } => (*account, *request),
        other => panic!("{other:?}"),
    };
    assert_eq!(request_of(&said[0]), (A, None));
    assert_eq!(request_of(&said[1]), (B, Some(name)));
    assert_eq!(said[0].0, readers(&[A]));
    assert_eq!(said[1].0, readers(&[B]));

    // Another, withdrawn.
    let name = crypto::secret_hash(&[10u8; 32]);
    f.ok(vec![Wrapper::pack_from(B).create_request(
        name,
        USD,
        0,
        f.time() + 600,
        None,
    )]);
    f.said();
    f.ok(vec![Wrapper::pack_from(B).revoke_request(name)]);
    assert_eq!(
        f.said(),
        [(
            readers(&[B]),
            FavorUi::Withdrawn {
                account: B,
                request: name
            }
        )]
    );
}

/// `settle`: each of the two of the tie is told what was returned, by
/// whom, to whom, as the entry of ITS OWN history under its own number:
/// one event for each, to that account alone. Nobody else.
#[test]
fn a_favor_returned_tells_each_of_the_two_its_own_entry() {
    let f = Fixture::new();
    f.line(B, A, 100 * S, 0, true);
    // (A has one entry more than B: the two numbers of the return differ.)
    f.line(C, A, 100 * S, 0, true);
    let q = f.preview(A, C, S, "another-entry", None);
    f.ok(vec![q.action(A)]);
    let q = f.preview(A, B, 3 * S, "to-be-returned", None);
    f.ok(vec![q.action(A)]);
    f.said();
    // B has shown A 3; B records that A returned 1.
    let trace = f.push(vec![Wrapper::pack_from(B).settle(
        A,
        USD,
        S,
        refer("returned-001"),
    )]);
    trace.ok().unwrap();
    let said = f.said();
    assert_eq!(said.len(), 2, "{said:?}");
    // B's second entry (the favor it showed, and this), A's third.
    let time = f.receipt(B, 2).time;
    let entry = |account, id| FavorUi::Returned {
        account,
        id,
        unit: USD,
        time,
        by: A,
        to: B,
        amount: S,
    };
    assert_eq!(
        said,
        [(readers(&[B]), entry(B, 2)), (readers(&[A]), entry(A, 3)),]
    );
    // Each one's entry is under the number its own event says.
    assert_eq!(f.receipt(B, 2).kind, Kind::ReturnRecorded.number());
    assert_eq!(f.receipt(A, 3).kind, Kind::Returned.number());
    assert_eq!(f.receipt(A, 3).time, time);
    assert_eq!(f.in_favor(B, A), 2 * S as i64);
}

/// `invite_favor`: the newcomer and the inviter are told the new tie
/// whole, as the invite left it (the inviter's side passes favors on, the
/// newcomer's is the newcomer's to set); and then each is told the entry
/// of ITS OWN history, under its own number, in an event of its own. The
/// entry moves nothing. Nobody else is told anything.
#[test]
fn an_invites_favor_tells_the_two_the_tie_and_each_its_own_entry() {
    for (newcomer, inviter) in [(D, A), (A, D)] {
        let f = Fixture::with_invite();
        // (The inviter has an entry already: the invite's favor is its
        // second, and the newcomer's first.)
        f.line(B, inviter, 100 * S, 0, true);
        let q = f.preview(inviter, B, S, "before-invite", None);
        f.ok(vec![q.action(inviter)]);
        f.said();
        f.ok(vec![f.invite_favor(newcomer, inviter, INVITED)]);
        let said = f.said();
        assert_eq!(said.len(), 3, "{said:?}");
        let time = f.receipt(newcomer, 1).time;
        let entry = |account, id| FavorUi::Invited {
            account,
            id,
            unit: PSI,
            time,
            newcomer,
            inviter,
            amount: INVITED,
        };
        assert_eq!(
            said,
            [
                (
                    readers(&[newcomer, inviter]),
                    FavorUi::Extended {
                        by: inviter,
                        to: newcomer,
                        unit: PSI,
                        by_limit: INVITED,
                        by_fee_ppm: 0,
                        by_forwarding: true,
                        to_limit: 0,
                        to_fee_ppm: 0,
                        to_forwarding: false,
                        balance: INVITED as i64,
                    }
                ),
                (readers(&[newcomer]), entry(newcomer, 1)),
                (readers(&[inviter]), entry(inviter, 2)),
            ]
        );
        // What the tie's event says is the stored tie.
        assert_eq!(f.in_favor_of(inviter, newcomer), INVITED as i64);
        assert_eq!(f.limit_psi(inviter, newcomer), INVITED);
        assert_eq!(f.limit_psi(newcomer, inviter), 0);
        // Each one's entry is under the number its own event says. An
        // invite's favor is told by its kind: it carries no note.
        assert_eq!(f.receipt(newcomer, 1).kind, Kind::InviteShownToYou.number());
        assert_eq!(f.receipt(inviter, 2).kind, Kind::InviteShownByYou.number());
        assert_eq!(f.receipt(inviter, 2).time, time);
        assert_eq!(f.receipt(inviter, 2).memo, "");
    }
}

/// `Ready` is told to everybody ONCE in a chain's life: the first key
/// says it, and no later one says anything. It is the only event that is
/// ever told to everybody.
#[test]
fn ready_is_told_to_everybody_by_the_first_key_and_never_again() {
    let f = Fixture::with_key(false);
    assert!(f.said().is_empty(), "nothing before the first key");
    f.ok(vec![
        Wrapper::pack_from(Wrapper::SERVICE).rotate_key(bytes(&[1; 32]))
    ]);
    assert_eq!(f.said(), [(None, FavorUi::Ready {})]);
    for n in 2..5u8 {
        f.ok(vec![
            Wrapper::pack_from(Wrapper::SERVICE).rotate_key(bytes(&[n; 32]))
        ]);
        assert!(f.said().is_empty(), "key {n} says nothing");
    }
    // Everything else there is to do, and nothing of it is to everybody.
    f.line(B, A, 100 * S, 0, true);
    f.line(C, B, 100 * S, 0, true);
    // (B passes favors on toward C: its own side of that tie to set.)
    f.line(B, C, 0, 0, true);
    let q = f.preview(A, C, S, "not-public-01", None);
    f.ok(vec![q.action(A)]);
    f.ok(vec![Wrapper::pack_from(C).settle(
        B,
        USD,
        S,
        refer("not-public-02"),
    )]);
    f.ok(vec![Wrapper::pack_from(A).set_receiving(true)]);
    let said = f.said();
    assert_eq!(said.len(), 3 + 3 + 2 + 1, "{said:?}");
    assert!(said.iter().all(|(readers, _)| readers.is_some()));
}

/// NO ACTION EMITS MORE THAN ITS TOP, AND A REFUSED ONE EMITS NOTHING.
/// One event an action; `settle` two (the entry of each of the two);
/// `invite_favor` three (the tie, and the entry of each of the two);
/// `pay` one for each account on the way (the longest way is tested
/// above). What a refused transaction would have said is not said.
#[test]
fn an_action_emits_no_more_than_its_top_and_a_refused_one_nothing() {
    let f = Fixture::with_invite();
    f.said();
    let count = |actions: Vec<Action>| {
        f.ok(actions);
        f.said().len()
    };
    assert_eq!(
        count(vec![Wrapper::pack_from(B).set_line(
            A,
            USD,
            100 * S,
            0,
            true
        )]),
        1
    );
    assert_eq!(count(vec![Wrapper::pack_from(A).set_receiving(false)]), 1);
    let hash = crypto::secret_hash(&[3u8; 32]);
    let expires = f.time() + 600;
    f.said();
    assert_eq!(
        count(vec![
            Wrapper::pack_from(A).create_request(hash, USD, 0, expires, None)
        ]),
        1
    );
    assert_eq!(count(vec![Wrapper::pack_from(A).revoke_request(hash)]), 1);
    let q = f.preview(A, B, 2 * S, "one-event-01", None);
    f.said();
    assert_eq!(count(vec![q.action(A)]), 2);
    assert_eq!(
        count(vec![Wrapper::pack_from(B).settle(
            A,
            USD,
            S,
            refer("one-event-02")
        )]),
        2
    );
    assert_eq!(count(vec![f.invite_favor(D, C, INVITED)]), 3);

    // Refused: the same reference again; a return of more than was
    // shown; an invite's favor for an account that has a tie. Nothing
    // is said of any of them.
    f.reject(
        vec![q.action(A)],
        "This payment reference has already been used",
    );
    f.reject(
        vec![Wrapper::pack_from(B).settle(A, USD, 50 * S, refer("one-event-03"))],
        RETURN_TOO_MUCH,
    );
    f.reject(
        vec![f.invite_favor(D, A, INVITED)],
        "An invite's favor is recorded for a new account only",
    );
    assert!(f.said().is_empty());
}

/// THE CLIENT PLUGIN'S FOLD, HELD TO THE CHAIN. What the plugin holds for
/// an account (`client-plugin/src/held.rs`, compiled here from its
/// source) is read from the query service once; then, action after
/// action, it is given the events the service really emitted to that
/// account and nothing else. After every action, for every account, it
/// is what a fresh read of the query service gives: the ties, the
/// settings, the requests and the history. So a live query answered
/// from what is held says what the same question asked of the node would.
///
/// THE ENTRY NUMBERS TOO. The fold adds what moved by the account's own
/// entry number: the event of the next entry is folded, and a gap marks
/// the part as to be read. That is right only if EVERY entry that takes a
/// number for an account is said to that account in an event the fold
/// sees. Here that is held on the real service: after every action the
/// number the fold has reached is the `newestEntry` the query service
/// answers, for the ties and for the history, and no part was marked.
mod replay {
    use super::*;
    use crate::answers;
    use crate::held::{self, Brought, State};

    /// What the query service answers `user` now, as the plugin holds it
    /// after reading every part whole.
    fn read(f: &Fixture, user: AccountNumber, block: u32) -> State {
        let page = psibase_client_plugin::Page::first(50);
        let fields = [
            // (The account's newest entry, in the same answer.)
            answers::NEWEST_ENTRY.to_string(),
            answers::people(&page),
            "settings { requestOnly routingReady }".to_string(),
            answers::requests(&page),
            answers::history(&page),
        ]
        .join(" ");
        let data = answers::data(
            &serde_json::to_vec(&f.query(Some(user), &answers::query(&fields))).unwrap(),
        )
        .unwrap();
        let (ties, requests, history) = (
            answers::people_of(&data, 0).unwrap(),
            answers::requests_of(&data, 0).unwrap(),
            answers::history_of(&data, 0).unwrap(),
        );
        let entry = answers::the_newest_entry(&data).expect("the newest entry's number");
        let mut names = Vec::new();
        let mut state = State {
            user: Some(user),
            ..State::default()
        };
        state.take(
            vec![
                Brought::Ties {
                    rows: ties
                        .edges
                        .iter()
                        .map(|edge| held::tie_held(&edge.node, block, entry, &mut names))
                        .collect::<Result<_, _>>()
                        .expect("ties with accounts"),
                    more: ties.page_info.has_next_page,
                    entry,
                },
                Brought::Settings {
                    request_only: data["settings"]["requestOnly"].as_bool().unwrap(),
                    ready: data["settings"]["routingReady"].as_bool().unwrap(),
                },
                Brought::Requests {
                    rows: requests
                        .edges
                        .iter()
                        .map(|edge| held::request_held(&edge.node, &mut names))
                        .collect::<Result<_, _>>()
                        .expect("requests for accounts, or for nobody in particular"),
                    more: requests.page_info.has_next_page,
                    // (The chain's time is nothing the fold keeps, and no
                    // event says it: it is not asked for or compared here.)
                    time: 0,
                },
                Brought::History {
                    rows: history
                        .edges
                        .iter()
                        .map(|edge| held::entry_held(&edge.node, &mut names))
                        .collect::<Result<_, _>>()
                        .expect("entries of Favor's kinds"),
                    more: history.page_info.has_next_page,
                    before: history.page_info.end_cursor.clone(),
                    entry,
                },
            ],
            (block, block),
        );
        state
    }

    /// What a query is answered from, without the blocks it is as of;
    /// and the entry number the ties and the history are as of, with
    /// whether any part was marked as to be read. (A tie's own entry is
    /// left out: a fresh read has every tie as of the newest entry, the
    /// fold has each as of the last entry that moved it.)
    fn shown(state: &State) -> String {
        let ties: Vec<_> = state
            .ties
            .iter()
            .map(|(key, tie)| {
                (
                    *key,
                    held::Tie {
                        events_from: 0,
                        entry: 0,
                        ..*tie
                    },
                )
            })
            .collect();
        let as_of = |part: held::Part| state.meta[part as usize].entry;
        let marked: Vec<held::Part> = held::PARTS
            .into_iter()
            .filter(|part| state.needs_whole(*part))
            .collect();
        format!(
            "ties {ties:?} more {}\nsettings {} {}\nrequests {:?} more {}\nhistory {:?} more {}\nas of entry {} (ties) {} (history), to be read {marked:?}",
            state.ties_more,
            state.request_only,
            state.ready,
            state.requests,
            state.requests_more,
            state.history,
            state.history_more,
            as_of(held::Part::Ties),
            as_of(held::Part::History),
        )
    }

    #[test]
    fn what_the_plugin_makes_of_the_events_is_what_the_query_service_answers() {
        let f = Fixture::with_invite();
        let users = [A, B, C, D];
        let mut block = 1;
        let mut held: Vec<State> = users.iter().map(|user| read(&f, *user, block)).collect();
        f.said();
        let mut steps = 0;
        let mut step = |what: &str, held: &mut Vec<State>| {
            block += 1;
            steps += 1;
            let raw = f.raw();
            assert!(!raw.is_empty(), "{what} emitted nothing");
            for one in &raw {
                for (user, state) in users.iter().zip(held.iter_mut()) {
                    // Sent to this account, or to everybody.
                    if one.readers.as_ref().is_none_or(|to| to.contains(user)) {
                        state.hears(&one.event, block);
                    }
                }
            }
            for (user, state) in users.iter().zip(held.iter()) {
                assert_eq!(
                    shown(state),
                    shown(&read(&f, *user, block)),
                    "{user} after {what}"
                );
            }
        };
        // An invite's favor: a tie in PSI between a and d, and its entry.
        f.ok(vec![f.invite_favor(D, A, INVITED)]);
        step("an invite's favor", &mut held);
        // Good will along a way from a to d; b and c keep a hundredth.
        for (by, to, limit, fee) in [
            (B, A, 100 * S, 0),
            (C, B, 100 * S, 0),
            (D, C, 100 * S, 0),
            (B, C, 0, 10_000),
            (C, D, 0, 10_000),
        ] {
            f.line(by, to, limit, fee, true);
            step("good will extended", &mut held);
        }
        // A favor recorded directly, and one by way of two others.
        let q = f.preview(A, B, S, "replay-direct-1", None);
        f.ok(vec![q.action(A)]);
        step("a favor recorded directly", &mut held);
        let q = f.preview(A, D, 2 * S, "replay-by-way-1", None);
        assert!(q.fee > 0);
        f.ok(vec![q.action(A)]);
        step("a favor by way of others", &mut held);
        // The receiving setting, both ways.
        for only in [true, false] {
            f.ok(vec![Wrapper::pack_from(C).set_receiving(only)]);
            step("the receiving setting", &mut held);
        }
        // A request, a favor recorded against it, and one withdrawn.
        let secret = f.request(D, 7, S, Some(A), 3600);
        step("a request made", &mut held);
        let q = f.preview(A, D, S, "replay-request-1", Some(&secret));
        f.ok(vec![q.action(A)]);
        step("a favor recorded against a request", &mut held);
        let secret = f.request(C, 8, S, None, 3600);
        step("another request made", &mut held);
        f.ok(vec![
            Wrapper::pack_from(C).revoke_request(crypto::secret_hash(&secret))
        ]);
        step("a request withdrawn", &mut held);
        // A favor returned.
        f.ok(vec![Wrapper::pack_from(B).settle(
            A,
            USD,
            S / 2,
            refer("replay-return-1"),
        )]);
        step("a favor returned", &mut held);
        // The request that was used and the one that was withdrawn are
        // held by nobody: the chain deleted them, and so did the fold.
        assert!(held.iter().all(|state| state.requests.is_empty()));
        // One that stays.
        f.request(D, 9, S, None, 3600);
        step("a request that stays", &mut held);
        assert_eq!(steps, 16);
        // All of it was there to compare: every account has a tie and an
        // entry, and one has a request.
        for state in &held {
            assert!(!state.ties.is_empty() && !state.history.is_empty());
        }
        assert_eq!(held[3].requests.len(), 1);
        // Each account's entries are numbered for itself, with no gap:
        // the newest is as many as it has, and it is the number the fold
        // has reached for the ties and for the history, by the events
        // alone (nothing was read since the first read).
        for state in &held {
            assert_eq!(state.history[0].id, state.history.len() as u64);
            for part in [held::Part::Ties, held::Part::History] {
                assert_eq!(state.meta[part as usize].entry, state.history[0].id);
            }
        }
        // A fault in the fold is seen: one event left out, and the two differ.
        let mut lame = read(&f, B, block);
        f.ok(vec![Wrapper::pack_from(B).settle(
            A,
            USD,
            S / 4,
            refer("replay-return-2"),
        )]);
        f.raw();
        assert_ne!(shown(&lame), shown(&read(&f, B, block + 1)));
        lame.hears(&FavorUi::Ready {}, block + 1);
        assert_ne!(shown(&lame), shown(&read(&f, B, block + 1)));
    }
}

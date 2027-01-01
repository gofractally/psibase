//! A change of an account's owner on a tester chain: the request
//! (`accounts::changeOwner`), the new key's own word (`acceptOwner`), the
//! owner's second thought (`cancelRequest`) and what puts the change in
//! force (`settle`), with the reads `requestsOf` and `recoveryOf`. Each
//! test names the fault of the implementation it is there to catch.
//!
//! The words are those of `owner.rs`: an account's MANAGER is its auth
//! service with the keys it holds for the account; its OWNER is the key
//! the accounts service keeps for it.

use super::owner::{
    as_owner, holders_of, module_of, no_claim, owned_by, owner_key, owner_of, returned_inside,
    take_owner, NOT_A_CHECKER,
};
use super::*;
use psibase::services::accounts::{
    Owner, Recovery, Request, OWNER_CHANGED, REQUEST_CANCELLED, REQUEST_OWNER_CHANGE,
    REQUEST_SETTLED,
};
use psibase::services::setcode;

pub(super) const DAY: i64 = 24 * 60 * 60;
/// How long a change of owner waits (`Recovery::changeDelay`).
const WAIT: i64 = 7 * DAY;

/// What `acceptOwner` is refused with where the key the request names did
/// not sign the transaction.
const NOT_SIGNED: &str = "the key that request names is not among the claims of the transaction";
/// What `acceptOwner` is refused with anywhere but in a transaction's own
/// list of actions.
const NOT_CALLED: &str = "acceptOwner is an action of a transaction itself";

/// What `action` is refused with, sent as `account` any other way than
/// through its owner's entry.
pub(super) fn the_owners(action: &str, account: AccountNumber) -> String {
    format!("{action} is done by the owner of {account}")
}

pub(super) fn no_request(account: AccountNumber, id: u32) -> String {
    format!("{account} has no request {id}")
}

/// The time of the block that is being built: the time the last `push`
/// ran at.
pub(super) fn time_now(chain: &Chain) -> i64 {
    let status = chain
        .kv_get::<StatusRow, _>(StatusRow::DB, &status_key())
        .unwrap()
        .expect("the chain has a status");
    i64::from(status.current.time.ticks())
}

/// Moves the chain on so that the next `push` runs at `time` (a `push`
/// starts a block one second on).
pub(super) fn next_push_at(chain: &Chain, time: i64) {
    chain.start_block_at(psibase::block_time_from_seconds(time - 1).unwrap());
}

/// Alice, bob, carol and dave under `auth-sig` with their keys, and the
/// key that is alice's owner.
pub(super) fn alice_and_her_owner(chain: &Chain) -> ([SigningKey; 4], SigningKey) {
    let keys = four_keyed(chain);
    let owner = owner_key();
    take_owner(chain, ALICE, &keys[0], &owner);
    (keys, owner)
}

/// `account` asks for `to` as its owner.
pub(super) fn change(chain: &Chain, account: AccountNumber, to: &SigningKey) -> Action {
    accounts::Wrapper::pack_from(account).changeOwner(Owner::Key(claim(chain, to)))
}

pub(super) fn accept(by: AccountNumber, account: AccountNumber, id: u32) -> Action {
    accounts::Wrapper::pack_from(by).acceptOwner(account, id)
}

pub(super) fn cancel(account: AccountNumber, id: u32) -> Action {
    accounts::Wrapper::pack_from(account).cancelRequest(id)
}

/// Somebody who is nothing to `account` settles its request.
pub(super) fn settle(account: AccountNumber, id: u32) -> Action {
    accounts::Wrapper::pack_from(ASKER).settle(account, id)
}

pub(super) fn requests_of(chain: &Chain, account: AccountNumber) -> Vec<Request> {
    accounts::Wrapper::push_from(chain, ASKER)
        .requestsOf(account)
        .get()
        .unwrap()
}

/// The request `id` of `account` for `to`, as it is read.
pub(super) fn request(
    chain: &Chain,
    account: AccountNumber,
    id: u32,
    to: &SigningKey,
    due: i64,
    accepted: bool,
) -> Request {
    Request {
        account,
        id,
        kind: REQUEST_OWNER_CHANGE,
        newOwner: Owner::Key(claim(chain, to)),
        due: psibase::block_time_from_seconds(due).unwrap(),
        accepted,
        heldAt: None,
    }
}

/// The owner of `account` asks for `to`, which signs with it or does not:
/// the request's number and its due time.
pub(super) fn asked_for(
    chain: &Chain,
    account: AccountNumber,
    owner: &SigningKey,
    to: &SigningKey,
    signs: bool,
) -> (u32, i64) {
    let keys = if signs { vec![owner, to] } else { vec![owner] };
    let trace = push(chain, vec![as_owner(change(chain, account, to))], &keys);
    let id = psio::from_pssz::<u32>(&returned_inside(&trace, 0)).unwrap();
    (id, time_now(chain) + WAIT)
}

/// What the accounts service tells of an owner and of its requests.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Told {
    /// `ownerChanged`: the account, its `ownerSequence`, its owner, the
    /// cause.
    Owner(AccountNumber, u64, Option<Owner>, u8),
    /// `requestMade`: the account, the request, its kind, its due time.
    Made(AccountNumber, u32, u8, i64),
    /// `requestAccepted`
    Accepted(AccountNumber, u32),
    /// `requestEnded`: the account, the request, how.
    Ended(AccountNumber, u32, u8),
    /// `ownerFroze`
    Froze(AccountNumber),
}

/// WHAT THE ACCOUNTS SERVICE TOLD OF OWNERS, REQUESTS AND AN OWNER'S
/// FREEZE since the last call, in the order it told it: what it stored
/// (the history events, which name no reader) and what it sent, each with
/// who it was sent to (the UI events, bits 4 to 8).
pub(super) fn told(chain: &Chain) -> (Vec<Told>, Vec<(Told, Vec<u64>)>) {
    use accounts::psio_history_events::args::{
        ownerChanged, ownerFroze, requestAccepted, requestEnded, requestMade,
    };
    const NAMES: [&str; 5] = [
        "ownerChanged",
        "requestMade",
        "requestAccepted",
        "requestEnded",
        "ownerFroze",
    ];
    chain.finish_block();
    let (mut stored, mut sent) = (Vec::new(), Vec::new());
    for e in chain.take_events() {
        if e.service != accounts::SERVICE {
            continue;
        }
        let (audience, body) = event_wire::unpack(&e.event).expect("a packed event");
        let (_, bit, data) = event_wire::unpack_body(body).expect("an event body");
        let history = e.kind == event_wire::Kind::History as u32;
        let (which, arguments) = if history {
            let named = NAMES
                .iter()
                .position(|name| data.starts_with(&MethodNumber::from(*name).value.to_le_bytes()));
            match named {
                Some(which) => (which, &data[8..]),
                None => continue,
            }
        } else {
            match bit {
                4..=8 => (bit as usize - 4, data),
                _ => continue,
            }
        };
        let event = match which {
            0 => {
                let e: ownerChanged = psio::from_pssz(arguments).expect("the event's arguments");
                Told::Owner(e.account, e.ownerSequence, e.owner, e.cause)
            }
            1 => {
                let e: requestMade = psio::from_pssz(arguments).expect("the event's arguments");
                Told::Made(e.account, e.id, e.kind, i64::from(e.due.ticks()))
            }
            2 => {
                let e: requestAccepted = psio::from_pssz(arguments).expect("the event's arguments");
                Told::Accepted(e.account, e.id)
            }
            3 => {
                let e: requestEnded = psio::from_pssz(arguments).expect("the event's arguments");
                Told::Ended(e.account, e.id, e.how)
            }
            _ => {
                let e: ownerFroze = psio::from_pssz(arguments).expect("the event's arguments");
                Told::Froze(e.account)
            }
        };
        let event_wire::Audience::Accounts(readers) = audience else {
            panic!("an owner, a request or a freeze told to everybody")
        };
        if history {
            assert_eq!(readers, Vec::<u64>::new());
            stored.push(event);
        } else {
            sent.push((event, readers));
        }
    }
    (stored, sent)
}

/// Each of `events` stored once and sent once, to its account alone.
pub(super) fn each_once(events: &[Told]) -> (Vec<Told>, Vec<(Told, Vec<u64>)>) {
    let reader = |event: &Told| match event {
        Told::Owner(account, ..)
        | Told::Made(account, ..)
        | Told::Accepted(account, ..)
        | Told::Ended(account, ..)
        | Told::Froze(account) => vec![account.value],
    };
    let sent = events.iter().map(|event| (event.clone(), reader(event)));
    (events.to_vec(), sent.collect())
}

// A CHANGE OF OWNER WAITS, AND THEN SOMEBODY SETTLES IT. The owners of
// alice and of bob each ask for another key, in a transaction that key
// signs too. From then on the request is there to read, due seven days
// on (`recoveryOf`), and nothing of the account has changed: its owner is
// who it was, and acts. `settle` is refused at once and one second before
// the due time, and taken at the due time, from anybody. And no time
// passing settles anything: past her due time alice's owner is still who
// it was, until somebody sends `settle`. Then the new key is the owner,
// the old one is not, and the request is no more. FAULT: the change is in
// force at once or before its time (whoever holds an owner's key for a
// moment has the account for good, with no week in which the owner sees
// the request and cancels it); or it is in force by the clock alone, with
// nothing written (who the owner is would depend on when it is read).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn an_owner_change_waits_for_its_due_time_and_a_settle(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([_, b, ..], alices) = alice_and_her_owner(&chain);
    let bobs = key(8);
    take_owner(&chain, BOB, &b, &bobs);
    let (alices_next, bobs_next) = (key(5), key(6));
    assert_eq!(
        accounts::Wrapper::push_from(&chain, ASKER)
            .recoveryOf(ALICE)
            .get()?,
        Recovery {
            account: ALICE,
            partner: None,
            changeDelay: WAIT as u32,
            noticeDelay: (30 * DAY) as u32,
            frozenNoticeDelay: (90 * DAY) as u32,
            frozen: false,
        }
    );
    assert_eq!(requests_of(&chain, ALICE), vec![]);

    let (id, alices_due) = asked_for(&chain, ALICE, &alices, &alices_next, true);
    assert_eq!(id, 1);
    let (id, bobs_due) = asked_for(&chain, BOB, &bobs, &bobs_next, true);
    assert_eq!(id, 1);
    assert_eq!(
        requests_of(&chain, ALICE),
        vec![request(&chain, ALICE, 1, &alices_next, alices_due, true)]
    );
    assert_eq!(
        requests_of(&chain, BOB),
        vec![request(&chain, BOB, 1, &bobs_next, bobs_due, true)]
    );

    // NOTHING OF THE ACCOUNT HAS CHANGED.
    assert_eq!(owner_of(&chain, ALICE), owned_by(&chain, &alices, 1));
    ok(push(&chain, vec![as_owner(mint(ALICE, 901))], &[&alices]));
    refused(
        push(&chain, vec![as_owner(mint(ALICE, 902))], &[&alices_next]),
        &no_claim(ALICE),
    );

    // BEFORE ITS TIME, AND AT IT.
    let not_due = "request 1 of bob is not due yet";
    refused(push(&chain, vec![settle(BOB, 1)], &[]), not_due);
    next_push_at(&chain, bobs_due - 1);
    refused(push(&chain, vec![settle(BOB, 1)], &[]), not_due);
    ok(push(&chain, vec![settle(BOB, 1)], &[]));
    assert_eq!(time_now(&chain), bobs_due);
    assert_eq!(owner_of(&chain, BOB), owned_by(&chain, &bobs_next, 2));

    // THE CLOCK ALONE SETTLES NOTHING: alice's due time has passed too.
    assert!(time_now(&chain) > alices_due);
    assert_eq!(owner_of(&chain, ALICE), owned_by(&chain, &alices, 1));
    refused(
        push(&chain, vec![as_owner(mint(ALICE, 902))], &[&alices_next]),
        &no_claim(ALICE),
    );
    ok(push(&chain, vec![as_owner(mint(ALICE, 902))], &[&alices]));
    ok(push(&chain, vec![settle(ALICE, 1)], &[]));

    // THE NEW KEY IS THE OWNER AND THE OLD ONE IS NOT.
    assert_eq!(owner_of(&chain, ALICE), owned_by(&chain, &alices_next, 2));
    refused(
        push(&chain, vec![as_owner(mint(ALICE, 903))], &[&alices]),
        &no_claim(ALICE),
    );
    ok(push(
        &chain,
        vec![as_owner(mint(ALICE, 903))],
        &[&alices_next],
    ));
    assert_eq!(issuer_of(&chain, 903), Some(ALICE));
    assert_eq!(requests_of(&chain, ALICE), vec![]);
    refused(
        push(&chain, vec![settle(ALICE, 1)], &[]),
        &no_request(ALICE, 1),
    );
    Ok(())
}

// A KEY THAT DID NOT SIGN IS NOT MADE AN OWNER. Alice's owner names a key
// that does not sign the request: the request stands, not accepted, and
// past its due time `settle` is refused. The key accepts by signing a
// transaction that holds `acceptOwner` for the request, which anybody
// sends; no signature, or another key's, accepts nothing. Then it is
// settled. FAULT: a key becomes an owner with no signature of its own (a
// key mistyped, or one nobody holds, and the account has an owner that
// never signs; the key before it is the owner no more, so nobody takes
// the account back).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_key_that_did_not_sign_is_not_made_owner(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (_, owner) = alice_and_her_owner(&chain);
    let (next, other) = (key(5), key(6));
    let (id, due) = asked_for(&chain, ALICE, &owner, &next, false);
    let standing = |accepted| vec![request(&chain, ALICE, id, &next, due, accepted)];
    assert_eq!(requests_of(&chain, ALICE), standing(false));

    for keys in [vec![], vec![&other], vec![&owner]] {
        refused(
            push(&chain, vec![accept(ASKER, ALICE, id)], &keys),
            NOT_SIGNED,
        );
    }
    assert_eq!(requests_of(&chain, ALICE), standing(false));

    next_push_at(&chain, due);
    refused(
        push(&chain, vec![settle(ALICE, id)], &[]),
        "the key that request 1 of alice names has not accepted it",
    );
    assert_eq!(owner_of(&chain, ALICE), owned_by(&chain, &owner, 1));

    // The request, and the account, are the ones it names.
    for (account, id) in [(ALICE, 2), (BOB, 1), (account!("nobody-here"), 1)] {
        refused(
            push(&chain, vec![accept(ASKER, account, id)], &[&next]),
            &no_request(account, id),
        );
    }

    ok(push(
        &chain,
        vec![accept(ASKER, ALICE, id)],
        &[&other, &next],
    ));
    assert_eq!(requests_of(&chain, ALICE), standing(true));
    ok(push(&chain, vec![settle(ALICE, id)], &[]));
    assert_eq!(owner_of(&chain, ALICE), owned_by(&chain, &next, 2));
    Ok(())
}

// NO SERVICE ACCEPTS FOR A KEY. `acceptOwner` counts the key's signature
// on the transaction, and that signature stands behind every action of
// the transaction and whatever those call. So the acceptance is taken
// only as an action the transaction itself lists, plainly or as the
// action of an owner's entry: called by a service, directly or through
// `runAs`, it is refused though the key signed. FAULT: a service the
// key's holder calls for something else accepts an account for the key
// (its holder is made the owner of an account it never agreed to take,
// by whoever asked for the change and got it to sign anything).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn no_service_accepts_for_a_key(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let ([_, b, ..], owner) = alice_and_her_owner(&chain);
    let bobs = key(8);
    take_owner(&chain, BOB, &b, &bobs);
    let next = key(5);
    let (id, due) = asked_for(&chain, ALICE, &owner, &next, false);
    let by_a_service = |sender, through| {
        t_definer::Wrapper::pack_from(sender).relay(accept(DEFINER, ALICE, id), through)
    };

    for through in [false, true] {
        refused(
            push(&chain, vec![by_a_service(ASKER, through)], &[&next]),
            NOT_CALLED,
        );
        refused(
            push(
                &chain,
                vec![as_owner(by_a_service(BOB, through))],
                &[&bobs, &next],
            ),
            NOT_CALLED,
        );
    }
    let run_as = transact::Wrapper::pack_from(ASKER).runAs(accept(ASKER, ALICE, id), vec![]);
    refused(push(&chain, vec![run_as], &[&next]), NOT_CALLED);
    assert_eq!(
        requests_of(&chain, ALICE),
        vec![request(&chain, ALICE, id, &next, due, false)]
    );

    // THE ACTION OF AN OWNER'S ENTRY is one the transaction lists.
    ok(push(
        &chain,
        vec![as_owner(accept(BOB, ALICE, id))],
        &[&bobs, &next],
    ));
    assert_eq!(
        requests_of(&chain, ALICE),
        vec![request(&chain, ALICE, id, &next, due, true)]
    );
    Ok(())
}

// ONLY THE OWNER ASKS FOR A CHANGE OF OWNER, AND ONLY THE OWNER CANCELS
// ONE. `changeOwner` and `cancelRequest` are the account's own sends
// through its owner's entry. Sent as the account any other way they are
// refused: under its manager's key, with the new key beside it; through
// `runAs`; and by a service that the owner's entry runs, which sends as
// itself. An account that has no owner has nobody to ask, and bytes that
// are no key are asked for by nobody. FAULT: the
// manager asks for a new owner (a week on, the manager's key has replaced
// the one check there is on it); or the manager cancels what the owner
// asked (the owner never hands the account on).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn only_the_owners_entry_asks_for_a_change_of_owner(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, b, ..], owner) = alice_and_her_owner(&chain);
    let next = key(5);
    let not_hers = the_owners("changeOwner", ALICE);

    refused(
        push(&chain, vec![change(&chain, ALICE, &next)], &[&a, &next]),
        &not_hers,
    );
    let run_as = transact::Wrapper::pack_from(ALICE).runAs(change(&chain, ALICE, &next), vec![]);
    refused(push(&chain, vec![run_as], &[&a, &next]), &not_hers);
    // A service the owner's entry runs sends as itself.
    let by_a_service =
        t_definer::Wrapper::pack_from(ALICE).relay(change(&chain, DEFINER, &next), false);
    refused(
        push(&chain, vec![as_owner(by_a_service)], &[&owner, &next]),
        &the_owners("changeOwner", DEFINER),
    );
    // Bob has no owner.
    refused(
        push(&chain, vec![change(&chain, BOB, &next)], &[&b, &next]),
        &the_owners("changeOwner", BOB),
    );
    refused(
        push(
            &chain,
            vec![as_owner(change(&chain, BOB, &next))],
            &[&b, &next],
        ),
        "bob has no owner",
    );
    // Bytes that are no key have no checker.
    let no_key = Owner::Key(Claim {
        verifier: claim(&chain, &next).verifier,
        rawData: vec![1, 2, 3].into(),
    });
    refused(
        push(
            &chain,
            vec![as_owner(
                accounts::Wrapper::pack_from(ALICE).changeOwner(no_key),
            )],
            &[&owner],
        ),
        NOT_A_CHECKER,
    );
    for account in [ALICE, BOB, DEFINER] {
        assert_eq!(requests_of(&chain, account), vec![]);
    }

    let (id, due) = asked_for(&chain, ALICE, &owner, &next, true);
    let standing = vec![request(&chain, ALICE, id, &next, due, true)];
    let not_hers = the_owners("cancelRequest", ALICE);
    refused(push(&chain, vec![cancel(ALICE, id)], &[&a]), &not_hers);
    refused(
        push(&chain, vec![cancel(ALICE, id)], &[&a, &next]),
        &not_hers,
    );
    let run_as = transact::Wrapper::pack_from(ALICE).runAs(cancel(ALICE, id), vec![]);
    refused(push(&chain, vec![run_as], &[&a]), &not_hers);
    let by_a_service = t_definer::Wrapper::pack_from(ALICE).relay(cancel(DEFINER, id), false);
    refused(
        push(&chain, vec![as_owner(by_a_service)], &[&owner]),
        &the_owners("cancelRequest", DEFINER),
    );
    assert_eq!(requests_of(&chain, ALICE), standing);

    refused(
        push(&chain, vec![as_owner(cancel(ALICE, 2))], &[&owner]),
        &no_request(ALICE, 2),
    );
    ok(push(&chain, vec![as_owner(cancel(ALICE, id))], &[&owner]));
    assert_eq!(requests_of(&chain, ALICE), vec![]);
    Ok(())
}

// A CANCELLED REQUEST IS NEVER SETTLED, AND ITS NUMBER DOES NOT COME BACK.
// Alice and bob each have a request that is accepted and due. In one
// block: alice's owner cancels and then somebody settles, which is
// refused, and her owner is who it was; somebody settles bob's and then
// the key that was his owner cancels, which finds nothing, and the change
// stands. Alice's next request has the next number, and the first number
// is still nobody's. FAULT: a cancel leaves something `settle` takes (the
// owner thought better of it and loses the account all the same); or a
// later request takes the number of one that is no more (a `settle` or
// an acceptance sent for the first lands on the second).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_cancelled_request_is_never_settled(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let ([_, b, ..], alices) = alice_and_her_owner(&chain);
    let bobs = key(8);
    take_owner(&chain, BOB, &b, &bobs);
    let (alices_next, bobs_next) = (key(5), key(6));
    asked_for(&chain, ALICE, &alices, &alices_next, true);
    let (_, due) = asked_for(&chain, BOB, &bobs, &bobs_next, true);
    told(&chain);

    chain.start_block_at(psibase::block_time_from_seconds(due).unwrap());
    let in_this_block = |action: Action, keys: &[&SigningKey]| {
        let claims = keys.iter().map(|key| claim(&chain, key)).collect();
        push_in_block(&chain, vec![action], claims, keys)
    };
    ok(in_this_block(as_owner(cancel(ALICE, 1)), &[&alices]));
    refused(in_this_block(settle(ALICE, 1), &[]), &no_request(ALICE, 1));
    ok(in_this_block(settle(BOB, 1), &[]));
    refused(
        in_this_block(as_owner(cancel(BOB, 1)), &[&bobs]),
        &no_claim(BOB),
    );
    refused(
        in_this_block(as_owner(cancel(BOB, 1)), &[&bobs_next]),
        &no_request(BOB, 1),
    );
    assert_eq!(time_now(&chain), due);
    assert_eq!(
        told(&chain),
        each_once(&[
            Told::Ended(ALICE, 1, REQUEST_CANCELLED),
            Told::Owner(
                BOB,
                2,
                Some(Owner::Key(claim(&chain, &bobs_next))),
                OWNER_CHANGED
            ),
            Told::Ended(BOB, 1, REQUEST_SETTLED),
        ])
    );
    assert_eq!(owner_of(&chain, ALICE), owned_by(&chain, &alices, 1));
    assert_eq!(owner_of(&chain, BOB), owned_by(&chain, &bobs_next, 2));
    assert_eq!(requests_of(&chain, ALICE), vec![]);

    // THE NEXT REQUEST HAS THE NEXT NUMBER.
    let (id, due) = asked_for(&chain, ALICE, &alices, &alices_next, true);
    assert_eq!(id, 2);
    next_push_at(&chain, due);
    refused(
        push(&chain, vec![settle(ALICE, 1)], &[]),
        &no_request(ALICE, 1),
    );
    assert_eq!(owner_of(&chain, ALICE), owned_by(&chain, &alices, 1));
    ok(push(&chain, vec![settle(ALICE, 2)], &[]));
    assert_eq!(owner_of(&chain, ALICE), owned_by(&chain, &alices_next, 2));
    Ok(())
}

// ONE CHANGE OF OWNER IS PENDING AT A TIME. While a request stands, the
// owner's second is refused, for another key and for the same, and the
// first is as it was made: so the owner's row holds one request at most,
// seen here as the row lies in the service's database. The owner cancels
// the first and then asks again; the owner after a settled change asks in
// turn. FAULT: requests pile up in the row (it is read each time an
// owner's entry is checked, so whoever holds the owner's key for a moment
// sets what every later entry of the account costs); or a second request
// takes the place of the first (a request the owner is waiting out is
// gone, and the week of another key's runs in its stead).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn one_change_of_owner_is_pending_at_a_time(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (_, owner) = alice_and_her_owner(&chain);
    let (next, other) = (key(5), key(6));
    let (first, due) = asked_for(&chain, ALICE, &owner, &next, false);
    let standing = vec![request(&chain, ALICE, first, &next, due, false)];
    let pending = "alice has a change of owner pending (request 1)";

    for key in [&other, &next] {
        refused(
            push(
                &chain,
                vec![as_owner(change(&chain, ALICE, key))],
                &[&owner, key],
            ),
            pending,
        );
    }
    assert_eq!(requests_of(&chain, ALICE), standing);
    // THE ROW: table 2, by the account.
    let row = chain.kv_get_bytes(
        DbId::Service,
        &psio::to_key(&(accounts::SERVICE, 2u16, 0u8, ALICE)),
    );
    let kept = (
        ALICE,
        1u64,
        Owner::Key(claim(&chain, &owner)),
        1u32,
        standing,
    );
    assert_eq!(row, Some(psio::to_pssz(&kept)));

    ok(push(
        &chain,
        vec![as_owner(cancel(ALICE, first))],
        &[&owner],
    ));
    let (second, due) = asked_for(&chain, ALICE, &owner, &other, true);
    assert_eq!(second, 2);
    assert_eq!(
        requests_of(&chain, ALICE),
        vec![request(&chain, ALICE, second, &other, due, true)]
    );
    next_push_at(&chain, due);
    ok(push(&chain, vec![settle(ALICE, second)], &[]));

    // The owner after the change asks in turn, and the key before it
    // does not.
    refused(
        push(
            &chain,
            vec![as_owner(change(&chain, ALICE, &next))],
            &[&owner, &next],
        ),
        &no_claim(ALICE),
    );
    let (third, _) = asked_for(&chain, ALICE, &other, &next, true);
    assert_eq!(third, 3);
    Ok(())
}

// A HOLD STOPS THE CLOCK OF A REQUEST. While the accounts service holds
// an account (`accounts::freeze`) nothing is done as it, and who controls
// it does not change: a request made before the hold is not settled while
// it lasts, however long, and at the release its due time has moved out
// by the time the hold lasted, so the owner has the whole week it would
// have had. The key a request names may accept meanwhile: that changes
// nothing of the account. And no request is made for a held account,
// which is what the two marks of a request stand on. FAULT: a change of
// owner comes into force under a hold (an account held because its
// owner's key is thought stolen goes to the thief's key while it is
// held); or the week runs out under it (the change is settled the moment
// the hold is released, and the owner, who could do nothing meanwhile,
// never had the time to cancel).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_hold_stops_the_clock_of_a_request(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let ([_, b, ..], alices) = alice_and_her_owner(&chain);
    let bobs = key(8);
    take_owner(&chain, BOB, &b, &bobs);
    let next = key(5);
    let (id, due) = asked_for(&chain, ALICE, &alices, &next, false);
    let hold = |on: bool| {
        let as_accounts = accounts::Wrapper::pack_from(accounts::SERVICE);
        let action = if on {
            as_accounts.freeze(vec![ALICE, BOB], None)
        } else {
            as_accounts.unfreeze(vec![ALICE, BOB], None)
        };
        ok(push(&chain, vec![action], &[]));
        time_now(&chain)
    };

    next_push_at(&chain, due - DAY);
    let held_at = hold(true);
    assert_eq!(held_at, due - DAY);
    let held = |accepted| {
        vec![Request {
            heldAt: psibase::block_time_from_seconds(held_at),
            ..request(&chain, ALICE, id, &next, due, accepted)
        }]
    };
    assert_eq!(requests_of(&chain, ALICE), held(false));

    // WHILE IT IS HELD: the key accepts; nothing is settled, cancelled or
    // asked, past the due time too.
    ok(push(&chain, vec![accept(ASKER, ALICE, id)], &[&next]));
    assert_eq!(requests_of(&chain, ALICE), held(true));
    next_push_at(&chain, due + 3 * DAY);
    refused(push(&chain, vec![settle(ALICE, id)], &[]), "alice is held");
    refused(
        push(&chain, vec![as_owner(cancel(ALICE, id))], &[&alices]),
        "alice is held",
    );
    refused(
        push(
            &chain,
            vec![as_owner(change(&chain, BOB, &next))],
            &[&bobs, &next],
        ),
        "bob is held",
    );
    assert_eq!(requests_of(&chain, BOB), vec![]);
    assert_eq!(owner_of(&chain, ALICE), owned_by(&chain, &alices, 1));

    // THE RELEASE: the due time is as far off as it was at the hold.
    let released_at = hold(false);
    let moved = due + (released_at - held_at);
    assert_eq!(
        requests_of(&chain, ALICE),
        vec![request(&chain, ALICE, id, &next, moved, true)]
    );
    assert_eq!(requests_of(&chain, BOB), vec![]);
    let not_due = "request 1 of alice is not due yet";
    refused(push(&chain, vec![settle(ALICE, id)], &[]), not_due);
    next_push_at(&chain, moved - 1);
    refused(push(&chain, vec![settle(ALICE, id)], &[]), not_due);
    ok(push(&chain, vec![settle(ALICE, id)], &[]));
    assert_eq!(owner_of(&chain, ALICE), owned_by(&chain, &next, 2));
    Ok(())
}

/// The accounts service holds alice, or releases her: the time it did.
fn hold_alice(chain: &Chain, on: bool) -> i64 {
    let as_accounts = accounts::Wrapper::pack_from(accounts::SERVICE);
    let action = if on {
        as_accounts.freeze(vec![ALICE], None)
    } else {
        as_accounts.unfreeze(vec![ALICE], None)
    };
    ok(push(chain, vec![action], &[]));
    time_now(chain)
}

// EACH HOLD STOPS THE CLOCK ONCE, FOR AS LONG AS IT LASTS. One request
// under two holds: at each release its due time moves out by what that
// hold lasted, so after both the owner has had the whole week outside
// them. A hold of an account that is held starts no second count, and a
// release of one that is not held moves nothing. FAULT: a hold and a
// release are one switch on the request's mark (a request whose mark is
// out of step is marked at a release and "released" at the next hold:
// from then on its time runs under every hold and stops between them);
// or a second hold of a held account takes the later time for the start
// (the time between the two is the owner's loss).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn each_hold_stops_the_clock_of_a_request_once(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (_, owner) = alice_and_her_owner(&chain);
    let next = key(5);
    let (id, due) = asked_for(&chain, ALICE, &owner, &next, true);
    let held_since = |since: i64, due: i64| {
        vec![Request {
            heldAt: psibase::block_time_from_seconds(since),
            ..request(&chain, ALICE, id, &next, due, true)
        }]
    };
    let standing = |due: i64| vec![request(&chain, ALICE, id, &next, due, true)];

    next_push_at(&chain, due - 4 * DAY);
    let first = hold_alice(&chain, true);
    next_push_at(&chain, first + 2 * DAY);
    let released = hold_alice(&chain, false);
    let moved = due + (released - first);
    assert_eq!(moved, due + 2 * DAY);
    assert_eq!(requests_of(&chain, ALICE), standing(moved));

    // THE SECOND HOLD, and a hold of the held account a day into it.
    next_push_at(&chain, moved - DAY);
    let second = hold_alice(&chain, true);
    assert_eq!(requests_of(&chain, ALICE), held_since(second, moved));
    next_push_at(&chain, second + DAY);
    hold_alice(&chain, true);
    assert_eq!(requests_of(&chain, ALICE), held_since(second, moved));
    next_push_at(&chain, second + 3 * DAY);
    let released = hold_alice(&chain, false);
    let moved_again = moved + (released - second);
    assert_eq!(moved_again, due + 5 * DAY);
    assert_eq!(requests_of(&chain, ALICE), standing(moved_again));

    // A release of an account that is not held.
    hold_alice(&chain, false);
    assert_eq!(requests_of(&chain, ALICE), standing(moved_again));

    next_push_at(&chain, moved_again - 1);
    refused(
        push(&chain, vec![settle(ALICE, id)], &[]),
        "request 1 of alice is not due yet",
    );
    ok(push(&chain, vec![settle(ALICE, id)], &[]));
    assert_eq!(time_now(&chain), moved_again);
    assert_eq!(owner_of(&chain, ALICE), owned_by(&chain, &next, 2));
    Ok(())
}

// A REQUEST THAT WAS DUE WHEN THE HOLD CAME IS DUE AT THE RELEASE. The
// time left at a hold is the time left at its release, and none left
// stays none: the request is settled in the very block of the release,
// by whoever sends first, and its owner, who could do nothing under the
// hold, has no moment to cancel it there. What a chain does, held as it
// is: it goes red if the release comes to give such a request time, or
// to end it.
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_request_due_before_a_hold_is_settled_at_the_release(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (_, owner) = alice_and_her_owner(&chain);
    let next = key(5);
    let (id, due) = asked_for(&chain, ALICE, &owner, &next, true);

    next_push_at(&chain, due + DAY);
    let held_at = hold_alice(&chain, true);
    assert_eq!(held_at, due + DAY);
    next_push_at(&chain, held_at + 5 * DAY);
    refused(push(&chain, vec![settle(ALICE, id)], &[]), "alice is held");

    // THE RELEASE AND THE SETTLE, in one block.
    let release = accounts::Wrapper::pack_from(accounts::SERVICE).unfreeze(vec![ALICE], None);
    chain.start_block_at(psibase::block_time_from_seconds(held_at + 6 * DAY).unwrap());
    ok(push_in_block(&chain, vec![release], vec![], &[]));
    ok(push_in_block(&chain, vec![settle(ALICE, id)], vec![], &[]));
    assert_eq!(time_now(&chain), held_at + 6 * DAY);
    assert_eq!(owner_of(&chain, ALICE), owned_by(&chain, &next, 2));
    assert_eq!(requests_of(&chain, ALICE), vec![]);
    Ok(())
}

// THE CODE A NEW OWNER'S KEY IS CHECKED BY IS KEPT FROM THE REQUEST ON. A
// request names its key with the code that checks it, as a first owner's
// claim does, and a week lies between the request and the settle. So the
// key is taken only under the code a checker of its type holds when it
// is asked for, and the accounts service holds that code from then on.
// Here alice's owner is under the checker's first code; the checker's
// account is given other code, and the request names the new key under
// that; then the account is given other code again, so the accounts
// service alone keeps the code of the request. The change is settled and
// the new owner signs under the code its claim names. A request that
// names code no checker holds is refused. FAULT: nothing holds the code
// of a key that is asked for (by the time the change is settled the code
// its claim names is gone, and the account has an owner that can never
// sign); or the key is taken under whatever stored code the request
// names (code that says yes to every proof, and whoever wrote it is the
// owner a week on without the key).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn the_code_a_new_owners_key_is_checked_by_is_kept(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    // (No account here is under a service that stores a key: the accounts
    // service alone holds code for these keys.)
    for name in [ALICE, ASKER] {
        open_account(&chain, name);
    }
    let (owner, next) = (owner_key(), key(5));
    let checker = psibase::verifier_for(&public(&owner)).unwrap();
    let code_of_checker = || {
        chain
            .kv_get::<CodeRow, _>(CodeRow::DB, &code_key(checker))
            .unwrap()
            .expect("the checker holds code")
    };
    let first_code = code_of_checker();
    // The checker's module stored as other bytes is other code: two such
    // forms, the first of them not the code the checker holds now.
    let module = module_of(&chain, checker);
    let mut forms = [
        psibase::code_not_compressed(&module),
        psibase::compress_code_quick(&module),
    ];
    if psibase::sha256(&forms[0]) == first_code.codeHash {
        forms.swap(0, 1);
    }
    let [second_bytes, third_bytes] = forms;
    let give_checker = |bytes: &Vec<u8>| {
        setcode::Wrapper::push_from(&chain, checker)
            .setCode(checker, 0, 0, module.len() as u32, bytes.clone().into())
            .get()
    };
    let under = |code: &CodeRow, key: &SigningKey| Claim {
        verifier: code.codeHash.clone(),
        rawData: public(key).into(),
    };
    let asks = |claim: &Claim| {
        as_owner(accounts::Wrapper::pack_from(ALICE).changeOwner(Owner::Key(claim.clone())))
    };
    ok(push(
        &chain,
        vec![accounts::Wrapper::pack_from(ALICE).claimOwner(claim(&chain, &owner))],
        &[&owner],
    ));

    // THE CHECKER'S ACCOUNT IS GIVEN OTHER CODE. Alice's owner signs under
    // the first, which the accounts service holds for it.
    give_checker(&second_bytes)?;
    let second_code = code_of_checker();
    assert_ne!(second_code.codeHash, first_code.codeHash);
    let holders = holders_of(&chain, &second_code);
    let owners_claim = under(&first_code, &owner);

    // A request under code no checker holds now is refused.
    let old = under(&first_code, &next);
    refused(
        push_claimed(
            &chain,
            vec![asks(&old)],
            vec![owners_claim.clone(), old.clone()],
            &[&owner, &next],
        ),
        NOT_A_CHECKER,
    );
    assert_eq!(requests_of(&chain, ALICE), vec![]);

    let new = under(&second_code, &next);
    ok(push_claimed(
        &chain,
        vec![asks(&new)],
        vec![owners_claim.clone()],
        &[&owner],
    ));
    let due = time_now(&chain) + WAIT;
    assert_eq!(holders_of(&chain, &second_code), holders + 1);

    // THE CHECKER'S ACCOUNT LETS THAT CODE GO, and it stays stored.
    give_checker(&third_bytes)?;
    assert_ne!(code_of_checker().codeHash, second_code.codeHash);
    assert_eq!(holders_of(&chain, &second_code), holders);

    ok(push_claimed(
        &chain,
        vec![accept(ASKER, ALICE, 1)],
        vec![new.clone()],
        &[&next],
    ));
    next_push_at(&chain, due);
    ok(push(&chain, vec![settle(ALICE, 1)], &[]));
    ok(push_claimed(
        &chain,
        vec![as_owner(mint(ALICE, 941))],
        vec![new],
        &[&next],
    ));
    assert_eq!(issuer_of(&chain, 941), Some(ALICE));
    Ok(())
}

// A CHANGE OF OWNER MOVES THE OWNER'S NUMBER AND NOTHING ELSE, AND EACH
// STEP IS TOLD ONCE. The request, the acceptance, the cancel and the
// settle are each stored once and sent once, to the account alone; an
// acceptance of what is accepted tells nothing. The settle tells the new
// owner with `ownerSequence` one more. The account's row is what it was:
// its auth service, and its `authSequence`, the number that ends what was
// signed for the account before. So its manager's key sends as it did.
// A new owner that wants those ended ends them itself. FAULT: a step is
// not told, or told twice (a page that shows the request never sees it
// go); or the settle moves `authSequence` or takes the account from its
// manager (the accounts service decides for every account what only the
// owners of that account can know: whether the manager the old owner
// chose is to go on).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn a_change_of_owner_moves_the_owners_number_and_nothing_else(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let ([a, ..], owner) = alice_and_her_owner(&chain);
    let next = key(5);
    let row_of_alice = || {
        let row = accounts::Wrapper::push_from(&chain, ASKER)
            .getAccount(ALICE)
            .get()
            .unwrap()
            .expect("alice has a row");
        (row.authService, row.authSequence, row.state)
    };
    let before = row_of_alice();
    assert_eq!(before.0, auth_sig::SERVICE);
    told(&chain);

    let (id, due) = asked_for(&chain, ALICE, &owner, &next, false);
    assert_eq!(
        told(&chain),
        each_once(&[Told::Made(ALICE, id, REQUEST_OWNER_CHANGE, due)])
    );
    ok(push(&chain, vec![accept(ASKER, ALICE, id)], &[&next]));
    assert_eq!(told(&chain), each_once(&[Told::Accepted(ALICE, id)]));
    ok(push(&chain, vec![accept(ASKER, ALICE, id)], &[&next]));
    assert_eq!(told(&chain), (vec![], vec![]));

    next_push_at(&chain, due);
    ok(push(&chain, vec![settle(ALICE, id)], &[]));
    assert_eq!(
        told(&chain),
        each_once(&[
            Told::Owner(
                ALICE,
                2,
                Some(Owner::Key(claim(&chain, &next))),
                OWNER_CHANGED
            ),
            Told::Ended(ALICE, id, REQUEST_SETTLED),
        ])
    );
    assert_eq!(owner_of(&chain, ALICE), owned_by(&chain, &next, 2));

    // THE ROW IS WHAT IT WAS, and the manager's key sends.
    assert_eq!(row_of_alice(), before);
    ok(push(&chain, vec![mint(ALICE, 951)], &[&a]));
    assert_eq!(issuer_of(&chain, 951), Some(ALICE));

    // A request that is made accepted, and cancelled.
    told(&chain);
    let (id, due) = asked_for(&chain, ALICE, &next, &owner, true);
    assert_eq!(id, 2);
    ok(push(&chain, vec![as_owner(cancel(ALICE, id))], &[&next]));
    assert_eq!(
        told(&chain),
        each_once(&[
            Told::Made(ALICE, id, REQUEST_OWNER_CHANGE, due),
            Told::Ended(ALICE, id, REQUEST_CANCELLED),
        ])
    );
    assert_eq!(owner_of(&chain, ALICE), owned_by(&chain, &next, 2));
    assert_eq!(row_of_alice(), before);
    Ok(())
}

// AN ACCOUNT'S OWN CODE IS NOT ITS OWNER INSIDE THE OWNER'S ENTRY. The
// accounts service takes `changeOwner` for the owner's by what runs in
// the call of it (`psibase_service::call_frame`). Two roads lead the
// account's code into an owner's entry. The entry runs an action of that
// code, which calls `changeOwner` as the account: refused, the owner's
// word is for the action the entry names and not for what that action
// calls. And while the action of an owner's entry runs in the accounts
// service, that service calls out: `setAuthServ` asks the auth service
// named whether it takes the account. Here the account is the test
// service's own, it is named as its own auth service, and its code,
// asked, sends an action as the account: first an ordinary one, which
// runs (the code does run there, as the account); then `changeOwner` for
// a key that signs beside the owner. That second call is refused, and
// the whole transaction with it: the accounts service is entered once at
// a time, so an action of it never runs inside another. FAULT: a call
// goes through and is taken for the owner's (the code an account runs,
// which its manager gives it, names the next owner in the owner's name
// the first time the owner's entry reaches it).
#[psibase::test_case(packages("MultiAuth", "TestDefiner", "AuthSig", "AuthDelegate", "Nft"))]
fn an_accounts_own_code_is_not_its_owner_inside_the_owners_entry(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    open_account(&chain, ASKER);
    let (owner, walkers) = (owner_key(), key(5));
    // The test service takes an owner by its own code.
    ok(push(
        &chain,
        vec![t_definer::Wrapper::pack_from(ASKER).relay(
            accounts::Wrapper::pack_from(DEFINER).claimOwner(claim(&chain, &owner)),
            false,
        )],
        &[&owner],
    ));
    assert_eq!(owner_of(&chain, DEFINER), owned_by(&chain, &owner, 1));

    // THE ENTRY RUNS THE ACCOUNT'S OWN CODE, which asks as the account.
    // What runs through the entry is the action the entry names, in the
    // service it names: the accounts service, called by that code, is
    // told of no owner.
    let by_its_code =
        t_definer::Wrapper::pack_from(DEFINER).relay(change(&chain, DEFINER, &walkers), false);
    refused(
        push(&chain, vec![as_owner(by_its_code)], &[&owner, &walkers]),
        &the_owners("changeOwner", DEFINER),
    );
    assert_eq!(requests_of(&chain, DEFINER), vec![]);

    let armed_with =
        |action: Action| vec![t_definer::Wrapper::pack_from(ASKER).sendInUserCheck(action)];
    let entry = || as_owner(accounts::Wrapper::pack_from(DEFINER).setAuthServ(DEFINER));

    ok(push(&chain, armed_with(mint(DEFINER, 961)), &[]));
    ok(push(&chain, vec![entry()], &[&owner, &walkers]));
    assert_eq!(issuer_of(&chain, 961), Some(DEFINER));

    ok(push(
        &chain,
        armed_with(change(&chain, DEFINER, &walkers)),
        &[],
    ));
    refused(
        push(&chain, vec![entry()], &[&owner, &walkers]),
        "Cannot reenter service",
    );
    assert_eq!(requests_of(&chain, DEFINER), vec![]);
    assert_eq!(owner_of(&chain, DEFINER), owned_by(&chain, &owner, 1));
    Ok(())
}

//! WHAT THE PLUGIN HOLDS OF THE SIGNED-IN ACCOUNT, AND WHAT MAKES IT ASK
//! THE SERVICE (gofractally/psibase#2712), against a played host that
//! answers what auth-sig's own vector has: no node and no broker.
//!
//! The picture has three parts: the account's own record, every account
//! whose recovery partner it is, and those of them that wait. Held here,
//! part by part:
//! - what is asked: the one request of each part, as `auth-sig-record`
//!   makes it, and nothing else of the host;
//! - WHEN: at the sign-in the one subscription; a part when it is first
//!   asked for; again when the service's event says so, at the event's
//!   block or later; when following begins again; when the chain went
//!   another way; never because blocks passed;
//! - what is held then: what the one reader reads of the answer, with the
//!   block it is as of.
//!
//! The requests and the answers are the service's own bytes
//! (packages/system/AuthSig/test/vectors/record-pql.json, the part that is
//! a chain of its own: `heidi`, `grace` and `frank`, whose recovery
//! partner is `pat`). An event is written by its layout (`common`).

mod common;

use auth_sig_client_plugin::picture::{self, Held, Part};
use auth_sig_record::List;
use common::{
    accounts_of, at, body, changed, list_case, list_request, named, no_record, now, number,
    own_answer, own_case, own_request, pages_asked, pages_of, refusal_of, text, unhex, Host, Says,
    CHANGED, SERVICE, UI,
};
use psibase_client_plugin::host::Update;
use psibase_client_plugin::kind;

/// The names of the file's cases of the two lists.
const ALL_ON_ONE_PAGE: &str = "every account of the partner, on one page";
const TWO_TO_A_PAGE: &str = "the same accounts, two to a page";
const NO_ACCOUNT: &str = "a partner of no account";
const WAITING: &str =
    "the accounts that wait for the partner: one paused, one frozen with two sets of new keys";
const NOTHING_WAITS: &str = "nothing waits for the partner";

/// The one page of a case of the file that has one.
fn page(list: List, case: &str) -> Vec<u8> {
    let pages = pages_of(&list_case(list, case));
    assert_eq!(pages.len(), 1, "{case}");
    pages[0].clone()
}

fn answer(request: &[u8], answer: Vec<u8>) -> (Vec<u8>, Says) {
    (request.to_vec(), Says::Answer(answer))
}

/// `pat` signed in, the recovery partner of the file's three accounts: the
/// service holds no record of `pat` itself and answers its two lists with
/// the file's pages. The host, and the requests of the three parts.
fn pat() -> (Host, [Vec<u8>; 3]) {
    let own = own_request("pat");
    let accounts = list_request(List::Accounts, "pat");
    let waiting = list_request(List::Waiting, "pat");
    let host = Host::start_as(
        "pat",
        &[
            answer(&own, no_record()),
            answer(&accounts, page(List::Accounts, ALL_ON_ONE_PAGE)),
            answer(&waiting, page(List::Waiting, WAITING)),
        ],
    );
    (host, [own, accounts, waiting])
}

/// The list the one reader reads of the pages of a case, asked for `pat`.
fn listed(list: List, case: &str) -> Vec<auth_sig_record::Listed> {
    pages_asked(list, "pat", &pages_of(&list_case(list, case))).1
}

/// THE FAULTS THIS CATCHES: a sign-in that follows nothing (changes made
/// elsewhere never arrive), or follows with another query than the request
/// for the own record (the text door; a list; the record without the sets
/// that wait); the own record asked a second time beside the subscription
/// that answers it; a list read at the sign-in for everybody, whoever is
/// nobody's partner; a second subscription with a second sign-in.
#[test]
fn the_sign_in_follows_the_service_with_the_request_for_the_own_record() {
    let case = own_case("heidi");
    // (the file's bytes, not the maker's: the plugin is held to the file)
    let request = unhex(text(&case, "request"));
    let said = own_answer("heidi");
    let mut host = Host::held("heidi", &[answer(&request, said.clone())]);
    assert_eq!(host.subscriptions.len(), 1);
    assert_eq!(host.subscriptions[0].1, request);
    let nothing_else = |host: &Host| {
        host.reads.is_empty() && host.queries.is_empty() && host.checkers == 0 && host.pauses == 0
    };
    assert!(nothing_else(&host) && host.other.is_empty());

    // Not answered yet: nothing is held, and whoever asks for the own
    // record waits for that answer. No second request is made for it.
    assert_eq!(picture::own(), Held::Nothing);
    assert_eq!(host.ensure(&[Part::Own]), None);
    assert!(nothing_else(&host));

    // The answer is the own record, as of its block.
    host.answer_subscription();
    let read = auth_sig_record::read_with_ids(number("heidi"), &said).expect("the file's answer");
    assert_eq!(
        read.as_ref().map(|own| own.record.account),
        Some(number("heidi"))
    );
    assert_eq!(picture::own(), Held::Read(read));
    assert_eq!(picture::as_of(&[Part::Own]), 40);
    assert!(picture::followed());
    host.next_block(vec![]);
    assert!(picture::followed());
    assert_eq!(host.ensure(&[Part::Own]), Some(false));

    // No list was read, and none is held.
    assert_eq!(picture::list(List::Accounts), Held::Nothing);
    assert_eq!(picture::list(List::Waiting), Held::Nothing);
    assert_eq!(
        picture::to_read(&Part::SIGNED_IN),
        [Part::Accounts, Part::Waiting]
    );

    // Signed in once more: what is followed is followed once.
    host.sign_in("heidi");
    assert_eq!(host.subscriptions.len(), 1);
    assert!(nothing_else(&host) && host.other.is_empty());
}

/// THE FAULTS THIS CATCHES: a list that is not read when it is asked for,
/// or is read with another request than the maker's first page for who is
/// signed in (the other list; another account; a block named where none is
/// known); what is held of it other than what the one reader reads of the
/// file's page; the other list read with it unasked; AND A LIST READ AGAIN
/// BECAUSE IT WAS ASKED FOR AGAIN OR BECAUSE BLOCKS PASSED: no event, no
/// read.
#[test]
fn a_list_is_read_when_it_is_first_asked_for_and_never_because_time_passed() {
    let (mut host, [_, accounts, waiting]) = pat();
    assert!(host.reads.is_empty());

    assert_eq!(host.ensure(&[Part::Accounts]), Some(true));
    assert_eq!(host.read_since(), [now(&accounts)]);
    let all = listed(List::Accounts, ALL_ON_ONE_PAGE);
    assert_eq!(
        all.iter().map(|of| of.record.account).collect::<Vec<_>>(),
        accounts_of(&list_case(List::Accounts, ALL_ON_ONE_PAGE))
    );
    assert_eq!(all.len(), 3);
    assert_eq!(picture::list(List::Accounts), Held::Read(all));
    assert_eq!(picture::as_of(&[Part::Accounts]), host.block);
    assert_eq!(picture::list(List::Waiting), Held::Nothing);

    // Asked for again and again while five blocks pass, none of which
    // brings an event of the service.
    for _ in 0..5 {
        host.next_block(vec![]);
        assert_eq!(host.ensure(&[Part::Own, Part::Accounts]), Some(false));
    }
    assert!(host.read_since().is_empty());

    // The other list, when it is asked for: frank's two sets of new keys
    // are read with it.
    assert_eq!(host.ensure(&[Part::Waiting]), Some(true));
    assert_eq!(host.read_since(), [now(&waiting)]);
    let waits = listed(List::Waiting, WAITING);
    assert_eq!(
        waits
            .iter()
            .map(|of| (of.record.account, of.recovery_requests.len()))
            .collect::<Vec<_>>(),
        [(number("grace"), 0), (number("frank"), 2)]
    );
    assert_eq!(picture::list(List::Waiting), Held::Read(waits));
    assert!(picture::to_read(&Part::SIGNED_IN).is_empty());
    assert_eq!(host.pauses, 0);
}

/// THE FAULTS THIS CATCHES: a list that is told after its first page (the
/// file's case of two pages wants two requests, the second from where the
/// first ended, and all three accounts); AND A LIST TAKEN TO BE AS OF ITS
/// LAST PAGE'S BLOCK: an event of a block between two pages, naming an
/// account of the first, would be taken as already read, and what the list
/// shows of that account would stay as it was.
#[test]
fn a_list_of_two_pages_is_read_to_its_end_and_is_as_of_its_earliest_page() {
    let answers = pages_of(&list_case(List::Accounts, TWO_TO_A_PAGE));
    let (asked, all) = pages_asked(List::Accounts, "pat", &answers);
    assert_eq!((asked.len(), all.len()), (2, 3));
    let mut host = Host::start_as(
        "pat",
        &[
            answer(&own_request("pat"), no_record()),
            answer(&asked[0], answers[0].clone()),
            answer(&asked[1], answers[1].clone()),
        ],
    );
    // The first page is read at block 44, the second at block 46.
    host.stamps = [44, 46].into();
    assert_eq!(host.ensure(&[Part::Accounts]), Some(true));
    assert_eq!(host.read_since(), [now(&asked[0]), now(&asked[1])]);
    assert_eq!(picture::list(List::Accounts), Held::Read(all));
    assert_eq!(picture::as_of(&[Part::Accounts]), 44);

    // Block 45 had an event that names heidi, who is on the first page.
    host.block = 44;
    let block = host.next_block(vec![changed("heidi")]);
    assert_eq!(block, 45);
    assert_eq!(picture::to_read(&[Part::Accounts]), [Part::Accounts]);
    assert!(host.ensure(&[Part::Accounts]).is_some());
    assert_eq!(host.read_since(), [at(&asked[0], 45), at(&asked[1], 45)]);
    assert!(picture::to_read(&[Part::Accounts]).is_empty());
}

/// THE FAULTS THIS CATCHES: an event that names the signed-in account and
/// has nothing read (the account's own page keeps a state that is no more:
/// "in use" for an account that is frozen); one that is read for at once,
/// with nobody asking; the read made without the event's block (a node
/// that is a block behind answers the state before the event); an event
/// that is not the service's `Changed` read for all the same (another
/// service's event with the same bit and data, another event of the
/// service, a history event, bytes that are no body), or the same event
/// read for twice.
#[test]
fn an_event_that_names_the_account_has_its_own_record_read_again_at_that_block() {
    let request = own_request("frank");
    assert_eq!(request, unhex(text(&own_case("frank"), "request")));
    // The service holds no record of frank yet.
    let mut host = Host::start_as("frank", &[answer(&request, no_record())]);
    assert_eq!(picture::own(), Held::Read(None));

    // What is stored of frank changes: the service says so, and nothing
    // of what changed.
    host.answers(&request, own_answer("frank"));
    let block = host.next_block(vec![changed("frank")]);
    assert!(host.read_since().is_empty());
    assert_eq!(picture::own(), Held::Read(None));
    assert_eq!(picture::to_read(&[Part::Own]), [Part::Own]);

    // Asked for: one read, at the event's block or later.
    assert_eq!(host.ensure(&[Part::Own]), Some(true));
    assert_eq!(host.read_since(), [at(&request, block)]);
    let frank = auth_sig_record::read_with_ids(number("frank"), &own_answer("frank"))
        .expect("the file's answer")
        .expect("a record");
    assert_eq!(frank.ids, [1, 3]);
    assert_eq!(picture::own(), Held::Read(Some(frank)));
    assert_eq!(picture::as_of(&[Part::Own]), block);

    // What is not that event, and that event once more of the block the
    // record is already as of: nothing is to be read.
    for events in [
        vec![body("auth-multi", UI | CHANGED, &named("frank"))],
        vec![body(SERVICE, UI | (1 << 1), &named("frank"))],
        vec![body(SERVICE, (1 << 57) | CHANGED, &named("frank"))],
        vec![vec![1, 2, 3]],
    ] {
        host.next_block(events);
        assert!(picture::to_read(&[Part::Own]).is_empty());
    }
    host.update(Update {
        block,
        answer: None,
        events: vec![changed("frank")],
        time: None,
    });
    assert!(picture::to_read(&[Part::Own]).is_empty());
    assert_eq!(host.ensure(&[Part::Own]), Some(false));
    assert!(host.read_since().is_empty());
}

/// THE FAULTS THIS CATCHES: an event that names another account and has
/// no list read (the partner's lists keep an account that is no longer its
/// to act on, or lack one that froze); only the list the account is held
/// in read, or only where the account is held at all (an account that
/// NAMES the partner is in neither list before); the own record read for
/// it, or the lists for an event that names the signed-in account; a list
/// read once for each event of a block; and an event that came before a
/// list was first read forgotten, so that the first read may be of a block
/// before it.
#[test]
fn an_event_that_names_another_account_has_both_lists_read_again_and_not_the_own_record() {
    let own = own_request("pat");
    let accounts = list_request(List::Accounts, "pat");
    let waiting = list_request(List::Waiting, "pat");
    // pat is nobody's recovery partner yet.
    let mut host = Host::start_as(
        "pat",
        &[
            answer(&own, no_record()),
            answer(&accounts, page(List::Accounts, NO_ACCOUNT)),
            answer(&waiting, page(List::Waiting, NOTHING_WAITS)),
        ],
    );

    // An event before either list was read: the first read of each is at
    // its block or later.
    let first = host.next_block(vec![changed("heidi")]);
    assert!(host.read_since().is_empty());
    assert_eq!(host.ensure(&[Part::Accounts]), Some(true));
    assert_eq!(host.read_since(), [at(&accounts, first)]);
    assert_eq!(picture::list(List::Accounts), Held::Read(vec![]));
    assert_eq!(host.ensure(&[Part::Waiting]), Some(true));
    assert_eq!(host.read_since(), [at(&waiting, first)]);
    assert_eq!(picture::list(List::Waiting), Held::Read(vec![]));

    // Three accounts name pat their partner, in one block; two of them
    // wait. pat holds none of them: it is told as their partner.
    host.answers(&accounts, page(List::Accounts, ALL_ON_ONE_PAGE));
    host.answers(&waiting, page(List::Waiting, WAITING));
    let block = host.next_block(vec![changed("heidi"), changed("grace"), changed("frank")]);
    assert!(host.read_since().is_empty());
    assert_eq!(
        picture::to_read(&Part::SIGNED_IN),
        [Part::Accounts, Part::Waiting]
    );
    assert_eq!(host.ensure(&Part::SIGNED_IN), Some(true));
    assert_eq!(
        host.read_since(),
        [at(&accounts, block), at(&waiting, block)]
    );
    assert_eq!(
        picture::list(List::Accounts),
        Held::Read(listed(List::Accounts, ALL_ON_ONE_PAGE))
    );
    assert_eq!(
        picture::list(List::Waiting),
        Held::Read(listed(List::Waiting, WAITING))
    );

    // An account that is in what is held: both lists again (it may have
    // left the one and not the other).
    let block = host.next_block(vec![changed("grace")]);
    assert!(host.ensure(&Part::SIGNED_IN).is_some());
    assert_eq!(
        host.read_since(),
        [at(&accounts, block), at(&waiting, block)]
    );

    // An event that names pat itself: the own record, and no list.
    let block = host.next_block(vec![changed("pat")]);
    assert_eq!(picture::to_read(&Part::SIGNED_IN), [Part::Own]);
    assert!(host.ensure(&Part::SIGNED_IN).is_some());
    assert_eq!(host.read_since(), [at(&own, block)]);
}

/// THE FAULTS THIS CATCHES: a plugin that reads while the events are not
/// followed, to make up for them (by the clock, or with every answer of a
/// node that is full: that node answers and ends, again and again); one
/// that pauses by itself before it subscribes again; one that says
/// "followed" while it is not; AND, WHEN FOLLOWING BEGINS AGAIN: the own
/// record asked for beside the subscription's answer, which is it; a list
/// kept as it was held through the break, though it may lack a change no
/// event will say; a list read at no block, or more than once.
#[test]
fn while_the_events_are_not_followed_nothing_is_read_and_following_that_begins_reads_once() {
    let (mut host, [own, accounts, waiting]) = pat();
    assert!(host.ensure(&Part::SIGNED_IN).is_some());
    host.read_since();
    assert!(picture::followed());
    let held_as_of = picture::as_of(&Part::SIGNED_IN);

    // The connection is lost. The next subscription is asked for at once,
    // and the host holds it.
    host.hold_subscriptions = true;
    host.end_subscription(kind::LOST);
    assert!(!picture::followed());
    assert_eq!((host.subscriptions.len(), host.pauses), (2, 0));
    assert_eq!(host.subscriptions[1].1, own);
    assert_eq!(host.ensure(&Part::SIGNED_IN), Some(false));

    // The node is full: it answers, and ends.
    for round in 0..3 {
        host.block += 10;
        host.answer_subscription();
        host.end_subscription(kind::NO_PLACE);
        assert!(!picture::followed());
        assert_eq!(host.subscriptions.len(), 3 + round);
        assert_eq!(host.ensure(&Part::SIGNED_IN), Some(false));
    }
    assert!(host.read_since().is_empty());
    assert_eq!(picture::as_of(&Part::SIGNED_IN), held_as_of);
    assert_eq!(host.pauses, 0);

    // The node has a place: its answer, and then its events.
    host.block += 10;
    host.answer_subscription();
    let from = host.block;
    assert!(!picture::followed());
    host.next_block(vec![]);
    assert!(picture::followed());
    assert_eq!(picture::as_of(&[Part::Own]), from);
    assert_eq!(
        picture::to_read(&Part::SIGNED_IN),
        [Part::Accounts, Part::Waiting]
    );
    assert!(host.ensure(&Part::SIGNED_IN).is_some());
    assert_eq!(host.read_since(), [at(&accounts, from), at(&waiting, from)]);

    // And then nothing, as before.
    host.next_block(vec![]);
    assert_eq!(host.ensure(&Part::SIGNED_IN), Some(false));
    assert!(host.read_since().is_empty());
}

/// What a host fails a guest's subscription with: the browser's host and
/// the terminal's say the same words.
const GUEST: &str =
    "not-signed-in: sign in to follow this live: the network tells a guest of blocks only";

/// A GUEST'S SUBSCRIPTION IS NOT SENT: the node tells a guest of blocks
/// only and closes the socket of one that asks a service's query, so the
/// host fails the subscription itself, as not signed in, before it said
/// anything.
///
/// THE FAULTS THIS CATCHES: that subscription asked for again at once, in
/// a loop, or after a pause of the plugin's own; the picture counted as
/// followed; whoever waited for the subscription's answer left waiting for
/// good, so that the own record is never read; and what the service
/// refuses a guest (the two lists) told as two empty lists.
#[test]
fn a_subscription_the_host_fails_as_a_guests_is_not_asked_again_and_nothing_is_followed() {
    let own = own_request("heidi");
    let accounts = list_request(List::Accounts, "heidi");
    let waiting = list_request(List::Waiting, "heidi");
    let mut host = Host::held(
        "heidi",
        &[
            answer(&own, own_answer("heidi")),
            answer(&accounts, refusal_of(List::Accounts)),
            answer(&waiting, refusal_of(List::Waiting)),
        ],
    );
    assert_eq!(host.subscriptions.len(), 1);
    // Whoever asks for the own record waits for the subscription's answer.
    assert_eq!(host.ensure(&[Part::Own]), None);
    assert!(host.read_since().is_empty());

    host.fail_subscription(GUEST);
    // It came to nothing: it is not asked for again, no pause is asked of
    // the host, and nothing is followed.
    assert_eq!((host.subscriptions.len(), host.pauses), (1, 0));
    assert!(!picture::followed());
    // Who waited for its answer reads the own record by its one request.
    assert_eq!(host.read_since(), [now(&own)]);
    let read = auth_sig_record::read_with_ids(number("heidi"), &own_answer("heidi"))
        .expect("the file's answer");
    assert!(read.is_some());
    assert_eq!(picture::own(), Held::Read(read));
    assert_eq!(host.ensure(&[Part::Own]), Some(false));
    assert!(host.read_since().is_empty());

    // The service answers a list to the partner's own session, and a guest
    // has none: the refusal is what is held, and no list is empty.
    assert_eq!(host.ensure(&[Part::Accounts, Part::Waiting]), Some(true));
    assert_eq!(host.read_since(), [now(&accounts), now(&waiting)]);
    for list in List::ALL {
        let Held::Failed(why) = picture::list(list) else {
            panic!("the refusal of {} is what is held", list.field());
        };
        assert_eq!(why.kind(), kind::NOT_SIGNED_IN);
    }

    // Following is asked for once more by what starts it (the host's
    // sign-in, a query that is opened), and comes to nothing as before.
    host.sign_in("heidi");
    assert_eq!(host.subscriptions.len(), 2);
    host.fail_subscription(GUEST);
    assert_eq!((host.subscriptions.len(), host.pauses), (2, 0));
    assert!(!picture::followed());
    assert!(host.read_since().is_empty());
    assert_eq!(host.ensure(&Part::SIGNED_IN), Some(false));
    assert!(host.read_since().is_empty());
}

/// THE FAULT THIS CATCHES: what is held kept after the chain went another
/// way. It is of blocks that are no more, and the answers of the chain as
/// it is now have LOWER block numbers than what is held: taken by their
/// numbers they would each be dropped as older, and the picture would show
/// accounts of a chain that is gone, for good.
#[test]
fn when_the_chain_went_another_way_all_that_is_held_is_read_again() {
    let (mut host, [own, accounts, waiting]) = pat();
    assert!(host.ensure(&Part::SIGNED_IN).is_some());
    host.read_since();
    assert_eq!(picture::as_of(&Part::SIGNED_IN), 40);
    assert!(picture::to_read(&Part::SIGNED_IN).is_empty());

    // The chain as it is now is three blocks shorter, and on it nobody
    // has named pat.
    host.hold_subscriptions = true;
    host.end_subscription(kind::RESET);
    host.block = 38;
    host.answers(&accounts, page(List::Accounts, NO_ACCOUNT));
    host.answers(&waiting, page(List::Waiting, NOTHING_WAITS));
    assert!(!picture::followed());
    assert_eq!(picture::to_read(&Part::SIGNED_IN), Part::SIGNED_IN);

    assert_eq!(host.ensure(&Part::SIGNED_IN), Some(true));
    assert_eq!(
        host.read_since(),
        [now(&own), now(&accounts), now(&waiting)]
    );
    assert_eq!(picture::list(List::Accounts), Held::Read(vec![]));
    assert_eq!(picture::list(List::Waiting), Held::Read(vec![]));
    assert_eq!(picture::as_of(&Part::SIGNED_IN), 38);
    assert!(picture::to_read(&Part::SIGNED_IN).is_empty());
}

/// THE FAULTS THIS CATCHES: an answer of an earlier block put over what is
/// held of a later one (a node that is behind says the state before: the
/// account's page would go back to it); and the part counted as read by
/// that answer, though the event that had it read is of a block the answer
/// is not of.
#[test]
fn an_answer_of_an_earlier_block_than_what_is_held_is_dropped() {
    let request = own_request("frank");
    let mut host = Host::start_as("frank", &[answer(&request, own_answer("frank"))]);
    let frank = picture::own();
    assert!(matches!(frank, Held::Read(Some(_))));
    assert_eq!(picture::as_of(&[Part::Own]), 40);

    // An event of block 42; the node that is asked is at block 39, where
    // the service held no record of frank.
    let block = host.next_block(vec![changed("frank")]);
    assert_eq!(block, 42);
    host.answers(&request, no_record());
    host.stamps = [39].into();
    assert_eq!(host.ensure(&[Part::Own]), Some(false));
    assert_eq!(host.read_since(), [at(&request, 42)]);
    assert_eq!(picture::own(), frank);
    assert_eq!(picture::as_of(&[Part::Own]), 40);
    assert_eq!(picture::to_read(&[Part::Own]), [Part::Own]);

    // Asked again, the node has caught up.
    host.answers(&request, own_answer("frank"));
    assert_eq!(host.ensure(&[Part::Own]), Some(true));
    assert_eq!(host.read_since(), [at(&request, 42)]);
    assert_eq!(picture::own(), frank);
    assert_eq!(picture::as_of(&[Part::Own]), 42);
    assert!(picture::to_read(&[Part::Own]).is_empty());
}

/// THE FAULTS THIS CATCHES: a read that failed told as an empty list or as
/// "no record" (a partner would be shown that nothing waits); the
/// service's refusal handed on in the service's words, or without its
/// kind; a failed read asked again with every block; and a failure that
/// stays for good: what marks the part (a query that is opened, an event
/// that names an account) has it read once more.
#[test]
fn a_read_that_fails_is_held_as_the_failure_until_something_has_it_read_again() {
    let (mut host, [_, accounts, waiting]) = pat();
    // The service refuses the list (it answers it to the partner's own
    // session alone): the file's refusal.
    host.answers(&accounts, refusal_of(List::Accounts));
    assert_eq!(host.ensure(&[Part::Accounts]), Some(true));
    let Held::Failed(why) = picture::list(List::Accounts) else {
        panic!("the refusal is what is held");
    };
    assert_eq!(
        (why.kind(), why.text()),
        (kind::NOT_SIGNED_IN, "You are not signed in as pat.")
    );
    // The host could not make the call.
    host.says(
        &waiting,
        Says::Fails("host: the node was not reached".to_string()),
    );
    assert_eq!(host.ensure(&[Part::Waiting]), Some(true));
    let Held::Failed(why) = picture::list(List::Waiting) else {
        panic!("the failure is what is held");
    };
    assert_eq!(
        (why.kind(), why.text()),
        (kind::HOST, "the node was not reached")
    );
    assert_eq!(host.read_since(), [now(&accounts), now(&waiting)]);

    // Neither is asked again because it is asked for, or because blocks pass.
    for _ in 0..3 {
        host.next_block(vec![]);
        assert_eq!(host.ensure(&Part::SIGNED_IN), Some(false));
    }
    assert!(host.read_since().is_empty());

    // Whoever knows that it may be otherwise now marks it: read once.
    host.answers(&waiting, page(List::Waiting, WAITING));
    picture::stale(&[Part::Waiting], 0);
    assert_eq!(host.ensure(&Part::SIGNED_IN), Some(true));
    assert_eq!(host.read_since(), [now(&waiting)]);
    assert_eq!(
        picture::list(List::Waiting),
        Held::Read(listed(List::Waiting, WAITING))
    );
    assert!(matches!(picture::list(List::Accounts), Held::Failed(_)));

    // And so does an event that names an account.
    host.answers(&accounts, page(List::Accounts, ALL_ON_ONE_PAGE));
    let block = host.next_block(vec![changed("grace")]);
    assert_eq!(host.ensure(&Part::SIGNED_IN), Some(true));
    assert_eq!(
        host.read_since(),
        [at(&accounts, block), at(&waiting, block)]
    );
    assert_eq!(
        picture::list(List::Accounts),
        Held::Read(listed(List::Accounts, ALL_ON_ONE_PAGE))
    );
}

/// THE FAULT THIS CATCHES: something asked of the host, or followed, with
/// nobody signed in: there is no account to ask about.
#[test]
fn with_nobody_signed_in_nothing_is_followed_and_nothing_is_asked() {
    let mut host = Host::held("", &[]);
    assert!(host.subscriptions.is_empty());
    assert!(!picture::followed());
    assert_eq!(host.ensure(&Part::SIGNED_IN), Some(false));
    assert!(host.reads.is_empty() && host.queries.is_empty() && host.other.is_empty());
    assert_eq!(picture::own(), Held::Nothing);
}

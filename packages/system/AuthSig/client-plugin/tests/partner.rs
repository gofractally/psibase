//! WHAT A RECOVERY PARTNER ANSWERS, SENT BY AUTH-SIG'S PLUGIN
//! (gofractally/psibase#2712): `confirm`, `reject`, `end_pause`, `unfreeze`
//! and `reject_recovery`. Against a played host: no node and no broker.
//!
//! Held here:
//! - WHAT IS SENT: one transaction of ONE action of auth-sig, handed to the
//!   host by `submit` and in no other way. That is the call by which a
//!   plugin sends its own service's action as the signed-in account: an
//!   action as a plugin hands it over has a name and arguments and nothing
//!   else, and the host names the sender. The action is about the account
//!   THE CALL names and the set of new keys the call names, whatever the
//!   plugin holds: the page shows the person an account and a set, and
//!   what the page shows is what is sent;
//! - THE BYTES: the action's name and its packed arguments are those of the
//!   service's own file (packages/system/AuthSig/test/vectors/
//!   partner-actions.json), which the service's test writes from actions
//!   the running service applied. In the other tests an action is read by
//!   its layout, written out here ([`about`]);
//! - WHAT IS ANSWERED: the transaction and the block it was applied in; a
//!   refusal as the host said it, with its kind;
//! - WHAT THE PLUGIN THEN HOLDS: what the action changed is read again at
//!   the action's block, with no event needed (while the events are not
//!   followed none comes); a refused action has nothing read;
//! - WHO MAY CALL: auth-sig's own view, each of the five; nobody else, and
//!   nobody while nobody is signed in.
//!
//! The older plugin (`/plugin.wasm`, interface `partner`) took these five
//! from another app too, where the person had given that app its highest
//! trust. This one does not: the host signs an action of an `auth-` service
//! only for that service's own page
//! (doc/src/specifications/app-architecture/client-plugins/signing.md,
//! "Restricted services"), and the plugin says so before anything is sent.

mod common;

use auth_sig_client_plugin::api::api::args as method;
use auth_sig_client_plugin::api::Applied;
use auth_sig_client_plugin::picture::Part;
use auth_sig_record::List;
use common::{
    at, changed, checker_list, list_case, list_request, member, no_record, now, number, own_answer,
    own_request, pages_of, text, transaction_id, unhex, Host, Prepared, Says, SERVICE,
};
use psibase_client_plugin::envelope::HOST;
use psibase_client_plugin::host::Action;
use psibase_client_plugin::kind;
use psibase_client_plugin::{method, AccountNumber, MethodNumber};
use serde_json::{json, Value};

const ACTIONS: &str = include_str!("../../test/vectors/partner-actions.json");

/// The five calls: the plugin's call, the service's action it sends, and
/// whether it names a set of new keys.
const CALLS: [(&str, MethodNumber, bool); 5] = [
    ("confirm", method!("confirm"), false),
    ("reject", method!("reject"), false),
    ("end_pause", method!("endPause"), false),
    ("unfreeze", method!("unfreeze"), true),
    ("reject_recovery", method!("rejectRecovery"), true),
];

/// The arguments of `call`, as a view packs them: the account, and the id
/// of the set of new keys where the call names one.
fn asked(call: &str, account: &str, set: u32) -> Vec<u8> {
    let account = account.to_string();
    match call {
        "confirm" => psio::to_pssz(&method::confirm { account }),
        "reject" => psio::to_pssz(&method::reject { account }),
        "end_pause" => psio::to_pssz(&method::end_pause { account }),
        "unfreeze" => psio::to_pssz(&method::unfreeze {
            account,
            request_id: set,
        }),
        "reject_recovery" => psio::to_pssz(&method::reject_recovery {
            account,
            request_id: set,
        }),
        other => panic!("no call `{other}`"),
    }
}

/// What an action is: its number, the number of the account it is about, and
/// the id of the set of new keys where it names one. READ BY THE LAYOUT OF
/// ITS PACKED ARGUMENTS, written out here and taken from nothing of the
/// plugin: the size of the fixed part (8; 12 with an id) in ONE byte, as
/// of every record that is never longer than 255 bytes; the account's
/// number; the id; each least significant byte first, and nothing else.
fn about(action: &Action) -> (MethodNumber, u64, Option<u32>) {
    let data = &action.data;
    let set = match data.len() {
        9 => {
            assert_eq!(data[0], 8, "{data:02x?}");
            None
        }
        13 => {
            assert_eq!(data[0], 12, "{data:02x?}");
            Some(u32::from_le_bytes(data[9..].try_into().unwrap()))
        }
        _ => panic!("no arguments of a partner's action: {data:02x?}"),
    };
    let account = u64::from_le_bytes(data[1..9].try_into().unwrap());
    (action.method, account, set)
}

/// The one transaction that was submitted since last asked: its one action.
fn sent(host: &mut Host) -> Action {
    let mut transactions = std::mem::take(&mut host.submitted);
    assert_eq!(transactions.len(), 1, "one transaction: {transactions:?}");
    let mut actions = transactions.remove(0);
    assert_eq!(actions.len(), 1, "of one action: {actions:?}");
    actions.remove(0)
}

// --------------------------------------------------------------- the hosts

/// The names of the file's cases of the two lists.
const ALL_ON_ONE_PAGE: &str = "every account of the partner, on one page";
const WAITING: &str =
    "the accounts that wait for the partner: one paused, one frozen with two sets of new keys";
const NOTHING_WAITS: &str = "nothing waits for the partner";

fn answer(request: &[u8], answer: Vec<u8>) -> (Vec<u8>, Says) {
    (request.to_vec(), Says::Answer(answer))
}

/// The one page of a case of the record file that has one.
fn page(list: List, case: &str) -> Vec<u8> {
    let pages = pages_of(&list_case(list, case));
    assert_eq!(pages.len(), 1, "{case}");
    pages[0].clone()
}

/// `pat` signed in, the recovery partner of the record file's three
/// accounts (`heidi`, who waits for nothing; `grace`, paused; `frank`,
/// frozen, with the sets of new keys 1 and 3): the service answers pat's
/// two lists with the file's pages and `frank`'s record to whoever asks.
/// The host, and the requests of the two lists and of `frank`'s record.
fn pat() -> (Host, [Vec<u8>; 3]) {
    let own = own_request("pat");
    let accounts = list_request(List::Accounts, "pat");
    let waiting = list_request(List::Waiting, "pat");
    let frank = own_request("frank");
    let mut host = Host::start_as(
        "pat",
        &[
            answer(&own, no_record()),
            answer(&accounts, page(List::Accounts, ALL_ON_ONE_PAGE)),
            answer(&waiting, page(List::Waiting, WAITING)),
            answer(&frank, own_answer("frank")),
        ],
    );
    host.checker_list = checker_list(&[(
        "verify-r1",
        "98a79e4eef215b729d0f5543a5ac04394766dd44f1ead41ac172840218ec8211",
    )]);
    (host, [accounts, waiting, frank])
}

/// What the view is answered for a call that was applied.
fn applied(host: &mut Host, call: &str, account: &str, set: u32) -> Applied {
    let answer = host
        .view(call, asked(call, account, set))
        .unwrap_or_else(|why| panic!("{call}: {why}"));
    psio::from_pssz(&answer).unwrap()
}

// --------------------------------------------------------------- the tests

/// THE FAULTS THIS CATCHES: an action about another account than the call
/// names (the signed-in account; the first account of a list that is held;
/// the account of the call before); another set of new keys than the call
/// names (the first that is held; none); two actions, or none; another of
/// the service's actions; a transaction handed to the host another way
/// than as the signed-in account's own (under a standing permission, as a
/// part of a shared transaction, as another service's action); the answer
/// of another transaction, or of no block.
#[test]
fn each_call_is_one_action_about_the_account_and_the_set_the_call_names() {
    let (mut host, _) = pat();
    // What the plugin holds, so that there is something a call could be
    // mistaken to be about: both of pat's lists, in which grace is the
    // first that waits and frank's first set of new keys is 1.
    assert_eq!(host.ensure(&[Part::Accounts, Part::Waiting]), Some(true));
    host.read_since();

    for (nth, (call, action, account, set)) in [
        // (an account that waits for nothing)
        ("confirm", method!("confirm"), "heidi", None),
        ("reject", method!("reject"), "frank", None),
        // (an account of no list that is held)
        ("end_pause", method!("endPause"), "olive", None),
        // (the second of frank's sets)
        ("unfreeze", method!("unfreeze"), "frank", Some(3)),
        // (a set nothing that is held has)
        (
            "reject_recovery",
            method!("rejectRecovery"),
            "grace",
            Some(7),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let block = host.block + 1;
        let answered = applied(&mut host, call, account, set.unwrap_or(0));
        assert_eq!(
            answered,
            Applied {
                transaction: transaction_id(nth + 1),
                block,
            },
            "{call}"
        );
        assert_eq!(
            about(&sent(&mut host)),
            (action, number(account), set),
            "{call}"
        );
        // Nothing else was asked of the host: no transaction another way,
        // and nothing read on the way (no list is asked whose account it
        // is; the chain says who is the account's partner).
        assert!(host.other.is_empty(), "{call}: {:?}", host.other);
        assert!(host.read_since().is_empty(), "{call}");
    }
    assert!(host.queries.is_empty());
}

/// THE FAULTS THIS CATCHES: an account whose number is a hash of its
/// spelling that a partner cannot act on (a list names it by the text of
/// its number, `#...`, and the call must take that text); a name read as
/// another account's number; an empty account taken to be the signed-in
/// one, or the one last shown (a `status` with no account is the person's
/// own: an action with none is nobody's); text that is no account sent to
/// the chain as some number.
#[test]
fn the_account_is_the_calls_by_its_number_and_a_call_that_names_none_sends_nothing() {
    let (mut host, _) = pat();
    const HASHED: &str = "abcdefghijklmnopqrstuvwx";
    let hashed = AccountNumber::from_text(HASHED).unwrap();
    assert!(hashed.is_hashed());
    let as_listed = hashed.text();
    assert!(as_listed.starts_with('#'), "{as_listed}");

    // By its spelling, and by the text of its number as a list says it.
    for spelled in [HASHED, as_listed.as_str()] {
        applied(&mut host, "end_pause", spelled, 0);
        assert_eq!(
            about(&sent(&mut host)),
            (method!("endPause"), hashed.value, None),
            "{spelled}"
        );
    }

    // No account: refused in words, each call, and nothing is sent.
    for (call, _, _) in CALLS {
        for none in ["", "Not A Name", "frank,grace", "#frank"] {
            assert_eq!(
                host.view(call, asked(call, none, 1)).unwrap_err(),
                format!("{none:?} is not an account"),
                "{call}"
            );
        }
    }
    assert!(host.submitted.is_empty() && host.other.is_empty());
    assert!(host.reads.is_empty() && host.queries.is_empty());
}

/// THE FAULTS THIS CATCHES: an applied action after which the partner's
/// own page goes on showing the account as waiting (until an event comes;
/// while the events are not followed, for good); what it changed read at
/// no block (a node that is behind answers it from before the action), or
/// read a second time when the event of the same block arrives; a list
/// read that no open query selects; a refused action that has anything
/// read; a refusal in other words than the host's, or without its kind.
#[test]
fn an_applied_action_has_what_it_changed_read_at_its_block_and_a_refused_one_nothing() {
    let (mut host, [_, waiting, frank]) = pat();
    // Two pages are open: the accounts that wait for pat, and frank's own.
    let waits = Prepared::new("{ waiting { account state recoveryRequests { id } } }");
    let list = host.watch(&waits, "{}");
    let first = host.item(list);
    let both = json!({ "waiting": [
        {"account": "grace", "state": "paused", "recoveryRequests": []},
        {"account": "frank", "state": "frozen", "recoveryRequests": [{"id": 1}, {"id": 3}]},
    ] });
    assert_eq!(waits.data(&first.answer), both);
    let status = Prepared::new(r#"{ status(account: "frank") { state } }"#);
    let one = host.watch(&status, "{}");
    assert!(host.item(one).followed);
    let read = host.read_since();
    assert!(
        read.len() == 2 && read.contains(&now(&waiting)) && read.contains(&now(&frank)),
        "{read:?}"
    );

    // THE CHAIN REFUSES (frank has nothing pending): the refusal as the
    // host said it, kind and sentence. Nothing is read, nothing is said.
    const REFUSAL: &str = "chain: account has no pending change";
    host.refusals.push_back(REFUSAL.to_string());
    assert_eq!(
        host.view("confirm", asked("confirm", "frank", 0))
            .unwrap_err(),
        REFUSAL
    );
    assert_eq!(
        about(&sent(&mut host)),
        (method!("confirm"), number("frank"), None)
    );
    assert!(host.read_since().is_empty());
    assert!(host.items(list).is_empty() && host.items(one).is_empty());

    // APPLIED: frank is let back in. No event has come. The list and
    // frank's record are read again, at the block the action was applied
    // in, and each page is answered as of it. The list of all of pat's
    // accounts, which no open query selects, is not read. (What the node
    // answers after it is the file's other case of the list: this is a
    // test of what is read and when.)
    host.answers(&waiting, page(List::Waiting, NOTHING_WAITS));
    let block = host.block + 1;
    assert_eq!(applied(&mut host, "unfreeze", "frank", 3).block, block);
    let read = host.read_since();
    assert!(
        read.len() == 2 && read.contains(&at(&waiting, block)) && read.contains(&at(&frank, block)),
        "{read:?}"
    );
    let item = host.item(list);
    assert_eq!(waits.data(&item.answer), json!({ "waiting": [] }));
    assert_eq!((item.block, item.followed), (block, true));
    assert_eq!(host.item(one).block, block);
    // The service's event of that block arrives: what is held is as of
    // that block already. Nothing is read again, and nothing is said.
    host.events_of_this_block(vec![changed("frank")]);
    assert!(host.read_since().is_empty());
    assert!(host.items(list).is_empty() && host.items(one).is_empty());

    // THE EVENTS ARE NOT FOLLOWED (the connection is lost; the host holds
    // the next subscription): no event will say what the person's own
    // action changed. It is read all the same, and the pages say what was
    // read, as of the action's block, and that they are not followed.
    host.hold_subscriptions = true;
    host.end_subscription(kind::LOST);
    assert!(!host.item(list).followed && !host.item(one).followed);
    assert!(host.read_since().is_empty());
    host.answers(&waiting, page(List::Waiting, WAITING));
    let block = host.block + 1;
    assert_eq!(
        applied(&mut host, "reject_recovery", "frank", 1).block,
        block
    );
    let read = host.read_since();
    assert!(
        read.len() == 2 && read.contains(&at(&waiting, block)) && read.contains(&at(&frank, block)),
        "{read:?}"
    );
    let item = host.item(list);
    assert_eq!(waits.data(&item.answer), both);
    assert_eq!((item.block, item.followed), (block, false));
    assert_eq!(host.item(one).block, block);
}

/// THE FAULT THIS CATCHES: an action the node applied in a block it did
/// not name answered as applied in some block (the one before; the one the
/// plugin last heard of), or what it changed not read because no block
/// says from when.
#[test]
fn where_the_node_names_no_block_the_answer_names_none_and_what_changed_is_read() {
    let (mut host, [_, waiting, _]) = pat();
    let waits = Prepared::new("{ waiting { account } }");
    let list = host.watch(&waits, "{}");
    host.item(list);
    host.read_since();

    host.says_no_block = true;
    host.answers(&waiting, page(List::Waiting, NOTHING_WAITS));
    assert_eq!(
        applied(&mut host, "end_pause", "grace", 0),
        Applied {
            transaction: transaction_id(1),
            block: 0,
        }
    );
    // Read at whatever block the node is at.
    assert_eq!(host.read_since(), [now(&waiting)]);
    assert_eq!(
        waits.data(&host.item(list).answer),
        json!({ "waiting": [] })
    );
}

/// WHAT A CALLER THE CALLS ARE NOT FOR IS ANSWERED: this sentence and no
/// other. It is written out here, not taken from what is tested.
const RULE: &str = "this is for auth-sig's own view: the account's sign-in and security page";

/// Every caller that is not one of auth-sig's own views: who sent the
/// request, and the app whose view began the chain of requests.
const NOT_THE_OWN_VIEW: [(&str, &str, &str); 6] = [
    (
        "shop",
        "shop",
        "another app's plugin, asked by its own page",
    ),
    (
        "shop",
        SERVICE,
        "another app's plugin, in a chain auth-sig's own view began",
    ),
    ("shop/view", "shop", "another app's view"),
    (SERVICE, SERVICE, "a plugin that is no view, of this app"),
    (SERVICE, "shop", "this app's plugin, for another app's page"),
    (HOST, SERVICE, "the host"),
];

/// `call` from every caller it is not for: each is told the rule's
/// sentence, nothing is handed to the host for it, and nothing is asked.
/// The view it is for has the action sent.
fn only_the_own_view(call: &str, action: MethodNumber) {
    let (mut host, _) = pat();
    for (from, origin, who) in NOT_THE_OWN_VIEW {
        assert_eq!(
            host.call_on(origin, from, call, asked(call, "frank", 3))
                .unwrap_err(),
            RULE,
            "{call}: {who}"
        );
    }
    assert!(host.submitted.is_empty(), "{call}: {:?}", host.submitted);
    assert!(host.other.is_empty() && host.reads.is_empty() && host.queries.is_empty());

    applied(&mut host, call, "frank", 3);
    assert_eq!(about(&sent(&mut host)).0, action, "{call}");
}

/// THE FAULT THESE FIVE CATCH, each for its call: an app the person has
/// open (its plugin or its view, in whatever chain of requests) that has
/// the person's partner answer sent: a pending change of somebody's owner
/// key confirmed, a frozen account let back in with keys of the app's
/// choosing among those that wait. The host would refuse to sign it for
/// another app's page; the plugin does not get that far.
#[test]
fn confirm_is_sent_for_auth_sigs_own_view_and_for_nobody_else() {
    only_the_own_view("confirm", method!("confirm"));
}

#[test]
fn reject_is_sent_for_auth_sigs_own_view_and_for_nobody_else() {
    only_the_own_view("reject", method!("reject"));
}

#[test]
fn end_pause_is_sent_for_auth_sigs_own_view_and_for_nobody_else() {
    only_the_own_view("end_pause", method!("endPause"));
}

#[test]
fn unfreeze_is_sent_for_auth_sigs_own_view_and_for_nobody_else() {
    only_the_own_view("unfreeze", method!("unfreeze"));
}

#[test]
fn reject_recovery_is_sent_for_auth_sigs_own_view_and_for_nobody_else() {
    only_the_own_view("reject_recovery", method!("rejectRecovery"));
}

/// THE FAULT THIS CATCHES: an action handed to the host with nobody signed
/// in (it has no sender), or such a call left without an answer.
#[test]
fn with_nobody_signed_in_nothing_is_sent() {
    let mut host = Host::held("", &[]);
    for (call, _, _) in CALLS {
        assert_eq!(
            host.view(call, asked(call, "frank", 3)).unwrap_err(),
            "not-signed-in: sign in first",
            "{call}"
        );
    }
    assert!(host.submitted.is_empty() && host.other.is_empty());
    assert!(host.subscriptions.is_empty() && host.reads.is_empty());
}

/// THE FAULTS THIS CATCHES: an action under another name than the
/// service's; arguments packed otherwise than the service's declaration
/// packs them (the members in another order, an id of another width, the
/// account as its text), which the chain refuses or, worse, reads as
/// another account.
#[test]
fn each_action_is_the_bytes_of_auth_sigs_own_vector() {
    // The file states an action by its name: the number of that name is
    // what is held against the number sent.
    let stated = |case: &Value| {
        let name = text(case, "method");
        let number = MethodNumber::from_name(name);
        assert_ne!(number.value, 0, "{name:?} is no method's name");
        number
    };
    let file: Value = serde_json::from_str(ACTIONS).expect("the vector file is JSON");
    let cases = member(&file, "cases").as_array().expect("`cases`");
    // Each of the five actions has its case.
    let mut in_file: Vec<MethodNumber> = cases.iter().map(stated).collect();
    let mut sends: Vec<MethodNumber> = CALLS.iter().map(|(_, action, _)| *action).collect();
    in_file.sort();
    sends.sort();
    assert_eq!(in_file, sends, "the cases of the file");

    let (mut host, _) = pat();
    for case in cases {
        let said = text(case, "name");
        let action = stated(case);
        let (call, _, names_a_set) = CALLS
            .into_iter()
            .find(|(_, of, _)| *of == action)
            .expect("one of the five");
        let set = case.get("requestId").and_then(Value::as_u64);
        assert_eq!(set.is_some(), names_a_set, "{said}");
        let set = set.map_or(0, |id| u32::try_from(id).expect("an id"));
        applied(&mut host, call, text(case, "account"), set);
        let sent = sent(&mut host);
        assert_eq!(sent.method, action, "{said}");
        assert_eq!(sent.data, unhex(text(case, "data")), "{said}");
    }
}

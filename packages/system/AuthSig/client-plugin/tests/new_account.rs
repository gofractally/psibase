//! AN ACCOUNT MADE ON TWO PUBLIC KEYS, SENT BY AUTH-SIG'S PLUGIN
//! (gofractally/psibase#2712): `new_account(name, owner_key, active_key)`.
//! Against a played host: no node and no broker.
//!
//! On a chain where nobody signs up by themselves, whoever runs it makes an
//! account for a person on that person's two public keys, as text, with no
//! key file. The maker is the signed-in account, and it becomes the new
//! account's recovery partner.
//!
//! Held here:
//! - WHAT IS SENT: one transaction of ONE action of auth-sig, `newAccount`,
//!   handed to the host by `submit` and in no other way: the name the call
//!   gave, by its number; the two keys' bytes as the texts said them; the
//!   sequence value 0 and no checker named, for each; and as recovery
//!   partner THE SIGNED-IN ACCOUNT, which no argument can name;
//! - THE BYTES: the action's packed arguments are read here BY THEIR
//!   LAYOUT, written out in this file ([`made`]) and taken from nothing of
//!   the plugin. The layout is held to the one vector the tree has of this
//!   action (libraries/psibase/common/tests/rust-twins.json, the call
//!   `newAccount` of `auth-sig`, which the chain's two libraries are both
//!   held to), and so is the plugin's packer. The service's own vector
//!   file (test/vectors/partner-actions.json) has no case of this action:
//!   its writer is the service's test, which is not this crate's to change;
//! - WHAT IS ANSWERED: the account, the transaction and the block it was
//!   made in; a refusal of the chain's as the host said it, with its kind;
//!   and of a name that exists, a sentence for a person, with that kind;
//! - WHAT IS REFUSED BEFORE ANYTHING IS SENT, in words: text that is no
//!   key; the same key twice; a name that is no account's name at all; a
//!   name whose account is being made. What a name may be is NOT kept
//!   here a second time: every other name is the chain's to refuse;
//! - WHAT THE PLUGIN THEN HOLDS: the maker is the recovery partner of one
//!   more account, so the list of its accounts is read again at the
//!   action's block, and so is the new account's record where a query that
//!   is open selects it. The list of those that wait is not: an account
//!   that was just made waits for nothing;
//! - WHO MAY CALL: auth-sig's own view, with somebody signed in.

mod common;

use auth_sig_client_plugin::api::api::args as method;
use auth_sig_client_plugin::api::Created;
use auth_sig_client_plugin::KeySpec;
use auth_sig_record::List;
use common::{
    at, changed, checker_list, list_case, list_request, no_record, now, number, own_answer,
    own_request, pages_of, pem, short, short_of_the_other, spki, text, transaction_id, unhex,
    whole, Host, Prepared, Says, K1, K1_G, P256, P256_G, P384, SERVICE, VIEW,
};
use psibase_client_plugin::envelope::{HOST, OK};
use psibase_client_plugin::host::Action;
use psibase_client_plugin::method;
use serde_json::{json, Value};

/// The arguments of the call, as a view packs them.
fn asked(name: &str, owner_key: &str, active_key: &str) -> Vec<u8> {
    psio::to_pssz(&method::new_account {
        name: name.to_string(),
        owner_key: owner_key.to_string(),
        active_key: active_key.to_string(),
    })
}

// ------------------------------------------------- the action, by its layout

/// A key as `newAccount` takes one.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Spec {
    key: Vec<u8>,
    seq: u64,
    verifier: Option<u64>,
}

/// What an action `newAccount` says.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Made {
    name: u64,
    owner: Spec,
    active: Spec,
    partner: Option<u64>,
}

fn u32_at(data: &[u8], at: usize) -> usize {
    u32::from_le_bytes(data[at..at + 4].try_into().expect("four bytes")) as usize
}

fn u64_at(data: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(data[at..at + 8].try_into().expect("eight bytes"))
}

/// A key as `newAccount` takes one, READ BY THE LAYOUT OF ITS BYTES,
/// written out here: the size of the fixed part in four bytes (a record
/// with bytes of any length in it); then, from where the fixed part
/// starts: where the key's bytes start (four bytes), the sequence value
/// (eight), and ONLY WHERE A CHECKER IS NAMED where its number starts
/// (four), which is where the key's bytes end. A last member that is none
/// is left out of the fixed part, so that is 12 bytes or 16. The key's
/// bytes have no length before them: they end where the next member
/// starts, or the record. Every number least significant byte first.
fn spec(data: &[u8]) -> Spec {
    let fixed = u32_at(data, 0);
    let body = &data[4..];
    assert!(fixed == 12 || fixed == 16, "{data:02x?}");
    let key_at = u32_at(body, 0);
    assert_eq!(key_at, fixed, "{data:02x?}");
    let (key_end, verifier) = match fixed {
        16 => {
            let at = u32_at(body, 12);
            assert_eq!(body.len(), at + 8, "{data:02x?}");
            (at, Some(u64_at(body, at)))
        }
        _ => (body.len(), None),
    };
    Spec {
        key: body[key_at..key_end].to_vec(),
        seq: u64_at(body, 4),
        verifier,
    }
}

/// The arguments of `newAccount`, READ BY THEIR LAYOUT, written out here
/// and taken from nothing of the plugin: the size of the fixed part in
/// four bytes; then, from where the fixed part starts: the name's number
/// (eight bytes), where the owner key starts and where the active key
/// starts (four each), and ONLY WHERE A PARTNER IS NAMED where its number
/// starts (four): 16 bytes or 20. Each key ([`spec`]) ends where the next
/// member starts, or the arguments.
fn made(data: &[u8]) -> Made {
    let fixed = u32_at(data, 0);
    let body = &data[4..];
    assert!(fixed == 16 || fixed == 20, "{data:02x?}");
    let owner_at = u32_at(body, 8);
    assert_eq!(owner_at, fixed, "{data:02x?}");
    let active_at = u32_at(body, 12);
    let (end, partner) = match fixed {
        20 => {
            let at = u32_at(body, 16);
            assert_eq!(body.len(), at + 8, "{data:02x?}");
            (at, Some(u64_at(body, at)))
        }
        _ => (body.len(), None),
    };
    Made {
        name: u64_at(body, 0),
        owner: spec(&body[owner_at..active_at]),
        active: spec(&body[active_at..end]),
        partner,
    }
}

/// A key that is sent with the sequence value 0 and no checker named.
fn plain(key: &[u8]) -> Spec {
    Spec {
        key: key.to_vec(),
        seq: 0,
        verifier: None,
    }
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

fn answer(request: &[u8], answer: Vec<u8>) -> (Vec<u8>, Says) {
    (request.to_vec(), Says::Answer(answer))
}

/// `pat` signed in, of whom the service holds no record.
fn pat() -> Host {
    Host::start_as("pat", &[answer(&own_request("pat"), no_record())])
}

/// Two good keys of two kinds, as bytes: the owner's and the active one.
fn two_keys() -> (Vec<u8>, Vec<u8>) {
    (spki(&P256, &whole(P256_G)), spki(&K1, &whole(K1_G)))
}

/// What the view is answered for a call that made an account.
fn create(host: &mut Host, name: &str, owner: &[u8], active: &[u8]) -> Created {
    let answer = host
        .view("new_account", asked(name, &pem(owner), &pem(active)))
        .unwrap_or_else(|why| panic!("{name}: {why}"));
    psio::from_pssz(&answer).unwrap()
}

/// The reply to `request`, if it has come: the answer's bytes, or the
/// failure's words.
fn reply(host: &mut Host, request: u64) -> Option<Result<Vec<u8>, String>> {
    host.reply(request).map(|reply| match reply.method == OK {
        true => Ok(reply.body),
        false => Err(psio::from_pssz::<String>(&reply.body).unwrap()),
    })
}

// --------------------------------------------------------------- the tests

/// THE FAULTS THIS CATCHES: an account made with no recovery partner, or
/// with another than its maker (the new account itself, a fixed account);
/// the two keys the other way round (the key meant for every day then
/// owns the account); a key sent as other bytes than its text says (the
/// text re-encoded, a short point written out whole); a sequence value or
/// a checker of the plugin's choosing; another name; two actions, or
/// another of the service's actions; a transaction handed over another way
/// than as the signed-in account's own; the answer of another account,
/// transaction or block, or of some block where the node named none.
#[test]
fn the_call_is_one_action_new_account_on_the_two_keys_with_the_maker_as_recovery_partner() {
    let mut host = pat();
    let (owner, active) = two_keys();

    // The owner key as it is printed; the active key pasted on one line.
    let block = host.block + 1;
    let answer = host
        .view(
            "new_account",
            asked(
                "newcomer-01",
                &pem(&owner),
                &pem(&active).replace('\n', " "),
            ),
        )
        .unwrap();
    assert_eq!(
        psio::from_pssz::<Created>(&answer).unwrap(),
        Created {
            account: "newcomer-01".to_string(),
            transaction: transaction_id(1),
            block,
        }
    );
    let action = sent(&mut host);
    assert_eq!(action.method, method!("newAccount"));
    assert_eq!(
        made(&action.data),
        Made {
            name: number("newcomer-01"),
            owner: plain(&owner),
            active: plain(&active),
            partner: Some(number("pat")),
        }
    );
    // Nothing else was asked of the host: no transaction another way, and
    // nothing read on the way (whether the name is free is the chain's to
    // say).
    assert!(host.other.is_empty(), "{:?}", host.other);
    assert!(host.read_since().is_empty() && host.queries.is_empty());

    // Keys written short are sent as they were written: the bytes of the
    // text and no others. And a node that names no block: the answer
    // names none.
    let (owner, active) = (spki(&K1, &short(K1_G)), spki(&P256, &short(P256_G)));
    host.says_no_block = true;
    assert_eq!(
        create(&mut host, "newcomer-02", &owner, &active),
        Created {
            account: "newcomer-02".to_string(),
            transaction: transaction_id(2),
            block: 0,
        }
    );
    assert_eq!(
        made(&sent(&mut host).data),
        Made {
            name: number("newcomer-02"),
            owner: plain(&owner),
            active: plain(&active),
            partner: Some(number("pat")),
        }
    );
}

/// THE FAULTS THIS CATCHES: arguments packed otherwise than the service's
/// declaration packs them (the members in another order, a key with its
/// length before it, a member that is none written out, the sequence value
/// in another width), which the chain refuses or, worse, reads as another
/// account or key; and a layout written out in this file that is not the
/// action's, so that the other tests would read what is sent wrongly.
#[test]
fn the_arguments_are_packed_as_the_one_vector_of_the_action_has_them() {
    let twins: Value = serde_json::from_str(
        &std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../../libraries/psibase/common/tests/rust-twins.json"
        ))
        .expect("the twins file"),
    )
    .expect("JSON");
    let calls: Vec<&Value> = twins["calls"]
        .as_array()
        .expect("`calls`")
        .iter()
        .filter(|call| call["interface"] == SERVICE && call["method"] == "newAccount")
        .collect();
    assert_eq!(calls.len(), 1, "the one call of the action");
    let bytes = unhex(text(calls[0], "pssz"));
    // The file's one key.
    let keys: Vec<&Value> = twins["vectors"]
        .as_array()
        .expect("`vectors`")
        .iter()
        .filter(|vector| vector["type"] == "SubjectPublicKeyInfo")
        .collect();
    assert_eq!(keys.len(), 1);
    let key = unhex(text(keys[0], "pssz"));

    // WHAT THE CALL OF THE FILE IS, as its maker has it
    // (libraries/psibase/common/tests/rust_twins.cpp): the account alice,
    // on that key with the sequence value 7 and the checker verify-r1 as
    // owner key, on that key with neither as active key, with bob as
    // recovery partner.
    let checked = Spec {
        key: key.clone(),
        seq: 7,
        verifier: Some(number("verify-r1")),
    };
    assert_eq!(
        made(&bytes),
        Made {
            name: number("alice"),
            owner: checked.clone(),
            active: plain(&key),
            partner: Some(number("bob")),
        },
        "the layout written out in this file"
    );
    // The plugin packs those values to those bytes.
    let packed = auth_sig_client_plugin::new_account_arguments(
        number("alice"),
        KeySpec {
            key: key.clone(),
            seq: 7,
            verifier: checked.verifier,
        },
        KeySpec {
            key,
            seq: 0,
            verifier: None,
        },
        Some(number("bob")),
    );
    assert_eq!(packed, bytes);
}

/// WHAT IS SAID OF A KEY THAT IS NONE, AND OF ONE KEY GIVEN TWICE: these
/// sentences and no others. `which` is `owner` or `active`. They are
/// written out here, not taken from what is tested.
fn no_block(which: &str) -> String {
    format!(
        "The {which} key is not a public key as \"psicl key public\" prints one: a block of text from the line -----BEGIN PUBLIC KEY----- to the line -----END PUBLIC KEY-----."
    )
}

fn not_base64(which: &str) -> String {
    format!(
        "The {which} key cannot be read: what stands between its first line and its last is not base64. Copy the whole block again."
    )
}

fn other_kind(which: &str) -> String {
    format!(
        "The {which} key is not a P-256 key and not a secp256k1 key. An account is made on keys of those two kinds only."
    )
}

const THE_SAME_KEY: &str = "The owner key and the active key must be two different keys.";

/// THE FAULTS THIS CATCHES: an account made on something that is no key of
/// the two kinds (the chain refuses it in a sentence for who builds a
/// service, after the person approved the transaction; or stores a key
/// nothing can sign for); a refusal that does not say WHICH of the two
/// keys is wrong, or what is wrong with it; an account whose owner key is
/// its everyday key, because one key was pasted twice (as the same text,
/// on one line, or written the other way); two keys that only share bytes
/// refused as one.
#[test]
fn what_is_no_key_and_one_key_given_twice_are_refused_in_words_and_nothing_is_sent() {
    let mut host = pat();
    let (owner, active) = two_keys();
    let (good, other) = (pem(&owner), pem(&active));
    let private = good.replace("PUBLIC", "PRIVATE");
    let bare: String = good
        .lines()
        .filter(|line| !line.starts_with("-----"))
        .collect();
    let typo = good.replacen("MFkw", "MF!w", 1);
    let p384 = pem(&spki(&P384, &[vec![0x04], vec![9; 96]].concat()));
    let cut_short = pem(&owner[..owner.len() - 1]);
    let as_short = pem(&spki(&P256, &short(P256_G)));
    let on_one_line = good.replace('\n', "");

    for (owner_key, active_key, refusal) in [
        // (no such block of text)
        ("", other.as_str(), no_block("owner")),
        (good.as_str(), "", no_block("active")),
        (private.as_str(), other.as_str(), no_block("owner")),
        (good.as_str(), bare.as_str(), no_block("active")),
        (good.as_str(), "alice", no_block("active")),
        // (a block whose inside is no base64)
        (typo.as_str(), other.as_str(), not_base64("owner")),
        (other.as_str(), typo.as_str(), not_base64("active")),
        // (base64 of what is no key of the two kinds)
        (p384.as_str(), other.as_str(), other_kind("owner")),
        (good.as_str(), p384.as_str(), other_kind("active")),
        (good.as_str(), cut_short.as_str(), other_kind("active")),
        // (both are none: the first is told)
        ("", "", no_block("owner")),
        // (one key twice: the same text; pasted on one line; the same
        // point written short)
        (good.as_str(), good.as_str(), THE_SAME_KEY.to_string()),
        (
            good.as_str(),
            on_one_line.as_str(),
            THE_SAME_KEY.to_string(),
        ),
        (good.as_str(), as_short.as_str(), THE_SAME_KEY.to_string()),
        (as_short.as_str(), good.as_str(), THE_SAME_KEY.to_string()),
    ] {
        assert_eq!(
            host.view("new_account", asked("newcomer-01", owner_key, active_key))
                .unwrap_err(),
            refusal,
            "{owner_key:?} {active_key:?}"
        );
    }
    assert!(host.submitted.is_empty(), "{:?}", host.submitted);
    assert!(host.other.is_empty() && host.reads.is_empty() && host.queries.is_empty());

    // Two keys with the same X are two keys (a point and its negative):
    // the account is made on them.
    let negative = spki(&P256, &short_of_the_other(P256_G));
    create(&mut host, "newcomer-01", &owner, &negative);
    let action = made(&sent(&mut host).data);
    assert_eq!(
        (action.owner, action.active),
        (plain(&owner), plain(&negative))
    );
}

/// THE FAULTS THIS CATCHES: text that is no account's name sent to the
/// chain as some number; the chain's rule of a name kept here a second
/// time (a name refused that the chain would take, when the chain's rule
/// changes); a refusal of the chain's swallowed, said in other words or
/// without its kind; a name that exists not said to be taken, in words a
/// person can act on.
#[test]
fn a_name_that_is_no_name_sends_nothing_and_every_other_name_is_the_chains_to_refuse() {
    let mut host = pat();
    let (owner, active) = two_keys();
    let call = |host: &mut Host, name: &str| {
        host.view("new_account", asked(name, &pem(&owner), &pem(&active)))
    };

    // No account's name at all: refused in words, and nothing is sent.
    for none in ["", "Not A Name", "new comer", "newcomer,other", "#newcomer"] {
        assert_eq!(
            call(&mut host, none).unwrap_err(),
            format!("{none:?} is not an account name."),
        );
    }
    assert!(host.submitted.is_empty() && host.other.is_empty());

    // A name the chain refuses today (too short for it) IS SENT: what a
    // name may be is the chain's to say, and its sentence is handed on as
    // the host said it, kind and words.
    const TOO_SHORT: &str = "chain: account name must be at least 8 characters: shop";
    host.refusals.push_back(TOO_SHORT.to_string());
    assert_eq!(call(&mut host, "shop").unwrap_err(), TOO_SHORT);
    assert_eq!(made(&sent(&mut host).data).name, number("shop"));

    // The chain says the account exists: said to a person, with its kind.
    host.refusals
        .push_back("chain: account already exists".to_string());
    assert_eq!(
        call(&mut host, "newcomer-01").unwrap_err(),
        "chain: The name newcomer-01 is already taken. Choose another."
    );
    assert_eq!(made(&sent(&mut host).data).name, number("newcomer-01"));

    // What is not the chain's refusal is handed on as it is.
    const DECLINED: &str = "declined: you did not approve the transaction";
    host.refusals.push_back(DECLINED.to_string());
    assert_eq!(call(&mut host, "newcomer-01").unwrap_err(), DECLINED);
    sent(&mut host);
    assert!(host.other.is_empty() && host.reads.is_empty() && host.queries.is_empty());
}

/// THE FAULTS THIS CATCHES: a second press for a name while its account
/// is being made sends a second transaction (the person is asked to
/// approve twice, and one of the two is refused by the chain); another
/// name held up by it; a name that stays "being made" after its
/// transaction was answered, applied or refused, so that it can never be
/// asked again.
#[test]
fn a_name_whose_account_is_being_made_is_not_sent_a_second_time() {
    let mut host = pat();
    let (owner, active) = two_keys();
    let ask = |host: &mut Host, name: &str| {
        host.send(
            SERVICE,
            VIEW,
            "new_account",
            asked(name, &pem(&owner), &pem(&active)),
        )
    };
    const BEING_MADE: &str = "The account newcomer-01 is being created. Wait for it to finish.";

    host.hold_transactions = true;
    let first = ask(&mut host, "newcomer-01");
    assert!(reply(&mut host, first).is_none());
    assert_eq!(host.submitted.len(), 1);

    // The same name again: told to wait, and nothing more is sent.
    let again = ask(&mut host, "newcomer-01");
    assert_eq!(reply(&mut host, again), Some(Err(BEING_MADE.to_string())));
    assert_eq!(host.submitted.len(), 1);
    // Another name meanwhile is its own.
    let other = ask(&mut host, "newcomer-02");
    assert!(reply(&mut host, other).is_none());
    assert_eq!(host.submitted.len(), 2);

    // The chain refuses the first: it is no longer on its way, and the
    // name is asked for again.
    host.refusals.push_back("chain: no".to_string());
    host.answer_transaction();
    assert_eq!(reply(&mut host, first), Some(Err("chain: no".to_string())));
    let third = ask(&mut host, "newcomer-01");
    assert!(reply(&mut host, third).is_none());
    assert_eq!(host.submitted.len(), 3);

    // The other name's account is made, then this one's: neither is on its
    // way any more. (A call for it is sent again; the chain then says that
    // the account exists.)
    host.answer_transaction();
    assert!(matches!(reply(&mut host, other), Some(Ok(_))));
    host.answer_transaction();
    assert!(matches!(reply(&mut host, third), Some(Ok(_))));
    let fourth = ask(&mut host, "newcomer-01");
    assert!(reply(&mut host, fourth).is_none());
    assert_eq!(host.submitted.len(), 4);
}

/// The names of the record file's cases of the two lists.
const NO_ACCOUNT: &str = "a partner of no account";
const ALL_ON_ONE_PAGE: &str = "every account of the partner, on one page";
const NOTHING_WAITS: &str = "nothing waits for the partner";

/// The one page of a case of the record file that has one.
fn page(list: List, case: &str) -> Vec<u8> {
    let pages = pages_of(&list_case(list, case));
    assert_eq!(pages.len(), 1, "{case}");
    pages[0].clone()
}

/// THE FAULTS THIS CATCHES: a maker whose own page goes on showing the
/// list of its accounts without the one it just made (until an event
/// comes; while the events are not followed, for good), or the new
/// account as one of which there is no record; what the action changed
/// read at no block (a node that is behind answers it from before the
/// action), or read a second time when the event of the same block
/// arrives; the list of those that wait, which the action did not change,
/// read for it; a refused action that has anything read.
#[test]
fn a_made_account_is_read_into_its_makers_list_at_its_block_and_a_refused_one_reads_nothing() {
    // `pat` is nobody's recovery partner yet. The account that is made is
    // the record file's `heidi`, so that the service's own bytes say what
    // the chain has afterwards: heidi's record, whose partner is pat, and
    // the list of pat's accounts with heidi in it. (The file's list has
    // two accounts more: this is a test of what is read and when.)
    let accounts = list_request(List::Accounts, "pat");
    let waiting = list_request(List::Waiting, "pat");
    let heidi = own_request("heidi");
    let mut host = Host::start_as(
        "pat",
        &[
            answer(&own_request("pat"), no_record()),
            answer(&accounts, page(List::Accounts, NO_ACCOUNT)),
            answer(&waiting, page(List::Waiting, NOTHING_WAITS)),
            answer(&heidi, no_record()),
        ],
    );
    host.checker_list = checker_list(&[(
        "verify-r1",
        "98a79e4eef215b729d0f5543a5ac04394766dd44f1ead41ac172840218ec8211",
    )]);
    let (owner, active) = two_keys();

    // Three pages are open: pat's accounts, those that wait for pat, and
    // the account that is about to be made.
    let all = Prepared::new("{ partnerOf { account } }");
    let list = host.watch(&all, "{}");
    assert_eq!(
        all.data(&host.item(list).answer),
        json!({ "partnerOf": [] })
    );
    let waits = Prepared::new("{ waiting { account } }");
    let waiters = host.watch(&waits, "{}");
    host.item(waiters);
    let status = Prepared::new(r#"{ status(account: "heidi") { state partner } }"#);
    let one = host.watch(&status, "{}");
    assert_eq!(
        status.data(&host.item(one).answer),
        json!({ "status": null })
    );
    let read = host.read_since();
    assert!(
        read.len() == 3
            && read.contains(&now(&accounts))
            && read.contains(&now(&waiting))
            && read.contains(&now(&heidi)),
        "{read:?}"
    );

    // THE CHAIN REFUSES: nothing is read, and nothing is said.
    const REFUSAL: &str =
        "chain: this chain has no verify-r1 service: P-256 keys cannot be used here";
    host.refusals.push_back(REFUSAL.to_string());
    assert_eq!(
        host.view("new_account", asked("heidi", &pem(&owner), &pem(&active)))
            .unwrap_err(),
        REFUSAL
    );
    sent(&mut host);
    assert!(host.read_since().is_empty());
    assert!(host.items(list).is_empty() && host.items(one).is_empty());

    // MADE. No event has come. The list of pat's accounts and the new
    // account's record are read again, at the block the account was made
    // in, and each page is answered as of it. The list of those that wait
    // is not read: an account that was just made waits for nothing.
    host.answers(&accounts, page(List::Accounts, ALL_ON_ONE_PAGE));
    host.answers(&heidi, own_answer("heidi"));
    let block = host.block + 1;
    assert_eq!(create(&mut host, "heidi", &owner, &active).block, block);
    let read = host.read_since();
    assert!(
        read.len() == 2
            && read.contains(&at(&accounts, block))
            && read.contains(&at(&heidi, block)),
        "{read:?}"
    );
    let item = host.item(list);
    assert_eq!(
        all.data(&item.answer),
        json!({ "partnerOf": [{"account": "heidi"}, {"account": "grace"}, {"account": "frank"}] })
    );
    assert_eq!((item.block, item.followed), (block, true));
    let item = host.item(one);
    assert_eq!(
        status.data(&item.answer),
        json!({ "status": {"state": "normal", "partner": "pat"} })
    );
    assert_eq!((item.block, item.followed), (block, true));
    assert!(host.items(waiters).is_empty());

    // The service's event of that block arrives. What the action changed
    // is as of that block already: it is not read again, and nothing is
    // said of it. (The event does not say WHAT changed of the account, so
    // the other list is read for it: that is the event's doing.)
    host.events_of_this_block(vec![changed("heidi")]);
    assert_eq!(host.read_since(), [at(&waiting, block)]);
    assert!(host.items(list).is_empty() && host.items(one).is_empty());
}

/// WHAT A CALLER THE CALL IS NOT FOR IS ANSWERED: this sentence and no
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

/// THE FAULT THIS CATCHES: an app the person has open (its plugin or its
/// view, in whatever chain of requests) that has an account made in the
/// person's name, on keys of the app's choosing, with the person as its
/// recovery partner. The host would refuse to sign it for another app's
/// page; the plugin does not get that far.
#[test]
fn an_account_is_made_for_auth_sigs_own_view_and_for_nobody_else() {
    let mut host = pat();
    let (owner, active) = two_keys();
    let body = || asked("newcomer-01", &pem(&owner), &pem(&active));
    for (from, origin, who) in NOT_THE_OWN_VIEW {
        assert_eq!(
            host.call_on(origin, from, "new_account", body())
                .unwrap_err(),
            RULE,
            "{who}"
        );
    }
    assert!(host.submitted.is_empty(), "{:?}", host.submitted);
    assert!(host.other.is_empty() && host.reads.is_empty() && host.queries.is_empty());

    // The view it is for has the action sent.
    host.view("new_account", body()).unwrap();
    assert_eq!(sent(&mut host).method, method!("newAccount"));
}

/// THE FAULT THIS CATCHES: an action handed to the host with nobody signed
/// in (it has no sender, and the account would have no recovery partner),
/// or such a call left without an answer.
#[test]
fn with_nobody_signed_in_no_account_is_made() {
    let mut host = Host::held("", &[]);
    let (owner, active) = two_keys();
    assert_eq!(
        host.view(
            "new_account",
            asked("newcomer-01", &pem(&owner), &pem(&active))
        )
        .unwrap_err(),
        "not-signed-in: sign in first"
    );
    assert!(host.submitted.is_empty() && host.other.is_empty());
    assert!(host.subscriptions.is_empty() && host.reads.is_empty());
}

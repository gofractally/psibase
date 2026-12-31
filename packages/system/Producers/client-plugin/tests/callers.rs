//! WHO MAY ASK THE PLUGIN WHAT.
//!
//! Every call that changes something is for the Producers app's own view:
//! another app's plugin (or its view) cannot have the signed-in account
//! register, propose, vote or name a release, however the call reached
//! this plugin. What any signed-in account may read of the service,
//! another app's plugin reads too; what is answered by who asks (the open
//! decisions, what the account itself is) it does not, and such a query
//! of another app is sent nowhere.

mod common;

use common::*;
use producers_client_plugin::api::{self, kind, live::OWN_VIEW, KeyRead, Says};
use producers_core::{AccountRelease, Card, Change, CodeOf, Release};
use psibase::Claim;
use psibase_client_plugin::{method, MethodNumber};
use psio::pssz::{BoundedList, BoundedString};

/// THE TEXT A NODE GIVES for a key it holds, as `psibase prove-key`
/// prints it (the node's answer to `POST /native/admin/keys/prove`):
/// the account it is for, the key's claim, the digest that was signed
/// and the signature. These are the bytes of the chain's own vector
/// (doc/consensus/vectors/candidate-key.json), for `alice`.
///
/// A CLAIM NAMES ITS CODE BY THE 32 BYTES OF THE CODE'S HASH
/// (`VERIFIER`: the vector's `claim.verifier`), and the digest is of the
/// claim whole.
const VERIFIER: &str = "93A44BBB96C751218E4C00D479E4C14358122A389ACCA16205B1E4D0DC5F9476";
const KEY: &str = "3036301006072A8648CE3D020106052B8104000A03220002207BBA70BC66309BAA582A6AC120FD52D68026C51F6326F8CCEDCBD2C1B7EB82";
const DIGEST: &str = "CC55E875438E620261D0769474A5FBDFE3BBFB4E999D95A0E55045FC375B961A";
const PROOF: &str = "62555B55BE901BAAF33D389D04B83909A5432CE57ACCDF0119FCF0FBB04E023105A003D00BF9AC9B505A424D57C16DF9C67346DFA55DA055842FF79A560AA1D9";

fn node_text(account: &str, key: &str, digest: &str, proof: &str) -> String {
    format!(
        "{{\"account\":\"{account}\",\"claim\":{{\"verifier\":\"{VERIFIER}\",\"rawData\":\"{key}\"}},\
         \"digest\":\"{digest}\",\"proof\":\"{proof}\"}}"
    )
}

fn alices_text() -> String {
    node_text("alice", KEY, DIGEST, PROOF)
}

fn bytes_of(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
        .collect()
}

/// The claim of the key in the node's text.
fn a_claim() -> Claim {
    Claim {
        verifier: bytes_of(VERIFIER).try_into().unwrap(),
        rawData: bytes_of(KEY),
    }
}

fn a_release() -> Release {
    Release {
        folder: [3; 32],
        label: BoundedString("1.2.0".to_string()),
        node: Some([1, 2, 0]),
        accounts: BoundedList(vec![AccountRelease {
            account: account("tokens"),
            folder: [4; 32],
            code: BoundedList(vec![CodeOf {
                sub: 0,
                name: BoundedString("server/tokens.wasm".to_string()),
                hash: [5; 32],
            }]),
        }]),
    }
}

/// What `alice` says of her node, as she types it; and the card it is.
fn says() -> Says {
    Says {
        peer: "alice.example:8090".to_string(),
        operator: "alice".to_string(),
        country: "DE".to_string(),
        site: "https://alice.example".to_string(),
        contact: "ops@alice.example".to_string(),
        software: "1.2.3".to_string(),
    }
}

const ENDPOINT: &str = "https://alice.example";

/// Every call that changes something, with arguments the plugin takes.
fn calls() -> Vec<(&'static str, Vec<u8>)> {
    let endpoint = ENDPOINT.to_string();
    vec![
        (
            "offer",
            psio::to_pssz(&(endpoint.clone(), String::new(), alices_text())),
        ),
        (
            "keep",
            psio::to_pssz(&(endpoint, bytes_of(VERIFIER), bytes_of(KEY), says())),
        ),
        ("leave", psio::to_pssz(&())),
        ("take_key", psio::to_pssz(&())),
        (
            "propose_account",
            psio::to_pssz(&(kind::ADMIT, "dave".to_string())),
        ),
        (
            "propose_number",
            psio::to_pssz(&(kind::MAX_BLOCK_SIZE, 2u32 << 20)),
        ),
        (
            "propose_set",
            psio::to_pssz(&(true, vec!["alice".to_string(), "bob".to_string()])),
        ),
        ("propose_upgrade", psio::to_pssz(&(vec![6u8; 32],))),
        ("vote", psio::to_pssz(&(7u32, api::YES))),
        ("withdraw", psio::to_pssz(&(7u32,))),
        (
            "name_release",
            psio::to_pssz(&(psio::to_pssz(&a_release()),)),
        ),
    ]
}

/// What each of `calls` hands the host, in their order: the actions of
/// one transaction, each by the number of the name the service has for it
/// and with the arguments as the service takes them.
fn handed_for_calls() -> Vec<Vec<(MethodNumber, Vec<u8>)>> {
    let endpoint = ENDPOINT.to_string();
    let set = Change::Set {
        bft: true,
        producers: BoundedList(vec![account("alice"), account("bob")]),
    };
    vec![
        vec![(
            method!("regCandidate"),
            psio::to_pssz(&(endpoint.clone(), a_claim(), bytes_of(PROOF))),
        )],
        // (The same key again: no proof. Then the card.)
        vec![
            (
                method!("regCandidate"),
                psio::to_pssz(&(endpoint, a_claim(), Vec::<u8>::new())),
            ),
            (method!("setCard"), psio::to_pssz(&(a_card("alice"),))),
        ],
        vec![(method!("unregCand"), psio::to_pssz(&()))],
        vec![(method!("takeKey"), psio::to_pssz(&()))],
        vec![(
            method!("propose"),
            psio::to_pssz(&(Change::Admit(account("dave")),)),
        )],
        vec![(
            method!("propose"),
            psio::to_pssz(&(Change::MaxBlockSize(2 << 20),)),
        )],
        vec![(method!("propose"), psio::to_pssz(&(set,)))],
        vec![(
            method!("propose"),
            psio::to_pssz(&(Change::Upgrade { release: [6; 32] },)),
        )],
        vec![(method!("vote"), psio::to_pssz(&(7u32, 1u8)))],
        vec![(method!("withdraw"), psio::to_pssz(&(7u32,)))],
        vec![(method!("nameRelease"), psio::to_pssz(&(a_release(),)))],
    ]
}

/// The actions the host was handed, a transaction each.
fn handed(host: &Host) -> Vec<Vec<(MethodNumber, Vec<u8>)>> {
    host.submitted
        .iter()
        .map(|actions| {
            actions
                .iter()
                .map(|action| (action.method, action.data.clone()))
                .collect()
        })
        .collect()
}

fn same(handed: &[Vec<(MethodNumber, Vec<u8>)>], expected: &[Vec<(MethodNumber, Vec<u8>)>]) {
    for (at, (handed, expected)) in handed.iter().zip(expected).enumerate() {
        assert_eq!(handed, expected, "transaction {at}");
    }
    assert_eq!(handed.len(), expected.len());
}

/// P1. THE FAULT THIS CATCHES: a call that changes something answered to
/// whoever asks (the check of the caller left out of a method).
#[test]
fn another_app_cannot_register_propose_or_vote() {
    let mut host = Host::start_as("alice", chain_as("alice"));
    for (method, body) in calls() {
        // Another app's plugin, on requests its own view started.
        assert_eq!(
            host.call_on(OTHER, OTHER, method, body.clone()),
            Err(OWN_VIEW.to_string()),
            "{method}, of another app's plugin"
        );
        // Another app's view.
        assert_eq!(
            host.call_on(OTHER, "tokens/view", method, body.clone()),
            Err(OWN_VIEW.to_string()),
            "{method}, of another app's view"
        );
        // Another app's plugin that the Producers app's own view asked:
        // the request began in this app and is not sent by its view.
        assert_eq!(
            host.call_on(SERVICE, OTHER, method, body.clone()),
            Err(OWN_VIEW.to_string()),
            "{method}, of another app's plugin the own view asked"
        );
        // This plugin's own view, on requests another app started.
        assert_eq!(
            host.call_on(OTHER, VIEW, method, body),
            Err(OWN_VIEW.to_string()),
            "{method}, on requests another app started"
        );
    }
    assert!(host.submitted.is_empty(), "nothing was handed to the host");
    assert!(host.other.is_empty(), "{:?}", host.other);

    // The same calls of the app's own view: each is a transaction.
    for (method, body) in calls() {
        host.view(method, body)
            .unwrap_or_else(|why| panic!("{method}: {why}"));
    }
    assert_eq!(host.submitted.len(), calls().len());
}

/// What each call hands the host: one transaction of the signed-in
/// account, of the service's own actions with the arguments as the
/// service takes them. The view packs nothing: it gives names, numbers
/// and what a person typed, and the plugin makes the service's types.
#[test]
fn each_call_is_a_transaction_of_the_services_actions() {
    let mut host = Host::start_as("alice", chain_as("alice"));
    for (method, body) in calls() {
        host.view(method, body)
            .unwrap_or_else(|why| panic!("{method}: {why}"));
    }
    same(&handed(&host), &handed_for_calls());
}

/// P7. EVERY KIND OF CHANGE IS PROPOSED BY WHAT IT IS ABOUT: an account,
/// one number, a set, a release. The kind's number is the service's own
/// (`Change::kind`), and the interface's names for the numbers are held
/// to it here.
///
/// THE FAULTS THIS CATCHES: a kind proposed as another (a number under
/// the wrong name: "freeze" sent as "remove"); a kind that carries a
/// number taken for one that names an account, and the other way; a kind
/// the plugin does not know sent as some kind it does.
#[test]
fn every_kind_of_change_is_proposed_by_what_it_is_about() {
    let dave = account("dave");
    let accounts = [
        (kind::ADMIT, Change::Admit(dave)),
        (kind::REMOVE, Change::Remove(dave)),
        (kind::FREEZE, Change::Freeze(dave)),
        (kind::UNFREEZE, Change::Unfreeze(dave)),
    ];
    let numbers = [
        (kind::MAX_PRODUCERS, 21, Change::MaxProducers(21)),
        (
            kind::SNAPSHOT_INTERVAL,
            86_400,
            Change::SnapshotInterval(86_400),
        ),
        (kind::GO_BACK, 9, Change::GoBack(9)),
        (kind::MAX_BLOCK_SIZE, 1 << 20, Change::MaxBlockSize(1 << 20)),
        (kind::MAX_CALL_DEPTH, 16, Change::MaxCallDepth(16)),
        (kind::MAX_SERVICES, 32, Change::MaxServices(32)),
        (kind::MAX_UI_EVENTS, 2048, Change::MaxUiEvents(2048)),
    ];
    let set = Change::Set {
        bft: false,
        producers: BoundedList(vec![account("carol"), dave]),
    };
    let upgrade = Change::Upgrade { release: [8; 32] };

    // The interface's name for each kind is the service's number for it,
    // and every kind the service has is one of these.
    let mut named: Vec<u8> = Vec::new();
    for (kind, change) in &accounts {
        assert_eq!(*kind, change.kind(), "{change:?}");
        named.push(*kind);
    }
    for (kind, _, change) in &numbers {
        assert_eq!(*kind, change.kind(), "{change:?}");
        named.push(*kind);
    }
    assert_eq!(kind::SET, set.kind());
    assert_eq!(kind::UPGRADE, upgrade.kind());
    named.extend([kind::SET, kind::UPGRADE]);
    named.sort();
    assert_eq!(named, (0..13).collect::<Vec<u8>>());

    let mut host = Host::start_as("alice", chain_as("alice"));
    let mut expected: Vec<Vec<(MethodNumber, Vec<u8>)>> = Vec::new();
    for (kind, change) in &accounts {
        host.view(
            "propose_account",
            psio::to_pssz(&(*kind, "dave".to_string())),
        )
        .unwrap_or_else(|why| panic!("{change:?}: {why}"));
        expected.push(vec![(
            method!("propose"),
            psio::to_pssz(&(change.clone(),)),
        )]);
    }
    for (kind, value, change) in &numbers {
        host.view("propose_number", psio::to_pssz(&(*kind, *value as u32)))
            .unwrap_or_else(|why| panic!("{change:?}: {why}"));
        expected.push(vec![(
            method!("propose"),
            psio::to_pssz(&(change.clone(),)),
        )]);
    }
    host.view(
        "propose_set",
        psio::to_pssz(&(false, vec!["carol".to_string(), "dave".to_string()])),
    )
    .unwrap();
    expected.push(vec![(method!("propose"), psio::to_pssz(&(set,)))]);
    host.view("propose_upgrade", psio::to_pssz(&(vec![8u8; 32],)))
        .unwrap();
    expected.push(vec![(method!("propose"), psio::to_pssz(&(upgrade,)))]);
    same(&handed(&host), &expected);

    // What is not proposed, and is handed to nobody.
    let sent = host.submitted.len();
    let account_kind = |host: &mut Host, kind: u8, name: &str| {
        host.view("propose_account", psio::to_pssz(&(kind, name.to_string())))
    };
    let number_kind = |host: &mut Host, kind: u8, value: u32| {
        host.view("propose_number", psio::to_pssz(&(kind, value)))
    };
    // A kind that carries a number, asked for an account; and the other
    // way; and a kind nobody has.
    for kind in [
        kind::MAX_PRODUCERS,
        kind::GO_BACK,
        kind::SET,
        kind::UPGRADE,
        13,
        255,
    ] {
        assert_eq!(
            account_kind(&mut host, kind, "dave"),
            Err(format!("kind {kind} is not a change of one account")),
        );
    }
    for kind in [kind::ADMIT, kind::FREEZE, kind::SET, kind::UPGRADE, 13, 255] {
        assert_eq!(
            number_kind(&mut host, kind, 4),
            Err(format!("kind {kind} is not a change of one number")),
        );
    }
    // What is no account's name, a count of producers no set can have,
    // and an id that is not one.
    assert_eq!(
        account_kind(&mut host, kind::ADMIT, "Dave"),
        Err("`Dave` is not an account's name".to_string())
    );
    assert_eq!(
        account_kind(&mut host, kind::ADMIT, ""),
        Err("`` is not an account's name".to_string())
    );
    assert_eq!(
        number_kind(&mut host, kind::MAX_PRODUCERS, 256),
        Err("the most producers a set may name is a number up to 255".to_string())
    );
    assert_eq!(
        host.view(
            "propose_set",
            psio::to_pssz(&(true, vec!["alice".to_string(), "b ob".to_string()])),
        ),
        Err("`b ob` is not an account's name".to_string())
    );
    assert_eq!(
        host.view("propose_upgrade", psio::to_pssz(&(vec![8u8; 31],))),
        Err("a release's id is 32 bytes".to_string())
    );
    assert_eq!(host.submitted.len(), sent, "nothing more was handed");
}

/// P8. AN OFFER IS READ FROM THE NODE'S OWN TEXT. The node that holds a
/// block key gives one text (the account, the key's claim, the digest
/// it signed, its signature); the person pastes it, whole, and types no
/// key. The plugin reads it, holds it to the signed-in account and to
/// itself, and sends the registration; what it read of the key is its
/// answer (the key's verify service and the key's id, for the page to
/// say which key was sent). With a peer address given, the same
/// transaction says it as the account's card.
///
/// THE FAULTS THIS CATCHES: a text made for another account sent as
/// one's own (the chain would refuse the proof, a transaction later and
/// in other words); a text cut short or changed in the copying sent on;
/// the proof left out of the action.
#[test]
fn an_offer_is_read_from_the_nodes_text() {
    let mut host = Host::start_as("alice", chain_as("alice"));
    let offer = |host: &mut Host, peer: &str, text: &str| {
        host.view(
            "offer",
            psio::to_pssz(&(ENDPOINT.to_string(), peer.to_string(), text.to_string())),
        )
    };
    let registration = (
        method!("regCandidate"),
        psio::to_pssz(&(ENDPOINT.to_string(), a_claim(), bytes_of(PROOF))),
    );
    let read = KeyRead {
        key_verifier: bytes_of(VERIFIER),
        key_id: psibase::sha256(&psio::to_pssz(&a_claim())).to_vec(),
    };

    // The text as the node printed it; and with the lines and spaces a
    // copy from a terminal adds around it.
    let answered = offer(&mut host, "", &alices_text()).unwrap();
    assert_eq!(psio::from_pssz::<KeyRead>(&answered).unwrap(), read);
    let answered = offer(&mut host, "", &format!("\n  {}\n\n", alices_text())).unwrap();
    assert_eq!(psio::from_pssz::<KeyRead>(&answered).unwrap(), read);
    // With a peer address: the card that says it, in the same
    // transaction, after the registration.
    offer(&mut host, "alice.example:8090", &alices_text()).unwrap();
    let card = Card {
        peer: BoundedString("alice.example:8090".to_string()),
        ..Card::default()
    };
    same(
        &handed(&host),
        &[
            vec![registration.clone()],
            vec![registration.clone()],
            vec![registration, (method!("setCard"), psio::to_pssz(&(card,)))],
        ],
    );

    // What is not sent.
    let sent = host.submitted.len();
    // One sign of the key changed in the copying; the proof cut short
    // (the digest is of the account and the key, so only the first is
    // seen here: the second is the chain's to refuse).
    let mut changed = KEY.to_string();
    changed.replace_range(70..71, if &KEY[70..71] == "0" { "1" } else { "0" });
    assert_eq!(
        offer(&mut host, "", &node_text("alice", &changed, DIGEST, PROOF)),
        Err("this text does not hold together: copy it again, whole".to_string())
    );
    for not_the_text in [
        "",
        "alice",
        "{}",
        "{\"account\":\"alice\"}",
        &alices_text()[..alices_text().len() - 40],
    ] {
        let refused = offer(&mut host, "", not_the_text);
        assert!(
            refused
                .as_ref()
                .is_err_and(|why| why.starts_with("this is not the text a node gives for a key")),
            "{not_the_text}: {refused:?}"
        );
    }
    assert_eq!(host.submitted.len(), sent, "nothing more was handed");
}

/// P8, the other account. A text a node made for one account is not
/// another account's to send: the signature in it is over the first
/// account's name, and the chain would refuse it a transaction later.
///
/// THE FAULT THIS CATCHES: the account in the text not held to who is
/// signed in.
#[test]
fn a_text_made_for_another_account_is_not_sent() {
    let mut host = Host::start_as("bob", chain_as("bob"));
    assert_eq!(
        host.view(
            "offer",
            psio::to_pssz(&(ENDPOINT.to_string(), String::new(), alices_text())),
        ),
        Err(
            "this text was made for alice, and you are signed in as bob: \
             make it on your node for bob"
                .to_string()
        )
    );
    assert!(host.submitted.is_empty(), "nothing was handed to the host");
}

/// P9. WHAT AN ACCOUNT SAYS OF ITS NODE IS TYPED AS WORDS and sent as
/// the service's card: the country as its two letters, the node
/// software's version as its three numbers. `keep` registers the address
/// again under the same key (which needs no proof) and says the card,
/// in one transaction.
///
/// THE FAULTS THIS CATCHES: a version or a country sent as something
/// else than was typed (or silently as "none"); what the service's own
/// form refuses sent anyway.
#[test]
fn what_an_account_says_of_its_node_is_typed_as_words() {
    let mut host = Host::start_as("alice", chain_as("alice"));
    // (THE CODE OF THE KEY IS HANDED BACK AS IT WAS ANSWERED: the 32
    // bytes of its hash, which the plugin puts into the claim as they
    // are. It reads no account for them and asks the chain nothing.)
    let keep = |host: &mut Host, key_verifier: &[u8], key: Vec<u8>, says: Says| {
        host.view(
            "keep",
            psio::to_pssz(&(ENDPOINT.to_string(), key_verifier.to_vec(), key, says)),
        )
    };
    let verifier = bytes_of(VERIFIER);
    keep(&mut host, &verifier, bytes_of(KEY), says()).unwrap();
    // An account with no key, that says nothing: the card that says
    // nothing (it leaves the account with none). Its registration is
    // answered with 32 zero bytes for the code and no key; nothing at
    // all for the code is the same claim.
    keep(&mut host, &[], Vec::new(), Says::default()).unwrap();
    keep(&mut host, &[0; 32], Vec::new(), Says::default()).unwrap();
    let no_claim = Claim::default();
    same(
        &handed(&host),
        &[
            vec![
                (
                    method!("regCandidate"),
                    psio::to_pssz(&(ENDPOINT.to_string(), a_claim(), Vec::<u8>::new())),
                ),
                (method!("setCard"), psio::to_pssz(&(a_card("alice"),))),
            ],
            vec![
                (
                    method!("regCandidate"),
                    psio::to_pssz(&(ENDPOINT.to_string(), no_claim.clone(), Vec::<u8>::new())),
                ),
                (method!("setCard"), psio::to_pssz(&(Card::default(),))),
            ],
            vec![
                (
                    method!("regCandidate"),
                    psio::to_pssz(&(ENDPOINT.to_string(), no_claim, Vec::<u8>::new())),
                ),
                (method!("setCard"), psio::to_pssz(&(Card::default(),))),
            ],
        ],
    );

    // What is not sent, each for its reason.
    let sent = host.submitted.len();
    let with = |change: &dyn Fn(&mut Says)| {
        let mut says = says();
        change(&mut says);
        says
    };
    let refused: [(Says, &str); 7] = [
        (
            with(&|says| says.country = "de".to_string()),
            "a country is two capital letters",
        ),
        (
            with(&|says| says.country = "DEU".to_string()),
            "a country is two capital letters",
        ),
        (
            with(&|says| says.software = "1.2".to_string()),
            "the node software's version is three numbers, as in 0.30.1",
        ),
        (
            with(&|says| says.software = "1.2.x".to_string()),
            "the node software's version is three numbers, as in 0.30.1",
        ),
        (
            with(&|says| says.software = "1.2.70000".to_string()),
            "the node software's version is three numbers, as in 0.30.1",
        ),
        (
            with(&|says| says.operator = "o".repeat(65)),
            "who runs the node: at most 64 bytes",
        ),
        (
            with(&|says| says.contact = "c".repeat(129)),
            "the contact: at most 128 bytes",
        ),
    ];
    for (says, why) in refused {
        assert_eq!(
            keep(&mut host, &verifier, bytes_of(KEY), says),
            Err(why.to_string())
        );
    }
    // (Code is named by a hash whole: fewer bytes, or more, name none.
    // And an account's name is no hash.)
    for not_a_hash in [
        &verifier[..31],
        &[verifier.as_slice(), &[0]].concat(),
        b"verify-k1",
    ] {
        assert_eq!(
            keep(&mut host, not_a_hash, bytes_of(KEY), says()),
            Err("the code of a key is named by the 32 bytes of its hash".to_string())
        );
    }
    assert_eq!(host.submitted.len(), sent, "nothing more was handed");
}

/// A proposal answers the decision's number where the host says what
/// the action answered, and none where it does not; `name_release`
/// answers the release's id, which is of what the release says.
#[test]
fn a_proposal_answers_the_number_and_name_release_the_id() {
    let mut host = Host::start_as("alice", chain_as("alice"));
    let change = psio::to_pssz(&(kind::MAX_BLOCK_SIZE, 2u32 << 20));
    host.answers = Some(vec![psio::to_pssz(&17u32)]);
    let answered = host.view("propose_number", change.clone()).unwrap();
    assert_eq!(psio::from_pssz::<Option<u32>>(&answered).unwrap(), Some(17));
    // (The host does not say.)
    let answered = host.view("propose_number", change).unwrap();
    assert_eq!(psio::from_pssz::<Option<u32>>(&answered).unwrap(), None);

    let release = a_release();
    let answered = host
        .view("name_release", psio::to_pssz(&(psio::to_pssz(&release),)))
        .unwrap();
    assert_eq!(
        psio::from_pssz::<Vec<u8>>(&answered).unwrap(),
        release.id().to_vec()
    );
}

/// What is not of the form the service's own function holds a release
/// to goes nowhere; a refusal of the chain is the caller's, in the
/// chain's words.
#[test]
fn what_the_service_would_not_take_is_not_sent() {
    let mut host = Host::start_as("alice", chain_as("alice"));
    // Not a release.
    let refused = host.view("name_release", psio::to_pssz(&(vec![0xffu8; 3],)));
    assert!(
        refused
            .as_ref()
            .is_err_and(|why| why.starts_with("the release: ")),
        "{refused:?}"
    );
    // A release that names no account.
    let mut release = a_release();
    release.accounts = BoundedList(Vec::new());
    assert_eq!(
        host.view("name_release", psio::to_pssz(&(psio::to_pssz(&release),))),
        Err("a release names at least one account".to_string())
    );
    assert!(host.submitted.is_empty(), "nothing was handed to the host");

    // The chain refuses a vote: its sentence is the answer.
    host.refusals
        .push_back("chain: no decision of that number is open".to_string());
    assert_eq!(
        host.view("vote", psio::to_pssz(&(7u32, api::NO))),
        Err("chain: no decision of that number is open".to_string())
    );
}

/// P2. Another app's plugin reads the producers, the candidates, the
/// results, the releases and the settings as the own view does, from
/// what is held; a query of its that selects the open decisions, one
/// decision or what the account is, alone or among other fields, is
/// refused whole and is not sent to the service.
///
/// THE FAULT THIS CATCHES: a field answered by who asks handed to
/// another app (from memory, or by sending its query on as the user).
#[test]
fn another_app_reads_the_set_but_no_decision() {
    let mut host = Host::start_as("alice", chain_as("alice"));
    let change = Change::Admit(account("dave"));
    let opened = host.opens(7, &change, "bob");
    host.next_block(vec![said(opened)]);
    host.read_since();

    for text in [NETWORK, CANDIDATES, RESULTS, RELEASES, SETTINGS] {
        let query = Prepared::new(text);
        let answer = host.other_asks(&query).expect("an answer");
        assert_eq!(answer, host.service_says(&query.request), "{text}");
    }
    assert!(host.read_since().is_empty(), "all of it is held");

    for text in [
        DECISIONS,
        ME,
        "{ decision(id: 7) { id proposer yes } }",
        "{ network { needed } decisions { id } }",
        "{ results { id } me { producer } }",
    ] {
        let query = Prepared::new(text);
        assert_eq!(host.other_asks(&query), Err(OWN_VIEW.to_string()), "{text}");
        // Asked live, the query ends with the same words.
        let live = host.send(
            OTHER,
            OTHER,
            "live",
            psio::to_pssz(&(query.request.clone(),)),
        );
        assert_eq!(host.ended(live), Some(OWN_VIEW.to_string()), "{text}");
        assert!(host.items(live).is_empty(), "{text}");
    }
    assert!(host.read_since().is_empty(), "nothing of it was sent on");

    // The own view is answered each of them, from what is held.
    let open = host.held(&Prepared::new(DECISIONS));
    assert_eq!(open["data"]["decisions"][0]["id"], 7);
    assert_eq!(open["data"]["decisions"][0]["proposer"], "bob");
    let me = host.held(&Prepared::new(ME));
    assert_eq!(me["data"]["me"]["producer"], true);
}

/// Nobody is signed in: nothing is sent for nobody, and a query is the
/// service's to answer (it refuses nobody in its own words).
#[test]
fn nobody_signed_in_changes_nothing() {
    let mut host = Host::unanswered("", chain_as("eve"));
    for (method, body) in calls() {
        assert_eq!(
            host.view(method, body),
            Err("not-signed-in: sign in first".to_string()),
            "{method}"
        );
    }
    assert!(host.submitted.is_empty());
    assert!(
        host.subscriptions.is_empty(),
        "nobody's events are followed"
    );
}

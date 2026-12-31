//! The packed records the broker and a host pass each other about a
//! transaction, held to the vectors EVERY HOST READS
//! (`tests/data/packed-submits.json`): the transaction to sign
//! (`psibase_broker::Submit`), the record a host is handed for it as the
//! body of the host call `submit` (`psibase_broker::SubmitCall`, which
//! holds the transaction), and a host's packed list of verify services
//! (`psibase_broker::Verifiers`). The terminal's driver and the browser's
//! host read the same file, so that what the broker packs and what a host
//! reads are one definition, proved by the same bytes on every side.
//!
//! A call states its transaction BY THE NAME of a case of `submits`, and
//! every case of `submits` is the transaction of a call: a host with one
//! reader, the call's, is held to every form of the transaction through it.
//!
//! The file is in the form of the plugin library's own
//! (`rust/psibase_client_plugin/tests/data/packed-actions.json`): every
//! number is decimal digits in a string (an account's or a method's number
//! does not fit a JavaScript number), every byte string is lower-case hex,
//! and the `...Text` members are for a person reading the file: no reader
//! decides anything by them.

use pcp::host::Evidence;
use pcp::{account, method, AccountNumber, MethodNumber};
use psibase_broker::{Joined, Submit, SubmitCall, TxAction, Verifiers};
use psibase_client_plugin as pcp;
use psio::JsonText;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    assert!(text.len() % 2 == 0, "{text}");
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex"))
        .collect()
}

/// A method whose name is too long to be coded exactly: its number is a
/// hash, with the high bit set (above what a JavaScript number holds).
const HASHED_METHOD: MethodNumber = method!("someVeryLongMethodNameThatHashes");
/// An account whose name is too long to be coded exactly.
const HASHED_ACCOUNT: AccountNumber = account!("abcdefghijklmnopqrstuvwx");

fn of(service: AccountNumber, method: MethodNumber, data: &[u8]) -> TxAction {
    TxAction {
        service,
        method,
        data: data.to_vec(),
    }
}

fn piece(verify_service: AccountNumber, claim: &[u8], proof: &[u8]) -> Evidence {
    Evidence {
        verify_service,
        claim: claim.to_vec(),
        proof: proof.to_vec(),
    }
}

/// The cases. Each is a record the broker makes, or one an older broker
/// made (the three members after `actions` are trailing optionals, each
/// added later than the one before it).
fn submits() -> Vec<(&'static str, Submit)> {
    let transfer = of(account!("tokens"), method!("transfer"), &[0, 7, 0]);
    let deposit = of(account!("ethbridge"), method!("deposit"), &[5]);
    let proved = piece(account!("verify-eth"), &[0xaa; 4], &[0xbb, 0xcc]);
    vec![
        // An app's own transaction: every action is the submitting plugin's.
        (
            "own-no-evidence",
            Submit {
                actions: vec![transfer.clone()],
                evidence: None,
                evidence_by: None,
                own: Some(vec![0]),
            },
        ),
        // The record before any of the three was added.
        (
            "none-of-the-three",
            Submit {
                actions: vec![transfer.clone()],
                evidence: None,
                evidence_by: None,
                own: None,
            },
        ),
        // Evidence of two apps' plugins on one transaction: the opener's own
        // verify service, and the validator of the app that attached the
        // other piece. The second action is another plugin's.
        (
            "evidence-and-own",
            Submit {
                actions: vec![
                    deposit.clone(),
                    of(account!("tokens"), method!("credit"), &[1, 2]),
                ],
                evidence: Some(vec![
                    proved.clone(),
                    piece(account!("relay+255"), &[], &[9]),
                ]),
                evidence_by: Some(vec![account!("ethbridge"), account!("relay")]),
                own: Some(vec![0]),
            },
        ),
        // Evidence a broker hands out, on a shared transaction: the opener's
        // piece for a verify service of its package, and the piece of a
        // plugin that joined for its own app's validator, each with a claim
        // of one byte or more. Beside the opener's action stand the actions
        // of two other apps.
        (
            "evidence-and-others-actions",
            Submit {
                actions: vec![
                    deposit.clone(),
                    of(account!("tokens"), method!("credit"), &[1, 2]),
                    of(account!("meter"), method!("refill"), &[]),
                ],
                evidence: Some(vec![
                    proved.clone(),
                    piece(account!("tokens+255"), &[1], &[9]),
                ]),
                evidence_by: Some(vec![account!("ethbridge"), account!("tokens")]),
                own: Some(vec![0]),
            },
        ),
        // Evidence from a broker that did not say whose each piece is, nor
        // which actions are the submitting plugin's.
        (
            "evidence-without-who",
            Submit {
                actions: vec![deposit],
                evidence: Some(vec![proved]),
                evidence_by: None,
                own: None,
            },
        ),
        // What an app added for fuel leads, and the submitting plugin's own
        // positions are counted after it.
        (
            "fuel-leads-own-moved",
            Submit {
                actions: vec![
                    of(account!("meter"), method!("refill"), &[]),
                    transfer.clone(),
                    of(account!("tokens"), method!("credit"), &[3]),
                ],
                evidence: None,
                evidence_by: None,
                own: Some(vec![1, 2]),
            },
        ),
        // The submitting plugin added none of the actions: not the same as
        // a broker that does not say.
        (
            "own-empty",
            Submit {
                actions: vec![transfer],
                evidence: None,
                evidence_by: None,
                own: Some(vec![]),
            },
        ),
        // Numbers that are hashes: no name is read back from either.
        (
            "hashed-service-and-hashed-method",
            Submit {
                actions: vec![of(HASHED_ACCOUNT, HASHED_METHOD, &[1])],
                evidence: None,
                evidence_by: None,
                own: Some(vec![0]),
            },
        ),
        // A service that is a sub-account of its app's.
        (
            "numbered-service",
            Submit {
                actions: vec![of(account!("relay+255"), method!("notify"), &[9])],
                evidence: None,
                evidence_by: None,
                own: Some(vec![0]),
            },
        ),
        // Arguments that hold zeros, and an action that has none.
        (
            "arguments-with-zeros-and-none",
            Submit {
                actions: vec![
                    of(
                        account!("setcode"),
                        method!("setCode"),
                        &[0, 0, 0, 0, 255, 0, 0, 0, 0, 1, 0],
                    ),
                    of(account!("accounts"), method!("init"), &[]),
                ],
                evidence: None,
                evidence_by: None,
                own: Some(vec![0, 1]),
            },
        ),
    ]
}

/// The calls: each by its name, the name of the case of `submits` that is
/// its transaction, and the record. Every case of `submits` is the
/// transaction of at least one.
///
/// The first eleven are SENDS: the broker's own test (`src/broker.rs`) makes
/// each by modules and holds the body of the host call it hands out to
/// these bytes. The last four are records for a host's reader alone, which
/// no broker hands out; each says why.
fn calls() -> Vec<(&'static str, &'static str, SubmitCall)> {
    let (tokens, shop, symbol) = (account!("tokens"), account!("shop"), account!("symbol"));
    let (meter, ethbridge) = (account!("meter"), account!("ethbridge"));
    // What an app's own view asked its own plugin for, directly.
    let own = |app: AccountNumber| SubmitCall {
        from: app,
        app,
        origin: app,
        root: 1,
        own_view: true,
        ..SubmitCall::default()
    };
    let cases = vec![
        // An app's own send: nobody is asked.
        ("own-send", "own-no-evidence", own(tokens)),
        // Another app's view began the chain: the user is asked.
        (
            "asked-about",
            "own-no-evidence",
            SubmitCall {
                origin: shop,
                own_view: false,
                confirm: true,
                ..own(tokens)
            },
        ),
        // The same, under a standing permission the plugin keeps: that is
        // why nobody is asked, and both trailing members are there.
        (
            "under-a-permission",
            "own-no-evidence",
            SubmitCall {
                origin: shop,
                own_view: false,
                permission: Some("shop: a payment of up to 5 a day".to_string()),
                under: Some(tokens),
                ..own(tokens)
            },
        ),
        // A `submit_under` that crosses nothing: the words alone.
        (
            "words-that-cross-nothing",
            "own-no-evidence",
            SubmitCall {
                permission: Some("mine".to_string()),
                ..own(tokens)
            },
        ),
        // A plugin sends of its own accord: no view's request is at the root.
        (
            "in-the-background",
            "own-no-evidence",
            SubmitCall {
                root: 0,
                own_view: false,
                permission: Some("cancel order 7 at its time".to_string()),
                under: Some(tokens),
                ..own(tokens)
            },
        ),
        // What the fuel app added leads, and is counted.
        (
            "fuel-leads",
            "fuel-leads-own-moved",
            SubmitCall {
                fuel: 1,
                ..own(tokens)
            },
        ),
        // The same actions as a shared transaction: the first is another
        // app's, added with its plugin's word of a standing permission.
        (
            "joined-standing",
            "fuel-leads-own-moved",
            SubmitCall {
                joined: vec![Joined {
                    service: meter,
                    how: 2,
                }],
                ..own(tokens)
            },
        ),
        // A shared transaction whose opener added nothing itself: its one
        // action is another app's, allowed once.
        (
            "joined-once-and-none-its-own",
            "own-empty",
            SubmitCall {
                joined: vec![Joined {
                    service: tokens,
                    how: 1,
                }],
                ..own(symbol)
            },
        ),
        // An app whose number is a hash sends its own.
        (
            "a-hashed-apps-own-send",
            "hashed-service-and-hashed-method",
            own(HASHED_ACCOUNT),
        ),
        // A front sends an action of the service it is the front of, and
        // one of its own.
        (
            "a-fronts-own-send",
            "arguments-with-zeros-and-none",
            own(account!("accounts")),
        ),
        // A shared transaction that carries evidence. The opener's own view
        // asked; the plugins of two other apps added their actions with their
        // word that the user allowed them, one once and one standing: nobody
        // is asked, and the evidence rides.
        (
            "evidence-and-two-joined",
            "evidence-and-others-actions",
            SubmitCall {
                joined: vec![
                    Joined {
                        service: tokens,
                        how: 1,
                    },
                    Joined {
                        service: meter,
                        how: 2,
                    },
                ],
                ..own(ethbridge)
            },
        ),
        // NO SEND: a broker always says which actions are the plugin's.
        ("own-not-said", "none-of-the-three", own(tokens)),
        // NO SEND: a claim of no bytes is out of bounds, and the broker
        // refuses the piece.
        (
            "evidence-of-two-apps",
            "evidence-and-own",
            SubmitCall {
                joined: vec![Joined {
                    service: tokens,
                    how: 1,
                }],
                ..own(ethbridge)
            },
        ),
        // NO SEND: a broker always says whose each piece is.
        (
            "evidence-who-not-said",
            "evidence-without-who",
            own(ethbridge),
        ),
        // NO SEND: no module is added under a sub-account's name, and no
        // app is the front of one. With the largest root a record holds: a
        // number of 64 bits, which a reader keeps whole.
        (
            "a-numbered-service-and-the-largest-root",
            "numbered-service",
            SubmitCall {
                root: u64::MAX,
                ..own(account!("relay"))
            },
        ),
    ];
    let submits = submits();
    cases
        .into_iter()
        .map(|(name, submit, call)| {
            let (_, named) = submits
                .iter()
                .find(|(case, _)| *case == submit)
                .unwrap_or_else(|| panic!("{name} names {submit}, which is no case of submits"));
            (
                name,
                submit,
                SubmitCall {
                    submit: named.clone(),
                    ..call
                },
            )
        })
        .collect()
}

/// A host's answers to the host call `verifiers`.
fn verifiers() -> Vec<(&'static str, Verifiers)> {
    vec![
        // An app's own account, another app, its own validator, and an
        // account whose number is a hash.
        (
            "a-list",
            Verifiers {
                list: Some(vec![
                    account!("ethbridge"),
                    account!("verify-eth"),
                    account!("ethbridge+255"),
                    HASHED_ACCOUNT,
                ]),
            },
        ),
        // The app has none: not the same as a host that could not read it.
        (
            "an-empty-list",
            Verifiers {
                list: Some(Vec::new()),
            },
        ),
        ("not-read", Verifiers { list: None }),
    ]
}

fn quoted(text: &str) -> String {
    format!("\"{text}\"")
}

/// A text, or `null` where there is none.
fn text_or_null(text: Option<String>) -> String {
    text.map_or("null".to_string(), |text| quoted(&text))
}

/// A list of texts, or `null` where there is none.
fn list_or_null(texts: Option<Vec<String>>) -> String {
    texts.map_or("null".to_string(), |texts| {
        let each: Vec<String> = texts.iter().map(|text| quoted(text)).collect();
        format!("[{}]", each.join(", "))
    })
}

fn action_members(action: &TxAction) -> String {
    format!(
        "{{\"service\": {}, \"serviceText\": {}, \"method\": {}, \"methodText\": {}, \"data\": {}}}",
        quoted(&action.service.value.to_string()),
        quoted(&action.service.text()),
        quoted(&action.method.value.to_string()),
        quoted(&action.method.to_string()),
        quoted(&hex(&action.data)),
    )
}

fn evidence_members(piece: &Evidence) -> String {
    format!(
        "{{\"verifyService\": {}, \"verifyServiceText\": {}, \"claim\": {}, \"proof\": {}}}",
        quoted(&piece.verify_service.value.to_string()),
        quoted(&piece.verify_service.text()),
        quoted(&hex(&piece.claim)),
        quoted(&hex(&piece.proof)),
    )
}

const ABOUT: &str = "The packed records the broker and a host pass each other about a transaction (psibase_broker::Submit, psibase_broker::SubmitCall, psibase_broker::Verifiers). Every number is decimal digits in a string; every byte string is lower-case hex; a member that ends in Text is for a person reading this file and decides nothing. submits: one Submit each, the transaction to sign and push as the signed-in user. actions: for each action the service and the method, by the numbers the chain reads them by, and its packed arguments. evidence: the pieces the transaction carries (null: the record has none). evidenceBy: for each piece, the app whose plugin attached it (null: the record does not say). own: the positions in actions of the submitting plugin's own actions (null: the record does not say, which is not the empty list). calls: one SubmitCall each, the body of the host call submit and all a host decides a transaction by. Its packed bytes hold its Submit inline; submit names the case of submits that it is, whose members are stated there, and every case of submits is the submit of a call. from: the app whose module asked. app: the app whose plugin submitted. origin: the app whose view began the chain of requests. root: the view's request at the root of that chain (0: none), a whole number of 64 bits. fuel: how many of the actions lead, added for fuel. ownView: the submitting plugin's own app's view asked it, directly. confirm: the user is asked first. joined: the services whose plugins added actions with their word that the user allowed them, and how (1: once, 2: standing). permission: the words of a submit_under (null: none). under: the service whose plugin submitted under a standing permission it keeps, when that is why the user is not asked (null: none). Not every call is a send: the broker's own test (rust/psibase_broker/src/broker.rs) makes each send by modules, holds the body of the host call to these bytes, and names the cases no broker hands out (a Submit of an older form, a piece out of bounds, a service no plugin names), which a reader reads as stated all the same. verifiers: one Verifiers each, a host's answer to the host call verifiers. list: the verify services an app's plugin may name in evidence (null: the host could not read it, which is not the empty list). A transaction's result goes back as one packed psibase_client_plugin::host::Applied: its cases are the section applied of rust/psibase_client_plugin/tests/data/packed-actions.json. WRITTEN BY rust/psibase_broker/tests/packed_submits.rs (UPDATE_VECTORS=1), which holds this file to its own cases; read by the terminal's driver and the browser's host.";

/// An account as a call states it: its number, and its text for a person.
fn account_members(member: &str, account: AccountNumber) -> String {
    format!(
        "\"{member}\": {}, \"{member}Text\": {}",
        quoted(&account.value.to_string()),
        quoted(&account.text()),
    )
}

fn call_members(name: &str, submit: &str, call: &SubmitCall) -> String {
    let joined: Vec<String> = call
        .joined
        .iter()
        .map(|joined| {
            format!(
                "{{{}, \"how\": {}}}",
                account_members("service", joined.service),
                quoted(&joined.how.to_string()),
            )
        })
        .collect();
    format!(
        "  {{\"name\": {}, {}, {}, {}, \"root\": {}, \"fuel\": {}, \"ownView\": {}, \"confirm\": {}, \"joined\": [{}], \"submit\": {}, \"permission\": {}, \"under\": {}, \"underText\": {}, \"packed\": {}}}",
        quoted(name),
        account_members("from", call.from),
        account_members("app", call.app),
        account_members("origin", call.origin),
        quoted(&call.root.to_string()),
        quoted(&call.fuel.to_string()),
        call.own_view,
        call.confirm,
        joined.join(", "),
        quoted(submit),
        text_or_null(call.permission.clone()),
        text_or_null(call.under.map(|under| under.value.to_string())),
        text_or_null(call.under.map(|under| under.text())),
        quoted(&hex(&psio::to_pssz(call)))
    )
}

fn verifiers_members(name: &str, said: &Verifiers) -> String {
    let list = said.list.as_ref();
    format!(
        "  {{\"name\": {}, \"list\": {}, \"listText\": {}, \"packed\": {}}}",
        quoted(name),
        list_or_null(list.map(|list| list.iter().map(|a| a.value.to_string()).collect())),
        list_or_null(list.map(|list| list.iter().map(|a| a.text()).collect())),
        quoted(&hex(&psio::to_pssz(said)))
    )
}

/// The whole file, as this crate's cases make it.
fn file() -> String {
    let mut out = String::from("{\n");
    out += &format!(" \"about\": {},\n", quoted(ABOUT));
    out += " \"submits\": [\n";
    let rows: Vec<String> = submits()
        .iter()
        .map(|(name, submit)| {
            let actions: Vec<String> = submit.actions.iter().map(action_members).collect();
            let evidence = submit
                .evidence
                .as_ref()
                .map_or("null".to_string(), |pieces| {
                    let each: Vec<String> = pieces.iter().map(evidence_members).collect();
                    format!("[{}]", each.join(", "))
                });
            let attached = submit.evidence_by.as_ref();
            format!(
                "  {{\"name\": {}, \"actions\": [{}], \"evidence\": {}, \"evidenceBy\": {}, \"evidenceByText\": {}, \"own\": {}, \"packed\": {}}}",
                quoted(name),
                actions.join(", "),
                evidence,
                list_or_null(
                    attached.map(|apps| apps.iter().map(|app| app.value.to_string()).collect())
                ),
                list_or_null(attached.map(|apps| apps.iter().map(|app| app.text()).collect())),
                list_or_null(
                    submit
                        .own
                        .as_ref()
                        .map(|own| own.iter().map(|at| at.to_string()).collect())
                ),
                quoted(&hex(&psio::to_pssz(submit)))
            )
        })
        .collect();
    out += &rows.join(",\n");
    out += "\n ],\n \"calls\": [\n";
    let rows: Vec<String> = calls()
        .iter()
        .map(|(name, submit, call)| call_members(name, submit, call))
        .collect();
    out += &rows.join(",\n");
    out += "\n ],\n \"verifiers\": [\n";
    let rows: Vec<String> = verifiers()
        .iter()
        .map(|(name, said)| verifiers_members(name, said))
        .collect();
    out += &rows.join(",\n");
    out += "\n ]\n}\n";
    out
}

const PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/data/packed-submits.json"
);

/// THE FILE IS WHAT THIS CRATE PACKS: a change to the record's members,
/// their order or a number type's packed form changes these bytes and
/// fails here until the file is written again on purpose, and every host's
/// test then reads the new bytes.
#[test]
fn the_submits_every_host_reads_are_these_bytes() {
    let now = file();
    if std::env::var("UPDATE_VECTORS").is_ok() {
        std::fs::create_dir_all(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data")).unwrap();
        std::fs::write(PATH, &now).unwrap();
    }
    assert_eq!(
        std::fs::read_to_string(PATH).unwrap_or_default(),
        now,
        "run once with UPDATE_VECTORS=1 if the change is meant"
    );
}

#[derive(Debug, Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct ActionRow {
    service: String,
    method: String,
    data: String,
}

#[derive(Debug, Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct EvidenceRow {
    verify_service: String,
    claim: String,
    proof: String,
}

#[derive(Debug, Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct SubmitRow {
    name: String,
    actions: Vec<ActionRow>,
    evidence: Option<Vec<EvidenceRow>>,
    evidence_by: Option<Vec<String>>,
    own: Option<Vec<String>>,
    packed: String,
}

#[derive(Debug, Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct JoinedRow {
    service: String,
    how: String,
}

#[derive(Debug, Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct CallRow {
    name: String,
    from: String,
    app: String,
    origin: String,
    root: String,
    fuel: String,
    own_view: bool,
    confirm: bool,
    joined: Vec<JoinedRow>,
    /// The name of a case of `submits`.
    submit: String,
    permission: Option<String>,
    under: Option<String>,
    packed: String,
}

#[derive(Debug, Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct VerifiersRow {
    name: String,
    list: Option<Vec<String>>,
    packed: String,
}

#[derive(Debug, Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct Vectors {
    submits: Vec<SubmitRow>,
    calls: Vec<CallRow>,
    verifiers: Vec<VerifiersRow>,
}

fn number(digits: &str) -> u64 {
    digits.parse().expect("decimal digits")
}

/// The record a row states, member by member.
fn stated(row: &SubmitRow) -> Submit {
    Submit {
        actions: row
            .actions
            .iter()
            .map(|action| TxAction {
                service: AccountNumber::new(number(&action.service)),
                method: MethodNumber::new(number(&action.method)),
                data: unhex(&action.data),
            })
            .collect(),
        evidence: row.evidence.as_ref().map(|pieces| {
            pieces
                .iter()
                .map(|piece| Evidence {
                    verify_service: AccountNumber::new(number(&piece.verify_service)),
                    claim: unhex(&piece.claim),
                    proof: unhex(&piece.proof),
                })
                .collect()
        }),
        evidence_by: row.evidence_by.as_ref().map(|by| {
            by.iter()
                .map(|app| AccountNumber::new(number(app)))
                .collect()
        }),
        own: row
            .own
            .as_ref()
            .map(|own| own.iter().map(|at| number(at) as u32).collect()),
    }
}

/// THE OTHER WAY ROUND, as a host that is handed the file does it: the
/// bytes of each case unpack to the members the file states, and the
/// members pack to the bytes. A record whose members were written to the
/// file wrongly fails here though the bytes are its own; so does a member
/// that is absent where the file says an empty list, or the reverse.
#[test]
fn each_submits_bytes_read_as_the_members_the_file_states() {
    let vectors: Vectors = psio::from_json(&std::fs::read_to_string(PATH).unwrap()).unwrap();
    let cases = submits();
    assert_eq!(vectors.submits.len(), cases.len());
    for (row, (name, case)) in vectors.submits.iter().zip(&cases) {
        assert_eq!(&row.name, name);
        let stated = stated(row);
        assert_eq!(&stated, case, "{name}");
        let read: Submit = psio::from_pssz(&unhex(&row.packed)).expect(name);
        assert_eq!(read, stated, "{name}");
        assert_eq!(hex(&psio::to_pssz(&stated)), row.packed, "{name}");
    }
}

fn account_of(digits: &str) -> AccountNumber {
    AccountNumber::new(number(digits))
}

/// The record a call's row states: its own members, and for its
/// transaction the members the file states under the name the row gives.
fn stated_call(row: &CallRow, submits: &[SubmitRow]) -> SubmitCall {
    let named = submits
        .iter()
        .find(|submit| submit.name == row.submit)
        .unwrap_or_else(|| {
            panic!(
                "{} names {}, which is no case of submits",
                row.name, row.submit
            )
        });
    SubmitCall {
        from: account_of(&row.from),
        app: account_of(&row.app),
        origin: account_of(&row.origin),
        root: number(&row.root),
        fuel: number(&row.fuel) as u32,
        own_view: row.own_view,
        confirm: row.confirm,
        joined: row
            .joined
            .iter()
            .map(|joined| Joined {
                service: account_of(&joined.service),
                how: number(&joined.how) as u8,
            })
            .collect(),
        submit: stated(named),
        permission: row.permission.clone(),
        under: row.under.as_deref().map(account_of),
    }
}

/// A CALL, AS A HOST THAT IS HANDED THE FILE READS IT: the members a row
/// states, with the transaction the file states under the name the row
/// gives, are this crate's case; and the row's bytes read as exactly that
/// record, which packs to exactly those bytes. So a host whose one reader
/// is the call's is held, through it, to every form of the transaction.
#[test]
fn each_calls_bytes_read_as_the_members_the_file_states_with_the_submit_it_names() {
    let vectors: Vectors = psio::from_json(&std::fs::read_to_string(PATH).unwrap()).unwrap();
    let stated: Vec<(String, String, SubmitCall)> = vectors
        .calls
        .iter()
        .map(|row| {
            (
                row.name.clone(),
                row.submit.clone(),
                stated_call(row, &vectors.submits),
            )
        })
        .collect();
    let cases: Vec<(String, String, SubmitCall)> = calls()
        .into_iter()
        .map(|(name, submit, call)| (name.to_string(), submit.to_string(), call))
        .collect();
    assert_eq!(stated, cases);
    for (row, (name, _, call)) in vectors.calls.iter().zip(&stated) {
        let packed = unhex(&row.packed);
        assert_eq!(
            (
                psio::from_pssz::<SubmitCall>(&packed).ok().as_ref(),
                psio::to_pssz(call)
            ),
            (Some(call), packed),
            "{name}"
        );
    }
}

/// EVERY FORM OF THE TRANSACTION IS IN A CALL: each case of `submits` is
/// the transaction of at least one case of `calls`.
#[test]
fn every_case_of_submits_is_the_submit_of_a_call() {
    let calls = calls();
    let in_none: Vec<&str> = submits()
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| !calls.iter().any(|(_, submit, _)| submit == name))
        .collect();
    assert_eq!(in_none, Vec::<&str>::new());
}

/// A HOST'S LIST OF VERIFIERS, the same way: what a row states is this
/// crate's case (a list, the empty list, or none where it could not be
/// read), and the row's bytes read as exactly that record, which packs to
/// exactly those bytes.
#[test]
fn each_list_of_verifiers_reads_as_the_file_states_it() {
    let vectors: Vectors = psio::from_json(&std::fs::read_to_string(PATH).unwrap()).unwrap();
    let stated: Vec<(String, Verifiers)> = vectors
        .verifiers
        .iter()
        .map(|row| {
            let list = row
                .list
                .as_ref()
                .map(|list| list.iter().map(|digits| account_of(digits)).collect());
            (row.name.clone(), Verifiers { list })
        })
        .collect();
    let cases: Vec<(String, Verifiers)> = verifiers()
        .into_iter()
        .map(|(name, said)| (name.to_string(), said))
        .collect();
    assert_eq!(stated, cases);
    for (row, (name, said)) in vectors.verifiers.iter().zip(&stated) {
        let packed = unhex(&row.packed);
        assert_eq!(
            (
                psio::from_pssz::<Verifiers>(&packed).ok().as_ref(),
                psio::to_pssz(said)
            ),
            (Some(said), packed),
            "{name}"
        );
    }
}

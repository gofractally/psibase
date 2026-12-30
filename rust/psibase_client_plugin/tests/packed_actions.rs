//! The packed forms a transaction's actions travel in between a client
//! plugin and its host, held to the vectors EVERY HOST READS
//! (`tests/data/packed-actions.json`): the broker, the terminal's driver and
//! the browser's host read the same file, so that an action, a piece of
//! evidence and the answer to a submit are one definition, proved by the
//! same bytes on every side.
//!
//! In the file every number is decimal digits in a string (a method's or an
//! account's number does not fit a JavaScript number), every byte string is
//! lower-case hex, and the `...Text` members are for a person reading the
//! file: no reader decides anything by them.

use pcp::host::{Action, Applied, Evidence};
use pcp::stamp::Stamp;
use pcp::{account, method, AccountNumber, MethodNumber};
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

fn own(method: MethodNumber, data: &[u8]) -> Action {
    Action {
        method,
        data: data.to_vec(),
        service: None,
    }
}

fn of(service: AccountNumber, method: MethodNumber, data: &[u8]) -> Action {
    Action {
        method,
        data: data.to_vec(),
        service: Some(service),
    }
}

fn actions() -> Vec<(&'static str, Action)> {
    vec![
        ("own", own(method!("transfer"), &[0, 7, 0])),
        ("own-no-arguments", own(method!("init"), &[])),
        ("own-hashed-method", own(HASHED_METHOD, &[1])),
        (
            "own-arguments-with-zeros",
            own(method!("setCode"), &[0, 0, 0, 0, 255, 0, 0, 0, 0, 1, 0]),
        ),
        (
            "fronted",
            of(account!("setcode"), method!("setCode"), &[2, 0, 2]),
        ),
        (
            "fronted-numbered-service",
            of(account!("relay+255"), method!("notify"), &[9]),
        ),
        (
            "fronted-hashed-service",
            of(HASHED_ACCOUNT, HASHED_METHOD, &[]),
        ),
    ]
}

/// What the broker makes of an action a plugin of `app` adds: the service
/// it stamps, or none where it refuses the whole request.
fn stamping() -> Vec<(&'static str, AccountNumber, Action, Option<AccountNumber>)> {
    let tokens = account!("tokens");
    let accounts = account!("accounts");
    let setcode = account!("setcode");
    vec![
        (
            "own-is-the-plugins-app",
            tokens,
            own(method!("transfer"), &[1]),
            Some(tokens),
        ),
        (
            "the-front-adds-for-the-service-it-fronts",
            accounts,
            of(setcode, method!("setCode"), &[1]),
            Some(setcode),
        ),
        (
            "refused-not-the-front",
            tokens,
            of(setcode, method!("setCode"), &[1]),
            None,
        ),
        (
            "refused-own-service-named",
            tokens,
            of(tokens, method!("transfer"), &[1]),
            None,
        ),
        (
            "refused-service-zero",
            accounts,
            of(AccountNumber::new(0), method!("setCode"), &[1]),
            None,
        ),
        (
            "refused-method-zero",
            tokens,
            own(MethodNumber::new(0), &[1]),
            None,
        ),
        (
            "refused-method-zero-for-a-fronted-service",
            accounts,
            of(setcode, MethodNumber::new(0), &[1]),
            None,
        ),
    ]
}

fn lists() -> Vec<(&'static str, Vec<Action>)> {
    let named = actions();
    let pick = |name: &str| {
        named
            .iter()
            .find(|(n, _)| *n == name)
            .expect("a named action")
            .1
            .clone()
    };
    vec![
        ("none", vec![]),
        ("one", vec![pick("own")]),
        (
            "three",
            vec![pick("own"), pick("fronted"), pick("own-hashed-method")],
        ),
    ]
}

fn evidence() -> Vec<(&'static str, Evidence)> {
    vec![
        (
            "numbered-verify-service",
            Evidence {
                verify_service: account!("relay+255"),
                claim: vec![0x11; 32],
                proof: vec![0, 1, 0, 2, 0],
            },
        ),
        (
            "hashed-verify-service-empty-proof",
            Evidence {
                verify_service: HASHED_ACCOUNT,
                claim: vec![7],
                proof: vec![],
            },
        ),
    ]
}

fn applied() -> Vec<(&'static str, Applied)> {
    let block = Some(Stamp {
        number: 78,
        id: "ab".repeat(32),
    });
    vec![
        (
            "id-block-answers",
            Applied {
                id: Some([0xcd; 32]),
                block: block.clone(),
                answers: Some(vec![vec![], vec![7, 0, 0, 0], vec![]]),
            },
        ),
        (
            "no-id-block-number-only",
            Applied {
                id: None,
                block: Some(Stamp {
                    number: 5,
                    id: String::new(),
                }),
                answers: None,
            },
        ),
        (
            "id-alone",
            Applied {
                id: Some([1; 32]),
                block: None,
                answers: None,
            },
        ),
        (
            "the-plugin-added-no-action",
            Applied {
                id: Some([0xcd; 32]),
                block,
                answers: Some(vec![]),
            },
        ),
        (
            "nothing-known",
            Applied {
                id: None,
                block: None,
                answers: None,
            },
        ),
    ]
}

fn quoted(text: &str) -> String {
    format!("\"{text}\"")
}

fn or_null(text: Option<String>) -> String {
    text.map_or("null".to_string(), |t| quoted(&t))
}

fn action_members(action: &Action) -> String {
    format!(
        "\"method\": {}, \"methodText\": {}, \"service\": {}, \"serviceText\": {}, \"data\": {}",
        quoted(&action.method.value.to_string()),
        quoted(&action.method.to_string()),
        or_null(action.service.map(|s| s.value.to_string())),
        or_null(action.service.map(|s| s.text())),
        quoted(&hex(&action.data)),
    )
}

const ABOUT: &str = "The packed forms a transaction's actions travel in between a client plugin and its host (psibase_client_plugin::host::Action, Evidence, Applied). Every number is decimal digits in a string; every byte string is lower-case hex; a member that ends in Text is for a person reading this file and decides nothing. actions: one Action each (service null: the plugin's own service). lists: a list of Actions, named by their names above, as the calls submit and tx_add carry it. evidence: one Evidence each. applied: one Applied each (id null: the host was not told the id; blockNumber null: no block; blockId empty: only the number is known; answers null: none given). stamping: what the broker makes of an action that a plugin of app adds: stamped is the service it writes on the action, null where it refuses the whole request. WRITTEN BY rust/psibase_client_plugin/tests/packed_actions.rs (UPDATE_VECTORS=1), which holds this file to its own cases; read by the broker's tests, the terminal's driver and the browser's host.";

/// The whole file, as this crate's cases make it.
fn file() -> String {
    let mut out = String::from("{\n");
    out += &format!(" \"about\": {},\n", quoted(ABOUT));
    out += " \"actions\": [\n";
    let rows: Vec<String> = actions()
        .iter()
        .map(|(name, action)| {
            format!(
                "  {{\"name\": {}, {}, \"packed\": {}}}",
                quoted(name),
                action_members(action),
                quoted(&hex(&psio::to_pssz(action)))
            )
        })
        .collect();
    out += &rows.join(",\n");
    out += "\n ],\n \"lists\": [\n";
    let named = actions();
    let rows: Vec<String> = lists()
        .iter()
        .map(|(name, list)| {
            let names: Vec<String> = list
                .iter()
                .map(|a| quoted(named.iter().find(|(_, b)| b == a).expect("named").0))
                .collect();
            format!(
                "  {{\"name\": {}, \"actions\": [{}], \"packed\": {}}}",
                quoted(name),
                names.join(", "),
                quoted(&hex(&psio::to_pssz(list)))
            )
        })
        .collect();
    out += &rows.join(",\n");
    out += "\n ],\n \"evidence\": [\n";
    let rows: Vec<String> = evidence()
        .iter()
        .map(|(name, piece)| {
            format!(
                "  {{\"name\": {}, \"verifyService\": {}, \"verifyServiceText\": {}, \"claim\": {}, \"proof\": {}, \"packed\": {}}}",
                quoted(name),
                quoted(&piece.verify_service.value.to_string()),
                quoted(&piece.verify_service.text()),
                quoted(&hex(&piece.claim)),
                quoted(&hex(&piece.proof)),
                quoted(&hex(&psio::to_pssz(piece)))
            )
        })
        .collect();
    out += &rows.join(",\n");
    out += "\n ],\n \"applied\": [\n";
    let rows: Vec<String> = applied()
        .iter()
        .map(|(name, applied)| {
            let answers = applied.answers.as_ref().map_or("null".to_string(), |list| {
                let each: Vec<String> = list.iter().map(|a| quoted(&hex(a))).collect();
                format!("[{}]", each.join(", "))
            });
            format!(
                "  {{\"name\": {}, \"id\": {}, \"blockNumber\": {}, \"blockId\": {}, \"answers\": {}, \"packed\": {}}}",
                quoted(name),
                or_null(applied.id.map(|id| hex(&id))),
                or_null(applied.block.as_ref().map(|b| b.number.to_string())),
                or_null(applied.block.as_ref().map(|b| b.id.clone())),
                answers,
                quoted(&hex(&psio::to_pssz(applied)))
            )
        })
        .collect();
    out += &rows.join(",\n");
    out += "\n ],\n \"stamping\": [\n";
    let rows: Vec<String> = stamping()
        .iter()
        .map(|(name, app, action, stamped)| {
            format!(
                "  {{\"name\": {}, \"app\": {}, \"appText\": {}, {}, \"packed\": {}, \"stamped\": {}}}",
                quoted(name),
                quoted(&app.value.to_string()),
                quoted(&app.text()),
                action_members(action),
                quoted(&hex(&psio::to_pssz(action))),
                or_null(stamped.map(|s| s.value.to_string())),
            )
        })
        .collect();
    out += &rows.join(",\n");
    out += "\n ]\n}\n";
    out
}

const PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/data/packed-actions.json"
);

/// THE FILE IS WHAT THIS CRATE PACKS: a change to a record's members, their
/// order or a number type's packed form changes these bytes and fails here
/// until the file is written again on purpose, and every host's test then
/// reads the new bytes.
#[test]
fn the_vectors_every_host_reads_are_these_bytes() {
    let now = file();
    if std::env::var("UPDATE_VECTORS").is_ok() {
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
    name: String,
    method: String,
    service: Option<String>,
    data: String,
    packed: String,
}

#[derive(Debug, Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct ListRow {
    name: String,
    actions: Vec<String>,
    packed: String,
}

#[derive(Debug, Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct EvidenceRow {
    name: String,
    verify_service: String,
    claim: String,
    proof: String,
    packed: String,
}

#[derive(Debug, Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct AppliedRow {
    name: String,
    id: Option<String>,
    block_number: Option<String>,
    block_id: Option<String>,
    answers: Option<Vec<String>>,
    packed: String,
}

#[derive(Debug, Default, JsonText)]
#[psio(rename_all = "camelCase")]
struct Vectors {
    actions: Vec<ActionRow>,
    lists: Vec<ListRow>,
    evidence: Vec<EvidenceRow>,
    applied: Vec<AppliedRow>,
}

fn number(digits: &str) -> u64 {
    digits.parse().expect("decimal digits")
}

fn action_of(row: &ActionRow) -> Action {
    Action {
        method: MethodNumber::new(number(&row.method)),
        data: unhex(&row.data),
        service: row
            .service
            .as_deref()
            .map(|s| AccountNumber::new(number(s))),
    }
}

/// THE OTHER WAY ROUND, as a host that is handed the file does it: the
/// bytes of each case unpack to the members the file states, and the
/// members pack to the bytes. A record whose members were written to the
/// file wrongly fails here though the bytes are its own.
#[test]
fn each_cases_bytes_read_as_the_members_the_file_states() {
    let vectors: Vectors = psio::from_json(&std::fs::read_to_string(PATH).unwrap()).unwrap();
    assert_eq!(vectors.actions.len(), actions().len());
    for row in &vectors.actions {
        let stated = action_of(row);
        let read: Action = psio::from_pssz(&unhex(&row.packed)).expect(&row.name);
        assert_eq!(read, stated, "{}", row.name);
        assert_eq!(hex(&psio::to_pssz(&stated)), row.packed, "{}", row.name);
    }
    for row in &vectors.lists {
        let stated: Vec<Action> = row
            .actions
            .iter()
            .map(|name| {
                action_of(
                    vectors
                        .actions
                        .iter()
                        .find(|a| &a.name == name)
                        .expect("a named action"),
                )
            })
            .collect();
        let read: Vec<Action> = psio::from_pssz(&unhex(&row.packed)).expect(&row.name);
        assert_eq!(read, stated, "{}", row.name);
    }
    for row in &vectors.evidence {
        let stated = Evidence {
            verify_service: AccountNumber::new(number(&row.verify_service)),
            claim: unhex(&row.claim),
            proof: unhex(&row.proof),
        };
        let read: Evidence = psio::from_pssz(&unhex(&row.packed)).expect(&row.name);
        assert_eq!(read, stated, "{}", row.name);
    }
    for row in &vectors.applied {
        let stated = Applied {
            id: row
                .id
                .as_deref()
                .map(|id| unhex(id).try_into().expect("32 bytes")),
            block: row.block_number.as_deref().map(|n| Stamp {
                number: number(n) as u32,
                id: row.block_id.clone().unwrap_or_default(),
            }),
            answers: row
                .answers
                .as_ref()
                .map(|list| list.iter().map(|a| unhex(a)).collect()),
        };
        let read: Applied = psio::from_pssz(&unhex(&row.packed)).expect(&row.name);
        assert_eq!(read, stated, "{}", row.name);
        assert_eq!(hex(&psio::to_pssz(&stated)), row.packed, "{}", row.name);
    }
}

/// The numbers the file states are the numbers of the names beside them:
/// the constants made at compile time, the codec at run time and the text
/// read back agree, a hashed method and a hashed account among them.
#[test]
fn a_number_made_at_compile_time_is_the_codecs_and_reads_back() {
    const TRANSFER: MethodNumber = method!("transfer");
    assert_eq!(
        TRANSFER.value,
        psio::compress_name::method_to_number("transfer")
    );
    assert_eq!(TRANSFER.to_string(), "transfer");
    assert!(HASHED_METHOD.is_hashed());
    assert!(HASHED_METHOD.value > (1 << 53));
    assert_eq!(HASHED_METHOD.value, 0xaa24_77df_0186_0b76);
    assert_eq!(
        MethodNumber::from_name(&HASHED_METHOD.to_string()),
        HASHED_METHOD
    );
    const SETCODE: AccountNumber = account!("setcode");
    assert_eq!(Some(SETCODE), AccountNumber::from_text("setcode"));
    assert_eq!(SETCODE.text(), "setcode");
    assert!(HASHED_ACCOUNT.is_hashed());
    assert_eq!(HASHED_ACCOUNT.value, 0xec95_e346_6998_3b00);
    let numbered = account!("relay+255");
    assert_eq!(numbered.subaccount().0, 255);
    assert_eq!(numbered.base(), account!("relay"));
    // A number type packs as its 8 bytes, low byte first, and nothing else.
    assert_eq!(psio::to_pssz(&TRANSFER), TRANSFER.value.to_le_bytes());
    assert_eq!(psio::to_pssz(&SETCODE), SETCODE.value.to_le_bytes());
}

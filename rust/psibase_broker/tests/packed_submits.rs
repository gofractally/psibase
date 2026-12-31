//! The packed form of the transaction the broker hands a host to sign
//! (`psibase_broker::Submit`), held to the vectors EVERY HOST READS
//! (`tests/data/packed-submits.json`): the terminal's driver and the
//! browser's host read the same file, so that what the broker packs and
//! what a host reads are one definition, proved by the same bytes on every
//! side.
//!
//! The file is in the form of the plugin library's own
//! (`rust/psibase_client_plugin/tests/data/packed-actions.json`): every
//! number is decimal digits in a string (an account's or a method's number
//! does not fit a JavaScript number), every byte string is lower-case hex,
//! and the `...Text` members are for a person reading the file: no reader
//! decides anything by them.

use pcp::host::Evidence;
use pcp::{account, method, AccountNumber, MethodNumber};
use psibase_broker::{Submit, TxAction};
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

fn quoted(text: &str) -> String {
    format!("\"{text}\"")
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

const ABOUT: &str = "The packed form of the transaction the broker hands a host to sign and push as the signed-in user (psibase_broker::Submit). Every number is decimal digits in a string; every byte string is lower-case hex; a member that ends in Text is for a person reading this file and decides nothing. submits: one Submit each. actions: for each action the service and the method, by the numbers the chain reads them by, and its packed arguments. evidence: the pieces the transaction carries (null: the record has none). evidenceBy: for each piece, the app whose plugin attached it (null: the record does not say). own: the positions in actions of the submitting plugin's own actions (null: the record does not say, which is not the empty list). WRITTEN BY rust/psibase_broker/tests/packed_submits.rs (UPDATE_VECTORS=1), which holds this file to its own cases; read by the terminal's driver and the browser's host.";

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
struct Vectors {
    submits: Vec<SubmitRow>,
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

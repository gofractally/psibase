//! The maker against the library's own vectors
//! (doc/consensus/vectors/signed-transaction.json; read, not copied) and
//! against the library called directly.

use psibase::{SignFor, SigningHead, Tapos, Transaction};
use serde_json::{json, Value};
use transaction_maker::call;

fn vectors() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../../doc/consensus/vectors/signed-transaction.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(digits: &str) -> Vec<u8> {
    (0..digits.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&digits[at..at + 2], 16).unwrap())
        .collect()
}

/// A number of a vector file, which writes one of 64 bits as text.
fn int(value: &Value) -> i64 {
    value
        .as_i64()
        .unwrap_or_else(|| value.as_str().unwrap().parse().unwrap())
}

fn ok(name: &str, asked: Value) -> Value {
    let said: Value = serde_json::from_str(&call(name, &asked.to_string())).unwrap();
    assert!(said.get("error").is_none(), "{name}: {said}");
    said["ok"].clone()
}

fn error(name: &str, asked: Value) -> String {
    let said: Value = serde_json::from_str(&call(name, &asked.to_string())).unwrap();
    assert!(said.get("ok").is_none(), "{name}: {said}");
    said["error"].as_str().unwrap().to_string()
}

/// A transaction's actions and claims as the host hands them over.
fn lists(transaction: &Transaction) -> (Value, Value) {
    let actions = transaction
        .actions
        .iter()
        .map(|action| {
            json!({
                "sender": action.sender.value.to_string(),
                "service": action.service.value.to_string(),
                "method": action.method.value.to_string(),
                "rawData": hex(&action.rawData),
            })
        })
        .collect();
    let claims = transaction
        .claims
        .iter()
        .map(|claim| json!({ "verifier": hex(&claim.verifier), "rawData": hex(&claim.rawData) }))
        .collect();
    (actions, claims)
}

/// The vector file's first head, and a transaction with two actions and one claim.
fn sample() -> (String, SigningHead, Transaction) {
    let all = vectors();
    let packed = all["signingHead"][0]["packed"]
        .as_str()
        .unwrap()
        .to_string();
    let head = SigningHead::of_packed(&unhex(&packed)).unwrap();
    let transaction = all["transactions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            psio::from_pssz::<Transaction>(&unhex(v["transaction"].as_str().unwrap())).unwrap()
        })
        .find(|t| !t.actions.is_empty() && !t.claims.is_empty())
        .unwrap();
    (packed, head, transaction)
}

/// THE BYTES ARE THE VECTORS': every transaction of the vector file that a
/// signer makes for a block (all but the sign-in, which names none), made
/// here from its actions and claims for a head that names the vector's
/// block, is the vector's packed transaction, id and signed hash. The same
/// cases the legacy `transact` plugin's header is held to
/// (packages/system/Transact/plugin/admin/src/replay.rs), under the same
/// pair (its `head_of_the_vectors_budgets`): 0x2000 for one claim, 0x4000
/// for two.
#[test]
fn the_vectors_transactions_are_made_byte_for_byte() {
    let all = vectors();
    let check = psibase::claim_gas::SIGNATURE_CHECK;
    let k = check / 8192 + 1;
    let mut made = vec![];
    for vector in all["transactions"].as_array().unwrap() {
        let flags = int(&vector["tapos"]["flags"]);
        if flags & 1 != 0 {
            continue;
        }
        let transaction: Transaction =
            psio::from_pssz(&unhex(vector["transaction"].as_str().unwrap())).unwrap();
        let named = int(&vector["namedBlock"]) as u32;
        let head = SigningHead {
            headNum: named + 3,
            headTime: psibase::TimePointSec::from_ticks(1_800_000_000),
            refBlockIndex: int(&vector["tapos"]["refBlockIndex"]) as u8,
            refBlockNum: named,
            refBlockId: unhex(vector["blockId"].as_str().unwrap())
                .try_into()
                .unwrap(),
            isFinal: true,
            claimGasLimit: psibase::claim_gas::TOP * k,
            claimGasSetup: 8192 * k - check,
        };
        // A sequenced one: the vector's sequence is the one after what this host kept.
        let sequence = int(&vector["tapos"]["expiration"]);
        let sequenced = if flags == 2 {
            json!({ "kept": sequence - 1 })
        } else {
            Value::Null
        };
        let (actions, claims) = lists(&transaction);
        let said = ok(
            "toSign",
            json!({ "head": hex(&psio::to_pssz(&head)), "actions": actions, "claims": claims, "sequenced": sequenced }),
        );
        let name = vector["name"].as_str().unwrap();
        assert_eq!(said["packed"], vector["transaction"], "{name}");
        assert_eq!(said["id"], vector["id"], "{name}");
        assert_eq!(said["signedHash"], vector["signedHash"], "{name}");
        assert_eq!(
            said["sequence"],
            if flags == 2 {
                json!(sequence)
            } else {
                Value::Null
            },
            "{name}"
        );
        made.push(name);
    }
    assert_eq!(
        made,
        [
            "one action, one claim, a recent block",
            "the same transaction on a fork with another block 387",
            "sequenced, an old block",
            "two actions, two claims",
            "no claim"
        ]
    );
}

#[test]
fn the_pushed_record_is_the_vectors() {
    let all = vectors();
    let records = all["signedTransaction"].as_array().unwrap();
    assert!(records.len() >= 2);
    for vector in records {
        let said = ok(
            "signed",
            json!({ "packed": vector["transaction"], "proofs": vector["proofs"] }),
        );
        assert_eq!(said["signed"], vector["packed"], "{}", vector["name"]);
    }
}

#[test]
fn sequenced_is_the_librarys_header_and_sequence() {
    let (packed, head, transaction) = sample();
    let (actions, claims) = lists(&transaction);
    let seconds = head.headTime.ticks();
    // Nothing kept: the head's time. Kept at or above it: one more. Kept further ahead than a chain holds: dropped.
    let cases = [
        (Value::Null, seconds as u32),
        (json!(seconds as u32 - 5), seconds as u32),
        (json!(seconds as u32), seconds as u32 + 1),
        (json!(seconds as u32 + 40), seconds as u32 + 41),
        (json!(seconds as u32 + 3601), seconds as u32),
    ];
    for (kept, sequence) in cases {
        let said = ok(
            "toSign",
            json!({ "head": packed, "actions": actions, "claims": claims, "sequenced": { "kept": kept } }),
        );
        assert_eq!(said["sequence"], json!(sequence), "kept {kept}");
        let direct = psibase::to_sign(
            Transaction {
                tapos: Tapos::sequenced(sequence, head.refBlockIndex),
                ..transaction.clone()
            },
            &SignFor::block(&head),
        )
        .unwrap();
        assert_eq!(said["packed"], json!(hex(&direct.packed)));
        assert_eq!(said["id"], json!(hex(&direct.id)));
        assert_eq!(said["signedHash"], json!(hex(&direct.signed_hash)));
        let header = psio::from_pssz::<Transaction>(&direct.packed)
            .unwrap()
            .tapos;
        assert!(header.is_sequenced());
        assert_eq!(
            Some(header.claimBudget),
            head.signature_budget(transaction.claims.len())
        );
    }
}

#[test]
fn what_a_key_signs_changes_with_every_part() {
    let (packed, _, transaction) = sample();
    let all = vectors();
    let (actions, claims) = lists(&transaction);
    let asked = json!({ "head": packed, "actions": actions, "claims": claims, "sequenced": { "kept": null } });
    let hash = |asked: &Value| ok("toSign", asked.clone())["signedHash"].clone();
    let first = hash(&asked);
    let mut hashes = vec![first.clone()];
    let mut changed = |at: &str, to: Value| {
        let mut other = asked.clone();
        *other.pointer_mut(at).unwrap() = to;
        let other = hash(&other);
        assert!(!hashes.contains(&other), "{at}");
        hashes.push(other);
    };
    changed("/actions/0/rawData", json!("00"));
    changed("/actions/0/sender", json!("1"));
    changed("/actions/0/service", json!("2"));
    changed("/actions/0/method", json!("3"));
    changed("/claims/0/rawData", json!("00"));
    changed("/claims/0/verifier", json!("11".repeat(32)));
    changed("/claims", json!([]));
    changed("/sequenced/kept", json!(1_800_000_050u32));
    changed("/sequenced", Value::Null);
    // Another block of the same number: the last byte of its id.
    let id = all["signingHead"][0]["refBlockId"].as_str().unwrap();
    let other = format!(
        "{}{:02x}",
        &id[..62],
        u8::from_str_radix(&id[62..], 16).unwrap() ^ 1
    );
    assert_eq!(packed.matches(id).count(), 1);
    changed("/head", json!(packed.replace(id, &other)));
    let mut more = asked.clone();
    let one = more["actions"][0].clone();
    more["actions"].as_array_mut().unwrap().push(one);
    assert!(!hashes.contains(&hash(&more)), "an action added");
    assert_eq!(hash(&asked), first);
}

#[test]
fn nothing_is_made_for_what_is_not_a_head_or_not_the_lists() {
    let (packed, _, transaction) = sample();
    let (actions, claims) = lists(&transaction);
    let asked = |change: &dyn Fn(&mut Value)| {
        let mut asked =
            json!({ "head": packed, "actions": actions, "claims": claims, "sequenced": null });
        change(&mut asked);
        error("toSign", asked)
    };
    assert!(asked(&|a| a["head"] = json!("00"))
        .starts_with("the node's answer is no head to sign for: "));
    assert!(asked(&|a| a["head"] = json!(format!("{packed}00")))
        .starts_with("the node's answer is no head to sign for: "));
    assert_eq!(asked(&|a| a["head"] = json!("zz")), "the head is not hex");
    // (Four bytes that are no four digits: refused in words, as any text that is not hex.)
    assert_eq!(
        asked(&|a| a["head"] = json!("\u{20ac}a")),
        "the head is not hex"
    );
    assert_eq!(asked(&|a| a["head"] = json!("0")), "the head is not hex");
    assert_eq!(
        asked(&|a| a["actions"][0]["sender"] = json!("alice")),
        "an action's sender is not a number of 64 bits in decimal"
    );
    assert_eq!(
        asked(&|a| a["actions"][0]["method"] = json!("18446744073709551616")),
        "an action's method is not a number of 64 bits in decimal"
    );
    assert_eq!(
        asked(&|a| a["claims"][0]["verifier"] = json!("00")),
        "a claim's verifier is not 32 bytes"
    );
    // A member the maker does not know is not passed over, wherever it stands: a misspelt `sequenced` or `kept`
    // would otherwise be read as none.
    let unread = "the transaction maker cannot read what it was asked: ";
    assert!(asked(&|a| a["actions"][0]["name"] = json!("x")).starts_with(unread));
    assert!(asked(&|a| a["claims"][0]["name"] = json!("x")).starts_with(unread));
    assert!(asked(&|a| a["sequence"] = json!({ "kept": 1 })).starts_with(unread));
    assert!(asked(&|a| a["sequenced"] = json!({ "kept": 1, "keep": 2 })).starts_with(unread));
    assert!(
        error("signed", json!({ "packed": "", "proofs": [], "proof": "" })).starts_with(unread)
    );
    assert!(
        error("answered", json!({ "status": 200, "body": "", "text": "" })).starts_with(unread)
    );
    // The chain's limit does not cover the claims: the library's words, and nothing to sign.
    let many: Vec<Value> = (0..2000).map(|_| claims[0].clone()).collect();
    assert_eq!(
        asked(&|a| a["claims"] = json!(many)),
        psibase::limit_does_not_cover(2000)
    );
    assert_eq!(
        error("nothing", json!({})),
        "the transaction maker has no function `nothing`"
    );
}

const TRX: &str = "bc6b9b6d77bdbcf9d27da8549f9a9a417d6c1a751554537fa81e5a3ad678bde8";

fn refusal(text: &str) -> Value {
    json!({
        "cause": "service",
        "error": { "trxId": TRX, "actionIndex": 1, "service": "tokens", "method": "credit", "bytes": "0102" },
        "text": text,
    })
}

fn answered(status: u16, body: &str) -> Value {
    ok("answered", json!({ "status": status, "body": body }))
}

#[test]
fn an_applied_transaction_and_one_that_is_not() {
    let reply = |level: &str, outcome: &str| {
        json!({ "level": level, "outcome": outcome, "id": TRX }).to_string()
    };
    for level in ["block", "final"] {
        assert_eq!(
            answered(200, &reply(level, "ok")),
            json!({ "applied": true, "words": null, "step": null, "refusal": null, "sequenceLast": null })
        );
    }
    let said = answered(200, &reply("speculative", "ok"));
    assert_eq!(said["applied"], false);
    assert_eq!(said["words"], "The node answered at the level `speculative`: the transaction is not known to be in a block.");
    assert_eq!(
        answered(200, &reply("none", "expired"))["words"],
        "The transaction expired before it was in a block."
    );
    assert_eq!(
        answered(200, &reply("none", "dropped"))["words"],
        "The transaction was not applied (dropped)."
    );
    let mut worded: Value = serde_json::from_str(&reply("none", "failed")).unwrap();
    worded["error"] = json!("its own words");
    assert_eq!(answered(200, &worded.to_string())["words"], "its own words");
    // With no words of the reply's own, the words its trace ends with.
    let mut traced: Value = serde_json::from_str(&reply("none", "failed")).unwrap();
    traced["trace"] = json!({ "actionTraces": [], "error": "the trace's words" });
    assert_eq!(
        answered(200, &traced.to_string())["words"],
        "the trace's words"
    );
    traced["error"] = json!("its own words");
    assert_eq!(answered(200, &traced.to_string())["words"], "its own words");
    // A reply that says `refusal: null` holds none.
    let mut none: Value = serde_json::from_str(&reply("block", "ok")).unwrap();
    none["refusal"] = Value::Null;
    assert_eq!(answered(200, &none.to_string())["applied"], true);
}

#[test]
fn a_refusal_is_read_by_the_librarys_reader_however_it_came() {
    let words = "insufficient balance";
    let expected = json!({
        "applied": false,
        "words": words,
        "step": "action 2 (tokens::credit)",
        "refusal": { "cause": "service", "trxId": TRX, "actionIndex": 1, "service": "tokens", "method": "credit", "bytes": "0102", "text": words },
        "sequenceLast": null,
    });
    assert_eq!(answered(500, &refusal(words).to_string()), expected);
    let reply =
        json!({ "level": "none", "outcome": "trial_failed", "id": TRX, "refusal": refusal(words) });
    assert_eq!(answered(200, &reply.to_string()), expected);
    // Words that are not JSON: a service's refusal with no id and no action.
    let plain = answered(500, " the service is not there \n");
    assert_eq!(plain["words"], "the service is not there");
    assert_eq!(plain["refusal"]["trxId"], "");
    assert_eq!(plain["step"], Value::Null);
    // The node's cause with no words of its own: the sentence of its code.
    let node =
        json!({ "cause": "node", "error": { "trxId": TRX, "bytes": "01000000" }, "text": "" });
    let said = answered(500, &node.to_string());
    assert_eq!(said["refusal"]["cause"], "node");
    assert_eq!(
        said["words"],
        json!(psibase::refusal::Refusal::read(&node.to_string())
            .unwrap()
            .words())
    );
}

#[test]
fn a_refusal_of_the_sequence_names_the_accounts_last() {
    let used =
        "transaction sequence 1800000000 is not above the last of alice, 1800000007: it was used";
    assert_eq!(
        answered(500, &refusal(used).to_string())["sequenceLast"],
        1_800_000_007u32
    );
    let waited = json!({ "level": "none", "outcome": "failed", "id": TRX, "error": "A later transaction of this account was applied" });
    let said = answered(200, &waited.to_string());
    assert_eq!(said["sequenceLast"], 0);
    assert_eq!(said["applied"], false);
    assert_eq!(
        answered(500, &refusal("insufficient balance").to_string())["sequenceLast"],
        Value::Null
    );
}

#[test]
fn an_answer_that_cannot_be_read_says_so() {
    let answered =
        |status: u16, body: &str| error("answered", json!({ "status": status, "body": body }));
    assert_eq!(
        answered(500, ""),
        "The node refused the transaction, and its answer could not be read: the answer is empty"
    );
    assert!(answered(
        500,
        "{\"cause\":\"other\",\"error\":{\"trxId\":\"\",\"bytes\":\"\"},\"text\":\"\"}"
    )
    .starts_with("The node refused the transaction, and its answer could not be read: "));
    assert!(answered(200, "not a reply")
        .starts_with("The reply to the transaction could not be read: "));
    assert!(answered(200, "{\"level\":\"none\",\"outcome\":\"trial_failed\",\"id\":\"\",\"refusal\":{\"cause\":\"x\"}}")
        .starts_with("The node refused the transaction, and its answer could not be read: "));
    assert_eq!(
        answered(404, "no such path"),
        "The node answered the transaction with status 404: no such path"
    );
}

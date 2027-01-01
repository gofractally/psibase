//! The maker against the library's own vectors
//! (doc/consensus/vectors/signed-transaction.json; read, not copied) and
//! against the library called directly.

use psibase::{SignFor, SigningHead, Tapos, Transaction};
use serde_json::{json, Value};
use transaction_maker::{
    call, signed_packed, to_sign_packed, Made, MadeOrNot, Sequenced, SignedOrNot, ToPush, ToSign,
};

fn vectors() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../../doc/consensus/vectors/signed-transaction.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The bytes of a vector file's member, which writes bytes as hex.
fn unhex(digits: &Value) -> Vec<u8> {
    let digits = digits.as_str().unwrap();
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

/// What the maker answers to these packed bytes.
fn answer_to(asked: &[u8]) -> MadeOrNot {
    psio::from_pssz(&to_sign_packed(asked)).unwrap()
}

/// The transaction the maker makes for `asked`, as it crosses.
fn made(asked: &ToSign) -> Made {
    match answer_to(&psio::to_pssz(asked)) {
        MadeOrNot::Made(made) => made,
        MadeOrNot::Refused(words) => panic!("nothing was made: {words}"),
    }
}

/// Why the maker makes nothing for these packed bytes.
fn refused(asked: &[u8]) -> String {
    match answer_to(asked) {
        MadeOrNot::Made(made) => panic!("made: {made:?}"),
        MadeOrNot::Refused(words) => words,
    }
}

/// The vector file's first head, and a transaction with two actions and one claim.
fn sample() -> (Vec<u8>, SigningHead, Transaction) {
    let all = vectors();
    let packed = unhex(&all["signingHead"][0]["packed"]);
    let head = SigningHead::of_packed(&packed).unwrap();
    let transaction = all["transactions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| psio::from_pssz::<Transaction>(&unhex(&v["transaction"])).unwrap())
        .find(|t| !t.actions.is_empty() && !t.claims.is_empty())
        .unwrap();
    (packed, head, transaction)
}

/// What the host asks for `transaction`'s actions and claims at `head`.
fn asked_for(head: &[u8], transaction: &Transaction, sequenced: Option<Sequenced>) -> ToSign {
    ToSign {
        head: head.to_vec(),
        actions: transaction.actions.clone(),
        claims: transaction.claims.clone(),
        sequenced,
    }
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
    let mut names = vec![];
    for vector in all["transactions"].as_array().unwrap() {
        let flags = int(&vector["tapos"]["flags"]);
        if flags & 1 != 0 {
            continue;
        }
        let transaction: Transaction = psio::from_pssz(&unhex(&vector["transaction"])).unwrap();
        let named = int(&vector["namedBlock"]) as u32;
        let head = SigningHead {
            headNum: named + 3,
            headTime: psibase::TimePointSec::from_ticks(1_800_000_000),
            refBlockIndex: int(&vector["tapos"]["refBlockIndex"]) as u8,
            refBlockNum: named,
            refBlockId: unhex(&vector["blockId"]).try_into().unwrap(),
            isFinal: true,
            claimGasLimit: psibase::claim_gas::TOP * k,
            claimGasSetup: 8192 * k - check,
        };
        // A sequenced one: the vector's sequence is the one after what this host kept.
        let sequence = int(&vector["tapos"]["expiration"]) as u32;
        let sequenced = (flags == 2).then(|| Sequenced {
            kept: Some(sequence - 1),
        });
        let said = made(&asked_for(&psio::to_pssz(&head), &transaction, sequenced));
        let name = vector["name"].as_str().unwrap();
        assert_eq!(said.packed, unhex(&vector["transaction"]), "{name}");
        assert_eq!(said.id.to_vec(), unhex(&vector["id"]), "{name}");
        assert_eq!(
            said.signed_hash.to_vec(),
            unhex(&vector["signedHash"]),
            "{name}"
        );
        assert_eq!(said.sequence, (flags == 2).then_some(sequence), "{name}");
        names.push(name);
    }
    assert_eq!(
        names,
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
        let asked = ToPush {
            packed: unhex(&vector["transaction"]),
            proofs: vector["proofs"]
                .as_array()
                .unwrap()
                .iter()
                .map(unhex)
                .collect(),
        };
        let said: SignedOrNot = psio::from_pssz(&signed_packed(&psio::to_pssz(&asked))).unwrap();
        assert_eq!(
            said,
            SignedOrNot::Signed(unhex(&vector["packed"])),
            "{}",
            vector["name"]
        );
    }
}

#[test]
fn sequenced_is_the_librarys_header_and_sequence() {
    let (packed, head, transaction) = sample();
    let seconds = head.headTime.ticks() as u32;
    // Nothing kept: the head's time. Kept at or above it: one more. Kept further ahead than a chain holds: dropped.
    let cases = [
        (None, seconds),
        (Some(seconds - 5), seconds),
        (Some(seconds), seconds + 1),
        (Some(seconds + 40), seconds + 41),
        (Some(seconds + 3601), seconds),
    ];
    for (kept, sequence) in cases {
        let said = made(&asked_for(&packed, &transaction, Some(Sequenced { kept })));
        assert_eq!(said.sequence, Some(sequence), "kept {kept:?}");
        let direct = psibase::to_sign(
            Transaction {
                tapos: Tapos::sequenced(sequence, head.refBlockIndex),
                ..transaction.clone()
            },
            &SignFor::block(&head),
        )
        .unwrap();
        assert_eq!(said.packed, direct.packed);
        assert_eq!(said.id, direct.id);
        assert_eq!(said.signed_hash, direct.signed_hash);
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
    let asked = asked_for(&packed, &transaction, Some(Sequenced { kept: None }));
    let hash = |asked: &ToSign| made(asked).signed_hash;
    let first = hash(&asked);
    let mut hashes = vec![first];
    let mut changed = |what: &str, change: &dyn Fn(&mut ToSign)| {
        let mut other = asked.clone();
        change(&mut other);
        let other = hash(&other);
        assert!(!hashes.contains(&other), "{what}");
        hashes.push(other);
    };
    changed("an action's data", &|a| {
        a.actions[0].rawData = vec![0].into()
    });
    changed("an action's sender", &|a| a.actions[0].sender = 1.into());
    changed("an action's service", &|a| a.actions[0].service = 2.into());
    changed("an action's method", &|a| a.actions[0].method = 3.into());
    changed("a claim's data", &|a| a.claims[0].rawData = vec![0]);
    changed("a claim's verifier", &|a| {
        a.claims[0].verifier = [0x11; 32].into()
    });
    changed("no claim", &|a| a.claims.clear());
    changed("a sequence kept", &|a| {
        a.sequenced = Some(Sequenced {
            kept: Some(1_800_000_050),
        })
    });
    changed("hash mode", &|a| a.sequenced = None);
    // Another block of the same number: the last byte of its id.
    let id = unhex(&all["signingHead"][0]["refBlockId"]);
    let at = (0..=packed.len() - 32)
        .filter(|&at| packed[at..at + 32] == id[..])
        .collect::<Vec<_>>();
    assert_eq!(at.len(), 1);
    changed("another block of that number", &|a| a.head[at[0] + 31] ^= 1);
    changed("an action added", &|a| a.actions.push(a.actions[0].clone()));
    assert_eq!(hash(&asked), first);
}

#[test]
fn nothing_is_made_for_what_is_not_a_head_or_not_the_lists() {
    let (packed, _, transaction) = sample();
    let asked = asked_for(&packed, &transaction, None);
    let words = |change: &dyn Fn(&mut ToSign)| {
        let mut asked = asked.clone();
        change(&mut asked);
        refused(&psio::to_pssz(&asked))
    };
    assert!(words(&|a| a.head = vec![0]).starts_with("the node's answer is no head to sign for: "));
    assert!(words(&|a| a.head.push(0)).starts_with("the node's answer is no head to sign for: "));
    // What is asked is exactly one packed record in its one form. A record that says more than the maker reads (a
    // member after the last one it knows) is not read as if it said less; nor is a record of another type.
    let unread = "the transaction maker cannot read what it was asked: ";
    #[derive(psio::PsszPack, psio::PsszUnpack)]
    struct More {
        head: Vec<u8>,
        actions: Vec<psibase::Action>,
        claims: Vec<psibase::Claim>,
        sequenced: Option<Sequenced>,
        more: Option<u32>,
    }
    let with = |more| {
        psio::to_pssz(&More {
            head: asked.head.clone(),
            actions: asked.actions.clone(),
            claims: asked.claims.clone(),
            sequenced: None,
            more,
        })
    };
    assert_eq!(with(None), psio::to_pssz(&asked));
    assert!(matches!(answer_to(&with(None)), MadeOrNot::Made(_)));
    assert_eq!(
        refused(&with(Some(7))),
        format!("{unread}it is not in the one packed form")
    );
    assert!(refused(&[]).starts_with(unread));
    let to_push = psio::to_pssz(&ToPush {
        packed: vec![1, 2, 3],
        proofs: vec![vec![4]],
    });
    assert!(refused(&to_push).starts_with(unread));
    let pushed = |asked: &[u8]| psio::from_pssz::<SignedOrNot>(&signed_packed(asked)).unwrap();
    assert_eq!(
        pushed(&to_push),
        SignedOrNot::Signed(psibase::signed_transaction(vec![1, 2, 3], vec![vec![4]]))
    );
    for other in [&[][..], &psio::to_pssz(&asked)[..]] {
        match pushed(other) {
            SignedOrNot::Refused(words) => assert!(words.starts_with(unread), "{words}"),
            SignedOrNot::Signed(signed) => panic!("signed: {signed:?}"),
        }
    }
    // A member the reader of the node's answer does not know is not passed over.
    assert!(
        error("answered", json!({ "status": 200, "body": "", "text": "" })).starts_with(unread)
    );
    // The chain's limit does not cover the claims: the library's words, and nothing to sign.
    assert_eq!(
        words(&|a| a.claims = vec![a.claims[0].clone(); 2000]),
        psibase::limit_does_not_cover(2000)
    );
    // What makes a transaction is not asked by name with JSON: there is one form.
    for name in ["toSign", "signed", "nothing"] {
        assert_eq!(
            error(name, json!({})),
            format!("the transaction maker has no function `{name}`")
        );
    }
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

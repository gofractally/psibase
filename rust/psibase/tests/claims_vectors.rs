//! The rules of `doc/consensus/claims.md` (gofractally/psibase#3275), held
//! to the four vector files a generator wrote that imports neither node's
//! code: `signed-transaction.json`, `claim-gas.json`, `code-id.json`,
//! `code-size.json`.

use psibase::claim_gas::{self, Pair, Record};
use psibase::{
    account, bind_code_id, code_id, inflate_code, inflated_size, method, named_block,
    recent_block_slots, sha256, signed_hash, signed_hash_preimage, AccountNumber, Checksum256,
    CodeSize, CodeSizeRefusal, NoSigningHead, NotCode, SigningHead, Tapos, TimePointSec,
    Transaction, FIRST_BLOCK, MAX_INFLATED_CODE, NO_BLOCK_ID, TRANSACTION_TAG,
};
use serde_json::Value;

fn vectors(name: &str) -> Value {
    let path = format!("{}/../../doc/consensus/vectors/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn hex(v: &Value) -> Vec<u8> {
    let s = v.as_str().unwrap_or_else(|| panic!("not text: {v}"));
    assert!(s.len() % 2 == 0 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')), "{s}");
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn hash(v: &Value) -> Checksum256 {
    hex(v).try_into().unwrap_or_else(|b: Vec<u8>| panic!("{} bytes, not 32", b.len()))
}

/// A 64-bit integer, which the files write as decimal text.
fn n64(v: &Value) -> u64 {
    v.as_str().unwrap_or_else(|| panic!("not text: {v}")).parse().unwrap()
}

fn n32(v: &Value) -> u32 {
    u32::try_from(v.as_u64().unwrap_or_else(|| panic!("not a number: {v}"))).unwrap()
}

fn cases<'a>(file: &'a Value, member: &str) -> &'a Vec<Value> {
    let list = file[member].as_array().unwrap_or_else(|| panic!("no list `{member}`"));
    assert!(!list.is_empty(), "`{member}` is empty");
    list
}

fn n16(v: &Value) -> u16 {
    u16::try_from(n32(v)).unwrap()
}

fn n8(v: &Value) -> u8 {
    u8::try_from(n32(v)).unwrap()
}

/// The header a case describes member by member.
fn tapos_of(case: &Value) -> Tapos {
    Tapos {
        expiration: TimePointSec::from_ticks(case["expiration"].as_str().unwrap().parse().unwrap()),
        flags: n16(&case["flags"]),
        refBlockIndex: n8(&case["refBlockIndex"]),
        claimBudget: n16(&case["claimBudget"]),
    }
}

#[test]
fn the_header_is_the_13_bytes_the_vectors_say() {
    let file = vectors("signed-transaction.json");
    let mut budgets = std::collections::BTreeSet::new();
    for case in cases(&file, "header") {
        let packed = hex(&case["packed"]);
        assert_eq!(packed.len(), 13, "{case}");
        let tapos = tapos_of(case);
        assert_eq!(psio::to_pssz(&tapos), packed, "{case}: packed");
        assert_eq!(psio::from_pssz::<Tapos>(&packed).unwrap(), tapos, "{case}: unpacked");
        budgets.insert(tapos.claimBudget);
    }
    assert!(budgets.len() > 3, "the cases do not vary the budget");
    // No 14th byte, and none missing
    let packed = hex(&cases(&file, "header")[0]["packed"]);
    assert!(psio::from_pssz::<Tapos>(&packed[..12]).is_err());
    assert!(psio::validate_pssz::<Tapos>(&[&packed[..], &[0]].concat()).is_err());
}

#[test]
fn every_transaction_of_the_vectors_unpacks_and_packs_back() {
    let file = vectors("signed-transaction.json");
    let mut claims = 0;
    for case in cases(&file, "transactions") {
        let name = case["name"].as_str().unwrap();
        let packed = hex(&case["transaction"]);
        psio::validate_pssz::<Transaction>(&packed)
            .unwrap_or_else(|e| panic!("{name}: refused: {e:?}"));
        let transaction = psio::from_pssz::<Transaction>(&packed).unwrap();
        assert_eq!(transaction.tapos, tapos_of(&case["tapos"]), "{name}: the header");
        assert_eq!(packed[4..17], psio::to_pssz(&transaction.tapos)[..], "{name}: bytes 4 to 16");
        assert!(!transaction.actions.is_empty(), "{name}");
        claims += transaction.claims.len();
        assert_eq!(psio::to_pssz(&transaction), packed, "{name}: packed back");
        assert_eq!(sha256(&psio::to_pssz(&transaction)), hash(&case["id"]), "{name}: the id");
        // A sign-in (it names no block) carries "do not broadcast"
        let sign_in = case["namedBlock"].is_null();
        assert_eq!(
            transaction.tapos.flags & Tapos::DO_NOT_BROADCAST_FLAG != 0,
            sign_in,
            "{name}: flag 1"
        );
        if sign_in {
            assert_eq!(transaction.tapos.refBlockIndex, 0, "{name}");
        }
        // A transaction with no claim states the budget 0
        if transaction.claims.is_empty() {
            assert_eq!(transaction.tapos.claimBudget, 0, "{name}");
        }
    }
    assert!(claims >= 5, "the cases hold {claims} claims");
}

#[test]
fn the_head_a_signer_reads_is_the_67_bytes_the_vectors_say() {
    let file = vectors("signed-transaction.json");
    let mut finals = std::collections::BTreeSet::new();
    for case in cases(&file, "signingHead") {
        let name = case["name"].as_str().unwrap();
        let head = SigningHead {
            headNum: n32(&case["headNum"]),
            headTime: TimePointSec::from_ticks(case["headTime"].as_str().unwrap().parse().unwrap()),
            refBlockIndex: n8(&case["refBlockIndex"]),
            refBlockNum: n32(&case["refBlockNum"]),
            refBlockId: hash(&case["refBlockId"]),
            isFinal: case["isFinal"].as_bool().unwrap(),
            claimGasLimit: n64(&case["claimGasLimit"]),
            claimGasSetup: n64(&case["claimGasSetup"]),
        };
        let packed = hex(&case["packed"]);
        assert_eq!(packed.len(), 67, "{name}");
        assert_eq!(psio::to_pssz(&head), packed, "{name}: packed");
        assert_eq!(SigningHead::of_packed(&packed), Ok(head), "{name}: unpacked");
        // The index it gives names the block it gives
        assert_eq!(named_block(head.headNum, head.refBlockIndex), Some(head.refBlockNum), "{name}");
        assert_eq!(head.refBlockId[..4], head.refBlockNum.to_be_bytes(), "{name}");
        finals.insert(head.isFinal);
    }
    assert_eq!(finals.len(), 2, "one head names a final block, one does not");
}

/// What a signer reads a head from is the whole record and nothing else,
/// and the record names the block it says it names: the reader refuses
/// every other body, and says which of the two it was.
#[test]
fn bytes_that_are_not_a_head_to_sign_for_are_refused() {
    let file = vectors("signed-transaction.json");
    let packed = hex(&cases(&file, "signingHead")[0]["packed"]);
    let good = SigningHead::of_packed(&packed).unwrap();

    // Not the record: nothing, one byte short, one byte more, other bytes
    let mut longer = packed.clone();
    longer.push(0);
    for body in [&b""[..], &packed[..66], &longer[..], &b"<html>502</html>"[..]] {
        assert_eq!(
            SigningHead::of_packed(body),
            Err(NoSigningHead::NotTheRecord { len: body.len() }),
            "{} bytes",
            body.len()
        );
    }
    assert_eq!(
        SigningHead::of_packed(&longer).unwrap_err().to_string(),
        "its 68 bytes are not the record"
    );

    // The record, naming something else: the index of another block, a
    // block of another number, a head below the block, another block's id
    let mut other_id = good.refBlockId;
    other_id[3] ^= 1;
    for bad in [
        SigningHead { refBlockIndex: good.refBlockIndex ^ 1, ..good },
        SigningHead { refBlockNum: good.refBlockNum ^ 256, ..good },
        SigningHead { headNum: good.refBlockNum - 1, ..good },
        SigningHead { refBlockId: other_id, ..good },
    ] {
        assert_eq!(
            SigningHead::of_packed(&psio::to_pssz(&bad)),
            Err(NoSigningHead::NamesAnotherBlock {
                headNum: bad.headNum,
                refBlockIndex: bad.refBlockIndex,
                refBlockNum: bad.refBlockNum,
            }),
            "{bad:?}"
        );
    }
    let said = SigningHead::of_packed(&psio::to_pssz(&SigningHead { refBlockId: other_id, ..good }))
        .unwrap_err()
        .to_string();
    assert_eq!(
        said,
        format!(
            "with head {} its index {} does not name block {}, or the id is not that block's",
            good.headNum, good.refBlockIndex, good.refBlockNum
        )
    );
}

/// The block a node names for a signer (doc/consensus/claims.md, section
/// 8): the newest final block while the record still holds it, otherwise
/// the head.
#[test]
fn a_node_names_the_newest_final_block_while_its_record_holds_it() {
    let file = vectors("signed-transaction.json");
    // (an id begins with its block's number; the rest is any bytes)
    let id_of = |num: u32| -> Checksum256 {
        let mut id = [0x5a_u8; 32];
        id[..4].copy_from_slice(&num.to_be_bytes());
        id[31] = num as u8;
        id.into()
    };
    let pair = claim_gas::Pair { limit: 1_000_000_000, setup: 50_000 };
    let time = TimePointSec::from_ticks(1_800_000_000);
    let (mut named_final, mut named_head, mut head_final) = (0, 0, 0);
    for case in cases(&file, "headNamed") {
        let name = case["name"].as_str().unwrap();
        let (head, final_num, from) =
            (n32(&case["headNum"]), n32(&case["finalNum"]), n32(&case["heldFrom"]));
        let mut asked = None;
        let got = SigningHead::of_chain(head, &id_of(head), time, final_num, pair, |slot| {
            asked = Some(slot);
            named_block(head, slot).filter(|named| *named >= from).map(id_of)
        });
        let expected_num = n32(&case["refBlockNum"]);
        let expected = SigningHead {
            headNum: head,
            headTime: time,
            refBlockIndex: n8(&case["refBlockIndex"]),
            refBlockNum: expected_num,
            refBlockId: id_of(expected_num),
            isFinal: case["isFinal"].as_bool().unwrap(),
            claimGasLimit: pair.limit,
            claimGasSetup: pair.setup,
        };
        assert_eq!(got, expected, "{name}");
        // The one slot it reads, if any, is the final block's short slot
        if let Some(slot) = asked {
            assert_eq!(slot, (final_num & 0x7f) as u8, "{name}: the slot read");
        }
        assert_eq!(named_block(head, got.refBlockIndex), Some(got.refBlockNum), "{name}");
        match (got.refBlockNum == head, got.isFinal) {
            (false, true) => named_final += 1,
            (true, false) => named_head += 1,
            (true, true) => head_final += 1,
            (false, false) => panic!("{name}: a block behind the head is named only if final"),
        }
    }
    assert!(named_final >= 3 && named_head >= 3 && head_final >= 1);
}

#[test]
fn a_sign_ins_own_data_is_the_bytes_the_vectors_say() {
    use psibase::{login_action, AccountNumber};
    use std::str::FromStr;
    let file = vectors("signed-transaction.json");
    let (alice, transact) = (
        AccountNumber::from_str("alice").unwrap(),
        AccountNumber::from_str("transact").unwrap(),
    );
    let mut nonces = std::collections::BTreeSet::new();
    for case in cases(&file, "loginData") {
        let host = case["rootHost"].as_str().unwrap();
        let nonce = n32(&case["nonce"]);
        let action = login_action(alice, transact, host, nonce);
        assert_eq!(
            psio::to_pssz(&action.method),
            hex(&case["method"]),
            "the number of the method loginSys"
        );
        assert_eq!(Vec::<u8>::from(action.rawData.clone()), hex(&case["packed"]), "{case}");
        let (read_host, read_nonce): (String, u32) = psio::from_pssz(&action.rawData).unwrap();
        assert_eq!((read_host.as_str(), read_nonce), (host, nonce), "{case}");
        nonces.insert(nonce);
    }
    assert!(nonces.len() >= 3);
    // The sign-in among the transactions is one of these, whole.
    let sign_in = cases(&file, "transactions")
        .iter()
        .find(|case| case["namedBlock"].is_null())
        .expect("a sign-in case");
    let transaction: Transaction = psio::from_pssz(&hex(&sign_in["transaction"])).unwrap();
    assert_eq!(transaction.actions.len(), 1);
    let expected = login_action(alice, transact, "psibase.io", 0x0102_0304);
    assert_eq!(transaction.actions[0], expected);
}

/// The record as it is pushed: the packed transaction and its proofs, no
/// subjectiveData.
#[test]
fn a_pushed_transaction_packs_to_the_bytes_the_vectors_say() {
    use psibase::SignedTransaction;
    let file = vectors("signed-transaction.json");
    let mut counts = std::collections::BTreeSet::new();
    let mut empty_proofs = 0;
    for case in cases(&file, "signedTransaction") {
        let name = case["name"].as_str().unwrap();
        let transaction = hex(&case["transaction"]);
        let proofs: Vec<Vec<u8>> = case["proofs"].as_array().unwrap().iter().map(hex).collect();
        let signed = SignedTransaction {
            transaction: psio::pssz::Nested::unchecked(transaction.clone()),
            proofs: proofs.clone(),
            subjectiveData: None,
        };
        let packed = hex(&case["packed"]);
        assert_eq!(psio::to_pssz(&signed), packed, "{name}: packed");
        let read: SignedTransaction = psio::from_pssz(&packed).unwrap();
        assert_eq!(read, signed, "{name}: unpacked");
        assert_eq!(read.transaction.bytes(), &transaction[..], "{name}");
        // What is inside is a transaction with as many claims as proofs
        let inner: Transaction = psio::from_pssz(read.transaction.bytes()).unwrap();
        assert_eq!(inner.claims.len(), proofs.len(), "{name}");
        counts.insert(proofs.len());
        empty_proofs += proofs.iter().filter(|proof| proof.is_empty()).count();
    }
    assert!(counts.contains(&0) && counts.contains(&1) && counts.contains(&2));
    assert!(empty_proofs >= 2);
}

#[test]
fn what_a_key_signs_is_as_the_vectors_say() {
    let file = vectors("signed-transaction.json");
    assert_eq!(file["tag"], TRANSACTION_TAG);
    assert_eq!(TRANSACTION_TAG.len(), 22);
    let mut sign_ins = 0;
    let mut ids = std::collections::BTreeMap::new();
    for case in cases(&file, "transactions") {
        let name = case["name"].as_str().unwrap();
        let id = sha256(&hex(&case["transaction"]));
        assert_eq!(id, hash(&case["id"]), "{name}: the id");
        let block_id = hash(&case["blockId"]);
        if case["namedBlock"].is_null() {
            assert_eq!(block_id, NO_BLOCK_ID, "{name}: no block is 32 zero bytes");
            sign_ins += 1;
        } else {
            // An id begins with its block's number, most significant
            // byte first.
            assert_eq!(block_id[..4], n32(&case["namedBlock"]).to_be_bytes(), "{name}");
        }
        assert_eq!(
            signed_hash_preimage(&block_id, &id).to_vec(),
            hex(&case["preimage"]),
            "{name}: the 86 bytes"
        );
        assert_eq!(signed_hash(&block_id, &id), hash(&case["signedHash"]), "{name}");
        ids.entry(id).or_insert_with(Vec::new).push(signed_hash(&block_id, &id));
    }
    assert_eq!(sign_ins, 1, "one case names no block");
    // The file holds one transaction on two forks: one id, two things to sign.
    assert!(
        ids.values().any(|signed| signed.len() == 2 && signed[0] != signed[1]),
        "no transaction is in the file under two block ids"
    );
}

#[test]
fn the_block_an_index_names_is_as_the_vectors_say() {
    let file = vectors("signed-transaction.json");
    let (mut named, mut nothing) = (0, 0);
    for case in cases(&file, "namedBlock") {
        let head = n32(&case["head"]);
        let index = u8::try_from(n32(&case["refBlockIndex"])).unwrap();
        let expected = (!case["names"].is_null()).then(|| n32(&case["names"]));
        assert_eq!(named_block(head, index), expected, "head {head}, index {index}");
        if expected.is_some() {
            named += 1
        } else {
            nothing += 1
        }
    }
    assert!(named > 0 && nothing > 0, "{named} named, {nothing} not");
}

/// The rule against a record kept slot by slot, as a node keeps it: after
/// each block becomes the head, every index names what its slot holds.
#[test]
fn the_block_an_index_names_is_what_the_record_holds() {
    let mut record = [None::<u32>; 256];
    let last = 3 * 8192 + 300;
    for head in FIRST_BLOCK..=last {
        let (recent, old) = recent_block_slots(head);
        record[recent as usize] = Some(head);
        if let Some(old) = old {
            record[old as usize] = Some(head);
        }
        if head < 400 || head % 8192 < 3 || head % 8192 > 8189 || head == last {
            for index in 0..=255u8 {
                assert_eq!(named_block(head, index), record[index as usize], "{head} {index}");
            }
        }
    }
    // A young chain has an old block to name: its first.
    assert_eq!(named_block(FIRST_BLOCK, 0x80), Some(FIRST_BLOCK));
    assert_eq!(named_block(8191, 0x80), Some(FIRST_BLOCK));
    assert_eq!(named_block((1 << 20) - 1, 0x80), Some(FIRST_BLOCK));
    assert_eq!(named_block(8191, 0x81), None);
    // And far along, where the slots of old blocks have come round: the
    // newest multiple of 8,192 whose quotient has the index's low 7 bits.
    let head = (1 << 20) + 5 * 8192 + 17;
    assert_eq!(named_block(head, 0x80), Some(1 << 20));
    assert_eq!(named_block(head, 0x85), Some((1 << 20) + 5 * 8192));
    assert_eq!(named_block(head, 0x86), Some(6 * 8192));
    assert_eq!(named_block(head, 17), Some(head));
    assert_eq!(named_block(head, 18), Some(head - 127));
}

#[test]
fn the_budget_pattern_is_as_the_vectors_say() {
    let file = vectors("claim-gas.json");
    assert_eq!(file["top"].as_u64().unwrap(), claim_gas::TOP);
    assert_eq!(n32(&file["reach"]), claim_gas::REACH);
    assert_eq!(claim_gas::value(0xffff), claim_gas::TOP);
    for case in cases(&file, "value") {
        let pattern = u16::try_from(n32(&case["pattern"])).unwrap();
        assert_eq!(claim_gas::value(pattern), case["value"].as_u64().unwrap(), "{pattern:#x}");
    }
    for case in cases(&file, "gas") {
        let pattern = u16::try_from(n32(&case["pattern"])).unwrap();
        let limit = n64(&case["limit"]);
        assert_eq!(claim_gas::gas(limit, pattern), n64(&case["gas"]), "{limit} {pattern:#x}");
    }
    for case in cases(&file, "smallest") {
        let (limit, needed) = (n64(&case["limit"]), n64(&case["needed"]));
        let expected = (!case["pattern"].is_null()).then(|| n32(&case["pattern"]) as u16);
        assert_eq!(claim_gas::smallest(limit, needed), expected, "{limit} {needed}");
    }
}

/// Every pattern is a larger value than the one before it, and `smallest`
/// gives the one pattern that is enough while the one before it is not.
#[test]
fn a_larger_pattern_is_never_less_gas_and_the_smallest_is_the_smallest() {
    for pattern in 0..0xffffu16 {
        assert!(claim_gas::value(pattern) < claim_gas::value(pattern + 1), "{pattern:#x}");
    }
    for limit in [1, 953, claim_gas::TOP, 1_000_000_000, u64::MAX] {
        assert_eq!(claim_gas::gas(limit, 0xffff), limit);
        assert_eq!(claim_gas::gas(limit, 0), 0);
        for needed in [0, 1, limit / 3, limit - 1, limit] {
            let pattern = claim_gas::smallest(limit, needed).unwrap();
            assert!(claim_gas::gas(limit, pattern) >= needed, "{limit} {needed}");
            if pattern > 0 {
                assert!(claim_gas::gas(limit, pattern - 1) < needed, "{limit} {needed}");
            }
        }
        if limit < u64::MAX {
            assert_eq!(claim_gas::smallest(limit, limit + 1), None);
        }
    }
}

fn record(case: &Value) -> Record {
    Record {
        current: Pair { limit: n64(&case["limit"]), setup: n64(&case["setup"]) },
        previous: Pair { limit: n64(&case["previousLimit"]), setup: n64(&case["previousSetup"]) },
        change_block: n32(&case["changeBlock"]),
    }
}

#[test]
fn the_limit_in_force_and_when_it_may_change_are_as_the_vectors_say() {
    let file = vectors("claim-gas.json");
    let (mut current, mut previous) = (0, 0);
    for case in cases(&file, "inForce") {
        let record = record(case);
        let named = (!case["namedBlock"].is_null()).then(|| n32(&case["namedBlock"]));
        let pair = claim_gas::in_force(&record, named);
        let expected =
            Pair { limit: n64(&case["limitInForce"]), setup: n64(&case["setupInForce"]) };
        assert_eq!(pair, expected, "{} named {named:?}", case["record"]);
        if record.current != record.previous {
            if pair == record.current {
                current += 1
            } else {
                previous += 1
            }
        }
    }
    assert!(current > 0 && previous > 0, "both pairs are in force in some case");
    let (mut accepted, mut refused) = (0, 0);
    for case in cases(&file, "change") {
        let may = claim_gas::may_change(&record(case), n32(&case["block"]));
        match case["outcome"].as_str().unwrap() {
            "accepted" => {
                assert!(may, "{}", case["name"]);
                accepted += 1
            }
            "refused" => {
                assert!(!may, "{}", case["name"]);
                refused += 1
            }
            other => panic!("{other}"),
        }
    }
    assert!(accepted > 0 && refused > 0);
    // A change keeps what was in force as the previous pair.
    let first = Record {
        current: Pair { limit: 10, setup: 1 },
        previous: Pair { limit: 10, setup: 1 },
        change_block: 0,
    };
    let second = claim_gas::changed(&first, 700, Pair { limit: 20, setup: 2 });
    assert_eq!(claim_gas::in_force(&second, Some(699)), first.current);
    assert_eq!(claim_gas::in_force(&second, Some(700)), Pair { limit: 20, setup: 2 });
    assert_eq!(claim_gas::in_force(&second, None), Pair { limit: 20, setup: 2 });
}

#[test]
fn the_sum_over_a_transactions_claims_is_as_the_vectors_say() {
    let file = vectors("claim-gas.json");
    let mut outcomes = std::collections::BTreeSet::new();
    for case in cases(&file, "budget") {
        let name = case["name"].as_str().unwrap();
        let pair = Pair { limit: n64(&case["limit"]), setup: n64(&case["setup"]) };
        let pattern = u16::try_from(n32(&case["claimBudget"])).unwrap();
        let used: Vec<u64> = case["used"].as_array().unwrap().iter().map(n64).collect();
        assert_eq!(claim_gas::gas(pair.limit, pattern), n64(&case["gas"]), "{name}");
        let outcome = match claim_gas::settle(pair, pattern, &used) {
            Ok(billed) => {
                assert_eq!(billed, n64(&case["billed"]), "{name}: billed");
                "accepted".to_string()
            }
            Err(refusal) => {
                assert!(case["billed"].is_null(), "{name}");
                format!("refused: {refusal}")
            }
        };
        assert_eq!(outcome, case["outcome"].as_str().unwrap(), "{name}");
        outcomes.insert(outcome);
    }
    assert_eq!(outcomes.len(), 5, "accepted and each of the four refusals: {outcomes:?}");
}

#[test]
fn the_id_of_code_and_its_binding_are_as_the_vectors_say() {
    let file = vectors("code-id.json");
    for case in cases(&file, "ids") {
        let code_hash = sha256(&hex(&case["code"]));
        assert_eq!(code_hash, hash(&case["codeHash"]), "{}", case["name"]);
        assert_eq!(code_id(&code_hash).to_vec(), hex(&case["codeId"]), "{}", case["name"]);
    }
    let mut outcomes = std::collections::BTreeSet::new();
    for case in cases(&file, "binding") {
        let name = case["name"].as_str().unwrap();
        let put = hash(&case["put"]);
        let bound = (!case["bound"].is_null()).then(|| {
            // The case is about ONE id: what is bound has the id of what is put.
            assert_eq!(hex(&case["bound"]["codeId"]), code_id(&put).to_vec(), "{name}");
            hash(&case["bound"]["codeHash"])
        });
        let result = bind_code_id(bound.as_ref(), &put);
        let outcome = if result.is_ok() { "accepted" } else { "refused" };
        assert_eq!(outcome, case["outcome"].as_str().unwrap(), "{name}: {result:?}");
        // What the id is bound to afterwards: the code put where it was
        // accepted, what it was before where it was refused.
        let after = if result.is_ok() { Some(put) } else { bound };
        match after {
            Some(h) => assert_eq!(hash(&case["after"]["codeHash"]), h, "{name}: after"),
            None => assert!(case["after"].is_null(), "{name}: after"),
        }
        outcomes.insert(format!("{result:?}"));
    }
    assert_eq!(outcomes.len(), 3, "accepted, taken and zero: {outcomes:?}");
}

/// Code is one Brotli stream and nothing else (doc/consensus/claims.md,
/// section 5): the one inflater takes the streams the vectors accept, to
/// the bytes they say, and refuses the others.
#[test]
fn code_is_one_brotli_stream_as_the_vectors_say() {
    let file = vectors("code-size.json");
    let (mut taken, mut refused) = (0, 0);
    for case in cases(&file, "streams") {
        let name = case["name"].as_str().unwrap();
        let code = hex(&case["code"]);
        let limit = MAX_INFLATED_CODE as u64;
        match case["outcome"].as_str().unwrap() {
            "accepted" => {
                let size = case["inflatedSize"].as_u64().unwrap();
                let module = inflate_code(&code, limit).unwrap_or_else(|e| panic!("{name}: {e}"));
                assert_eq!(module.len() as u64, size, "{name}");
                assert_eq!(sha256(&module), hash(&case["inflatedHash"]), "{name}");
                // Counting without keeping gives the same, and the limit is
                // the size itself: one byte less refuses
                assert_eq!(inflated_size(&code, size), Ok(size), "{name}");
                if size > 0 {
                    assert_eq!(inflated_size(&code, size - 1), Err(NotCode::TooLarge), "{name}");
                    assert_eq!(inflate_code(&code, size - 1), Err(NotCode::TooLarge), "{name}");
                }
                taken += 1;
            }
            "refused" => {
                let why = inflate_code(&code, limit).expect_err(name);
                assert_ne!(why, NotCode::TooLarge, "{name}");
                assert_eq!(inflated_size(&code, limit), Err(why), "{name}");
                refused += 1;
            }
            other => panic!("{name}: outcome {other}"),
        }
    }
    assert!(taken >= 4 && refused >= 8, "{taken} accepted, {refused} refused");
    // Which of the two refusals: bytes after the end are told from damage
    let stored = hex(&cases(&file, "streams")[0]["code"]);
    let mut longer = stored.clone();
    longer.push(0);
    assert_eq!(inflated_size(&longer, 1 << 20), Err(NotCode::BytesAfterTheEnd));
    assert_eq!(inflated_size(&stored[..stored.len() - 1], 1 << 20), Err(NotCode::NotAStream));
}

/// The claim that states what code inflates to: its checker's whole rule
/// is one function of the claim, the proof and the transaction.
#[test]
fn a_claim_about_code_holds_as_the_vectors_say() {
    let file = vectors("code-size.json");
    let (mut holds, mut fails) = (0, 0);
    for case in cases(&file, "claims") {
        let name = case["name"].as_str().unwrap();
        let transaction = case["transaction"].as_str().map(|_| hex(&case["transaction"]));
        let (claim, proof) = (hex(&case["claim"]), hex(&case["proof"]));
        if let Some(packed) = &transaction {
            // The claim is the transaction's own one claim
            let unpacked: Transaction = psio::from_pssz(packed).unwrap();
            assert_eq!(unpacked.claims.len(), 1, "{name}");
            assert_eq!(unpacked.claims[0].rawData, claim, "{name}");
            assert_eq!(unpacked.claims[0].service.value.to_le_bytes()[..], hex(&file["checker"]));
        }
        let got = CodeSize::holds(&claim, &proof, transaction.as_deref());
        match case["outcome"].as_str().unwrap() {
            "accepted" => {
                assert_eq!(got, Ok(()), "{name}");
                holds += 1;
            }
            "refused" => {
                assert!(got.is_err(), "{name}");
                fails += 1;
            }
            other => panic!("{name}: outcome {other}"),
        }
    }
    assert!(holds >= 6 && fails >= 13, "{holds} hold, {fails} do not");

    // Each refusal is the one its case is of
    let why = |name: &str| {
        let case = cases(&file, "claims").iter().find(|c| c["name"] == name).expect(name);
        let transaction = case["transaction"].as_str().map(|_| hex(&case["transaction"]));
        CodeSize::holds(&hex(&case["claim"]), &hex(&case["proof"]), transaction.as_deref())
            .unwrap_err()
    };
    use CodeSizeRefusal::*;
    assert_eq!(why("the size stated is one too small"), OtherSize);
    assert_eq!(why("the size stated is one too large"), OtherSize);
    assert_eq!(why("the hash of other code"), NotInTheTransaction);
    assert_eq!(why("the place is past the end of every action's data"), NotInTheTransaction);
    assert_eq!(why("a proof that is not empty"), ProofNotEmpty);
    assert_eq!(why("the claim's data one byte short"), NotTheClaim);
    assert_eq!(why("the claim's data one byte long"), NotTheClaim);
    assert_eq!(
        why("the claim is of no transaction (a claim in a block's header)"),
        NoTransaction
    );
    assert_eq!(
        why("the bytes are there and are a module that was not compressed"),
        NotCode(psibase::NotCode::NotAStream)
    );
}

/// What a signer writes for a `setCode`: the action's data as the library
/// packs it is the vectors' bytes, the code begins at byte 18 of it, and
/// the claim found for it is the one the vectors accept.
#[test]
fn a_signer_finds_the_claim_for_the_code_it_sets() {
    let file = vectors("code-size.json");
    let set = &file["setCode"];
    let code = hex(&set["code"]);
    let args = psibase::services::setcode::action_structs::setCode {
        service: AccountNumber::from(u64::from_le_bytes(hex(&set["account"]).try_into().unwrap())),
        vmType: n8(&set["vmType"]),
        vmVersion: n8(&set["vmVersion"]),
        code: code.clone().into(),
    };
    let data = psio::to_pssz(&args);
    assert_eq!(data, hex(&set["data"]));
    assert_eq!(account!("setcode").value.to_le_bytes()[..], hex(&set["service"]));
    assert_eq!(method!("setCode").value.to_le_bytes()[..], hex(&set["method"]));
    assert_eq!(n32(&set["codeOffset"]), CodeSize::OFFSET_IN_SET_CODE);

    let module = inflate_code(&code, MAX_INFLATED_CODE as u64).unwrap();
    let claim = CodeSize::of(&data, &code, module.len() as u32).unwrap();
    assert_eq!(claim.offset, CodeSize::OFFSET_IN_SET_CODE);
    assert_eq!(claim.size as usize, code.len());
    assert_eq!(CodeSize::from_bytes(&claim.to_bytes()), Some(claim));
    let first = &cases(&file, "claims")[0];
    assert_eq!(claim.to_bytes()[..], hex(&first["claim"]));
    assert_eq!(CodeSize::holds(&claim.to_bytes(), &[], Some(&hex(&first["transaction"]))), Ok(()));
    // Data that does not hold the code gives no claim
    assert_eq!(CodeSize::of(&data[..data.len() - 1], &code, module.len() as u32), None);
}

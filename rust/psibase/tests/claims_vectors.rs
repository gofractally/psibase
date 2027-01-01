//! The rules of `doc/consensus/claims.md` (gofractally/psibase#3275), held
//! to the vector files a generator wrote that imports neither node's code:
//! `signed-transaction.json`, `claim-gas.json`, `code-hash.json`,
//! `stored-code.json`. And to one member of the cost file the engine
//! writes, `claim-gas-costs.json`: the divisor of a page.

use psibase::claim_gas::{self, Pair, Record};
use psibase::{
    account, compress_code, inflate_code, inflated_size, method, named_block, recent_block_slots,
    sha256, signed_hash, signed_hash_preimage, signed_transaction, stored_module, to_sign,
    Checksum256, NoSigningHead, NotCode, SignFor, SigningHead, Tapos, TimePointSec, Transaction,
    FIRST_BLOCK, MAX_INFLATED_CODE, NO_BLOCK_ID, TRANSACTION_TAG,
};
use serde_json::Value;

fn vectors(name: &str) -> Value {
    let path = format!(
        "{}/../../doc/consensus/vectors/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn hex(v: &Value) -> Vec<u8> {
    let s = v.as_str().unwrap_or_else(|| panic!("not text: {v}"));
    assert!(
        s.len() % 2 == 0 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
        "{s}"
    );
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn hash(v: &Value) -> Checksum256 {
    hex(v)
        .try_into()
        .unwrap_or_else(|b: Vec<u8>| panic!("{} bytes, not 32", b.len()))
}

/// A 64-bit integer, which the files write as decimal text.
fn n64(v: &Value) -> u64 {
    v.as_str()
        .unwrap_or_else(|| panic!("not text: {v}"))
        .parse()
        .unwrap()
}

fn n32(v: &Value) -> u32 {
    u32::try_from(v.as_u64().unwrap_or_else(|| panic!("not a number: {v}"))).unwrap()
}

fn cases<'a>(file: &'a Value, member: &str) -> &'a Vec<Value> {
    let list = file[member]
        .as_array()
        .unwrap_or_else(|| panic!("no list `{member}`"));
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
        assert_eq!(
            psio::from_pssz::<Tapos>(&packed).unwrap(),
            tapos,
            "{case}: unpacked"
        );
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
        assert_eq!(
            transaction.tapos,
            tapos_of(&case["tapos"]),
            "{name}: the header"
        );
        assert_eq!(
            packed[4..17],
            psio::to_pssz(&transaction.tapos)[..],
            "{name}: bytes 4 to 16"
        );
        assert!(!transaction.actions.is_empty(), "{name}");
        claims += transaction.claims.len();
        assert_eq!(psio::to_pssz(&transaction), packed, "{name}: packed back");
        assert_eq!(
            sha256(&psio::to_pssz(&transaction)),
            hash(&case["id"]),
            "{name}: the id"
        );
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
        assert_eq!(
            SigningHead::of_packed(&packed),
            Ok(head),
            "{name}: unpacked"
        );
        // The index it gives names the block it gives
        assert_eq!(
            named_block(head.headNum, head.refBlockIndex),
            Some(head.refBlockNum),
            "{name}"
        );
        assert_eq!(
            head.refBlockId[..4],
            head.refBlockNum.to_be_bytes(),
            "{name}"
        );
        finals.insert(head.isFinal);
    }
    assert_eq!(
        finals.len(),
        2,
        "one head names a final block, one does not"
    );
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
    for body in [
        &b""[..],
        &packed[..66],
        &longer[..],
        &b"<html>502</html>"[..],
    ] {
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
        SigningHead {
            refBlockIndex: good.refBlockIndex ^ 1,
            ..good
        },
        SigningHead {
            refBlockNum: good.refBlockNum ^ 256,
            ..good
        },
        SigningHead {
            headNum: good.refBlockNum - 1,
            ..good
        },
        SigningHead {
            refBlockId: other_id,
            ..good
        },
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
    let said = SigningHead::of_packed(&psio::to_pssz(&SigningHead {
        refBlockId: other_id,
        ..good
    }))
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
    let pair = claim_gas::Pair {
        limit: 1_000_000_000,
        setup: 50_000,
    };
    let time = TimePointSec::from_ticks(1_800_000_000);
    let (mut named_final, mut named_head, mut head_final) = (0, 0, 0);
    for case in cases(&file, "headNamed") {
        let name = case["name"].as_str().unwrap();
        let (head, final_num, from) = (
            n32(&case["headNum"]),
            n32(&case["finalNum"]),
            n32(&case["heldFrom"]),
        );
        let mut asked = None;
        let got = SigningHead::of_chain(head, &id_of(head), time, final_num, pair, |slot| {
            asked = Some(slot);
            named_block(head, slot)
                .filter(|named| *named >= from)
                .map(id_of)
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
        assert_eq!(
            named_block(head, got.refBlockIndex),
            Some(got.refBlockNum),
            "{name}"
        );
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
        assert_eq!(
            Vec::<u8>::from(action.rawData.clone()),
            hex(&case["packed"]),
            "{case}"
        );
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
        assert_eq!(
            signed_transaction(transaction.clone(), proofs.clone()),
            packed,
            "{name}: as it is pushed"
        );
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

/// A claim is 36 as a u32 (the size of its fixed part: the 32 bytes and
/// one offset), the 32 bytes of the hash of the code that checks it, 36
/// again (where rawData begins), then rawData
/// (doc/consensus/claims-build.md, H.2). The cases are the file's
/// (`claim`); the form is written out here from the rule, so that the
/// file is held to it as the library is.
#[test]
fn a_claim_packs_its_32_bytes() {
    use psibase::Claim;
    let file = vectors("signed-transaction.json");
    let (mut no_code, mut begins_with_zero, mut no_data) = (0, 0, 0);
    for case in cases(&file, "claim") {
        let name = case["name"].as_str().unwrap();
        let verifier = hash(&case["verifier"]);
        let raw = hex(&case["rawData"]);
        let packed = hex(&case["packed"]);
        let size = 36u32.to_le_bytes();
        assert_eq!(
            packed,
            [&size[..], &verifier[..], &size[..], &raw[..]].concat(),
            "{name}: the file's bytes are not the form of the rule"
        );
        let claim = psio::from_pssz::<Claim>(&packed)
            .unwrap_or_else(|e| panic!("{name}: the claim's bytes are refused: {e}"));
        assert_eq!(psio::to_pssz(&claim), packed, "{name}: packed back");
        // Member by member, under the names JSON has: the 32 bytes as 64
        // hex digits, rawData as hex. The file writes its digits in lower
        // case; the bytes are compared, whatever case the library writes.
        let members = serde_json::json!({
            "verifier": case["verifier"],
            "rawData": case["rawData"],
        });
        let written = serde_json::to_value(&claim).unwrap();
        let written = written
            .as_object()
            .unwrap_or_else(|| panic!("{name}: in JSON it is {written}"));
        assert_eq!(written.len(), 2, "{name}: in JSON it has {written:?}");
        for member in ["verifier", "rawData"] {
            let digits = written[member]
                .as_str()
                .unwrap_or_else(|| panic!("{name}: `{member}` is {}", written[member]));
            assert_eq!(
                digits.to_ascii_lowercase(),
                case[member].as_str().unwrap(),
                "{name}: `{member}` in JSON"
            );
        }
        let read: Claim =
            serde_json::from_value(members).unwrap_or_else(|e| panic!("{name}: from JSON: {e}"));
        assert_eq!(read, claim, "{name}: from JSON");
        assert_eq!(psio::to_pssz(&read), packed, "{name}: from JSON, packed");
        no_code += usize::from(verifier == [0u8; 32]);
        begins_with_zero += usize::from(verifier[..8] == [0u8; 8] && verifier != [0u8; 32]);
        no_data += usize::from(raw.is_empty());
    }
    assert!(
        no_code == 1 && begins_with_zero >= 1 && no_data >= 2,
        "the cases lack 32 zero bytes, a hash that begins with 8, or an empty rawData"
    );
}

/// BYTES THAT THE READER OF A RECORD DOES NOT TAKE ARE NO CLAIM
/// (doc/consensus/claims-build.md, H.2 and H.8, test 2). A claim is read by
/// the format's own reader of a record, the reader a node reads a
/// transaction with. A claim was 12 as a u32, 8 bytes, 12 again, rawData:
/// a transaction that holds one is refused at the size of the claim's fixed
/// part, which ends inside the 32 bytes, and it is never read as a shorter
/// claim. So is every other fixed part under 36, an offset that is not the
/// size of the fixed part, a fixed part that is longer by no whole place
/// of 4 bytes, and a longer one whose places are not offsets in order.
/// The cases are the file's (`refused`), each with the words the reader
/// refuses it with (`words`), which are compared.
#[test]
fn a_claim_the_reader_of_a_record_does_not_take_is_refused() {
    use psibase::SignedTransaction;
    let file = vectors("signed-transaction.json");
    let refused = cases(&file, "refused");
    let (mut old_form, mut words_seen) = (0, std::collections::BTreeSet::new());
    let mut by_name = std::collections::BTreeMap::new();
    for case in refused {
        let name = case["name"].as_str().unwrap();
        let words = case["words"]
            .as_str()
            .unwrap_or_else(|| panic!("{name}: no `words`"));
        let transaction = hex(&case["transaction"]);
        match psio::from_pssz::<Transaction>(&transaction) {
            Ok(read) => panic!(
                "{name}: read as a transaction of {} claim(s)",
                read.claims.len()
            ),
            Err(e) => assert_eq!(e.to_string(), words, "{name}"),
        }
        assert!(
            psio::validate_pssz::<Transaction>(&transaction).is_err(),
            "{name}: the transaction is held valid"
        );
        // The record that is pushed around it holds those bytes, and the
        // transaction in it is refused the same way wherever it is read
        let packed = hex(&case["packed"]);
        assert!(
            packed
                .windows(transaction.len())
                .any(|part| part == &transaction[..]),
            "{name}: `packed` does not hold `transaction`"
        );
        let inner = psio::from_pssz::<SignedTransaction>(&packed)
            .and_then(|pushed| psio::from_pssz::<Transaction>(pushed.transaction.bytes()));
        match inner {
            Ok(read) => panic!(
                "{name}: the pushed record's transaction is read, with {} claim(s)",
                read.claims.len()
            ),
            Err(e) => assert_eq!(e.to_string(), words, "{name}: the pushed record"),
        }
        old_form += usize::from(name.contains("the form before the whole hash"));
        words_seen.insert(words);
        by_name.insert(name, words);
    }
    // Over 36 a fixed part grows by whole places of 4 bytes: each of the
    // three sizes between 36 and 40 has its case, and is no such place.
    for size in [37, 38, 39] {
        assert_eq!(
            by_name.get(format!("a fixed part of {size}").as_str()),
            Some(&"pssz: partial unknown optional slot"),
            "a fixed part of {size}"
        );
    }
    // Three cases of the form before the whole hash, and each of the
    // reader's four refusals of a claim's frame at least once.
    assert!(old_form >= 3, "{old_form} cases of the old form");
    assert_eq!(
        words_seen.into_iter().collect::<Vec<_>>(),
        [
            "pssz: header cuts a known field",
            "pssz: invalid record payload offset",
            "pssz: partial unknown optional slot",
            "pssz: required record field missing",
        ]
    );
}

/// A CLAIM WITH A LONGER FIXED PART IS TAKEN, AND IS THE CLAIM ITS KNOWN
/// MEMBERS SAY (doc/consensus/claims-build.md, H.2). The format lets a
/// record gain members at its end, each one more place of 4 bytes in the
/// fixed part, and a reader that does not know them reads the record
/// without them. The cases are the file's (`takenLonger`): each is read
/// as the 32 bytes and rawData the file gives, alone and where a
/// transaction holds it; what is read packs to the plain form, which is
/// other bytes; and the bytes after rawData are in neither.
#[test]
fn a_claim_with_a_longer_fixed_part_is_taken_as_its_known_members() {
    use psibase::Claim;
    let file = vectors("signed-transaction.json");
    let first = hex(&file["transactions"][0]["transaction"]);
    let firsts_claim = hex(&file["claim"][0]["packed"]);
    assert!(first.ends_with(&firsts_claim));
    let (mut drops, mut keeps_all) = (0, 0);
    for case in cases(&file, "takenLonger") {
        let name = case["name"].as_str().unwrap();
        let packed = hex(&case["packed"]);
        let plain = hex(&case["plain"]);
        let raw = hex(&case["rawData"]);
        let dropped = hex(&case["dropped"]);
        assert_eq!(
            plain,
            [
                &36u32.to_le_bytes()[..],
                &hash(&case["verifier"])[..],
                &36u32.to_le_bytes()[..],
                &raw[..]
            ]
            .concat(),
            "{name}: `plain` is not the plain form of what the file says is read"
        );
        assert_ne!(packed, plain, "{name}: one byte string");
        assert!(
            packed.ends_with(&[&raw[..], &dropped[..]].concat()),
            "{name}: the bytes after the fixed part are not rawData and `dropped`"
        );
        let claim = psio::from_pssz::<Claim>(&packed)
            .unwrap_or_else(|e| panic!("{name}: the claim's bytes are refused: {e}"));
        assert_eq!(psio::to_pssz(&claim), plain, "{name}: what is read, packed");
        // In a transaction: the file's first, with this claim as its one
        // claim.
        let transaction = hex(&case["transaction"]);
        assert!(transaction.ends_with(&packed), "{name}: `transaction`");
        let read = psio::from_pssz::<Transaction>(&transaction)
            .unwrap_or_else(|e| panic!("{name}: the transaction is refused: {e}"));
        assert_eq!(read.claims.len(), 1, "{name}");
        assert_eq!(
            psio::to_pssz(&read.claims[0]),
            plain,
            "{name}: in a transaction"
        );
        // What is read is the first transaction but for the claim: packed
        // again it has the plain claim, and is other bytes with another
        // id.
        let again = psio::to_pssz(&read);
        assert!(again.ends_with(&plain), "{name}: packed again");
        assert_eq!(
            again.len(),
            first.len() - firsts_claim.len() + plain.len(),
            "{name}"
        );
        assert_ne!(sha256(&again), sha256(&transaction), "{name}: one id");
        drops += usize::from(!dropped.is_empty());
        keeps_all += usize::from(dropped.is_empty());
    }
    assert!(
        drops >= 3 && keeps_all >= 1,
        "the cases lack one that drops bytes or one that drops none"
    );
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
            assert_eq!(
                block_id[..4],
                n32(&case["namedBlock"]).to_be_bytes(),
                "{name}"
            );
        }
        assert_eq!(
            signed_hash_preimage(&block_id, &id).to_vec(),
            hex(&case["preimage"]),
            "{name}: the 86 bytes"
        );
        assert_eq!(
            signed_hash(&block_id, &id),
            hash(&case["signedHash"]),
            "{name}"
        );
        ids.entry(id)
            .or_insert_with(Vec::new)
            .push(signed_hash(&block_id, &id));
    }
    assert_eq!(sign_ins, 1, "one case names no block");
    // The file holds one transaction on two forks: one id, two things to sign.
    assert!(
        ids.values()
            .any(|signed| signed.len() == 2 && signed[0] != signed[1]),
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
        assert_eq!(
            named_block(head, index),
            expected,
            "head {head}, index {index}"
        );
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
                assert_eq!(
                    named_block(head, index),
                    record[index as usize],
                    "{head} {index}"
                );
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
        assert_eq!(
            claim_gas::value(pattern),
            case["value"].as_u64().unwrap(),
            "{pattern:#x}"
        );
    }
    for case in cases(&file, "gas") {
        let pattern = u16::try_from(n32(&case["pattern"])).unwrap();
        let limit = n64(&case["limit"]);
        assert_eq!(
            claim_gas::gas(limit, pattern),
            n64(&case["gas"]),
            "{limit} {pattern:#x}"
        );
    }
    for case in cases(&file, "smallest") {
        let (limit, needed) = (n64(&case["limit"]), n64(&case["needed"]));
        let expected = (!case["pattern"].is_null()).then(|| n32(&case["pattern"]) as u16);
        assert_eq!(
            claim_gas::smallest(limit, needed),
            expected,
            "{limit} {needed}"
        );
    }
}

/// Every pattern is a larger value than the one before it, and `smallest`
/// gives the one pattern that is enough while the one before it is not.
#[test]
fn a_larger_pattern_is_never_less_gas_and_the_smallest_is_the_smallest() {
    for pattern in 0..0xffffu16 {
        assert!(
            claim_gas::value(pattern) < claim_gas::value(pattern + 1),
            "{pattern:#x}"
        );
    }
    for limit in [1, 953, claim_gas::TOP, 1_000_000_000, u64::MAX] {
        assert_eq!(claim_gas::gas(limit, 0xffff), limit);
        assert_eq!(claim_gas::gas(limit, 0), 0);
        for needed in [0, 1, limit / 3, limit - 1, limit] {
            let pattern = claim_gas::smallest(limit, needed).unwrap();
            assert!(claim_gas::gas(limit, pattern) >= needed, "{limit} {needed}");
            if pattern > 0 {
                assert!(
                    claim_gas::gas(limit, pattern - 1) < needed,
                    "{limit} {needed}"
                );
            }
        }
        if limit < u64::MAX {
            assert_eq!(claim_gas::smallest(limit, limit + 1), None);
        }
    }
}

fn record(case: &Value) -> Record {
    Record {
        current: Pair {
            limit: n64(&case["limit"]),
            setup: n64(&case["setup"]),
        },
        previous: Pair {
            limit: n64(&case["previousLimit"]),
            setup: n64(&case["previousSetup"]),
        },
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
        let expected = Pair {
            limit: n64(&case["limitInForce"]),
            setup: n64(&case["setupInForce"]),
        };
        assert_eq!(pair, expected, "{} named {named:?}", case["record"]);
        if record.current != record.previous {
            if pair == record.current {
                current += 1
            } else {
                previous += 1
            }
        }
    }
    assert!(
        current > 0 && previous > 0,
        "both pairs are in force in some case"
    );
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
        current: Pair {
            limit: 10,
            setup: 1,
        },
        previous: Pair {
            limit: 10,
            setup: 1,
        },
        change_block: 0,
    };
    let second = claim_gas::changed(
        &first,
        700,
        Pair {
            limit: 20,
            setup: 2,
        },
    );
    assert_eq!(claim_gas::in_force(&second, Some(699)), first.current);
    assert_eq!(
        claim_gas::in_force(&second, Some(700)),
        Pair {
            limit: 20,
            setup: 2
        }
    );
    assert_eq!(
        claim_gas::in_force(&second, None),
        Pair {
            limit: 20,
            setup: 2
        }
    );
}

/// The record's row (native table 32) has the key and the bytes the file
/// says, and a chain with no row is held to the file's default record.
#[test]
fn the_claim_gas_row_is_the_bytes_the_vectors_say() {
    use psibase::ClaimGasRow;
    let file = vectors("claim-gas.json");
    let table = &file["table"];
    assert_eq!(n32(&table["number"]), u32::from(psibase::CLAIM_GAS_TABLE));
    assert_eq!(psio::to_key(&psibase::claim_gas_key()), hex(&table["key"]));
    assert_eq!(psio::to_key(&psibase::claim_gas_key()), [0, 32, 0]);
    // No row: the pair a chain boots with as both pairs, never changed.
    let default = record(&table["default"]);
    assert_eq!(default, claim_gas::DEFAULT_RECORD);
    assert_eq!(default.current, claim_gas::DEFAULT_PAIR);
    assert_eq!(
        (default.previous, default.change_block),
        (default.current, 0)
    );
    assert_eq!(ClaimGasRow::default().record(), default);
    assert_eq!(
        psio::to_pssz(&ClaimGasRow::default()),
        hex(&table["default"]["value"])
    );
    // A row: its members one after the other, 36 bytes, and back.
    let example = record(&table["row"]);
    assert_ne!(example.current, example.previous);
    let row = ClaimGasRow::of_record(&example);
    assert_eq!(psio::to_key(&row.key()), hex(&table["row"]["key"]));
    let value = hex(&table["row"]["value"]);
    assert_eq!(psio::to_pssz(&row), value);
    assert_eq!(value.len(), 36);
    assert_eq!(psio::from_pssz::<ClaimGasRow>(&value).unwrap(), row);
    assert_eq!(row.record(), example);
    // Every value the file's cases put that is 36 bytes is a row.
    let mut rows = 0;
    for case in cases(table, "puts").iter().chain(cases(table, "rows")) {
        let value = hex(&case["value"]);
        if value.len() == 36 {
            let row: ClaimGasRow = psio::from_pssz(&value).unwrap();
            assert_eq!(psio::to_pssz(&row), value, "{}", case["name"]);
            assert_eq!(
                ClaimGasRow::of_record(&row.record()),
                row,
                "{}",
                case["name"]
            );
            rows += 1;
        } else {
            assert_eq!(
                case["why"], "ClaimGasRow has invalid format",
                "{}",
                case["name"]
            );
        }
    }
    assert!(rows >= 30, "{rows}");
}

/// What a put of the record is held to once its form and its key are
/// right (`claims-build.md`, 4.2: G3 to G5), case by case as the file
/// says, and every `change` case of the file as a put.
#[test]
fn a_put_of_the_claim_gas_record_is_as_the_vectors_say() {
    use psibase::ClaimGasRow;
    let file = vectors("claim-gas.json");
    let table = &file["table"];
    let key = hex(&table["key"]);
    let unpack = |v: &Value| psio::from_pssz::<ClaimGasRow>(&hex(v)).unwrap().record();
    let mut outcomes = std::collections::BTreeMap::new();
    for case in cases(table, "puts") {
        let name = case["name"].as_str().unwrap();
        // (the form and the key are the node's to look at, before this)
        if hex(&case["value"]).len() != 36 || hex(&case["key"]) != key {
            continue;
        }
        let before = if case["before"].is_null() {
            claim_gas::DEFAULT_RECORD
        } else {
            unpack(&case["before"])
        };
        let outcome =
            match claim_gas::written(&before, &unpack(&case["value"]), n32(&case["block"])) {
                Ok(()) => "accepted".to_string(),
                Err(refusal) => format!("refused: {refusal}"),
            };
        let expected = match case["outcome"].as_str().unwrap() {
            "accepted" => "accepted".to_string(),
            "refused" => format!("refused: {}", case["why"].as_str().unwrap()),
            other => panic!("{name}: {other}"),
        };
        assert_eq!(outcome, expected, "{name}");
        *outcomes.entry(outcome).or_insert(0) += 1;
    }
    assert_eq!(
        outcomes.len(),
        4,
        "accepted and each of the three refusals: {outcomes:?}"
    );
    assert!(outcomes["accepted"] >= 10, "{outcomes:?}");
    // `change`: a record and a block in which its pair may change or may
    // not. As a put: the record changed in that block to another pair.
    let (mut accepted, mut refused) = (0, 0);
    for case in cases(&file, "change") {
        let before = record(case);
        let block = n32(&case["block"]);
        let other = Pair {
            limit: before.current.limit + 1,
            setup: before.current.setup,
        };
        let put = claim_gas::changed(&before, block, other);
        let result = claim_gas::written(&before, &put, block);
        match case["outcome"].as_str().unwrap() {
            "accepted" => {
                assert_eq!(result, Ok(()), "{}", case["name"]);
                accepted += 1
            }
            "refused" => {
                assert_eq!(
                    result,
                    Err(claim_gas::NotWritten::TooSoon),
                    "{}",
                    case["name"]
                );
                refused += 1
            }
            other => panic!("{other}"),
        }
        // The record itself, put again, is taken in any block.
        assert_eq!(
            claim_gas::written(&before, &before, block),
            Ok(()),
            "{}",
            case["name"]
        );
    }
    assert!(accepted > 0 && refused > 0);
}

/// G6 (`claims-build.md`, 4.2) AS THE LIBRARY HAS IT: what
/// `claim_gas::changed_by` answers for a put that changes the pair, case
/// by case as the file says (`table.changedBy`): yes where the transaction
/// that makes the put has a claim and its own proofs are accepted under
/// the pair it writes. Every case is a transaction the pair in force
/// accepts. THIS SHOWS THE FUNCTION AND NOTHING OF A CHAIN: the Rust node
/// asks G6 at the put with this function, and its own tests hold it to
/// the same cases of the file.
#[test]
fn what_the_library_answers_for_a_change_of_the_claim_gas_pair() {
    let file = vectors("claim-gas.json");
    let pair = |v: &Value| Pair {
        limit: n64(&v["limit"]),
        setup: n64(&v["setup"]),
    };
    let numbers = |v: &Value| -> Vec<u64> { v.as_array().unwrap().iter().map(n64).collect() };
    let mut outcomes = std::collections::BTreeMap::new();
    for case in cases(&file["table"], "changedBy") {
        let name = case["name"].as_str().unwrap();
        let (in_force, written) = (pair(&case["inForce"]), pair(&case["written"]));
        assert_ne!(in_force, written, "{name}");
        let pattern = n16(&case["claimBudget"]);
        let plain = |v: &Value| -> Vec<u64> {
            v.as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_u64().unwrap())
                .collect()
        };
        let (counted, called, pages) = (
            numbers(&case["counted"]),
            plain(&case["called"]),
            plain(&case["pages"]),
        );
        assert!(
            counted.len() == called.len() && counted.len() == pages.len(),
            "{name}"
        );
        let runs: Vec<claim_gas::Run> = (0..counted.len())
            .map(|i| claim_gas::Run {
                counted: counted[i],
                called: called[i],
                pages: pages[i],
            })
            .collect();
        // What each run used under either pair: what it counted, the
        // setup of each code it called, and for each page its instances
        // held a quarter of the setup, rounded down. BY HAND here, with
        // the divisor written out and not asked of the library: the
        // library's `Run::used` has to give the same, and so have the
        // file's numbers, which the generator made with its own divisor.
        let page = |pair: Pair| pair.setup / 4;
        let used = |pair: Pair| -> Vec<u64> {
            runs.iter()
                .map(|run| run.counted + run.called * pair.setup + run.pages * page(pair))
                .collect()
        };
        for pair in [in_force, written] {
            let by_the_library: Vec<u128> = runs.iter().map(|run| run.used(pair)).collect();
            let by_hand: Vec<u128> = used(pair).into_iter().map(u128::from).collect();
            assert_eq!(by_the_library, by_hand, "{name}");
        }
        assert_eq!(used(in_force), numbers(&case["usedInForce"]), "{name}");
        assert_eq!(used(written), numbers(&case["usedWritten"]), "{name}");
        assert_eq!(
            claim_gas::gas(written.limit, pattern),
            n64(&case["gasWritten"]),
            "{name}"
        );
        assert!(
            claim_gas::settle(in_force, pattern, &used(in_force)).is_ok(),
            "{name}"
        );
        let outcome = match claim_gas::changed_by(written, pattern, &runs) {
            Ok(()) => "accepted".to_string(),
            Err(refusal) => format!("refused: {refusal}"),
        };
        let expected = match case["outcome"].as_str().unwrap() {
            "accepted" => "accepted".to_string(),
            "refused" => format!("refused: {}", case["why"].as_str().unwrap()),
            other => panic!("{name}: {other}"),
        };
        assert_eq!(outcome, expected, "{name}");
        // Accepted under the pair written is exactly: the budget rules
        // take what the runs used under it.
        assert_eq!(
            outcome == "accepted",
            !runs.is_empty() && claim_gas::settle(written, pattern, &used(written)).is_ok(),
            "{name}"
        );
        *outcomes.entry(outcome).or_insert(0) += 1;
    }
    assert_eq!(
        outcomes.len(),
        5,
        "accepted, no claim, and the three refusals of a budget: {outcomes:?}"
    );
    assert!(outcomes["accepted"] >= 4, "{outcomes:?}");
    // Beside the file: what a run used under the pair written is counted
    // in more than 64 bits. (The largest numbers: the budget is the whole
    // limit, one setup is all of it, and the run called a code.)
    let most = Pair {
        limit: u64::MAX,
        setup: u64::MAX,
    };
    let run = |counted: u64, called: u64, pages: u64| claim_gas::Run {
        counted,
        called,
        pages,
    };
    // (the one claim's own setup is the whole budget: a run of nothing is
    // within what is left, and a unit, a page or a called code is over)
    assert_eq!(claim_gas::changed_by(most, 0xffff, &[run(0, 0, 0)]), Ok(()));
    let over = Err(claim_gas::NotWritten::NotAccepted(
        claim_gas::Refusal::RunOver,
    ));
    for run in [
        run(1, 0, 0),
        run(0, 1, 0),
        run(0, 0, 1),
        run(u64::MAX, u64::MAX, u64::MAX),
    ] {
        assert_eq!(claim_gas::changed_by(most, 0xffff, &[run]), over, "{run:?}");
    }
    // Half of it as the setup: 2^63 - 1, so that 2^63 is left for the run,
    // and a page is 2^61 - 1 (the quarter, rounded down). A called code
    // and one unit are exactly what is left; four pages are within it by
    // four units, and five are over.
    let half = Pair {
        limit: u64::MAX,
        setup: u64::MAX / 2,
    };
    assert_eq!(claim_gas::page(half.setup), (1 << 61) - 1);
    for (run, accepted) in [
        (run(0, 1, 0), true),
        (run(1, 1, 0), true),
        (run(2, 1, 0), false),
        (run(0, 0, 4), true),
        (run(4, 0, 4), true),
        (run(5, 0, 4), false),
        (run(0, 0, 5), false),
        (run(0, 1, 1), false),
    ] {
        assert_eq!(
            claim_gas::changed_by(half, 0xffff, &[run]),
            if accepted { Ok(()) } else { over },
            "{run:?}"
        );
    }

    // WHAT A PAGE COSTS: the setup divided by 4, rounded down, case by
    // case as the file says.
    let pages = cases(&file, "page");
    assert!(pages.len() >= 10);
    for case in pages {
        let setup = n64(&case["setup"]);
        assert_eq!(
            claim_gas::page(setup),
            n64(&case["page"]),
            "a setup of {setup}"
        );
    }
    assert_eq!(claim_gas::page(claim_gas::DEFAULT_SETUP), 250_000);
}

/// THE DIVISOR OF A PAGE IS ONE NUMBER KEPT IN THREE PLACES: the
/// library's `claim_gas::PAGES_A_SETUP`, which is what a node charges a
/// page by (`claim_gas::page`); the engine's, which it writes into its
/// cost file (`claim-gas-costs.json`, `node.pagesASetup`; the engine's
/// own test holds that file to its constant); and the generator's of the
/// vector files (`claim_vectors.py`, `PAGES_A_SETUP`). The library's is
/// held to the cost file's here, so neither moves alone; the generator's
/// is held to the library's by the cases it wrote with it, which the
/// tests above read (`page` of `claim-gas.json`, and what each run used
/// in its `table.changedBy`). This file writes the divisor out in one
/// place, where it counts by hand what a run used (the test of
/// `table.changedBy`): that count does not ask the library, and is held
/// against the library's `Run::used` there, so it does not move alone
/// either. (The fault: the engine and its file say another divisor than
/// the one a page is charged by, and nothing fails.)
#[test]
fn a_page_is_charged_by_the_divisor_the_cost_file_states() {
    let file = vectors("claim-gas-costs.json");
    let divisor = file["node"]["pagesASetup"]
        .as_u64()
        .unwrap_or_else(|| panic!("no number `node.pagesASetup`"));
    assert_eq!(claim_gas::PAGES_A_SETUP, divisor);
    // (and `page` is the setup divided by it, rounded down)
    for setup in [
        0,
        divisor - 1,
        divisor,
        divisor + 1,
        claim_gas::DEFAULT_SETUP,
        u64::MAX,
    ] {
        assert_eq!(
            claim_gas::page(setup),
            setup / divisor,
            "a setup of {setup}"
        );
    }
}

#[test]
fn the_sum_over_a_transactions_claims_is_as_the_vectors_say() {
    let file = vectors("claim-gas.json");
    let mut outcomes = std::collections::BTreeSet::new();
    for case in cases(&file, "budget") {
        let name = case["name"].as_str().unwrap();
        let pair = Pair {
            limit: n64(&case["limit"]),
            setup: n64(&case["setup"]),
        };
        let pattern = u16::try_from(n32(&case["claimBudget"])).unwrap();
        let used: Vec<u64> = case["used"].as_array().unwrap().iter().map(n64).collect();
        assert_eq!(
            claim_gas::gas(pair.limit, pattern),
            n64(&case["gas"]),
            "{name}"
        );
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
    assert_eq!(
        outcomes.len(),
        5,
        "accepted and each of the four refusals: {outcomes:?}"
    );
}

/// The hash that names code is of the bytes as they are given, whatever
/// they are (`codes` of `code-hash.json`).
#[test]
fn the_hash_of_code_is_as_the_vectors_say() {
    let file = vectors("code-hash.json");
    let mut seen = 0;
    for case in cases(&file, "codes") {
        assert_eq!(
            sha256(&hex(&case["code"])),
            hash(&case["codeHash"]),
            "{}",
            case["name"]
        );
        seen += 1;
    }
    assert_eq!(seen, 3);
}

/// How a node enters the code a claim names (doc/consensus/claims-build.md,
/// H.5): ONE action, which the file gives as two values. AS IT IS ENTERED
/// (`action`, what a trace shows): sender 0, service 0, `verifySys`, and
/// the 32 bytes of the claim's hash in front of the arguments. WHAT THE
/// CODE IS HANDED (`handed`): the same action without the 32 bytes. The
/// action is the library's (`make_verify`), and so is what takes the hash
/// off it (`verify_run_names`): what the Rust node puts into the trace and
/// what it hands the code.
///
/// THE CODE IS HANDED THE CLAIM IN ITS PLAIN FORM, WHATEVER THE TRANSACTION
/// CARRIED. One case is made from a transaction whose claim has a longer
/// fixed part (`transaction`, and `carried`, the claim's bytes in it): the
/// action the library makes for that transaction's claim (`make_verify_of`,
/// which the Rust node calls) is the file's, and its arguments hold the
/// claim packed from what was read, not the bytes that were carried.
#[test]
fn the_entry_to_a_claims_code_is_the_files_bytes() {
    let file = vectors("code-hash.json");
    let entry = &file["entry"];
    let verify = psibase::MethodNumber::from("verifySys");
    assert_eq!(verify.value.to_le_bytes().to_vec(), hex(&entry["method"]));
    let nobody = psibase::AccountNumber::default();
    let (mut seen, mut begins_with_zero, mut from_a_transaction) = (0, 0, 0);
    let holds = |all: &[u8], part: &[u8]| all.windows(part.len()).any(|at| at == part);
    for case in cases(entry, "cases") {
        let name = case["name"].as_str().unwrap();
        let code = hash(&case["codeHash"]);
        let signed = hash(&case["signedHash"]);
        let proof = hex(&case["proof"]);
        let claim = psibase::key_claim(&code, &hex(&case["rawData"]));
        let args = hex(&case["args"]);
        // As it is entered
        let action = psibase::make_verify(&signed, &claim, &proof);
        assert_eq!(action.sender, nobody, "{name}");
        assert_eq!(action.service, nobody, "{name}");
        assert_eq!(action.method, verify, "{name}");
        assert_eq!(
            action.rawData,
            [&code[..], &args[..]].concat(),
            "{name}: the hash, then the arguments"
        );
        assert_eq!(
            psio::to_pssz(&action),
            hex(&case["action"]),
            "{name}: action"
        );
        // What the code is handed: the library takes the hash off, and
        // the rest is the arguments alone.
        let (named, handed) = psibase::verify_run_names(&action)
            .unwrap_or_else(|why| panic!("{name}: the entry is refused: {why}"));
        assert_eq!(named, code, "{name}: the code that is named");
        assert_eq!(handed, &args[..], "{name}: what is handed");
        let handed = psibase::Action {
            sender: action.sender,
            service: action.service,
            method: action.method,
            rawData: handed.to_vec(),
        };
        assert_eq!(
            psio::to_pssz(&handed),
            hex(&case["handed"]),
            "{name}: handed"
        );
        // What the code unpacks is what the node packed.
        let read: psibase::VerifyArgs = psio::from_pssz(&args).unwrap();
        assert_eq!(read.transactionHash, signed, "{name}");
        assert_eq!(read.claim, claim, "{name}");
        assert_eq!(read.proof, proof, "{name}");
        // And packed again it is the file's bytes: the node's other
        // builder of the arguments packs this record.
        assert_eq!(psio::to_pssz(&read), args, "{name}: args packed back");
        // A case made from a transaction: the action for its claim is
        // the file's, in whatever form the transaction carries the claim.
        if let Some(transaction) = case.get("transaction") {
            let transaction = hex(transaction);
            let carried = hex(&case["carried"]);
            let plain = psio::to_pssz(&claim);
            assert_ne!(carried, plain, "{name}: carried in a longer form");
            assert!(holds(&transaction, &carried), "{name}: carried");
            let of = psibase::make_verify_of(&transaction, &[proof.clone()], &signed, 0)
                .unwrap_or_else(|| panic!("{name}: the transaction is not read"));
            assert_eq!(
                psio::to_pssz(&of),
                hex(&case["action"]),
                "{name}: the action for the transaction's claim"
            );
            assert!(holds(&of.rawData, &plain), "{name}: the plain form");
            assert!(!holds(&of.rawData, &carried), "{name}: not as carried");
            from_a_transaction += 1;
        }
        seen += 1;
        begins_with_zero += usize::from(code[..8] == [0u8; 8]);
    }
    assert_eq!(seen, 5);
    // (a hash whose first eight bytes are zero names code as any other)
    assert!(begins_with_zero >= 1);
    // (and one case is a claim that a transaction carries in a longer form)
    assert_eq!(from_a_transaction, 1);
}

/// Code is one Brotli stream and nothing else (doc/consensus/claims.md,
/// section 5): the one inflater takes the streams the vectors accept, to
/// the bytes they say, and refuses the others.
#[test]
fn code_is_one_brotli_stream_as_the_vectors_say() {
    let file = vectors("stored-code.json");
    let (mut taken, mut refused) = (0, 0);
    let mut wrongly_taken = Vec::new();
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
                    assert_eq!(
                        inflated_size(&code, size - 1),
                        Err(NotCode::TooLarge),
                        "{name}"
                    );
                    assert_eq!(
                        inflate_code(&code, size - 1),
                        Err(NotCode::TooLarge),
                        "{name}"
                    );
                }
                taken += 1;
            }
            "refused" => {
                match inflate_code(&code, limit) {
                    Err(why) => {
                        assert_ne!(why, NotCode::TooLarge, "{name}");
                        assert_eq!(inflated_size(&code, limit), Err(why), "{name}");
                    }
                    Ok(module) => wrongly_taken.push(format!("{name} ({} bytes)", module.len())),
                }
                refused += 1;
            }
            other => panic!("{name}: outcome {other}"),
        }
    }
    assert!(
        wrongly_taken.is_empty(),
        "taken, and the file says refused: {wrongly_taken:#?}"
    );
    assert!(
        taken >= 13 && refused >= 13,
        "{taken} accepted, {refused} refused"
    );
    // Which of the two refusals: bytes after the end are told from damage
    let stored = hex(&cases(&file, "streams")[0]["code"]);
    let mut longer = stored.clone();
    longer.push(0);
    assert_eq!(
        inflated_size(&longer, 1 << 20),
        Err(NotCode::BytesAfterTheEnd)
    );
    assert_eq!(
        inflated_size(&stored[..stored.len() - 1], 1 << 20),
        Err(NotCode::NotAStream)
    );
}

/// What a node holds stored code to: one stream that inflates to exactly
/// the size its uploader stated, and nothing is inflated past that size.
#[test]
fn stored_code_inflates_to_the_size_stated_for_it_or_is_refused() {
    let file = vectors("stored-code.json");
    let (mut taken, mut refused) = (0, 0);
    for case in cases(&file, "stated") {
        let name = case["name"].as_str().unwrap();
        let code = hex(&case["code"]);
        let stated = n32(&case["inflatedSize"]);
        let got = stored_module(&code, stated);
        match case["outcome"].as_str().unwrap() {
            "accepted" => {
                assert_eq!(
                    got.map(|module| module.len()),
                    Ok(stated as usize),
                    "{name}"
                );
                taken += 1;
            }
            "refused" => {
                // The text is the file's: the same in both nodes.
                let why = got.expect_err(name);
                assert_eq!(Some(why.text()), case["why"].as_str(), "{name}");
                assert_eq!(why.to_string(), why.text(), "{name}");
                refused += 1;
            }
            other => panic!("{name}: outcome {other}"),
        }
    }
    assert!(
        taken >= 4 && refused >= 18,
        "{taken} accepted, {refused} refused"
    );

    // Which refusal: another size is told from bytes that are no code
    let why = |name: &str| {
        let case = cases(&file, "stated")
            .iter()
            .find(|c| c["name"] == name)
            .expect(name);
        stored_module(&hex(&case["code"]), n32(&case["inflatedSize"])).unwrap_err()
    };
    assert_eq!(why("one byte less than the module has"), NotCode::OtherSize);
    assert_eq!(why("one byte more than the module has"), NotCode::OtherSize);
    assert_eq!(
        why("the largest number, stated for a module"),
        NotCode::AboveTheLimit
    );
    assert_eq!(why("nothing, stated for a module"), NotCode::OtherSize);
    assert_eq!(
        why("the right size for a stream with a byte after its end"),
        NotCode::BytesAfterTheEnd
    );
    assert_eq!(
        why("the right size for a stream cut short"),
        NotCode::NotAStream
    );
    assert_eq!(
        why("the size of a module that was not compressed"),
        NotCode::NotAStream
    );

    // The example upload is of the first stream, with its hash and size
    let (set, first) = (&file["setCode"], &cases(&file, "streams")[0]);
    assert_eq!(set["code"], first["code"]);
    assert_eq!(set["inflatedSize"], first["inflatedSize"]);
    assert_eq!(sha256(&hex(&set["code"])), hash(&set["codeHash"]));
    assert_eq!(
        account!("setcode").value.to_le_bytes()[..],
        hex(&set["service"])
    );
    assert_eq!(
        method!("setCode").value.to_le_bytes()[..],
        hex(&set["method"])
    );
}

/// A `setCode` as a tool sends it: the library's wrapper packs the vector
/// file's example to exactly its data (the account, the kind and version
/// of the code, what it inflates to, the compressed code), for the
/// service and method the file names, and the data reads back.
#[test]
fn the_library_packs_a_set_code_as_the_vectors_say() {
    use psibase::services::setcode;
    use psibase::ServiceWrapper;
    let file = vectors("stored-code.json");
    let set = &file["setCode"];
    let number = |v: &Value| u64::from_le_bytes(hex(v).try_into().unwrap());
    let byte = |v: &Value| u8::try_from(v.as_u64().unwrap()).unwrap();
    let account = psibase::AccountNumber::new(number(&set["account"]));
    let action = setcode::Wrapper::pack_from(account).setCode(
        account,
        byte(&set["vmType"]),
        byte(&set["vmVersion"]),
        n32(&set["inflatedSize"]),
        hex(&set["code"]).into(),
    );
    assert_eq!(action.sender, account);
    assert_eq!(action.service.value, number(&set["service"]));
    assert_eq!(action.method.value, number(&set["method"]));
    let data: &[u8] = action.rawData.as_ref();
    assert_eq!(data, hex(&set["data"]));
    let read: setcode::action_structs::setCode = psio::from_pssz(data).unwrap();
    assert_eq!(read.service, account);
    assert_eq!(
        (read.vmType, read.vmVersion, read.inflatedSize),
        (
            byte(&set["vmType"]),
            byte(&set["vmVersion"]),
            n32(&set["inflatedSize"])
        )
    );
    let code: &[u8] = read.code.as_ref();
    assert_eq!(code, hex(&set["code"]));
    // The stated size is in the data, between the version and the code:
    // another size is another data.
    let other = setcode::Wrapper::pack_from(account).setCode(
        account,
        byte(&set["vmType"]),
        byte(&set["vmVersion"]),
        n32(&set["inflatedSize"]) + 1,
        hex(&set["code"]).into(),
    );
    let other: &[u8] = other.rawData.as_ref();
    assert_ne!(other, data);
    assert_eq!(other.len(), data.len());
    // Where each member is (the example has 0 for both the kind and the
    // version, which would not tell them apart): the account at 4, the
    // kind at 12, the version at 13, the size at 14, the code at 22.
    let placed = setcode::Wrapper::pack_from(account).setCode(
        account,
        1,
        2,
        0x0403_0201,
        vec![0xc0, 0xde].into(),
    );
    let mut expected = vec![0x12, 0, 0, 0];
    expected.extend_from_slice(&account.value.to_le_bytes());
    expected.extend_from_slice(&[1, 2, 0x01, 0x02, 0x03, 0x04, 0x12, 0, 0, 0, 0xc0, 0xde]);
    assert_eq!(placed.rawData, expected);
}

/// The row a code is stored in, and what that row is counted as where
/// storage is billed: its key and the larger of its value's length and 4
/// times the size the code inflates to (doc/consensus/claims.md, section
/// 5; storage-billing.md). The file's row is the first stream as code the
/// chain runs, under version 1.
#[test]
fn a_code_row_and_what_it_is_counted_as_are_as_the_vectors_say() {
    let file = vectors("stored-code.json");
    let set = &file["setCode"];
    let byte = |v: &Value| u8::try_from(v.as_u64().unwrap()).unwrap();
    let row = psibase::CodeByHashRow::of_code(
        hex(&set["code"]),
        n32(&set["inflatedSize"]),
        byte(&file["row"]["vmType"]),
        byte(&file["row"]["vmVersion"]),
    );
    let key = psio::to_key(&row.key());
    assert_eq!(key, hex(&file["row"]["key"]));
    assert_eq!(psio::to_pssz(&row), hex(&file["row"]["value"]));
    let read: psibase::CodeByHashRow = psio::from_pssz(&hex(&file["row"]["value"])).unwrap();
    assert_eq!(read, row);
    assert_eq!(
        row.module().unwrap().len(),
        n32(&set["inflatedSize"]) as usize
    );

    assert_eq!(n32(&file["limit"]), MAX_INFLATED_CODE);
    let counted = cases(&file, "counted");
    assert!(counted.len() >= 13);
    let (mut by_value, mut by_size) = (0, 0);
    for case in counted {
        let size = case["inflatedSize"].as_u64().unwrap();
        // the key's length does not depend on the code
        assert_eq!(case["keyLen"].as_u64(), Some(key.len() as u64), "{case}");
        let value_len = match case.get("code") {
            // the stream is the file's: it is code, of the size stated, and
            // the row's value is 46 bytes and the stream
            Some(code) => {
                let row = psibase::CodeByHashRow::of_code(hex(code), size as u32, 1, 1);
                assert_eq!(
                    row.module().map(|module| module.len() as u64),
                    Ok(size),
                    "{case}"
                );
                let len = psio::to_pssz(&row).len() as u64;
                assert_eq!(case["valueLen"].as_u64(), Some(len), "{case}");
                len
            }
            // a larger module, in any stream not longer than 4 times it
            None => 0,
        };
        if value_len >= 4 * size {
            by_value += 1;
        } else {
            by_size += 1;
        }
        assert_eq!(
            case["counted"].as_u64(),
            Some(psibase::storage_cost(
                key.len() as u64,
                value_len.max(4 * size)
            )),
            "{case}"
        );
    }
    // Both sides of the rule are among the cases, a stream with bytes that
    // give no output among them, and both arms of the cost, and the limit.
    assert!(
        by_value >= 6 && by_size >= 6,
        "{by_value} by value, {by_size} by size"
    );
    // Nothing is counted when a row of code is removed.
    assert!(counted
        .iter()
        .all(|case| case["removed"].as_u64() == Some(0)));
    let sizes: Vec<u64> = counted
        .iter()
        .map(|c| c["inflatedSize"].as_u64().unwrap())
        .collect();
    assert!(
        sizes.contains(&35) && sizes.contains(&36) && sizes.contains(&(MAX_INFLATED_CODE as u64))
    );
}

/// A module put in a stream without compressing it has the bytes the
/// vector file says: a service that does so in a transaction, and C++
/// code that does so in a wasm, give the same code and the same hash.
#[test]
fn a_module_that_is_not_compressed_is_the_bytes_the_vectors_say() {
    let file = vectors("stored-code.json");
    let plain = cases(&file["notCompressed"], "cases");
    assert!(plain.len() >= 8);
    let (mut one_piece, mut more) = (0, 0);
    for case in plain {
        let length = n32(&case["length"]) as usize;
        let module = vec![7u8; length];
        let code = psibase::code_not_compressed(&module);
        assert_eq!(code.len(), n32(&case["codeLength"]) as usize, "{length}");
        assert_eq!(psibase::sha256(&code), hash(&case["codeHash"]), "{length}");
        if let Some(whole) = case.get("code") {
            assert_eq!(code, hex(whole), "{length}");
        }
        // It is code: it inflates to the module, of the size stated.
        assert_eq!(
            psibase::stored_module(&code, length as u32).as_deref(),
            Ok(&module[..]),
            "{length}"
        );
        if length <= 65536 {
            one_piece += 1;
        } else {
            more += 1;
        }
    }
    assert!(
        one_piece >= 5 && more >= 3,
        "{one_piece} of one piece, {more} of more"
    );
}

/// What the library compresses, a node takes: the stream inflates back to
/// the module at the module's own length, and to no other stated length;
/// it does not ask for the large window; the same module gives the same
/// bytes again.
#[test]
fn a_module_the_library_compresses_is_code_a_node_takes() {
    let file = vectors("stored-code.json");
    let mut modules: Vec<Vec<u8>> = cases(&file, "streams")
        .iter()
        .filter(|case| case["outcome"] == "accepted")
        .map(|case| inflate_code(&hex(&case["code"]), MAX_INFLATED_CODE as u64).unwrap())
        .collect();
    // One that does not compress, and one larger than a window of 2^16
    modules.push(
        (0..5_000u32)
            .flat_map(|n| sha256(&n.to_le_bytes()))
            .collect(),
    );
    modules.push(b"a larger module, mostly the same. ".repeat(40_000));
    for module in &modules {
        let code = compress_code(module);
        assert_eq!(
            stored_module(&code, module.len() as u32).as_ref(),
            Ok(module)
        );
        assert_eq!(compress_code(module), code);
        assert_ne!(
            code.first().map(|first| first & 0x7f),
            Some(0x11),
            "the large window"
        );
        if !module.is_empty() {
            assert_eq!(
                stored_module(&code, module.len() as u32 - 1),
                Err(NotCode::OtherSize)
            );
        }
        assert_eq!(
            stored_module(&code, module.len() as u32 + 1),
            Err(NotCode::OtherSize)
        );
    }
    let (plain, repeated) = (&modules[modules.len() - 2], &modules[modules.len() - 1]);
    assert!(compress_code(repeated).len() < repeated.len() / 100);
    assert!(compress_code(plain).len() < plain.len() + plain.len() / 100 + 64);
}

// THE TIME A TRANSACTION'S STATED PROOF GAS IS BILLED AS
// (doc/consensus/claims-build.md, 4.7). The billing service adds it to the
// time the transaction's own run took, and prices the sum: gas times a rate
// in picoseconds a unit, ROUNDED UP to a nanosecond. No vector file holds
// this and no second implementation exists: it is no rule between two node
// programs, one service's code computes it on every node. Every figure
// expected here is written out, none is worked out by the rule under test.
// FAULTS this fails from: the product taken in 64 bits (it wraps), the
// picoseconds rounded down (a small budget is billed nothing), a sum over
// 64 bits wrapped and billed as almost nothing, a rate of 0 refused or
// dividing.
#[test]
fn stated_proof_gas_is_billed_as_time_rounded_up_and_clamped() {
    let billed = claim_gas::billed_time;
    // No stated gas, or a rate of 0: the run's own time and nothing more.
    assert_eq!(billed(1_234, 0, 80), 1_234);
    assert_eq!(billed(1_234, 4_294_967_296, 0), 1_234);
    assert_eq!(billed(0, 0, 0), 0);
    // 50,000,000 units at 80 ps are 4 ms, beside the run's own time.
    assert_eq!(billed(0, 50_000_000, 80), 4_000_000);
    assert_eq!(billed(500, 50_000_000, 80), 4_000_500);
    assert_eq!(billed(500, 6_000_000_000, 95), 570_000_500);
    // UP to a nanosecond: 1 ps is billed as 1 ns, 1,000 ps as 1, 1,001 as 2.
    assert_eq!(billed(0, 1, 1), 1);
    assert_eq!(billed(0, 1_000, 1), 1);
    assert_eq!(billed(0, 1_001, 1), 2);
    assert_eq!(billed(0, 12, 80), 1);
    assert_eq!(billed(0, 13, 80), 2);
    assert_eq!(billed(7, 390_000_001, 7), 2_730_008);
    // The default limit, stated whole, at 80 ps: 343,597,383,680 ps.
    assert_eq!(billed(0, 4_294_967_296, 80), 343_597_384);
    // The product does not fit 64 bits and the time does: 2^70 ps.
    assert_eq!(billed(0, 1 << 40, 1 << 30), 1_180_591_620_717_411_304);
    assert_eq!(billed(3, 1 << 40, 1 << 30), 1_180_591_620_717_411_307);
    // A time that does not fit 64 bits is the largest that does.
    assert_eq!(billed(0, u64::MAX, u64::MAX), u64::MAX);
    assert_eq!(billed(u64::MAX, 0, 80), u64::MAX);
    assert_eq!(billed(u64::MAX - 2, 1, 1), u64::MAX - 1);
    assert_eq!(billed(u64::MAX - 1, 1, 1), u64::MAX);
    assert_eq!(billed(u64::MAX, 1, 1), u64::MAX);
    assert_eq!(billed(u64::MAX, u64::MAX, u64::MAX), u64::MAX);
    // The rate a chain bills at until it sets one is a rate like any other.
    assert_eq!(
        billed(0, 1_000_000_000, claim_gas::DEFAULT_PICOSECONDS_A_UNIT),
        claim_gas::DEFAULT_PICOSECONDS_A_UNIT * 1_000_000
    );
}

// `to_sign` and `signed_transaction`: what every signer that is handed a
// hash to sign makes of a transaction, and what it pushes.

/// A pair under which the smallest budget that covers ONE signature
/// check is the pattern 0x2000, and two checks 0x4000: the budgets the
/// vector file's transactions state for one claim and for two. (Under
/// the limit `TOP * k` the pattern 0x2000 is `8192 * k` gas and the one
/// below it `8191 * k`; the setup makes one check need all of the
/// first.)
fn the_vectors_pair() -> Pair {
    let check = claim_gas::SIGNATURE_CHECK;
    let k = check / 8192 + 1;
    Pair {
        limit: claim_gas::TOP * k,
        setup: 8192 * k - check,
    }
}

#[test]
fn a_transaction_to_sign_is_the_bytes_the_id_and_the_signed_hash_of_the_vectors() {
    let file = vectors("signed-transaction.json");
    let pair = the_vectors_pair();
    let cases = file["transactions"].as_array().expect("the cases");
    let (mut sign_ins, mut blocks, mut budgets) = (0, 0, std::collections::BTreeSet::new());
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let packed = hex(&case["transaction"]);
        let stated: Transaction = psio::from_pssz(&packed).unwrap();
        // What it is signed for: no block (a sign-in), or the block
        // the case names, by the index the case's header has.
        let sign_for = match case["namedBlock"].is_null() {
            true => {
                sign_ins += 1;
                SignFor::sign_in(pair)
            }
            false => {
                blocks += 1;
                SignFor {
                    ref_block_index: stated.tapos.refBlockIndex,
                    block_id: hash(&case["blockId"]),
                    pair,
                }
            }
        };
        // The transaction as it reaches the signer: its header names
        // the block, and states a budget nobody counted.
        let mut unsigned = stated.clone();
        unsigned.tapos.claimBudget = 0xdead;
        let signing = to_sign(unsigned, &sign_for).unwrap();
        // The header states the budget: the file's bytes.
        assert_eq!(signing.packed, packed, "{name}: the bytes");
        assert_eq!(signing.id, hash(&case["id"]), "{name}: the id");
        // What a key signs: not the id.
        assert_eq!(
            signing.signed_hash,
            hash(&case["signedHash"]),
            "{name}: what the key signs"
        );
        budgets.insert((stated.claims.len(), stated.tapos.claimBudget));
    }
    // What was held: the file's sign-in, its transactions that name a
    // block, and transactions of no, one and two claims (0, 0x2000,
    // 0x4000).
    assert_eq!(
        (
            sign_ins >= 1,
            blocks >= 4,
            budgets.into_iter().collect::<Vec<_>>()
        ),
        (true, true, vec![(0, 0), (1, 0x2000), (2, 0x4000)])
    );
}

/// A transaction whose header names another block than the one it is
/// to be signed for is not signed: the key would sign the id of a
/// block the header does not name. The same for a sign-in, which
/// names none.
#[test]
fn a_transaction_whose_header_names_another_block_is_not_signed() {
    let file = vectors("signed-transaction.json");
    let case = &file["transactions"][0];
    let names: Transaction = psio::from_pssz(&hex(&case["transaction"])).unwrap();
    let another = SignFor {
        ref_block_index: names.tapos.refBlockIndex ^ 1,
        block_id: hash(&case["blockId"]),
        pair: the_vectors_pair(),
    };
    let refused = |sign_for: &SignFor| match to_sign(names.clone(), sign_for) {
        Ok(_) => "it was made to sign".to_string(),
        Err(error) => error.to_string(),
    };
    let not_the_block = "the transaction's header does not name the block it would be signed for";
    assert_eq!(
        [
            refused(&another),
            refused(&SignFor::sign_in(the_vectors_pair()))
        ],
        [not_the_block, not_the_block]
    );
}

#[test]
fn a_signing_is_for_the_block_the_head_names_and_a_sign_in_for_none() {
    let file = vectors("signed-transaction.json");
    let case = &file["signingHead"][0];
    let head: SigningHead = psio::from_pssz(&hex(&case["packed"])).unwrap();
    assert_eq!(
        SignFor::block(&head),
        SignFor {
            ref_block_index: 3,
            block_id: hash(&case["refBlockId"]),
            pair: Pair {
                limit: case["claimGasLimit"].as_str().unwrap().parse().unwrap(),
                setup: case["claimGasSetup"].as_str().unwrap().parse().unwrap(),
            },
        }
    );
    // (It names the block the head says to name: 387, not the head, 390.)
    // A sign-in takes the pair of a head, and nothing else of it.
    assert_eq!(
        SignFor::sign_in(head.pair()),
        SignFor {
            ref_block_index: 0,
            block_id: [0; 32].into(),
            pair: head.pair(),
        }
    );
}

#[test]
fn more_claims_than_the_chains_limit_pays_for_are_not_signed() {
    let file = vectors("signed-transaction.json");
    // (The file's transaction of two claims.)
    let two: Transaction = psio::from_pssz(&hex(&file["transactions"][3]["transaction"])).unwrap();
    let under = |limit: u64| SignFor {
        ref_block_index: two.tapos.refBlockIndex,
        block_id: [7; 32].into(),
        pair: Pair { limit, setup: 1 },
    };
    // What became of it: the budget its header states, or why nothing
    // was made to sign.
    let budget_of = |transaction: &Transaction, sign_for: &SignFor| {
        to_sign(transaction.clone(), sign_for)
            .map(|signing| {
                psio::from_pssz::<Transaction>(&signing.packed)
                    .unwrap()
                    .tapos
                    .claimBudget
            })
            .map_err(|error| error.to_string())
    };
    // The whole limit is exactly one signature check and its setup.
    let one_check = under(claim_gas::SIGNATURE_CHECK + 1);
    assert_eq!(
        budget_of(&two, &one_check),
        Err("the chain's limit for proofs does not cover 2 signatures".to_string())
    );
    let mut one = two.clone();
    one.claims.truncate(1);
    // With a claim the budget is never 0: here it is the whole limit.
    assert_eq!(budget_of(&one, &one_check), Ok(0xffff));
    // A limit that does not cover one signature: said in the words
    // the signers of a node say it in, and nothing is made to sign.
    assert_eq!(
        budget_of(&one, &under(claim_gas::SIGNATURE_CHECK)),
        Err("the chain's limit for proofs does not cover one signature".to_string())
    );
}

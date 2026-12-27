//! The calls' shapes and the commitment, with a chain that is a struct.

use crate::rpc::*;
use mining_core::testing::{auxpow_hex, pool_proof};
use mining_core::{commitment, hex, slot, unhex, unhex32, Hash, Proof, Target};
use serde_json::{json, Value};
use std::cell::RefCell;

const CHAIN_ID: Hash = [0x11; 32];
const CHAIN_NUMBER: u32 = 7;
const ALICE: u64 = 0x1234;
const BOB: u64 = 0x5678;

fn target() -> Target {
    let mut t = [0xff; 32];
    t[0] = 0x0f;
    t[1] = 0x12;
    t
}

/// A chain whose newest block is the test's to set, and which keeps
/// what it was sent.
struct Fake {
    /// The newest block the service has noted, and the chain's newest.
    block: RefCell<(u32, Hash)>,
    head: RefCell<(u32, Hash)>,
    notes: RefCell<u32>,
    sent: RefCell<Vec<(Proof, Hash, u64)>>,
    refuse: Option<&'static str>,
}

impl Fake {
    fn new() -> Fake {
        Fake {
            block: RefCell::new((100, [0x22; 32])),
            head: RefCell::new((100, [0x22; 32])),
            notes: RefCell::new(0),
            sent: Default::default(),
            refuse: None,
        }
    }
}

impl Chain for &Fake {
    async fn work(&self, account: u64) -> Result<(Option<Work>, bool), String> {
        let (block_num, block_id) = *self.block.borrow();
        let age = self.head.borrow().0 - block_num;
        let work = Work {
            chain_number: CHAIN_NUMBER,
            block_id,
            block_num,
            target: target(),
            commitment: commitment(&CHAIN_ID, &block_id, account),
            fresh_through: block_num + 120,
            pot: 5000,
        };
        Ok(((age <= 120).then_some(work), age > 60))
    }
    async fn note(&self) -> Result<(), String> {
        *self.notes.borrow_mut() += 1;
        *self.block.borrow_mut() = *self.head.borrow();
        Ok(())
    }
    async fn submit(&self, proof: Proof, block_id: Hash, account: u64) -> Result<(), String> {
        self.sent.borrow_mut().push((proof, block_id, account));
        self.refuse.map_or(Ok(()), |why| Err(why.to_string()))
    }
}

fn run<T>(f: impl std::future::Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(f)
}

fn call<C: Chain>(rpc: &mut Rpc<C>, method: &str, params: Value) -> Value {
    let body = json!({ "jsonrpc": "1.0", "id": 9, "method": method, "params": params }).to_string();
    run(rpc.answer(body.as_bytes()))
}

fn reversed(text: &str) -> Hash {
    let mut bytes = unhex32(text).unwrap();
    bytes.reverse();
    bytes
}

#[test]
fn createauxblock_gives_the_commitment_as_namecoin_gives_a_block_hash() {
    let chain = Fake::new();
    let mut rpc = Rpc::new(&chain, ALICE);
    let name = psibase::AccountNumber::new(BOB).to_string();
    let reply = call(&mut rpc, "createauxblock", json!([name]));
    assert_eq!(
        (reply["error"].clone(), reply["id"].clone()),
        (Value::Null, json!(9))
    );
    let r = &reply["result"];
    // Exactly Namecoin's members, and `target` beside `_target` for the
    // pool software that reads that name.
    let mut members: Vec<&str> = r.as_object().unwrap().keys().map(String::as_str).collect();
    members.sort();
    assert_eq!(
        members,
        [
            "_target",
            "bits",
            "chainid",
            "coinbasevalue",
            "hash",
            "height",
            "previousblockhash",
            "target"
        ]
    );
    // The hash is the commitment FOR THE ACCOUNT NAMED, reversed as a block hash is shown.
    assert_eq!(
        reversed(r["hash"].as_str().unwrap()),
        commitment(&CHAIN_ID, &[0x22; 32], BOB)
    );
    assert_eq!(
        (
            r["chainid"].clone(),
            r["height"].clone(),
            r["coinbasevalue"].clone()
        ),
        (json!(7), json!(100), json!(5000))
    );
    assert_eq!(r["previousblockhash"], json!(hex(&[0x22; 32])));
    // The target, least significant byte first; bits never easier than it.
    assert_eq!(reversed(r["_target"].as_str().unwrap()), target());
    assert_eq!(r["target"], r["_target"]);
    assert_eq!(r["bits"], json!("200f12ff"));
}

#[test]
fn bits_are_rounded_down() {
    let chain = Fake::new();
    let mut rpc = Rpc::new(&chain, ALICE);
    let r = call(&mut rpc, "getauxblock", json!([]))["result"].clone();
    let bits = u32::from_str_radix(r["bits"].as_str().unwrap(), 16).unwrap();
    assert_eq!(bits, 0x200f12ff);
    let from_bits = mining_core::expand(bits);
    assert!(
        from_bits < target()
            && from_bits[..3] == [0x0f, 0x12, 0xff]
            && from_bits[3..].iter().all(|b| *b == 0)
    );
    // With no address: the account the program was started for.
    assert_eq!(
        reversed(r["hash"].as_str().unwrap()),
        commitment(&CHAIN_ID, &[0x22; 32], ALICE)
    );
}

#[test]
fn a_proof_comes_back_and_submit_is_sent_for_the_block_and_account_it_was_given_for() {
    let chain = Fake::new();
    let mut rpc = Rpc::new(&chain, ALICE);
    let first = call(&mut rpc, "createauxblock", json!([""]))["result"]["hash"]
        .as_str()
        .unwrap()
        .to_string();
    // The chain moves on; the pool asks again, then finds a proof of the FIRST commitment.
    *chain.block.borrow_mut() = (130, [0x33; 32]);
    *chain.head.borrow_mut() = (130, [0x33; 32]);
    let second = call(&mut rpc, "getauxblock", json!([]))["result"]["hash"]
        .as_str()
        .unwrap()
        .to_string();
    assert_ne!(first, second);

    // The pool's side, as p2pool does it: the hex reversed is the leaf,
    // at the place chain id and nonce give.
    let leaf = reversed(&first);
    let proof = pool_proof(&leaf, CHAIN_NUMBER, &target());
    let blob = auxpow_hex(&proof, slot(5, CHAIN_NUMBER, 2));
    let reply = call(&mut rpc, "submitauxblock", json!([first, blob]));
    assert_eq!(
        (reply["result"].clone(), reply["error"].clone()),
        (json!(true), Value::Null)
    );
    {
        let sent = chain.sent.borrow();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0], (Proof::Pool(proof.clone()), [0x22; 32], ALICE));
        // What was sent passes the service's own check.
        assert!(mining_core::check(
            &sent[0].0,
            &commitment(&CHAIN_ID, &sent[0].1, sent[0].2),
            CHAIN_NUMBER,
            &target()
        )
        .is_ok());
    }
    // The older form of the call, and the same share again: every proof is passed on.
    assert_eq!(
        call(&mut rpc, "getauxblock", json!([first, blob]))["result"],
        json!(true)
    );
    assert_eq!(chain.sent.borrow().len(), 2);

    // A hash never given, a blob that is not a proof, a hash that is not one.
    let unknown = call(&mut rpc, "submitauxblock", json!([hex(&[0x77; 32]), blob]));
    assert_eq!(
        (
            unknown["result"].clone(),
            unknown["error"]["code"].clone(),
            unknown["error"]["message"].clone()
        ),
        (Value::Null, json!(-8), json!("block hash unknown"))
    );
    assert_eq!(
        call(&mut rpc, "submitauxblock", json!([first, "00ff"]))["error"]["code"],
        json!(-8)
    );
    assert_eq!(
        call(&mut rpc, "submitauxblock", json!(["zz", blob]))["error"]["code"],
        json!(-8)
    );
    assert_eq!(chain.sent.borrow().len(), 2);

    // Past the freshness limit of the first block, it is forgotten.
    *chain.block.borrow_mut() = (100 + 120 + 2, [0x44; 32]);
    *chain.head.borrow_mut() = (100 + 120 + 2, [0x44; 32]);
    call(&mut rpc, "getauxblock", json!([]));
    assert_eq!(
        call(&mut rpc, "submitauxblock", json!([first, blob]))["error"]["message"],
        json!("block hash unknown")
    );
    assert_eq!(
        call(
            &mut rpc,
            "submitauxblock",
            json!([
                second,
                auxpow_hex(&pool_proof(&reversed(&second), CHAIN_NUMBER, &target()), 0)
            ])
        )["result"],
        json!(true)
    );
}

#[test]
fn a_refusal_of_the_chain_is_false_and_other_calls_are_errors() {
    let chain = Fake {
        refuse: Some("that header has been paid for"),
        ..Fake::new()
    };
    let mut rpc = Rpc::new(&chain, ALICE);
    let hash = call(&mut rpc, "createauxblock", json!(["alice"]))["result"]["hash"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        reversed(&hash),
        commitment(
            &CHAIN_ID,
            &[0x22; 32],
            psibase::AccountNumber::from_exact("alice").unwrap().value
        )
    );
    let blob = auxpow_hex(&pool_proof(&reversed(&hash), CHAIN_NUMBER, &target()), 0);
    let reply = call(&mut rpc, "submitauxblock", json!([hash, blob]));
    assert_eq!(
        (reply["result"].clone(), reply["error"].clone()),
        (json!(false), Value::Null)
    );

    assert_eq!(
        call(&mut rpc, "createauxblock", json!(["Not An Account"]))["error"]["code"],
        json!(-8)
    );
    assert_eq!(
        call(&mut rpc, "getblocktemplate", json!([]))["error"]["code"],
        json!(-32601)
    );
    assert_eq!(
        call(&mut rpc, "submitauxblock", json!([hash]))["error"]["code"],
        json!(-1)
    );
    assert!(call(&mut rpc, "help", json!([]))["result"]
        .as_str()
        .unwrap()
        .contains("createauxblock"));
    let garbage = run(rpc.answer(b"not json"));
    assert_eq!(garbage["error"]["code"], json!(-32700));
}

#[test]
fn the_nodes_answer_is_read_and_its_commitment_checked() {
    let block_id = [0x22u8; 32];
    let good = json!({ "rules": { "pot": "5000" }, "noteDue": false, "work": {
        "chainId": hex(&CHAIN_ID), "chainNumber": 7, "blockId": hex(&block_id), "blockNum": 100, "target": hex(&target()),
        "commitment": hex(&commitment(&CHAIN_ID, &block_id, ALICE)), "freshThrough": 220, "pot": "5000",
    } });
    let (work, due) = Work::read(&good, ALICE).unwrap();
    let work = work.unwrap();
    assert!(!due);
    assert_eq!(
        (work.block_num, work.fresh_through, work.pot, work.target),
        (100, 220, 5000, target())
    );
    // A node that answers another account's commitment is not believed.
    assert!(Work::read(&good, BOB).is_err());
    assert!(Work::read(&json!({ "rules": null, "work": null }), ALICE)
        .unwrap_err()
        .contains("not been started"));
    // Started, and nothing noted is fresh.
    assert_eq!(
        Work::read(
            &json!({ "rules": { "pot": "5000" }, "noteDue": true, "work": null }),
            ALICE
        )
        .unwrap(),
        (None, true)
    );
    let _ = unhex("00");
}

#[test]
fn a_block_is_noted_when_the_newest_noted_is_getting_old() {
    let chain = Fake::new();
    let mut rpc = Rpc::new(&chain, ALICE);
    // The noted block is the newest: nothing is sent.
    let first = call(&mut rpc, "getauxblock", json!([]))["result"]["hash"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(*chain.notes.borrow(), 0);
    // 50 blocks on (less than half the limit of 120): the same block is committed to, and nothing is sent.
    *chain.head.borrow_mut() = (150, [0x33; 32]);
    assert_eq!(
        call(&mut rpc, "getauxblock", json!([]))["result"]["hash"],
        json!(first)
    );
    assert_eq!(*chain.notes.borrow(), 0);
    // 70 blocks on: `note` is sent once, and the commitment is to the block noted by it.
    *chain.head.borrow_mut() = (170, [0x44; 32]);
    let r = call(&mut rpc, "getauxblock", json!([]))["result"].clone();
    assert_eq!(
        (*chain.notes.borrow(), r["height"].clone()),
        (1, json!(170))
    );
    assert_eq!(
        reversed(r["hash"].as_str().unwrap()),
        commitment(&CHAIN_ID, &[0x44; 32], ALICE)
    );
    // Long idle (nothing noted is fresh): noted, then answered.
    *chain.head.borrow_mut() = (900, [0x55; 32]);
    assert_eq!(
        call(&mut rpc, "createauxblock", json!([""]))["result"]["height"],
        json!(900)
    );
    assert_eq!(*chain.notes.borrow(), 2);
}

/// The DER SubjectPublicKeyInfo of a key with a compressed point: the
/// curve's fixed AlgorithmIdentifier, then the point as a BIT STRING.
fn public_key(algorithm: &[u8], point: usize) -> Vec<u8> {
    let mut key = vec![0x30, (algorithm.len() + 3 + point) as u8];
    key.extend_from_slice(algorithm);
    key.extend_from_slice(&[0x03, point as u8 + 1, 0x00]);
    key.extend_from_slice(&vec![2; point]);
    key
}

/// THE PROXY STATES ITS BUDGET BY THE TYPE OF ITS KEY, UNDER THE PAIR OF
/// THE HEAD IT READ: what the head states for the key its one claim is
/// for (`SigningHead::key_signature_budget`), which is what the library
/// states for the verifier of the key's type under that pair. With no key
/// there is no claim and the budget is 0. (The faults: one figure for a
/// claim whatever key signs, under which the check of a P-384 signature
/// does not fit; the pages of the check at the default price on a chain
/// whose `setup` is another.)
#[test]
fn the_header_states_the_budget_by_the_type_of_the_key() {
    use psibase::claim_gas::{Pair, DEFAULT_LIMIT, DEFAULT_PAIR};
    use psibase::{KeyType, SigningHead, Tapos, TimePointSec};
    const EC: [u8; 9] = [0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
    let algorithm =
        |curve: &[u8]| [&[0x30, (EC.len() + curve.len()) as u8], &EC[..], curve].concat();
    let k1 = public_key(&algorithm(&[0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a]), 33);
    let r1 = public_key(
        &algorithm(&[0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07]),
        33,
    );
    let p384 = public_key(&algorithm(&[0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x22]), 49);
    let keys = [
        (&k1, KeyType::Secp256k1, psibase::VERIFY_K1),
        (&r1, KeyType::Secp256r1, psibase::VERIFY_R1),
        (&p384, KeyType::Secp384r1, psibase::VERIFY_384),
    ];
    for (key, key_type, _) in keys {
        assert_eq!(psibase::key_type(key), Some(key_type));
    }
    // (the id of the code that checks the key: read from the node, and
    // nothing of the budget goes by it)
    let id = [0x4f, 0x11, 0xd2, 0x07, 0xa8, 0x30, 0x6c, 0xe5];
    let larger = Pair {
        limit: DEFAULT_LIMIT,
        setup: 16_000_000,
    };
    for pair in [DEFAULT_PAIR, larger] {
        let head =
            SigningHead::of_block(77, &[7; 32], TimePointSec::from_ticks(1_700_000_000), pair);
        // No key: no claim, and nothing is stated.
        assert_eq!(crate::header(&head, &[]).unwrap(), head.hash_tapos());
        for (key, _, verifier) in keys {
            let tapos = crate::header(&head, &[psibase::key_claim(id, key)]).unwrap();
            assert_eq!(Ok(tapos.claimBudget), head.key_signature_budget([key]));
            assert_eq!(
                Ok(tapos.claimBudget),
                psibase::signature_budget(pair, &[verifier])
            );
            // The head's own header, with that budget and nothing else.
            assert_eq!(
                tapos,
                Tapos {
                    claimBudget: tapos.claimBudget,
                    ..head.hash_tapos()
                }
            );
            // (not the one figure by count)
            assert_ne!(
                Some(tapos.claimBudget),
                head.signature_budget(1),
                "{verifier}"
            );
        }
        // A claim that is for no key of a known type: no header, so
        // nothing is signed, and the refusal is in the library's words.
        let refused = crate::header(&head, &[psibase::key_claim(id, b"no key")]).unwrap_err();
        assert_eq!(
            refused.to_string(),
            "no budget is stated for the key's check: no verify service takes this kind of key"
        );
    }
}

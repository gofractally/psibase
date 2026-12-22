//! Writes `core/fixtures/relay-fixture.json`: a TEST beacon chain (a sync
//! committee of one known key, 512 times) around the Ethereum blocks of the
//! bridge's test chain.
//!
//! The blocks, their receipt proofs and the vault's account proof are read
//! from `apps/ethereum/core/fixtures/vault-fixture.json`, which the
//! bridge's generator makes (`apps/ethereum/offchain/fixtures`).
//! `apps/ethereum/build.sh fixtures` makes both files; `./build.sh fixture`
//! here makes this one from that one.
//!
//! The beacon side is synthetic and says so: each header commits to a
//! block's hash, parent, roots and number and to nothing else, and the
//! signatures are real BLS signatures of the known test key.
//!
//! Two test networks. The file's `network`, `proofs`: one fork, Electra's
//! layout. Its `gloas`: the same blocks on a network whose schedule has a
//! Gloas fork at slot 9024, with proofs before it, across it and after
//! it, and two made-up execution headers of 23 members (`gloas.blocks`).
use blst::min_pk::*;
use ethrelay_core::*;
use serde_json::{json, Value};
/// Where the bridge's generator leaves the test chain's blocks and proofs.
pub(crate) const VAULT_FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../ethereum/core/fixtures/vault-fixture.json"
);
/// What `main` writes.
pub(crate) const RELAY_FIXTURE: &str =
    concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/relay-fixture.json");
fn subtree(index: u64, depth: u32, leaves: &[(u64, Hash)]) -> Hash {
    if let Some((_, v)) = leaves.iter().find(|(i, _)| *i == index) {
        return *v;
    }
    if depth == 0 {
        return [0; 32];
    }
    pair(
        subtree(index * 2, depth - 1, leaves),
        subtree(index * 2 + 1, depth - 1, leaves),
    )
}
pub(crate) fn merkle(index: u64, leaves: &[(u64, Hash)]) -> (Hash, Vec<String>) {
    let max = leaves
        .iter()
        .map(|(i, _)| 63 - i.leading_zeros())
        .max()
        .unwrap();
    let mut i = index;
    let mut branch = vec![];
    while i > 1 {
        let depth = max - (63 - i.leading_zeros());
        branch.push(hex(subtree(i ^ 1, depth, leaves)));
        i /= 2;
    }
    (subtree(1, max, leaves), branch)
}
pub(crate) fn committee(seed: u8) -> (SecretKey, Committee) {
    let sk = SecretKey::key_gen(&[seed; 32], &[]).unwrap();
    let pk = sk.sk_to_pk();
    let keys = vec![pk; 512];
    let agg = AggregatePublicKey::aggregate(&keys.iter().collect::<Vec<_>>(), true)
        .unwrap()
        .to_public_key();
    (
        sk,
        Committee {
            pubkeys: keys.iter().map(|p| hex(p.to_bytes())).collect(),
            aggregate_pubkey: hex(agg.to_bytes()),
        },
    )
}
/// The execution part of a witness for `block`, in the form of `layout`,
/// and the root of a beacon block body that holds it and nothing else.
pub(crate) fn execution(layout: Layout, block: &Value) -> (ExecutionProof, String) {
    if layout == Layout::Gloas {
        let (proof, hash) = built_on(block);
        let (body, branch) = merkle(BUILT_ON_BLOCK_HASH, &[(BUILT_ON_BLOCK_HASH, hash)]);
        let proof = BuiltOn { branch, ..proof };
        return (ExecutionProof::BuiltOn(proof), hex(body));
    }
    let (proof, root) = payload(block);
    let (body, branch) = merkle(EXECUTION_PAYLOAD, &[(EXECUTION_PAYLOAD, root)]);
    let proof = Execution { branch, ..proof };
    (ExecutionProof::Payload(proof), hex(body))
}
/// `block` as a payload header (the form before Gloas), with no branch
/// yet, and that header's root.
pub(crate) fn payload(block: &Value) -> (Execution, Hash) {
    let mut fields = vec!["00".repeat(32); 17];
    for (index, key) in [
        (0, "parent_hash"),
        (2, "state_root"),
        (3, "receipts_root"),
        (12, "hash"),
    ] {
        fields[index] = block[key].as_str().unwrap().into();
    }
    fields[6] = hex(uint(block["number"].as_u64().unwrap()));
    let root = tree(fields.iter().map(|f| bytes(f).unwrap()).collect());
    let branch = vec![];
    (Execution { fields, branch }, root)
}
/// `block` as the block a Gloas beacon block builds on: its header, with
/// no branch yet, and its hash.
pub(crate) fn built_on(block: &Value) -> (BuiltOn, Hash) {
    let header = block["header"].as_str().unwrap().into();
    let branch = vec![];
    (
        BuiltOn { header, branch },
        bytes(block["hash"].as_str().unwrap()).unwrap(),
    )
}
pub(crate) fn beacon(slot: u64, state: Hash, body: String) -> Beacon {
    Beacon {
        slot,
        proposer_index: 0,
        parent_root: "00".repeat(32),
        state_root: hex(state),
        body_root: body,
    }
}
/// The test committee's proof that `block` is what the beacon block of
/// `slot` commits to, and that `committee` is that slot's: a checkpoint.
/// In the layout of the fork of `slot`.
pub(crate) fn bootstrap(
    network: &Network,
    committee: &Committee,
    slot: u64,
    block: &Value,
) -> Bootstrap {
    let layout = network.fork(slot).unwrap().layout;
    let (execution, body) = execution(layout, block);
    let at = layout.current_committee();
    let (state, committee_branch) = merkle(at, &[(at, committee.root().unwrap())]);
    Bootstrap {
        network: network.clone(),
        header: beacon(slot, state, body),
        committee: committee.clone(),
        committee_branch,
        execution,
    }
}
/// The test committee's proof that the beacon block of `slot`, around
/// `block`, is final: attested two slots later, signed three slots later,
/// and naming the next committee.
pub(crate) fn update(
    network: &Network,
    committee: &Committee,
    sk: &SecretKey,
    next: &Committee,
    slot: u64,
    block: &Value,
) -> Update {
    update_at(
        network,
        committee,
        sk,
        Some(next),
        [slot, slot + 2, slot + 3],
        block,
    )
}
/// The same with each slot stated: `slots` are the finalized block's, the
/// attested block's and the signature's. Each part is made as the fork of
/// its own slot has it: the execution proof by the finalized slot's, the
/// two branches by the attested slot's, the signature's domain by that of
/// the slot before the signature's.
pub(crate) fn update_at(
    network: &Network,
    committee: &Committee,
    sk: &SecretKey,
    next: Option<&Committee>,
    slots: [u64; 3],
    block: &Value,
) -> Update {
    let [finalized_slot, attested_slot, signature_slot] = slots;
    let (execution, body) = execution(network.fork(finalized_slot).unwrap().layout, block);
    let finalized = beacon(finalized_slot, [9; 32], body);
    let layout = network.fork(attested_slot).unwrap().layout;
    let mut leaves = vec![(layout.finalized_root(), finalized.root().unwrap())];
    if let Some(next) = next {
        leaves.push((layout.next_committee(), next.root().unwrap()));
    }
    let (state, finality_branch) = merkle(layout.finalized_root(), &leaves);
    let next_branch = match next {
        Some(_) => merkle(layout.next_committee(), &leaves).1,
        None => vec![],
    };
    let attested = beacon(attested_slot, state, "00".repeat(32));
    let signature = sign(network, sk, &attested, signature_slot);
    Update {
        network: network.clone(),
        committee: committee.clone(),
        attested,
        finalized,
        finality_branch,
        signature_slot,
        bits: "ff".repeat(64),
        signature,
        next: next.cloned(),
        next_branch,
        execution,
    }
}
/// The whole test committee's signature (one key, 512 times) of
/// `attested`, made at `signature_slot` on `network`.
pub(crate) fn sign(
    network: &Network,
    sk: &SecretKey,
    attested: &Beacon,
    signature_slot: u64,
) -> String {
    let message = network.signing_root(attested, signature_slot).unwrap();
    let sig = sk.sign(
        &message,
        b"BLS_SIG_BLS12381G2_XMD:SHA-256_SSWU_RO_POP_",
        &[],
    );
    let sigs = vec![sig; 512];
    let signature = AggregateSignature::aggregate(&sigs.iter().collect::<Vec<_>>(), true)
        .unwrap()
        .to_signature();
    hex(signature.to_bytes())
}
fn rlp_head(base: u8, len: usize) -> Vec<u8> {
    if len < 56 {
        return vec![base + len as u8];
    }
    let be = len.to_be_bytes();
    let be = &be[be.iter().position(|b| *b != 0).unwrap()..];
    let mut out = vec![base + 55 + be.len() as u8];
    out.extend_from_slice(be);
    out
}
fn rlp_bytes(b: &[u8]) -> Vec<u8> {
    if b.len() == 1 && b[0] < 0x80 {
        return b.to_vec();
    }
    let mut out = rlp_head(0x80, b.len());
    out.extend_from_slice(b);
    out
}
fn rlp_number(n: u64) -> Vec<u8> {
    let be = n.to_be_bytes();
    rlp_bytes(&be[be.iter().position(|b| *b != 0).unwrap_or(8)..])
}
/// A MADE-UP execution block of the form Ethereum's headers have from the
/// fork that comes with Gloas: 23 members, the last two the hash of the
/// block access list and the slot number. It is block `number`, after
/// `parent`, and repeats the state and receipts roots of `roots`' block;
/// every other member is empty or zero. No EVM ran it: it is here for the
/// form, and for a parent and a child that both have it.
pub(crate) fn block_of_23(parent: &Value, number: u64, roots: &Value, slot: u64) -> Value {
    let root = |v: &Value| bytes::<32>(v.as_str().unwrap()).unwrap();
    let header = [
        rlp_bytes(&root(&parent["hash"])),         // parentHash
        rlp_bytes(&keccak(&[0xc0])),               // sha3Uncles: of no uncles
        rlp_bytes(&[0; 20]),                       // miner
        rlp_bytes(&root(&roots["state_root"])),    // stateRoot
        rlp_bytes(&keccak(&[0x80])),               // transactionsRoot: of none
        rlp_bytes(&root(&roots["receipts_root"])), // receiptsRoot
        rlp_bytes(&[0; 256]),                      // logsBloom
        rlp_number(0),                             // difficulty
        rlp_number(number),                        // number
        rlp_number(30_000_000),                    // gasLimit
        rlp_number(0),                             // gasUsed
        rlp_number(1_700_000_000 + 12 * slot),     // timestamp
        rlp_bytes(&[]),                            // extraData
        rlp_bytes(&[0; 32]),                       // mixHash
        rlp_bytes(&[0; 8]),                        // nonce
        rlp_number(7),                             // baseFeePerGas
        rlp_bytes(&keccak(&[0x80])),               // withdrawalsRoot: of none
        rlp_number(0),                             // blobGasUsed
        rlp_number(0),                             // excessBlobGas
        rlp_bytes(&[0; 32]),                       // parentBeaconBlockRoot
        rlp_bytes(&hash(&[])),                     // requestsHash: of none
        rlp_bytes(&keccak(&[0xc0])),               // blockAccessListHash: of an empty list
        rlp_number(slot),                          // slotNumber
    ]
    .concat();
    let mut encoded = rlp_head(0xc0, header.len());
    encoded.extend_from_slice(&header);
    let fact = execution_header(&hex(&encoded)).unwrap();
    assert_eq!(fact.block_number, number);
    json!({
        "hash": fact.block_hash,
        "header": hex(&encoded),
        "number": number,
        "parent_hash": fact.parent_hash,
        "receipts_root": fact.receipts_root,
        "state_root": fact.state_root,
    })
}
/// The same JSON with every object's members in the order of their names:
/// the file's bytes do not depend on how `serde_json` was built (it keeps
/// the written order with one feature and the sorted order without it).
fn sorted(value: Value) -> Value {
    match value {
        Value::Object(members) => {
            let mut members: Vec<(String, Value)> = members.into_iter().collect();
            members.sort_by(|a, b| a.0.cmp(&b.0));
            Value::Object(members.into_iter().map(|(k, v)| (k, sorted(v))).collect())
        }
        Value::Array(items) => Value::Array(items.into_iter().map(sorted).collect()),
        other => other,
    }
}
/// The bytes of `relay-fixture.json` for the test chain `evm` (the
/// bridge's `vault-fixture.json`). The same input gives the same bytes.
pub(crate) fn build(evm: Value) -> String {
    let network = Network {
        genesis_root: "01".repeat(32),
        genesis_time: 1_700_000_000,
        forks: vec![Fork {
            epoch: 0,
            version: "05000000".into(),
            layout: Layout::Electra,
        }],
    };
    let (sk, a) = committee(41);
    let (sk_b, b) = committee(42);
    let (_, c) = committee(43);
    let bootstrap = Witness::Bootstrap(bootstrap(&network, &a, 9000, &evm["config"]["block"]));
    let first = Witness::Update(update(
        &network,
        &a,
        &sk,
        &b,
        9010,
        &evm["deposit"]["block"],
    ));
    let second = Witness::Update(update(
        &network,
        &a,
        &sk,
        &b,
        9020,
        &evm["completed"]["block"],
    ));
    let rotate = Witness::Update(update(
        &network,
        &b,
        &sk_b,
        &c,
        16390,
        &evm["completed"]["block"],
    ));
    let gloas = gloas(&evm);
    let mut result = json!({"network":network,"evm":evm,"proofs":{},"gloas":gloas});
    for (name, witness) in [
        ("bootstrap", bootstrap),
        ("deposit_update", first),
        ("completed_update", second),
        ("rotation", rotate),
    ] {
        let fact = witness.check().unwrap();
        result["proofs"][name] =
            json!({"witness":witness,"fact":fact,"claim":hex(fact.commitment())});
    }
    // The vault's account, and every log the bridge's generator proved:
    // each member of its file that has a `witness` (`config`, `deposit`,
    // `completed`, and those of the coins and of the other batches).
    let mut names = vec!["account".to_string()];
    names.extend(
        result["evm"]
            .as_object()
            .unwrap()
            .iter()
            .filter(|(_, member)| member.get("witness").is_some())
            .map(|(name, _)| name.clone()),
    );
    for name in &names {
        let witness: Witness = serde_json::from_value(if name == "account" {
            result["evm"][name].clone()
        } else {
            result["evm"][name]["witness"].clone()
        })
        .unwrap();
        let fact = witness.check().unwrap();
        result["proofs"][name] =
            json!({"witness":witness,"fact":fact,"claim":hex(fact.commitment())});
    }
    serde_json::to_string_pretty(&sorted(result)).unwrap() + "\n"
}
/// The epoch of the Gloas fork of the second test network: slot 9024.
pub(crate) const GLOAS_EPOCH: u64 = 282;
/// The second test network: the first one's, with a Gloas fork.
pub(crate) fn gloas_network() -> Network {
    Network {
        genesis_root: "01".repeat(32),
        genesis_time: 1_700_000_000,
        forks: vec![
            Fork {
                epoch: 0,
                version: "05000000".into(),
                layout: Layout::Electra,
            },
            Fork {
                epoch: GLOAS_EPOCH,
                version: "07000000".into(),
                layout: Layout::Gloas,
            },
        ],
    }
}
/// The file's `gloas`: the test chain's blocks on a network whose
/// schedule has a Gloas fork at slot 9024, each proof in the form of the
/// forks of its slots.
///
/// - `bootstrap`: the checkpoint of slot 9000, around block 1. Before the
///   fork: as on the first network.
/// - `signed_across`: slot 9010, around block 2, is final. Attested at
///   9023, before the fork, and signed at 9025, after it: the branches are
///   at Electra's places and the signature's domain has Gloas's version.
/// - `finalized_before`: slot 9020, around block 3, is final. Attested at
///   9030, after the fork: the branches (the next committee's too) are at
///   Gloas's places, and the execution proof, of a block before the fork,
///   is the payload header.
/// - `bootstrap_after`: the checkpoint of slot 9034, which builds on block
///   3. All of it in Gloas's form; the header proven is one of 17 members.
/// - `after`: slot 9040, which builds on block 5, is final. All of it in
///   Gloas's form; the header proven is one of 23 members.
/// - `four`: the header of block 4, block 5's parent, as `backfill` takes
///   one: 23 members.
///
/// `blocks.four` and `blocks.five` are made up (`block_of_23`): block 4
/// repeats block 2's roots and block 5 repeats block 3's.
fn gloas(evm: &Value) -> Value {
    let network = gloas_network();
    let (sk, a) = committee(41);
    let (_, b) = committee(42);
    let block = |name: &str| &evm[name]["block"];
    let four = block_of_23(block("completed"), 4, block("deposit"), 9038);
    let five = block_of_23(&four, 5, block("completed"), 9039);
    let update =
        |next, slots, block| Witness::Update(update_at(&network, &a, &sk, next, slots, block));
    let mut result = json!({"network":network,"blocks":{"four":four,"five":five},"proofs":{}});
    for (name, witness) in [
        (
            "bootstrap",
            Witness::Bootstrap(bootstrap(&network, &a, 9000, block("config"))),
        ),
        (
            "signed_across",
            update(None, [9010, 9023, 9025], block("deposit")),
        ),
        (
            "finalized_before",
            update(Some(&b), [9020, 9030, 9031], block("completed")),
        ),
        (
            "bootstrap_after",
            Witness::Bootstrap(bootstrap(&network, &a, 9034, block("completed"))),
        ),
        ("after", update(None, [9040, 9042, 9043], &five)),
        (
            "four",
            Witness::Header(four["header"].as_str().unwrap().into()),
        ),
    ] {
        let fact = witness.check().unwrap();
        result["proofs"][name] =
            json!({"witness":witness,"fact":fact,"claim":hex(fact.commitment())});
    }
    result
}
fn main() {
    let evm = serde_json::from_str(&std::fs::read_to_string(VAULT_FIXTURE).unwrap()).unwrap();
    std::fs::write(RELAY_FIXTURE, build(evm)).unwrap();
    println!("wrote apps/eth-relay/core/fixtures/relay-fixture.json");
}

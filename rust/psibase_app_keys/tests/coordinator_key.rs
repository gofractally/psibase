//! The keys an account's COORDINATOR acts under (packages/user/KeyRoots/APP-KEYS-DESIGN.md, section 6D): children
//! of its published first-contact extended key at paths of FOUR steps whose first step no app's child can have
//! (an app's first step is 22 bits). So they are no app's keys and no ancestors of one, and anybody computes
//! their public halves from the `Account` row alone. NOTHING HERE SIGNS: every use is a key agreement.
//! DESIGN ONLY so far: this pins the vectors and nothing uses them yet.
use psibase_app_keys::*;

/// "coor": the first step of every key of the coordinator's label.
pub const COORDINATOR: u32 = 0x636f_6f72;
/// What others SEAL the top block of a folder to.
pub const SEAL_PATH: [u32; 4] = [COORDINATOR, 1, 0, 0];
/// What two accounts' coordinators agree under (an offer, an ack).
pub const PAIR_PATH: [u32; 4] = [COORDINATOR, 2, 0, 0];
/// What an account's coordinator and a host agree under (a session, an order to the host).
pub const HOST_PATH: [u32; 4] = [COORDINATOR, 3, 0, 0];

const DOMAIN: &[u8] = b"psibase/coordinator/v1";

fn unhex(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn public_at(first: &Xpub, path: [u32; 4]) -> [u8; 33] {
    let mut node = first.clone();
    for index in path {
        node = ckd_pub(&node, index).unwrap();
    }
    node.encode()[..33].try_into().unwrap()
}

fn private_at(first: &Xprv, path: [u32; 4]) -> [u8; 32] {
    let mut node = ckd_priv(first, path[0]).unwrap();
    for index in &path[1..] {
        node = ckd_priv(&node, *index).unwrap();
    }
    node.key
}

/// What a record is bound by: its type and its own hash, so one agreed key never seals two different records.
fn context(kind: &str, record: &[u8]) -> Vec<u8> {
    let mut context = DOMAIN.to_vec();
    context.push(kind.len() as u8);
    context.extend_from_slice(kind.as_bytes());
    context.extend_from_slice(&sha256(record));
    context
}

#[test]
fn no_step_of_an_apps_child_can_be_the_coordinators_first() {
    assert!(COORDINATOR < HARDENED && COORDINATOR >= 1 << 22);
    for selector in [1u64, u64::MAX, 0x636f_6f72, (0x636f_6f72u64) << 42] {
        assert!(child_path(selector).unwrap()[0] < 1 << 22);
    }
}

#[test]
fn the_coordinators_keys_of_the_vector_account() {
    // alice's first-contact key on the chain 08..08 (vectors/app-keys.json).
    let first = Xpub::decode(&unhex("026840be9b982cde3dceda17aca9cc4b263bb9ae71c3b5094cc0e3df583bcaf352fded1792427e1bcffd313f4851a4f5013a8f94f967d9f233b505f7b2dbba0881")).unwrap();
    assert_eq!(
        hex(&public_at(&first, SEAL_PATH)),
        "030072c74cff5192391400a90e85c125459ca3c8a123b4d28ce12d8f2624f91541"
    );
    assert_eq!(
        hex(&public_at(&first, PAIR_PATH)),
        "0213fda2984a36d0feac9d5ddaee419fc8418a30b52425f3bed3bcb34002948466"
    );
    assert_eq!(
        hex(&public_at(&first, HOST_PATH)),
        "031525f58dc241410a76666283da068ceb94019049f5be9a79612d4ea659d05602"
    );
}

/// AN OFFER, authenticated with no signature: alice's coordinator seals the record under the agreement of HER
/// pair key's private half and BOB's pair key. Bob's vault makes the same secret from his private half and her
/// public one, which he computes from her row. Whoever has neither private half can neither make nor change it.
/// Either of the two can make it: bob cannot show a third party that alice did.
#[test]
fn an_offer_between_two_coordinators() {
    let path = format!("{}/vectors/app-keys.json", env!("CARGO_MANIFEST_DIR"));
    let file: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let master = |name: &str| {
        let c = file["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["account"] == name)
            .unwrap();
        Master::derive(
            &unhex(c["p"].as_str().unwrap()).try_into().unwrap(),
            &unhex(c["chain_id"].as_str().unwrap()).try_into().unwrap(),
            c["account_number"].as_str().unwrap().parse().unwrap(),
            c["generation"].as_u64().unwrap() as u32,
        )
        .unwrap()
    };
    let key_roots: u64 = file["cases"][0]["apps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["app"] == "key-roots")
        .unwrap()["app_number"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let (alice, bob) = (master("alice"), master("bob"));
    let (a, b) = (alice.first_contact().unwrap(), bob.first_contact().unwrap());
    let (a_pair, b_pair) = (
        public_at(&a.public().unwrap(), PAIR_PATH),
        public_at(&b.public().unwrap(), PAIR_PATH),
    );
    assert_eq!(public_key(&private_at(&a, PAIR_PATH)).unwrap(), a_pair);

    // The scope names WHO IS WRITTEN TO; the sender's key is in the secret as the box's "one-time" key.
    let scope = Scope {
        chain_id: bob.chain_id,
        account: bob.account,
        app: key_roots,
    };
    let record = b"an offer, packed: from alice, to bob, sequence 7";
    let about = context("offer", record);
    let sealed = seal_to(&b_pair, &scope, &about, record, &private_at(&a, PAIR_PATH)).unwrap();
    let (from, tag) = split_sealed(&sealed).unwrap();
    assert_eq!(
        from, a_pair,
        "what travels is the box alone: the receiver computes the sender's key from her row"
    );
    assert_eq!(hex(tag), "b53c818848e37c3a4e75e5e73b1aea82572a2374161dbed6b3f806981a652f05491a6e7b91b363cd169426e9abff2cde950f7849caae91e5d9797429a65d1039");

    // Bob's vault, with alice's key as HE computed it.
    let secret = decapsulate(&private_at(&b, PAIR_PATH), &scope, &about, &a_pair).unwrap();
    assert_eq!(box_open(&secret, &about, tag).unwrap(), record);
    // Another record, another type, another sender's key, another receiver: none opens.
    assert!(box_open(&secret, &context("offer", b"another"), tag).is_err());
    assert!(box_open(
        &decapsulate(
            &private_at(&b, PAIR_PATH),
            &scope,
            &context("clear", record),
            &a_pair
        )
        .unwrap(),
        &context("clear", record),
        tag
    )
    .is_err());
    assert!(box_open(
        &decapsulate(&private_at(&b, PAIR_PATH), &scope, &about, &b_pair).unwrap(),
        &about,
        tag
    )
    .is_err());
    assert!(box_open(
        &decapsulate(&private_at(&b, HOST_PATH), &scope, &about, &a_pair).unwrap(),
        &about,
        tag
    )
    .is_err());
    // DENIABLE: bob makes the very same box himself, from his private half and her public key.
    let his = box_seal(&secret, &about, record).unwrap();
    assert_eq!(his, tag);
}

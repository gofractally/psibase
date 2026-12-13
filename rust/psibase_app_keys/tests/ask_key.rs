//! The key an account answers a LIVE ASK under (packages/user/KeyRoots/APP-KEYS-DESIGN.md, section 6C): a child
//! of its published first-contact extended key at a path of FOUR steps, where every app's first-contact child is
//! at three. So it is no app's key and no ancestor of one, and anybody computes its public half from the
//! `Account` row alone. DESIGN ONLY so far: this pins the vectors and nothing uses them yet.
use psibase_app_keys::*;

/// "ask", then three zeros.
pub const ASK_PATH: [u32; 4] = [0x0061_736b, 0, 0, 0];

fn unhex(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn the_ask_key_of_the_vector_account() {
    // alice's first-contact key on the chain 08..08 (vectors/app-keys.json).
    let first = unhex("03ef766a964d4744e1311fc4230eeb3cd36f4634b5a2ad36a3e830239fbbb619b55a3eb9ea4645ff56fe738b84aeadea0a83471b33a88dba4b8156a73e3eeac139");
    let mut node = Xpub::decode(&first).unwrap();
    for index in ASK_PATH {
        node = ckd_pub(&node, index).unwrap();
    }
    let hex: String = node.encode()[..33]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        hex,
        "020688bbfa11c2aab3a7e19af1af013e6509c9eb187d4749b4f15b3d618e9f6726"
    );
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// What a vault binds an ask's one-time secret and its answer to.
const ASK_DOMAIN: &[u8] = b"psibase/key-ask/v1";

fn number(file: &serde_json::Value, app: &str) -> u64 {
    file["cases"][0]["apps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["app"] == app)
        .unwrap()["app_number"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap()
}

/// THE WHOLE EXCHANGE (section 6C, 6.2), with the library's own primitives: alice asks for bob's key in chat.
/// Her one-time secret is derived, never stored: from HER extension in `key-roots` and (bob, chat, a random
/// value of THIS ask that travels in the clear). Bob's vault answers under his ask key; the answer opens only
/// for that ask.
#[test]
fn an_ask_and_its_answer() {
    let path = format!("{}/vectors/app-keys.json", env!("CARGO_MANIFEST_DIR"));
    let file: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let case = |name: &str| {
        file["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["account"] == name)
            .unwrap()
            .clone()
    };
    let master = |c: &serde_json::Value| {
        Master::derive(
            &unhex(c["p"].as_str().unwrap()).try_into().unwrap(),
            &unhex(c["chain_id"].as_str().unwrap()).try_into().unwrap(),
            c["account_number"].as_str().unwrap().parse().unwrap(),
            c["generation"].as_u64().unwrap() as u32,
        )
        .unwrap()
    };
    let (alice, bob) = (master(&case("alice")), master(&case("bob")));
    let (key_roots, chat) = (number(&file, "key-roots"), number(&file, "chat"));

    // THE ASKER'S SECRET of one ask: `nonce` is 16 random bytes of this ask alone.
    let one_time = |nonce: &[u8; 16]| {
        let mut context = ASK_DOMAIN.to_vec();
        context.extend_from_slice(&bob.account.to_le_bytes());
        context.extend_from_slice(&chat.to_le_bytes());
        context.extend_from_slice(nonce);
        alice
            .extension(key_roots)
            .unwrap()
            .secret(&context)
            .unwrap()
    };
    let nonce = [0x5a; 16];
    let e = one_time(&nonce);
    assert_eq!(
        hex(&e),
        "eeabd3949504669a1ecd9e67f5b24a636b3f1d9feda1198d3b9cbc84c05c79fb"
    );
    assert_ne!(e, one_time(&[0x5b; 16]));

    // Bob's ask key, by anybody from his row; its private half, by his vault alone.
    let first = bob.first_contact().unwrap();
    let (mut public, mut private) = (first.public().unwrap(), first);
    for index in ASK_PATH {
        public = ckd_pub(&public, index).unwrap();
        private = ckd_priv(&private, index).unwrap();
    }
    let ask_key: [u8; 33] = public.encode()[..33].try_into().unwrap();
    assert_eq!(public_key(&private.key).unwrap(), ask_key);
    assert_eq!(
        hex(&ask_key),
        "03e2dd8eeb65d7f1d7db13019b28ec9f73e1a9ad813286b0d4ef0373bf3e17b8ee"
    );

    // The ask: (nonce, eph). What both sides bind: the ask's own nonce, the app asked about.
    let scope = Scope {
        chain_id: bob.chain_id,
        account: bob.account,
        app: key_roots,
    };
    let context = |app: u64, nonce: &[u8; 16]| {
        let mut context = ASK_DOMAIN.to_vec();
        context.extend_from_slice(&app.to_le_bytes());
        context.extend_from_slice(nonce);
        context
    };
    let (eph, s) = encapsulate(&ask_key, &scope, &context(chat, &nonce), &e).unwrap();
    assert_eq!(
        hex(&eph),
        "032be02e9abc3f596a5c0e46d32d52ebd224175235f8d92450b1ff24591e9603e6"
    );

    // The answer, by bob's vault: its own key in chat (plain, kind 1), sealed under the secret.
    let theirs = decapsulate(&private.key, &scope, &context(chat, &nonce), &eph).unwrap();
    assert_eq!(theirs, s);
    let key = public_key(&bob.extension(chat).unwrap().plain("enc").unwrap()).unwrap();
    let mut said = vec![1u8];
    said.extend_from_slice(&key);
    let answer = box_seal(&theirs, &context(chat, &nonce), &said).unwrap();
    assert_eq!(hex(&answer), "d295fcc9d1581f3bb78bda5d6468b0411f1dd77be22700ce89552abb288e24184dc2ddf0a5cdb8c497efb06d0dfae916eb28");
    assert_eq!(box_open(&s, &context(chat, &nonce), &answer).unwrap(), said);

    // AN OLD ANSWER IS NOT AN ANSWER TO A NEW ASK, nor to an ask about another app; and nobody without the
    // ask key's private half answers.
    let other = [0x5b; 16];
    let (_, s2) = encapsulate(&ask_key, &scope, &context(chat, &other), &one_time(&other)).unwrap();
    assert!(box_open(&s2, &context(chat, &other), &answer).is_err());
    assert!(box_open(&s, &context(key_roots, &nonce), &answer).is_err());
    let forged = decapsulate(
        &alice.first_contact().unwrap().key,
        &scope,
        &context(chat, &nonce),
        &eph,
    )
    .unwrap();
    assert!(box_open(
        &s,
        &context(chat, &nonce),
        &box_seal(&forged, &context(chat, &nonce), &said).unwrap()
    )
    .is_err());
}

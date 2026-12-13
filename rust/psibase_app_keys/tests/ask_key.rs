//! The key an account answers a LIVE ASK under (packages/user/KeyRoots/APP-KEYS-DESIGN.md, section 6C): a child
//! of its published first-contact extended key at a path of FOUR steps, where every app's first-contact child is
//! at three. So it is no app's key and no ancestor of one, and anybody computes its public half from the
//! `Account` row alone. The first two tests pin the vectors with the library's primitives alone; the rest use
//! the library's own `ask`, `answer` and `open_answer` (src/ask.rs), which must give the same bytes.
use psibase_app_keys::*;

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
    // (The kind of key answered is bound too: 1, a plain key, in this vector.)
    let context = |app: u64, nonce: &[u8; 16]| {
        let mut context = ASK_DOMAIN.to_vec();
        context.extend_from_slice(&app.to_le_bytes());
        context.extend_from_slice(nonce);
        context.push(1);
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
    assert_eq!(hex(&answer), "70e08b9040bd8423eff454f6d5ace6b6bc118aeaa6d4562fc8ada4ef0baa49a70b0c972b38f6f7d5df9fa90a22c6bd943f40");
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

fn people() -> (Master, Master, u64) {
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
    assert_eq!(number(&file, "key-roots"), KEY_ROOTS);
    (master("alice"), master("bob"), number(&file, "chat"))
}

/// THE LIBRARY'S THREE OPERATIONS give the bytes of the vector above, and the answer opens to bob's own key.
#[test]
fn the_three_operations_are_the_vector() {
    let (alice, bob, chat) = people();
    let asker = alice.extension(KEY_ROOTS).unwrap();
    let bobs = bob.first_contact().unwrap().public().unwrap();
    assert_eq!(
        hex(&ask_key(&bobs).unwrap()),
        "03e2dd8eeb65d7f1d7db13019b28ec9f73e1a9ad813286b0d4ef0373bf3e17b8ee"
    );
    let nonce = [0x5a; 16];
    let asked = ask(&asker, bob.account, &bobs, chat, &nonce).unwrap();
    assert_eq!(
        hex(&asked),
        format!(
            "{}032be02e9abc3f596a5c0e46d32d52ebd224175235f8d92450b1ff24591e9603e6",
            "5a".repeat(16)
        )
    );
    let answered = answer(&bob, chat, KIND_PLAIN_KEY, &asked).unwrap();
    assert_eq!(
        hex(&answered),
        format!("{}70e08b9040bd8423eff454f6d5ace6b6bc118aeaa6d4562fc8ada4ef0baa49a70b0c972b38f6f7d5df9fa90a22c6bd943f40", "5a".repeat(16))
    );
    let key = public_key(&bob.extension(chat).unwrap().plain("enc").unwrap()).unwrap();
    assert_eq!(
        open_answer(&asker, bob.account, &bobs, chat, &answered).unwrap(),
        (KIND_PLAIN_KEY, key.to_vec())
    );
    // The extended kind: 98 bytes, and it opens to bob's extended key in chat.
    let extended = answer(&bob, chat, KIND_EXTENDED_KEY, &asked).unwrap();
    assert_eq!(extended.len(), 98);
    assert_eq!(hex(&extended), "5a5a5a5a5a5a5a5a5a5a5a5a5a5a5a5af774a88aa9774ae35cc4fe29f9455a619409dba1c5332bfe23fc53ddd30e7c1b12a133e88cdbf50a73c67db8000dba19f85da4ab3c0ab156bbacfbbf18586a55fe1858350f67f8ced4445e79fb14700249c0");
    assert_eq!(
        open_answer(&asker, bob.account, &bobs, chat, &extended).unwrap(),
        (
            KIND_EXTENDED_KEY,
            bob.extension(chat)
                .unwrap()
                .extended("enc")
                .unwrap()
                .public()
                .unwrap()
                .encode()
                .to_vec()
        )
    );
}

/// WHAT DOES NOT OPEN, AND WHAT IS REFUSED.
#[test]
fn an_answer_is_of_one_ask_one_app_one_account_and_one_asker() {
    let (alice, bob, chat) = people();
    let (asker, other_asker) = (
        alice.extension(KEY_ROOTS).unwrap(),
        bob.extension(KEY_ROOTS).unwrap(),
    );
    let bobs = bob.first_contact().unwrap().public().unwrap();
    let alices = alice.first_contact().unwrap().public().unwrap();
    let asked = ask(&asker, bob.account, &bobs, chat, &[1; 16]).unwrap();
    let answered = answer(&bob, chat, KIND_PLAIN_KEY, &asked).unwrap();
    assert!(open_answer(&asker, bob.account, &bobs, chat, &answered).is_ok());
    // An old answer for a new ask: the new ask's nonce in front of the old box.
    let mut replayed = answered.clone();
    replayed[..16].copy_from_slice(&[2; 16]);
    assert_eq!(
        open_answer(&asker, bob.account, &bobs, chat, &replayed),
        Err(Error::NotOpened)
    );
    // Another app; another account's row; another asker; one changed byte.
    assert_eq!(
        open_answer(&asker, bob.account, &bobs, KEY_ROOTS, &answered),
        Err(Error::NotOpened)
    );
    assert_eq!(
        open_answer(&asker, bob.account, &alices, chat, &answered),
        Err(Error::NotOpened)
    );
    assert_eq!(
        open_answer(&asker, alice.account, &bobs, chat, &answered),
        Err(Error::NotOpened)
    );
    assert_eq!(
        open_answer(&other_asker, bob.account, &bobs, chat, &answered),
        Err(Error::NotOpened)
    );
    let mut changed = answered.clone();
    *changed.last_mut().unwrap() ^= 1;
    assert_eq!(
        open_answer(&asker, bob.account, &bobs, chat, &changed),
        Err(Error::NotOpened)
    );
    // SOMEBODY ELSE ANSWERS (alice's own vault, for an ask made to bob): it does not open.
    let forged = answer(&alice, chat, KIND_PLAIN_KEY, &asked).unwrap();
    assert_eq!(
        open_answer(&asker, bob.account, &bobs, chat, &forged),
        Err(Error::NotOpened)
    );
    // The asker's extension must be its extension in key-roots: an app's own extension makes no ask.
    assert_eq!(
        ask(
            &alice.extension(chat).unwrap(),
            bob.account,
            &bobs,
            chat,
            &[1; 16]
        ),
        Err(Error::InvalidInput)
    );
    // An ask of the wrong length, of a one-time key that is no point, of a kind that is none: refused.
    assert_eq!(
        answer(&bob, chat, KIND_PLAIN_KEY, &asked[..48]),
        Err(Error::InvalidInput)
    );
    let mut bad = asked;
    bad[16] = 5;
    assert!(answer(&bob, chat, KIND_PLAIN_KEY, &bad).is_err());
    assert_eq!(answer(&bob, chat, 0, &asked), Err(Error::InvalidInput));
    assert_eq!(answer(&bob, chat, 3, &asked), Err(Error::InvalidInput));
    // TWO ASKS NEVER SHARE A ONE-TIME KEY, and the same ask is the same bytes on any of the asker's devices.
    let again = ask(&asker, bob.account, &bobs, chat, &[1; 16]).unwrap();
    assert_eq!(again, asked);
    assert_ne!(
        ask(&asker, bob.account, &bobs, chat, &[3; 16]).unwrap()[16..],
        asked[16..]
    );
    assert_ne!(
        ask(&asker, bob.account, &bobs, KEY_ROOTS, &[1; 16]).unwrap()[16..],
        asked[16..]
    );
}

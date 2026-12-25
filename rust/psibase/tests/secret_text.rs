//! 32 secret bytes as text (`psibase::secret_text`), against
//! `libraries/psibase/common/tests/secret-text-vectors.json`. That file is
//! written by `secret-text-vectors.py` beside it, a program that shares no
//! code with the module; this test only READS it.
//!
//! Also here, because both modules are visible only from here: the
//! module's base58 and `wif.rs`'s are held to each other (the module is
//! taken by path by crates that cannot link `psibase`, so it cannot call
//! into `wif.rs` and has its own). Neither of the module's two functions
//! writes or reads a key, so they are held together by what each REFUSES
//! of the other's, and why.
#![cfg(not(target_family = "wasm"))]

use psibase::secret_text::*;
use psibase::{wif_decode, wif_encode, WifError, WifNetwork};
use sha2::{Digest, Sha256};

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn file(name: &str) -> serde_json::Value {
    let path = format!(
        "{}/../../libraries/psibase/common/tests/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_str(&std::fs::read_to_string(&path).expect(&path)).unwrap()
}

fn vectors() -> serde_json::Value {
    file("secret-text-vectors.json")
}

fn text<'a>(v: &'a serde_json::Value, name: &str) -> &'a str {
    v[name].as_str().unwrap()
}

fn byte(v: &serde_json::Value, name: &str) -> u8 {
    u8::try_from(v[name].as_u64().unwrap()).unwrap()
}

/// Whether the independent program lists the byte, and as a key or not
fn listed(vectors: &serde_json::Value, kind: u8) -> Option<bool> {
    vectors["kinds"]
        .as_array()
        .unwrap()
        .iter()
        .find(|line| byte(line, "kind") == kind)
        .map(|line| line["key"].as_bool().unwrap())
}

#[test]
fn a_secret_is_written_and_read_back_and_a_key_is_neither_written_nor_read() {
    let vectors = vectors();
    let valid = vectors["valid"].as_array().unwrap();
    let (mut secrets, mut keys) = (0, 0);
    for v in valid {
        let name = text(v, "name");
        let kind = byte(v, "kind");
        let secret: [u8; 32] = unhex(text(v, "secret")).try_into().unwrap();
        assert_eq!(text(v, "text").len(), TEXT, "{name}");
        if listed(&vectors, kind).unwrap() {
            // A private key, by the independent program: this file does
            // not write it, does not read it when a key is asked for, and
            // knows it for one when a secret is.
            keys += 1;
            assert_eq!(
                secret_text(kind, &secret),
                Err(NotASecretKind(kind)),
                "{name}"
            );
            assert_eq!(
                secret_from_text(kind, text(v, "text")),
                Err(NotIt::Asked(NotASecretKind(kind))),
                "{name}"
            );
            assert_eq!(
                secret_from_text(FAVOR_REQUEST, text(v, "text")),
                Err(NotIt::PrivateKey),
                "{name}"
            );
        } else {
            secrets += 1;
            assert_eq!(
                secret_text(kind, &secret).as_deref(),
                Ok(text(v, "text")),
                "{name}"
            );
            assert_eq!(
                secret_from_text(kind, text(v, "text")),
                Ok(secret),
                "{name}"
            );
        }
    }
    assert!(secrets >= 64 && keys >= 40, "{secrets} {keys}");
}

#[test]
fn of_the_256_bytes_only_a_secrets_line_is_written_or_asked_for() {
    let vectors = vectors();
    let secret = [0x5e; 32];
    let favor = secret_text(FAVOR_REQUEST, &secret).unwrap();
    let mut written = 0;
    for kind in 0..=255u8 {
        if listed(&vectors, kind) == Some(false) {
            written += 1;
            assert!(secret_text(kind, &secret).is_ok(), "{kind:#04x}");
            // (Read for, it is one or it is of another kind: not refused
            // for what was asked.)
            assert!(
                !matches!(secret_from_text(kind, &favor), Err(NotIt::Asked(_))),
                "{kind:#04x}"
            );
        } else {
            // A key's line, or no line at all
            assert_eq!(secret_text(kind, &secret), Err(NotASecretKind(kind)));
            assert_eq!(
                secret_from_text(kind, &favor),
                Err(NotIt::Asked(NotASecretKind(kind)))
            );
        }
    }
    assert!(written >= 1 && secret_from_text(FAVOR_REQUEST, &favor) == Ok(secret));
}

#[test]
fn every_refusal_has_its_own_words() {
    assert_eq!(
        NotASecretKind(0x80).to_string(),
        "0x80 is not a kind of secret that is written as text"
    );
    for (refusal, words) in [
        (NotIt::Character, "it has a character that is never in one"),
        (NotIt::Length, "it is not the length of one"),
        (NotIt::Check, "a character in it is wrong or missing"),
        (NotIt::PrivateKey, "it looks like a private key"),
        (NotIt::Other(0x47), "it is a code of some other kind"),
        (
            NotIt::Asked(NotASecretKind(0x47)),
            "nothing was read: 0x47 is not a kind of secret that is written as text",
        ),
    ] {
        assert_eq!(refusal.to_string(), words);
    }
}

#[test]
fn what_a_pasted_line_has_at_its_ends_is_not_part_of_it() {
    let vectors = vectors();
    let cases = vectors["whitespace"].as_array().unwrap();
    assert!(cases.len() >= 6);
    for v in cases {
        let kind = byte(v, "kind");
        assert_eq!(
            secret_from_text(kind, text(v, "text")),
            secret_from_text(kind, text(v, "same_as")),
            "{}",
            text(v, "name")
        );
        assert!(secret_from_text(kind, text(v, "text")).is_ok());
    }
}

/// What the vectors call a refusal, for comparing
fn why(refusal: NotIt) -> String {
    match refusal {
        NotIt::Character => "character".to_string(),
        NotIt::Length => "length".to_string(),
        NotIt::Check => "check".to_string(),
        NotIt::PrivateKey => "private-key".to_string(),
        NotIt::Other(byte) => format!("other:{byte}"),
        NotIt::Asked(NotASecretKind(byte)) => format!("asked:{byte}"),
    }
}

#[test]
fn what_is_not_the_secret_asked_for_is_refused_and_said_why() {
    let vectors = vectors();
    let refused = vectors["refused"].as_array().unwrap();
    assert!(refused.len() >= 48);
    for v in refused {
        let name = text(v, "name");
        let got = secret_from_text(byte(v, "expecting"), text(v, "text"))
            .map(|_| "read as a secret".to_string())
            .unwrap_or_else(why);
        match text(v, "why") {
            // One character missing: what is left is one of the two, by
            // where the number falls.
            "check-or-length" => assert!(got == "check" || got == "length", "{name}: {got}"),
            expected => assert_eq!(got, expected, "{name}"),
        }
    }
}

/// THE GUARANTEE IS THE TYPE: a refusal is `Copy` and two bytes, so there
/// is nowhere in it for a text to be. What follows it here is the same
/// seen from outside, on what each refused vector was ACTUALLY answered:
/// neither its words nor its `Debug` form has eight characters in a row of
/// what was refused.
#[test]
fn a_refusal_has_no_room_for_the_text_and_repeats_none_of_it() {
    fn copy<T: Copy>() {}
    copy::<NotIt>();
    assert!(std::mem::size_of::<NotIt>() <= 2);

    let vectors = vectors();
    let (mut keys, mut searched) = (0, 0);
    for v in vectors["refused"].as_array().unwrap() {
        let pasted: Vec<char> = text(v, "text").chars().collect();
        let refusal = secret_from_text(byte(v, "expecting"), text(v, "text")).unwrap_err();
        let said = format!("{refusal} / {refusal:?}");
        for window in pasted.windows(8) {
            let part: String = window.iter().collect();
            assert!(!said.contains(&part), "{}: {said}", text(v, "name"));
            searched += 1;
        }
        if refusal == NotIt::PrivateKey {
            keys += 1;
            assert_eq!(said, "it looks like a private key / PrivateKey");
        }
    }
    assert!(keys >= 12 && searched >= 1500, "{keys} {searched}");
    // All of the text that a refusal does carry: the one byte of its kind.
    assert_eq!(
        format!("{0} / {0:?}", NotIt::Other(0x47)),
        "it is a code of some other kind / Other(71)"
    );
}

#[test]
fn the_table_has_no_byte_twice_and_no_secret_where_a_wallet_has_a_key() {
    let vectors = vectors();
    let listed = vectors["kinds"].as_array().unwrap();
    assert_eq!(listed.len(), KINDS.len());
    assert_eq!(KEYS_FROM, 0x80);
    for (at, kind) in KINDS.iter().enumerate() {
        assert_eq!(
            KINDS.iter().filter(|other| other.byte == kind.byte).count(),
            1,
            "{:#04x} is listed twice",
            kind.byte
        );
        assert_eq!(psibase::secret_text::kind(kind.byte), Some(kind));
        // A wallet's key is 0x80 or above; a secret is below, and not so
        // small that its text is shorter or begins with '1'.
        if kind.key {
            assert!(kind.byte >= 0x80, "{:#04x}", kind.byte);
        } else {
            assert!((0x1e..0x80).contains(&kind.byte), "{:#04x}", kind.byte);
            // And it begins with a character that no key begins with.
            assert!(
                KINDS
                    .iter()
                    .all(|other| !other.key || other.first != kind.first),
                "{:#04x} begins with {} as a key does",
                kind.byte,
                kind.first
            );
            // Every text of it is 51 characters and begins as its line
            // says. (A key's line is held by the independent program's,
            // below: nothing here writes a key to look at.)
            for secret in [[0u8; 32], [0xff; 32], [0x5e; 32]] {
                let written = secret_text(kind.byte, &secret).unwrap();
                assert_eq!(written.len(), TEXT, "{:#04x}", kind.byte);
                assert!(
                    written.starts_with(kind.first),
                    "{:#04x}: {written}",
                    kind.byte
                );
            }
        }
        // And the independent program lists the same, in the same order.
        let line = &listed[at];
        assert_eq!(
            (
                byte(line, "kind"),
                line["key"].as_bool().unwrap(),
                text(line, "first")
            ),
            (kind.byte, kind.key, kind.first.to_string().as_str()),
        );
    }
    assert!(!kind(FAVOR_REQUEST).unwrap().key);
    assert!(kind(WIF_MAINNET).unwrap().key && kind(WIF_TESTNET).unwrap().key);
    assert_eq!(kind(0x47), None);
}

/// Secrets anybody can make again: a chain of SHA-256, with some bytes at
/// the front set to zero in every fourth one.
fn generated(count: usize) -> Vec<[u8; 32]> {
    let mut secret: [u8; 32] = Sha256::digest(b"secret_text and wif").into();
    (0..count)
        .map(|n| {
            secret = Sha256::digest(secret).into();
            let mut one = secret;
            if n % 4 == 0 {
                one[..1 + n % 7].fill(0);
            }
            one
        })
        .collect()
}

/// The two base58s and the two checks are one, shown by what each reader
/// makes of the other writer's text: it gets as far as the FIRST BYTE,
/// which it can only do when the characters, the length and the check all
/// came out as the writer put them in.
#[test]
fn each_reader_gets_to_the_first_byte_of_what_the_other_wrote() {
    // wif.rs's own vectors: every key, with the flag byte or without, is
    // known here for a private key (not "a character is wrong").
    let wif_vectors = file("wif-vectors.json");
    let valid = wif_vectors["valid"].as_array().unwrap();
    let (mut plain, mut flagged) = (0, 0);
    for v in valid {
        if v["compressed"].as_bool().unwrap() {
            flagged += 1;
        } else {
            plain += 1;
        }
        assert_eq!(
            secret_from_text(FAVOR_REQUEST, text(v, "wif")),
            Err(NotIt::PrivateKey),
            "{}",
            text(v, "name")
        );
    }
    assert!(plain >= 4 && flagged >= 4, "{plain} {flagged}");

    // And 400 made here, a quarter with zero bytes at the front.
    let mut compared = 0;
    for secret in generated(400) {
        for network in [WifNetwork::Mainnet, WifNetwork::Testnet] {
            // (wif.rs refuses 0 and what is not below the group's order:
            // none of these is either.)
            for compressed in [false, true] {
                let wif = wif_encode(&secret, compressed, network).unwrap();
                assert_eq!(
                    secret_from_text(FAVOR_REQUEST, &wif),
                    Err(NotIt::PrivateKey)
                );
                compared += 1;
            }
        }
        // What this writes, wif.rs reads as far as the byte, and refuses
        // for it: a secret of Favor's is no key, whatever its bytes. And
        // this reads it back.
        let ours = secret_text(FAVOR_REQUEST, &secret).unwrap();
        assert_eq!(wif_decode(&ours).err(), Some(WifError::BadVersion));
        assert_eq!(secret_from_text(FAVOR_REQUEST, &ours), Ok(secret));
    }
    assert_eq!(compared, 1600);
    assert!(generated(400).iter().filter(|s| s[0] == 0).count() >= 100);
}

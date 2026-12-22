//! 32 secret bytes as text (`psibase::secret_text`), against
//! `libraries/psibase/common/tests/secret-text-vectors.json`. That file is
//! written by `secret-text-vectors.py` beside it, a program that shares no
//! code with the module; this test only READS it.
//!
//! Also here, because both modules are visible only from here: the
//! module's base58 and `wif.rs`'s are held to each other (the module is
//! taken by path by crates that cannot link `psibase`, so it cannot call
//! into `wif.rs` and has its own).
#![cfg(not(target_family = "wasm"))]

use psibase::secret_text::*;
use psibase::{wif_decode, wif_encode, WifNetwork};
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

#[test]
fn valid_vectors_are_written_and_read_back() {
    let vectors = vectors();
    let valid = vectors["valid"].as_array().unwrap();
    assert!(valid.len() >= 8 * KINDS.len());
    for v in valid {
        let name = text(v, "name");
        let kind = byte(v, "kind");
        let secret: [u8; 32] = unhex(text(v, "secret")).try_into().unwrap();
        assert_eq!(secret_text(kind, &secret), text(v, "text"), "{name}");
        assert_eq!(
            secret_from_text(kind, text(v, "text")),
            Ok(secret),
            "{name}"
        );
        assert_eq!(text(v, "text").len(), TEXT, "{name}");
    }
}

#[test]
fn white_space_at_the_ends_is_not_part_of_it() {
    let vectors = vectors();
    let cases = vectors["whitespace"].as_array().unwrap();
    assert!(cases.len() >= 2);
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
        NotIt::Is(kind) => format!("is:{}", kind.byte),
        NotIt::Unknown(byte) => format!("unknown:{byte}"),
    }
}

#[test]
fn what_is_not_the_secret_asked_for_is_refused_and_said_why() {
    let vectors = vectors();
    let refused = vectors["refused"].as_array().unwrap();
    assert!(refused.len() >= 30);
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

#[test]
fn a_private_key_is_said_to_be_one_and_nothing_of_it_is_repeated() {
    let vectors = vectors();
    let mut keys = 0;
    for v in vectors["refused"].as_array().unwrap() {
        let pasted = text(v, "text");
        let Err(NotIt::Is(found)) = secret_from_text(byte(v, "expecting"), pasted) else {
            continue;
        };
        if !found.key {
            continue;
        }
        keys += 1;
        assert_eq!(found.what, "a private key");
        let said = format!("{} / {:?}", NotIt::Is(found), NotIt::Is(found));
        assert!(said.contains("it is a private key"), "{said}");
        // Not the text, and no eight characters in a row of it.
        for at in 0..pasted.len() - 8 {
            assert!(!said.contains(&pasted[at..at + 8]), "{said}");
        }
    }
    assert!(keys >= 8, "{keys}");
}

#[test]
fn the_table_has_no_byte_twice_and_no_secret_where_a_wallet_has_a_key() {
    let vectors = vectors();
    let listed = vectors["kinds"].as_array().unwrap();
    assert_eq!(listed.len(), KINDS.len());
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
        }
        // Every text of a kind is 51 characters and begins as its line says.
        for secret in [[0u8; 32], [0xff; 32], [0x5e; 32]] {
            let written = secret_text(kind.byte, &secret);
            assert_eq!(written.len(), TEXT, "{:#04x}", kind.byte);
            assert!(
                written.starts_with(kind.first),
                "{:#04x}: {written}",
                kind.byte
            );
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

#[test]
fn this_base58_and_the_wallet_import_formats_are_one() {
    // wif.rs's own vectors: a key for the uncompressed public key IS this
    // form with the network's byte; one with the flag byte is known here
    // for a private key.
    let wif_vectors = file("wif-vectors.json");
    let valid = wif_vectors["valid"].as_array().unwrap();
    let (mut plain, mut flagged) = (0, 0);
    for v in valid {
        let name = text(v, "name");
        let secret: [u8; 32] = unhex(text(v, "secret")).try_into().unwrap();
        let network = match text(v, "network") {
            "mainnet" => WifNetwork::Mainnet,
            _ => WifNetwork::Testnet,
        };
        if v["compressed"].as_bool().unwrap() {
            flagged += 1;
            assert_eq!(
                secret_from_text(FAVOR_REQUEST, text(v, "wif")),
                Err(NotIt::Is(kind(network as u8).unwrap())),
                "{name}"
            );
        } else {
            plain += 1;
            assert_eq!(
                secret_text(network as u8, &secret),
                text(v, "wif"),
                "{name}"
            );
            assert_eq!(
                secret_from_text(network as u8, text(v, "wif")),
                Ok(secret),
                "{name}"
            );
        }
    }
    assert!(plain >= 4 && flagged >= 4, "{plain} {flagged}");

    // And 400 made here, a quarter with zero bytes at the front: the two
    // encoders write the same text, and each reads the other's.
    let mut compared = 0;
    for secret in generated(400) {
        for network in [WifNetwork::Mainnet, WifNetwork::Testnet] {
            // (wif.rs refuses 0 and what is not below the group's order:
            // none of these is either.)
            let wif = wif_encode(&secret, false, network).unwrap();
            let ours = secret_text(network as u8, &secret);
            assert_eq!(ours, wif);
            assert_eq!(wif_decode(&ours).unwrap().secret, secret);
            assert_eq!(secret_from_text(network as u8, &wif), Ok(secret));
            // With the flag byte, which only wif.rs writes: known for a key.
            let flagged = wif_encode(&secret, true, network).unwrap();
            assert_eq!(
                secret_from_text(FAVOR_REQUEST, &flagged),
                Err(NotIt::Is(kind(network as u8).unwrap()))
            );
            compared += 1;
        }
        // A secret of Favor's is no key to wif.rs, whatever its bytes.
        assert!(wif_decode(&secret_text(FAVOR_REQUEST, &secret)).is_err());
    }
    assert_eq!(compared, 800);
    assert!(generated(400).iter().filter(|s| s[0] == 0).count() >= 100);
}

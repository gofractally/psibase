//! THE READER OF A PUBLIC KEY A PERSON HANDS OVER
//! (`auth_sig_client_plugin::key`): the text `psicl key public` prints, and
//! the kind of key its bytes are.
//!
//! The plugin has no chain crate and no curve library in it, so it reads a
//! key by its bytes alone: a SubjectPublicKeyInfo of a P-256 or a secp256k1
//! key is one of two fixed beginnings and then the point, whole (65 bytes)
//! or short (33). Held here:
//! - WHICH BYTES ARE A KEY of which kind: the four exact lengths, every
//!   byte before the point, the point's first byte; and what is none (a
//!   key of another kind, a byte too few or too many);
//! - WHICH TEXT IS A KEY: the PEM block, whatever white space is around it
//!   and inside it, and the text the chain's libraries write for a key
//!   (libraries/psibase/common/tests/rust-twins.json); what is no such
//!   block, and a block whose inside is no base64, are told apart;
//! - WHEN TWO KEYS ARE THE SAME KEY: the same point of the same curve,
//!   whether each is written whole or short.
//!
//! The keys are written here by their layout (`common::spki`), on the base
//! points of the two curves: nothing of the reader makes them.

mod common;

use auth_sig_client_plugin::key::{self, KeyType, NoKey};
use common::{
    pem, short, short_of_the_other, spki, text, unhex, whole, K1, K1_G, P256, P256_G, P384,
};
use serde_json::Value;

/// An Ed25519 key's SubjectPublicKeyInfo (RFC 8410): another kind of key,
/// well formed.
fn ed25519() -> Vec<u8> {
    let mut der = unhex("302a300506032b6570032100");
    der.extend([7; 32]);
    der
}

/// The four forms an account's key has: the bytes, the kind, how many
/// bytes the point is.
fn the_four() -> [(Vec<u8>, KeyType, usize); 4] {
    [
        (spki(&P256, &whole(P256_G)), KeyType::P256, 65),
        (spki(&P256, &short(P256_G)), KeyType::P256, 33),
        (spki(&K1, &whole(K1_G)), KeyType::Secp256k1, 65),
        (spki(&K1, &short(K1_G)), KeyType::Secp256k1, 33),
    ]
}

/// THE FAULTS THIS CATCHES: a key of one curve taken for the other's (the
/// chain then stores it with the wrong checker, or refuses it); bytes that
/// are no key of the two kinds sent to the chain as one (a P-384 key, an
/// Ed25519 key, a key cut short, a key with something after it, a point in
/// a form no checker takes); a good key refused.
#[test]
fn a_keys_kind_is_told_by_its_bytes_at_their_exact_lengths() {
    let lengths: Vec<usize> = the_four().iter().map(|(der, _, _)| der.len()).collect();
    assert_eq!(lengths, [91, 59, 88, 56]);

    for (der, kind, point) in the_four() {
        assert_eq!(key::key_type(&der), Some(kind), "{der:02x?}");
        // A byte too few, a byte too many.
        assert_eq!(key::key_type(&der[..der.len() - 1]), None);
        let mut longer = der.clone();
        longer.push(0);
        assert_eq!(key::key_type(&longer), None);
        // Every byte before the point is fixed: the two lengths, the
        // curve's name, the count of unused bits.
        let head = der.len() - point;
        for at in 0..head {
            let mut other = der.clone();
            other[at] ^= 1;
            assert_eq!(key::key_type(&other), None, "byte {at} of {der:02x?}");
        }
        // The point's first byte says its form, and the form has its
        // length: 04 whole; 02 or 03 short. Nothing else is a point a
        // checker takes (06 and 07, the mixed form, among them).
        for first in 0..=255u8 {
            let mut other = der.clone();
            other[head] = first;
            let good = match point {
                65 => first == 0x04,
                _ => first == 0x02 || first == 0x03,
            };
            assert_eq!(
                key::key_type(&other),
                good.then_some(kind),
                "a point of {point} bytes that begins {first:02x}"
            );
        }
    }

    // Keys of other kinds, each well formed; and nothing at all.
    for other in [
        spki(&P384, &[vec![0x04], vec![9; 96]].concat()),
        spki(&P384, &[vec![0x02], vec![9; 48]].concat()),
        ed25519(),
        Vec::new(),
        vec![0x30, 0x00],
    ] {
        assert_eq!(key::key_type(&other), None, "{other:02x?}");
    }
}

/// THE FAULTS THIS CATCHES: a key refused because of how it was pasted
/// (on one line; with the line ends of another system; indented; with a
/// line break in another place than the printer put it), or read as other
/// bytes than it says; a text read otherwise than the chain's libraries
/// write it.
#[test]
fn a_keys_text_is_the_pem_block_whatever_white_space_is_around_and_inside() {
    let der = spki(&P256, &whole(P256_G));
    let printed = pem(&der);
    // (What is pasted here is what a person has: the two frame lines and
    // base64 in lines of 64.)
    let lines: Vec<&str> = printed.lines().collect();
    assert_eq!(lines.first(), Some(&"-----BEGIN PUBLIC KEY-----"));
    assert_eq!(lines.last(), Some(&"-----END PUBLIC KEY-----"));
    assert_eq!(lines[1].len(), 64);
    let body: String = lines[1..lines.len() - 1].concat();
    let spread: String = body.chars().flat_map(|c| [c, ' ', '\n']).collect();

    for said in [
        printed.clone(),
        printed.trim_end().to_string(),
        printed.replace('\n', "\r\n"),
        printed.replace('\n', " "),
        printed.replace('\n', ""),
        printed.replace('\n', "\n\t  "),
        format!("\n \t{printed}\n\n"),
        format!("-----BEGIN PUBLIC KEY-----{spread}-----END PUBLIC KEY-----"),
    ] {
        let read = key::of_pem(&said).unwrap_or_else(|why| panic!("{why:?}: {said:?}"));
        assert_eq!(read.spki(), der, "{said:?}");
        assert_eq!(read.kind(), KeyType::P256);
    }
    let other = spki(&K1, &short(K1_G));
    let read = key::of_pem(&pem(&other)).unwrap();
    assert_eq!((read.spki(), read.kind()), (&other[..], KeyType::Secp256k1));

    // The pair both of the chain's libraries are held to: the text of a
    // key, and its bytes.
    let twins: Value = serde_json::from_str(
        &std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../../libraries/psibase/common/tests/rust-twins.json"
        ))
        .expect("the twins file"),
    )
    .expect("JSON");
    let keys: Vec<&Value> = twins["vectors"]
        .as_array()
        .expect("`vectors`")
        .iter()
        .filter(|vector| vector["type"] == "SubjectPublicKeyInfo")
        .collect();
    assert!(!keys.is_empty());
    for vector in keys {
        let said: String = serde_json::from_str(text(vector, "ijson")).expect("JSON text");
        assert_eq!(
            key::of_pem(&said).expect("a key").spki(),
            unhex(text(vector, "pssz"))
        );
    }
}

/// THE FAULTS THIS CATCHES: something that is no public key's text sent to
/// the chain as a key, or all of it refused in one sentence that does not
/// say what is wrong: a private key's block is told as "no public key's
/// text", a block with a typing fault inside as "not base64", a key of
/// another kind as that.
#[test]
fn what_is_no_keys_text_is_told_apart_by_what_is_wrong_with_it() {
    let der = spki(&P256, &whole(P256_G));
    let printed = pem(&der);
    let body: String = printed
        .lines()
        .filter(|line| !line.starts_with("-----"))
        .collect();
    let framed =
        |inside: &str| format!("-----BEGIN PUBLIC KEY-----\n{inside}\n-----END PUBLIC KEY-----\n");
    assert_eq!(key::of_pem(&framed(&body)).unwrap().spki(), der);
    // (The base64 of the 91 bytes ends in one character of two bits and
    // two of padding.)
    assert!(body.starts_with('M') && body.ends_with("9Q=="), "{body}");
    let cut = |by: usize| &body[..body.len() - by];

    // NO SUCH BLOCK.
    for said in [
        String::new(),
        "   \n".to_string(),
        // (the base64 alone; the bytes in hex; a name)
        body.clone(),
        der.iter().map(|b| format!("{b:02x}")).collect(),
        "alice".to_string(),
        // (another block)
        printed.replace("PUBLIC", "PRIVATE"),
        printed.replace("PUBLIC KEY", "EC PUBLIC KEY"),
        printed.replace("PUBLIC KEY", "CERTIFICATE"),
        // (half a block; a block with something before it or after it)
        printed.replace("-----END PUBLIC KEY-----", ""),
        printed.replace("-----BEGIN PUBLIC KEY-----", ""),
        format!("key: {printed}"),
        format!("{printed}and more"),
        // (the frame in other letters)
        printed.to_lowercase(),
        printed.replace("-----BEGIN", "----BEGIN"),
    ] {
        assert_eq!(key::of_pem(&said).err(), Some(NoKey::NoBlock), "{said:?}");
    }

    // A BLOCK WHOSE INSIDE IS NO BASE64: a character base64 does not have
    // (also the two of the other alphabet), a character missing, padding
    // where none belongs, a last character with bits that no byte takes,
    // two blocks one after the other.
    for said in [
        framed(&body.replacen('M', "!", 1)),
        framed(&body.replacen('M', "-", 1)),
        framed(&body.replacen('M', "_", 1)),
        framed(&body[1..]),
        framed(&format!("{body}=")),
        framed(&format!("={body}")),
        framed(&format!("{}=A", cut(2))),
        framed(&format!("{}R==", cut(3))),
        format!("{printed}{printed}"),
    ] {
        assert_eq!(key::of_pem(&said).err(), Some(NoKey::NotBase64), "{said:?}");
    }

    // BASE64 OF WHAT IS NO KEY OF THE TWO KINDS: another kind of key, a
    // key cut short, a key with a byte after it, a few bytes, none.
    let mut longer = der.clone();
    longer.push(0);
    for bytes in [
        spki(&P384, &[vec![0x04], vec![9; 96]].concat()),
        ed25519(),
        der[..der.len() - 1].to_vec(),
        longer,
        b"foobar".to_vec(),
        Vec::new(),
    ] {
        assert_eq!(
            key::of_pem(&pem(&bytes)).err(),
            Some(NoKey::OtherKind),
            "{bytes:02x?}"
        );
    }
}

/// THE FAULTS THIS CATCHES: one key taken for two because it was written
/// in two ways (the same point whole and short: the same key, other
/// bytes); two keys taken for one because they share most of their bytes
/// (a point and its negative have the same X; the two curves' base points
/// are other keys whatever their bytes).
#[test]
fn two_keys_are_the_same_key_where_they_are_the_same_point_however_it_is_written() {
    let read = |der: Vec<u8>| key::of_pem(&pem(&der)).expect("a key");
    for (algorithm, point) in [(&P256[..], P256_G), (&K1[..], K1_G)] {
        let as_whole = read(spki(algorithm, &whole(point)));
        let as_short = read(spki(algorithm, &short(point)));
        let other = read(spki(algorithm, &short_of_the_other(point)));
        assert!(as_whole.same_key(&as_whole) && as_short.same_key(&as_short));
        assert!(as_whole.same_key(&as_short) && as_short.same_key(&as_whole));
        assert!(!other.same_key(&as_whole) && !as_whole.same_key(&other));
        assert!(!other.same_key(&as_short) && !as_short.same_key(&other));
    }
    // The same X and Y under the other curve's name: another key.
    let p256 = read(spki(&P256, &whole(P256_G)));
    let k1 = read(spki(&K1, &whole(P256_G)));
    assert!(!p256.same_key(&k1) && !k1.same_key(&p256));
}

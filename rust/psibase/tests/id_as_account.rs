//! WHAT A CODE ID IS WHEN IT IS READ AS AN ACCOUNT'S NUMBER
//! (doc/consensus/claims-build.md, 3.3, "It is NOT safe in a mixed state";
//! gofractally/psibase#3275).
//!
//! A claim's 8 bytes WERE the id of code, while a claim named its code by
//! an id: the first 8 bytes of the SHA-256 of the stored code. (A claim
//! names its code by all 32 bytes now, and the table that bound ids is
//! gone; the id, `code_id`, stays in the library until its last callers
//! are turned, and this test with it.)
//! A reader that still took the 8 bytes for an account's number asked
//! whatever account has that number. This test says, from the
//! name coding (`psibase_names`) and the rule of the accounts service
//! (`create_account`: the registrant gives a NAME whose number is the
//! account's primary; a subaccount is made by its primary alone), who can
//! make an account whose number is a given id:
//!
//! - a primary that HAS A SPELLING (a short name's arithmetic code): whoever
//!   sends `newNamed` with that spelling, where the spelling is a name the
//!   service gives out (8 characters or more, not `x-`);
//! - a primary that is a LONG NAME'S HASH: whoever finds a name whose
//!   XXH64, cut to the payload's bits, is that number. XXH64 is no
//!   cryptographic hash;
//! - a primary that is NEITHER (an arithmetic code no spelling has): nobody;
//! - a number with a low byte that is not zero is a SUBACCOUNT: its
//!   primary's holder makes it, so it is as reachable as its primary.
//!
//! So no reader may lean on "nobody has that number": for most ids
//! somebody can have it, at a cost the name coding was never meant to set.
#![cfg(not(target_family = "wasm"))]

use psibase::{code_id, is_account_name, sha256, AccountNumber};

/// What the primary of a number is, by the name coding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Primary {
    /// The null account: no name.
    Null,
    /// It has a spelling of this many characters; `given_out`: the
    /// accounts service lets any sender register it (8 or more, not `x-`).
    Spelled { len: usize, given_out: bool },
    /// The hash of a long name: registered by whoever has a name that
    /// hashes to it.
    Hashed,
    /// An arithmetic code that no spelling has: no name gives this number.
    NoName,
}

fn primary_of(number: u64) -> Primary {
    let base = AccountNumber::new(number).base();
    if base.value == 0 {
        return Primary::Null;
    }
    let text = base.to_string();
    if text.starts_with('#') {
        return if base.is_hashed() {
            Primary::Hashed
        } else {
            Primary::NoName
        };
    }
    // The spelling reads back to the number, and is a name as the accounts
    // service checks one.
    assert_eq!(AccountNumber::from_exact(&text).ok(), Some(base), "{text}");
    assert!(is_account_name(&text), "{text}");
    Primary::Spelled {
        len: text.len(),
        given_out: text.len() >= 8 && !text.starts_with("x-"),
    }
}

fn number_of(id: [u8; 8]) -> u64 {
    u64::from_le_bytes(id)
}

#[test]
fn most_ids_are_the_number_of_an_account_somebody_can_make() {
    // A million ids as a hash gives them: the first 8 bytes of the SHA-256
    // of a counter.
    const IDS: u32 = 1_000_000;
    let (mut null, mut spelled, mut given_out, mut hashed, mut no_name, mut sub) =
        (0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
    for counter in 0..IDS {
        let hash = sha256(&counter.to_le_bytes());
        let number = number_of(code_id(&hash));
        if AccountNumber::new(number).is_subaccount() {
            sub += 1;
        }
        match primary_of(number) {
            Primary::Null => null += 1,
            Primary::Spelled { given_out: out, .. } => {
                spelled += 1;
                given_out += u32::from(out);
            }
            Primary::Hashed => hashed += 1,
            Primary::NoName => no_name += 1,
        }
    }
    println!(
        "of {IDS} ids: a long name's hash {hashed}; a spelling {spelled} (given out to any \
         sender {given_out}); no name at all {no_name}; null {null}; with a low byte that is \
         not zero (a subaccount of its primary) {sub}"
    );
    assert_eq!(null + spelled + hashed + no_name, IDS);
    // What the rules text says of these numbers, held loosely (seen: 500,542
    // a long name's hash; 4,250 a spelling, 4,249 of them given out to any
    // sender; 495,208 no name; 996,145 with a low byte that is not zero):
    // about half of all ids are a long name's hash, some thousands in a
    // million are a name any sender can register as it is, and almost every
    // id is a subaccount's number.
    assert!((450_000..550_000).contains(&hashed), "{hashed}");
    assert!((2_000..9_000).contains(&given_out), "{given_out}");
    assert!((990_000..999_000).contains(&sub), "{sub}");
}

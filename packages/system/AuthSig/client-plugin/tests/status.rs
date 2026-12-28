//! What a screen is told of an account's record: the plugin's mapping from
//! the record as the key service answers it (`Record`: plain members, a
//! key's checker as its 32 bytes) and the node's list of checkers (which
//! account holds which code now) to `Status`.
//!
//! Nothing here asks anything. The read of the record and the read of the
//! list are each one function of the plugin (`src/lib.rs`), and each is
//! played against a host: the first (`read_records`) in `tests/record.rs`,
//! the second (`current_checkers`) in `tests/checkers.rs`.

use auth_sig_client_plugin::{
    checker_account, ending, is_account, key_info, status_about, status_of, Checker, PendingChange,
    Record, StoredKey,
};
use psibase_client_plugin::AccountNumber;

fn number(name: &str) -> u64 {
    AccountNumber::from_text(name).unwrap().value
}

/// The hash of the code `verify-k1` holds now, in these tests.
const K1_NOW: [u8; 32] = [
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26,
    27, 28, 29, 30, 31, 32,
];
/// The hash of code that `verify-r1` and `verify-br1` both hold now. IT BEGINS AS THE ONE ABOVE, for
/// its first 8 bytes, and ends otherwise: one hash is told from another by all 32 bytes.
const R1_NOW: [u8; 32] = [
    1, 2, 3, 4, 5, 6, 7, 8, 9, 9, 9, 9, 0, 0, 0, 1, 9, 9, 9, 9, 0, 0, 0, 2, 9, 9, 9, 9, 0, 0, 0, 3,
];
/// The hash of code a key was once stored with and no checker account holds any more.
const HELD_BY_NOBODY: [u8; 32] = [
    0x8f, 0x11, 0xc0, 0x00, 0xff, 0x01, 0x7a, 0x3d, 0x52, 0xe9, 0x06, 0xb4, 0x1c, 0x77, 0xd8, 0x20,
    0x93, 0x4a, 0x65, 0x0e, 0xf1, 0x38, 0xac, 0x5b, 0x07, 0xc2, 0x19, 0x6d, 0xe4, 0x80, 0x3f, 0xb6,
];

/// The node's list of checkers, as the library's reader hands it on: each an account's number and the
/// hash of the code it holds now.
fn checkers() -> Vec<Checker> {
    [
        ("verify-k1", K1_NOW),
        ("verify-r1", R1_NOW),
        ("verify-br1", R1_NOW),
    ]
    .into_iter()
    .map(|(account, code_hash)| Checker {
        account: number(account),
        code_hash,
    })
    .collect()
}

const OWNER_PEM: &str = "-----BEGIN PUBLIC KEY-----\nMFYwEAYHKoZIzj0CAQYFK4EEAAoDQgAEHfCglbuqz6n+ysTLRhqIf3+BziueBbJ+\nN42UDhwqRzhXtm4RoiQRfRUA9brlNtpV29V53XxiR3VVikX0Ii0D2g==\n-----END PUBLIC KEY-----\n";
const ACTIVE_PEM: &str = "-----BEGIN PUBLIC KEY-----\nMFYwEAYHKoZIzj0CAQYFK4EEAAoDQgAEcRIPt9Qp7w8yq2mP0XhLk3mD0e1aJ9c1\nQ0aBqk3n7m5l9w2r8t6y4u1i3o5p7a9s2d4f6g8h0j1k3l5z7xTGYg6sw==\n-----END PUBLIC KEY-----\n";

/// The record of an account in use: its owner key under the code `verify-k1` holds now, its sign-in
/// key under code that no checker account holds any more.
fn alice() -> Record {
    Record {
        account: "alice".into(),
        state: "normal".into(),
        state_until: None,
        owner: StoredKey {
            key: OWNER_PEM.into(),
            checker: K1_NOW,
            seq: 3,
        },
        active: StoredKey {
            key: ACTIVE_PEM.into(),
            checker: HELD_BY_NOBODY,
            seq: 7,
        },
        partner: Some("bob".into()),
        pause_seconds: 86400,
        freeze_seconds: 604800,
        pending: None,
        recovery_requests: 0,
    }
}

/// THE FAULT THIS CATCHES: a key told with the other key's checker, number or ending, or its checker
/// told as anything but the 32 bytes of the record.
#[test]
fn an_account_is_told_as_its_record_has_it() {
    let s = status_about("alice", Some(&alice()), &checkers()).unwrap();
    assert!(s.found);
    assert_eq!(
        (s.account.as_str(), s.state.as_str(), s.until.as_str()),
        ("alice", "normal", "")
    );
    assert_eq!(s.partner, "bob");
    assert_eq!((s.pause_seconds, s.freeze_seconds), (86400, 604800));
    // The sign-in key is the ACTIVE key and the owner key the owner's: each with its own checker (the
    // record's 32 bytes, as bytes), its own number and its own ending.
    assert_eq!(
        (
            s.sign_in.checker.as_slice(),
            s.sign_in.sequence,
            s.sign_in.ending.as_str()
        ),
        (&HELD_BY_NOBODY[..], 7, "xTGYg6sw")
    );
    assert_eq!(
        (
            s.owner.checker.as_slice(),
            s.owner.sequence,
            s.owner.ending.as_str()
        ),
        (&K1_NOW[..], 3, "X0Ii0D2g")
    );
    assert_eq!(s.pending, None);
    // How many sets of new keys wait was read with the record: none, which is told as the number 0
    // and not as nothing.
    assert_eq!(s.recovery_requests, Some(0));
}

/// THE FAULT THIS CATCHES: a key's checker shown under a name that the node's list does not give for
/// its hash. The name is that of the entry whose hash is the key's checker, WHOLE, and of nothing
/// else: not of an entry whose hash only begins alike (here `verify-k1`'s and `verify-r1`'s have their
/// first 8 bytes in common), not of the first entry, and none where no entry has the hash (the key is
/// checked by code no checker account holds any more).
#[test]
fn a_keys_checker_is_named_by_the_account_that_holds_its_code_now() {
    let list = checkers();
    assert_eq!(checker_account(&list, &K1_NOW), Some(number("verify-k1")));
    // Two accounts hold the same code: the first of the list, which is in the order of the table of verifiers.
    assert_eq!(checker_account(&list, &R1_NOW), Some(number("verify-r1")));
    assert_eq!(checker_account(&list, &HELD_BY_NOBODY), None);
    assert_eq!(K1_NOW[..8], R1_NOW[..8]);
    assert_eq!(checker_account(&[], &K1_NOW), None);

    // As a screen is told a key: the name beside the 32 bytes, which stay what the record has.
    let key = |checker: [u8; 32]| StoredKey {
        key: OWNER_PEM.into(),
        checker,
        seq: 1,
    };
    let told = |checker: [u8; 32]| {
        let info = key_info(&key(checker), &list);
        assert_eq!(info.checker, checker, "the 32 bytes of the record");
        info.checker_account
    };
    assert_eq!(told(K1_NOW), "verify-k1");
    assert_eq!(told(R1_NOW), "verify-r1");
    assert_eq!(told(HELD_BY_NOBODY), "");
    // An account's number is no hash: 32 bytes that begin with it name nobody.
    let mut begins_with_the_number = [0u8; 32];
    begins_with_the_number[..8].copy_from_slice(&number("verify-k1").to_le_bytes());
    assert_eq!(told(begins_with_the_number), "");

    // And of a whole record: each key under its own checker's name.
    let s = status_about("alice", Some(&alice()), &list).unwrap();
    assert_eq!(
        (
            s.owner.checker_account.as_str(),
            s.sign_in.checker_account.as_str()
        ),
        ("verify-k1", "")
    );
}

/// THE FAULT THIS CATCHES: another account's record shown under the name that was asked, or "no
/// record" said as anything else.
#[test]
fn no_record_is_said_and_another_accounts_record_is_refused() {
    let none = status_about("alice", None, &checkers()).unwrap();
    assert!(!none.found);
    assert_eq!(none.account, "alice");
    // Nothing else is said of an account with no record: no key, no checker.
    assert_eq!(
        (none.sign_in.checker.len(), none.owner.checker.len()),
        (0, 0)
    );
    // The record names who it is about: one about somebody else is never shown under this account's name.
    let said = status_about("mallory", Some(&alice()), &checkers())
        .err()
        .map(|e| e.text().to_string());
    assert_eq!(
        said.as_deref(),
        Some("the account service's answer: not the account that was asked about")
    );
}

/// The record of carol, who asked for another partner and is paused: what waits on her partner, bob.
fn carol() -> Record {
    let key = |pem: &str| StoredKey {
        key: format!("-----BEGIN PUBLIC KEY-----\n{pem}\n-----END PUBLIC KEY-----\n"),
        checker: K1_NOW,
        seq: 0,
    };
    Record {
        account: "carol".into(),
        state: "paused".into(),
        state_until: Some("2026-12-15T01:03:00Z".into()),
        owner: key("AAAA"),
        active: key("BBBB"),
        partner: Some("bob".into()),
        pause_seconds: 86400,
        freeze_seconds: 604800,
        pending: Some(PendingChange {
            kind: "partner".into(),
            partner: Some("dave".into()),
            pause_seconds: None,
            freeze_seconds: None,
            requested: "2026-12-14T01:03:00Z".into(),
        }),
        recovery_requests: 0,
    }
}

/// THE FAULT THIS CATCHES: what is pending told with the record's own partner or waits in place of
/// the ones that were asked for.
#[test]
fn what_waits_on_a_partner_is_told_with_what_is_pending() {
    let carol = status_of(&carol(), &checkers()).unwrap();
    assert_eq!(
        (
            carol.account.as_str(),
            carol.state.as_str(),
            carol.until.as_str(),
            carol.partner.as_str()
        ),
        ("carol", "paused", "2026-12-15T01:03:00Z", "bob")
    );
    let pending = carol.pending.as_ref().unwrap();
    assert_eq!(
        (
            pending.kind.as_str(),
            pending.partner.as_str(),
            pending.requested.as_str()
        ),
        ("partner", "dave", "2026-12-14T01:03:00Z")
    );
    // No waits were asked for: none are said, not the record's own.
    assert_eq!((pending.pause_seconds, pending.freeze_seconds), (0, 0));
    assert_eq!((carol.pause_seconds, carol.freeze_seconds), (86400, 604800));
}

/// THE FAULT THIS CATCHES: a record in a state the screens have no words for, shown as if it were one
/// of the three.
#[test]
fn a_records_state_is_one_of_three_in_whatever_letters() {
    for (written, said) in [
        ("Normal", "normal"),
        ("PAUSED", "paused"),
        ("frozen", "frozen"),
    ] {
        let mut record = alice();
        record.state = written.into();
        assert_eq!(status_of(&record, &checkers()).unwrap().state, said);
    }
    for other in ["", "closed", "normal "] {
        let mut record = alice();
        record.state = other.into();
        let said = status_of(&record, &checkers())
            .err()
            .map(|e| e.text().to_string());
        assert_eq!(
            said.as_deref(),
            Some("the account service's answer: a state that is none of normal, paused, frozen"),
            "{other:?}"
        );
    }
}

/// THE FAULT THIS CATCHES: something that is no account's name asked about. (The last: 25 characters,
/// one more than a name may have.)
#[test]
fn what_is_no_account_name_is_not_asked_about() {
    for name in [
        "alice",
        "a",
        "acme-llc",
        "abc123",
        "aaaaaaaaaaaaaaaaaaaaaaaa",
    ] {
        assert!(is_account(name), "{name:?} is an account name");
    }
    for bad in [
        "",
        "Alice",
        "a\") { x }",
        "a b",
        "aaaaaaaaaaaaaaaaaaaaaaaaa",
    ] {
        assert!(!is_account(bad), "{bad:?} would be asked about");
    }
}

#[test]
fn a_keys_ending_is_of_its_body_alone() {
    assert_eq!(
        ending("-----BEGIN PUBLIC KEY-----\nABCDEFGH\nIJKLMNOP==\n-----END PUBLIC KEY-----\n"),
        "IJKLMNOP"
    );
    assert_eq!(
        ending("-----BEGIN PUBLIC KEY-----\nAB\n-----END PUBLIC KEY-----\n"),
        "AB"
    );
}

// ------------------------------ an account whose name does not fit its number
//
// gofractally/psibase#2718 item 9. An account is a NUMBER. A name that does
// not fit the number is hashed: the number's own text is `#` and 13
// characters, and is never the name. The status is asked by the NAME (who is
// signed in, or a name a person typed); auth-sig's query service says the
// record's account as the text of its NUMBER. Whether the record is of the
// account that was asked is therefore said by comparing numbers.

/// The names of issue 2718's rule: one that is hashed, one that reads back.
const HASHED: &str = "tkbznonku";
const READABLE: &str = "tkaghnhqw";
/// Another account whose name is hashed.
const OTHER_HASHED: &str = "mhcfhrdpw";

/// An account as the query service says it: the text of its number.
fn written(name: &str) -> String {
    AccountNumber::from_text(name).unwrap().text()
}

/// `alice`'s record, as `name`'s.
fn record_of(name: &str) -> Record {
    Record {
        account: written(name),
        ..alice()
    }
}

/// THE FAULT THIS CATCHES (`status_about`): the record's account, the text
/// of the record's number, compared with the name that was asked. For an
/// account whose name is hashed the two are different texts of one
/// account, so its own status (Sign-in & security: its keys, its partner,
/// whether it is paused) was refused: "not the account that was asked
/// about".
#[test]
fn the_status_of_an_account_is_told_whether_or_not_its_name_is_hashed() {
    assert!(written(HASHED).starts_with('#') && written(OTHER_HASHED).starts_with('#'));
    assert_eq!(written(READABLE), READABLE);
    for name in [READABLE, HASHED] {
        let s = status_about(name, Some(&record_of(name)), &checkers())
            .unwrap_or_else(|e| panic!("{name}, written {}: {}", written(name), e.text()));
        assert!(s.found);
        // Said under the name it was asked by, as "no record" is.
        assert_eq!(s.account, name);
        assert_eq!(
            (s.state.as_str(), s.partner.as_str(), s.sign_in.sequence),
            ("normal", "bob", 7)
        );
        let none = status_about(name, None, &checkers()).unwrap();
        assert!(!none.found);
        assert_eq!(none.account, name);
        // Another account's record is never shown under this one's name,
        // hashed or not.
        for other in [OTHER_HASHED, "alice"] {
            assert!(
                status_about(name, Some(&record_of(other)), &checkers()).is_err(),
                "{other}'s record under {name}"
            );
        }
    }
}

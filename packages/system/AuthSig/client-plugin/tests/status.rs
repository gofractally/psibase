//! The plugin's one block of query text and answer parsing, held to
//! answers as auth-sig's query service writes them (`ANSWER`, `PAUSED`:
//! taken from a chain, the names changed).

use auth_sig_client_plugin::{ending, partner_query, read_partner_page, read_status, status_query};

/// `account(name: "alice")` of an account in use.
const ANSWER: &str = r#"{"data":{"account":{"account":"alice","state":"normal","stateUntil":null,"partner":"bob","pauseSeconds":86400,"freezeSeconds":604800,"owner":{"key":"-----BEGIN PUBLIC KEY-----\nMFYwEAYHKoZIzj0CAQYFK4EEAAoDQgAEHfCglbuqz6n+ysTLRhqIf3+BziueBbJ+\nN42UDhwqRzhXtm4RoiQRfRUA9brlNtpV29V53XxiR3VVikX0Ii0D2g==\n-----END PUBLIC KEY-----\n","verifier":"verify-k1","seq":3},"active":{"key":"-----BEGIN PUBLIC KEY-----\nMFYwEAYHKoZIzj0CAQYFK4EEAAoDQgAEcRIPt9Qp7w8yq2mP0XhLk3mD0e1aJ9c1\nQ0aBqk3n7m5l9w2r8t6y4u1i3o5p7a9s2d4f6g8h0j1k3l5z7xTGYg6sw==\n-----END PUBLIC KEY-----\n","verifier":"verify-sig","seq":"7"},"pending":null,"recoveryRequests":[]}}}"#;

/// One page of `requestsForPartner(partner: "bob")`: carol asked for another partner and is paused.
const PAUSED: &str = r#"{"data":{"requestsForPartner":{"pageInfo":{"hasNextPage":false,"endCursor":"0a"},"edges":[{"node":{"account":"carol","state":"paused","stateUntil":"2026-12-15T01:03:00Z","partner":"bob","pauseSeconds":86400,"freezeSeconds":604800,"owner":{"key":"-----BEGIN PUBLIC KEY-----\nAAAA\n-----END PUBLIC KEY-----\n","verifier":"verify-k1","seq":0},"active":{"key":"-----BEGIN PUBLIC KEY-----\nBBBB\n-----END PUBLIC KEY-----\n","verifier":"verify-k1","seq":0},"pending":{"kind":"partner","partner":"dave","pauseSeconds":null,"freezeSeconds":null,"requested":"2026-12-14T01:03:00Z"},"recoveryRequests":[]}}]}}}"#;

#[test]
fn an_account_is_read_as_the_chain_has_it() {
    let s = read_status("alice", ANSWER).unwrap();
    assert!(s.found);
    assert_eq!(
        (s.account.as_str(), s.state.as_str(), s.until.as_str()),
        ("alice", "normal", "")
    );
    assert_eq!(s.partner, "bob");
    assert_eq!((s.pause_seconds, s.freeze_seconds), (86400, 604800));
    // The sign-in key is the ACTIVE key and the owner key the owner's: each with its own verifier and number
    // (a number comes as a number or as text).
    assert_eq!(
        (
            s.sign_in.verifier.as_str(),
            s.sign_in.sequence,
            s.sign_in.ending.as_str()
        ),
        ("verify-sig", 7, "xTGYg6sw")
    );
    assert_eq!(
        (
            s.owner.verifier.as_str(),
            s.owner.sequence,
            s.owner.ending.as_str()
        ),
        ("verify-k1", 3, "X0Ii0D2g")
    );
    assert_eq!(s.pending, None);
    assert_eq!(s.recovery_requests, 0);
}

#[test]
fn no_record_is_said_and_another_accounts_record_is_refused() {
    let none = read_status("alice", r#"{"data":{"account":null}}"#).unwrap();
    assert!(!none.found);
    assert_eq!(none.account, "alice");
    // The answer names who it is about: one about somebody else is never shown under this account's name.
    assert!(read_status("mallory", ANSWER).is_err());
    // A refusal is a refusal, not "no record".
    assert!(read_status(
        "alice",
        r#"{"errors":[{"message":"permission denied: no"}]}"#
    )
    .is_err());
    assert!(read_status("alice", "<html>").is_err());
}

#[test]
fn what_waits_on_a_partner_is_read_with_what_is_pending() {
    let (rows, next) = read_partner_page("requestsForPartner", PAUSED).unwrap();
    assert_eq!(next, None);
    assert_eq!(rows.len(), 1);
    let carol = &rows[0];
    assert_eq!(
        (
            carol.account.as_str(),
            carol.state.as_str(),
            carol.until.as_str()
        ),
        ("carol", "paused", "2026-12-15T01:03:00Z")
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
    assert_eq!((pending.pause_seconds, pending.freeze_seconds), (0, 0));
    // A page that says there is more gives the place to go on from.
    let more = PAUSED.replace(r#""hasNextPage":false"#, r#""hasNextPage":true"#);
    assert_eq!(
        read_partner_page("requestsForPartner", &more)
            .unwrap()
            .1
            .as_deref(),
        Some("0a")
    );
    // The other list's answer is not this list's.
    assert!(read_partner_page("accountsByPartner", PAUSED).is_err());
}

#[test]
fn only_an_account_name_goes_into_a_query() {
    assert_eq!(
        status_query("alice")
            .unwrap()
            .split('{')
            .nth(1)
            .unwrap()
            .trim(),
        r#"account(name: "alice")"#
    );
    for bad in [
        "",
        "Alice",
        "a\") { x }",
        "a b",
        "aaaaaaaaaaaaaaaaaaaaaaaaa",
    ] {
        assert!(status_query(bad).is_err(), "{bad:?} went into a query");
        assert!(
            partner_query("accountsByPartner", bad, None).is_err(),
            "{bad:?} went into a query"
        );
    }
    let first = partner_query("accountsByPartner", "bob", None).unwrap();
    assert!(
        first.contains(r#"accountsByPartner(partner: "bob", first: 100, after: null)"#),
        "{first}"
    );
    let next = partner_query("requestsForPartner", "bob", Some("0\"a")).unwrap();
    assert!(
        next.contains(r#"requestsForPartner(partner: "bob", first: 100, after: "0\"a")"#),
        "{next}"
    );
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

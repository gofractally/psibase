//! What the terminal shows, state by state: the same sentences as the page.

use auth_sig_cli_view::{length, lines, waiting_line, when, Model};
use auth_sig_client_api::{KeyInfo, Pending, Status};

fn alice() -> Status {
    Status {
        account: "alice".into(),
        found: true,
        state: "normal".into(),
        until: String::new(),
        sign_in: KeyInfo {
            checker: vec![9, 9, 9, 9, 0, 0, 0, 1],
            checker_account: "verify-r1".into(),
            sequence: 7,
            ending: "7Q4KsIGN".into(),
        },
        owner: KeyInfo {
            checker: vec![1, 2, 3, 4, 5, 6, 7, 8],
            checker_account: "verify-k1".into(),
            sequence: 3,
            ending: "M2XDOWNR".into(),
        },
        partner: "bob".into(),
        pause_seconds: 86_400,
        freeze_seconds: 604_800,
        pending: None,
        recovery_requests: 0,
    }
}

fn shown(model: &Model) -> String {
    lines(model).join("\n")
}

fn model(status: Status) -> Model {
    Model {
        user: status.account.clone(),
        status: Some(status),
        partner_of: Some(Vec::new()),
        ..Model::default()
    }
}

#[test]
fn an_account_in_use_shows_its_keys_partner_and_waits() {
    let text = shown(&model(alice()));
    assert!(
        text.starts_with("Account: alice   Sign-in & security"),
        "{text}"
    );
    assert!(
        text.contains("Status      Protected by a passkey. Nothing needs your attention."),
        "{text}"
    );
    assert!(text.contains("Sign-in key   ends 7Q4KsIGN"), "{text}");
    assert!(text.contains("Owner key     ends M2XDOWNR"), "{text}");
    assert!(
        text.contains("@bob can help you recover this account."),
        "{text}"
    );
    assert!(
        text.contains("A change waits 24 hours before it takes effect."),
        "{text}"
    );
    assert!(
        text.contains("After a change you can still freeze for 7 days."),
        "{text}"
    );
    assert!(text.contains("Live data from this network."), "{text}");
    // Nobody's partner: no section about helping.
    assert!(!text.contains("People you can help"), "{text}");
}

#[test]
fn the_plumbings_words_are_behind_details() {
    let mut m = model(alice());
    let closed = shown(&m);
    for word in ["Checked by", "sequence", "verify-r1", "verify-k1"] {
        assert!(
            !closed.contains(word),
            "{word:?} is shown with Details closed:\n{closed}"
        );
    }
    m.details = true;
    let open = shown(&m);
    // Each key with ITS OWN checker and number, under its own line: the
    // label, then the name of the account that holds the checker's code,
    // alone.
    let at = |needle: &str| {
        open.find(needle)
            .unwrap_or_else(|| panic!("{needle:?} is not shown:\n{open}"))
    };
    assert!(at("Sign-in key") < at("Checked by verify-r1   sequence 7"));
    assert!(at("Checked by verify-r1   sequence 7") < at("Owner key"));
    assert!(at("Owner key") < at("Checked by verify-k1   sequence 3"));
}

/// THE FAULT THIS CATCHES: a key whose checker's code no checker account
/// holds any more shown with a blank where the name would be, under a
/// made-up name, or with other words or another writing of its 8 bytes
/// than the pages': the sentence, a middle dot between spaces, and the 16
/// lower-case hex digits in four groups of four (a zero byte and a byte
/// below 16 are written with both their digits).
#[test]
fn a_key_whose_checkers_code_no_account_holds_says_so() {
    let mut status = alice();
    status.sign_in.checker = vec![0x8f, 0x11, 0xc0, 0x00, 0xff, 0x01, 0x7a, 0x3d];
    status.sign_in.checker_account = String::new();
    let mut m = model(status);
    m.details = true;
    let open = shown(&m);
    let line = |label: &str| {
        let key = open
            .lines()
            .position(|line| line.contains(label))
            .unwrap_or_else(|| panic!("{label:?} is not shown:\n{open}"));
        open.lines().nth(key + 1).unwrap().trim_start().to_string()
    };
    assert_eq!(
        line("Sign-in key"),
        "Checked by code that no checker account holds any more · 8f11 c000 ff01 7a3d   sequence 7"
    );
    // The owner key's line is its own: a name, and no id beside it.
    assert_eq!(line("Owner key"), "Checked by verify-k1   sequence 3");
}

/// THE FAULT THIS CATCHES: a key that came without the 8 bytes of a
/// checker (none, or another number of bytes) shown as a key all the same:
/// with a blank, with what bytes there are, or as if no account held its
/// code. Nothing of the record is shown, Details open or closed, and the
/// screen says the account could not be read.
#[test]
fn a_key_without_the_8_bytes_of_its_checker_is_not_shown_as_a_key() {
    for (bytes, name) in [(0, ""), (7, ""), (9, ""), (7, "verify-k1")] {
        for owner in [false, true] {
            for details in [false, true] {
                let mut status = alice();
                let key = match owner {
                    true => &mut status.owner,
                    false => &mut status.sign_in,
                };
                key.checker = vec![0xab; bytes];
                key.checker_account = name.to_string();
                let mut m = model(status);
                m.partner_of = Some(vec!["carol".into()]);
                m.details = details;
                let text = shown(&m);
                assert!(
                    text.contains(
                        "! Your account could not be read: \
                         a key came without the 8 bytes that name its checker"
                    ),
                    "{bytes} bytes:\n{text}"
                );
                for word in [
                    "Sign-in key",
                    "Owner key",
                    "ends",
                    "Checked by",
                    "sequence",
                    "abab",
                    "verify-",
                    "Protected by a passkey",
                    "Recovery",
                    "People you can help",
                    "Live data",
                ] {
                    assert!(!text.contains(word), "{word:?} is shown:\n{text}");
                }
            }
        }
    }
}

#[test]
fn a_paused_account_says_until_when_what_waits_and_who_can_answer() {
    let mut s = alice();
    s.state = "paused".into();
    s.until = "2026-12-15T01:03:00Z".into();
    s.pending = Some(Pending {
        kind: "partner".into(),
        partner: "dave".into(),
        requested: "2026-12-14T01:03:00Z".into(),
        ..Pending::default()
    });
    let text = shown(&model(s.clone()));
    assert!(
        text.contains("! Status      PAUSED until 2026-12-15 01:03 UTC"),
        "{text}"
    );
    assert!(text.contains("Waiting: @dave as recovery partner. It takes effect then, or sooner if @bob confirms it; @bob can also reject it."), "{text}");
    assert!(!text.contains("Protected by a passkey"), "{text}");
    // A pause with nothing pending, and no partner to end it.
    s.pending = None;
    s.partner = String::new();
    let text = shown(&model(s));
    assert!(
        text.contains("Nothing can be done as this account until then."),
        "{text}"
    );
    assert!(!text.contains("ends the pause"), "{text}");
    assert!(
        text.contains("! Recovery      You have no recovery partner."),
        "{text}"
    );
}

#[test]
fn a_frozen_account_and_one_with_no_key_are_said_as_such() {
    let mut s = alice();
    s.state = "frozen".into();
    let text = shown(&model(s));
    assert!(text.contains("! Status      FROZEN"), "{text}");
    assert!(
        text.contains("Only @bob can release it, with new keys."),
        "{text}"
    );
    let none = Status {
        account: "acme".into(),
        ..Status::default()
    };
    let text = shown(&model(none));
    assert!(text.contains("acme does not sign in with a key"), "{text}");
    assert!(!text.contains("Sign-in key"), "{text}");
}

#[test]
fn a_partner_sees_who_they_can_help_and_what_waits() {
    let mut m = model(alice());
    m.partner_of = Some(vec!["carol".into(), "erin".into()]);
    let text = shown(&m);
    assert!(text.contains("People you can help"), "{text}");
    assert!(
        text.contains("Nothing is waiting for you. You are the recovery partner of @carol, @erin."),
        "{text}"
    );

    let mut carol = alice();
    carol.account = "carol".into();
    carol.partner = "alice".into();
    carol.state = "paused".into();
    carol.until = "2026-12-15T01:03:00Z".into();
    carol.pending = Some(Pending {
        kind: "ownerKeys".into(),
        ..Pending::default()
    });
    assert_eq!(waiting_line(&carol), "  @carol asks for a new owner key. It takes effect 2026-12-15 01:03 UTC unless you answer.");
    m.waiting = vec![carol.clone()];
    let text = shown(&m);
    assert!(text.contains("@carol asks for a new owner key."), "{text}");
    assert!(!text.contains("Nothing is waiting for you"), "{text}");

    carol.pending = None;
    assert_eq!(
        waiting_line(&carol),
        "  @carol paused their account until 2026-12-15 01:03 UTC."
    );
    carol.state = "frozen".into();
    carol.recovery_requests = 1;
    assert_eq!(
        waiting_line(&carol),
        "  @carol is frozen and asks to be let back in with new keys."
    );
}

#[test]
fn not_read_is_never_shown_as_nothing() {
    let signed_out = shown(&Model::default());
    assert!(
        signed_out.contains("Nobody is signed in in this terminal."),
        "{signed_out}"
    );
    let reading = shown(&Model {
        user: "alice".into(),
        ..Model::default()
    });
    assert!(reading.contains("Reading your account…"), "{reading}");
    let failed = shown(&Model {
        user: "alice".into(),
        status: Some(alice()),
        failed: Some("the node did not answer".into()),
        ..Model::default()
    });
    assert!(
        failed.contains("! Your account could not be read: the node did not answer"),
        "{failed}"
    );
    // What was read before is not shown as if it were current.
    assert!(!failed.contains("Protected by a passkey"), "{failed}");
}

#[test]
fn lengths_and_times_read_as_on_the_page() {
    assert_eq!(length(86_400), "24 hours");
    assert_eq!(length(604_800), "7 days");
    assert_eq!(length(3_600), "1 hour");
    assert_eq!(length(172_800), "2 days");
    assert_eq!(length(90), "2 minutes");
    assert_eq!(when("2026-12-15T01:03:00Z"), "2026-12-15 01:03 UTC");
    assert_eq!(when("soon"), "soon");
}

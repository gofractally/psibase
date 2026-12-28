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
            checker: vec![0x98; 32],
            checker_account: "verify-r1".into(),
            sequence: 7,
            ending: "7Q4KsIGN".into(),
        },
        owner: KeyInfo {
            checker: vec![0x93; 32],
            checker_account: "verify-k1".into(),
            sequence: 3,
            ending: "M2XDOWNR".into(),
        },
        partner: "bob".into(),
        pause_seconds: 86_400,
        freeze_seconds: 604_800,
        pending: None,
        recovery_requests: None,
    }
}

fn shown(model: &Model) -> String {
    lines(model).join("\n")
}

fn model(status: Status) -> Model {
    Model {
        user: status.account.clone(),
        status: Some(status),
        partner_of: Some(Ok(Vec::new())),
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
/// made-up name, with other words, or with less than the whole of its 32
/// bytes: the sentence, a middle dot between spaces, and ALL 64 lower-case
/// hex digits in sixteen groups of four (a zero byte and a byte below 16
/// are written with both their digits). A line that ends after the first
/// groups would show two different codes alike.
#[test]
fn a_key_whose_checkers_code_no_account_holds_says_so() {
    let mut status = alice();
    status.sign_in.checker = vec![
        0x8f, 0x11, 0xc0, 0x00, 0xff, 0x01, 0x7a, 0x3d, 0x52, 0xe9, 0x06, 0xb4, 0x1c, 0x77, 0xd8,
        0x20, 0x93, 0x4a, 0x65, 0x0e, 0xf1, 0x38, 0xac, 0x5b, 0x07, 0xc2, 0x19, 0x6d, 0xe4, 0x80,
        0x3f, 0xb6,
    ];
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
        "Checked by code that no checker account holds any more · \
         8f11 c000 ff01 7a3d 52e9 06b4 1c77 d820 934a 650e f138 ac5b 07c2 196d e480 3fb6   \
         sequence 7"
    );
    // The owner key's line is its own: a name, and no hash beside it.
    assert_eq!(line("Owner key"), "Checked by verify-k1   sequence 3");
}

/// THE FAULT THIS CATCHES: a key that came without the 32 bytes of a
/// checker (none, or another number of bytes) shown as a key all the same:
/// with a blank, with what bytes there are, or as if no account held its
/// code. Nothing of the record is shown, Details open or closed, and the
/// screen says the account could not be read.
#[test]
fn a_key_without_the_32_bytes_of_its_checker_is_not_shown_as_a_key() {
    for (bytes, name) in [
        (0, ""),
        (8, ""),
        (31, ""),
        (33, ""),
        (8, "verify-k1"),
        (31, "verify-k1"),
    ] {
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
                m.partner_of = Some(Ok(vec!["carol".into()]));
                m.details = details;
                let text = shown(&m);
                assert!(
                    text.contains(
                        "! Your account could not be read: \
                         a key came without the 32 bytes that name its checker"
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
    m.partner_of = Some(Ok(vec!["carol".into(), "erin".into()]));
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
    m.waiting = Ok(vec![carol.clone()]);
    let text = shown(&m);
    assert!(text.contains("@carol asks for a new owner key."), "{text}");
    assert!(!text.contains("Nothing is waiting for you"), "{text}");

    carol.pending = None;
    assert_eq!(
        waiting_line(&carol),
        "  @carol paused their account until 2026-12-15 01:03 UTC."
    );
    carol.state = "frozen".into();
    carol.recovery_requests = Some(1);
    assert_eq!(
        waiting_line(&carol),
        "  @carol is frozen and asks to be let back in with new keys."
    );
}

/// THE FAULT: a frozen account whose waiting sets of new keys were NOT READ
/// shown as one that asks for nothing ("froze their account": a count that
/// was not read taken for 0), or as one that asks to be let back in. Each
/// of those two sentences is said only of a count that was read; of one
/// that was not, the line says that the account is frozen and no more.
#[test]
fn a_frozen_account_whose_requests_were_not_read_is_said_to_be_frozen_and_no_more() {
    let mut carol = alice();
    carol.account = "carol".into();
    carol.partner = "alice".into();
    carol.state = "frozen".into();

    carol.recovery_requests = None;
    assert_eq!(waiting_line(&carol), "  @carol is frozen.");

    carol.recovery_requests = Some(0);
    assert_eq!(waiting_line(&carol), "  @carol froze their account.");

    carol.recovery_requests = Some(2);
    assert_eq!(
        waiting_line(&carol),
        "  @carol is frozen and asks to be let back in with new keys."
    );
}

/// THE FAULT: a failed read of whose partner the account is shown as
/// "nobody's" (no section at all), or a failed read of what waits shown as
/// "Nothing is waiting for you": each was an empty list. A failure is said
/// with the words it came with; "nothing is waiting" is said only of an
/// answer that was read and is empty.
#[test]
fn a_failed_read_of_the_partner_side_is_said_and_never_as_nothing_waiting() {
    let mut m = model(alice());
    m.partner_of = Some(Err("not authorized: this terminal is not answered".into()));
    let text = shown(&m);
    assert!(text.contains("People you can help"), "{text}");
    assert!(
        text.contains(
            "! Whose recovery partner you are could not be read: \
             not authorized: this terminal is not answered"
        ),
        "{text}"
    );
    assert!(!text.contains("Nothing is waiting for you"), "{text}");
    // The account's own record was read, and is shown.
    assert!(text.contains("Protected by a passkey"), "{text}");

    let mut m = model(alice());
    m.partner_of = Some(Ok(vec!["carol".into(), "erin".into()]));
    m.waiting = Err("the node did not answer (504)".into());
    let text = shown(&m);
    assert!(
        text.contains("! What waits for you could not be read: the node did not answer (504)"),
        "{text}"
    );
    assert!(
        text.contains("  You are the recovery partner of @carol, @erin."),
        "{text}"
    );
    assert!(!text.contains("Nothing is waiting for you"), "{text}");

    // Read, and nobody's partner: no section, and no failure.
    let text = shown(&model(alice()));
    assert!(!text.contains("People you can help"), "{text}");
    assert!(!text.contains("could not be read"), "{text}");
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

// ---------------------------------------------------------------------------
// The view itself, opened against a played plugin: what it asks, and what
// of the answers (and of the failures) reaches the screen.

mod played {
    use super::alice;
    use auth_sig_cli_view::__dispatcher as view;
    use auth_sig_client_api::Status;
    use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
    use psibase_client_plugin::rt::testing as client;
    use psibase_client_plugin::term::Frame;

    const PLUGIN: &str = "auth-sig";

    fn text(frame: &Frame) -> String {
        let mut rows = vec![vec![' '; frame.cols as usize]; frame.rows as usize];
        for run in &frame.runs {
            for (i, ch) in run.text.chars().enumerate() {
                if let Some(cell) = rows[run.y as usize].get_mut(run.x as usize + i) {
                    *cell = ch;
                }
            }
        }
        rows.into_iter()
            .map(|row| row.into_iter().collect::<String>().trim_end().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The plugin, played: each read answers, or fails with its words.
    struct Played {
        partner_of: Result<Vec<String>, String>,
        waiting: Result<Vec<Status>, String>,
        /// What the view asked its plugin, in order.
        asked: Vec<String>,
        screen: String,
    }

    impl Played {
        fn answer(&mut self, envelope: &Envelope) {
            self.asked.push(envelope.method.clone());
            let said = match envelope.method.as_str() {
                "status" => Ok(psio::to_pssz(&alice())),
                "partner_of" => self.partner_of.as_ref().map(psio::to_pssz),
                "waiting" => self.waiting.as_ref().map(psio::to_pssz),
                other => panic!("the view asked its plugin for {other}"),
            };
            match said {
                Ok(body) => client::reply(view, envelope.request, OK, body),
                Err(why) => client::reply(view, envelope.request, ERROR, psio::to_pssz(why)),
            }
        }

        /// Opens the view, wide enough that no line of it is folded.
        fn open(mut self) -> Played {
            client::reset();
            client::login(view, "alice", PLUGIN, "c0ffee");
            client::request(view, HOST, 0, "resize", psio::to_pssz(&(200u16, 40u16)));
            for _ in 0..200 {
                let sent = client::sent();
                if sent.is_empty() {
                    return self;
                }
                for envelope in sent {
                    if envelope.to == HOST {
                        match envelope.method.as_str() {
                            "frame" => {
                                self.screen =
                                    text(&psio::from_pssz::<(Frame,)>(&envelope.body).unwrap().0)
                            }
                            "hint" => {}
                            other => panic!("the view asked the client for {other}"),
                        }
                        continue;
                    }
                    assert_eq!(envelope.to, PLUGIN, "a view asks its own app's plugin");
                    self.answer(&envelope);
                }
            }
            panic!("the view never came to rest");
        }
    }

    fn played(
        partner_of: Result<Vec<String>, String>,
        waiting: Result<Vec<Status>, String>,
    ) -> Played {
        Played {
            partner_of,
            waiting,
            asked: Vec::new(),
            screen: String::new(),
        }
        .open()
    }

    /// THE FAULT: the plugin's failed `partner_of` dropped where the screen
    /// is read (`load`) and shown as an account that is nobody's partner.
    /// (A view is opened once in a test: what it holds is its thread's.)
    #[test]
    fn a_failed_read_of_whose_partner_it_is_reaches_the_screen_in_the_plugins_words() {
        let played = played(
            Err("the chain answers this to the account alone".to_string()),
            Ok(Vec::new()),
        );
        let screen = &played.screen;
        assert!(
            screen.contains(
                "! Whose recovery partner you are could not be read: \
                 the chain answers this to the account alone"
            ),
            "{screen}"
        );
        // What waits is not asked of a list that was not read.
        assert_eq!(played.asked, ["status", "partner_of"]);
        assert!(screen.contains("Protected by a passkey"), "{screen}");
    }

    /// THE FAULT: the plugin's failed `waiting` dropped where the screen is
    /// read and shown as "Nothing is waiting for you".
    #[test]
    fn a_failed_read_of_what_waits_reaches_the_screen_and_is_not_nothing_waiting() {
        let played = played(
            Ok(vec!["carol".to_string()]),
            Err("the node did not answer (504)".to_string()),
        );
        let screen = &played.screen;
        assert_eq!(played.asked, ["status", "partner_of", "waiting"]);
        assert!(
            screen
                .contains("! What waits for you could not be read: the node did not answer (504)"),
            "{screen}"
        );
        assert!(
            screen.contains("  You are the recovery partner of @carol."),
            "{screen}"
        );
        assert!(!screen.contains("Nothing is waiting for you"), "{screen}");
    }

    /// The case the sentence is true of: both were read, and nothing waits.
    #[test]
    fn nothing_is_waiting_is_said_of_an_answer_that_was_read_and_is_empty() {
        let played = played(Ok(vec!["carol".to_string()]), Ok(Vec::new()));
        assert!(
            played
                .screen
                .contains("  Nothing is waiting for you. You are the recovery partner of @carol."),
            "{}",
            played.screen
        );
    }
}

//! The Accounts view on a terminal, as text, with a dummy answering its
//! asks from memory: the same states as the page's tests
//! (packages/system/Accounts/ui/src/page.test.ts), key by key.

use accounts_cli_view::model::{
    fingerprint_words, lines, refusal_words, size_words, when, Ask, Heard, Model, ProgramState,
    Step, PROGRAM,
};
use accounts_client_api::{always, question, Asking, Chosen, TrustedApp};

/// The dummy hooks: what the plugin would answer, from memory.
#[derive(Default)]
struct Dummy {
    program: ProgramState,
    requests: Vec<Asking>,
    trusted: Vec<TrustedApp>,
    /// What the person chooses, each time asked (none left: nothing).
    picks: Vec<Chosen>,
    /// Why sending fails; none: it does not.
    send_fails: Option<String>,
    answer_fails: Option<String>,
    /// Every ask that changes something, in order; and every read.
    did: Vec<String>,
    reads: Vec<String>,
}

const NOW: u64 = 1_781_000_000;

impl Dummy {
    fn answer(&mut self, ask: Ask) -> Option<Heard> {
        Some(match ask {
            Ask::Program { account } => {
                self.reads.push(format!("program {account}"));
                Heard::Program(self.program.clone())
            }
            Ask::ChooseProgram => Heard::Chosen(match self.picks.is_empty() {
                true => None,
                false => Some(self.picks.remove(0)),
            }),
            Ask::ReplaceProgram { account, chosen } => {
                self.did.push(format!("replace {account} {}", chosen.name));
                Heard::Replaced(match self.send_fails.clone() {
                    Some(why) => Err(why),
                    None => {
                        self.program = ProgramState::Runs { since: Some(NOW) };
                        Ok(())
                    }
                })
            }
            Ask::Requests => {
                self.reads.push("requests".into());
                Heard::Requests(self.requests.clone())
            }
            Ask::PendingRequest { id } => {
                Heard::Presented(self.requests.iter().find(|r| r.id == id).cloned())
            }
            Ask::AnswerRequest { id, allow, always } => {
                self.did.push(format!(
                    "answer {id} {}{}",
                    if allow { "allow" } else { "refuse" },
                    if always { " always" } else { "" }
                ));
                if let Some(why) = self.answer_fails.take() {
                    return Some(Heard::Answered(Err(why)));
                }
                let at = self.requests.iter().position(|r| r.id == id).unwrap();
                let request = self.requests.remove(at);
                if allow && always {
                    self.trusted.push(TrustedApp {
                        account: request.account,
                        app: request.app,
                        since: NOW,
                    });
                }
                Heard::Answered(Ok(()))
            }
            Ask::Trusted => {
                self.reads.push("trusted".into());
                Heard::Trusted(self.trusted.clone())
            }
            Ask::Distrust { account, app } => {
                self.did.push(format!("distrust {account} {app}"));
                self.trusted
                    .retain(|t| t.account != account || t.app != app);
                Heard::Distrusted(Ok(()))
            }
            Ask::Leave => {
                self.did.push("leave".into());
                return None;
            }
        })
    }
}

/// The view and its dummy; asks are answered until the view rests.
struct Open {
    model: Model,
    dummy: Dummy,
}

impl Open {
    /// Signed in as `user`, on the Program tab, everything read.
    fn new(user: &str, dummy: Dummy) -> Open {
        let mut open = Open {
            model: Model {
                network: "psinet".into(),
                tab: PROGRAM,
                ..Model::default()
            },
            dummy,
        };
        let reads = open.model.signed_in(user);
        open.run(reads);
        open
    }

    fn run(&mut self, mut asks: Vec<Ask>) {
        while !asks.is_empty() {
            if let Some(heard) = self.dummy.answer(asks.remove(0)) {
                asks.extend(self.model.heard(heard));
            }
        }
    }

    fn press(&mut self, key: &str) -> &mut Open {
        let asks = self.model.press(key);
        self.run(asks);
        self
    }

    fn text(&self) -> String {
        lines(&self.model).join("\n")
    }
}

fn request(id: &str, app: &str, account: &str) -> Asking {
    Asking {
        id: id.into(),
        app: app.into(),
        account: account.into(),
        code_hash: "ab".repeat(32),
        size: 2048,
        question: question(app, account),
        always: always(app),
        asked_at: 1_780_000_000,
    }
}

fn program_file() -> Chosen {
    Chosen {
        handle: 5,
        name: "service.wasm".into(),
        size: 8,
        code_hash: "93a44bbb96c751218e4c00d479e4c14358122a389acca16205b1e4d0dc5f9476".into(),
        problem: String::new(),
    }
}

fn text_file() -> Chosen {
    Chosen {
        handle: 6,
        name: "notes.txt".into(),
        size: 20,
        code_hash: "cd".repeat(32),
        problem: "This file is not a WebAssembly program (magic header not detected).".into(),
    }
}

#[test]
fn the_path_and_the_tabs_there_are_with_no_way_out_to_another_app() {
    let mut open = Open::new("alice", Dummy::default());
    let text = open.text();
    assert!(text.starts_with("psinet / Accounts / alice\n"), "{text}");
    // Only the tabs the view can answer: no tab that says where else to go.
    assert!(text.contains("\n Profile  [Program]\n"), "{text}");

    assert!(open.press("1").text().contains("[Profile]"));
    let profile = open.text();
    assert!(
        profile
            .contains("  @alice\n  You can act as this account because you are signed in as it."),
        "{profile}"
    );
    assert!(!profile.contains("Trusted apps"));
    assert!(open.press("Right").text().contains("[Program]"));
    assert!(open.press("Right").text().contains("[Profile]"));
    assert!(open.press("Left").text().contains("[Program]"));
    // A key for a tab there is not does nothing.
    assert!(open.press("3").press("4").text().contains("[Program]"));
    let mut all = open.text() + &open.press("1").text();
    all.make_ascii_lowercase();
    for gone in [
        "security",
        "authority",
        "clpsi open",
        "auth-sig",
        "auth-multi",
        "to come",
        "today",
    ] {
        assert!(
            !all.contains(gone),
            "the terminal still says: {gone}\n{all}"
        );
    }
    open.press("2");
    // Leaving is asked of the client, and of nobody else.
    open.press("Esc");
    assert_eq!(open.dummy.did, ["leave"]);
}

#[test]
fn nobody_signed_in_reads_nothing_and_another_account_shows_nothing_of_the_one_before() {
    let mut open = Open::new(
        "",
        Dummy {
            requests: vec![request("r1", "shop", "alice")],
            ..Dummy::default()
        },
    );
    assert_eq!(
        open.text(),
        "psinet / Accounts\n\nSign in to see your account."
    );
    assert!(open.dummy.reads.is_empty());
    assert_eq!(open.model.hint(), "Esc leave");
    assert!(open.model.press("Enter").is_empty());

    // alice, with a request; then bob: at once, before anything is read again.
    let reads = open.model.signed_in("alice");
    open.run(reads);
    assert!(open
        .text()
        .contains("Allow shop to replace the program of alice?"));
    open.model.press("t");
    let reads = open.model.signed_in("bob");
    let text = open.text();
    assert!(
        text.starts_with("psinet / Accounts / bob\n") && !text.contains("shop"),
        "{text}"
    );
    assert!(!open.model.always);
    assert_eq!(
        reads,
        [
            Ask::Program {
                account: "bob".into()
            },
            Ask::Requests,
            Ask::Trusted
        ]
    );
}

#[test]
fn whether_the_account_runs_a_program_is_said_only_where_known() {
    let with = |program| {
        Open::new(
            "alice",
            Dummy {
                program,
                ..Dummy::default()
            },
        )
        .text()
    };
    let none = with(ProgramState::None);
    assert!(none.contains("  @alice runs no program.\n"), "{none}");
    // It has none to replace: the action is to add one.
    assert!(
        none.contains("  Adding one takes effect at once.\n\n  Enter   Add a program")
            && !none.contains("Replace")
            && none.contains("  No app is trusted."),
        "{none}"
    );
    assert!(with(ProgramState::Runs { since: None }).contains("  @alice runs a program.\n"));
    let since = with(ProgramState::Runs {
        since: Some(1_776_000_000),
    });
    assert!(
        since.contains("  @alice runs a program, since 2026-04-12.\n"),
        "{since}"
    );
    let unknown = with(ProgramState::Unknown);
    assert!(!unknown.contains("runs"), "{unknown}");
    assert!(unknown.contains("  Enter   Replace program"));
}

#[test]
fn a_file_that_is_no_program_is_refused_in_plain_words_and_cannot_be_sent() {
    let mut open = Open::new(
        "alice",
        Dummy {
            picks: vec![text_file(), text_file()],
            ..Dummy::default()
        },
    );
    let text = open.press("Enter").text();
    // What a program is made of is not a person's to read: the check's own words are in Details.
    assert!(
        text.contains("  notes.txt\n  This file is not a program an account can run.\n"),
        "{text}"
    );
    assert!(
        !text.to_lowercase().contains("webassembly") && !text.contains("magic"),
        "{text}"
    );
    let opened = open.press("i").text();
    assert!(
        opened.contains("    What the check said   This file is not a WebAssembly program (magic header not detected)."),
        "{opened}"
    );
    open.press("i");
    // A refusal a person can act on is said as it is, with nothing more in Details.
    assert_eq!(
        refusal_words("There is no program to send: the file is empty."),
        ("There is no program to send: the file is empty.", None)
    );
    assert!(
        text.contains("  Enter   Choose another file") && !text.contains("Replace program"),
        "{text}"
    );
    assert_eq!(
        open.model.hint(),
        "Enter choose another file   i details   Esc cancel"
    );
    // Enter chooses again; it never sends this file.
    open.press("Enter");
    assert!(matches!(open.model.step, Step::Refused(_)));
    open.press("Esc");
    assert_eq!(open.model.step, Step::Idle);
    assert!(open.dummy.did.is_empty());
    // Even a model made to confirm a refused file sends nothing.
    open.model.step = Step::Confirm(text_file());
    assert!(open.model.press("Enter").is_empty());
}

#[test]
fn a_program_is_shown_before_it_is_sent_and_sent_only_on_the_confirming_key() {
    let mut open = Open::new(
        "alice",
        Dummy {
            program: ProgramState::Runs { since: None },
            picks: vec![program_file(), program_file()],
            ..Dummy::default()
        },
    );
    let text = open.press("Enter").text();
    assert!(open.dummy.did.is_empty());
    assert!(
        text.contains("  Replace the program of @alice with service.wasm?"),
        "{text}"
    );
    assert!(
        text.contains("  Enter   Replace program\n  Esc     Cancel\n  ▸ Details (i)"),
        "{text}"
    );
    // The technical facts are in Details, closed, and nowhere else.
    assert!(
        !text.contains("93a4") && !text.contains("bytes") && !text.contains("Fingerprint"),
        "{text}"
    );
    let opened = open.press("i").text();
    assert!(
        opened.contains("  ▾ Details (i)\n    File          service.wasm\n    Size          8 bytes (8 bytes)\n    Fingerprint   93a4 4bbb 96c7 5121")
            && opened.contains("(SHA-256)"),
        "{opened}"
    );

    // Cancelled: nothing sent, nothing said.
    open.press("Esc");
    assert!(open.dummy.did.is_empty() && open.model.message.is_empty());
    assert!(open.text().contains("  @alice runs a program."));

    // Chosen again and confirmed: sent once, and the account runs it.
    let done = open.press("Enter").press("Enter").text();
    assert_eq!(open.dummy.did, ["replace alice service.wasm"]);
    assert!(
        done.contains("  @alice runs a program, since 2026-06-09."),
        "{done}"
    );
    assert!(done.ends_with("\n  The program was replaced."), "{done}");
    assert!(!open.model.failed);

    // The chooser closed with nothing chosen: where the person was.
    open.press("Enter");
    assert_eq!(open.model.step, Step::Idle);
    assert_eq!(open.dummy.did.len(), 1);
}

#[test]
fn a_program_that_was_not_taken_says_why_and_can_be_tried_again() {
    let mut open = Open::new(
        "alice",
        Dummy {
            program: ProgramState::Runs { since: None },
            picks: vec![program_file()],
            send_fails: Some("alice has too little to pay for this.".into()),
            ..Dummy::default()
        },
    );
    let failed = open.press("Enter").press("Enter").text();
    assert!(
        failed.contains("  Not replaced: alice has too little to pay for this."),
        "{failed}"
    );
    assert!(
        failed.contains("  Enter   Try again\n  Esc     Cancel")
            && failed.contains("runs") == false,
        "{failed}"
    );
    assert!(!failed.contains("The program was replaced."));
    // The tabs are not left with a send half done.
    assert!(open.press("Right").text().contains("Not replaced"));

    open.dummy.send_fails = None;
    let done = open.press("Enter").text();
    assert_eq!(
        open.dummy.did,
        ["replace alice service.wasm", "replace alice service.wasm"]
    );
    assert!(done.ends_with("\n  The program was replaced."), "{done}");
}

#[test]
fn what_the_network_says_of_a_file_it_does_not_take_is_a_plain_sentence_with_its_own_words_in_details(
) {
    let said = "native WASM must export called, a function (i64, i64, i64, i32, i32) -> ()";
    for (program, words) in [
        (
            ProgramState::Runs { since: None },
            "  Not replaced: this file is not a program this network can run.",
        ),
        (
            ProgramState::None,
            "  Not added: this file is not a program this network can run.",
        ),
    ] {
        let mut open = Open::new(
            "alice",
            Dummy {
                program,
                picks: vec![program_file()],
                send_fails: Some(said.into()),
                ..Dummy::default()
            },
        );
        let failed = open.press("Enter").press("Enter").text();
        assert!(failed.contains(&format!("{words}\n")), "{failed}");
        // Closed: nothing of what a program is made of is on the screen.
        assert!(failed.contains("  ▸ Details (i)"), "{failed}");
        for inside in ["WASM", "export", "i64", "What the network said"] {
            assert!(!failed.contains(inside), "{inside}: {failed}");
        }
        assert_eq!(
            open.model.hint(),
            "Enter try again   i details   Esc cancel"
        );
        // The details key opens them: the network's own words, as they came.
        let opened = open.press("i").text();
        assert!(
            opened.contains(&format!(
                "  ▾ Details (i)\n    File          service.wasm\n"
            )) && opened.contains(&format!("\n    What the network said   {said}")),
            "{opened}"
        );
        assert!(opened.contains(words), "{opened}");
        // And closes them again.
        assert!(!open.press("i").text().contains("What the network said"));
    }
}

#[test]
fn words_a_person_can_act_on_are_said_as_they_came_and_once() {
    let mut open = Open::new(
        "alice",
        Dummy {
            program: ProgramState::Runs { since: None },
            picks: vec![program_file()],
            send_fails: Some("alice has too little to pay for this.".into()),
            ..Dummy::default()
        },
    );
    let opened = open.press("Enter").press("Enter").press("i").text();
    assert!(opened.contains("  Not replaced: alice has too little to pay for this."));
    assert!(!opened.contains("What the network said"), "{opened}");
}

#[test]
fn another_apps_request_is_the_plugins_question_and_takes_the_screen() {
    let mut open = Open::new(
        "alice",
        Dummy {
            requests: vec![request("r1", "shop", "alice")],
            ..Dummy::default()
        },
    );
    let text = open.text();
    assert!(
        text.contains("\nAllow shop to replace the program of alice?\n\n  [ ] Always trust shop for this   (t)\n\n  a   Allow\n  d   Don't allow\n\n  ▸ Details (i)"),
        "{text}"
    );
    assert!(
        !text.contains("[Program]") && !text.contains("Trusted apps") && !text.contains("2048"),
        "{text}"
    );
    assert!(open.press("i").text().contains("2.0 KB (2048 bytes)"));
    // No other key answers, and the tabs are not reached past it.
    open.press("Enter").press("Right").press("x").press("Esc");
    assert!(open.dummy.did.is_empty());

    // Allow, this once: not trusted, and the tabs are back.
    let after = open.press("a").text();
    assert_eq!(open.dummy.did, ["answer r1 allow"]);
    assert!(
        after.contains("[Program]") && after.contains("  No app is trusted."),
        "{after}"
    );
}

#[test]
fn always_is_a_way_of_allowing_and_is_clear_for_the_next_request() {
    let mut open = Open::new(
        "alice",
        Dummy {
            requests: vec![
                request("r1", "shop", "alice"),
                request("r2", "market", "alice"),
                request("r3", "depot", "alice"),
            ],
            ..Dummy::default()
        },
    );
    assert!(open.text().contains("2 more requests wait after this one."));
    // Ticked, then refused: a refusal, and no trust.
    assert!(open
        .press("t")
        .text()
        .contains("  [x] Always trust shop for this"));
    open.press("d");
    assert_eq!(open.dummy.did, ["answer r1 refuse"]);
    let next = open.text();
    assert!(
        next.contains("Allow market to replace the program of alice?")
            && next.contains("  [ ] Always trust market for this")
            && next.contains("1 more request waits after this one."),
        "{next}"
    );
    // Ticked and allowed: trusted from then on, and listed.
    open.press("t").press("a");
    assert_eq!(open.dummy.did[1], "answer r2 allow always");
    assert!(open.text().contains("  [ ] Always trust depot for this"));
    let after = open.press("a").text();
    assert_eq!(open.dummy.did[2], "answer r3 allow");
    assert!(
        after.contains("> @market")
            && after.contains("since 2026-06-09   (x: remove)")
            && !after.contains("@depot"),
        "{after}"
    );
}

#[test]
fn the_presented_request_comes_first_and_a_failed_answer_leaves_the_question() {
    let mut open = Open::new(
        "alice",
        Dummy {
            requests: vec![
                request("r1", "shop", "alice"),
                request("r2", "market", "alice"),
            ],
            ..Dummy::default()
        },
    );
    assert!(open.text().contains("Allow shop to replace"));
    let asks = open.model.present("r2");
    open.run(asks);
    assert!(open
        .text()
        .contains("Allow market to replace the program of alice?"));

    open.dummy.answer_fails = Some("that request is not waiting any more".into());
    let failed = open.press("a").text();
    assert!(
        failed.contains("Allow market to replace")
            && failed.ends_with("\n  that request is not waiting any more"),
        "{failed}"
    );
    assert!(open.model.failed && !open.model.answering);
    open.press("a");
    assert!(open.text().contains("Allow shop to replace"));

    // A request that was decided elsewhere before it could be shown.
    let asks = open.model.present("gone");
    open.run(asks);
    assert!(
        open.text().contains("Allow shop to replace")
            && open
                .text()
                .ends_with("\n  That request was decided already.")
    );
}

#[test]
fn a_trusted_app_is_removed_that_one_and_no_other() {
    let trusted = |app: &str| TrustedApp {
        account: "alice".into(),
        app: app.into(),
        since: 1_779_000_000,
    };
    let mut open = Open::new(
        "alice",
        Dummy {
            trusted: vec![
                trusted("shop"),
                trusted("market"),
                TrustedApp {
                    account: "team".into(),
                    ..trusted("depot")
                },
            ],
            ..Dummy::default()
        },
    );
    let text = open.text();
    assert!(
        text.contains("> @shop")
            && text.contains("  @market")
            && text.contains("for @team, since 2026-05-17"),
        "{text}"
    );
    let after = open.press("Down").press("x").text();
    assert_eq!(open.dummy.did, ["distrust alice market"]);
    assert!(
        after.contains("  @shop") && !after.contains("@market") && after.contains("> @depot"),
        "{after}"
    );
    // Not from another tab, and not while a file waits to be confirmed.
    open.press("1").press("x");
    open.press("2");
    open.model.step = Step::Confirm(program_file());
    open.press("x");
    assert_eq!(open.dummy.did.len(), 1);
}

#[test]
fn an_accounts_first_program_is_added_not_replaced_and_the_words_say_so_at_each_step() {
    let mut open = Open::new(
        "alice",
        Dummy {
            program: ProgramState::None,
            picks: vec![program_file(), program_file()],
            send_fails: Some("too little to pay for it".into()),
            ..Dummy::default()
        },
    );
    assert_eq!(
        open.model.hint(),
        "Enter add a program   ↑↓ a trusted app   x remove it   ←→ a tab   Esc leave"
    );
    let text = open.press("Enter").text();
    assert!(
        text.contains("  Add service.wasm as the program of @alice?\n  The file was checked on this device and is a program.\n\n  Enter   Add program\n"),
        "{text}"
    );
    assert!(
        !text.contains("Replace") && !text.contains("stops being used"),
        "{text}"
    );
    assert_eq!(
        open.model.hint(),
        "Enter add program   i details   Esc cancel"
    );
    let failed = open.press("Enter").text();
    assert!(
        failed.contains("  Not added: too little to pay for it\n\n  Enter   Try again"),
        "{failed}"
    );
    open.dummy.send_fails = None;
    let done = open.press("Enter").text();
    assert!(done.ends_with("  The program was added."), "{done}");
    // Now it has one, the action is to replace it.
    assert!(done.contains("  Enter   Replace program"), "{done}");
}

#[test]
fn the_words_are_the_pages() {
    assert_eq!(
        [
            size_words(1),
            size_words(512),
            size_words(48_211),
            size_words(2_516_582)
        ],
        ["1 byte", "512 bytes", "47.1 KB", "2.4 MB"]
    );
    assert_eq!(fingerprint_words("93a44bbb96c7"), "93a4 4bbb 96c7");
    assert_eq!(when(1_781_000_000), "2026-06-09");
    // What both views say in the same words: read from the page's source.
    let page =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../ui/src/page.ts")).unwrap();
    for words in [
        "You can act as this account because you are signed in as it.",
        "This file is not a program an account can run.",
        "What the check said",
        "Add a program",
        "Add program",
        "The program was added.",
        "Not added",
        " as the program of ",
        "The program was replaced.",
        "The file was checked on this device and is a program.",
        " The one that runs now stops being used.",
        "These apps replace the program without asking you each time.",
        "No app is trusted.",
        "Replace program",
        "Choose another file",
        "Try again",
        "Don't allow",
        "Not replaced",
        "Replace the program of ",
        "this file is not a program this network can run.",
        "What the network said",
    ] {
        assert!(page.contains(words), "the page does not say: {words}");
    }
    let mut open = Open::new(
        "alice",
        Dummy {
            program: ProgramState::Runs { since: None },
            picks: vec![program_file()],
            send_fails: Some("no".into()),
            ..Dummy::default()
        },
    );
    let mut said = open.text();
    said += &open.press("Enter").text();
    said += &open.press("Enter").text();
    open.model.step = Step::Idle;
    for tab in ["1", "2"] {
        said += &open.press(tab).text();
    }
    for words in [
        "You can act as this account because you are signed in as it.",
        "The file was checked on this device and is a program. The one that runs now stops being used.",
        "These apps replace the program without asking you each time.",
        "No app is trusted.",
        "Replace program",
        "Try again",
        "Not replaced: no",
        "Replace the program of @alice with service.wasm?",
    ] {
        assert!(said.contains(words), "the terminal does not say: {words}\n{said}");
    }
}

//! The Accounts view on a terminal, as text: the same states as the page's
//! tests (packages/system/Accounts/ui/src/page.test.ts), key by key.
//!
//! WHAT THE VIEW SHOWS it is handed: its two prepared queries are answered
//! here by the plugin's own schema over decisions kept in memory (no host,
//! no node), so the bytes the view reads are the bytes the plugin writes.
//! WHAT THE VIEW ASKS ITS PLUGIN TO DO is answered by the dummy, which then
//! has the open queries answered anew, as the plugin does by itself.

use accounts_cli_view::model::{
    fingerprint_words, lines, refusal_words, size_words, when, Ask, Heard, Model, ProgramState,
    Step, NOT_FOLLOWED, PROGRAM,
};
use accounts_cli_view::queries;
use accounts_client_api::{always, question, Asking, Chosen, TrustedApp};
use accounts_client_plugin::query::{Decisions, Root};
use psibase_client_plugin::live::Live;

/// The dummy: the plugin's rows, from memory.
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
    /// The plugin has not said what became of a decision yet: the open
    /// queries are not answered anew until the test says so (`Open::pushed`).
    silent: bool,
    /// The answers say changes made elsewhere do not arrive by themselves.
    unfollowed: bool,
    /// Every ask that changes something, in order.
    did: Vec<String>,
}

const NOW: u64 = 1_781_000_000;

impl Dummy {
    /// What became of `ask`, and whether the rows changed by it.
    fn answer(&mut self, ask: Ask) -> (Option<Heard>, bool) {
        // EVERY ASK THERE IS: none of them reads. (A read that comes back
        // among the asks does not build here.)
        match ask {
            Ask::ChooseProgram => (
                Some(Heard::Chosen(match self.picks.is_empty() {
                    true => None,
                    false => Some(self.picks.remove(0)),
                })),
                false,
            ),
            Ask::ReplaceProgram { account, chosen } => {
                self.did.push(format!("replace {account} {}", chosen.name));
                match self.send_fails.clone() {
                    Some(why) => (Some(Heard::Replaced(Err(why))), false),
                    None => {
                        self.program = ProgramState::Runs { since: Some(NOW) };
                        (Some(Heard::Replaced(Ok(()))), true)
                    }
                }
            }
            Ask::AnswerRequest { id, allow, always } => {
                self.did.push(format!(
                    "answer {id} {}{}",
                    if allow { "allow" } else { "refuse" },
                    if always { " always" } else { "" }
                ));
                if let Some(why) = self.answer_fails.take() {
                    return (Some(Heard::Answered(Err(why))), false);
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
                (Some(Heard::Answered(Ok(()))), true)
            }
            Ask::Distrust { account, app } => {
                self.did.push(format!("distrust {account} {app}"));
                self.trusted
                    .retain(|t| t.account != account || t.app != app);
                (Some(Heard::Distrusted(Ok(()))), true)
            }
            Ask::Leave => {
                self.did.push("leave".into());
                (None, false)
            }
        }
    }
}

/// The view and its dummy.
struct Open {
    model: Model,
    dummy: Dummy,
    /// How often the open queries were answered.
    pushes: usize,
}

impl Open {
    /// Signed in as `user`, on the Services tab, both queries answered.
    fn new(user: &str, dummy: Dummy) -> Open {
        let mut open = Open {
            model: Model {
                network: "psinet".into(),
                tab: PROGRAM,
                ..Model::default()
            },
            dummy,
            pushes: 0,
        };
        open.sign_in(user);
        open
    }

    fn sign_in(&mut self, user: &str) {
        self.model.signed_in(user);
        self.pushed();
    }

    /// THE PLUGIN ANSWERS THE OPEN QUERIES ANEW, by itself: the view asked nothing.
    fn pushed(&mut self) {
        self.pushes += 1;
        self.model.program_is(self.dummy.program.clone());
        let root = Root {
            user: self.model.user.clone(),
            decisions: Decisions {
                asked: self.dummy.requests.clone(),
                trusted: self.dummy.trusted.clone(),
            },
        };
        let followed = !self.dummy.unfollowed;
        let item = |request: Vec<u8>| Live {
            block: 0,
            pending: false,
            followed,
            answer: psio::graphql::service::answer(
                &root,
                &request,
                &psio::graphql::Limits::default(),
            ),
        };
        let requests = item(queries::requests::Variables {}.request().unwrap());
        let trusted = item(queries::trusted::Variables {}.request().unwrap());
        // (Nobody signed in: the view opens no query, and is handed nothing.)
        if !self.model.user.is_empty() {
            self.model.requests_item(Ok(requests));
            self.model.trusted_item(Ok(trusted));
        }
    }

    fn run(&mut self, asks: Vec<Ask>) {
        for ask in asks {
            let (heard, changed) = self.dummy.answer(ask);
            // (The plugin says what changed before it answers the call.)
            if changed && !self.dummy.silent {
                self.pushed();
            }
            if let Some(heard) = heard {
                self.model.heard(heard);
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
        // (No program, so no code: there is no hash.)
        code_hash: String::new(),
        problem: "This file is not a WebAssembly program (magic header not detected).".into(),
    }
}

#[test]
fn the_path_and_the_tabs_there_are_with_no_way_out_to_another_app() {
    let mut open = Open::new("alice", Dummy::default());
    let text = open.text();
    assert!(text.starts_with("psinet / Accounts / alice\n"), "{text}");
    // Only the tabs the view can answer: no tab that says where else to go.
    assert!(text.contains("\n Profile  [Services]\n"), "{text}");

    assert!(open.press("1").text().contains("[Profile]"));
    let profile = open.text();
    assert!(profile.ends_with("  @alice\n  Signed in"), "{profile}");
    assert!(!profile.contains("Apps you always trust"));
    assert!(open.press("Right").text().contains("[Services]"));
    assert!(open.press("Right").text().contains("[Profile]"));
    assert!(open.press("Left").text().contains("[Services]"));
    // A key for a tab there is not does nothing.
    assert!(open.press("3").press("4").text().contains("[Services]"));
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
    assert!(open.model.requests.is_empty() && !open.model.requests_known);
    assert_eq!(open.model.hint(), "Esc leave");
    assert!(open.model.press("Enter").is_empty());

    // alice, with a request; then bob: at once, before any answer for bob has come.
    open.sign_in("alice");
    assert!(open
        .text()
        .contains("Allow shop to replace the program of alice?"));
    open.model.press("t");
    open.model.signed_in("bob");
    let text = open.text();
    assert!(
        text.starts_with("psinet / Accounts / bob\n") && !text.contains("shop"),
        "{text}"
    );
    assert!(!open.model.always);
    assert!(open.model.requests.is_empty() && open.model.trusted.is_empty());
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
    assert!(none.contains("  @alice runs no service.\n"), "{none}");
    // It has none to replace: the action is to add one.
    assert!(
        none.contains("  Adding its program takes effect at once.\n\n  Enter   Add a program")
            && !none.contains("Replace")
            && none.contains("  No app is trusted."),
        "{none}"
    );
    assert!(with(ProgramState::Runs { since: None }).contains("  @alice runs a service.\n"));
    let since = with(ProgramState::Runs {
        since: Some(1_776_000_000),
    });
    assert!(
        since.contains("  @alice runs a service, since 2026-04-12.\n"),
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

/// OF A FILE LONGER THAN ANY PROGRAM the plugin reads one byte past the most
/// and no further, and counts what it read. That count is not the file's
/// length: the size is shown as more than the most, never as a number that
/// reads like the length of the file.
#[test]
fn the_size_of_a_file_longer_than_any_program_is_shown_as_more_than_the_most() {
    let huge = Chosen {
        handle: 8,
        name: "huge.wasm".into(),
        size: accounts_client_api::MAX_CODE as u64 + 1,
        code_hash: String::new(),
        problem: "The file is too large: no network takes a program of more than 15728640 bytes."
            .into(),
    };
    let mut open = Open::new(
        "alice",
        Dummy {
            picks: vec![huge],
            ..Dummy::default()
        },
    );
    let opened = open.press("Enter").press("i").text();
    assert!(
        opened.contains("    File   huge.wasm\n    Size   more than 15.0 MB (15728640 bytes)\n"),
        "{opened}"
    );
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
        !text.contains("93a4") && !text.contains("bytes") && !text.contains("hash"),
        "{text}"
    );
    // Which hash it is: the chain's, of the code the file is sent as, under the name a request's hash has
    // (so the two are compared like with like). Every value starts in one column.
    let opened = open.press("i").text();
    assert!(
        opened.contains("  ▾ Details (i)\n    File                                     service.wasm\n    Size                                     8 bytes (8 bytes)\n    Code hash (SHA-256 of the stored code)   93a4 4bbb 96c7 5121 8e4c 00d4 79e4 c143 5812 2a38 9acc a162 05b1 e4d0 dc5f 9476\n"),
        "{opened}"
    );

    // Cancelled: nothing sent, nothing said.
    open.press("Esc");
    assert!(open.dummy.did.is_empty() && open.model.message.is_empty());
    assert!(open.text().contains("  @alice runs a service."));

    // Chosen again and confirmed: sent once, and the account runs it.
    let done = open.press("Enter").press("Enter").text();
    assert_eq!(open.dummy.did, ["replace alice service.wasm"]);
    assert!(
        done.contains("  @alice runs a service, since 2026-06-09."),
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
                "  ▾ Details (i)\n    File                                     service.wasm\n"
            )) && opened.contains(&format!("\n    What the network said                    {said}")),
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
        !text.contains("[Services]")
            && !text.contains("Apps you always trust")
            && !text.contains("2048"),
        "{text}"
    );
    assert!(open.press("i").text().contains("2.0 KB (2048 bytes)"));
    // Which hash a request shows: the chain's, of the code as it is stored; no file's. The size is what the
    // app STATED for the code, and is named so: nothing here says the code is a program. Every value
    // starts in one column, and nothing follows the hash.
    let opened = open.text();
    assert!(
        opened.ends_with(&format!(
            "  ▾ Details (i)\n    Asked                                    {}\n    Size stated for the code                 2.0 KB (2048 bytes)\n    Code hash (SHA-256 of the stored code)   abab abab abab abab abab abab abab abab abab abab abab abab abab abab abab abab",
            when(1_780_000_000)
        )),
        "{opened}"
    );
    // No other key answers, and the tabs are not reached past it.
    open.press("Enter").press("Right").press("x").press("Esc");
    assert!(open.dummy.did.is_empty());

    // Allow, this once: not trusted, and the tabs are back.
    let after = open.press("a").text();
    assert_eq!(open.dummy.did, ["answer r1 allow"]);
    assert!(
        after.contains("[Services]") && after.contains("  No app is trusted."),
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
    open.model.present("r2");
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
    open.model.present("gone");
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
    // What both views say in the same words: read from the page's source. (Replacing the program from a file
    // is the terminal's alone now: the page's design has it in the App Store, ui/SPEC.md `services.replace`.
    // The page explains nothing in sentences any more; the terminal's two explaining lines are its own.)
    let page =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../ui/src/page.ts")).unwrap();
    // (Why the person may act as the account: the page's word for "signed in as it", as its table has it.)
    assert!(
        page.contains("    self: \"Signed in\",\n"),
        "the page's ACCESS_WORDS does not say: Signed in"
    );
    for words in ["Apps you always trust", "No app is trusted.", "Don't allow"] {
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
        said += "\n";
        said += &open.press(tab).text();
    }
    // (The whole line under the name is the page's word, and no more.)
    assert!(said.lines().any(|line| line == "  Signed in"), "{said}");
    for words in [
        "The file was checked on this device and is a program. The one that runs now stops being used.",
        "These apps update a service of yours without asking you each time.",
        "No app is trusted.",
        "Replace program",
        "Try again",
        "Not replaced: no",
        "Replace the program of @alice with service.wasm?",
    ] {
        assert!(said.contains(words), "the terminal does not say: {words}\n{said}");
    }
}

#[test]
fn what_is_shown_is_what_the_plugin_last_said_and_the_view_asks_for_nothing_to_be_read() {
    let mut open = Open::new("alice", Dummy::default());
    assert!(open.text().contains("  No app is trusted."));
    // Another app asks, elsewhere: the plugin says so by itself, and the question is on the screen.
    open.dummy.requests.push(request("r9", "shop", "alice"));
    assert!(!open.text().contains("Allow shop"), "nothing was said yet");
    open.pushed();
    assert!(open
        .text()
        .contains("Allow shop to replace the program of alice?"));
    // It is decided elsewhere, and a trust is given elsewhere: the same.
    open.dummy.requests.clear();
    open.dummy.trusted.push(TrustedApp {
        account: "alice".into(),
        app: "market".into(),
        since: 1_779_000_000,
    });
    open.pushed();
    let text = open.text();
    assert!(
        !text.contains("Allow shop") && text.contains("> @market"),
        "{text}"
    );
}

#[test]
fn a_decision_changes_nothing_on_the_screen_until_the_plugin_says_what_became_of_it() {
    let mut open = Open::new(
        "alice",
        Dummy {
            requests: vec![request("r1", "shop", "alice")],
            trusted: vec![TrustedApp {
                account: "alice".into(),
                app: "market".into(),
                since: 1_779_000_000,
            }],
            silent: true,
            ..Dummy::default()
        },
    );
    let pushes = open.pushes;
    // Allowed, and the call is answered; the plugin has not answered the open query anew.
    open.press("a");
    assert_eq!(open.dummy.did, ["answer r1 allow"]);
    assert_eq!(open.pushes, pushes);
    assert!(
        open.text()
            .contains("Allow shop to replace the program of alice?"),
        "the view took the request away itself"
    );
    open.pushed();
    assert!(open.text().contains("[Services]") && open.text().contains("> @market"));
    // The same for a trust that is taken back.
    open.press("x");
    assert_eq!(open.dummy.did[1], "distrust alice market");
    assert!(
        open.text().contains("> @market"),
        "the view took the row away itself"
    );
    open.pushed();
    assert!(open.text().contains("  No app is trusted."));
}

#[test]
fn the_view_says_it_is_not_updating_by_itself_only_while_the_answer_says_so() {
    let mut open = Open::new("alice", Dummy::default());
    let note = format!("\n  {NOT_FOLLOWED}\n");
    assert!(!open.text().contains(&note), "{}", open.text());
    open.dummy.unfollowed = true;
    open.pushed();
    assert!(open.text().contains(&note), "{}", open.text());
    open.dummy.unfollowed = false;
    open.pushed();
    assert!(!open.text().contains(&note));
}

#[test]
fn an_answer_that_cannot_be_read_is_said_and_what_was_shown_stays() {
    let mut open = Open::new(
        "alice",
        Dummy {
            requests: vec![request("r1", "shop", "alice")],
            ..Dummy::default()
        },
    );
    open.model.requests_item(Err("It ended.".into()));
    let text = open.text();
    assert!(
        text.contains("Allow shop to replace") && text.ends_with("\n  It ended."),
        "{text}"
    );
    assert!(open.model.failed);
}

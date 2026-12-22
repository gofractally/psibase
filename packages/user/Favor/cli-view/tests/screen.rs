//! Favor's terminal view without a client or a node: its screen is
//! delivered a size and keys by hand, a fake plugin answers what the view
//! asks, and the frames it sends are read back as text.

use favor_cli_view::__dispatcher as view;
use favor_cli_view::{BALANCE, NO_PEOPLE, PAGE};
use favor_client_api::{self as api, api::args};
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::rt::testing as client;
use psibase_client_plugin::term::{Frame, Key};
use psibase_client_plugin::{Connection, Edge, Page, PageInfo};

const PLUGIN: &str = "favor";
/// The secret of 32 bytes 0x5e as a person reads and types it, and a private
/// key of the same bytes as wallets write one: an independent program's
/// texts (Python's hashlib and integers), not this crate's own.
const SECRET_5E: &str = "3MnfsPUEeohugugWiQn8SVWDy3TV8Ux4xgZiLi8mKxcFZW8GPh3";
const KEY_5E: &str = "KzP9im5PQnHY5AHxEAqz1cJEfZVjaJ6DvPkwvLem8S9sbbSozvrb";

/// Units of the plugin's list, by their codes: one of each number of
/// places these screens show.
const JPY: u16 = 392;
const USD: u16 = 840;
const PSI: u16 = 1002;
const HOUR: u16 = 1003;
/// One PSI, in its smallest steps (4 places).
const P: u64 = 10_000;

fn units() -> Vec<api::Unit> {
    [
        (JPY, "JPY", "Yen", 0),
        (414, "KWD", "Kuwaiti Dinar", 3),
        (USD, "USD", "US Dollar", 2),
        (1000, "BTC", "Bitcoin", 8),
        (PSI, "PSI", "PSI", 4),
        (HOUR, "HOUR", "hour", 2),
    ]
    .into_iter()
    .map(|(code, letters, name, places)| api::Unit {
        code,
        letters: letters.into(),
        name: name.into(),
        places,
    })
    .collect()
}

/// An amount as the fake plugin's sentences say it, as the real one's do.
fn said(amount: u64, unit: u16) -> String {
    let unit = units().into_iter().find(|u| u.code == unit).expect("unit");
    format!("{} {}", api::shown(amount, unit.places), unit.letters)
}

/// Words no screen of this app says.
const NEVER: &[&str] = &["debt", "owe", "iou", "collect", "repay", "credit"];

/// The fake plugin: what it holds, what it was asked, what it refuses.
#[derive(Default)]
struct World {
    ties: Vec<api::Tie>,
    /// The newest first, as the plugin gives them.
    entries: Vec<api::Entry>,
    requests: Vec<api::Request>,
    settings: api::Settings,
    /// What those who pass a favor on keep, in the next quote.
    fee: u64,
    refuse: Option<(&'static str, &'static str)>,
    /// How many references the plugin has given (`reference`): each is
    /// 16 bytes of that count here, so that a test can tell them apart.
    given: u8,
    asked: Vec<Envelope>,
    frame: Option<Frame>,
    /// Every screen that was shown.
    shown: Vec<String>,
    /// The client's status line, as the view last set it.
    hint: String,
}

fn ok<T: psio::pssz::PsszPack<psio::Pssz>>(value: &T) -> Result<Vec<u8>, String> {
    Ok(psio::to_pssz(value))
}

/// A page of `rows` as the plugin answers it: a cursor is a row's number.
fn page_of<T: Clone>(rows: &[T], page: &Page) -> Connection<T> {
    let from = page.after.as_ref().map_or(0, |cursor| {
        cursor.parse::<usize>().expect("a cursor the plugin gave") + 1
    });
    let size = page.first.expect("the view pages forward") as usize;
    let to = (from + size).min(rows.len());
    Connection {
        edges: (from..to)
            .map(|n| Edge {
                node: rows[n].clone(),
                cursor: n.to_string(),
            })
            .collect(),
        page_info: PageInfo {
            has_next_page: to < rows.len(),
            has_previous_page: from > 0,
            start_cursor: if from < to {
                from.to_string()
            } else {
                String::new()
            },
            end_cursor: if from < to {
                (to - 1).to_string()
            } else {
                String::new()
            },
        },
        block: 7,
    }
}

fn done(text: impl Into<String>) -> api::Done {
    api::Done {
        text: text.into(),
        block: 8,
        transaction: "ab".repeat(32),
        reference: None,
    }
}

impl World {
    fn answer(&mut self, e: &Envelope) -> Result<Vec<u8>, String> {
        if let Some((method, words)) = self.refuse {
            if e.method == method {
                return Err(words.to_string());
            }
        }
        let b = &e.body[..];
        match e.method.as_str() {
            "units" => ok(&units()),
            "people" => ok(&page_of(
                &self.ties,
                &psio::from_pssz::<args::people>(b).unwrap().page,
            )),
            "history" => ok(&page_of(
                &self.entries,
                &psio::from_pssz::<args::history>(b).unwrap().page,
            )),
            "requests" => ok(&page_of(
                &self.requests,
                &psio::from_pssz::<args::requests>(b).unwrap().page,
            )),
            "settings" => ok(&self.settings),
            "quote" => {
                let a = psio::from_pssz::<args::quote>(b).unwrap();
                ok(&api::Quote {
                    payee: a.payee,
                    unit: a.unit,
                    amount: a.amount,
                    fee: self.fee,
                    total: a.amount + self.fee,
                    expires_at: 1_797_516_300,
                    reference: [0x5a; 16],
                    encoded_route: b"sealed".to_vec(),
                })
            }
            "record_favor" => {
                let a = psio::from_pssz::<args::record_favor>(b).unwrap();
                // As the service: the balance moves in the payee's favor.
                if let Some(tie) = self
                    .ties
                    .iter_mut()
                    .find(|tie| tie.peer == a.quote.payee && tie.unit == a.quote.unit)
                {
                    tie.shown_to_you = a.quote.amount;
                }
                ok(&done(format!(
                    "Recorded: a favor of {} that @{} showed you.",
                    said(a.quote.amount, a.quote.unit),
                    a.quote.payee
                )))
            }
            "extend" => {
                let a = psio::from_pssz::<args::extend>(b).unwrap();
                match self
                    .ties
                    .iter_mut()
                    .find(|tie| tie.peer == a.peer && tie.unit == a.unit)
                {
                    Some(tie) => {
                        (tie.you_extend, tie.your_fee_ppm, tie.your_forwarding) =
                            (a.amount, a.fee_ppm, a.forwarding)
                    }
                    None => self.ties.push(api::Tie {
                        peer: a.peer.clone(),
                        unit: a.unit,
                        you_extend: a.amount,
                        your_fee_ppm: a.fee_ppm,
                        your_forwarding: a.forwarding,
                        ..tie("", 0, 0, 0)
                    }),
                }
                ok(&done(if a.amount == 0 {
                    format!("Your good will to @{} in {} has ended. What is on record between you stays.", a.peer, said(0, a.unit).rsplit_once(' ').unwrap().1)
                } else {
                    format!(
                        "You extend @{} good will of {}.",
                        a.peer,
                        said(a.amount, a.unit)
                    )
                }))
            }
            "reference" => {
                self.given += 1;
                ok(&[self.given; 16])
            }
            "record_return" => {
                let a = psio::from_pssz::<args::record_return>(b).unwrap();
                ok(&done(format!(
                    "Recorded: @{} returned a favor of {}.",
                    a.peer,
                    said(a.amount, a.unit)
                )))
            }
            "set_receiving" => {
                self.settings.request_only = psio::from_pssz::<args::set_receiving>(b)
                    .unwrap()
                    .request_only;
                ok(&done("From now on a favor you showed somebody is recorded only against a request of yours."))
            }
            "create_request" => {
                let a = psio::from_pssz::<args::create_request>(b).unwrap();
                let (hash, secret) = ([0xc0; 32], [0x5e; 32]);
                let expires_at = self.settings.server_time + a.valid_seconds;
                self.requests.insert(
                    0,
                    api::Request {
                        hash,
                        unit: a.unit,
                        amount: a.amount,
                        expires_at,
                        from: a.from,
                        secret: Some(secret),
                        ..Default::default()
                    },
                );
                ok(&api::Made {
                    done: done("Request made. Give its secret to the person it is for."),
                    hash,
                    secret,
                    expires_at,
                })
            }
            "revoke_request" => {
                // The chain deletes a withdrawn request: it is listed no more.
                let hash = psio::from_pssz::<args::revoke_request>(b).unwrap().hash;
                let listed = self.requests.len();
                self.requests.retain(|request| request.hash != hash);
                assert_eq!(self.requests.len() + 1, listed, "a request");
                ok(&done("Request revoked: it cannot be used any more."))
            }
            other => panic!("the view asked its plugin for {other}"),
        }
    }

    /// Answers what the view asks until it asks nothing more.
    fn pump(&mut self) {
        loop {
            let sent = client::sent();
            if sent.is_empty() {
                break;
            }
            for e in sent {
                // A view sends to its own app's plugin and to the screen, nothing else.
                assert!(e.to == HOST || e.to == PLUGIN, "{e:?}");
                if e.to == HOST {
                    match e.method.as_str() {
                        "frame" => {
                            self.frame = Some(psio::from_pssz::<(Frame,)>(&e.body).unwrap().0)
                        }
                        "hint" => self.hint = psio::from_pssz::<(String,)>(&e.body).unwrap().0,
                        "quit" => self.asked.push(e),
                        other => panic!("the view asked its client for {other}"),
                    }
                    continue;
                }
                match self.answer(&e) {
                    Ok(body) => client::reply(view, e.request, OK, body),
                    Err(words) => {
                        client::reply(view, e.request, ERROR, psio::to_pssz(&words.to_string()))
                    }
                }
                self.asked.push(e);
            }
        }
        if self.frame.is_some() {
            let screen = self.screen();
            let said = screen.to_lowercase();
            for word in NEVER {
                assert!(
                    !said.split(|c: char| !c.is_alphabetic()).any(|w| w == *word
                        || w.strip_suffix('s') == Some(word)
                        || w.strip_suffix("ed") == Some(word)),
                    "the screen says {word:?}:\n{screen}"
                );
            }
            self.shown.push(screen);
        }
    }

    fn open(mut self) -> World {
        client::reset();
        client::login(view, "alice", PLUGIN, "c0ffee");
        assert!(
            client::sent().is_empty(),
            "a view does nothing until it has a screen"
        );
        client::request(view, HOST, 0, "resize", psio::to_pssz(&(150u16, 34u16)));
        self.pump();
        // The units are asked for once, before anything is shown in them.
        assert_eq!(self.commands(), ["units", "people", "settings"]);
        self.asked.clear();
        self
    }

    fn key(&mut self, code: &str) {
        let key = Key {
            code: code.to_string(),
            ctrl: false,
            alt: false,
        };
        client::request(view, HOST, 0, "key", psio::to_pssz(&(key,)));
        self.pump();
    }

    fn type_in(&mut self, text: &str) {
        for c in text.chars() {
            self.key(&c.to_string());
        }
    }

    /// What the plugin was asked, in order.
    fn commands(&self) -> Vec<&str> {
        self.asked
            .iter()
            .filter(|e| e.to == PLUGIN)
            .map(|e| e.method.as_str())
            .collect()
    }

    fn last(&self, method: &str) -> &Envelope {
        self.asked
            .iter()
            .rev()
            .find(|e| e.to == PLUGIN && e.method == method)
            .unwrap_or_else(|| panic!("{method} was not asked: {:?}", self.commands()))
    }

    fn hint(&self) -> String {
        self.hint.clone()
    }

    /// Whether a row of the screen begins with `text`.
    fn row_begins(&self, text: &str) -> bool {
        self.screen()
            .lines()
            .any(|line| line.trim_start().starts_with(text))
    }

    fn screen(&self) -> String {
        let frame = self.frame.as_ref().expect("a frame");
        let mut rows = vec![vec![' '; frame.cols as usize]; frame.rows as usize];
        for run in &frame.runs {
            for (i, ch) in run.text.chars().enumerate() {
                if let Some(cell) = rows[run.y as usize].get_mut(run.x as usize + i) {
                    *cell = ch;
                }
            }
        }
        rows.into_iter()
            .map(|r| r.into_iter().collect::<String>().trim_end().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The screen's text with its line breaks taken out: a long line is wrapped.
    fn flat(&self) -> String {
        self.screen()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The line of the screen that has `text`, its runs of spaces made one.
    fn line(&self, text: &str) -> String {
        let screen = self.screen();
        screen
            .lines()
            .find(|l| l.contains(text))
            .unwrap_or_else(|| panic!("{text:?} is not shown:\n{screen}"))
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }
}

fn tie(peer: &str, unit: u16, shown_to_you: u64, shown_by_you: u64) -> api::Tie {
    api::Tie {
        peer: peer.into(),
        unit,
        shown_to_you,
        shown_by_you,
        you_extend: 0,
        they_extend: 0,
        can_flow_to_you: 0,
        can_flow_to_them: 0,
        your_fee_ppm: 0,
        their_fee_ppm: 0,
        your_forwarding: true,
        their_forwarding: true,
    }
}

fn entry(id: u32, kind: u8, peer: &str, amount: u64, memo: &str) -> api::Entry {
    api::Entry {
        id: u64::from(id),
        kind,
        unit: PSI,
        peer: peer.into(),
        amount,
        earned: 0,
        memo: memo.into(),
        time: 1_797_516_300,
        ..Default::default()
    }
}

/// A newcomer (alice) whom dan invited with 200 PSI, and who has shown bob
/// favors of 3.5 hours, with good will of 10 hours each way. An hour has
/// two places: 3.5 of them is 350.
fn world() -> World {
    // The newcomer's own side of the invite's tie is not set: it extends
    // nothing, keeps nothing and passes nothing on.
    let invited = api::Tie {
        they_extend: 200 * P,
        can_flow_to_them: 200 * P,
        your_forwarding: false,
        ..tie("dan", PSI, 200 * P, 0)
    };
    let friend = api::Tie {
        you_extend: 1000,
        they_extend: 1000,
        can_flow_to_you: 1350,
        can_flow_to_them: 650,
        your_fee_ppm: 2500,
        their_forwarding: false,
        ..tie("bob", HOUR, 0, 350)
    };
    World {
        ties: vec![friend, invited],
        entries: vec![
            api::Entry {
                unit: HOUR,
                ..entry(
                    9,
                    api::kind::SHOWN_BY_YOU,
                    "bob",
                    350,
                    "helped move the piano",
                )
            },
            api::Entry {
                from: "carol".into(),
                to: "erin".into(),
                peer: String::new(),
                earned: P / 4,
                ..entry(5, api::kind::PASSED_ON, "", 10 * P, "")
            },
            entry(1, api::kind::INVITE_SHOWN_TO_YOU, "dan", 200 * P, ""),
        ],
        settings: api::Settings {
            request_only: false,
            routing_ready: true,
            server_time: 1_797_516_300,
        },
        fee: 0,
        ..World::default()
    }
}

#[test]
fn the_people_are_listed_each_with_its_figures() {
    let w = world().open();
    assert!(w.screen().contains(BALANCE));
    // The figures, in the order of the heading.
    assert_eq!(
        w.line("Person"),
        "Person Unit Showed you You showed You extend They extend Can flow to you Can flow back"
    );
    // An amount is written with its unit's places: 350 of the hour's
    // smallest steps is 3.50, and a whole number of a unit has no fraction.
    assert_eq!(
        w.line("@bob"),
        "> @bob HOUR 0.00 3.50 10.00 10.00 13.50 6.50"
    );
    assert_eq!(
        w.line("@dan"),
        "@dan PSI 200.00 0.00 0.00 200.00 0.00 200.00"
    );
    assert!(w.hint().contains("e: extend good will") && w.hint().contains("f: record a favor"));
}

#[test]
fn somebody_new_is_told_how_to_begin() {
    let w = World {
        ties: vec![],
        entries: vec![],
        ..world()
    }
    .open();
    assert!(w.screen().contains(NO_PEOPLE));
}

#[test]
fn one_person_is_shown_in_full() {
    let mut w = world().open();
    w.key("Down");
    w.key("Enter");
    assert!(
        w.commands().is_empty(),
        "a person is shown from what was read"
    );
    assert_eq!(w.line("@dan ·"), "@dan · PSI");
    assert!(w
        .screen()
        .contains("Favor @dan showed you: 200.00 PSI. Return the favor when you can."));
    assert_eq!(
        w.line("Favors they have shown you"),
        "Favors they have shown you 200.00 PSI"
    );
    assert_eq!(
        w.line("Favors you have shown them"),
        "Favors you have shown them 0.00 PSI"
    );
    assert_eq!(
        w.line("Good will you extend"),
        "Good will you extend 0.00 PSI yours to set: e"
    );
    assert_eq!(
        w.line("Good will they extend"),
        "Good will they extend 200.00 PSI theirs to set"
    );
    assert_eq!(
        w.line("Can flow to you"),
        "Can flow to you 0.00 PSI how much more favor they can show you"
    );
    assert_eq!(
        w.line("Can flow back to @dan"),
        "Can flow back to @dan 200.00 PSI how much favor you can show them"
    );
    // The other one: what is kept and passed on, each side's own.
    w.key("Esc");
    w.key("Up");
    w.key("Enter");
    assert!(w
        .screen()
        .contains("Favors you have shown @bob: 3.50 HOUR. @bob can return the favor."));
    assert!(w
        .flat()
        .contains("toward @bob: yes; you keep 2500 millionths of each."));
    assert!(w
        .flat()
        .contains("By way of @bob toward you: no; they keep 0 millionths."));
}

#[test]
fn a_long_list_is_read_a_page_at_a_time() {
    let ties: Vec<api::Tie> = (0..PAGE + 5)
        .map(|n| tie(&format!("friend{n:02}"), HOUR, 0, 100))
        .collect();
    let mut w = World { ties, ..world() }.open();
    assert!(w.screen().contains("There are more: m reads on."));
    for _ in 0..PAGE - 1 {
        w.key("Down");
    }
    assert!(w.line(&format!("friend{:02}", PAGE - 1)).starts_with('>'));
    w.key("Down");
    assert!(
        w.line(&format!("friend{:02}", PAGE - 1)).starts_with('>'),
        "nothing beyond what was read"
    );
    w.key("m");
    assert_eq!(w.commands(), ["people"]);
    let asked = psio::from_pssz::<args::people>(&w.last("people").body)
        .unwrap()
        .page;
    assert_eq!(asked, Page::after(PAGE, (PAGE - 1).to_string()));
    assert!(!w.screen().contains("There are more"));
    for _ in 0..5 {
        w.key("Down");
    }
    assert!(w.line(&format!("friend{:02}", PAGE + 4)).starts_with('>'));
}

#[test]
fn the_history_says_each_entry_in_a_sentence() {
    let mut w = world().open();
    w.key("h");
    assert_eq!(w.commands(), ["history"]);
    assert_eq!(
        psio::from_pssz::<args::history>(&w.last("history").body)
            .unwrap()
            .page,
        Page::first(PAGE)
    );
    let screen = w.flat();
    assert!(
        screen.contains(
            "9 2026-12-17 14:05 UTC You showed @bob a favor of 3.50 HOUR “helped move the piano”"
        ),
        "{screen}"
    );
    assert!(screen.contains("5 2026-12-17 14:05 UTC A favor of 10.00 PSI went by way of you, from @carol to @erin; you kept 0.25"), "{screen}");
    // An invite's entry is told as what it was; its note is not repeated.
    assert!(screen.contains("1 2026-12-17 14:05 UTC @dan invited you: the fuel and the welcome gift your account began with, a favor of 200.00 PSI"), "{screen}");
    assert!(!screen.contains("Invite: fuel"));
    w.key("Esc");
    assert!(w.screen().contains("Person"));
}

/// The one who records a favor reads the favor's size, as the one who
/// showed it does; where those on the way kept a part, that is said after
/// it, with what was put on the recorder's side.
#[test]
fn a_favor_others_kept_a_part_of_says_its_size_and_what_was_kept() {
    let mut world = world();
    world.entries = vec![
        api::Entry {
            received: 10 * P + 100,
            sent: 10 * P + 2_200,
            ..entry(
                12,
                api::kind::SHOWN_TO_YOU,
                "carol",
                10 * P + 100,
                "the long ladder",
            )
        },
        // Nobody kept anything on the way: nothing more is said.
        api::Entry {
            received: 3 * P,
            sent: 3 * P,
            ..entry(11, api::kind::SHOWN_TO_YOU, "bob", 3 * P, "tea")
        },
    ];
    let mut w = world.open();
    w.key("h");
    let screen = w.flat();
    assert!(screen.contains("12 2026-12-17 14:05 UTC @carol showed you a favor of 10.01 PSI “the long ladder”; 0.21 PSI was kept on the way: 10.22 PSI is on your side"), "{screen}");
    assert!(
        screen.contains("11 2026-12-17 14:05 UTC @bob showed you a favor of 3.00 PSI “tea”"),
        "{screen}"
    );
    assert_eq!(screen.matches("was kept on the way").count(), 1, "{screen}");
}

#[test]
fn older_history_is_read_on_request() {
    let entries: Vec<api::Entry> = (0..PAGE + 3)
        .rev()
        .map(|n| entry(n + 1, api::kind::SHOWN_TO_YOU, "bob", P, ""))
        .collect();
    let mut w = World { entries, ..world() }.open();
    w.key("h");
    assert!(w.screen().contains("There are older ones: m reads on."));
    w.asked.clear();
    w.key("m");
    assert_eq!(
        psio::from_pssz::<args::history>(&w.last("history").body)
            .unwrap()
            .page,
        Page::after(PAGE, (PAGE - 1).to_string())
    );
    // The first of the older ones is at the top; the oldest is there.
    assert!(
        w.row_begins("3 ") && w.row_begins("1 ") && !w.row_begins("4 "),
        "{}",
        w.screen()
    );
    assert!(!w.screen().contains("There are older ones"));
}

#[test]
fn good_will_is_extended_to_somebody_new() {
    let mut w = world().open();
    w.key("e");
    assert!(w.screen().contains("Extend good will"));
    assert!(w
        .flat()
        .contains("It is yours alone to set, and it binds nobody."));
    // The unit begins as the one an invite's favor is in.
    assert_eq!(w.line("Unit"), "Unit PSI");
    w.type_in("carol");
    w.key("Tab");
    w.key("Tab");
    w.type_in("50");
    w.key("Enter");
    let a = psio::from_pssz::<args::extend>(&w.last("extend").body).unwrap();
    // What was typed went to the plugin as a unit's code and a whole
    // number of its smallest steps.
    assert_eq!(
        (a.peer.as_str(), a.unit, a.amount, a.fee_ppm, a.forwarding),
        ("carol", PSI, 50 * P, 0, true)
    );
    // What is shown was read again, and the plugin's sentence is said.
    assert_eq!(w.commands(), ["extend", "people", "settings"]);
    assert!(w
        .screen()
        .contains("You extend @carol good will of 50.00 PSI."));
    assert_eq!(
        w.line("@carol"),
        "@carol PSI 0.00 0.00 50.00 0.00 0.00 0.00"
    );
}

#[test]
fn good_will_is_changed_and_ended_from_the_persons_own_screen() {
    let mut w = world().open();
    w.key("Enter");
    w.key("e");
    // What is there now is what the form begins with.
    assert_eq!(w.line("Person"), "Person bob");
    assert_eq!(
        w.line("Good will (0 ends it)"),
        "Good will (0 ends it) 10.00"
    );
    assert_eq!(
        w.line("You keep (millionths)"),
        "You keep (millionths) 2500"
    );
    for _ in 0..2 {
        w.key("Tab");
    }
    // (What is there is written by the one rule: `10.00`, five keys.)
    for _ in 0.."10.00".len() {
        w.key("Backspace");
    }
    w.type_in("25");
    w.key("Tab");
    w.key("Tab");
    w.key("Backspace");
    w.type_in("n");
    w.key("Enter");
    let a = psio::from_pssz::<args::extend>(&w.last("extend").body).unwrap();
    assert_eq!(
        (a.peer.as_str(), a.unit, a.amount, a.fee_ppm, a.forwarding),
        ("bob", HOUR, 2500, 2500, false)
    );
    assert!(w
        .screen()
        .contains("You extend @bob good will of 25.00 HOUR."));

    // Ending it is asked once more, and any other key leaves it.
    w.key("Enter");
    w.asked.clear();
    w.key("x");
    assert!(w.flat().contains(
        "End the good will you extend @bob in HOUR? What is on record between you stays. y: yes"
    ));
    w.key("n");
    assert!(w.commands().is_empty() && w.screen().contains("Nothing was changed."));
    w.key("x");
    w.key("y");
    let a = psio::from_pssz::<args::extend>(&w.last("extend").body).unwrap();
    assert_eq!(
        (a.peer.as_str(), a.unit, a.amount, a.fee_ppm, a.forwarding),
        ("bob", HOUR, 0, 2500, false),
        "what is kept and passed on stays as it was"
    );
    assert!(w
        .flat()
        .contains("Your good will to @bob in HOUR has ended."));
}

#[test]
fn a_favor_is_quoted_first_and_recorded_on_a_yes() {
    let mut w = world().open();
    w.key("Down");
    w.key("Enter");
    w.key("f");
    assert!(w.screen().contains("Record a favor somebody showed you"));
    assert_eq!(
        w.line("Who showed you the favor"),
        "Who showed you the favor dan"
    );
    w.type_in("12");
    w.key("Tab");
    w.type_in("lunch");
    w.key("Enter");
    assert_eq!(
        w.commands(),
        ["quote"],
        "nothing is recorded before the yes"
    );
    let q = psio::from_pssz::<args::quote>(&w.last("quote").body).unwrap();
    assert_eq!(
        (q.payee.as_str(), q.unit, q.amount, q.request_secret),
        ("dan", PSI, 12 * P, None)
    );
    let screen = w.flat();
    assert!(screen.contains("Record this favor? @dan showed you a favor of 12.00 PSI. It is recorded directly between the two of you. Note: “lunch”"), "{screen}");
    assert!(w.hint().contains("y: record it"));

    // Back, and nothing was recorded; again, and a yes records what was quoted.
    w.key("Esc");
    assert!(w.screen().contains("Record a favor somebody showed you"));
    w.key("Enter");
    w.key("y");
    assert_eq!(
        w.commands(),
        ["quote", "quote", "record_favor", "people", "settings"]
    );
    let a = psio::from_pssz::<args::record_favor>(&w.last("record_favor").body).unwrap();
    assert_eq!(
        (
            a.quote.payee.as_str(),
            a.quote.unit,
            a.quote.amount,
            a.quote.total,
            &a.quote.encoded_route[..],
            a.memo.as_str()
        ),
        ("dan", PSI, 12 * P, 12 * P, &b"sealed"[..], "lunch")
    );
    assert_eq!(
        a.quote.reference, [0x5a; 16],
        "the quote's own reference, as the plugin gave it"
    );
    assert!(w
        .screen()
        .contains("Recorded: a favor of 12.00 PSI that @dan showed you."));
}

#[test]
fn a_favor_that_goes_by_way_of_others_says_what_they_keep() {
    let mut w = World {
        fee: P / 2,
        ..world()
    }
    .open();
    w.key("f");
    w.type_in("erin");
    w.key("Tab");
    w.key("Tab");
    w.type_in("4");
    w.key("Tab");
    w.key("Tab");
    w.type_in(SECRET_5E);
    w.key("Enter");
    let q = psio::from_pssz::<args::quote>(&w.last("quote").body).unwrap();
    assert_eq!(
        (q.payee.as_str(), q.request_secret),
        ("erin", Some([0x5e; 32])),
        "the secret a person pasted in its written form is handed on as its 32 bytes"
    );
    assert!(
        w.flat()
            .contains("It goes by way of others, who keep 0.50 PSI: 4.50 PSI is put on your side."),
        "{}",
        w.screen()
    );
}

/// The favor form with what is typed into its secret field, entered: the
/// world after it, and how much had been asked of anybody BEFORE the first
/// character of it was typed. (One world a test: the view's state is the
/// thread's.)
fn typed_as_a_secret(typed: &str) -> (World, usize) {
    let mut w = world().open();
    w.key("f");
    w.type_in("erin");
    w.key("Tab");
    w.key("Tab");
    w.type_in("4");
    w.key("Tab");
    w.key("Tab");
    let before = w.asked.len();
    w.type_in(typed);
    w.key("Enter");
    (w, before)
}

/// The row of the favor form that the secret is typed in, as it is drawn
fn secret_row(w: &World) -> String {
    w.screen()
        .lines()
        .find(|line| line.trim_start().starts_with("Request secret"))
        .expect("the form is still open")
        .trim()
        .to_string()
}

#[test]
fn sixty_four_hex_digits_are_not_read_as_a_secret_and_nothing_is_asked() {
    let (w, before) = typed_as_a_secret(&"5e".repeat(32));
    assert!(
        w.flat().contains(
            "That is not a request's secret: one is 51 letters and digits and begins with 3."
        ),
        "{}",
        w.flat()
    );
    assert_eq!(w.asked.len(), before, "{:?}", w.commands());
}

#[test]
fn a_secret_with_one_character_wrong_is_refused_before_anything_is_asked() {
    let wrong = SECRET_5E.replacen("ugug", "ugvg", 1);
    let (w, before) = typed_as_a_secret(&wrong);
    assert!(
        w.flat()
            .contains("That is not a request's secret: a character in it is wrong or missing."),
        "{}",
        w.flat()
    );
    assert_eq!(w.asked.len(), before, "{:?}", w.commands());
    // It stays in its box, for the person to mend the character.
    assert!(secret_row(&w).ends_with(&wrong), "{}", secret_row(&w));
}

/// The screen says "It was not sent anywhere; keep it to yourself", and
/// that is so: from the first character of the key on, the view asks
/// NOTHING of anybody (no quote, no read: nothing that could carry the key
/// or anything made from it), and after the refusal it has nothing of it
/// left: the box is empty, no screen drawn from then on shows any of it,
/// and what is typed next stands alone.
#[test]
fn a_private_key_pasted_as_a_secret_is_said_to_be_one_and_goes_nowhere() {
    let (mut w, before) = typed_as_a_secret(KEY_5E);
    let screen = w.flat();
    assert!(
        screen.contains("That looks like a private key, not a request's secret. It was not sent anywhere; keep it to yourself."),
        "{screen}"
    );
    assert_eq!(w.asked.len(), before, "{:?}", w.commands());
    // Nothing of it is drawn any more.
    for at in 0..=KEY_5E.len() - 8 {
        assert!(!screen.contains(&KEY_5E[at..at + 8]), "{screen}");
    }
    assert_eq!(secret_row(&w), "Request secret (if any)");
    // And nothing of it is kept: a secret typed now is read as itself, and
    // only its own 32 bytes are handed on.
    let drawn = w.shown.len();
    w.type_in(SECRET_5E);
    w.key("Enter");
    let q = psio::from_pssz::<args::quote>(&w.last("quote").body).unwrap();
    assert_eq!(q.request_secret, Some([0x5e; 32]));
    for screen in &w.shown[drawn..] {
        assert!(!screen.contains(&KEY_5E[..8]) && !screen.contains(&KEY_5E[44..]));
    }
    assert!(w
        .asked
        .iter()
        .all(|e| !contains(&e.body, KEY_5E.as_bytes())));
}

/// The sentence a pasted private key is answered with.
const A_PRIVATE_KEY: &str = "That looks like a private key, not a request's secret. It was not sent anywhere; keep it to yourself.";

/// What must be so after a private key was pasted into the secret's box and
/// entered, whatever else of the form is wrong: it is named, its box is
/// empty, nothing of it is drawn, and nothing was asked of anybody since
/// `before`.
fn the_key_was_named_and_is_gone(w: &World, before: usize) {
    let screen = w.flat();
    assert!(screen.contains(A_PRIVATE_KEY), "{screen}");
    assert_eq!(secret_row(w), "Request secret (if any)");
    for at in 0..=KEY_5E.len() - 8 {
        assert!(!screen.contains(&KEY_5E[at..at + 8]), "{screen}");
    }
    assert_eq!(w.asked.len(), before, "{:?}", w.commands());
}

/// THE SECRET'S BOX IS READ BEFORE THE REST OF THE FORM IS JUDGED: a
/// private key pasted while the amount is still empty is named and taken
/// out of its box, and is not left drawn behind the amount's refusal.
#[test]
fn a_private_key_pasted_with_no_amount_yet_is_named_and_taken_out_of_its_box() {
    let mut w = world().open();
    w.key("f");
    w.type_in("erin");
    // (The unit as it opened, NO AMOUNT, no note.)
    for _ in 0..4 {
        w.key("Tab");
    }
    let before = w.asked.len();
    w.type_in(KEY_5E);
    w.key("Enter");
    the_key_was_named_and_is_gone(&w, before);
}

/// And with a unit that is none of Favor's.
#[test]
fn a_private_key_pasted_with_a_unit_that_is_none_is_named_and_taken_out_of_its_box() {
    let mut w = world().open();
    w.key("f");
    w.type_in("erin");
    w.key("Tab");
    for _ in 0..3 {
        w.key("Backspace");
    }
    w.type_in("NOPE");
    w.key("Tab");
    w.type_in("4");
    w.key("Tab");
    w.key("Tab");
    let before = w.asked.len();
    w.type_in(KEY_5E);
    w.key("Enter");
    the_key_was_named_and_is_gone(&w, before);
}

/// THE SECRET'S TEXT IS NOT KEPT ONCE A QUOTE HAS COME OF IT. Going back
/// from the quote, its box is empty and nothing of it is drawn; the screen
/// says so, so that asking again is not, unnoticed, asking outside the
/// request; pasted again, it is asked under again.
#[test]
fn a_secrets_text_is_taken_out_of_its_box_once_its_quote_has_come_and_going_back_says_so() {
    let (mut w, _) = typed_as_a_secret(SECRET_5E);
    let q = psio::from_pssz::<args::quote>(&w.last("quote").body).unwrap();
    assert_eq!(q.request_secret, Some([0x5e; 32]));
    let drawn = w.shown.len();
    w.key("Esc");
    assert_eq!(secret_row(&w), "Request secret (if any)");
    let screen = w.flat();
    assert!(
        screen.contains(
            "The request's secret is not kept: paste it again to ask under that request."
        ),
        "{screen}"
    );
    for screen in &w.shown[drawn..] {
        for at in 0..=SECRET_5E.len() - 8 {
            assert!(!screen.contains(&SECRET_5E[at..at + 8]), "{screen}");
        }
    }
    w.type_in(SECRET_5E);
    w.key("Enter");
    let q = psio::from_pssz::<args::quote>(&w.last("quote").body).unwrap();
    assert_eq!(q.request_secret, Some([0x5e; 32]));
}

/// Going back from a quote that had no secret says nothing of one.
#[test]
fn going_back_from_a_quote_that_had_no_secret_says_nothing_of_one() {
    let (mut w, _) = typed_as_a_secret("");
    let q = psio::from_pssz::<args::quote>(&w.last("quote").body).unwrap();
    assert_eq!(q.request_secret, None);
    w.key("Esc");
    assert!(!w.flat().contains("secret is not kept"), "{}", w.flat());
    assert_eq!(secret_row(&w), "Request secret (if any)");
}

/// Whether `part` is somewhere in `bytes`
fn contains(bytes: &[u8], part: &[u8]) -> bool {
    bytes.windows(part.len()).any(|window| window == part)
}

#[test]
fn a_favor_returned_is_recorded() {
    let mut w = world().open();
    w.key("Enter");
    w.key("t");
    assert!(w.screen().contains("Record a favor returned"));
    assert!(w
        .flat()
        .contains("It lowers the favors you have shown them, and cannot be more than those."));
    w.type_in("1.5");
    w.key("Enter");
    let a = psio::from_pssz::<args::record_return>(&w.last("record_return").body).unwrap();
    // The view made no reference: it asked the plugin for one, and
    // handed that one back.
    assert_eq!(
        (a.peer.as_str(), a.unit, a.amount, a.reference),
        ("bob", HOUR, 150, [1; 16])
    );
    let asked = w.commands();
    let at = |method: &str| asked.iter().position(|command| *command == method);
    assert!(at("reference") < at("record_return") && at("reference").is_some());
    assert!(w
        .screen()
        .contains("Recorded: @bob returned a favor of 1.50 HOUR."));
}

/// One return is one reference: a try that failed is tried again under
/// the SAME one (so that the service records it once), and the next
/// return is given another.
#[test]
fn a_return_tried_again_is_sent_under_the_same_reference() {
    let mut w = World {
        refuse: Some(("record_return", "the node could not be reached")),
        ..world()
    }
    .open();
    w.key("Enter");
    w.key("t");
    w.type_in("1.5");
    w.key("Enter");
    assert!(w.flat().contains("the node could not be reached"));
    assert!(
        w.screen().contains("Record a favor returned"),
        "the form is still there"
    );
    w.refuse = None;
    w.key("Enter");
    assert!(w
        .screen()
        .contains("Recorded: @bob returned a favor of 1.50 HOUR."));
    let references = |w: &World| -> Vec<[u8; 16]> {
        w.asked
            .iter()
            .filter(|e| e.to == PLUGIN && e.method == "record_return")
            .map(|e| {
                psio::from_pssz::<args::record_return>(&e.body)
                    .unwrap()
                    .reference
            })
            .collect()
    };
    assert_eq!(
        references(&w),
        [[1; 16], [1; 16]],
        "both tries under one reference"
    );
    assert_eq!(
        w.commands()
            .iter()
            .filter(|command| **command == "reference")
            .count(),
        1,
        "asked of the plugin once"
    );
    // Another return is another thing to record: another reference.
    w.key("Enter");
    w.key("t");
    w.type_in("0.5");
    w.key("Enter");
    assert_eq!(references(&w)[2], [2; 16]);
}

/// A request is listed while it can be used, and after it ran out until
/// it is withdrawn: those are the two states there are (by the chain's
/// time). One that ran out is withdrawn as any other, and is gone.
#[test]
fn a_request_that_ran_out_is_listed_until_it_is_withdrawn() {
    let mut world = world();
    let now = world.settings.server_time;
    world.requests = vec![
        api::Request {
            hash: [0xa1; 32],
            unit: PSI,
            amount: 5 * P,
            expires_at: now - 1,
            ..Default::default()
        },
        api::Request {
            hash: [0xb2; 32],
            unit: PSI,
            expires_at: now + 600,
            from: "bob".into(),
            ..Default::default()
        },
    ];
    let mut w = world.open();
    w.key("q");
    assert_eq!(w.line("State"), "Request State Amount For Good until");
    assert!(w
        .line("a1a1a1a1a1a1")
        .starts_with("> a1a1a1a1a1a1 ran out 5.00 PSI anybody"));
    assert!(w
        .line("b2b2b2b2b2b2")
        .starts_with("b2b2b2b2b2b2 open any PSI @bob"));
    w.key("v");
    assert!(w
        .flat()
        .contains("Revoke request a1a1a1a1a1a1? It cannot be used any more. y: yes"));
    w.key("y");
    assert_eq!(
        psio::from_pssz::<args::revoke_request>(&w.last("revoke_request").body)
            .unwrap()
            .hash,
        [0xa1; 32]
    );
    assert!(!w.screen().contains("a1a1a1a1a1a1"), "{}", w.screen());
    assert!(w.line("b2b2b2b2b2b2").starts_with("> b2b2b2b2b2b2 open"));
}

#[test]
fn a_request_is_made_shown_with_its_secret_and_revoked() {
    let mut w = world().open();
    w.key("q");
    assert_eq!(w.commands(), ["requests"]);
    assert!(w.screen().contains("No requests yet. n makes one."));
    w.key("n");
    assert!(w.screen().contains("New request"));
    assert_eq!(w.line("Good for (days)"), "Good for (days) 7");
    // The unit and "any amount" are there; for bob only.
    w.type_in("bob");
    w.key("Enter");
    let a = psio::from_pssz::<args::create_request>(&w.last("create_request").body).unwrap();
    assert_eq!(
        (a.unit, a.amount, a.valid_seconds, a.from.as_str()),
        (PSI, 0, 7 * 86400, "bob")
    );
    assert!(w
        .screen()
        .contains("Request made. Give its secret to the person it is for."));
    assert_eq!(
        w.line("c0c0c0c0c0c0"),
        "> c0c0c0c0c0c0 open any PSI @bob 2026-12-24 14:05 UTC"
    );
    assert!(
        w.screen().contains(SECRET_5E),
        "its secret is shown, in its written form"
    );
    assert!(!w.screen().contains(&"5e".repeat(8)), "and not as hex");

    w.key("v");
    assert!(w
        .flat()
        .contains("Revoke request c0c0c0c0c0c0? It cannot be used any more. y: yes"));
    w.key("y");
    assert_eq!(
        psio::from_pssz::<args::revoke_request>(&w.last("revoke_request").body)
            .unwrap()
            .hash,
        [0xc0; 32],
        "the request's name, as its bytes"
    );
    // It is gone from the list (the chain deleted it), and its secret
    // from the screen: there is no "revoked" row to show.
    assert!(w
        .screen()
        .contains("Request revoked: it cannot be used any more."));
    assert!(!w.screen().contains("c0c0c0c0c0c0"), "{}", w.screen());
    assert!(w.screen().contains("No requests yet. n makes one."));
    assert!(!w.screen().contains(&"5e".repeat(32)), "{}", w.screen());
    // With none on the list, v asks nothing.
    w.asked.clear();
    w.key("v");
    w.key("y");
    assert!(w.asked.iter().all(|asked| asked.method != "revoke_request"));
    // A number of days out of range is said before anything is asked.
    w.key("n");
    w.key("Up");
    w.type_in("0");
    assert_eq!(w.line("Good for (days)"), "Good for (days) 70");
    w.asked.clear();
    w.key("Enter");
    assert!(w.commands().is_empty() && w.screen().contains("A request is good for 1 to 30 days."));
}

#[test]
fn the_settings_are_shown_and_requests_only_is_switched() {
    let mut w = world().open();
    w.key("s");
    assert!(w.flat().contains(
        "Requests only off: anybody who has a way to you can record a favor you showed them"
    ));
    assert!(w.flat().contains("Recording favors ready"));
    assert!(w.flat().contains("The chain's time 2026-12-17 14:05 UTC"));
    w.key("o");
    assert!(
        psio::from_pssz::<args::set_receiving>(&w.last("set_receiving").body)
            .unwrap()
            .request_only
    );
    assert!(w.flat().contains(
        "Requests only on: a favor you showed somebody is recorded only against a request of yours"
    ));
    assert!(w.screen().contains(
        "From now on a favor you showed somebody is recorded only against a request of yours."
    ));
}

#[test]
fn a_network_that_has_not_set_recording_up_is_said_so() {
    let mut w = World {
        settings: api::Settings {
            routing_ready: false,
            ..world().settings
        },
        ..world()
    }
    .open();
    w.key("s");
    assert!(w.flat().contains(
        "Recording favors not set up on this network yet: ties, favors returned and requests work"
    ));
}

#[test]
fn a_refusal_is_said_in_the_plugins_words_and_nothing_is_lost() {
    const NO_WAY: &str = "No way was found to record this favor now. There may not be enough good will between you and @dan, directly or by way of others, or @dan may take favors only against a request. Try a smaller amount, or ask @dan for a request.";
    let mut w = World {
        refuse: Some(("quote", NO_WAY)),
        ..world()
    }
    .open();
    w.key("Down");
    w.key("Enter");
    w.key("f");
    w.type_in("999");
    w.key("Enter");
    assert_eq!(
        psio::from_pssz::<args::quote>(&w.last("quote").body)
            .unwrap()
            .amount,
        999 * P
    );
    assert!(w.flat().contains(NO_WAY));
    // The form is still there, as typed.
    assert_eq!(w.line("Amount"), "Amount 999");
    assert_eq!(w.commands(), ["quote"]);
}

#[test]
fn nobody_signed_in_is_asked_to_sign_in() {
    const SIGN_IN: &str = "not-signed-in: Sign in to see the favors you have given and been shown.";
    let mut w = World {
        refuse: Some(("people", SIGN_IN)),
        ..world()
    };
    client::reset();
    client::login(view, "", PLUGIN, "c0ffee");
    client::request(view, HOST, 0, "resize", psio::to_pssz(&(150u16, 34u16)));
    w.pump();
    assert!(w
        .screen()
        .contains("Sign in to see the favors you have given and been shown."));
    assert!(!w.screen().contains("not-signed-in"));
}

#[test]
fn escape_leaves_the_app_from_the_list_only() {
    let mut w = world().open();
    w.key("Enter");
    w.key("Esc");
    assert!(!w.asked.iter().any(|e| e.method == "quit"));
    w.key("Esc");
    assert!(w.asked.iter().any(|e| e.to == HOST && e.method == "quit"));
}

/// From the list: types `unit` and `amount` into the form for a favor
/// somebody (erin) showed you, and goes on.
fn favor_typed(w: &mut World, unit: &str, amount: &str) {
    w.asked.clear();
    w.key("f");
    w.type_in("erin");
    w.key("Tab");
    // The unit's field begins as PSI.
    for _ in 0..3 {
        w.key("Backspace");
    }
    w.type_in(unit);
    w.key("Tab");
    w.type_in(amount);
    w.key("Enter");
}

/// The one place typed words become a unit and an amount: a form's
/// fields, read by the unit's letters and by its places, with nothing
/// rounded on the way to the plugin.
#[test]
fn what_is_typed_becomes_a_units_code_and_a_whole_number_exactly() {
    let mut w = world().open();
    for (unit, amount, code, steps, shown) in [
        ("USD", "100", USD, 10_000, "100.00 USD"),
        ("usd", "0.01", USD, 1, "0.01 USD"),
        ("JPY", "1", JPY, 1, "1 JPY"),
        ("KWD", "0.001", 414, 1, "0.001 KWD"),
        ("BTC", "0.00000001", 1000, 1, "0.00000001 BTC"),
        (
            "BTC",
            "21000000",
            1000,
            2_100_000_000_000_000,
            "21000000.00 BTC",
        ),
        // More than a floating-point number holds exactly, to the last step.
        (
            "BTC",
            "89999999.99999999",
            1000,
            8_999_999_999_999_999,
            "89999999.99999999 BTC",
        ),
        ("HOUR", "1.5", HOUR, 150, "1.50 HOUR"),
    ] {
        favor_typed(&mut w, unit, amount);
        let q = psio::from_pssz::<args::quote>(&w.last("quote").body).unwrap();
        assert_eq!((q.unit, q.amount), (code, steps), "{amount} {unit}");
        assert!(
            w.flat()
                .contains(&format!("@erin showed you a favor of {shown}.")),
            "{}",
            w.screen()
        );
        // Back to the form, and to the list.
        w.key("Esc");
        w.key("Esc");
    }
}

#[test]
fn what_is_not_a_unit_or_an_amount_of_it_is_said_before_anything_is_asked() {
    let mut w = world().open();
    for (unit, amount, words) in [
        ("DOLLARS", "1", "That is not one of Favor's units."),
        ("840", "1", "That is not one of Favor's units."),
        ("", "1", "That is not one of Favor's units."),
        (
            "USD",
            "1.505",
            "An amount of USD is digits, with at most 2 after a point: 1.01.",
        ),
        (
            "USD",
            "1e2",
            "An amount of USD is digits, with at most 2 after a point: 1.01.",
        ),
        (
            "USD",
            "-1",
            "An amount of USD is digits, with at most 2 after a point: 1.01.",
        ),
        (
            "JPY",
            "1.5",
            "An amount of JPY is a whole number: digits only.",
        ),
        (
            "JPY",
            "9000000000000001",
            "That is more than Favor records as one amount.",
        ),
    ] {
        favor_typed(&mut w, unit, amount);
        assert!(
            w.commands().is_empty(),
            "{amount} {unit}: {:?}",
            w.commands()
        );
        assert!(w.flat().contains(words), "{amount} {unit}:\n{}", w.screen());
        // The form is still there, as typed.
        assert_eq!(w.line("Amount"), format!("Amount {amount}"));
        w.key("Esc");
    }
}

/// An amount that is shown and then sent again (a tie's good will, in
/// its form) is the same amount: what is written is read back exactly.
#[test]
fn good_will_that_is_shown_is_sent_back_as_it_was() {
    let mut w = World {
        ties: vec![api::Tie {
            you_extend: 1234,
            ..tie("bob", 414, 0, 0)
        }],
        ..world()
    }
    .open();
    assert_eq!(w.line("@bob"), "> @bob KWD 0.00 0.00 1.234 0.00 0.00 0.00");
    w.key("Enter");
    w.key("e");
    assert_eq!(
        w.line("Good will (0 ends it)"),
        "Good will (0 ends it) 1.234"
    );
    w.key("Enter");
    let a = psio::from_pssz::<args::extend>(&w.last("extend").body).unwrap();
    assert_eq!((a.unit, a.amount), (414, 1234));
}

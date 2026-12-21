//! Favor's terminal view without a client or a node: its screen is
//! delivered a size and keys by hand, and the frames it sends are read
//! back as text.
//!
//! ITS PLUGIN IS PLAYED, and plays a stream. The view's prepared live
//! queries are answered by the plugin's own schema over the plugin's own
//! picture (`favor_client_plugin::query::Root`): the bytes the view reads
//! are the bytes the plugin writes. Each open query is answered again
//! when its answer changed, as the plugin's `live` does. What the chain
//! says is put into that picture by the plugin's own fold of the
//! service's events (`held::State::hears`), and what the person just did
//! by `picture::begin`. What the view asks its plugin to DO a fake
//! answers by hand, as the chain would have it.

use favor_cli_view::__dispatcher as view;
use favor_cli_view::{queries, BALANCE, NOT_FOLLOWED, NO_PEOPLE, OLDER, PENDING, SIGN_IN};
use favor_client_api::live::{self, kind};
use favor_client_api::{self as api, api::args};
use favor_client_plugin::held::{self, Brought, Change};
use favor_client_plugin::{picture, query::Root};
use favor_core::entry::Kind;
use favor_core::ui::FavorUi;
use psibase::AccountNumber;
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::testing as client;
use psibase_client_plugin::term::{Frame, Key};
use psio::pssz::BoundedString;
use std::collections::BTreeMap;

const PLUGIN: &str = "favor";

/// Units of the plugin's list, by their codes: one of each number of
/// places these screens show.
const JPY: u16 = 392;
const USD: u16 = 840;
const PSI: u16 = 1002;
const HOUR: u16 = 1003;
/// One PSI, in its smallest steps (4 places).
const P: u64 = 10_000;
/// The chain's time in these tests when the plugin reads the node, and in
/// what was recorded: 2026-12-17 14:05 UTC. (The device's clock is set to
/// it too when a world opens, and to anything else where a test shows
/// that the view asks no clock of the device.)
const NOW: u32 = 1_797_516_300;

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

fn account(name: &str) -> AccountNumber {
    held::account(name).unwrap_or_else(|| panic!("{name:?} is no account name"))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A tie as the plugin holds it, of a row of these tests (what can flow
/// is not held: the plugin works it out).
fn held_tie(tie: &live::Tie, block: u32, entry: u64) -> (held::TieKey, held::Tie) {
    (
        (tie.unit, account(&tie.peer).value),
        held::Tie {
            you_extend: tie.you_extend,
            they_extend: tie.they_extend,
            your_fee_ppm: tie.your_fee_ppm,
            their_fee_ppm: tie.their_fee_ppm,
            your_forwarding: tie.your_forwarding,
            their_forwarding: tie.their_forwarding,
            standing: tie.shown_by_you as i64 - tie.shown_to_you as i64,
            events_from: block + 1,
            entry,
        },
    )
}

/// An entry as the plugin holds it (what its receipt holds), of a row of
/// these tests.
fn held_entry(entry: &live::Entry) -> held::Entry {
    let who = |name: &str| (!name.is_empty()).then(|| account(name));
    let (incoming, outgoing, received, sent) = match entry.kind {
        // (The favor's size reached you; what was put on your side is
        // that, or more where a row says those on the way kept a part.)
        kind::SHOWN_TO_YOU | kind::INVITE_SHOWN_TO_YOU => (
            None,
            who(&entry.peer),
            entry.amount,
            entry.sent.max(entry.amount),
        ),
        kind::PASSED_ON => (
            who(&entry.from),
            who(&entry.to),
            entry.amount + entry.earned,
            entry.amount,
        ),
        _ => (who(&entry.peer), None, entry.amount, 0),
    };
    held::Entry {
        id: entry.id,
        kind: Kind::of_number(entry.kind).expect("one of the seven kinds"),
        unit: entry.unit,
        incoming,
        outgoing,
        received,
        sent,
        memo: entry.memo.clone(),
        time: entry.time,
    }
}

fn held_request(request: &live::Request) -> (held::Name, held::Request) {
    (
        request.name.clone().try_into().expect("32 bytes"),
        held::Request {
            unit: request.unit,
            amount: request.amount,
            expires_at: request.expires_at,
            from: (!request.from.is_empty()).then(|| account(&request.from)),
        },
    )
}

/// The chain as these tests have it, the played plugin, and the screen.
#[derive(Default)]
struct World {
    /// What the chain holds for alice, in the words of the plugin's
    /// queries. (What can flow is worked out by the plugin, not set here.)
    ties: Vec<live::Tie>,
    /// The newest first.
    entries: Vec<live::Entry>,
    /// Each with its secret where this device made it.
    requests: Vec<live::Request>,
    settings: live::Settings,
    /// How far the chain's own time is past [`NOW`] at the plugin's next
    /// read of the node, in seconds.
    later: u32,
    /// The chain's events do not reach the plugin.
    not_followed: bool,
    /// Nobody is signed in.
    nobody: bool,
    /// What those who pass a favor on keep, in the next quote.
    fee: u64,
    refuse: Option<(&'static str, &'static str)>,
    /// How many references the plugin has given (`reference`): each is
    /// 16 bytes of that count here, so that a test can tell them apart.
    given: u8,
    asked: Vec<Envelope>,
    /// The view's open live queries: the request, its query, the item sent last.
    open: Vec<(u64, Vec<u8>, Vec<u8>)>,
    /// How many items were sent to the view's open queries.
    items: usize,
    /// The block of the chain's last word.
    block: u32,
    frame: Option<Frame>,
    /// How many frames the view drew.
    frames: usize,
    /// Every screen that was shown.
    shown: Vec<String>,
    /// The client's status line, as the view last set it.
    hint: String,
}

fn ok<T: psio::pssz::PsszPack<psio::Pssz>>(value: &T) -> Result<Vec<u8>, String> {
    Ok(psio::to_pssz(value))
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
    fn user(&self) -> &'static str {
        if self.nobody {
            ""
        } else {
            "alice"
        }
    }

    /// The plugin's picture is what the chain holds now, as its read of
    /// the node brings it.
    fn read(&mut self) {
        self.block += 1;
        let block = self.block;
        // (The number of alice's newest entry: what is read is as of it.)
        let entry = self.entries.iter().map(|entry| entry.id).max().unwrap_or(0);
        picture::as_new();
        picture::user_is(self.user());
        picture::held(|held| {
            held.take(
                vec![
                    Brought::Ties {
                        rows: self
                            .ties
                            .iter()
                            .map(|tie| held_tie(tie, block, entry))
                            .collect(),
                        more: false,
                        entry,
                    },
                    Brought::Settings {
                        request_only: self.settings.request_only,
                        ready: self.settings.routing_ready,
                    },
                    Brought::Requests {
                        rows: self.requests.iter().map(held_request).collect(),
                        more: false,
                        time: NOW + self.later,
                    },
                    Brought::History {
                        rows: self.entries.iter().map(held_entry).collect(),
                        more: false,
                        before: String::new(),
                        entry,
                    },
                ],
                (block, block),
            )
        });
    }

    /// What the plugin answers a prepared query with, now: its own schema
    /// over its own picture.
    fn live(&self, query: &[u8]) -> Vec<u8> {
        let secrets: BTreeMap<[u8; 32], [u8; 32]> = self
            .requests
            .iter()
            .filter(|request| !request.secret.is_empty())
            .map(|request| {
                (
                    request.name[..].try_into().expect("a name is 32 bytes"),
                    request.secret[..].try_into().expect("a secret is 32 bytes"),
                )
            })
            .collect();
        let root = Root::new(self.user().to_string(), Some(secrets));
        let answer =
            psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default());
        psio::to_pssz(&Live {
            // (As the plugin says it: the block what the query selects is as of.)
            block: picture::as_of(&root.reads.take()),
            pending: root.pending.get(),
            followed: !self.not_followed,
            answer,
        })
    }

    /// Every open query whose answer changed is answered again, as the
    /// plugin's `live` does. NO KEY IS PRESSED HERE.
    fn push(&mut self) {
        for at in 0..self.open.len() {
            let item = self.live(&self.open[at].1);
            if item != self.open[at].2 {
                self.open[at].2 = item.clone();
                self.items += 1;
                client::reply(view, self.open[at].0, NEXT, item);
            }
        }
        self.pump();
    }

    /// The chain says this to alice's plugin, whose own fold takes it;
    /// the open queries are answered again. No key is pressed.
    fn chain_says(&mut self, event: FavorUi) {
        self.block += 1;
        let block = self.block;
        picture::held(|held| held.hears(&event, block));
        self.push();
    }

    fn answer(&mut self, e: &Envelope) -> Result<Vec<u8>, String> {
        if let Some((method, words)) = self.refuse {
            if e.method == method {
                return Err(words.to_string());
            }
        }
        let b = &e.body[..];
        match e.method.as_str() {
            "units" => ok(&units()),
            "quote" => {
                let a = psio::from_pssz::<args::quote>(b).unwrap();
                ok(&api::Quote {
                    payee: a.payee,
                    unit: a.unit,
                    amount: a.amount,
                    fee: self.fee,
                    total: a.amount + self.fee,
                    expires_at: NOW,
                    reference: [0x5a; 16],
                    encoded_route: b"sealed".to_vec(),
                })
            }
            "record_favor" => {
                let a = psio::from_pssz::<args::record_favor>(b).unwrap();
                // As the service: the tie moves in the payee's favor.
                if let Some(tie) = self
                    .ties
                    .iter_mut()
                    .find(|tie| tie.peer == a.quote.payee && tie.unit == a.quote.unit)
                {
                    tie.shown_to_you += a.quote.amount;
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
                    None => self.ties.push(live::Tie {
                        you_extend: a.amount,
                        your_fee_ppm: a.fee_ppm,
                        your_forwarding: a.forwarding,
                        ..tie(&a.peer, a.unit, 0, 0)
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
                // As the service: what you have shown them is that much less.
                if let Some(tie) = self
                    .ties
                    .iter_mut()
                    .find(|tie| tie.peer == a.peer && tie.unit == a.unit)
                {
                    tie.shown_by_you -= a.amount;
                }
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
                let (name, secret) = ([0xc0; 32], [0x5e; 32]);
                let expires_at = NOW + a.valid_seconds;
                self.requests.insert(
                    0,
                    live::Request {
                        name: name.to_vec(),
                        unit: a.unit,
                        amount: a.amount,
                        expires_at,
                        from: a.from,
                        secret: secret.to_vec(),
                        ..Default::default()
                    },
                );
                ok(&api::Made {
                    done: done("Request made. Give its secret to the person it is for."),
                    hash: name,
                    secret,
                    expires_at,
                })
            }
            "revoke_request" => {
                // The chain deletes a withdrawn request: it is listed no more.
                let hash = psio::from_pssz::<args::revoke_request>(b).unwrap().hash;
                let listed = self.requests.len();
                self.requests.retain(|request| request.name[..] != hash[..]);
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
                            self.frames += 1;
                            self.frame = Some(psio::from_pssz::<(Frame,)>(&e.body).unwrap().0)
                        }
                        "hint" => self.hint = psio::from_pssz::<(String,)>(&e.body).unwrap().0,
                        "quit" => self.asked.push(e),
                        // A live query the view let go of.
                        CANCEL => {
                            let request = psio::from_pssz::<u64>(&e.body).unwrap();
                            let before = self.open.len();
                            self.open.retain(|open| open.0 != request);
                            assert_eq!(self.open.len() + 1, before, "an open query is let go of");
                        }
                        other => panic!("the view asked its client for {other}"),
                    }
                    continue;
                }
                // A live query: answered now, and kept open.
                if e.method == "live" {
                    match self.refuse.filter(|(method, _)| *method == "live") {
                        Some((_, words)) => {
                            client::reply(view, e.request, ERROR, psio::to_pssz(&words.to_string()))
                        }
                        None => {
                            let query = psio::from_pssz::<(Vec<u8>,)>(&e.body).unwrap().0;
                            let item = self.live(&query);
                            self.open.push((e.request, query, item.clone()));
                            client::reply(view, e.request, NEXT, item);
                        }
                    }
                    self.asked.push(e);
                    continue;
                }
                let changes = !matches!(e.method.as_str(), "units" | "quote");
                match self.answer(&e) {
                    Ok(body) => {
                        client::reply(view, e.request, OK, body);
                        // What it changed the chain says: the open queries are answered again.
                        if changes {
                            self.read();
                            for at in 0..self.open.len() {
                                let item = self.live(&self.open[at].1);
                                if item != self.open[at].2 {
                                    self.open[at].2 = item.clone();
                                    self.items += 1;
                                    client::reply(view, self.open[at].0, NEXT, item);
                                }
                            }
                        }
                    }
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
        client::set_now(u64::from(NOW) * 1000);
        self.read();
        client::login(view, self.user(), PLUGIN, "c0ffee");
        assert!(
            client::sent().is_empty(),
            "a view does nothing until it has a screen"
        );
        client::request(view, HOST, 0, "resize", psio::to_pssz(&(150u16, 34u16)));
        self.pump();
        // The units are asked for once, and then the one live query of
        // the people and the settings is opened: nothing is read.
        assert_eq!(self.commands(), ["units", "live"]);
        assert_eq!(
            self.open[0].1,
            queries::people::Variables {}.request().unwrap()
        );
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

    /// The queries the view has open now.
    fn queries(&self) -> Vec<&[u8]> {
        self.open.iter().map(|open| &open.1[..]).collect()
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

fn tie(peer: &str, unit: u16, shown_to_you: u64, shown_by_you: u64) -> live::Tie {
    live::Tie {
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
        pending: false,
    }
}

fn entry(id: u64, kind: u8, peer: &str, amount: u64, memo: &str) -> live::Entry {
    live::Entry {
        id,
        kind,
        unit: PSI,
        peer: peer.into(),
        amount,
        earned: 0,
        memo: memo.into(),
        time: NOW,
        ..Default::default()
    }
}

/// The note of a favor, as an event carries it.
fn note(text: &str) -> BoundedString<256> {
    BoundedString(text.to_string())
}

/// A newcomer (alice) whom dan invited with 200 PSI, and who has shown bob
/// favors of 3.5 hours, with good will of 10 hours each way. An hour has
/// two places: 3.5 of them is 350.
fn world() -> World {
    // The newcomer's own side of the invite's tie is not set: it extends
    // nothing, keeps nothing and passes nothing on.
    let invited = live::Tie {
        they_extend: 200 * P,
        can_flow_to_them: 200 * P,
        your_forwarding: false,
        ..tie("dan", PSI, 200 * P, 0)
    };
    let friend = live::Tie {
        you_extend: 1000,
        they_extend: 1000,
        your_fee_ppm: 2500,
        their_forwarding: false,
        ..tie("bob", HOUR, 0, 350)
    };
    World {
        ties: vec![friend, invited],
        entries: vec![
            live::Entry {
                unit: HOUR,
                ..entry(9, kind::SHOWN_BY_YOU, "bob", 350, "helped move the piano")
            },
            live::Entry {
                from: "carol".into(),
                to: "erin".into(),
                peer: String::new(),
                earned: P / 4,
                ..entry(5, kind::PASSED_ON, "", 10 * P, "")
            },
            entry(1, kind::INVITE_SHOWN_TO_YOU, "dan", 200 * P, ""),
        ],
        settings: live::Settings {
            request_only: false,
            routing_ready: true,
            pending: false,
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
    // (In the plugin's order: by unit, then by account.)
    assert_eq!(
        w.line("@dan"),
        "> @dan PSI 200.00 0.00 0.00 200.00 0.00 200.00"
    );
    assert_eq!(w.line("@bob"), "@bob HOUR 0.00 3.50 10.00 10.00 13.50 6.50");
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
    w.key("Enter");
    assert!(
        w.commands().is_empty(),
        "a person is shown from the answer that is there"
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
    w.key("Down");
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

/// A long list is all in the one answer: it is scrolled, and nothing is
/// asked for on the way.
#[test]
fn a_long_list_is_all_there_and_is_scrolled() {
    let ties: Vec<live::Tie> = (0..40)
        .map(|n| tie(&format!("friend{n:02}"), HOUR, 0, 100))
        .collect();
    let mut w = World { ties, ..world() }.open();
    let rows = w
        .screen()
        .lines()
        .filter(|line| line.contains("@friend"))
        .count();
    assert!(
        (1..40).contains(&rows),
        "the screen has room for some of them:\n{}",
        w.screen()
    );
    let mut reached = std::collections::BTreeSet::new();
    for _ in 0..45 {
        let chosen = w
            .screen()
            .lines()
            .find(|line| line.starts_with('>'))
            .expect("a chosen row")
            .to_string();
        reached.insert(chosen);
        w.key("Down");
    }
    assert_eq!(reached.len(), 40, "every one of them is reached");
    assert!(w.commands().is_empty(), "{:?}", w.commands());
}

#[test]
fn the_history_says_each_entry_in_a_sentence() {
    let mut w = world().open();
    w.key("h");
    // The history's query is opened when its screen is come to.
    assert_eq!(w.commands(), ["live"]);
    assert_eq!(
        w.queries()[1],
        queries::history::Variables { first: OLDER as _ }
            .request()
            .unwrap()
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
    assert_eq!(
        w.queries().len(),
        1,
        "the history's query is let go of when its screen is left"
    );
}

/// The one who records a favor reads the favor's size, as the one who
/// showed it does; where those on the way kept a part, that is said after
/// it, with what was put on the recorder's side.
#[test]
fn a_favor_others_kept_a_part_of_says_its_size_and_what_was_kept() {
    let mut world = world();
    world.entries = vec![
        live::Entry {
            received: 10 * P + 100,
            sent: 10 * P + 2_200,
            ..entry(
                12,
                kind::SHOWN_TO_YOU,
                "carol",
                10 * P + 100,
                "the long ladder",
            )
        },
        // Nobody kept anything on the way: nothing more is said.
        live::Entry {
            received: 3 * P,
            sent: 3 * P,
            ..entry(11, kind::SHOWN_TO_YOU, "bob", 3 * P, "tea")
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
    let entries: Vec<live::Entry> = (0..u64::from(OLDER) + 3)
        .rev()
        .map(|n| entry(n + 1, kind::SHOWN_TO_YOU, "bob", P, ""))
        .collect();
    let mut w = World { entries, ..world() }.open();
    w.key("h");
    assert!(w.screen().contains("There are older ones: m reads on."));
    w.asked.clear();
    w.key("m");
    // More of it is asked for: the query is opened for twice as many, in
    // place of the one before.
    assert_eq!(w.commands(), ["live"]);
    assert_eq!(w.queries().len(), 2);
    assert_eq!(
        w.queries()[1],
        queries::history::Variables {
            first: (2 * OLDER) as _
        }
        .request()
        .unwrap()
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
    // Nothing is read after it: the open query's next answer has the
    // tie, and the plugin's sentence is said.
    assert_eq!(w.commands(), ["extend"]);
    assert!(w
        .screen()
        .contains("You extend @carol good will of 50.00 PSI."));
    // (The figures are the plugin's: 50 PSI of favor can now flow to carol.)
    assert_eq!(
        w.line("@carol"),
        "@carol PSI 0.00 0.00 50.00 0.00 0.00 50.00"
    );
}

#[test]
fn good_will_is_changed_and_ended_from_the_persons_own_screen() {
    let mut w = world().open();
    w.key("Down");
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

/// The way of a favor is sealed: the view is told what is kept on it and
/// nothing of who is on it. So it calls no favor direct. (Seen on a chain:
/// a favor that went by way of somebody who keeps nothing was shown as
/// "recorded directly between the two of you".)
#[test]
fn a_favor_whose_way_keeps_nothing_is_not_called_direct() {
    // Somebody you have no tie with: the favor can only go by way of others.
    let mut w = world().open();
    w.key("f");
    w.type_in("erin");
    w.key("Tab");
    w.key("Tab");
    w.type_in("5");
    w.key("Enter");
    let screen = w.flat();
    assert!(
        screen.contains(
            "@erin showed you a favor of 5.00 PSI. It goes by way of others, who keep nothing of it."
        ),
        "{screen}"
    );
    assert!(!screen.contains("directly"), "{screen}");
}

/// (With a tie of your own to them it may be between the two of you, and may
/// not: what is known is said.)
#[test]
fn a_favor_is_quoted_first_and_recorded_on_a_yes() {
    let mut w = world().open();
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
    assert!(screen.contains("Record this favor? @dan showed you a favor of 12.00 PSI. Nothing of it is kept on its way. Note: “lunch”"), "{screen}");
    assert!(w.hint().contains("y: record it"));

    // Back, and nothing was recorded; again, and a yes records what was quoted.
    w.key("Esc");
    assert!(w.screen().contains("Record a favor somebody showed you"));
    w.key("Enter");
    w.key("y");
    assert_eq!(
        w.commands(),
        ["quote", "quote", "record_favor"],
        "nothing is read after it"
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
    w.type_in(&"5e".repeat(32));
    w.key("Enter");
    let q = psio::from_pssz::<args::quote>(&w.last("quote").body).unwrap();
    assert_eq!(
        (q.payee.as_str(), q.request_secret),
        ("erin", Some([0x5e; 32])),
        "the secret a person pasted as hex digits is handed on as its 32 bytes"
    );
    assert!(
        w.flat()
            .contains("It goes by way of others, who keep 0.50 PSI: 4.50 PSI is put on your side."),
        "{}",
        w.screen()
    );
}

#[test]
fn a_secret_that_is_not_64_hex_digits_is_refused_before_anything_is_asked() {
    let mut w = world().open();
    w.key("f");
    w.type_in("erin");
    w.key("Tab");
    w.key("Tab");
    w.type_in("4");
    w.key("Tab");
    w.key("Tab");
    // 62 digits and two letters that are no hex digits.
    w.type_in(&format!("{}zz", "5e".repeat(31)));
    w.key("Enter");
    assert!(
        w.flat()
            .contains("That is not a request's secret (64 hex digits)."),
        "{}",
        w.screen()
    );
    assert!(w.commands().iter().all(|command| *command != "quote"));
}

#[test]
fn a_favor_returned_is_recorded() {
    let mut w = world().open();
    w.key("Down");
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
    w.key("Down");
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
    assert!(
        w.screen()
            .contains("Recorded: @bob returned a favor of 1.50 HOUR."),
        "{}",
        w.screen()
    );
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
    world.requests = vec![
        live::Request {
            name: [0xa1; 32].to_vec(),
            unit: PSI,
            amount: 5 * P,
            expires_at: NOW - 1,
            ..Default::default()
        },
        live::Request {
            name: [0xb2; 32].to_vec(),
            unit: PSI,
            expires_at: NOW + 600,
            from: "bob".into(),
            ..Default::default()
        },
    ];
    let mut w = world.open();
    w.key("q");
    assert_eq!(
        w.line("Runs out"),
        "Request Amount For Runs out (the chain's time when read: 2026-12-17 14:05 UTC)"
    );
    assert_eq!(
        w.line("a1a1a1a1a1a1"),
        "> a1a1a1a1a1a1 5.00 PSI anybody ran out 2026-12-17 14:04 UTC"
    );
    // (One that has not run out by the chain's time: WHEN it runs out.)
    assert_eq!(
        w.line("b2b2b2b2b2b2"),
        "b2b2b2b2b2b2 any PSI @bob 2026-12-17 14:15 UTC"
    );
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
    assert!(w
        .line("b2b2b2b2b2b2")
        .starts_with("> b2b2b2b2b2b2 any PSI @bob 2026-12-17 14:15 UTC"));
}

#[test]
fn a_request_is_made_shown_with_its_secret_and_revoked() {
    let mut w = world().open();
    w.key("q");
    assert_eq!(w.commands(), ["live"]);
    assert_eq!(
        w.queries()[1],
        queries::requests::Variables {}.request().unwrap()
    );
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
        "> c0c0c0c0c0c0 any PSI @bob 2026-12-24 14:05 UTC"
    );
    assert!(w.screen().contains(&"5e".repeat(32)), "its secret is shown");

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
    // (No time is said here: the view asks no clock of the device.)
    assert!(!w.flat().contains("The time here"), "{}", w.screen());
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
        settings: live::Settings {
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
    let w = World {
        nobody: true,
        ..world()
    }
    .open();
    assert_eq!(
        SIGN_IN,
        "Sign in to see the favors you have given and been shown."
    );
    assert!(w.screen().contains(SIGN_IN));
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
        ties: vec![live::Tie {
            you_extend: 1234,
            ..tie("bob", 414, 0, 0)
        }],
        ..world()
    }
    .open();
    assert_eq!(w.line("@bob"), "> @bob KWD 0.00 0.00 1.234 0.00 0.00 1.234");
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

/// The columns of a person's row, without the mark of the chosen one:
/// person, unit, showed you, you showed, you extend, they extend, can
/// flow to you, can flow back.
fn columns(w: &World, peer: &str) -> Vec<String> {
    w.line(peer)
        .trim_start_matches("> ")
        .split(' ')
        .map(str::to_string)
        .collect()
}

/// THE OTHER SIDE CHANGES A TIE. The chain's event reaches the plugin,
/// whose fold takes it, and the view's open query is answered again: the
/// screen shows it with no key pressed and nothing asked.
#[test]
fn a_tie_changed_by_the_other_side_shows_with_no_key_pressed() {
    let mut w = world().open();
    assert_eq!(columns(&w, "@bob")[5], "10.00");
    let (frames, items) = (w.frames, w.items);
    // bob extends alice 25 hours where it was 10.
    w.chain_says(FavorUi::Extended {
        by: account("bob"),
        to: account("alice"),
        unit: favor_core::Unit(HOUR),
        by_limit: 2500,
        by_fee_ppm: 0,
        by_forwarding: false,
        to_limit: 1000,
        to_fee_ppm: 2500,
        to_forwarding: true,
        // (Negative: `to`, alice, has shown `by` that much.)
        balance: -350,
    });
    assert_eq!(w.items, items + 1, "the one open query is answered again");
    assert!(w.frames > frames, "and the view draws the answer");
    assert_eq!(
        columns(&w, "@bob")[..6],
        ["@bob", "HOUR", "0.00", "3.50", "10.00", "25.00"]
    );
    // The other tie is as it was, and nothing was asked.
    assert_eq!(
        w.line("@dan"),
        "> @dan PSI 200.00 0.00 0.00 200.00 0.00 200.00"
    );
    assert!(w.commands().is_empty(), "{:?}", w.commands());
    // An event that changes nothing this view shows draws nothing.
    let frames = w.frames;
    w.chain_says(FavorUi::Withdrawn {
        account: account("alice"),
        request: [7; 32],
    });
    assert_eq!((w.items, w.frames), (items + 1, frames));
}

/// SOMEBODY RECORDS A FAVOR YOU SHOWED THEM while the history is open:
/// the entry is there, the newest first, with no key pressed; and the tie
/// moved, in the other open query's answer.
#[test]
fn a_favor_recorded_for_you_shows_in_the_open_history_with_no_key_pressed() {
    let mut w = world().open();
    w.key("h");
    assert!(w.row_begins("9 ") && !w.row_begins("10 "));
    w.asked.clear();
    let frames = w.frames;
    // bob records a favor of 1.5 hours that alice showed him: her next
    // entry (the newest she has is her 9th).
    w.chain_says(FavorUi::Recorded {
        account: account("alice"),
        id: 10,
        unit: favor_core::Unit(HOUR),
        time: i64::from(NOW) + 60,
        from: Some(account("bob")),
        received: 150,
        to: None,
        sent: 0,
        payer: Some(account("bob")),
        payee: None,
        note: note("tea and a talk"),
        request: None,
    });
    assert!(w.frames > frames, "the view draws the answer");
    let screen = w.flat();
    assert!(
        screen.contains(
            "10 2026-12-17 14:06 UTC You showed @bob a favor of 1.50 HOUR “tea and a talk”"
        ),
        "{screen}"
    );
    let at = |row: &str| {
        screen
            .find(row)
            .unwrap_or_else(|| panic!("{row}: {screen}"))
    };
    assert!(
        at("10 2026-12-17 14:06") < at("9 2026-12-17 14:05"),
        "the newest is first"
    );
    assert!(w.commands().is_empty(), "{:?}", w.commands());
    // The tie: 3.50 hours shown, and 1.50 more.
    w.key("Esc");
    assert_eq!(columns(&w, "@bob")[..4], ["@bob", "HOUR", "0.00", "5.00"]);
    assert!(w.commands().is_empty(), "{:?}", w.commands());
}

/// A row of the history that waits for the chain is set as a settled one
/// is: the same space stands between when and what. (Its "when" is the
/// longer by a letter, so its words begin a column further on.)
#[test]
fn a_waiting_history_row_is_spaced_as_a_settled_one() {
    let mut w = world().open();
    // As the plugin's `settle` does before it sends anything: alice
    // records that bob returned 1.50 of the hours she showed him.
    picture::begin(Change::Return {
        peer: account("bob"),
        unit: HOUR,
        amount: 150,
    });
    w.push();
    w.key("h");
    let screen = w.screen();
    let row = |text: &str| {
        screen
            .lines()
            .find(|l| l.contains(text))
            .unwrap_or_else(|| panic!("{text:?} is not shown:\n{screen}"))
            .to_string()
    };
    // What stands between the end of `when` and the first of `what`.
    let gap = |row: &str, when: &str, what: &str| {
        let from = row.find(when).expect(when) + when.len();
        row[from..row.find(what).expect(what)].to_string()
    };
    let (waiting, settled) = (row(PENDING), row("helped move the piano"));
    assert_eq!(gap(&settled, "UTC", "You showed @bob"), "  ", "{settled:?}");
    assert_eq!(
        gap(&waiting, PENDING, "You recorded that @bob returned"),
        "  ",
        "{waiting:?}"
    );
    // The heading stands over the settled rows' words.
    let heading = row("When");
    assert_eq!(heading.find("What"), settled.find("You showed @bob"));
}

/// WHAT THE PERSON JUST DID is in the plugin's answer before the chain
/// has said it, marked: the view draws it as waiting, and as it stands
/// once the chain's word arrives.
#[test]
fn what_you_just_did_is_drawn_as_waiting_until_the_chain_says_it() {
    let mut w = world().open();
    assert!(!w.screen().contains(PENDING));
    // As the plugin's `extend` does before it sends anything: alice
    // extends bob 25 hours where it was 10.
    picture::begin(Change::Extend {
        peer: account("bob"),
        unit: HOUR,
        amount: 2500,
        fee_ppm: 2500,
        forwarding: true,
    });
    w.push();
    assert_eq!(PENDING, "waiting for the chain");
    let row = w.line("@bob");
    assert!(row.starts_with("@bob HOUR 0.00 3.50 25.00 10.00 "), "{row}");
    assert!(row.ends_with("(waiting for the chain)"), "{row}");
    assert!(!w.line("@dan").contains(PENDING), "the other tie is not");
    // In full too.
    w.key("Down");
    w.key("Enter");
    assert!(w
        .screen()
        .contains("A change you made here is waiting for the chain."));
    w.key("Esc");
    // The chain says it: it is drawn as it stands, and no longer as waiting.
    w.chain_says(FavorUi::Extended {
        by: account("alice"),
        to: account("bob"),
        unit: favor_core::Unit(HOUR),
        by_limit: 2500,
        by_fee_ppm: 2500,
        by_forwarding: true,
        to_limit: 1000,
        to_fee_ppm: 0,
        to_forwarding: false,
        balance: 350,
    });
    assert_eq!(
        columns(&w, "@bob")[..6],
        ["@bob", "HOUR", "0.00", "3.50", "25.00", "10.00"]
    );
    assert!(!w.screen().contains(PENDING), "{}", w.screen());
    assert!(w.commands().is_empty(), "{:?}", w.commands());
}

/// While the plugin's answers do not follow the chain by themselves, the
/// view says so, and `r` opens its queries anew (which is when the plugin
/// reads then). Otherwise it says nothing of it.
#[test]
fn a_view_that_is_not_following_says_so_and_r_opens_its_queries_anew() {
    let mut w = World {
        not_followed: true,
        ..world()
    }
    .open();
    assert_eq!(
        NOT_FOLLOWED,
        "Not updating by itself right now. r reads again."
    );
    assert!(w.screen().contains(NOT_FOLLOWED));
    let before = w.open[0].0;
    w.key("r");
    assert_eq!(w.commands(), ["live"]);
    assert_eq!(w.queries().len(), 1, "the query before was let go of");
    assert_ne!(w.open[0].0, before);
    assert_eq!(
        w.queries()[0],
        queries::people::Variables {}.request().unwrap()
    );
    // Followed again: the line is gone, with no key pressed.
    w.not_followed = false;
    w.push();
    assert!(!w.screen().contains(NOT_FOLLOWED));
    assert!(!w.hint().contains("read again"));
}

/// Why the plugin's answers do not follow the chain is said beside the
/// line that says they do not, as the plugin says it: the kind and the
/// words of what its subscription ended with.
#[test]
fn a_view_that_is_not_following_says_why_in_the_plugins_words() {
    let mut w = world().open();
    assert!(!w.screen().contains(NOT_FOLLOWED));
    let ended = |w: &mut World, kind: &str, text: &str| {
        w.not_followed = true;
        picture::held(|held| {
            held.ended = Some(held::Ended {
                kind: kind.into(),
                text: text.into(),
            })
        });
        w.push();
        w.line(NOT_FOLLOWED)
    };
    assert_eq!(
        ended(
            &mut w,
            "no-place",
            "the node follows no more subscribers now"
        ),
        format!("{NOT_FOLLOWED} (no-place: the node follows no more subscribers now)")
    );
    // One that has no kind: its words alone.
    assert_eq!(
        ended(&mut w, "", "it ended, and no reason was given"),
        format!("{NOT_FOLLOWED} (it ended, and no reason was given)")
    );
    // Followed again: nothing of it is left, with no key pressed.
    w.not_followed = false;
    picture::held(|held| held.ended = None);
    w.push();
    assert!(!w.screen().contains(NOT_FOLLOWED));
    assert!(!w.screen().contains("no reason was given"));
}

/// Fault caught: whether a request ran out was said by this device's
/// clock. It is said by THE CHAIN'S OWN TIME, which the plugin's answer of
/// the requests carries (the time of the node's answer they were read
/// from), and by nothing else: a device whose clock is a year ahead says
/// "ran out" of nothing the chain's time is not past, and a request the
/// chain's time is not past is said WHEN it runs out, never "open".
#[test]
fn a_request_ran_out_by_the_chains_time_and_by_no_clock_of_the_device() {
    let request = |name: u8, expires_at| live::Request {
        name: vec![name; 32],
        unit: PSI,
        amount: P,
        expires_at,
        ..Default::default()
    };
    let mut w = World {
        requests: vec![request(0xa1, NOW - 1), request(0xb2, NOW + 60)],
        ..world()
    }
    .open();
    // This device's clock is a year ahead of the chain.
    client::advance(365 * 86_400_000);
    w.key("q");
    assert_eq!(
        w.line("a1a1a1a1a1a1"),
        "> a1a1a1a1a1a1 1.00 PSI anybody ran out 2026-12-17 14:04 UTC"
    );
    assert_eq!(
        w.line("b2b2b2b2b2b2"),
        "b2b2b2b2b2b2 1.00 PSI anybody 2026-12-17 14:06 UTC"
    );
    assert!(w
        .line("Runs out")
        .ends_with("(the chain's time when read: 2026-12-17 14:05 UTC)"));
    // The device's clock moves on, and something is drawn: nothing changes.
    client::advance(120_000);
    w.key("Down");
    assert!(!w.line("b2b2b2b2b2b2").contains("ran out"));
    // The plugin reads the requests again, two minutes of the chain's
    // time later: its answer says that time, and by it the other ran out
    // too. No key is pressed.
    w.later = 120;
    w.read();
    w.push();
    assert_eq!(
        w.line("b2b2b2b2b2b2"),
        "> b2b2b2b2b2b2 1.00 PSI anybody ran out 2026-12-17 14:06 UTC"
    );
    assert!(w
        .line("Runs out")
        .ends_with("(the chain's time when read: 2026-12-17 14:07 UTC)"));
    assert_eq!(
        w.commands(),
        ["live"],
        "only the requests' query was opened"
    );
}

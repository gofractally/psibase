//! The view without a client: its screen is delivered a size and keys by
//! hand, and the frames it sends are read back as text. ITS APP'S PLUGIN
//! IS PLAYED HERE, with the plugin's own bytes: a live query is answered
//! with the answer the plugin's tests keep for that very request
//! (`ui/src/fixtures/`), and what the view has the plugin DO is written
//! down. So these say WHEN the view opens a query, lets go of one, and has
//! the plugin read.
//!
//! (One view to a test: the view's own state is its thread's.)

use mail_cli_view::__dispatcher as view;
use psibase_client_plugin::envelope::{CANCEL, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::testing as client;
use psibase_client_plugin::term::{Frame, Key};

const PLUGIN: &str = "mail";
/// The id the plugin's tests gave the letter "One".
const ONE: &str = "00001001010101010101010101010101";

fn kept(name: &str) -> Vec<u8> {
    let file = format!(
        "{}/../ui/src/fixtures/{name}.bin",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(&file).unwrap_or_else(|_| panic!("{file}"))
}

fn text(frame: &Frame) -> String {
    let mut rows = vec![vec![' '; frame.cols as usize]; frame.rows as usize];
    for run in &frame.runs {
        for (i, ch) in run.text.chars().enumerate() {
            if let Some(cell) = rows[run.y as usize].get_mut(run.x as usize + i) {
                *cell = ch;
            }
        }
    }
    let lines: Vec<String> = rows
        .into_iter()
        .map(|r| r.into_iter().collect::<String>().trim_end().to_string())
        .collect();
    lines.join("\n").trim_end().to_string()
}

/// The plugin, played: what the view asked of it.
#[derive(Default)]
struct Played {
    /// Every query the view opened, in order: "inbox", "letter".
    opened: Vec<&'static str>,
    /// The queries that are open now, by the request that opened each.
    open: Vec<(u64, &'static str)>,
    /// Everything the view had the plugin do, in order.
    asked: Vec<String>,
    /// What `check` fails with, if it does.
    check_fails: Option<String>,
    screen: String,
}

impl Played {
    /// Answers what the view sent until it sends nothing more.
    fn serve(&mut self) {
        for _ in 0..200 {
            let sent = client::sent();
            if sent.is_empty() {
                return;
            }
            for envelope in sent {
                assert!(
                    envelope.to == HOST || envelope.to == PLUGIN,
                    "a view sends to its own app's plugin and to the screen, nothing else: {envelope:?}"
                );
                match (envelope.to.as_str(), envelope.method.as_str()) {
                    (HOST, "frame") => {
                        self.screen = text(&psio::from_pssz::<(Frame,)>(&envelope.body).unwrap().0)
                    }
                    (HOST, "hint") => {}
                    // (The view let go of a live query.)
                    (HOST, CANCEL) => {
                        let gone: u64 = psio::from_pssz(&envelope.body).unwrap();
                        self.open.retain(|(request, _)| *request != gone);
                    }
                    (PLUGIN, "live") => {
                        let (query,): (Vec<u8>,) = psio::from_pssz(&envelope.body).unwrap();
                        // THE PLUGIN'S OWN BYTES: the request its tests keep, and the answer they keep for it.
                        let name = match query {
                            q if q == kept("inbox.request") => "inbox",
                            q if q == kept("letter.request") => "letter",
                            other => panic!(
                                "the view opened a query the plugin's tests do not keep: {other:?}"
                            ),
                        };
                        self.opened.push(name);
                        self.open.push((envelope.request, name));
                        let item = Live {
                            block: 0,
                            pending: false,
                            followed: false,
                            answer: kept(&format!("{name}.answer")),
                        };
                        client::reply(view, envelope.request, NEXT, psio::to_pssz(&item));
                    }
                    (PLUGIN, "check") => {
                        self.asked.push("check".to_string());
                        match &self.check_fails {
                            Some(why) => {
                                client::reply(view, envelope.request, ERROR, psio::to_pssz(why))
                            }
                            None => client::reply(view, envelope.request, OK, Vec::new()),
                        }
                    }
                    (PLUGIN, "mark_read") => {
                        let (id,): (String,) = psio::from_pssz(&envelope.body).unwrap();
                        self.asked.push(format!("mark_read {id}"));
                        client::reply(view, envelope.request, OK, Vec::new());
                    }
                    (to, method) => panic!("the view asked {to} for {method}"),
                }
            }
        }
        panic!("the view never came to rest");
    }

    /// Opens the view at 100x20, bob signed in.
    fn start(mut self) -> Played {
        client::reset();
        client::login(view, "bob", PLUGIN, "c0ffee");
        client::request(view, HOST, 0, "resize", psio::to_pssz(&(100u16, 20u16)));
        self.serve();
        self
    }

    fn key(&mut self, code: &str) {
        let key = Key {
            code: code.to_string(),
            ctrl: false,
            alt: false,
        };
        client::request(view, HOST, 0, "key", psio::to_pssz(&(key,)));
        self.serve();
    }

    fn open(&self) -> Vec<&'static str> {
        self.open.iter().map(|(_, name)| *name).collect()
    }
}

const INBOX: &str = "Mail: Inbox\n  Not live, as of 2024-01-01 00:00 (UTC)\n\n\
                     >* alice              2023-11-14 22:13  One  The first line of One.\n\n  \
                     1 could not be opened.";

#[test]
fn the_view_opens_the_inboxs_query_and_asks_the_plugin_nothing_else() {
    let mut p = Played::default().start();
    assert_eq!(p.screen, INBOX);
    assert_eq!((p.opened.clone(), p.open()), (vec!["inbox"], vec!["inbox"]));
    assert_eq!(p.asked, Vec::<String>::new());
    // A second size is the same view: nothing is opened again.
    client::request(view, HOST, 0, "resize", psio::to_pssz(&(90u16, 20u16)));
    p.serve();
    assert_eq!(p.opened, ["inbox"]);
    assert_eq!(p.asked, Vec::<String>::new());
}

#[test]
fn r_has_the_plugin_read_again_and_a_check_that_fails_is_said_over_what_is_shown() {
    let mut p = Played::default().start();
    p.key("r");
    assert_eq!(p.asked, ["check"]);
    assert_eq!(p.screen, INBOX);
    // No query was opened for it: what the plugin read comes by the one that is open.
    assert_eq!(p.opened, ["inbox"]);
    p.check_fails = Some("the vault is locked".to_string());
    p.key("r");
    assert_eq!(p.asked, ["check", "check"]);
    assert_eq!(
        p.screen,
        format!("{INBOX}\n\n  Not checked: the vault is locked")
    );
    // The next check that reads says it no longer.
    p.check_fails = None;
    p.key("r");
    assert_eq!(p.screen, INBOX);
}

#[test]
fn a_letter_that_is_open_is_watched_and_let_go_of_when_it_is_left() {
    let mut p = Played::default().start();
    p.key("Enter");
    // Opened: kept on the device by the plugin, and its text is that letter's own query.
    assert_eq!(p.asked, [format!("mark_read {ONE}")]);
    assert_eq!(
        (p.opened.clone(), p.open()),
        (vec!["inbox", "letter"], vec!["inbox", "letter"])
    );
    assert_eq!(
        p.screen,
        "Mail: One\nFrom alice   2023-11-14 22:13 (UTC)\n\nThe first line of One.\nIts second line."
    );
    // A key that changes nothing opens nothing more.
    p.key("x");
    assert_eq!(p.opened, ["inbox", "letter"]);
    // Left: its query is let go of, the inbox's stays, and nothing is read for it.
    p.key("Esc");
    assert_eq!(p.open(), ["inbox"]);
    assert_eq!(p.screen, INBOX);
    assert_eq!(p.asked, [format!("mark_read {ONE}")]);
}

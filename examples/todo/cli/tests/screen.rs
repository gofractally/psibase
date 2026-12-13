//! The terminal view with no client and no chain: it is given a size and
//! keys by hand, its app's plugin is PLAYED here (a list in memory), and
//! the frames it draws are read back as text.
//!
//! This is what "a view is only a view" buys: the whole screen is tested
//! with nothing but the plugin's interface.

use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::rt::testing as client;
use psibase_client_plugin::term::{Frame, Key};
use psibase_client_plugin::{Connection, Edge, PageInfo};
use todo_cli::__dispatcher as view;
use todo_client_api::{api::args, Item};

/// The app the view is opened for. Deliberately not "todo": the view must
/// work under whatever account the app is deployed on.
const PLUGIN: &str = "my-tasks";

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

/// The plugin, played: the list it holds and what the view asked of it.
#[derive(Default)]
struct Played {
    items: Vec<Item>,
    asked: Vec<String>,
    /// What the next command fails with, if it is to fail.
    refuse: Option<String>,
    hint: String,
    quit: bool,
    screen: String,
}

impl Played {
    fn serve(&mut self) {
        for _ in 0..200 {
            let sent = client::sent();
            if sent.is_empty() {
                return;
            }
            for envelope in sent {
                assert!(envelope.to == HOST || envelope.to == PLUGIN, "a view sends to its own app's plugin and to the screen, nothing else: {envelope:?}");
                if envelope.to == HOST {
                    match envelope.method.as_str() {
                        "frame" => {
                            self.screen =
                                text(&psio::from_pssz::<(Frame,)>(&envelope.body).unwrap().0)
                        }
                        "hint" => {
                            self.hint = psio::from_pssz::<(String,)>(&envelope.body).unwrap().0
                        }
                        "quit" => self.quit = true,
                        other => panic!("the view asked the client for {other}"),
                    }
                    continue;
                }
                self.answer(&envelope);
            }
        }
        panic!("the view never came to rest");
    }

    fn answer(&mut self, envelope: &Envelope) {
        if envelope.method != "items" {
            if let Some(refusal) = self.refuse.take() {
                client::reply(view, envelope.request, ERROR, psio::to_pssz(&refusal));
                return;
            }
        }
        let body = match envelope.method.as_str() {
            "items" => {
                let edges = self
                    .items
                    .iter()
                    .cloned()
                    .map(|node| Edge {
                        cursor: node.id.to_string(),
                        node,
                    })
                    .collect();
                psio::to_pssz(&Connection {
                    edges,
                    page_info: PageInfo::default(),
                    block: 0,
                })
            }
            "add" => {
                let a: args::add = psio::from_pssz(&envelope.body).unwrap();
                let id = self.items.last().map_or(1, |item| item.id + 1);
                self.items.push(Item {
                    id,
                    text: a.text.clone(),
                    done: false,
                });
                self.asked.push(format!("add {}", a.text));
                psio::to_pssz(&format!("Added \"{}\" to your to-do list", a.text))
            }
            "done" => {
                let a: args::done = psio::from_pssz(&envelope.body).unwrap();
                self.items
                    .iter_mut()
                    .filter(|item| item.id == a.id)
                    .for_each(|item| item.done = true);
                self.asked.push(format!("done {}", a.id));
                psio::to_pssz(&format!("Marked item {} as done", a.id))
            }
            "remove" => {
                let a: args::remove = psio::from_pssz(&envelope.body).unwrap();
                self.items.retain(|item| item.id != a.id);
                self.asked.push(format!("remove {}", a.id));
                psio::to_pssz(&format!("Removed item {} from your to-do list", a.id))
            }
            other => panic!("the view asked its plugin for {other}"),
        };
        client::reply(view, envelope.request, OK, body);
    }

    /// Opens the view at 60x12.
    fn open(mut self) -> Played {
        client::reset();
        client::login(view, "alice", PLUGIN, "c0ffee");
        client::request(view, HOST, 0, "resize", psio::to_pssz(&(60u16, 12u16)));
        self.serve();
        self
    }

    fn key(&mut self, code: &str) -> &str {
        let key = Key {
            code: code.to_string(),
            ctrl: false,
            alt: false,
        };
        client::request(view, HOST, 0, "key", psio::to_pssz(&(key,)));
        self.serve();
        &self.screen
    }

    fn keys(&mut self, text: &str) {
        for ch in text.chars() {
            self.key(&ch.to_string());
        }
    }
}

fn item(id: u32, text: &str, done: bool) -> Item {
    Item {
        id,
        text: text.to_string(),
        done,
    }
}

#[test]
fn an_empty_list_invites_the_first_item() {
    let played = Played::default().open();
    assert!(played.screen.contains("To do"), "{}", played.screen);
    assert!(
        played
            .screen
            .contains("Nothing to do. Press a to add something."),
        "{}",
        played.screen
    );
    assert_eq!(
        played.hint,
        "a add   Space done   x remove   ↑↓ move   Esc leave"
    );
}

#[test]
fn the_list_is_shown_with_done_items_ticked() {
    let played = Played {
        items: vec![item(1, "Buy milk", false), item(2, "Call mum", true)],
        ..Default::default()
    }
    .open();
    assert!(
        played.screen.contains("▸ [ ] Buy milk"),
        "{}",
        played.screen
    );
    assert!(
        played.screen.contains("  [x] Call mum"),
        "{}",
        played.screen
    );
}

#[test]
fn typing_an_item_and_enter_adds_it() {
    let mut played = Played::default().open();
    played.key("a");
    assert_eq!(played.hint, "Enter add it   Esc cancel");
    played.keys("Buy milk");
    assert!(played.screen.contains("New: Buy milk"), "{}", played.screen);
    played.key("Enter");
    assert_eq!(played.asked, ["add Buy milk"]);
    assert!(
        played.screen.contains("▸ [ ] Buy milk"),
        "{}",
        played.screen
    );
    assert!(
        played
            .screen
            .contains("Added \"Buy milk\" to your to-do list"),
        "{}",
        played.screen
    );
}

#[test]
fn escape_while_typing_adds_nothing() {
    let mut played = Played::default().open();
    played.key("a");
    played.keys("Buy");
    played.key("Esc");
    assert!(played.asked.is_empty());
    assert!(
        !played.quit,
        "Esc while typing cancels the typing, it does not leave"
    );
    played.key("Esc");
    assert!(played.quit);
}

#[test]
fn space_finishes_and_x_removes_the_item_the_arrow_is_on() {
    let mut played = Played {
        items: vec![item(1, "Buy milk", false), item(4, "Call mum", false)],
        ..Default::default()
    }
    .open();
    played.key("Down");
    played.key(" ");
    assert_eq!(played.asked, ["done 4"]);
    assert!(
        played.screen.contains("▸ [x] Call mum"),
        "{}",
        played.screen
    );
    played.key("x");
    assert_eq!(played.asked, ["done 4", "remove 4"]);
    assert!(!played.screen.contains("Call mum"), "{}", played.screen);
    assert!(
        played.screen.contains("▸ [ ] Buy milk"),
        "{}",
        played.screen
    );
}

#[test]
fn a_refusal_is_shown_in_the_plugins_words() {
    let mut played = Played {
        items: vec![item(1, "Buy milk", false)],
        refuse: Some("you have no such item".to_string()),
        ..Default::default()
    }
    .open();
    played.key("x");
    assert!(
        played.screen.contains("you have no such item"),
        "{}",
        played.screen
    );
    assert!(played.screen.contains("Buy milk"), "{}", played.screen);
}

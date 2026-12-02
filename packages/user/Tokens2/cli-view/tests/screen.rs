//! The view without a client: keys and the plugin's replies and events are
//! delivered by hand, and the frames it sends are read back as text.

use psibase_client_plugin::envelope::{Envelope, HOST, OK};
use psibase_client_plugin::rt::testing as client;
use psibase_client_plugin::term::{Frame, Key};
use psibase_client_plugin::{Connection, Edge, Page, PageInfo};
use tokens2_cli_view::__dispatcher as view;
use tokens2_client_api::{self as api, api::args};

const PLUGIN: &str = "tokens2";

fn text(frame: &Frame) -> String {
    let mut rows = vec![vec![' '; frame.cols as usize]; frame.rows as usize];
    for run in &frame.runs {
        for (i, ch) in run.text.chars().enumerate() {
            if let Some(cell) = rows[run.y as usize].get_mut(run.x as usize + i) {
                *cell = ch;
            }
        }
    }
    rows.into_iter().map(|r| r.into_iter().collect::<String>().trim_end().to_string()).collect::<Vec<_>>().join("\n")
}

/// The last frame among what was sent, and the requests to the plugin.
fn sent() -> (Option<String>, Vec<Envelope>) {
    let sent = client::sent();
    let frame = sent
        .iter()
        .rev()
        .find(|e| e.to == HOST && e.method == "frame")
        .map(|e| text(&psio::from_pssz::<(Frame,)>(&e.body).unwrap().0));
    // A view sends to its own app's plugin and to the screen, nothing else.
    assert!(sent.iter().all(|e| e.to == HOST || e.to == PLUGIN), "{sent:?}");
    (frame, sent.into_iter().filter(|e| e.to == PLUGIN).collect())
}

fn key(code: &str) -> (Option<String>, Vec<Envelope>) {
    let key = Key { code: code.to_string(), ctrl: false, alt: false };
    client::request(view, HOST, 0, "key", psio::to_pssz(&(key,)));
    sent()
}

fn reply<T: psio::pssz::PsszPack<psio::Pssz>>(request: &Envelope, value: &T) -> (Option<String>, Vec<Envelope>) {
    client::reply(view, request.request, OK, psio::to_pssz(value));
    sent()
}

fn token(id: u32, symbol: &str) -> api::TokenInfo {
    api::TokenInfo { id, precision: 4, symbol: symbol.to_string(), ..api::TokenInfo::default() }
}

fn balance(id: u32, symbol: &str, amount: &str) -> api::BalanceLine {
    api::BalanceLine {
        token: token(id, symbol),
        amount: amount.to_string(),
        held_for_me: "0.0000".into(),
        held_for_others: "0.0000".into(),
        state: api::state::ASK.into(),
    }
}

fn page(lines: Vec<api::BalanceLine>, more: bool) -> Connection<api::BalanceLine> {
    let edges: Vec<Edge<api::BalanceLine>> =
        lines.into_iter().map(|node| Edge { cursor: format!("c{}", node.token.id), node }).collect();
    Connection {
        page_info: PageInfo {
            has_next_page: more,
            has_previous_page: false,
            start_cursor: edges.first().map(|e| e.cursor.clone()).unwrap_or_default(),
            end_cursor: edges.last().map(|e| e.cursor.clone()).unwrap_or_default(),
        },
        edges,
        block: 40,
    }
}

fn summary() -> api::Summary {
    api::Summary { user: "alice".into(), block: 40, status: api::sync::LIVE.into(), balances: 2, ..api::Summary::default() }
}

/// Opens the view at 90x14 and answers its first two reads.
fn open(lines: Vec<api::BalanceLine>, more: bool) -> String {
    client::reset();
    client::login(view, "alice", PLUGIN, "c0ffee");
    assert!(client::sent().is_empty(), "a view does nothing until it has a screen");
    client::request(view, HOST, 0, "resize", psio::to_pssz(&(90u16, 14u16)));
    let (frame, asked) = sent();
    assert!(frame.unwrap().contains("reading your wallet"));
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].method, "summary");
    let (_, asked) = reply(&asked[0], &summary());
    assert_eq!(asked[0].method, "balances");
    // A page is asked for by size: the rows there is room for.
    let asked_page = psio::from_pssz::<args::balances>(&asked[0].body).unwrap().page;
    assert_eq!(asked_page, Page::first(9));
    let (frame, asked) = reply(&asked[0], &page(lines, more));
    // And what other apps asked that waits for the user: nothing.
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].method, "decisions");
    let (later, asked) = reply(&asked[0], &Connection::<api::Asking>::default());
    assert!(asked.is_empty());
    later.or(frame).unwrap()
}

#[test]
fn balances_are_shown_and_an_event_changes_the_row() {
    let screen = open(vec![balance(1, "psi", "100.0000"), balance(7, "", "3.0000")], false);
    assert!(screen.contains("alice  ·  current as of block 40"), "{screen}");
    assert!(screen.lines().any(|l| l.contains("PSI") && l.contains("100.0000")), "{screen}");
    assert!(screen.lines().any(|l| l.contains("#7") && l.contains("3.0000")), "{screen}");

    // The plugin says a balance changed: the view folds nothing itself, it
    // reads the page it shows again (the same size), and shows that.
    let changed = balance(1, "psi", "125.0000");
    client::request(view, PLUGIN, 0, "balance_changed", psio::to_pssz(&(changed.clone(),)));
    let (_, asked) = sent();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].method, "balances");
    assert_eq!(psio::from_pssz::<args::balances>(&asked[0].body).unwrap().page, Page::first(9));
    let (frame, asked) = reply(&asked[0], &page(vec![changed, balance(7, "", "3.0000")], false));
    assert!(asked.is_empty());
    let screen = frame.unwrap();
    assert!(screen.contains("125.0000") && !screen.contains("100.0000"), "{screen}");
}

#[test]
fn scrolling_to_the_end_of_a_page_asks_for_the_next() {
    let first: Vec<api::BalanceLine> = (1..=9).map(|i| balance(i, "", "1.0000")).collect();
    let screen = open(first, true);
    assert!(screen.contains("more below"), "{screen}");
    let mut asked = Vec::new();
    for _ in 0..8 {
        asked = key("Down").1;
        if !asked.is_empty() {
            break;
        }
    }
    assert_eq!(asked.len(), 1, "moving near the end of what is loaded asks for more");
    let next = psio::from_pssz::<args::balances>(&asked[0].body).unwrap().page;
    assert_eq!(next, Page::after(9, "c9"));
    let (frame, _) = reply(&asked[0], &page(vec![balance(10, "", "2.0000")], false));
    assert!(!frame.unwrap().contains("more below"));
}

#[test]
fn the_send_form_turns_keys_into_one_command() {
    open(vec![balance(1, "psi", "100.0000")], false);
    let (frame, asked) = key("s");
    assert!(asked.is_empty());
    assert!(frame.unwrap().contains("Send"));
    for ch in "bob".chars() {
        key(&ch.to_string());
    }
    key("Tab");
    for ch in "2.5".chars() {
        key(&ch.to_string());
    }
    key("Tab");
    let (frame, _) = key("Tab");
    let screen = frame.unwrap();
    assert!(screen.contains("bob") && screen.contains("2.5") && screen.contains("psi"), "{screen}");
    // Enter on the last field: the token is looked up, then sent.
    let (frame, asked) = key("Enter");
    assert!(frame.unwrap().contains("Working"));
    let asked: Vec<Envelope> = asked.into_iter().filter(|e| e.method == "find_token").collect();
    assert_eq!(asked[0].method, "find_token");
    let (_, asked) = reply(&asked[0], &Some(token(1, "psi")));
    assert_eq!(asked[0].method, "send");
    let send = psio::from_pssz::<args::send>(&asked[0].body).unwrap();
    assert_eq!((send.token, send.to.as_str(), send.amount.as_str(), send.require_ack), (1, "bob", "2.5", false));
    let receipt = api::Receipt { request: 1, transaction: "ab".repeat(32), block: None };
    let (frame, _) = reply(&asked[0], &receipt);
    assert!(frame.unwrap().contains("Sent 2.5 PSI to bob"));
}

#[test]
fn the_command_line_and_a_failure() {
    open(vec![balance(1, "psi", "100.0000")], false);
    key(":");
    for ch in "send bob 5 psi".chars() {
        key(&ch.to_string());
    }
    let (frame, _) = key("x");
    assert!(frame.unwrap().contains(":send bob 5 psix"));
    key("Backspace");
    let (_, asked) = key("Enter");
    assert_eq!(asked[0].method, "find_token");
    let (_, asked) = reply(&asked[0], &Some(token(1, "psi")));
    assert_eq!(asked[0].method, "send");
    client::reply(view, asked[0].request, "error", psio::to_pssz(&"you did not approve the transaction".to_string()));
    let (frame, _) = sent();
    assert!(frame.unwrap().contains("you did not approve the transaction"));
}

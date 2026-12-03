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

// ---------------------------------------------------------------------
// The approval screen: another app's request, as the plugin recorded it.

/// The colour of an account's name (`draw::NAME`: light magenta), as a
/// frame carries it.
const NAME_COLOUR: u32 = 14;

/// The last frame's runs.
fn runs() -> (Vec<psibase_client_plugin::term::Run>, Vec<Envelope>) {
    let sent = client::sent();
    let frame = sent.iter().rev().find(|e| e.to == HOST && e.method == "frame").map(|e| psio::from_pssz::<(Frame,)>(&e.body).unwrap().0);
    (frame.map(|f| f.runs).unwrap_or_default(), sent.into_iter().filter(|e| e.to == PLUGIN).collect())
}

fn payment(first: Option<u64>, memo: &str) -> api::Requested {
    api::Requested {
        id: "0123456789abcdef0123456789abcdef".into(),
        asker: "shop".into(),
        sender: "shop".into(),
        user: "alice".into(),
        what: api::what::PAYMENT.into(),
        token: 1,
        amount: "1.5000".into(),
        units: "15000".into(),
        from: api::Address::own("alice"),
        to: api::Address::held("shop", "alice", 16),
        memo: memo.into(),
        standing: None,
        made: 1_800_000_000,
        expires: 1_800_000_900,
        state: api::request_state::PENDING.into(),
        first_time: first.is_none(),
        first_approved: first,
        back: None,
    }
}

/// The client brings the view forward for a request: what the view asks
/// its plugin, answered; the screen it then shows.
fn presented(request: &api::Requested) -> String {
    open(vec![balance(1, "psi", "100.0000")], false);
    client::request(view, HOST, 0, "present", psio::to_pssz(&("request".to_string(), request.id.clone())));
    let (_, asked) = sent();
    assert_eq!(asked.len(), 1, "the id is all it has: everything shown is asked of the plugin");
    assert_eq!(asked[0].method, "request");
    assert_eq!(psio::from_pssz::<args::request>(&asked[0].body).unwrap().id, request.id);
    let (frame, asked) = reply(&asked[0], request);
    if request.token != 0 {
        assert_eq!(asked[0].method, "token");
        reply(&asked[0], &Some(token(1, "psi")));
    }
    let _ = frame;
    // (A terminal of an ordinary size: the whole screen is in it.)
    client::request(view, HOST, 0, "resize", psio::to_pssz(&(100u16, 30u16)));
    sent().0.unwrap()
}

#[test]
fn the_approval_screen_names_who_asks_first_and_on_the_approve_key_and_shows_the_request_as_recorded() {
    let screen = presented(&payment(None, "tea"));
    let rows: Vec<&str> = screen.lines().collect();
    assert!(rows[1].contains("@shop") && rows[0].contains('┌') && rows[2].contains('└'), "the asking app, in a box of its own, first:\n{screen}");
    for said in [
        "@shop asks the wallet to move your tokens",
        "Pay     1.5000 PSI",
        "From    your balance (@alice)",
        "To      what @shop holds for @alice (type 16)",
        "Memo    tea",
        "You have not approved anything for @shop on this device before.",
        "a   Approve 1.5000 PSI for @shop",
        "f   Approve, and let @shop do the like in future (you set the limits)",
        "d   Decline",
    ] {
        assert!(screen.contains(said), "{said}:\n{screen}");
    }
    assert!(!screen.contains("Anyone can make an account"), "the caution is off for a request on record");
    assert!(!screen.contains("0123456789abcdef"), "an id is not something a person reads");
    // Approve once: one key, one call with the id and nothing else.
    let (_, asked) = key("a");
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].method, "decide");
    let a = psio::from_pssz::<args::decide>(&asked[0].body).unwrap();
    assert_eq!((a.id.as_str(), a.allow), ("0123456789abcdef0123456789abcdef", true));
    let (frame, _) = reply(&asked[0], &api::Back::default());
    let frame = frame.unwrap();
    assert!(frame.contains("Approved for @shop: 1.5000 PSI") && !frame.contains("asks the wallet"), "decided: the screen is left\n{frame}");
}

#[test]
fn a_later_approval_says_when_the_first_was_and_a_decline_is_one_key() {
    // 1 800 000 000 s is 2027-01-15.
    let screen = presented(&payment(Some(1_800_000_000), "tea"));
    assert!(screen.contains("You first approved @shop here on 2027-01-15."), "{screen}");
    assert!(!screen.contains("You have not approved"));
    let (_, asked) = key("d");
    let a = psio::from_pssz::<args::decide>(&asked[0].body).unwrap();
    assert!(!a.allow);
    let (frame, _) = reply(&asked[0], &api::Back::default());
    assert!(frame.unwrap().contains("Declined: @shop moves nothing"));
}

#[test]
fn an_account_name_is_marked_and_what_somebody_wrote_is_not() {
    presented(&payment(None, "for @bank and @alice"));
    client::request(view, HOST, 0, "resize", psio::to_pssz(&(100u16, 24u16)));
    let (runs, _) = runs();
    let named: Vec<&str> = runs.iter().filter(|r| r.fg == NAME_COLOUR && r.text.contains('@')).map(|r| r.text.trim()).collect();
    assert!(named.iter().filter(|text| **text == "@shop").count() >= 4, "every mention of the asking app: {named:?}");
    assert_eq!(named.iter().filter(|text| **text == "@alice").count(), 2, "the user, where the program says it (not in the memo): {named:?}");
    assert!(named.iter().all(|text| *text == "@shop" || *text == "@alice"), "a name is whole, exact, and alone in its run: {named:?}");
    // The memo is shown as it was written, in no name's colour.
    // (A frame's runs end at a blank: the memo's words are runs of their own.)
    let row = runs.iter().find(|r| r.text.contains("Memo")).expect("the memo's row").y;
    let memo: Vec<_> = runs.iter().filter(|r| r.y == row).collect();
    assert!(memo.iter().any(|r| r.text.contains("@bank")) && memo.iter().any(|r| r.text.contains("@alice")), "{memo:?}");
    assert!(memo.iter().all(|r| r.fg != NAME_COLOUR && r.style == 0), "{memo:?}");
}

#[test]
fn in_future_asks_the_user_for_the_limits_and_sends_them_with_the_id() {
    let mut request = payment(None, "tea");
    request.standing = Some(api::Limits { each: "2".into(), total: "5".into(), days: 30 });
    let screen = presented(&request);
    assert!(screen.contains("@shop also asks to do the like in future without asking: 2 PSI a payment, 5 PSI in any 30 days."), "{screen}");
    let (frame, asked) = key("f");
    assert!(asked.is_empty(), "nothing is decided by opening the limits");
    let frame = frame.unwrap();
    assert!(frame.contains("What @shop may pay there without asking, from now on:"), "{frame}");
    assert!(frame.contains("At most, a payment (PSI)") && frame.contains("Enter   Approve 1.5000 PSI and these limits for @shop"), "{frame}");
    // What was proposed is filled in; the user changes the first field to 1.
    key("Backspace");
    key("1");
    key("Enter");
    key("Enter");
    let (_, asked) = key("Enter");
    assert_eq!(asked[0].method, "decide_standing");
    let a = psio::from_pssz::<args::decide_standing>(&asked[0].body).unwrap();
    assert_eq!((a.id.as_str(), a.each.as_str(), a.total.as_str(), a.days), ("0123456789abcdef0123456789abcdef", "1", "5", 30));
    // Decided: what the screen says of the permission is what the USER set
    // (1 a payment), and what the asker proposed (2) is nowhere on it.
    let (frame, _) = reply(&asked[0], &api::Back::default());
    let frame = frame.unwrap();
    assert!(frame.contains("Approved for @shop: 1.5000 PSI") && frame.contains("; in future up to 1 PSI a payment, 5 PSI in any 30 days"), "{frame}");
    assert!(!frame.contains("2 PSI a payment") && !frame.contains("also asks"), "the proposal is not shown as what was given\n{frame}");
}

#[test]
fn a_request_of_a_kind_the_wallet_does_not_know_is_never_shown_as_a_payment() {
    let mut request = payment(None, "tea");
    request.what = "read".into();
    request.token = 0;
    let screen = presented(&request);
    assert!(screen.contains("@shop asks for something this wallet cannot show") && !screen.contains("Pay ") && !screen.contains("Approve"), "{screen}");
    let (_, asked) = key("a");
    assert!(asked.is_empty(), "it cannot be approved");
    let (_, asked) = key("f");
    assert!(asked.is_empty());
}

#[test]
fn an_id_nothing_is_under_shows_nothing_of_a_request() {
    open(vec![balance(1, "psi", "100.0000")], false);
    client::request(view, HOST, 0, "present", psio::to_pssz(&("request".to_string(), "ffffffffffffffffffffffffffffffff".to_string())));
    let (_, asked) = sent();
    client::reply(view, asked[0].request, psibase_client_plugin::envelope::ERROR, psio::to_pssz(&"no-request: there is no such request to decide here".to_string()));
    let (frame, _) = sent();
    let frame = frame.unwrap();
    assert!(frame.contains("No such request waits here") && frame.contains("PSI") && !frame.contains("Approve"), "{frame}");
}

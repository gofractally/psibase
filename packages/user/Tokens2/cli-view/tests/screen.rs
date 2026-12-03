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

/// A balance's row, as the plugin answers one (its words are made up
/// here: the plugin's own are the cases', further down).
fn balance(id: u32, symbol: &str, amount: &str) -> api::AccountRow {
    let name = if symbol.is_empty() { format!("Token #{id}") } else { symbol.to_uppercase() };
    let send = api::RowAction { label: "Send".into(), primary: true, form: true, draft: api::Draft { token: id, ..api::Draft::of(api::draft::SEND) } };
    api::AccountRow {
        token: token(id, symbol),
        token_name: name.clone(),
        address: api::Address::own("alice"),
        group: "Yours".into(),
        route: format!("/token/{id}/alice/0"),
        amount: amount.to_string(),
        spendable: true,
        shown: api::Shown { what: name.clone(), amount: format!("{amount} {name}"), actions: vec![send], ..api::Shown::default() },
        ..api::AccountRow::default()
    }
}

fn page<T>(rows: Vec<T>, more: bool) -> Connection<T> {
    let edges: Vec<Edge<T>> = rows.into_iter().enumerate().map(|(i, node)| Edge { cursor: format!("c{}", i + 1), node }).collect();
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

fn home() -> api::Home {
    api::Home {
        user: "alice".into(),
        title: "2 tokens".into(),
        waiting: "Nothing is waiting for you".into(),
        liveness: api::Liveness { state: api::live::LIVE.into(), label: "Live".into(), text: "Live · head block 40 · heard 10:00:01 UTC".into(), head: 40, block: 40, ..api::Liveness::default() },
        ..api::Home::default()
    }
}

/// Opens the view and answers its first reads: the summary, the head of
/// the screen, the first page of accounts, what waits to be decided.
fn open_with(size: (u16, u16), home: &api::Home, rows: Vec<api::AccountRow>, more: bool) -> String {
    client::reset();
    client::login(view, "alice", PLUGIN, "c0ffee");
    assert!(client::sent().is_empty(), "a view does nothing until it has a screen");
    client::request(view, HOST, 0, "resize", psio::to_pssz(&size));
    let (_, asked) = sent();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].method, "summary");
    let (_, asked) = reply(&asked[0], &summary());
    assert_eq!(asked[0].method, "home");
    let (_, asked) = reply(&asked[0], home);
    assert_eq!(asked[0].method, "accounts");
    // A page is asked for by size: the rows there is room for; of every token.
    let asked_for = psio::from_pssz::<args::accounts>(&asked[0].body).unwrap();
    assert_eq!((asked_for.token, asked_for.page), (0, Page::first((size.1 as u32 - 8).clamp(5, 100))));
    let (frame, asked) = reply(&asked[0], &page(rows, more));
    // And what other apps asked that waits for the user: nothing.
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].method, "decisions");
    let (later, asked) = reply(&asked[0], &Connection::<api::Asking>::default());
    assert!(asked.is_empty());
    later.or(frame).unwrap()
}

fn open(rows: Vec<api::AccountRow>, more: bool) -> String {
    open_with((120, 14), &home(), rows, more)
}

fn receipt(text: &str) -> api::Receipt {
    api::Receipt { request: 1, transaction: "ab".repeat(32), block: Some(41), text: Some(text.to_string()), names: Some(vec!["bob".to_string()]) }
}

fn draft_of(request: &Envelope) -> api::Draft {
    psio::from_pssz::<(api::Draft,)>(&request.body).unwrap().0
}

/// A form as the plugin would answer it for a send (made up here).
fn send_form(draft: &api::Draft, ready: bool) -> api::Form {
    let field = |name: &str, label: &str| api::Field { name: name.into(), label: label.into(), value: if name == "token" && draft.token != 0 && draft.token_text.is_empty() { draft.token.to_string() } else { draft.get(name).to_string() }, ..api::Field::default() };
    api::Form {
        kind: api::draft::SEND.into(),
        title: "Send".into(),
        fields: vec![field("account", "To"), field("amount", "Amount"), field("token", "Token"), field("memo", "Memo (optional)")],
        action: "Send".into(),
        ready,
        draft: draft.clone(),
        ..api::Form::default()
    }
}

#[test]
fn accounts_are_shown_as_the_plugin_words_them_and_an_event_reads_them_again() {
    let screen = open(vec![balance(1, "psi", "100.0000"), balance(7, "", "3.0000")], false);
    assert!(screen.contains("@alice  ·  2 tokens  ·  Nothing is waiting for you  ·  Live · head block 40 · heard 10:00:01 UTC"), "{screen}");
    assert!(screen.lines().any(|l| l.contains("Yours") && l.contains("PSI") && l.contains("100.0000 PSI")), "{screen}");
    assert!(screen.lines().any(|l| l.contains("Token #7") && l.contains("3.0000") && !l.contains("Yours")), "a group's heading is written once:\n{screen}");
    // What can be done to the row the selection is on, with its key.
    assert!(screen.contains("s Send"), "{screen}");

    // The plugin says a balance changed: the view folds nothing itself, it
    // reads the page it shows again (the same size), and shows that.
    client::request(view, PLUGIN, 0, "balance_changed", psio::to_pssz(&(api::BalanceLine::default(),)));
    let (_, asked) = sent();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].method, "accounts");
    assert_eq!(psio::from_pssz::<args::accounts>(&asked[0].body).unwrap().page, Page::first(6));
    let (frame, asked) = reply(&asked[0], &page(vec![balance(1, "psi", "125.0000"), balance(7, "", "3.0000")], false));
    assert!(asked.is_empty());
    let screen = frame.unwrap();
    assert!(screen.contains("125.0000") && !screen.contains("100.0000"), "{screen}");

    // The liveness changed its state: the plugin's new line is shown as it is.
    let stalled = api::Liveness { state: api::live::SILENT.into(), text: "Stalled · no news since 10:00:01 UTC".into(), ..api::Liveness::default() };
    client::request(view, PLUGIN, 0, "liveness_changed", psio::to_pssz(&(stalled,)));
    let (frame, asked) = sent();
    assert!(asked.is_empty(), "nothing is asked for it");
    assert!(frame.unwrap().contains("Stalled · no news since 10:00:01 UTC"));
}

#[test]
fn scrolling_to_the_end_of_a_page_asks_for_the_next() {
    let first: Vec<api::AccountRow> = (1..=9).map(|i| balance(i, "", "1.0000")).collect();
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
    let next = psio::from_pssz::<args::accounts>(&asked[0].body).unwrap().page;
    assert_eq!(next, Page::after(6, "c9"));
    let (frame, _) = reply(&asked[0], &page(vec![balance(10, "", "2.0000")], false));
    assert!(!frame.unwrap().contains("more below"));
}

#[test]
fn a_form_is_the_plugins_and_what_is_typed_goes_into_its_draft() {
    open(vec![balance(1, "psi", "100.0000")], false);
    // s: the row's own action. What the form asks is asked of the plugin.
    let (_, asked) = key("s");
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].method, "form");
    let draft = draft_of(&asked[0]);
    assert_eq!((draft.kind.as_str(), draft.token), (api::draft::SEND, 1));
    let (frame, _) = reply(&asked[0], &send_form(&draft, false));
    let screen = frame.unwrap();
    assert!(screen.contains("Send") && screen.contains("To") && screen.contains("Memo (optional)"), "{screen}");
    for ch in "bob".chars() {
        key(&ch.to_string());
    }
    // Leaving a field asks the plugin again: what is wrong is its to say
    // (and, for the recipient, whose account that is: Profiles').
    let (_, asked) = key("Tab");
    let asked: Vec<Envelope> = asked.into_iter().filter(|e| e.method == "form").collect();
    let typed = draft_of(&asked[0]);
    assert_eq!(typed.account, "bob");
    let mut answer = send_form(&typed, false);
    reply(&asked[0], &answer);
    for ch in "2,5".chars() {
        key(&ch.to_string());
    }
    let (_, asked) = key("Tab");
    let asked: Vec<Envelope> = asked.into_iter().filter(|e| e.method == "form").collect();
    let typed = draft_of(&asked[0]);
    assert_eq!(typed.amount, "2,5");
    answer = send_form(&typed, false);
    answer.fields[1].problem = "A comma only groups thousands here: write 1,000.5 or 1000.5.".into();
    let (frame, _) = reply(&asked[0], &answer);
    assert!(frame.unwrap().contains("A comma only groups thousands here"), "the plugin's refusal, under the field");
    // Mended; Enter on the last field: asked once more, and placed when ready.
    key("BackTab");
    let (_, asked) = sent();
    for request in asked.iter().filter(|e| e.method == "form") {
        reply(request, &answer);
    }
    for code in ["Backspace", "Backspace", ".", "5"] {
        key(code);
    }
    for _ in 0..2 {
        let (_, asked) = key("Tab");
        for request in asked.iter().filter(|e| e.method == "form") {
            reply(request, &send_form(&draft_of(request), false));
        }
    }
    let (frame, asked) = key("Enter");
    assert!(frame.unwrap().contains("Working"));
    let asked: Vec<Envelope> = asked.into_iter().filter(|e| e.method == "form").collect();
    let typed = draft_of(&asked[0]);
    assert_eq!((typed.account.as_str(), typed.amount.as_str(), typed.token_text.as_str()), ("bob", "2.5", "1"));
    let completed = api::Draft { token: 1, amount: "2.5000".into(), ..typed.clone() };
    let (_, asked) = reply(&asked[0], &send_form(&completed, true));
    assert_eq!(asked[0].method, "place");
    assert_eq!(draft_of(&asked[0]), completed, "the draft as the plugin completed it");
    let (frame, _) = reply(&asked[0], &receipt("Sent 2.5000 PSI to @bob: applied in block 41"));
    let screen = frame.unwrap();
    assert!(screen.contains("Sent 2.5000 PSI to @bob: applied in block 41"), "the plugin's words for it:\n{screen}");
}

#[test]
fn a_command_line_is_a_forms_fields_in_order_and_a_failure_is_said() {
    open(vec![balance(1, "psi", "100.0000")], false);
    key(":");
    for ch in "send bob 5 psi for lunch".chars() {
        key(&ch.to_string());
    }
    let (frame, _) = key("x");
    assert!(frame.unwrap().contains(":send bob 5 psi for lunchx"));
    key("Backspace");
    // The form says which words these are; then the draft, filled in.
    let (_, asked) = key("Enter");
    assert_eq!(asked[0].method, "form");
    let empty = draft_of(&asked[0]);
    assert_eq!(empty, api::Draft::of(api::draft::SEND));
    let (_, asked) = reply(&asked[0], &send_form(&empty, false));
    assert_eq!(asked[0].method, "form");
    let filled = draft_of(&asked[0]);
    assert_eq!((filled.account.as_str(), filled.amount.as_str(), filled.token_text.as_str(), filled.memo.as_str()), ("bob", "5", "psi", "for lunch"));
    let (_, asked) = reply(&asked[0], &send_form(&filled, true));
    assert_eq!(asked[0].method, "place");
    client::reply(view, asked[0].request, "error", psio::to_pssz(&"you did not approve the transaction".to_string()));
    let (frame, _) = sent();
    assert!(frame.unwrap().contains("you did not approve the transaction"));

    // A word that is missing: how the command is written, from the form.
    key(":");
    for ch in "send".chars() {
        key(&ch.to_string());
    }
    let (_, asked) = key("Enter");
    let (_, asked) = reply(&asked[0], &send_form(&draft_of(&asked[0]), false));
    let (frame, asked) = reply(&asked[0], &send_form(&draft_of(&asked[0]), false));
    assert!(asked.is_empty(), "nothing is placed");
    assert!(frame.unwrap().contains("send <to> <amount> <token> <memo (optional)>"));
    // What is no command at all: the list of them.
    key(":");
    for ch in "teleport me".chars() {
        key(&ch.to_string());
    }
    let (frame, asked) = key("Enter");
    assert!(asked.is_empty());
    assert!(frame.unwrap().contains("commands: send <to>"));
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

// ---------------------------------------------------------------------
// The cases every view is held to: client-plugin/tests/view-cases.json,
// made by the plugin's own tests from the plugin's own functions. This
// view draws each and must show every text of its `says`; the page's
// tests are held to the same file. EVERY LIST OF THIS VIEW'S IS OF SEVERAL
// TOKENS (balances, what waits, the activity of every token), so it must
// show the token's name too (`says_among_tokens`). What a case lists as
// `not_held_yet` is drawn here and held by nobody: its words are not
// chosen yet.

fn cases() -> serde_json::Value {
    serde_json::from_str(include_str!("../../client-plugin/tests/view-cases.json")).unwrap()
}

fn of<T: psio::json::JsonText>(value: &serde_json::Value) -> T {
    psio::from_json(&value.to_string()).unwrap_or_else(|e| panic!("{e:?}: {value}"))
}

/// A screen as its words: without the lines of boxes, and with every
/// stretch of space (a line's end too) as one space, so that a sentence
/// that is wrapped in a box is still that sentence.
fn words(text: &str) -> String {
    text.replace(['│', '┌', '┐', '└', '┘', '─'], " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn shows(screen: &str, case: &serde_json::Value) {
    let screen = words(screen);
    let among = case["says_among_tokens"].as_array().cloned().unwrap_or_default();
    for text in case["says"].as_array().unwrap().iter().chain(&among) {
        let text = words(text.as_str().unwrap());
        assert!(screen.contains(&text), "{}: the screen does not say {text:?}\n{screen}", case);
    }
}

/// A view of its own for one case: what a view holds is its thread's.
fn fresh<R: Send>(case: impl FnOnce() -> R + Send) -> R {
    std::thread::scope(|scope| scope.spawn(case).join()).unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

/// A screen wide and tall enough that no sentence is cut.
const WIDE: (u16, u16) = (260, 60);

/// Answers whatever the view asks of Profiles through the plugin (the
/// display names of the accounts it shows): none.
fn no_names(mut asked: Vec<Envelope>) -> Option<String> {
    let mut last = None;
    while let Some(request) = asked.iter().find(|e| e.method == "profile_of").cloned() {
        let (frame, more) = reply(&request, &Option::<api::Person>::None);
        last = frame.or(last);
        asked = more;
    }
    last
}

fn row_status(case: &serde_json::Value) -> String {
    case["row"]["shown"]["status"].as_str().unwrap_or_default().to_string()
}

/// A case's totals, each as the view writes it: "5.0000 waiting for you".
fn row_totals(case: &serde_json::Value) -> Vec<String> {
    let totals = case["row"]["totals"].as_array().cloned().unwrap_or_default();
    totals.iter().map(|t| format!("{} {}", t["figure"].as_str().unwrap(), t["what"].as_str().unwrap())).collect()
}

#[test]
fn every_account_row_of_the_cases_is_drawn_with_all_its_words() {
    let cases = cases();
    for case in cases["rows"].as_array().unwrap() {
        fresh(|| {
            let row: api::AccountRow = of(&case["row"]);
            let screen = open_with(WIDE, &home(), vec![row], false);
            shows(&screen, case);
            // What waits for the user is the row's `status` AND the first
            // of a balance's totals: the line about the row says it once.
            let status = &row_status(case);
            if status.contains("waiting for you") {
                assert_eq!(row_totals(case).first(), Some(status), "{case}");
                let about: Vec<&str> = screen.lines().filter(|line| line.contains("  ·  ") && line.contains(status.as_str())).collect();
                assert!(!about.is_empty() && about.iter().all(|line| line.matches(status.as_str()).count() == 1), "said once on a line: {about:?}");
            }
            // What the record counts as held for others is not said on a row.
            assert!(!words(&screen).contains("for others to") || !row_totals(case).is_empty(), "{case}");
            assert!(!words(&screen).contains("you hold"), "{case}");
            // Its group's heading, as the plugin words it.
            assert!(words(&screen).contains(case["group"].as_str().unwrap()), "{case}");
        });
    }
    assert!(cases["rows"].as_array().unwrap().len() >= 11);
}

#[test]
fn every_waiting_transfer_of_the_cases_is_drawn_with_all_its_words() {
    for case in cases()["waiting"].as_array().unwrap() {
        fresh(|| {
            open_with(WIDE, &home(), vec![], false);
            let (_, asked) = key("2");
            assert_eq!(asked[0].method, "waiting_rows");
            let asked_for = psio::from_pssz::<args::waiting_rows>(&asked[0].body).unwrap();
            assert!(!asked_for.from_now_on, "this view asks for no remembered choice to be offered");
            let (frame, asked) = reply(&asked[0], &page(vec![of::<api::WaitingRow>(&case["row"])], false));
            let screen = no_names(asked).or(frame).unwrap();
            shows(&screen, case);
        });
    }
}

#[test]
fn every_movement_of_the_cases_is_drawn_as_its_sentence() {
    let cases = cases();
    let rows: Vec<api::ActivityRow> = cases["activity"].as_array().unwrap().iter().map(|case| of(&case["row"])).collect();
    // A screenful at a time.
    for (chunk, group) in rows.chunks(40).zip(cases["activity"].as_array().unwrap().chunks(40)) {
        fresh(|| {
            open_with(WIDE, &home(), vec![], false);
            let (_, asked) = key("3");
            assert_eq!(asked[0].method, "activity");
            let asked_for = psio::from_pssz::<args::activity>(&asked[0].body).unwrap();
            assert_eq!((asked_for.token, asked_for.address, asked_for.fuel_use), (0, None, false));
            let (frame, asked) = reply(&asked[0], &page(chunk.to_vec(), false));
            let screen = no_names(asked).or(frame).unwrap();
            for case in group {
                shows(&screen, case);
            }
        });
    }
    assert!(rows.len() >= 50);
}

#[test]
fn a_name_in_a_sentence_is_marked_and_a_memo_is_not() {
    let cases = cases();
    let case = cases["activity"].as_array().unwrap().iter().find(|c| c["name"] == "a memo that looks like names").unwrap();
    open_with(WIDE, &home(), vec![], false);
    let (_, asked) = key("3");
    let (_, asked) = reply(&asked[0], &page(vec![of::<api::ActivityRow>(&case["row"])], false));
    no_names(asked);
    client::request(view, HOST, 0, "resize", psio::to_pssz(&WIDE));
    let (runs, _) = runs();
    let marked: Vec<&str> = runs.iter().filter(|r| r.fg == NAME_COLOUR).map(|r| r.text.trim()).collect();
    // The signed-in account (the status line) and the sentence's @bob; not
    // the @alice and @mallory somebody wrote in the memo.
    assert!(marked.contains(&"@bob"), "{marked:?}");
    assert!(!marked.contains(&"@mallory"), "{marked:?}");
    assert_eq!(marked.iter().filter(|m| **m == "@alice").count(), 1, "only the status line's: {marked:?}");
}

#[test]
fn every_form_of_the_cases_is_drawn_with_all_its_words() {
    let cases = cases();
    for case in cases["forms"].as_array().unwrap() {
        fresh(|| one_form(case));
    }
    assert!(cases["forms"].as_array().unwrap().len() >= 80);
}

fn one_form(case: &serde_json::Value) {
    {
        let form: api::Form = of(&case["form"]);
        open_with(WIDE, &home(), vec![balance(1, "psi", "100.0000")], false);
        // (Any form is opened the same way: the plugin says what it is.)
        let (_, asked) = key("s");
        assert_eq!(asked[0].method, "form");
        let (frame, _) = reply(&asked[0], &form);
        let mut screen = frame.unwrap();
        // What is confirmed first is shown when the form is sent.
        if !form.confirm.is_empty() {
            let mut asked = Vec::new();
            for _ in 0..=form.fields.len() {
                asked = key("Enter").1.into_iter().filter(|e| e.method == "form").collect();
                if let Some(request) = asked.first() {
                    let (frame, more) = reply(request, &form);
                    if more.is_empty() && frame.as_ref().is_some_and(|f| f.contains("Esc: no")) {
                        screen.push_str(&frame.unwrap());
                        break;
                    }
                }
            }
            assert!(screen.contains("Esc: no"), "the confirmation was shown: {asked:?}\n{screen}");
        }
        shows(&screen, case);
    }
}

#[test]
fn every_address_of_the_cases_is_read_by_the_plugin_and_what_it_says_is_shown() {
    for case in cases()["links"].as_array().unwrap() {
        fresh(|| one_link(case));
    }
}

fn one_link(case: &serde_json::Value) {
    {
        let linked: api::Linked = of(&case["linked"]);
        open_with(WIDE, &home(), vec![], false);
        key(":");
        let address = format!("{}?{}", case["route"].as_str().unwrap(), case["query"].as_str().unwrap());
        for ch in format!("open {address}").chars() {
            key(&ch.to_string());
        }
        let (_, asked) = key("Enter");
        assert_eq!(asked[0].method, "link", "{case}");
        let asked_for = psio::from_pssz::<args::link>(&asked[0].body).unwrap();
        assert_eq!((asked_for.route.as_str(), asked_for.query.as_str(), asked_for.root.as_str()), (case["route"].as_str().unwrap(), case["query"].as_str().unwrap(), ""));
        let (frame, asked) = reply(&asked[0], &linked);
        let screen = if linked.problem.is_empty() && linked.draft.kind.is_empty() {
            // A page that is no form: no form is asked for. A token's
            // screen is asked of the plugin by the token's number.
            assert!(asked.iter().all(|e| e.method != "form"), "{case}");
            if linked.what == api::link::TOKEN {
                assert_eq!(asked[0].method, "token", "{case}");
                assert_eq!(psio::from_pssz::<args::token>(&asked[0].body).unwrap().id, linked.draft.token);
            }
            frame.unwrap_or_default()
        } else if linked.problem.is_empty() {
            // What it asks for is a form: the link's draft, as it was read.
            assert_eq!(asked[0].method, "form", "{case}");
            assert_eq!(draft_of(&asked[0]), linked.draft);
            reply(&asked[0], &send_form(&linked.draft, false)).0.unwrap()
        } else {
            assert!(asked.is_empty(), "nothing of it is opened: {case}");
            frame.unwrap()
        };
        shows(&screen, case);
    }
}

#[test]
fn what_the_plugin_says_of_the_wallet_the_liveness_and_a_command_is_shown_as_it_is() {
    let cases = cases();
    for case in cases["said"].as_array().unwrap() {
        fresh(|| match case["what"].as_str().unwrap() {
            "liveness" => {
                let screen = open_with(WIDE, &api::Home { liveness: of(&case["record"]), ..home() }, vec![], false);
                shows(&screen, case);
            }
            "home" => {
                let screen = open_with(WIDE, &of::<api::Home>(&case["record"]), vec![], false);
                shows(&screen, case);
            }
            "receipt" => {
                // Something done from a row: the receipt's words.
                let waits = cases["waiting"][0].clone();
                open_with(WIDE, &home(), vec![], false);
                let (_, asked) = key("2");
                let (_, asked) = reply(&asked[0], &page(vec![of::<api::WaitingRow>(&waits["row"])], false));
                no_names(asked);
                let (_, asked) = key("a");
                assert_eq!(asked[0].method, "place");
                assert_eq!(draft_of(&asked[0]).kind, api::draft::ACCEPT);
                let (frame, _) = reply(&asked[0], &of::<api::Receipt>(&case["record"]));
                shows(&frame.unwrap(), case);
            }
            "not-known" => {
                // A command the host gave up hearing of: the failure's
                // sentence is the plugin's, shown as it is and never as
                // done; the view adds no words of its own to it.
                let waits = cases["waiting"][0].clone();
                open_with(WIDE, &home(), vec![], false);
                let (_, asked) = key("2");
                let (_, asked) = reply(&asked[0], &page(vec![of::<api::WaitingRow>(&waits["row"])], false));
                no_names(asked);
                let (_, asked) = key("a");
                assert_eq!(asked[0].method, "place");
                let failure = format!("{}: {}", case["record"]["kind"].as_str().unwrap(), case["record"]["error"].as_str().unwrap());
                client::reply(view, asked[0].request, psibase_client_plugin::envelope::ERROR, psio::to_pssz(&failure));
                let screen = sent().0.unwrap();
                shows(&screen, case);
                let said = words(&screen);
                assert!(!said.contains("No word came back") && !said.contains(": applied"), "{screen}");
            }
            other => panic!("a case this view does not draw: {other}"),
        });
    }
}

#[test]
fn a_rows_actions_are_done_by_the_keys_the_screen_says() {
    let cases = cases();
    let case = cases["rows"].as_array().unwrap().iter().find(|c| c["name"] == "what a keeper holds, to take back in part or in full").unwrap();
    let row: api::AccountRow = of(&case["row"]);
    let screen = open_with(WIDE, &home(), vec![row.clone()], false);
    assert!(words(&screen).contains("w Withdraw d Deposit more i Withdraw part"), "{screen}");
    // Complete as it stands: placed. One that asks first: its form.
    let (_, asked) = key("w");
    assert_eq!(asked[0].method, "place");
    assert_eq!(draft_of(&asked[0]), row.shown.actions[0].draft);
    reply(&asked[0], &receipt("It is in your balance, 12.5000 PSI from @exchange: applied in block 41"));
    let (_, asked) = key("i");
    assert_eq!(asked[0].method, "form");
    assert_eq!(draft_of(&asked[0]), row.shown.actions[2].draft);
}

/// An invoice's form, as the plugin answers one for a link's draft (its
/// words are made up here: the plugin's own are the cases').
fn asked_form(draft: &api::Draft) -> api::Form {
    let mut form = send_form(draft, true);
    for field in &mut form.fields {
        field.fixed = draft.is_fixed(&field.name).then_some(true);
    }
    form.title = "Payment request".into();
    form.asks = Some("@storeapp asks you to pay. Nothing is sent until you press Pay.".into());
    form.action = "Pay 12.5000 PSI".into();
    form.decline = Some("Decline".into());
    form.names = vec!["storeapp".into()];
    form
}

fn open_address(address: &str, linked: &api::Linked) -> (Option<String>, Vec<Envelope>) {
    open_with(WIDE, &home(), vec![], false);
    key(":");
    for ch in format!("open {address}").chars() {
        key(&ch.to_string());
    }
    let (_, asked) = key("Enter");
    assert_eq!(asked[0].method, "link");
    reply(&asked[0], linked)
}

#[test]
fn what_a_link_asks_for_is_shown_and_is_not_typed_over() {
    let fixed = Some(["account", "amount", "token", "memo"].map(String::from).to_vec());
    let draft = api::Draft { account: "storeapp".into(), amount: "12.50".into(), token: 1, token_text: "1".into(), memo: "order 17".into(), fixed, ..api::Draft::of(api::draft::SEND) };
    let linked = api::Linked {
        what: api::link::INVOICE.into(),
        draft: draft.clone(),
        back_note: "Afterwards you stay in your wallet.".into(),
        names: vec!["storeapp".into()],
        ..api::Linked::default()
    };
    let (_, asked) = open_address("/invoice?to=storeapp&token=1&amount=12.50&memo=order+17", &linked);
    assert_eq!(asked[0].method, "form");
    assert_eq!(draft_of(&asked[0]), draft, "the link's draft as it was read, with what it fixes");
    let (frame, _) = reply(&asked[0], &asked_form(&draft));
    let screen = words(&frame.unwrap());
    for text in ["Payment request", "@storeapp asks you to pay. Nothing is sent until you press Pay.", "To storeapp", "Amount 12.50", "Memo (optional) order 17", "Enter Pay 12.5000 PSI Esc Decline", "Afterwards you stay in your wallet."] {
        assert!(screen.contains(text), "{text:?}\n{screen}");
    }
    // Keys change nothing of it: no field takes them, and none is asked again.
    for code in ["9", "x", "Backspace", "Tab", "Up", "Down"] {
        let (_, asked) = key(code);
        assert!(asked.is_empty(), "{code}: {asked:?}");
    }
    // Enter pays exactly what was asked.
    let (_, asked) = key("Enter");
    let asked: Vec<Envelope> = asked.into_iter().filter(|e| e.method == "form").collect();
    assert_eq!(draft_of(&asked[0]), draft);
    let (_, asked) = reply(&asked[0], &asked_form(&draft));
    assert_eq!(asked[0].method, "place");
    assert_eq!(draft_of(&asked[0]), draft);

    // Esc: nothing is paid.
    fresh(|| {
        let (_, asked) = open_address("/invoice?to=storeapp&token=1&amount=12.50", &linked);
        reply(&asked[0], &asked_form(&draft));
        let (frame, asked) = key("Esc");
        assert!(asked.is_empty());
        assert!(!frame.unwrap().contains("Payment request"));
    });

    // A keeper's link: the amount is the user's, and only that is typed.
    fresh(|| {
        let fixed = Some(["token", "account", "type", "memo"].map(String::from).to_vec());
        let draft = api::Draft { account: "exchange".into(), type_text: "16".into(), token: 1, token_text: "1".into(), fixed, ..api::Draft::of(api::draft::DEPOSIT) };
        let field = |name: &str, label: &str| api::Field { name: name.into(), label: label.into(), value: draft.get(name).to_string(), fixed: draft.is_fixed(name).then_some(true), ..api::Field::default() };
        let form = api::Form {
            kind: api::draft::DEPOSIT.into(),
            title: "Deposit".into(),
            fields: vec![field("amount", "Amount"), field("token", "Token"), field("account", "With"), field("type", "Type"), field("memo", "Memo (optional)")],
            action: "Deposit".into(),
            decline: Some("Cancel".into()),
            draft: draft.clone(),
            ..api::Form::default()
        };
        let linked = api::Linked { what: api::link::DEPOSIT.into(), draft: draft.clone(), ..api::Linked::default() };
        let (_, asked) = open_address("/deposit?custodian=exchange&kind=16&token=1", &linked);
        let (frame, _) = reply(&asked[0], &form);
        assert!(words(&frame.unwrap()).contains("Enter Deposit Esc Cancel"));
        for code in ["2", "Tab", "7", "Up", "x"] {
            for request in key(code).1.iter().filter(|e| e.method == "form") {
                reply(request, &form);
            }
        }
        let (_, asked) = key("Enter");
        let typed = draft_of(asked.iter().find(|e| e.method == "form").unwrap());
        assert_eq!(typed, api::Draft { amount: "27x".into(), ..draft.clone() }, "the keys went to the amount, the one field that is the user's");
    });
}

#[test]
fn a_permission_asked_about_another_account_opens_no_form() {
    let note = "@storeapp asked as @bob, and this wallet is @alice. A permission given here would be @alice's, which is not who @storeapp would take payments from.";
    let linked = api::Linked {
        what: api::link::PERMISSION.into(),
        draft: api::Draft { account: "storeapp".into(), ..api::Draft::of(api::draft::ALLOW) },
        user: "bob".into(),
        user_note: note.into(),
        names: vec!["storeapp".into(), "bob".into(), "alice".into()],
        ..api::Linked::default()
    };
    let (frame, asked) = open_address("/permission-request?app=storeapp", &linked);
    assert!(asked.is_empty(), "nothing is allowed from here: {asked:?}");
    assert!(words(&frame.unwrap()).contains(note));
}

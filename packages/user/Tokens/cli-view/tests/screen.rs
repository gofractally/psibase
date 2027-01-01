//! The view without a client: keys and the plugin's replies and events are
//! delivered by hand, and the frames it sends are read back as text.

use psibase_client_plugin::envelope::{Envelope, HOST, OK};
use psibase_client_plugin::rt::testing as client;
use psibase_client_plugin::term::{Frame, Key};
use psibase_client_plugin::{Connection, Edge, Page, PageInfo};
use tokens_cli_view::__dispatcher as view;
use tokens_client_api::{self as api, api::args};

const PLUGIN: &str = "tokens";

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
        .map(|r| r.into_iter().collect::<String>().trim_end().to_string())
        .collect::<Vec<_>>()
        .join("\n")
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
    assert!(
        sent.iter().all(|e| e.to == HOST || e.to == PLUGIN),
        "{sent:?}"
    );
    (frame, sent.into_iter().filter(|e| e.to == PLUGIN).collect())
}

fn key(code: &str) -> (Option<String>, Vec<Envelope>) {
    let key = Key {
        code: code.to_string(),
        ctrl: false,
        alt: false,
    };
    client::request(view, HOST, 0, "key", psio::to_pssz(&(key,)));
    sent()
}

fn reply<T: psio::pssz::PsszPack<psio::Pssz>>(
    request: &Envelope,
    value: &T,
) -> (Option<String>, Vec<Envelope>) {
    client::reply(view, request.request, OK, psio::to_pssz(value));
    sent()
}

/// A token called `label` ("psi", "alice.gold", "alice.#7"); an empty label: one the
/// plugin has no record of.
fn token(id: u32, label: &str) -> api::TokenInfo {
    api::TokenInfo {
        id,
        precision: 4,
        label: label.to_string(),
        ..api::TokenInfo::default()
    }
}

/// A token's row in the list, as the plugin answers one (its figures are
/// made up here: the plugin's own are the cases', further down).
fn balance(id: u32, label: &str, amount: &str) -> api::TokenFigures {
    let name = if label.is_empty() {
        format!("Token #{id}")
    } else {
        label.to_string()
    };
    let figure = |id: &str, label: &str, figure: &str| api::Figure {
        id: id.into(),
        label: label.into(),
        figure: figure.into(),
        zero: figure == "0.0000",
    };
    api::TokenFigures {
        token: token(id, label),
        token_name: name,
        route: format!("/token/{id}"),
        figures: vec![
            figure(api::group::YOURS, "Yours", amount),
            figure(api::group::HELD_FOR_YOU, "Held for you", "0.0000"),
            figure(api::group::HELD_BY_YOU, "Held by you", "0.0000"),
        ],
        ..api::TokenFigures::default()
    }
}

fn page<T>(rows: Vec<T>, more: bool) -> Connection<T> {
    let edges: Vec<Edge<T>> = rows
        .into_iter()
        .enumerate()
        .map(|(i, node)| Edge {
            cursor: format!("c{}", i + 1),
            node,
        })
        .collect();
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
    api::Summary {
        user: "alice".into(),
        block: 40,
        status: api::sync::LIVE.into(),
        balances: 2,
        ..api::Summary::default()
    }
}

fn home() -> api::Home {
    api::Home {
        user: "alice".into(),
        title: "2 tokens".into(),
        waiting: "Nothing is waiting for you".into(),
        liveness: api::Liveness {
            state: api::live::LIVE.into(),
            label: "Live".into(),
            text: "Live · head block 40 · heard 10:00:01 UTC".into(),
            head: 40,
            block: 40,
            ..api::Liveness::default()
        },
        ..api::Home::default()
    }
}

/// Opens the view and answers its first reads: the summary, the head of
/// the screen, the first page of accounts, what waits to be decided.
fn open_with(
    size: (u16, u16),
    home: &api::Home,
    rows: Vec<api::TokenFigures>,
    more: bool,
) -> String {
    client::reset();
    client::login(view, "alice", PLUGIN, "c0ffee");
    assert!(
        client::sent().is_empty(),
        "a view does nothing until it has a screen"
    );
    client::request(view, HOST, 0, "resize", psio::to_pssz(&size));
    let (_, asked) = sent();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].method, "summary");
    let (_, asked) = reply(&asked[0], &summary());
    assert_eq!(asked[0].method, "home");
    let (_, asked) = reply(&asked[0], home);
    assert_eq!(asked[0].method, "figures");
    // A page is asked for by size: the rows there is room for. (A
    // terminal was told nothing by the billing service: no word of fuel.)
    let asked_for = psio::from_pssz::<args::figures>(&asked[0].body).unwrap();
    assert_eq!(
        (asked_for.fuel, asked_for.page),
        (None, Page::first((size.1 as u32 - 8).clamp(5, 100)))
    );
    let (frame, asked) = reply(&asked[0], &page(rows, more));
    // And what other apps asked that waits for the user: nothing.
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].method, "decisions");
    let (later, asked) = reply(&asked[0], &Connection::<api::Asking>::default());
    assert!(asked.is_empty());
    later.or(frame).unwrap()
}

fn open(rows: Vec<api::TokenFigures>, more: bool) -> String {
    open_with((120, 14), &home(), rows, more)
}

fn receipt(text: &str) -> api::Receipt {
    api::Receipt {
        request: 1,
        transaction: "ab".repeat(32),
        block: Some(41),
        text: Some(text.to_string()),
        names: Some(vec!["bob".to_string()]),
    }
}

fn draft_of(request: &Envelope) -> api::Draft {
    psio::from_pssz::<(api::Draft,)>(&request.body).unwrap().0
}

/// A form as the plugin would answer it for a send (made up here).
fn send_form(draft: &api::Draft, ready: bool) -> api::Form {
    let field = |name: &str, label: &str| api::Field {
        name: name.into(),
        label: label.into(),
        value: if name == "token" && draft.token != 0 && draft.token_text.is_empty() {
            draft.token.to_string()
        } else {
            draft.get(name).to_string()
        },
        ..api::Field::default()
    };
    api::Form {
        kind: api::draft::SEND.into(),
        title: "Send".into(),
        fields: vec![
            field("account", "To"),
            field("amount", "Amount"),
            field("token", "Token"),
            field("memo", "Memo (optional)"),
        ],
        action: "Send".into(),
        ready,
        draft: draft.clone(),
        ..api::Form::default()
    }
}

#[test]
fn the_tokens_are_listed_with_their_three_figures_and_an_event_reads_them_again() {
    let screen = open(
        vec![balance(1, "psi", "100.0000"), balance(7, "", "3.0000")],
        false,
    );
    assert!(screen.contains("@alice  ·  2 tokens  ·  Nothing is waiting for you  ·  Live · head block 40 · heard 10:00:01 UTC"), "{screen}");
    // The three figures stand under the plugin's own labels.
    assert!(
        screen.lines().any(|l| l.contains("Token")
            && l.contains("Yours")
            && l.contains("Held for you")
            && l.contains("Held by you")),
        "{screen}"
    );
    assert!(
        // (The label as given: no capitals are put in.)
        screen.lines().any(|l| l.contains("psi")
            && !l.contains("PSI")
            && l.contains("100.0000")
            && l.matches("0.0000").count() >= 3),
        "{screen}"
    );
    assert!(
        screen
            .lines()
            .any(|l| l.contains("Token #7") && l.contains("3.0000")),
        "{screen}"
    );

    // The plugin says a balance changed: the view folds nothing itself, it
    // reads the page it shows again (the same size), and shows that.
    client::request(
        view,
        PLUGIN,
        0,
        "balance_changed",
        psio::to_pssz(&(api::BalanceLine::default(),)),
    );
    let (_, asked) = sent();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].method, "figures");
    assert_eq!(
        psio::from_pssz::<args::figures>(&asked[0].body)
            .unwrap()
            .page,
        Page::first(6)
    );
    let (frame, asked) = reply(
        &asked[0],
        &page(
            vec![balance(1, "psi", "125.0000"), balance(7, "", "3.0000")],
            false,
        ),
    );
    assert!(asked.is_empty());
    let screen = frame.unwrap();
    assert!(
        screen.contains("125.0000") && !screen.contains("100.0000"),
        "{screen}"
    );

    // The liveness changed its state: the plugin's new line is shown as it is.
    let stalled = api::Liveness {
        state: api::live::SILENT.into(),
        text: "Stalled · no news since 10:00:01 UTC".into(),
        ..api::Liveness::default()
    };
    client::request(
        view,
        PLUGIN,
        0,
        "liveness_changed",
        psio::to_pssz(&(stalled,)),
    );
    let (frame, asked) = sent();
    assert!(asked.is_empty(), "nothing is asked for it");
    assert!(frame
        .unwrap()
        .contains("Stalled · no news since 10:00:01 UTC"));
}

/// One of the three events that name no row (`events::MAX_OF_A_KIND`),
/// delivered as the plugin says it: with nothing in it.
fn many(event: &str) -> Vec<Envelope> {
    client::request(view, PLUGIN, 0, event, psio::to_pssz(&()));
    sent().1
}

/// THE EVENTS THAT NAME NO ROW. Where more of a kind changed in one step
/// than the plugin tells one by one, it says so once and names none. The
/// view holds only what the plugin answered, so it reads again the page
/// it shows, and shows that: a view that let such an event pass would go
/// on showing the figures it has.
#[test]
fn an_event_that_says_many_changed_reads_the_list_that_is_shown_again() {
    let mut shown = "100.0000".to_string();
    open(
        vec![balance(1, "psi", &shown), balance(7, "", "3.0000")],
        false,
    );
    for (event, now) in [
        ("many_balances_changed", "125.0000"),
        ("many_escrows_changed", "90.0000"),
        ("many_tokens_changed", "64.0000"),
    ] {
        let asked = many(event);
        assert_eq!(asked.len(), 1, "{event}: {asked:?}");
        assert_eq!(asked[0].method, "figures", "{event}");
        // (The page it shows, of the size it shows: as at its start.)
        assert_eq!(
            psio::from_pssz::<args::figures>(&asked[0].body)
                .unwrap()
                .page,
            Page::first(6),
            "{event}"
        );
        let (frame, asked) = reply(
            &asked[0],
            &page(
                vec![balance(1, "psi", now), balance(7, "", "3.0000")],
                false,
            ),
        );
        assert!(asked.is_empty(), "{event}: {asked:?}");
        let screen = frame.unwrap();
        assert!(
            screen.contains(now) && !screen.contains(shown.as_str()),
            "{event}: {screen}"
        );
        shown = now.to_string();
    }
}

/// The same with a token open: its details are what the view was answered
/// when it opened the token, and `many_tokens_changed` carries none, so
/// they are asked for again; its groups are read at a block, and are read
/// again for the two other events.
#[test]
fn an_event_that_says_many_changed_reads_the_token_that_is_open_again() {
    let cases = cases();
    let groups: api::Groups = of(&cases["groups"][0]["groups"]);
    let list = || page(vec![balance(1, "psi", "0.0000")], false);
    open_with(WIDE, &home(), vec![balance(1, "psi", "0.0000")], false);
    open_token(&groups.token, &groups);
    // Its facts, over its balances: what the plugin answered of it.
    let (frame, _) = key("i");
    let facts = frame.unwrap();
    assert!(
        facts.contains(&format!("issued        {}", groups.token.issued)),
        "{facts}"
    );

    // The details of many tokens changed. THE LIST BEHIND IT FIRST, before
    // the read of this token's details, which can fail (the plugin asks
    // the node for a token the wallet does not mention): a failure there
    // must not leave the list unread. Then this one's details are asked
    // for again, and the facts are the answer's.
    let asked = many("many_tokens_changed");
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(asked[0].method, "figures", "the list behind it, first");
    let (_, asked) = reply(&asked[0], &list());
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(asked[0].method, "token");
    assert_eq!(
        psio::from_pssz::<args::token>(&asked[0].body).unwrap().id,
        groups.token.id
    );
    let now = api::TokenInfo {
        issued: "1000777.0000".into(),
        ..groups.token.clone()
    };
    let (frame, asked) = reply(&asked[0], &Some(now));
    assert!(asked.is_empty(), "{asked:?}");
    let facts = frame.unwrap();
    assert!(
        facts.contains("issued        1000777.0000")
            && !facts.contains(&format!("issued        {}", groups.token.issued)),
        "{facts}"
    );
    key("Esc");

    // Many balances, then many escrows: the list behind it, and the
    // token's groups, which are drawn as they are answered.
    for (event, amount) in [
        ("many_balances_changed", "42.4242"),
        ("many_escrows_changed", "24.2424"),
    ] {
        let asked = many(event);
        assert_eq!(asked[0].method, "figures", "{event}: the list behind it");
        let (_, asked) = reply(&asked[0], &list());
        assert_eq!(asked[0].method, "groups", "{event}: the token that is open");
        assert_eq!(
            psio::from_pssz::<args::groups>(&asked[0].body)
                .unwrap()
                .token,
            groups.token.id,
            "{event}"
        );
        // (The user's own group's total: the plugin's word, drawn as it is.)
        let mut read = groups.clone();
        read.yours.total = amount.to_string();
        let (frame, asked) = reply(&asked[0], &read);
        assert!(asked.is_empty(), "{event}: {asked:?}");
        let screen = frame.unwrap();
        assert!(screen.contains(amount), "{event}: {screen}");
    }
}

/// Answers what the view asks until it asks nothing more: the waiting
/// transfers with `waiting`, the token list with `list`, the sub-accounts
/// with none, and an account's display name with none. Returns the lists
/// it asked for, in the order it asked, and the last screen.
fn reads(
    asked: Vec<Envelope>,
    waiting: &Connection<api::WaitingRow>,
    list: &Connection<api::TokenFigures>,
) -> (Vec<String>, Option<String>) {
    let mut asked = std::collections::VecDeque::from(asked);
    let (mut read, mut screen) = (Vec::new(), None);
    while let Some(request) = asked.pop_front() {
        let (frame, more) = match request.method.as_str() {
            "profile_of" => reply(&request, &Option::<api::Person>::None),
            "waiting_rows" => reply(&request, waiting),
            "figures" => reply(&request, list),
            "accounts" => reply(&request, &page(Vec::<api::AccountRow>::new(), false)),
            other => panic!("the view asked for {other}"),
        };
        if request.method != "profile_of" {
            read.push(request.method.clone());
        }
        screen = frame.or(screen);
        asked.extend(more);
    }
    (read, screen)
}

/// THE EVENT FOR THE ESCROWS OF MANY TOKENS IS NOT THE ONE FOR MANY
/// BALANCES: it reads the waiting transfers again, and the other does
/// not. With the token list alone loaded the two ask for the same, so
/// here the waiting transfers are what is shown (and the sub-accounts
/// were opened once). A view that answered the escrows' event with the
/// balances' reads would show, after a step in which the escrows of more
/// tokens changed than are told one by one, the waiting transfers it had.
#[test]
fn the_event_for_many_escrows_reads_the_waiting_transfers_again_and_the_one_for_many_balances_does_not(
) {
    let cases = cases();
    let waiting = cases["waiting"].as_array().unwrap();
    let rows = |case: usize| page(vec![of::<api::WaitingRow>(&waiting[case]["row"])], false);
    let list = page(vec![balance(1, "psi", "100.0000")], false);
    open_with(WIDE, &home(), vec![balance(1, "psi", "100.0000")], false);
    // The sub-accounts, opened once: a list the view holds from then on.
    let (read, _) = reads(key("7").1, &rows(0), &list);
    assert_eq!(read, ["accounts"]);
    // The waiting transfers, which stay shown: one that bob sent the user.
    let (read, screen) = reads(key("2").1, &rows(0), &list);
    assert_eq!(read, ["waiting_rows"]);
    shows(&screen.unwrap(), &waiting[0]);

    // The escrows of many tokens changed: the waiting transfers are asked
    // for, first; then the two lists that show what is held. What is
    // shown is the answer: now one the user sent, and bob's is gone.
    let (read, screen) = reads(many("many_escrows_changed"), &rows(3), &list);
    assert_eq!(read, ["waiting_rows", "figures", "accounts"]);
    let screen = screen.unwrap();
    shows(&screen, &waiting[3]);
    assert!(!words(&screen).contains("Decline"), "{screen}");

    // Many balances changed: the two lists that show balances, and NOT
    // the waiting transfers, which are shown as they were last answered.
    let (read, screen) = reads(many("many_balances_changed"), &rows(0), &list);
    assert_eq!(read, ["figures", "accounts"]);
    shows(&screen.unwrap(), &waiting[3]);
}

#[test]
fn scrolling_to_the_end_of_a_page_asks_for_the_next() {
    let first: Vec<api::TokenFigures> = (1..=9).map(|i| balance(i, "", "1.0000")).collect();
    let screen = open(first, true);
    assert!(screen.contains("more below"), "{screen}");
    let mut asked = Vec::new();
    for _ in 0..8 {
        asked = key("Down").1;
        if !asked.is_empty() {
            break;
        }
    }
    assert_eq!(
        asked.len(),
        1,
        "moving near the end of what is loaded asks for more"
    );
    let next = psio::from_pssz::<args::figures>(&asked[0].body)
        .unwrap()
        .page;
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
    assert!(
        screen.contains("Send") && screen.contains("To") && screen.contains("Memo (optional)"),
        "{screen}"
    );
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
    answer.fields[1].problem =
        "A comma only groups thousands here: write 1,000.5 or 1000.5.".into();
    let (frame, _) = reply(&asked[0], &answer);
    assert!(
        frame
            .unwrap()
            .contains("A comma only groups thousands here"),
        "the plugin's refusal, under the field"
    );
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
    assert_eq!(
        (
            typed.account.as_str(),
            typed.amount.as_str(),
            typed.token_text.as_str()
        ),
        ("bob", "2.5", "1")
    );
    let completed = api::Draft {
        token: 1,
        amount: "2.5000".into(),
        ..typed.clone()
    };
    let (_, asked) = reply(&asked[0], &send_form(&completed, true));
    assert_eq!(asked[0].method, "place");
    assert_eq!(
        draft_of(&asked[0]),
        completed,
        "the draft as the plugin completed it"
    );
    let (frame, _) = reply(
        &asked[0],
        &receipt("Sent 2.5000 psi to @bob: applied in block 41"),
    );
    let screen = frame.unwrap();
    assert!(
        screen.contains("Sent 2.5000 psi to @bob: applied in block 41"),
        "the plugin's words for it:\n{screen}"
    );
}

#[test]
fn a_token_is_listed_by_what_it_is_called_whole_and_in_small_letters() {
    // The longest a token can be called: an account's ten characters, a
    // point, a name's eighteen.
    let longest = "bridgebank.usd-savings-main-x";
    assert_eq!(longest.len(), 29);
    let screen = open(
        vec![
            balance(1, "psi", "100.0000"),
            balance(5, "mybank.usd-savings", "12.0000"),
            balance(6, longest, "6.0000"),
            balance(7, "alice.#7", "3.0000"),
        ],
        false,
    );
    let line = |label: &str, amount: &str| {
        screen.lines().any(|l| {
            l.split_whitespace()
                .collect::<Vec<_>>()
                .windows(2)
                .any(|w| w[0] == label && w[1] == amount)
        })
    };
    assert!(line("psi", "100.0000"), "{screen}");
    assert!(line("mybank.usd-savings", "12.0000"), "{screen}");
    assert!(line(longest, "6.0000"), "{screen}");
    assert!(line("alice.#7", "3.0000"), "{screen}");
}

#[test]
fn a_command_line_is_a_forms_fields_in_order_and_a_failure_is_said() {
    open(vec![balance(1, "psi", "100.0000")], false);
    key(":");
    for ch in "send bob 5 alice.gold for lunch".chars() {
        key(&ch.to_string());
    }
    let (frame, _) = key("x");
    assert!(frame.unwrap().contains(":send bob 5 alice.gold for lunchx"));
    key("Backspace");
    // The form says which words these are; then the draft, filled in.
    let (_, asked) = key("Enter");
    assert_eq!(asked[0].method, "form");
    let empty = draft_of(&asked[0]);
    assert_eq!(empty, api::Draft::of(api::draft::SEND));
    let (_, asked) = reply(&asked[0], &send_form(&empty, false));
    assert_eq!(asked[0].method, "form");
    let filled = draft_of(&asked[0]);
    assert_eq!(
        (
            filled.account.as_str(),
            filled.amount.as_str(),
            filled.token_text.as_str(),
            filled.memo.as_str()
        ),
        ("bob", "5", "alice.gold", "for lunch")
    );
    let (_, asked) = reply(&asked[0], &send_form(&filled, true));
    assert_eq!(asked[0].method, "place");
    client::reply(
        view,
        asked[0].request,
        "error",
        psio::to_pssz(&"you did not approve the transaction".to_string()),
    );
    let (frame, _) = sent();
    assert!(frame
        .unwrap()
        .contains("you did not approve the transaction"));

    // A word that is missing: how the command is written, from the form.
    key(":");
    for ch in "send".chars() {
        key(&ch.to_string());
    }
    let (_, asked) = key("Enter");
    let (_, asked) = reply(&asked[0], &send_form(&draft_of(&asked[0]), false));
    let (frame, asked) = reply(&asked[0], &send_form(&draft_of(&asked[0]), false));
    assert!(asked.is_empty(), "nothing is placed");
    assert!(frame
        .unwrap()
        .contains("send <to> <amount> <token> <memo (optional)>"));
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
    let frame = sent
        .iter()
        .rev()
        .find(|e| e.to == HOST && e.method == "frame")
        .map(|e| psio::from_pssz::<(Frame,)>(&e.body).unwrap().0);
    (
        frame.map(|f| f.runs).unwrap_or_default(),
        sent.into_iter().filter(|e| e.to == PLUGIN).collect(),
    )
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
    client::request(
        view,
        HOST,
        0,
        "present",
        psio::to_pssz(&("request".to_string(), request.id.clone())),
    );
    let (_, asked) = sent();
    assert_eq!(
        asked.len(),
        1,
        "the id is all it has: everything shown is asked of the plugin"
    );
    assert_eq!(asked[0].method, "request");
    assert_eq!(
        psio::from_pssz::<args::request>(&asked[0].body).unwrap().id,
        request.id
    );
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
fn the_approval_screen_names_who_asks_first_and_on_the_approve_key_and_shows_the_request_as_recorded(
) {
    let screen = presented(&payment(None, "tea"));
    let rows: Vec<&str> = screen.lines().collect();
    assert!(
        rows[1].contains("@shop") && rows[0].contains('┌') && rows[2].contains('└'),
        "the asking app, in a box of its own, first:\n{screen}"
    );
    for said in [
        "@shop asks the wallet to move your tokens",
        "Pay     1.5000 psi",
        "From    your balance (@alice)",
        "To      what @shop holds for @alice (type 16)",
        "Memo    tea",
        "You have not approved anything for @shop on this device before.",
        "a   Approve 1.5000 psi for @shop",
        "f   Approve, and let @shop do the like in future (you set the limits)",
        "d   Decline",
    ] {
        assert!(screen.contains(said), "{said}:\n{screen}");
    }
    assert!(
        !screen.contains("Anyone can make an account"),
        "the caution is off for a request on record"
    );
    assert!(
        !screen.contains("0123456789abcdef"),
        "an id is not something a person reads"
    );
    // Approve once: one key, one call with the id and nothing else.
    let (_, asked) = key("a");
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].method, "decide");
    let a = psio::from_pssz::<args::decide>(&asked[0].body).unwrap();
    assert_eq!(
        (a.id.as_str(), a.allow),
        ("0123456789abcdef0123456789abcdef", true)
    );
    let (frame, _) = reply(&asked[0], &api::Back::default());
    let frame = frame.unwrap();
    assert!(
        frame.contains("Approved for @shop: 1.5000 psi") && !frame.contains("asks the wallet"),
        "decided: the screen is left\n{frame}"
    );
}

/// The fault this catches: the terminal's question about reading naming
/// less than an app is then told (the page's and the plugin's own words
/// are held by their own tests).
#[test]
fn the_question_about_reading_names_all_that_the_app_would_read() {
    let screen = presented(&api::Requested {
        what: api::what::BALANCES.into(),
        token: 0,
        amount: String::new(),
        units: String::new(),
        ..payment(None, "")
    });
    for said in [
        "@shop asks to see your balances",
        "The app @shop wants to read, on this device: your balances;",
        "what waits for you to accept; which tokens you have accepted or rejected.",
        "It can read them whenever you use it; it cannot move anything.",
    ] {
        assert!(screen.contains(said), "{said}:\n{screen}");
    }
}

#[test]
fn a_later_approval_says_when_the_first_was_and_a_decline_is_one_key() {
    // 1 800 000 000 s is 2027-01-15.
    let screen = presented(&payment(Some(1_800_000_000), "tea"));
    assert!(
        screen.contains("You first approved @shop here on 2027-01-15."),
        "{screen}"
    );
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
    let named: Vec<&str> = runs
        .iter()
        .filter(|r| r.fg == NAME_COLOUR && r.text.contains('@'))
        .map(|r| r.text.trim())
        .collect();
    assert!(
        named.iter().filter(|text| **text == "@shop").count() >= 4,
        "every mention of the asking app: {named:?}"
    );
    assert_eq!(
        named.iter().filter(|text| **text == "@alice").count(),
        2,
        "the user, where the program says it (not in the memo): {named:?}"
    );
    assert!(
        named
            .iter()
            .all(|text| *text == "@shop" || *text == "@alice"),
        "a name is whole, exact, and alone in its run: {named:?}"
    );
    // The memo is shown as it was written, in no name's colour.
    // (A frame's runs end at a blank: the memo's words are runs of their own.)
    let row = runs
        .iter()
        .find(|r| r.text.contains("Memo"))
        .expect("the memo's row")
        .y;
    let memo: Vec<_> = runs.iter().filter(|r| r.y == row).collect();
    assert!(
        memo.iter().any(|r| r.text.contains("@bank"))
            && memo.iter().any(|r| r.text.contains("@alice")),
        "{memo:?}"
    );
    assert!(
        memo.iter().all(|r| r.fg != NAME_COLOUR && r.style == 0),
        "{memo:?}"
    );
}

#[test]
fn in_future_asks_the_user_for_the_limits_and_sends_them_with_the_id() {
    let mut request = payment(None, "tea");
    request.standing = Some(api::Limits {
        each: "2".into(),
        total: "5".into(),
        days: 30,
    });
    let screen = presented(&request);
    assert!(screen.contains("@shop also asks to do the like in future without asking: 2 psi a payment, 5 psi in any 30 days."), "{screen}");
    let (frame, asked) = key("f");
    assert!(asked.is_empty(), "nothing is decided by opening the limits");
    let frame = frame.unwrap();
    assert!(
        frame.contains("What @shop may pay there without asking, from now on:"),
        "{frame}"
    );
    assert!(
        frame.contains("At most, a payment (psi)")
            && frame.contains("Enter   Approve 1.5000 psi and these limits for @shop"),
        "{frame}"
    );
    // What was proposed is filled in; the user changes the first field to 1.
    key("Backspace");
    key("1");
    key("Enter");
    key("Enter");
    let (_, asked) = key("Enter");
    assert_eq!(asked[0].method, "decide_standing");
    let a = psio::from_pssz::<args::decide_standing>(&asked[0].body).unwrap();
    assert_eq!(
        (a.id.as_str(), a.each.as_str(), a.total.as_str(), a.days),
        ("0123456789abcdef0123456789abcdef", "1", "5", 30)
    );
    // Decided: what the screen says of the permission is what the USER set
    // (1 a payment), and what the asker proposed (2) is nowhere on it.
    let (frame, _) = reply(&asked[0], &api::Back::default());
    let frame = frame.unwrap();
    assert!(
        frame.contains("Approved for @shop: 1.5000 psi")
            && frame.contains("; in future up to 1 psi a payment, 5 psi in any 30 days"),
        "{frame}"
    );
    assert!(
        !frame.contains("2 psi a payment") && !frame.contains("also asks"),
        "the proposal is not shown as what was given\n{frame}"
    );
}

#[test]
fn a_request_of_a_kind_the_wallet_does_not_know_is_never_shown_as_a_payment() {
    let mut request = payment(None, "tea");
    request.what = "read".into();
    request.token = 0;
    let screen = presented(&request);
    assert!(
        screen.contains("@shop asks for something this wallet cannot show")
            && !screen.contains("Pay ")
            && !screen.contains("Approve"),
        "{screen}"
    );
    let (_, asked) = key("a");
    assert!(asked.is_empty(), "it cannot be approved");
    let (_, asked) = key("f");
    assert!(asked.is_empty());
}

#[test]
fn an_id_nothing_is_under_shows_nothing_of_a_request() {
    open(vec![balance(1, "psi", "100.0000")], false);
    client::request(
        view,
        HOST,
        0,
        "present",
        psio::to_pssz(&(
            "request".to_string(),
            "ffffffffffffffffffffffffffffffff".to_string(),
        )),
    );
    let (_, asked) = sent();
    client::reply(
        view,
        asked[0].request,
        psibase_client_plugin::envelope::ERROR,
        psio::to_pssz(&"no-request: there is no such request to decide here".to_string()),
    );
    let (frame, _) = sent();
    let frame = frame.unwrap();
    assert!(
        frame.contains("No such request waits here")
            && frame.contains("psi")
            && !frame.contains("Approve"),
        "{frame}"
    );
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
    text.replace(['│', '┌', '┐', '└', '┘', '─'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn shows(screen: &str, case: &serde_json::Value) {
    let screen = words(screen);
    let among = case["says_among_tokens"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    for text in case["says"].as_array().unwrap().iter().chain(&among) {
        let text = words(text.as_str().unwrap());
        assert!(
            screen.contains(&text),
            "{}: the screen does not say {text:?}\n{screen}",
            case
        );
    }
}

/// A view of its own for one case: what a view holds is its thread's.
fn fresh<R: Send>(case: impl FnOnce() -> R + Send) -> R {
    std::thread::scope(|scope| scope.spawn(case).join())
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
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

/// Opens the token of the list's first row: its details are asked of the
/// plugin, then its balances in their three groups. Answers the screen.
fn open_token(info: &api::TokenInfo, groups: &api::Groups) -> String {
    let (_, asked) = key("Enter");
    assert_eq!(asked[0].method, "token");
    let (_, asked) = reply(&asked[0], &Some(info.clone()));
    assert_eq!(asked[0].method, "groups");
    let asked_for = psio::from_pssz::<args::groups>(&asked[0].body).unwrap();
    assert_eq!(
        (asked_for.token, asked_for.fuel, asked_for.rows),
        (info.id, None, 0)
    );
    let (frame, asked) = reply(&asked[0], groups);
    assert!(asked.is_empty(), "{asked:?}");
    frame.unwrap()
}

/// The rows of a token's groups in the order the view steps through them.
fn stepped(groups: &api::Groups) -> Vec<&api::GroupRow> {
    let own: Vec<&api::GroupRow> = if groups.yours.rows.is_empty() {
        vec![&groups.balance]
    } else {
        groups.yours.rows.iter().collect()
    };
    own.into_iter()
        .chain(&groups.held_for_you.rows)
        .chain(&groups.held_by_you.rows)
        .collect()
}

#[test]
fn every_token_of_the_cases_is_listed_with_its_three_figures() {
    let cases = cases();
    for case in cases["figures"].as_array().unwrap() {
        fresh(|| {
            let row: api::TokenFigures = of(&case["row"]);
            let screen = open_with(WIDE, &home(), vec![row], false);
            shows(&screen, case);
        });
    }
    assert!(cases["figures"].as_array().unwrap().len() >= 14);
}

#[test]
fn every_tokens_three_groups_of_the_cases_are_drawn_with_all_their_words() {
    let cases = cases();
    for case in cases["groups"].as_array().unwrap() {
        fresh(|| {
            let groups: api::Groups = of(&case["groups"]);
            open_with(
                WIDE,
                &home(),
                vec![balance(groups.token.id, &groups.token.label, "1.0000")],
                false,
            );
            let screen = open_token(&groups.token, &groups);
            shows(&screen, case);
            // Each row, once the selection is on it: its memo as written,
            // its terms as marks, and what is a step away, with the rest.
            let open = case["says_when_open"].as_object().unwrap();
            for (at, row) in stepped(&groups).into_iter().enumerate() {
                let screen = if at == 0 {
                    screen.clone()
                } else {
                    key("Down").0.unwrap()
                };
                let said = words(&screen);
                for text in open[&row.key].as_array().unwrap() {
                    let text = words(text.as_str().unwrap());
                    assert!(
                        said.contains(&text),
                        "{}: with the selection on {}, the screen does not say {text:?}\n{screen}",
                        case["name"],
                        row.key
                    );
                }
                // Every action of the row has its key on the line of keys.
                let actions: Vec<api::RowAction> =
                    row.actions.iter().chain(&row.more).cloned().collect();
                let keys = tokens_cli_view::action_keys(&actions, tokens_cli_view::TOKEN_RESERVED);
                for (action, key) in actions.iter().zip(keys) {
                    assert!(
                        said.contains(&words(&format!("{key} {}", action.label))),
                        "{}: no key for {:?}\n{screen}",
                        case["name"],
                        action.label
                    );
                }
            }
        });
    }
    assert!(cases["groups"].as_array().unwrap().len() >= 16);
}

#[test]
fn the_approved_layout_is_three_groups_in_the_tokens_screen() {
    let cases = cases();
    let case = &cases["groups"][0];
    let groups: api::Groups = of(&case["groups"]);
    let list = open_with(
        (120, 30),
        &home(),
        vec![of(&cases["figures"][0]["row"])],
        false,
    );
    let screen = open_token(&groups.token, &groups);
    // (TOKENS_SHOW_SCREENS=1 with --nocapture prints the two screens as drawn.)
    if std::env::var("TOKENS_SHOW_SCREENS").is_ok() {
        println!(
            "{list}\n{}\n{screen}\n{}\n{}",
            "=".repeat(120),
            "=".repeat(120),
            key("Down").0.unwrap()
        );
        key("Up");
    }
    let line = |needle: &str| {
        screen
            .lines()
            .find(|l| l.contains(needle))
            .unwrap_or_else(|| panic!("no line with {needle:?}:\n{screen}"))
            .to_string()
    };
    assert!(
        !groups.title.is_empty() && screen.contains(&groups.title),
        "{screen}"
    );
    assert!(line("YOURS").trim_end().ends_with("0.0000"), "{screen}");
    assert!(
        line("HELD FOR YOU").contains("(yours, kept by someone else)")
            && line("HELD FOR YOU").contains("222.4500"),
        "{screen}"
    );
    let headings = line("Kept by");
    assert!(
        headings.contains("Name") && headings.contains("Amount"),
        "{screen}"
    );
    let welcome = line("Welcome · waiting");
    let claim = &groups.held_for_you.rows[0].actions[0].label;
    assert!(
        claim.starts_with("Accept ")
            && welcome.contains("@genesis")
            && welcome.contains("100.0000")
            && welcome.contains(claim.as_str()),
        "{screen}"
    );
    let fuel = line("Fuel ");
    assert!(
        fuel.contains("@vserver")
            && fuel.contains("122.4500")
            && fuel.contains("only @vserver moves it"),
        "{screen}"
    );
    assert!(
        line("HELD BY YOU FOR OTHERS").contains("(theirs, kept by you)")
            && line("HELD BY YOU FOR OTHERS").contains("25.0000"),
        "{screen}"
    );
    assert!(line("Belongs to").contains("Name"), "{screen}");
    let sent = line("Payment · waiting");
    assert!(
        sent.contains("@bob") && sent.contains("25.0000") && sent.contains("Take back"),
        "{screen}"
    );
    // The three groups in their order, each group's rows under its heading.
    let at = |needle: &str| screen.find(needle).unwrap();
    assert!(
        at("YOURS") < at("HELD FOR YOU")
            && at("HELD FOR YOU") < at("Welcome · waiting")
            && at("Fuel ") < at("HELD BY YOU FOR OTHERS")
            && at("HELD BY YOU FOR OTHERS") < at("Payment · waiting"),
        "{screen}"
    );
    // A token's facts are a key away, over its balances.
    let (frame, asked) = key("i");
    assert!(asked.is_empty());
    assert!(frame.unwrap().contains("decimals      4"));
    let (frame, _) = key("Esc");
    assert!(
        frame.unwrap().contains("HELD FOR YOU"),
        "Esc puts the facts away, not the token"
    );
}

#[test]
fn a_rows_actions_are_done_by_the_keys_the_screen_says_and_the_tokens_screen_comes_back() {
    let cases = cases();
    let groups: api::Groups = of(&cases["groups"][0]["groups"]);
    open_with(WIDE, &home(), vec![balance(1, "psi", "0.0000")], false);
    open_token(&groups.token, &groups);
    // The welcome's row: the first under HELD FOR YOU.
    let (frame, _) = key("Down");
    let screen = frame.unwrap();
    let welcome = &groups.held_for_you.rows[0];
    // (Its words are the plugin's, with the token's label in them.)
    let claim = &welcome.actions[0].label;
    assert!(
        claim.starts_with("Accept ") && words(&screen).contains(&format!("c {claim} e Send back")),
        "{screen}"
    );
    // It asks first (the terms, a memo): its form, as the plugin says it.
    let (_, asked) = key("c");
    assert_eq!(asked[0].method, "form");
    assert_eq!(draft_of(&asked[0]), welcome.actions[0].draft);
    let form: api::Form = of(&cases["forms"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| {
            f["name"]
                .as_str()
                .unwrap()
                .starts_with(&format!("a row's action: {claim}"))
        })
        .unwrap()["form"]);
    let (frame, _) = reply(&asked[0], &form);
    let screen = frame.unwrap();
    assert!(
        form.title.ends_with("and claim 100.0000")
            && words(&screen).contains(&form.title)
            && words(&screen).contains("agreeing to the terms of its issuer, @psi"),
        "{screen}"
    );
    // Enter on its one field (the memo, which may be empty) does it.
    let (_, asked) = key("Enter");
    assert_eq!(asked[0].method, "form");
    let (_, asked) = reply(&asked[0], &form);
    assert_eq!(asked[0].method, "place");
    assert_eq!(draft_of(&asked[0]).kind, api::draft::ACCEPT);
    // Done: the receipt's words, and the token's screen again, read anew.
    let (_, asked) = reply(
        &asked[0],
        &receipt("Accepted 100.0000 psi from @genesis: applied in block 41"),
    );
    let again = asked
        .iter()
        .find(|e| e.method == "groups")
        .expect("the token's groups are read again");
    let (frame, _) = reply(again, &groups);
    let screen = frame.unwrap();
    assert!(
        screen.contains("HELD FOR YOU")
            && screen.contains("Accepted 100.0000 psi from @genesis: applied in block 41"),
        "{screen}"
    );

    // The plugin says an escrow of the token changed: the groups are read again.
    client::request(view, PLUGIN, 0, "escrow_changed", psio::to_pssz(&(1u32,)));
    let (_, asked) = sent();
    assert_eq!(asked[0].method, "figures", "the list behind it");
    let (_, asked) = reply(&asked[0], &page(vec![balance(1, "psi", "100.0000")], false));
    assert_eq!(asked[0].method, "groups", "and the token that is open");
}

#[test]
fn every_sub_account_row_of_the_cases_is_drawn_with_all_its_words() {
    // (Of what `accounts` answers a view lists the user's sub-accounts;
    // a balance and what a keeper holds are rows of a token's groups.)
    let cases = cases();
    let mut drawn = 0;
    for case in cases["rows"].as_array().unwrap() {
        let row: api::AccountRow = of(&case["row"]);
        if !row.keeper.is_empty() || row.address.is_own() {
            continue;
        }
        drawn += 1;
        fresh(|| {
            open_with(WIDE, &home(), vec![], false);
            let (_, asked) = key("7");
            assert_eq!(asked[0].method, "accounts");
            let (frame, _) = reply(&asked[0], &page(vec![row.clone()], false));
            shows(&frame.unwrap(), case);
        });
    }
    assert!(drawn >= 3);
}

#[test]
fn every_waiting_transfer_of_the_cases_is_drawn_with_all_its_words() {
    for case in cases()["waiting"].as_array().unwrap() {
        fresh(|| {
            open_with(WIDE, &home(), vec![], false);
            let (_, asked) = key("2");
            assert_eq!(asked[0].method, "waiting_rows");
            let asked_for = psio::from_pssz::<args::waiting_rows>(&asked[0].body).unwrap();
            assert!(
                !asked_for.from_now_on,
                "this view asks for no remembered choice to be offered"
            );
            let (frame, asked) = reply(
                &asked[0],
                &page(vec![of::<api::WaitingRow>(&case["row"])], false),
            );
            let screen = no_names(asked).or(frame).unwrap();
            shows(&screen, case);
        });
    }
}

#[test]
fn every_movement_of_the_cases_is_drawn_as_its_sentence() {
    let cases = cases();
    let rows: Vec<api::ActivityRow> = cases["activity"]
        .as_array()
        .unwrap()
        .iter()
        .map(|case| of(&case["row"]))
        .collect();
    // A screenful at a time.
    for (chunk, group) in rows
        .chunks(40)
        .zip(cases["activity"].as_array().unwrap().chunks(40))
    {
        fresh(|| {
            open_with(WIDE, &home(), vec![], false);
            let (_, asked) = key("3");
            assert_eq!(asked[0].method, "activity");
            let asked_for = psio::from_pssz::<args::activity>(&asked[0].body).unwrap();
            assert_eq!((asked_for.token, asked_for.address), (0, None));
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
    let case = cases["activity"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "a memo that looks like names")
        .unwrap();
    open_with(WIDE, &home(), vec![], false);
    let (_, asked) = key("3");
    let (_, asked) = reply(
        &asked[0],
        &page(vec![of::<api::ActivityRow>(&case["row"])], false),
    );
    no_names(asked);
    client::request(view, HOST, 0, "resize", psio::to_pssz(&WIDE));
    let (runs, _) = runs();
    let marked: Vec<&str> = runs
        .iter()
        .filter(|r| r.fg == NAME_COLOUR)
        .map(|r| r.text.trim())
        .collect();
    // The signed-in account (the status line) and the sentence's @bob; not
    // the @alice and @mallory somebody wrote in the memo.
    assert!(marked.contains(&"@bob"), "{marked:?}");
    assert!(!marked.contains(&"@mallory"), "{marked:?}");
    assert_eq!(
        marked.iter().filter(|m| **m == "@alice").count(),
        1,
        "only the status line's: {marked:?}"
    );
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
        let screen = frame.unwrap();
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
        let address = format!(
            "{}?{}",
            case["route"].as_str().unwrap(),
            case["query"].as_str().unwrap()
        );
        for ch in format!("open {address}").chars() {
            key(&ch.to_string());
        }
        let (_, asked) = key("Enter");
        assert_eq!(asked[0].method, "link", "{case}");
        let asked_for = psio::from_pssz::<args::link>(&asked[0].body).unwrap();
        assert_eq!(
            (
                asked_for.route.as_str(),
                asked_for.query.as_str(),
                asked_for.root.as_str()
            ),
            (
                case["route"].as_str().unwrap(),
                case["query"].as_str().unwrap(),
                ""
            )
        );
        let (frame, asked) = reply(&asked[0], &linked);
        let screen = if linked.problem.is_empty() && linked.draft.kind.is_empty() {
            // A page that is no form: no form is asked for. A token's
            // screen is asked of the plugin by the token's number.
            assert!(asked.iter().all(|e| e.method != "form"), "{case}");
            if linked.what == api::link::TOKEN {
                assert_eq!(asked[0].method, "token", "{case}");
                assert_eq!(
                    psio::from_pssz::<args::token>(&asked[0].body).unwrap().id,
                    linked.draft.token
                );
            }
            frame.unwrap_or_default()
        } else if linked.problem.is_empty() {
            // What it asks for is a form: the link's draft, as it was read.
            assert_eq!(asked[0].method, "form", "{case}");
            assert_eq!(draft_of(&asked[0]), linked.draft);
            reply(&asked[0], &send_form(&linked.draft, false))
                .0
                .unwrap()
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
                let screen = open_with(
                    WIDE,
                    &api::Home {
                        liveness: of(&case["record"]),
                        ..home()
                    },
                    vec![],
                    false,
                );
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
                let (_, asked) = reply(
                    &asked[0],
                    &page(vec![of::<api::WaitingRow>(&waits["row"])], false),
                );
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
                let (_, asked) = reply(
                    &asked[0],
                    &page(vec![of::<api::WaitingRow>(&waits["row"])], false),
                );
                no_names(asked);
                let (_, asked) = key("a");
                assert_eq!(asked[0].method, "place");
                let failure = format!(
                    "{}: {}",
                    case["record"]["kind"].as_str().unwrap(),
                    case["record"]["error"].as_str().unwrap()
                );
                client::reply(
                    view,
                    asked[0].request,
                    psibase_client_plugin::envelope::ERROR,
                    psio::to_pssz(&failure),
                );
                let screen = sent().0.unwrap();
                shows(&screen, case);
                let said = words(&screen);
                assert!(
                    !said.contains("No word came back") && !said.contains(": applied"),
                    "{screen}"
                );
            }
            other => panic!("a case this view does not draw: {other}"),
        });
    }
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
    form.action = "Pay 12.5000 psi".into();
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
    let fixed = Some(
        ["account", "amount", "token", "memo"]
            .map(String::from)
            .to_vec(),
    );
    let draft = api::Draft {
        account: "storeapp".into(),
        amount: "12.50".into(),
        token: 1,
        token_text: "1".into(),
        memo: "order 17".into(),
        fixed,
        ..api::Draft::of(api::draft::SEND)
    };
    let linked = api::Linked {
        what: api::link::INVOICE.into(),
        draft: draft.clone(),
        back_note: "Afterwards you stay in your wallet.".into(),
        names: vec!["storeapp".into()],
        ..api::Linked::default()
    };
    let (_, asked) = open_address(
        "/invoice?to=storeapp&token=1&amount=12.50&memo=order+17",
        &linked,
    );
    assert_eq!(asked[0].method, "form");
    assert_eq!(
        draft_of(&asked[0]),
        draft,
        "the link's draft as it was read, with what it fixes"
    );
    let (frame, _) = reply(&asked[0], &asked_form(&draft));
    let screen = words(&frame.unwrap());
    for text in [
        "Payment request",
        "@storeapp asks you to pay. Nothing is sent until you press Pay.",
        "To storeapp",
        "Amount 12.50",
        "Memo (optional) order 17",
        "Enter Pay 12.5000 psi Esc Decline",
        "Afterwards you stay in your wallet.",
    ] {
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
        let fixed = Some(
            ["token", "account", "type", "memo"]
                .map(String::from)
                .to_vec(),
        );
        let draft = api::Draft {
            account: "exchange".into(),
            type_text: "16".into(),
            token: 1,
            token_text: "1".into(),
            fixed,
            ..api::Draft::of(api::draft::DEPOSIT)
        };
        let field = |name: &str, label: &str| api::Field {
            name: name.into(),
            label: label.into(),
            value: draft.get(name).to_string(),
            fixed: draft.is_fixed(name).then_some(true),
            ..api::Field::default()
        };
        let form = api::Form {
            kind: api::draft::DEPOSIT.into(),
            title: "Deposit".into(),
            fields: vec![
                field("amount", "Amount"),
                field("token", "Token"),
                field("account", "With"),
                field("type", "Type"),
                field("memo", "Memo (optional)"),
            ],
            action: "Deposit".into(),
            decline: Some("Cancel".into()),
            draft: draft.clone(),
            ..api::Form::default()
        };
        let linked = api::Linked {
            what: api::link::DEPOSIT.into(),
            draft: draft.clone(),
            ..api::Linked::default()
        };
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
        assert_eq!(
            typed,
            api::Draft {
                amount: "27x".into(),
                ..draft.clone()
            },
            "the keys went to the amount, the one field that is the user's"
        );
    });
}

#[test]
fn a_permission_asked_about_another_account_opens_no_form() {
    let note = "@storeapp asked as @bob, and this wallet is @alice. A permission given here would be @alice's, which is not who @storeapp would take payments from.";
    let linked = api::Linked {
        what: api::link::PERMISSION.into(),
        draft: api::Draft {
            account: "storeapp".into(),
            ..api::Draft::of(api::draft::ALLOW)
        },
        user: "bob".into(),
        user_note: note.into(),
        names: vec!["storeapp".into(), "bob".into(), "alice".into()],
        ..api::Linked::default()
    };
    let (frame, asked) = open_address("/permission-request?app=storeapp", &linked);
    assert!(asked.is_empty(), "nothing is allowed from here: {asked:?}");
    assert!(words(&frame.unwrap()).contains(note));
}

// ---------------------------------------------------------------------
// Tags, the icon, holders and the settings given up for good.

/// A TAG IS A NUMBER, SHOWN AS THE PLUGIN WROTE THE ADDRESS (the API's one
/// rule, `api::tag_name`, is the plugin's to apply): its decimal digits,
/// whole (a tag past what a JSON number holds exactly too), never hex,
/// nothing for none; a name only where the plugin wrote one, which is a
/// sub-account of the user's own. THE VIEW NEVER READS A NUMBER AS A
/// NAME: an app's tag 3 is "tag 3", though 3 is the code of a word.
#[test]
fn a_tag_is_shown_as_its_decimal_number_and_as_a_name_only_where_the_plugin_wrote_one() {
    let to = |address: api::Address| {
        let mut request = payment(None, "");
        request.to = address;
        fresh(|| words(&presented(&request)))
    };
    let held = |tag: u64| api::Address {
        tag,
        ..api::Address::held("shop", "alice", 16)
    };
    // An app's number that is some word's code (a market 3, a ticket 8;
    // a name's whole code too): the plugin wrote no name, the number is
    // shown.
    let savings = api::tag_of_name("savings").unwrap();
    for tag in [3, 8, savings] {
        let screen = to(held(tag));
        assert!(
            screen.contains(&format!("what @shop holds for @alice (type 16 tag {tag})")),
            "{screen}"
        );
    }
    // Above 2^53.
    let screen = to(held(0xf000_0000_0000_0007));
    assert!(
        screen.contains("what @shop holds for @alice (type 16 tag 17293822569102704647)"),
        "{screen}"
    );
    assert!(!screen.contains("f000000000000007"), "{screen}");
    let screen = to(held(0));
    assert!(
        screen.contains("what @shop holds for @alice (type 16)"),
        "{screen}"
    );
    // The user's own sub-account, as the plugin names it.
    let rent = api::Address {
        trustee: "alice".into(),
        beneficiary: "alice".into(),
        kind: api::sub_account::KEPT,
        tag: api::tag_of_name("rent").unwrap(),
        name: String::new(),
    }
    .named_for("alice");
    let screen = to(rent);
    assert!(
        screen.contains(r#"@alice's own holding of type 16 "rent""#),
        "{screen}"
    );
}

/// A token's facts say its icon as the content id's text of its handle
/// (what the image's address ends with, on any host), or "none".
#[test]
fn a_tokens_facts_say_its_icon_as_the_content_ids_text() {
    // A raw content id of the digest 00 01 .. 1f, and its text as any
    // IPFS tool writes it.
    let handle: Vec<u8> = [1u8, 0x55, 0x12, 0x20].into_iter().chain(0..32).collect();
    let text = "bafkreiaaaebagbafaydqqcikbmga2dqpcaireeyuculbogazdinryhi6d4";
    assert_eq!(tokens_cli_view::icon_text(&handle), text);
    assert_eq!(tokens_cli_view::icon_text(&[]), "none");
    assert_eq!(tokens_cli_view::icon_text(&handle[..32]), "none");

    let facts = |icon: &[u8]| {
        open_with(
            WIDE,
            &home(),
            vec![balance(7, "alice.gold", "1.0000")],
            false,
        );
        let info = api::TokenInfo {
            icon: icon.to_vec(),
            ..token(7, "alice.gold")
        };
        open_token(&info, &api::Groups::default());
        words(&key("i").0.unwrap())
    };
    let with = facts(&handle);
    assert!(with.contains(&format!("icon {text}")), "{with}");
    assert!(!with.contains("/icon/"), "{with}");
    let without = fresh(|| facts(&[]));
    assert!(without.contains("icon none"), "{without}");
}

fn typed_line(line: &str) -> (Option<String>, Vec<Envelope>) {
    key(":");
    for ch in line.chars() {
        key(&ch.to_string());
    }
    key("Enter")
}

/// WHAT AN ISSUER RECORDS FOR AN ACCOUNT is three commands, each the
/// plugin's own: allow, deny, forget. The token is asked of the plugin by
/// what was typed; nothing else is sent.
#[test]
fn the_three_holder_commands_each_ask_the_plugin_for_their_own() {
    open(vec![balance(1, "psi", "100.0000")], false);
    for (verb, method) in [
        ("allow", "allow_holder"),
        ("deny", "deny_holder"),
        ("forget", "forget_holder"),
    ] {
        let (_, asked) = typed_line(&format!("holder {verb} alice.gold bob"));
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0].method, "find_token");
        assert_eq!(
            psio::from_pssz::<args::find_token>(&asked[0].body)
                .unwrap()
                .name,
            "alice.gold"
        );
        let (_, asked) = reply(&asked[0], &Some(token(7, "alice.gold")));
        assert_eq!(asked.len(), 1, "{asked:?}");
        assert_eq!(asked[0].method, method);
        // (The three take the same two things.)
        let sent_for = psio::from_pssz::<args::allow_holder>(&asked[0].body).unwrap();
        assert_eq!((sent_for.token, sent_for.account.as_str()), (7, "bob"));
        let (frame, asked) = reply(&asked[0], &receipt(&format!("{verb}: done for bob")));
        assert!(asked.is_empty(), "{asked:?}");
        assert!(frame.unwrap().contains(&format!("{verb}: done for bob")));
    }
    // Another word, or a word missing: how it is written, and nothing asked.
    for line in ["holder approve alice.gold bob", "holder allow alice.gold"] {
        let (frame, asked) = typed_line(line);
        assert!(asked.is_empty(), "{line}: {asked:?}");
        assert!(
            frame
                .unwrap()
                .contains("holder allow|deny|forget <token> <account>"),
            "{line}"
        );
    }
}

/// A RIGHT GIVEN UP IS GIVEN UP FOR GOOD: the issuer's screen has a key
/// to give up taking the token back, and none to turn that off again:
/// on a token that has given it up the key asks the plugin nothing.
#[test]
fn the_issuers_screen_gives_up_taking_back_and_never_turns_it_off() {
    let issuer_screen = |unrecallable: bool| {
        open(vec![balance(1, "psi", "100.0000")], false);
        let (_, asked) = key("5");
        assert_eq!(asked[0].method, "issued_tokens");
        let owned = api::TokenInfo {
            unrecallable,
            issuer: "alice".into(),
            ..token(7, "alice.gold")
        };
        let (_, asked) = reply(&asked[0], &page(vec![owned], false));
        assert!(asked.is_empty(), "{asked:?}");
        key("f")
    };
    let (_, asked) = issuer_screen(false);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].method, "place");
    let draft = draft_of(&asked[0]);
    assert_eq!(
        (
            draft.kind.as_str(),
            draft.token,
            draft.option.as_str(),
            draft.second.as_str()
        ),
        (api::draft::FLAG, 7, api::flag::UNRECALLABLE, "on")
    );
    let (frame, asked) = fresh(|| issuer_screen(true));
    assert!(asked.is_empty(), "nothing is sent: {asked:?}");
    assert!(
        words(&frame.unwrap())
            .contains("cannot be taken back any more: that was given up for good"),
        "the screen says why"
    );
}

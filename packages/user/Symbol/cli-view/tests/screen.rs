//! The symbol market's view without a client: its screen is delivered a
//! size and keys by hand, its app's plugin is played here, and the frames
//! it sends are read back as text.

use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::rt::testing as client;
use psibase_client_plugin::term::{Frame, Key};
use psibase_client_plugin::{Connection, Edge, Page, PageInfo};
use symbol_cli_view::__dispatcher as view;
use symbol_client_api::{self as api, api::args};

const PLUGIN: &str = "symbol";

/// What a chain whose symbol service predates its record of holders answers.
const PREDATES: &str = "the symbol service on this chain was started before it kept who holds which symbol, so its record is incomplete: this needs a chain started with this version";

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

/// A screen's text with its line breaks taken out: a long line is wrapped.
fn flat(screen: &str) -> String {
    screen.split_whitespace().collect::<Vec<_>>().join(" ")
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

fn free(symbol: &str, nft: u32, offered: bool) -> api::FreeSymbol {
    api::FreeSymbol {
        symbol: symbol.to_string(),
        nft,
        offered,
    }
}

fn page(rows: Vec<api::FreeSymbol>, before: bool, after: bool) -> Connection<api::FreeSymbol> {
    let edges: Vec<Edge<api::FreeSymbol>> = rows
        .into_iter()
        .map(|node| Edge {
            cursor: format!("C{}", node.nft),
            node,
        })
        .collect();
    Connection {
        page_info: PageInfo {
            has_next_page: after,
            has_previous_page: before,
            start_cursor: edges.first().map(|e| e.cursor.clone()).unwrap_or_default(),
            end_cursor: edges.last().map(|e| e.cursor.clone()).unwrap_or_default(),
        },
        edges,
        block: 0,
    }
}

/// Opens the view at 100x16: it asks its plugin for the first page.
fn open() -> Envelope {
    client::reset();
    client::login(view, "alice", PLUGIN, "c0ffee");
    client::request(view, HOST, 0, "resize", psio::to_pssz(&(100u16, 16u16)));
    let (frame, asked) = sent();
    assert!(frame.unwrap().contains("Symbols"));
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].method, "free_symbols");
    assert_eq!(
        psio::from_pssz::<args::free_symbols>(&asked[0].body)
            .unwrap()
            .page,
        Page::first(symbol_cli_view::FREE_PAGE)
    );
    asked.into_iter().next().unwrap()
}

fn answered(request: &Envelope, rows: &Connection<api::FreeSymbol>) -> String {
    client::reply(view, request.request, OK, psio::to_pssz(rows));
    sent().0.expect("a frame")
}

#[test]
fn a_failure_to_list_is_said_in_the_services_sentence_not_shown_as_none() {
    let asked = open();
    client::reply(
        view,
        asked.request,
        ERROR,
        psio::to_pssz(&PREDATES.to_string()),
    );
    let screen = flat(&sent().0.expect("a frame"));
    assert!(
        screen.contains("Your symbols on no token could not be listed:"),
        "{screen}"
    );
    assert!(screen.contains(PREDATES), "{screen}");
    assert!(!screen.contains("Yours, on no token:"), "{screen}");
}

#[test]
fn the_list_is_in_the_services_order_and_says_so() {
    let asked = open();
    // The service's order: owned first (by number, which need not be the alphabet), then offered.
    let screen = flat(&answered(
        &asked,
        &page(
            vec![
                free("zebra", 4, false),
                free("cat", 9, false),
                free("apple", 2, true),
            ],
            false,
            false,
        ),
    ));
    assert!(
        screen.contains("Yours, on no token: ZEBRA, CAT, APPLE (offered)"),
        "{screen}"
    );
    assert!(
        screen.contains(
            "In the symbol service's order: what you own first, then what you were offered."
        ),
        "{screen}"
    );
    assert!(!screen.contains("PageDown"), "{screen}");
}

#[test]
fn one_symbol_needs_no_word_about_order() {
    // One symbol: nothing to wonder about.
    let asked = open();
    let screen = flat(&answered(
        &asked,
        &page(vec![free("cat", 9, false)], false, false),
    ));
    assert!(
        screen.contains("Yours, on no token: CAT") && !screen.contains("service's order"),
        "{screen}"
    );
}

#[test]
fn no_free_symbol_is_no_line() {
    let asked = open();
    let screen = flat(&answered(&asked, &page(vec![], false, false)));
    assert!(!screen.contains("on no token"), "{screen}");
}

#[test]
fn page_down_shows_the_rest_and_page_up_goes_back() {
    let asked = open();
    let screen = flat(&answered(
        &asked,
        &page(
            vec![free("aaa", 1, false), free("bbb", 2, false)],
            false,
            true,
        ),
    ));
    assert!(
        screen.contains("AAA, BBB") && screen.contains("The first 2: PageDown shows more."),
        "{screen}"
    );
    // PageUp on the first page asks nothing.
    assert!(key("PageUp").1.is_empty());
    let (_, asked) = key("PageDown");
    assert_eq!(asked.len(), 1);
    assert_eq!(
        psio::from_pssz::<args::free_symbols>(&asked[0].body)
            .unwrap()
            .page,
        Page::after(symbol_cli_view::FREE_PAGE, "C2")
    );
    let screen = flat(&answered(
        &asked[0],
        &page(
            vec![free("ccc", 3, false), free("gift", 4, true)],
            true,
            false,
        ),
    ));
    assert!(
        screen.contains("Yours, on no token: CCC, GIFT (offered)") && !screen.contains("AAA"),
        "{screen}"
    );
    assert!(
        screen.contains("The last of them: PageUp shows the ones before."),
        "{screen}"
    );
    // PageDown on the last page asks nothing.
    assert!(key("PageDown").1.is_empty());
    let (_, asked) = key("PageUp");
    assert_eq!(
        psio::from_pssz::<args::free_symbols>(&asked[0].body)
            .unwrap()
            .page,
        Page::before(symbol_cli_view::FREE_PAGE, "C3")
    );
    // A failure while paging: said, and the names of the page before are gone.
    client::reply(
        view,
        asked[0].request,
        ERROR,
        psio::to_pssz(&"the node did not answer".to_string()),
    );
    let screen = flat(&sent().0.expect("a frame"));
    assert!(
        screen.contains("could not be listed: the node did not answer") && !screen.contains("CCC"),
        "{screen}"
    );
}

/// Types `text` into the focused field.
fn type_in(text: &str) {
    for ch in text.chars() {
        key(&ch.to_string());
    }
}

fn gold() -> api::Offer {
    api::Offer {
        symbol: "GOLD".to_string(),
        state: api::offer::FOR_SALE.to_string(),
        says: "GOLD is available for 12.5 PSI.".to_string(),
        price: "12.5".to_string(),
        price_units: "1250".to_string(),
        paid_in: api::TokenLabel {
            id: 1,
            label: "PSI".to_string(),
            note: String::new(),
        },
    }
}

/// A name typed and priced: the plugin's sentence is on the screen.
fn priced() {
    let asked = open();
    answered(&asked, &page(vec![], false, false));
    type_in("gold");
    let (_, asked) = key("Enter");
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].method, "offer");
    assert_eq!(
        psio::from_pssz::<args::offer>(&asked[0].body).unwrap().name,
        "gold"
    );
    client::reply(view, asked[0].request, OK, psio::to_pssz(&gold()));
    let screen = flat(&sent().0.expect("a frame"));
    assert!(
        screen.contains("GOLD is available for 12.5 PSI."),
        "{screen}"
    );
    // No token is ever called by a bare number, and no unit is "smallest".
    assert!(
        !screen.contains('#') && !screen.contains("smallest unit"),
        "{screen}"
    );
}

#[test]
fn a_purchase_asks_the_plugin_once_and_shows_its_sentence() {
    priced();
    type_in("7");
    let (_, asked) = key("Enter");
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].method, "buy");
    let sent_args = psio::from_pssz::<args::buy>(&asked[0].body).unwrap();
    // The most to pay is the price the person saw; no address to return to.
    assert_eq!(
        (
            sent_args.token,
            sent_args.name.as_str(),
            sent_args.max_price.as_str(),
            sent_args.back.as_str()
        ),
        (7, "gold", "1250", "")
    );
    client::reply(
        view,
        asked[0].request,
        OK,
        psio::to_pssz(&api::Done {
            text: "GOLD is yours. Your token is now called GOLD.".to_string(),
            block: 12,
        }),
    );
    let (frame, asked) = sent();
    assert!(flat(&frame.unwrap()).contains("GOLD is yours. Your token is now called GOLD."));
    // Her symbols are read again.
    assert_eq!(
        asked.iter().map(|e| e.method.as_str()).collect::<Vec<_>>(),
        ["free_symbols"]
    );
}

#[test]
fn no_token_named_keeps_the_symbol_for_later() {
    priced();
    let (_, asked) = key("Enter");
    assert_eq!(
        psio::from_pssz::<args::buy>(&asked[0].body).unwrap().token,
        0
    );
}

#[test]
fn when_the_wallet_must_ask_first_the_screen_says_what_to_do() {
    priced();
    type_in("7");
    let (_, asked) = key("Enter");
    client::reply(view, asked[0].request, ERROR, psio::to_pssz(&"needs-user: tokens 0123456789abcdef0123456789abcdef: approve this payment in your wallet".to_string()));
    let screen = flat(&sent().0.expect("a frame"));
    assert!(screen.contains(symbol_cli_view::APPROVE_FIRST), "{screen}");
    // The request's id is the wallet's business: it is not shown.
    assert!(!screen.contains("0123456789abcdef"), "{screen}");
    // Enter again asks again, the same.
    let (_, again) = key("Enter");
    assert_eq!(again.iter().filter(|e| e.method == "buy").count(), 1);
    assert_eq!(
        again.iter().find(|e| e.method == "buy").unwrap().body,
        asked[0].body
    );
}

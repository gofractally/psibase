//! The name market's view without a client: its screen is delivered a size
//! and keys by hand, its app's plugin is played here, and the frames it
//! sends are read back as text.

use namemarket_cli_view::__dispatcher as view;
use namemarket_client_api::{self as api, api::args};
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::rt::testing as client;
use psibase_client_plugin::term::{Frame, Key};

const PLUGIN: &str = "namemarket";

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

fn typed(name: &str) {
    for c in name.chars() {
        key(&c.to_string());
    }
}

/// Opens the view at 100x16: it asks its plugin nothing until a name is typed.
fn open() {
    client::reset();
    client::login(view, "alice", PLUGIN, "c0ffee");
    client::request(view, HOST, 0, "resize", psio::to_pssz(&(100u16, 16u16)));
    let (frame, asked) = sent();
    let screen = flat(&frame.unwrap());
    assert!(screen.contains("Name Market"), "{screen}");
    assert!(screen.contains(namemarket_cli_view::ABOUT), "{screen}");
    assert!(asked.is_empty(), "{asked:?}");
}

fn for_sale(name: &str) -> api::Offer {
    api::Offer {
        name: name.to_string(),
        state: api::offer::FOR_SALE.to_string(),
        says: "This name is for sale for 25.00 PSI.".to_string(),
        price: "25.00".to_string(),
        price_units: 2500,
        paid_in: api::TokenLabel {
            id: 1,
            label: "PSI".to_string(),
            note: String::new(),
        },
    }
}

/// Types `name`, presses Enter, and answers the plugin's `offer` with `offer`.
fn asked_about(name: &str, offer: &api::Offer) -> String {
    typed(name);
    let (_, asked) = key("Enter");
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(asked[0].method, "offer");
    assert_eq!(
        psio::from_pssz::<args::offer>(&asked[0].body).unwrap().name,
        name
    );
    client::reply(view, asked[0].request, OK, psio::to_pssz(offer));
    flat(&sent().0.expect("a frame"))
}

#[test]
fn a_name_is_shown_as_an_account_with_the_plugins_sentence() {
    open();
    let screen = asked_about(
        "carol",
        &api::Offer {
            name: "carol".to_string(),
            state: api::offer::TAKEN.to_string(),
            says: "This name is taken. Try another.".to_string(),
            ..api::Offer::default()
        },
    );
    // The name with its mark, and the plugin's sentence as it gave it.
    assert!(
        screen.contains("@carol This name is taken. Try another."),
        "{screen}"
    );
    // Not for sale: Enter asks about the name again, it buys nothing.
    let (_, asked) = key("Enter");
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].method, "offer");
}

#[test]
fn text_that_is_no_name_is_not_drawn_as_an_account() {
    open();
    let screen = asked_about(
        "Car ol",
        &api::Offer {
            name: "car ol".to_string(),
            state: api::offer::NOT_A_NAME.to_string(),
            says: "An account name has 1 to 24 characters.".to_string(),
            ..api::Offer::default()
        },
    );
    assert!(
        screen.contains("An account name has 1 to 24 characters."),
        "{screen}"
    );
    assert!(!screen.contains("@car"), "{screen}");
}

#[test]
fn enter_on_a_name_for_sale_buys_it_at_the_price_shown() {
    open();
    let screen = asked_about("carol", &for_sale("carol"));
    assert!(
        screen.contains("@carol This name is for sale for 25.00 PSI."),
        "{screen}"
    );
    assert!(screen.contains("Enter buys it"), "{screen}");
    let (frame, asked) = key("Enter");
    assert!(flat(&frame.unwrap()).contains("Buying"));
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(asked[0].method, "buy");
    let buy = psio::from_pssz::<args::buy>(&asked[0].body).unwrap();
    // The name the plugin gave, the price it gave as the most, and no
    // address to return to in a terminal.
    assert_eq!(
        (buy.name.as_str(), buy.max_price, buy.back.as_str()),
        ("carol", 2500, "")
    );
    client::reply(
        view,
        asked[0].request,
        OK,
        psio::to_pssz(&api::Done {
            name: "carol".to_string(),
            text: "It is registered, and your account owns it.".to_string(),
            block: 7,
        }),
    );
    let screen = flat(&sent().0.expect("a frame"));
    assert!(
        screen.contains("@carol It is registered, and your account owns it."),
        "{screen}"
    );
    // Bought: the field is empty again and Enter buys nothing more.
    let (_, asked) = key("Enter");
    assert!(asked.iter().all(|e| e.method == "offer"), "{asked:?}");
}

#[test]
fn a_payment_that_waits_for_the_person_says_where_to_go_and_enter_asks_again() {
    open();
    asked_about("carol", &for_sale("carol"));
    let (_, asked) = key("Enter");
    client::reply(
        view,
        asked[0].request,
        ERROR,
        psio::to_pssz(
            &"needs-user: tokens 0123456789abcdef0123456789abcdef: approve this payment in your wallet"
                .to_string(),
        ),
    );
    let screen = flat(&sent().0.expect("a frame"));
    assert!(
        screen.contains(namemarket_cli_view::APPROVE_FIRST),
        "{screen}"
    );
    // The offer stands: Enter asks for the same purchase again.
    let (_, asked) = key("Enter");
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].method, "buy");
    assert_eq!(
        psio::from_pssz::<args::buy>(&asked[0].body)
            .unwrap()
            .max_price,
        2500
    );
}

#[test]
fn a_refusal_is_shown_in_the_plugins_words_and_typing_forgets_the_offer() {
    open();
    asked_about("carol", &for_sale("carol"));
    let (_, asked) = key("Enter");
    client::reply(
        view,
        asked[0].request,
        ERROR,
        psio::to_pssz(&"chain: This name is taken. Try another.".to_string()),
    );
    let screen = flat(&sent().0.expect("a frame"));
    assert!(
        screen.contains("This name is taken. Try another."),
        "{screen}"
    );
    assert!(!screen.contains("chain:"), "{screen}");
    // Another letter: the offer is of another name's, so it is gone, and
    // Enter asks what the new name costs.
    key("s");
    let (_, asked) = key("Enter");
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].method, "offer");
    assert_eq!(
        psio::from_pssz::<args::offer>(&asked[0].body).unwrap().name,
        "carols"
    );
}

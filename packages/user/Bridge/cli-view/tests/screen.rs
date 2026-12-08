//! The bridge view without a client: its screen is delivered a size and
//! keys by hand, its app's plugin is played here (what it holds, what it
//! answers, and a record of what it was asked), and the frames it sends
//! are read back as text.

use bridge_cli_view::__dispatcher as view;
use bridge_client_api::{self as api, api::args, state};
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::rt::testing as client;
use psibase_client_plugin::term::{Frame, Key};
use psibase_client_plugin::{Connection, Edge, PageInfo};

const PLUGIN: &str = "bridge";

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

fn here() -> String {
    "aa".repeat(32)
}
fn there() -> String {
    "bb".repeat(32)
}

/// The plugin, played.
#[derive(Default)]
struct Played {
    /// Nobody is signed in: the account's own lists are refused.
    signed_out: bool,
    sent: Vec<api::Progress>,
    waiting: Vec<api::Waiting>,
    deposits: Vec<api::Deposit>,
    holdings: api::Holdings,
    /// What `send`, `receive` and `take` answer: a refusal, if any.
    refuse: Option<String>,
    /// What `receive` answers when it is not refused.
    received: api::Received,
    /// What a received transfer leaves in the deposit.
    leaves: Option<api::Deposit>,
    /// What `add_link` and `transfer` find.
    found: Option<api::Waiting>,
    /// (method, its arguments in words), for everything but the reads of a load.
    asked: Vec<(String, String)>,
    hint: String,
    quit: bool,
    screen: String,
}

fn connection<T>(rows: Vec<T>) -> Connection<T> {
    let edges: Vec<Edge<T>> = rows.into_iter().enumerate().map(|(i, node)| Edge { cursor: format!("C{i}"), node }).collect();
    Connection { page_info: PageInfo::default(), edges, block: 0 }
}

const NOT_SIGNED_IN: &str = "not-signed-in: sign in first";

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
                        "frame" => self.screen = text(&psio::from_pssz::<(Frame,)>(&envelope.body).unwrap().0),
                        "hint" => self.hint = psio::from_pssz::<(String,)>(&envelope.body).unwrap().0,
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
        let refused = |text: &str| (ERROR, psio::to_pssz(&text.to_string()));
        let own = |signed_out: bool, body: Vec<u8>| if signed_out { (ERROR, psio::to_pssz(&NOT_SIGNED_IN.to_string())) } else { (OK, body) };
        let (method, body) = match envelope.method.as_str() {
            "holdings" => (OK, psio::to_pssz(&self.holdings)),
            "sent" => own(self.signed_out, psio::to_pssz(&connection(self.sent.clone()))),
            "waiting" => own(self.signed_out, psio::to_pssz(&connection(self.waiting.clone()))),
            "deposits" => own(self.signed_out, psio::to_pssz(&self.deposits)),
            "send" => {
                let a: args::send = psio::from_pssz(&envelope.body).unwrap();
                self.asked.push(("send".to_string(), format!("{}|{}|{}|{}|{}", a.token, a.amount, a.to_chain, a.receiver, a.days)));
                match &self.refuse {
                    Some(why) => refused(why),
                    None => {
                        let seq = self.sent.len() as u64;
                        let link = format!("/receive?from={}&n={seq}", here());
                        self.sent.push(progress(seq, state::WAITING, 0));
                        (OK, psio::to_pssz(&api::SendReceipt { id: "f00d".to_string(), block: 12, seq: Some(seq), link, text: "10.00 CFE is locked here. bob receives 10.00 wrapped CFE on chain bbbbbbbb…, which can be sent back at any time. It is on its way, as number 0.".to_string() }))
                    }
                }
            }
            "receive" => {
                let a: args::receive = psio::from_pssz(&envelope.body).unwrap();
                self.asked.push(("receive".to_string(), format!("{}|{}", a.from_chain, a.seq)));
                match &self.refuse {
                    Some(why) => refused(why),
                    None => {
                        self.waiting.retain(|row| !(row.from_chain == a.from_chain && row.seq == a.seq));
                        self.deposits.extend(self.leaves.take());
                        (OK, psio::to_pssz(&self.received))
                    }
                }
            }
            "take" => {
                let a: args::take = psio::from_pssz(&envelope.body).unwrap();
                self.asked.push(("take".to_string(), a.token.to_string()));
                match &self.refuse {
                    Some(why) => refused(why),
                    None => {
                        self.deposits.retain(|deposit| deposit.token != a.token);
                        (OK, psio::to_pssz(&api::Receipt { id: "beef".to_string(), block: 13, text: "10.00 wrapped #12 is in your balance.".to_string() }))
                    }
                }
            }
            "add_link" => {
                let a: args::add_link = psio::from_pssz(&envelope.body).unwrap();
                self.asked.push(("add_link".to_string(), format!("{}|{}", a.from_chain, a.seq)));
                match (self.signed_out, &self.found) {
                    (true, _) => refused(NOT_SIGNED_IN),
                    (false, None) => refused("chain bbbbbbbb… has sent no transfer number 9 to this chain"),
                    (false, Some(found)) => {
                        self.waiting.push(found.clone());
                        (OK, psio::to_pssz(found))
                    }
                }
            }
            "transfer" => {
                let a: args::transfer = psio::from_pssz(&envelope.body).unwrap();
                self.asked.push(("transfer".to_string(), format!("{}|{}", a.from_chain, a.seq)));
                (OK, psio::to_pssz(self.found.as_ref().unwrap()))
            }
            "forget_link" => {
                let a: args::forget_link = psio::from_pssz(&envelope.body).unwrap();
                self.asked.push(("forget_link".to_string(), format!("{}|{}", a.from_chain, a.seq)));
                self.waiting.retain(|row| !(row.from_chain == a.from_chain && row.seq == a.seq));
                (OK, Vec::new())
            }
            other => panic!("the view asked its plugin for {other}"),
        };
        client::reply(view, envelope.request, method, body);
    }

    /// Opens the view at 120x30.
    fn open(mut self) -> Played {
        client::reset();
        client::login(view, if self.signed_out { "" } else { "bob" }, PLUGIN, &here());
        client::request(view, HOST, 0, "resize", psio::to_pssz(&(120u16, 30u16)));
        self.serve();
        self
    }

    fn key(&mut self, code: &str) -> &str {
        let key = Key { code: code.to_string(), ctrl: false, alt: false };
        client::request(view, HOST, 0, "key", psio::to_pssz(&(key,)));
        self.serve();
        &self.screen
    }

    fn keys(&mut self, text: &str) -> &str {
        for ch in text.chars() {
            self.key(&ch.to_string());
        }
        &self.screen
    }

    fn asked(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.asked)
    }
}

fn said(method: &str, words: &str) -> (String, String) {
    (method.to_string(), words.to_string())
}

fn progress(seq: u64, state: &str, ready_at_block: u32) -> api::Progress {
    api::Progress {
        to_chain: there(),
        seq,
        token: 7,
        token_name: "CFE".to_string(),
        amount: "10.00".to_string(),
        units: 1000,
        receiver: "bob".to_string(),
        locked: true,
        state: state.to_string(),
        ready_at_block,
        problem: String::new(),
        link: format!("/receive?from={}&n={seq}", here()),
    }
}

fn waiting(seq: u64, state: &str, amount: &str, receiver: &str) -> api::Waiting {
    api::Waiting {
        from_chain: there(),
        seq,
        state: state.to_string(),
        ready_at_block: if state == state::WAITING { 4242 } else { 0 },
        token: 12,
        token_name: "wrapped #12".to_string(),
        home_chain: there(),
        home_token: 3,
        wrapped: true,
        amount: amount.to_string(),
        units: 1000,
        receiver: receiver.to_string(),
        mine: receiver == "bob",
        kept: true,
        ..Default::default()
    }
}

fn deposit() -> api::Deposit {
    api::Deposit { token: 12, token_name: "wrapped #12".to_string(), amount: "10.00".to_string(), units: 1000 }
}

fn holdings() -> api::Holdings {
    api::Holdings {
        wrapped: vec![
            api::WrappedToken { token: 12, token_name: "wrapped #12".to_string(), home_chain: there(), home_token: 3 },
            api::WrappedToken { token: 8, token_name: "wrapped TEA".to_string(), home_chain: "cc".repeat(32), home_token: 1 },
        ],
        locked: vec![api::Locked { token: 7, token_name: "CFE".to_string(), chain: there(), amount: "1240.00".to_string(), units: 124_000 }],
    }
}

#[test]
fn it_opens_on_the_four_screens_with_what_each_holds() {
    let mut played = Played { sent: vec![progress(0, state::WAITING, 0)], waiting: vec![waiting(0, state::READY, "10.00", "bob")], deposits: vec![deposit()], holdings: holdings(), ..Default::default() }.open();
    let screen = played.screen.clone();
    assert!(screen.contains("s   Send to another chain"), "{screen}");
    assert!(screen.contains("o   On its way   1 transfer you sent"), "{screen}");
    assert!(screen.contains("w   Waiting for you   2 to receive or to take into your balance"), "{screen}");
    assert!(screen.contains("h   Wrapped tokens here, and what is locked here   2 wrapped tokens"), "{screen}");
    assert!(played.hint.starts_with("s send"), "{}", played.hint);
    played.key("Esc");
    assert!(played.quit);
}

#[test]
fn nobody_signed_in_sees_what_is_here_and_is_told_to_sign_in() {
    let mut played = Played { signed_out: true, holdings: holdings(), ..Default::default() }.open();
    assert!(played.screen.contains("Sign in to send, and to receive what waits for you."), "{}", played.screen);
    let screen = played.key("h").to_string();
    assert!(screen.contains("wrapped #12") && screen.contains("home: chain bbbbbbbb…, token 3"), "{screen}");
}

#[test]
fn send_is_a_form_and_one_press_and_then_shows_the_transfer_on_its_way() {
    let mut played = Played::default().open();
    let screen = played.key("s").to_string();
    assert!(screen.contains("Send to another chain"), "{screen}");
    assert!(screen.contains("Proof kept for (days)   7"), "the days are offered, with a number already there: {screen}");
    assert!(screen.contains("The amount is locked here. The receiver gets the same amount wrapped on the other chain"), "{screen}");
    assert!(played.hint.starts_with("Tab the next field"), "{}", played.hint);
    played.keys("cfe");
    played.key("Tab");
    played.keys("10");
    played.key("Tab");
    played.keys(&there());
    played.key("Tab");
    played.keys("bob");
    let screen = played.key("Enter").to_string();
    assert_eq!(played.asked(), vec![said("send", &format!("cfe|10|{}|bob|7", there()))]);
    // Screen 2, with the transfer selected and its three steps.
    assert!(screen.contains("On its way"), "{screen}");
    assert!(screen.contains("▸ 10.00 CFE to bob on chain bbbbbbbb…   number 0"), "{screen}");
    let steps: Vec<String> = screen.lines().filter(|line| line.trim_start().starts_with('(')).map(|line| line.split_whitespace().collect::<Vec<_>>().join(" ")).collect();
    assert_eq!(steps, ["(1) Locked here done", "(2) Waiting for the block to be final not yet", "(3) Received on chain bbbbbbbb… not yet"]);
    assert!(screen.contains("Anyone can complete step 3, at any time, on that chain's bridge:"), "{screen}");
    assert!(screen.contains(&format!("/receive?from={}&n=0", here())), "the link is shown from the start: {screen}");
    assert!(screen.contains("10.00 CFE is locked here. bob receives 10.00 wrapped CFE on chain bbbbbbbb…"), "{screen}");
}

#[test]
fn a_refused_send_is_shown_in_the_plugins_words_and_the_form_stays() {
    let mut played = Played { refuse: Some("a wrapped token can be sent only to its home chain".to_string()), ..Default::default() }.open();
    played.key("s");
    played.keys("12");
    let screen = played.key("Enter").to_string();
    assert!(screen.contains("a wrapped token can be sent only to its home chain"), "{screen}");
    assert!(screen.contains("Send to another chain") && screen.contains("Token                   12"), "what was typed is still there: {screen}");
    // The days must be a number: said before the plugin is asked.
    played.asked();
    for _ in 0..4 {
        played.key("Tab");
    }
    played.keys("x");
    let screen = played.key("Enter").to_string();
    assert!(screen.contains("a proof is kept 1 to 30 days"), "{screen}");
    assert!(played.asked().is_empty());
    // A refusal of the chain, as the plugin hands it on.
    played.key("Backspace");
    played.refuse = Some("chain: insufficient balance".to_string());
    assert!(played.key("Enter").contains("  insufficient balance"), "{}", played.screen);
}

#[test]
fn on_its_way_says_how_far_each_transfer_is() {
    let mut unknown = progress(3, state::UNKNOWN, 0);
    unknown.problem = "no such app: relay".to_string();
    let mut home = progress(4, state::READY, 0);
    home.locked = false;
    home.token_name = "wrapped #12".to_string();
    let sent = vec![progress(0, state::WAITING, 4242), progress(1, state::READY, 0), progress(2, state::RECEIVED, 0), unknown, home];
    let mut played = Played { sent, ..Default::default() }.open();
    let steps = |screen: &str| -> Vec<String> { screen.lines().filter(|line| line.trim_start().starts_with('(')).map(|line| line.split_whitespace().collect::<Vec<_>>().join(" ")).collect() };
    let screen = played.key("o").to_string();
    assert_eq!(steps(&screen)[1..], ["(2) Waiting for the block to be final ready at block 4242", "(3) Received on chain bbbbbbbb… not yet"]);
    let screen = played.key("Down").to_string();
    assert_eq!(steps(&screen)[1..], ["(2) Waiting for the block to be final ready", "(3) Received on chain bbbbbbbb… not yet"]);
    let screen = played.key("Down").to_string();
    assert_eq!(steps(&screen)[1..], ["(2) Waiting for the block to be final done", "(3) Received on chain bbbbbbbb… done"]);
    let screen = played.key("Down").to_string();
    assert_eq!(steps(&screen)[1..], ["(2) Waiting for the block to be final not known", "(3) Received on chain bbbbbbbb… not known"]);
    assert!(screen.contains("How far it is is asked of the relay app, which could not be asked: no such app: relay"), "{screen}");
    assert!(screen.contains(&format!("/receive?from={}&n=3", here())), "the link is shown all the same: {screen}");
    let screen = played.key("Down").to_string();
    assert_eq!(steps(&screen)[0], "(1) Wrapped token on its way home from here done");
    assert!(played.asked().is_empty(), "looking asks nothing but the reads");
    played.key("Esc");
    assert!(played.screen.contains("s   Send to another chain"));
}

#[test]
fn waiting_for_you_lists_what_can_be_received_and_receive_is_one_press() {
    let rows = vec![waiting(0, state::READY, "10.00", "bob"), waiting(1, state::WAITING, "3.50", "bob"), waiting(2, state::READY, "7.00", "carol")];
    let received = api::Received { transactions: 2, delivered: true, taken: true, text: "Received: 10.00 wrapped #12 is in your balance.".to_string(), ..Default::default() };
    let mut played = Played { waiting: rows, received, ..Default::default() }.open();
    let screen = played.key("w").to_string();
    assert!(screen.contains("Waiting for you"), "{screen}");
    assert!(screen.contains("▸ 10.00 wrapped #12 from chain bbbbbbbb…   number 0   ready   Enter receive"), "{screen}");
    assert!(screen.contains("  3.50 wrapped #12 from chain bbbbbbbb…   number 1   final at block 4242"), "{screen}");
    assert!(screen.contains("  7.00 wrapped #12 for carol from chain bbbbbbbb…   number 2   ready   Enter receive it for its receiver"), "{screen}");
    assert!(screen.contains("Received, not yet in your balance\n  Nothing."), "{screen}");
    let screen = played.key("Enter").to_string();
    assert_eq!(played.asked(), vec![said("receive", &format!("{}|0", there()))]);
    assert!(screen.contains("Received: 10.00 wrapped #12 is in your balance."), "{screen}");
    assert!(!screen.contains("number 0"), "it no longer waits: {screen}");
}

#[test]
fn a_refused_receive_is_shown_in_the_plugins_words() {
    let mut played = Played {
        waiting: vec![waiting(1, state::WAITING, "3.50", "bob")],
        refuse: Some("this transfer is waiting for its block to be final on chain bbbbbbbb…: it can be received from block 4242 there".to_string()),
        ..Default::default()
    }
    .open();
    played.key("w");
    let screen = played.key("Enter").to_string();
    assert!(screen.contains("this transfer is waiting for its block to be final on chain bbbbbbbb…: it can be received from block 4242 there"), "{screen}");
    assert!(screen.contains("number 1"), "it still waits: {screen}");
}

#[test]
fn receive_is_one_press_and_what_a_failed_second_transaction_left_is_taken_into_the_balance() {
    // A token that has no wrapped form here yet: the same row, the same
    // key, and nothing said of transactions.
    let mut first = waiting(0, state::READY, "10.00", "bob");
    first.token = 0;
    first.token_name = "wrapped token".to_string();
    let received = api::Received {
        transactions: 1,
        delivered: true,
        taken: false,
        problem: "the receiver rejects this token".to_string(),
        text: "Received, not yet in your balance: 10.00 wrapped token. Taking it into your balance was refused: the receiver rejects this token.".to_string(),
        ..Default::default()
    };
    let mut played = Played { waiting: vec![first], received, leaves: Some(deposit()), ..Default::default() }.open();
    let screen = played.key("w").to_string();
    assert!(screen.contains("▸ 10.00 wrapped token from chain bbbbbbbb…   number 0   ready   Enter receive"), "{screen}");
    assert!(!screen.to_lowercase().contains("first") && !screen.contains("step") && !screen.contains("transaction"), "how many transactions a press is is not the person's business: {screen}");
    // One press. Its second transaction was refused: the amount is in the deposit.
    let screen = played.key("Enter").to_string();
    assert_eq!(played.asked(), vec![said("receive", &format!("{}|0", there()))]);
    assert!(screen.contains("Received, not yet in your balance\n▸ 10.00 wrapped #12   Enter take into balance"), "{screen}");
    // (The sentence is longer than the screen is wide: it is broken between words.)
    let words = screen.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(words.contains("Received, not yet in your balance: 10.00 wrapped token. Taking it into your balance was refused: the receiver rejects this token."), "{screen}");
    // "Take into balance" finishes it.
    let screen = played.key("Enter").to_string();
    assert_eq!(played.asked(), vec![said("take", "12")]);
    assert!(screen.contains("10.00 wrapped #12 is in your balance."), "{screen}");
    assert!(screen.contains("Received, not yet in your balance\n  Nothing."), "{screen}");
}

#[test]
fn a_transfer_is_opened_by_its_link_and_forgotten() {
    let mut played = Played { found: Some(waiting(5, state::READY, "10.00", "bob")), ..Default::default() }.open();
    played.key("w");
    let screen = played.key("l").to_string();
    assert!(screen.contains("Open a transfer by its link") && screen.contains("From chain") && screen.contains("Number"), "{screen}");
    played.keys(&there());
    played.key("Tab");
    played.keys("x");
    assert!(played.key("Enter").contains("a transfer's number is digits"), "{}", played.screen);
    played.key("Backspace");
    played.keys("5");
    let screen = played.key("Enter").to_string();
    assert_eq!(played.asked(), vec![said("add_link", &format!("{}|5", there()))]);
    assert!(screen.contains("▸ 10.00 wrapped #12 from chain bbbbbbbb…   number 5   ready   Enter receive"), "{screen}");
    let screen = played.key("f").to_string();
    assert_eq!(played.asked(), vec![said("forget_link", &format!("{}|5", there()))]);
    assert!(screen.contains("Transfer number 5 from chain bbbbbbbb… is no longer shown here. It can still be received by its link."), "{screen}");

    // A link the sending chain knows nothing of: the plugin's words.
    played.found = None;
    played.key("l");
    played.keys(&there());
    played.key("Tab");
    played.keys("9");
    assert!(played.key("Enter").contains("chain bbbbbbbb… has sent no transfer number 9 to this chain"), "{}", played.screen);
}

#[test]
fn a_link_is_shown_to_somebody_who_is_not_signed_in() {
    let mut found = waiting(5, state::READY, "10.00", "bob");
    found.mine = false;
    found.kept = false;
    let mut played = Played { signed_out: true, found: Some(found), ..Default::default() }.open();
    played.key("w");
    played.key("l");
    played.keys(&there());
    played.key("Tab");
    played.keys("5");
    let screen = played.key("Enter").to_string();
    assert_eq!(played.asked(), vec![said("add_link", &format!("{}|5", there())), said("transfer", &format!("{}|5", there()))]);
    assert!(screen.contains("10.00 wrapped #12 for bob from chain bbbbbbbb…   number 5   ready"), "{screen}");
    assert!(screen.contains("Sign in to receive it."), "{screen}");
}

#[test]
fn wrapped_tokens_and_what_is_locked_are_shown_and_a_wrapped_token_is_sent_back_from_there() {
    let mut played = Played { holdings: holdings(), ..Default::default() }.open();
    let screen = played.key("h").to_string();
    assert!(screen.contains("Wrapped tokens here"), "{screen}");
    let lines: Vec<String> = screen.lines().map(|line| line.split_whitespace().collect::<Vec<_>>().join(" ")).collect();
    assert!(lines.contains(&"▸ wrapped #12 home: chain bbbbbbbb…, token 3 b send back".to_string()), "{screen}");
    assert!(lines.contains(&"wrapped TEA home: chain cccccccc…, token 1 b send back".to_string()), "{screen}");
    assert!(screen.contains("Locked here for other chains"), "{screen}");
    assert!(lines.contains(&"CFE chain bbbbbbbb… 1240.00".to_string()), "{screen}");
    // Send back: the form, with the token and its home chain filled in.
    played.key("Down");
    let screen = played.key("b").to_string();
    assert!(screen.contains("Send to another chain"), "{screen}");
    assert!(screen.contains("Token                   8"), "{screen}");
    assert!(screen.contains(&format!("To chain                {}", "cc".repeat(32))), "{screen}");
    played.keys("2");
    played.key("Tab");
    played.key("Tab");
    played.keys("carol");
    played.key("Enter");
    assert_eq!(played.asked(), vec![said("send", &format!("8|2|{}|carol|7", "cc".repeat(32)))]);
}

#[test]
fn the_view_reads_again_when_the_plugin_says_something_changed() {
    let mut played = Played::default().open();
    played.key("w");
    assert!(played.screen.contains("No transfer you were given is waiting."), "{}", played.screen);
    played.waiting.push(waiting(0, state::READY, "10.00", "bob"));
    client::request(view, PLUGIN, 0, "transfers_changed", psio::to_pssz(&()));
    played.serve();
    assert!(played.screen.contains("number 0   ready"), "{}", played.screen);
}

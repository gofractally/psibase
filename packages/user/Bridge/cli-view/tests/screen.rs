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
    /// Delivered here for the account; none: the plugin cannot list them.
    delivered: Option<Vec<api::Delivered>>,
    held: Vec<api::HeldTransfer>,
    /// What `receive` fails with: relay's sentence. None: delivered already.
    cannot_carry: Option<String>,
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
            "delivered" => match (&self.delivered, self.signed_out) {
                (_, true) => refused(NOT_SIGNED_IN),
                (None, _) => refused(CANNOT_LIST),
                (Some(rows), _) => (OK, psio::to_pssz(rows)),
            },
            "held" => own(self.signed_out, psio::to_pssz(&self.held)),
            "try_again" => {
                let a: args::try_again = psio::from_pssz(&envelope.body).unwrap();
                self.asked.push(("try_again".to_string(), format!("{}|{}", a.from_chain, a.seq)));
                match &self.refuse {
                    Some(why) => refused(why),
                    None => {
                        self.held.retain(|row| !(row.from_chain == a.from_chain && row.seq == a.seq));
                        self.deposits.push(deposit());
                        (OK, psio::to_pssz(&api::Received { text: "It is no longer held. What arrived for you shows under “Received, not yet in your balance”.".to_string(), ..Default::default() }))
                    }
                }
            }
            "send" => {
                let a: args::send = psio::from_pssz(&envelope.body).unwrap();
                self.asked.push(("send".to_string(), format!("{}|{}|{}|{}|{}", a.token, a.amount, a.to_chain, a.receiver, a.days)));
                match &self.refuse {
                    Some(why) => refused(why),
                    None => {
                        let seq = self.sent.len() as u64;
                        let link = format!("/receive?from={}&n={seq}", here());
                        self.sent.push(progress(seq, state::SENT));
                        (OK, psio::to_pssz(&api::SendReceipt { id: "f00d".to_string(), block: 12, seq: Some(seq), link, text: "10.00 CFE is locked here. bob receives 10.00 wrapped CFE on chain bbbbbbbb…, which can be sent back at any time. It is on its way, as number 0.".to_string() }))
                    }
                }
            }
            "receive" => {
                let a: args::receive = psio::from_pssz(&envelope.body).unwrap();
                self.asked.push(("receive".to_string(), format!("{}|{}", a.from_chain, a.seq)));
                let was_delivered = self.delivered.iter().flatten().any(|row| row.from_chain == a.from_chain && row.seq == a.seq);
                match &self.cannot_carry {
                    Some(why) if !was_delivered => refused(why),
                    _ if was_delivered => {
                        self.delivered.as_mut().unwrap().retain(|row| !(row.from_chain == a.from_chain && row.seq == a.seq));
                        (OK, psio::to_pssz(&api::Received { text: "Received: 10.00 wrapped #12 is in your balance. 2 other transfers that were waiting were received first: the inbox was full.".to_string(), taken: true, drained: 2 }))
                    }
                    _ => {
                        self.waiting.retain(|row| !(row.from_chain == a.from_chain && row.seq == a.seq));
                        (OK, psio::to_pssz(&api::Received { text: "Received here. What arrived for you shows under “Received, not yet in your balance”: take it into your balance there.".to_string(), ..Default::default() }))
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
                    (false, None) => refused("a chain is named by its id: 64 hex digits"),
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

fn progress(seq: u64, state: &str) -> api::Progress {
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
        problem: String::new(),
        link: format!("/receive?from={}&n={seq}", here()),
    }
}

/// A transfer the person was given: what they entered, and whether it is here.
fn waiting(seq: u64, state: &str) -> api::Waiting {
    api::Waiting { from_chain: there(), seq, state: state.to_string(), problem: String::new(), kept: true }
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

const CANNOT_LIST: &str = "What was delivered here and waits to be received cannot be listed yet: the relay app's page does not say. A transfer is received by its chain and its number.";

fn delivered(seq: u64, would: &str, why: &str) -> api::Delivered {
    api::Delivered {
        from_chain: there(),
        seq,
        token: 12,
        token_name: "wrapped #12".to_string(),
        amount: "10.00".to_string(),
        units: 1000,
        receiver: "bob".to_string(),
        would: would.to_string(),
        reason: if why.is_empty() { 0 } else { 35 },
        why: why.to_string(),
    }
}

fn held_row(seq: u64) -> api::HeldTransfer {
    api::HeldTransfer { from_chain: there(), seq, token: 7, token_name: "CFE".to_string(), amount: "4.00".to_string(), units: 400, receiver: "bob".to_string(), reason: 35, why: "the token's issuer has frozen it".to_string() }
}

/// Relay's sentence, as its plugin gives it.
const CANNOT_CARRY: &str = "This page cannot carry a message yet: its proof is on the other chain, which a page cannot ask. The carrier program can: carry https://node.chain-b.example <the address of this network> --as bob --channel c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0 --once";

/// The screen's words with every run of spaces and line breaks as one space.
fn words(screen: &str) -> String {
    screen.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn steps(screen: &str) -> Vec<String> {
    screen.lines().filter(|line| line.trim_start().starts_with('(')).map(words).collect()
}

#[test]
fn it_opens_on_the_menu_when_nothing_arrived_with_received_first() {
    let mut played = Played { sent: vec![progress(0, state::SENT)], waiting: vec![waiting(0, state::NOT_RECEIVED)], holdings: holdings(), ..Default::default() }.open();
    let screen = played.screen.clone();
    let entries: Vec<String> = screen.lines().filter(|line| line.starts_with("  ") && line.chars().nth(3) == Some(' ') && line.chars().nth(2).is_some_and(|c| c.is_ascii_lowercase())).map(words).collect();
    assert_eq!(
        entries,
        [
            "w Received, not yet in your balance 1 you were given",
            "s Send to another chain",
            "o On its way 1 transfer you sent",
            "h Wrapped tokens here, and what is locked here 2 wrapped tokens",
        ],
        "{screen}"
    );
    assert!(played.hint.starts_with("w received and waiting"), "{}", played.hint);
    played.key("Esc");
    assert!(played.quit);
}

#[test]
fn it_opens_on_what_was_received_when_something_is_in_a_deposit() {
    let mut played = Played { deposits: vec![deposit()], waiting: vec![waiting(3, state::NOT_RECEIVED)], holdings: holdings(), ..Default::default() }.open();
    let screen = played.screen.clone();
    assert!(screen.starts_with("Received, not yet in your balance\n▸ 10.00 wrapped #12   Enter take into balance"), "{screen}");
    assert!(screen.contains("Waiting for you: not delivered here yet\n  from chain bbbbbbbb…   number 3   Not received here yet."), "the transfers given are below it: {screen}");
    assert!(played.hint.starts_with("↑↓ a row   Enter take into balance"), "{}", played.hint);
    // One press takes it: one call of the plugin's `take`.
    let screen = played.key("Enter").to_string();
    assert_eq!(played.asked(), vec![said("take", "12")]);
    assert!(screen.contains("10.00 wrapped #12 is in your balance."), "{screen}");
    assert!(screen.contains("Received, not yet in your balance\n  Nothing."), "{screen}");
    // Esc goes to the menu, where it is the first entry.
    let screen = played.key("Esc").to_string();
    assert!(screen.contains("w   Received, not yet in your balance   1 you were given"), "{screen}");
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
    // On its way, with the transfer selected: two honest lines, and that it waits for a carrier.
    assert!(screen.contains("On its way"), "{screen}");
    assert!(screen.contains("▸ 10.00 CFE to bob on chain bbbbbbbb…   number 0"), "{screen}");
    assert_eq!(steps(&screen), ["(1) Locked here done", "(2) Received on chain bbbbbbbb… not known here"]);
    assert!(screen.contains("Sent. It arrives when somebody carries it."), "{screen}");
    assert!(screen.contains(&format!("/receive?from={}&n=0", here())), "the link is shown from the start: {screen}");
    assert!(screen.contains("10.00 CFE is locked here. bob receives 10.00 wrapped CFE on chain bbbbbbbb…"), "{screen}");
    for never in ["ready", "final", "Waiting for the block"] {
        assert!(!screen.contains(never), "nothing of the other chain is guessed ({never}): {screen}");
    }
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
fn on_its_way_says_what_this_chain_knows_of_each_transfer() {
    let mut unknown = progress(2, state::UNKNOWN);
    unknown.problem = "no such app: relay".to_string();
    let mut home = progress(3, state::SENT);
    home.locked = false;
    home.token_name = "wrapped #12".to_string();
    let sent = vec![progress(0, state::SENT), progress(1, state::NOT_SENT), unknown, home];
    let mut played = Played { sent, ..Default::default() }.open();
    let screen = played.key("o").to_string();
    assert_eq!(steps(&screen), ["(1) Locked here done", "(2) Received on chain bbbbbbbb… not known here"]);
    assert!(screen.contains("Sent. It arrives when somebody carries it."), "{screen}");
    let screen = played.key("Down").to_string();
    assert_eq!(steps(&screen), ["(1) Locked here not known", "(2) Received on chain bbbbbbbb… not known here"]);
    assert!(screen.contains("The relay app does not know this transfer yet."), "{screen}");
    let screen = played.key("Down").to_string();
    assert!(screen.contains("Whether it was sent is asked of the relay app, which could not say: no such app: relay"), "{screen}");
    assert!(screen.contains(&format!("/receive?from={}&n=2", here())), "the link is shown all the same: {screen}");
    let screen = played.key("Down").to_string();
    assert_eq!(steps(&screen)[0], "(1) Wrapped token on its way home from here done");
    assert!(played.asked().is_empty(), "looking asks nothing but the reads");
    played.key("Esc");
    assert!(played.screen.contains("s   Send to another chain"));
}

#[test]
fn a_transfer_not_received_shows_only_what_was_entered_and_enter_shows_relays_sentence_and_command() {
    let mut played = Played { waiting: vec![waiting(0, state::NOT_RECEIVED), waiting(1, state::RECEIVED)], cannot_carry: Some(CANNOT_CARRY.to_string()), ..Default::default() }.open();
    let screen = played.key("w").to_string();
    assert!(screen.starts_with("Received, not yet in your balance\n  Nothing."), "{screen}");
    // The chain and the number the person entered, and whether it is here: no amount, token or receiver.
    assert!(screen.contains("Waiting for you: not delivered here yet\n▸ from chain bbbbbbbb…   number 0   Not received here yet.\n  from chain bbbbbbbb…   number 1   Received."), "{screen}");
    assert!(screen.contains("A page does not carry a transfer yet: its proof is on the other chain, which a page cannot ask."), "{screen}");
    for never in ["ready", "final", "wrapped", "for bob", "10.00"] {
        assert!(!screen.contains(never), "nothing of the other chain is shown ({never}): {screen}");
    }
    // Enter: relay's sentence, word for word, with its command to copy.
    let screen = played.key("Enter").to_string();
    assert_eq!(played.asked(), vec![said("receive", &format!("{}|0", there()))]);
    let (sentence, command) = CANNOT_CARRY.split_once("The carrier program can: ").unwrap();
    assert!(words(&screen).contains(&format!("{sentence}The carrier program can:")), "{screen}");
    // THE COMMAND BY ITSELF, from the first column, with nothing of the
    // view's in it: where the screen is narrower than the command, the
    // next row continues at the letter where the row ended.
    let rows: Vec<&str> = screen.lines().collect();
    let first = rows.iter().position(|row| row.starts_with("carry https://")).unwrap_or_else(|| panic!("the command starts a row: {screen}"));
    let shown: String = rows[first..].iter().take_while(|row| !row.is_empty()).copied().collect();
    assert_eq!(shown.replace(' ', ""), command.replace(' ', ""), "{screen}");
    assert!(rows[first..].iter().take_while(|row| !row.is_empty()).all(|row| !row.starts_with(' ') || command.contains(row.trim_end())), "no indent of the view's: {screen}");
    assert!(screen.contains("number 0   Not received here yet."), "it still waits: {screen}");
}

#[test]
fn a_transfer_delivered_already_leaves_the_list_and_what_arrived_is_taken_in_one_press() {
    let mut played = Played { waiting: vec![waiting(1, state::RECEIVED)], ..Default::default() }.open();
    played.key("w");
    // Somebody carried it: its amount is in the deposit.
    played.deposits.push(deposit());
    let screen = played.key("r").to_string();
    assert!(screen.contains("▸ 10.00 wrapped #12   Enter take into balance"), "{screen}");
    // Enter on the transfer: it is here.
    played.key("Down");
    let screen = played.key("Enter").to_string();
    assert_eq!(played.asked(), vec![said("receive", &format!("{}|1", there()))]);
    assert!(words(&screen).contains("Received here. What arrived for you shows under “Received, not yet in your balance”: take it into your balance there."), "{screen}");
    assert!(!screen.contains("number 1"), "it no longer waits: {screen}");
    // The take.
    let screen = played.key("Enter").to_string();
    assert_eq!(played.asked(), vec![said("take", "12")]);
    assert!(screen.contains("10.00 wrapped #12 is in your balance."), "{screen}");
    // A take the chain refuses, in its words.
    played.deposits.push(deposit());
    played.key("r");
    played.refuse = Some("chain: the receiver rejects this token".to_string());
    let screen = played.key("Enter").to_string();
    assert!(screen.contains("  the receiver rejects this token"), "{screen}");
    assert!(screen.contains("▸ 10.00 wrapped #12   Enter take into balance"), "it is still in the deposit: {screen}");
}

#[test]
fn a_transfer_is_opened_by_its_link_and_forgotten() {
    let mut played = Played { found: Some(waiting(5, state::NOT_RECEIVED)), ..Default::default() }.open();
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
    assert!(screen.contains("▸ from chain bbbbbbbb…   number 5   Not received here yet."), "{screen}");
    let screen = played.key("f").to_string();
    assert_eq!(played.asked(), vec![said("forget_link", &format!("{}|5", there()))]);
    assert!(screen.contains("Transfer number 5 from chain bbbbbbbb… is no longer shown here. It can still be received by its link."), "{screen}");

    // What is not a chain's id: the plugin's words.
    played.found = None;
    played.key("l");
    played.keys("bbbb");
    played.key("Tab");
    played.keys("9");
    assert!(played.key("Enter").contains("a chain is named by its id: 64 hex digits"), "{}", played.screen);
}

#[test]
fn a_link_is_shown_to_somebody_who_is_not_signed_in() {
    let mut found = waiting(5, state::RECEIVED);
    found.kept = false;
    let mut played = Played { signed_out: true, found: Some(found), ..Default::default() }.open();
    played.key("w");
    played.key("l");
    played.keys(&there());
    played.key("Tab");
    played.keys("5");
    let screen = played.key("Enter").to_string();
    assert_eq!(played.asked(), vec![said("add_link", &format!("{}|5", there())), said("transfer", &format!("{}|5", there()))]);
    assert!(screen.contains("from chain bbbbbbbb…   number 5   Received."), "{screen}");
    assert!(screen.contains("Sign in to keep it in this list."), "{screen}");
}

#[test]
fn wrapped_tokens_and_what_is_locked_are_shown_and_a_wrapped_token_is_sent_back_from_there() {
    let mut played = Played { holdings: holdings(), ..Default::default() }.open();
    let screen = played.key("h").to_string();
    assert!(screen.contains("Wrapped tokens here"), "{screen}");
    let lines: Vec<String> = screen.lines().map(words).collect();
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
    played.deposits.push(deposit());
    client::request(view, PLUGIN, 0, "transfers_changed", psio::to_pssz(&()));
    played.serve();
    assert!(played.screen.contains("▸ 10.00 wrapped #12   Enter take into balance"), "{}", played.screen);
}

#[test]
fn the_receiving_screen_is_three_lists_and_then_the_links_and_each_row_has_its_one_press() {
    let rows = vec![delivered(4, "applied", ""), delivered(5, "held", "the token's issuer has frozen it")];
    let mut played = Played { deposits: vec![deposit()], delivered: Some(rows), held: vec![held_row(2)], waiting: vec![waiting(9, state::NOT_RECEIVED)], cannot_carry: Some(CANNOT_CARRY.to_string()), ..Default::default() }.open();
    // It opens on this screen: something is here for the account.
    let screen = played.screen.clone();
    let heads: Vec<&str> = screen.lines().filter(|line| !line.is_empty() && !line.starts_with(' ') && !line.starts_with('▸')).collect();
    assert_eq!(heads, ["Received, not yet in your balance", "Waiting for you: delivered", "Held", "Waiting for you: not delivered here yet"], "{screen}");
    assert!(screen.contains("▸ 10.00 wrapped #12   Enter take into balance"), "{screen}");
    assert!(screen.contains("  10.00 wrapped #12 from chain bbbbbbbb…   number 4   Enter receive\n"), "{screen}");
    assert!(screen.contains("  10.00 wrapped #12 from chain bbbbbbbb…   number 5   Enter receive (it will be held: the token's issuer has frozen it)"), "{screen}");
    assert!(screen.contains("  4.00 CFE from chain bbbbbbbb…   number 2   the token's issuer has frozen it   Enter try again"), "{screen}");
    assert!(screen.contains("  from chain bbbbbbbb…   number 9   Not received here yet."), "{screen}");
    assert!(!screen.contains("transaction") && !screen.to_lowercase().contains("first"), "how many transactions a press is is not said: {screen}");

    // RECEIVE: one press on a delivered row; what the plugin says is shown, the drain's line with it.
    played.key("Down");
    let screen = played.key("Enter").to_string();
    assert_eq!(played.asked(), vec![said("receive", &format!("{}|4", there()))]);
    assert!(words(&screen).contains("Received: 10.00 wrapped #12 is in your balance. 2 other transfers that were waiting were received first: the inbox was full."), "{screen}");
    assert!(!screen.contains("number 4"), "it no longer waits: {screen}");

    // TRY AGAIN: one press on a held row.
    played.key("Down");
    assert!(played.screen.contains("▸ 4.00 CFE from chain bbbbbbbb…   number 2"), "{}", played.screen);
    let screen = played.key("Enter").to_string();
    assert_eq!(played.asked(), vec![said("try_again", &format!("{}|2", there()))]);
    assert!(words(&screen).contains("It is no longer held. What arrived for you shows under “Received, not yet in your balance”."), "{screen}");
    assert!(!screen.contains("\nHeld\n"), "nothing is held any more: {screen}");
    // A held one that stays held: the plugin's words.
    played.held.push(held_row(3));
    played.key("r");
    played.refuse = Some("chain: the token's issuer has frozen it".to_string());
    played.key("Down");
    assert!(played.screen.contains("▸ 4.00 CFE from chain bbbbbbbb…   number 3"), "{}", played.screen);
    assert!(played.key("Enter").contains("  the token's issuer has frozen it"), "{}", played.screen);

    // THE LINK that is not delivered: relay's sentence, with its command.
    played.refuse = None;
    played.key("Down");
    assert!(played.screen.contains("▸ from chain bbbbbbbb…   number 9"), "{}", played.screen);
    let screen = played.key("Enter").to_string();
    let (sentence, command) = CANNOT_CARRY.split_once("The carrier program can: ").unwrap();
    assert!(words(&screen).contains(&format!("{sentence}The carrier program can:")), "{screen}");
    // (The command is by itself, from the first column, to be copied.)
    assert!(screen.replace(['\n', ' '], "").contains(&command.replace(' ', "")), "{screen}");
}

#[test]
fn where_the_delivered_transfers_cannot_be_listed_the_screen_says_so() {
    let mut played = Played { ..Default::default() }.open();
    let screen = played.key("w").to_string();
    assert!(words(&screen).contains(&format!("Waiting for you: delivered {CANNOT_LIST}")), "{screen}");
    assert!(!screen.contains("\nHeld\n"), "an empty list of held transfers is not shown: {screen}");
}

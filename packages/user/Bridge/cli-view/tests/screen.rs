//! The bridge view without a client: its screen is delivered a size and
//! keys by hand, its app's plugin is played here (what it holds, what it
//! answers, and a record of what it was asked), and the frames it sends
//! are read back as text: what a person sees, and in which colour.

use bridge_cli_view::__dispatcher as view;
use bridge_cli_view::{chain_words, day_of, link_parts};
use bridge_client_api::{self as api, api::args, state};
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::rt::testing as client;
use psibase_client_plugin::term::{Frame, Key};
use psibase_client_plugin::{Connection, Edge, Page, PageInfo};

const PLUGIN: &str = "bridge";

/// The frame's colour numbers for what the view draws a refusal and a
/// success in (`term`'s: light red, green).
const RED: u32 = 10;
const GREEN: u32 = 3;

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

/// The words of the frame drawn in one colour, in reading order.
fn in_colour(frame: &Frame, colour: u32) -> String {
    let mut runs: Vec<_> = frame.runs.iter().filter(|run| run.fg == colour).collect();
    runs.sort_by_key(|run| (run.y, run.x));
    words(
        &runs
            .iter()
            .map(|run| run.text.as_str())
            .collect::<Vec<_>>()
            .join(" "),
    )
}

fn here() -> String {
    "aa".repeat(32)
}
fn third() -> String {
    "cc".repeat(32)
}
fn there() -> String {
    "bb".repeat(32)
}

/// A transfer's body as a link carries it (any text of the alphabet: the
/// view passes it on and reads nothing of it).
const BODY: &str = "AD6qqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqcAAAACAMqaOwAAAADoAwAAAAAAAAAAAAAAOkA-AFjMNI4AAAAAA";

fn link_of(from: &str, seq: u64) -> String {
    format!("/receive?from={from}&n={seq}&body={BODY}")
}

/// The plugin, played.
#[derive(Default)]
struct Played {
    /// Nobody is signed in: the account's own lists are refused.
    signed_out: bool,
    /// The transfers sent, THE WHOLE list as the plugin gives it: the
    /// newest first. It answers them a page at a time.
    sent: Vec<api::Progress>,
    waiting: Vec<api::Waiting>,
    /// What the bridge holds for him, and what is here: THE WHOLE of each
    /// list (the wrapped tokens as the rows of `holdings.wrapped`). The
    /// plugin answers them a page at a time.
    deposits: Vec<api::Deposit>,
    holdings: api::Holdings,
    /// The places in each list at which an answer comes with NO ROW and
    /// says more follow, once for each time the place is named: the
    /// chain looked at tokens with nothing and stopped there. (Place 0:
    /// the first page comes so.)
    deposits_empty_at: Vec<usize>,
    wrapped_empty_at: Vec<usize>,
    /// A page asked for with a cursor (the next rows of a list) is not
    /// answered when it is asked for: its answer is kept, as the list was
    /// then, until `let_go`.
    hold_more: bool,
    /// The answer to this method is kept the same way, until `let_go`.
    hold: Option<&'static str>,
    /// So is the first answer of the read of this number (`loads` counts
    /// them): that read is out until `let_go`.
    hold_load: Option<usize>,
    /// AS THE PLUGIN DOES: before it answers an act that changes what is
    /// listed (a send, a take back, a take, a receive, a cancel, a link
    /// kept or forgotten, an address kept, a network kept), it says that
    /// something changed.
    announce: bool,
    held: Vec<(u64, &'static str, Vec<u8>)>,
    /// What a page asked for with a cursor is refused with, if anything.
    refuse_more: Option<String>,
    /// What `send`, `take_back`, `receive`, `void`, `take` and `add_link`
    /// answer: a refusal, if any.
    refuse: Option<String>,
    /// The label of the token the plugin read the typed text as, where a
    /// test says (else the text itself).
    sent_as: Option<String>,
    /// A send is applied and its number cannot be read yet: the receipt
    /// has none, and no row is kept for the transfer.
    no_number: bool,
    /// A send is applied and this device cannot keep the transfer: the
    /// receipt has its number and its link, and no row is kept for it.
    not_kept: bool,
    /// What `add_link` and `transfer` find for a link.
    found: Option<api::Waiting>,
    /// The networks the view kept with `use_provider`.
    kept: Vec<String>,
    /// What the client's `carry` answers; None: this client has no such request.
    carries: Option<String>,
    /// With it: the client says that the transfer did NOT arrive (it
    /// could not finish it), where it otherwise says that it arrived.
    not_arrived: bool,
    /// `meet` fails: a browser page may not contact a host the person has not listed.
    cannot_meet: bool,
    /// The provider kept for each chain (the relay app's plugin keeps
    /// them; the bridge's passes them on), and what reading one fails with.
    providers: std::collections::BTreeMap<String, String>,
    /// The other chains this device knows, as the plugin gives them (`chains`).
    chains: Vec<api::ChainSeen>,
    refuse_provider: Option<String>,
    /// What `use_provider` is refused with, if anything.
    refuse_use: Option<String>,
    /// (method, its arguments in words), for everything but the reads of a load.
    asked: Vec<(String, String)>,
    /// How many times everything was read.
    loads: usize,
    hint: String,
    quit: bool,
    screen: String,
    red: String,
    green: String,
    cursor: Option<(u16, u16)>,
    /// The last frame as it came: what of it can be pointed at.
    frame: Frame,
}

fn connection<T>(rows: Vec<T>) -> Connection<T> {
    let edges: Vec<Edge<T>> = rows
        .into_iter()
        .enumerate()
        .map(|(i, node)| Edge {
            cursor: format!("C{i}"),
            node,
        })
        .collect();
    Connection {
        page_info: PageInfo::default(),
        edges,
        block: 0,
    }
}

/// ONE PAGE of a list the chain gives by pages, as the plugin answers it:
/// forward only, 100 rows at most, and where more follow the cursor the
/// next page is asked after. A cursor here is a row's place in the list
/// (`C7`: after the row at place 7); the view hands it back as it got it.
/// At a place of `empty_at` the answer has no row and says more follow,
/// as many times as the place is named there, and its cursor (`C7x`,
/// then `C7xx`) goes on from the same place.
fn page_of<T: Clone>(rows: &[T], page: &Page, empty_at: &[usize]) -> Connection<T> {
    let size = page.first.unwrap_or(100).clamp(1, 100) as usize;
    let after = page.after.clone().unwrap_or_default();
    let from = match after.trim_start_matches('C').trim_end_matches('x') {
        "" => 0,
        place => (place.parse::<i64>().unwrap() + 1) as usize,
    };
    // (How many answers with no row this place has given: an `x` for each.)
    let given = after.len() - after.trim_end_matches('x').len();
    if empty_at.iter().filter(|at| **at == from).count() > given {
        return Connection {
            page_info: PageInfo {
                has_next_page: true,
                has_previous_page: from > 0,
                start_cursor: String::new(),
                end_cursor: format!("C{}{}", from as i64 - 1, "x".repeat(given + 1)),
            },
            edges: Vec::new(),
            block: 0,
        };
    }
    let edges: Vec<Edge<T>> = rows
        .iter()
        .enumerate()
        .skip(from)
        .take(size)
        .map(|(i, node)| Edge {
            cursor: format!("C{i}"),
            node: node.clone(),
        })
        .collect();
    Connection {
        page_info: PageInfo {
            has_next_page: from + size < rows.len(),
            has_previous_page: from > 0,
            start_cursor: edges.first().map(|e| e.cursor.clone()).unwrap_or_default(),
            end_cursor: edges.last().map(|e| e.cursor.clone()).unwrap_or_default(),
        },
        edges,
        block: 0,
    }
}

const NOT_SIGNED_IN: &str = "not-signed-in: sign in first";
const SENT_TEXT: &str = "10.00 cfe is locked here. bob receives 10.00 cfe on the other chain, which can be sent back at any time. It is on its way, as number 0, and can be received there for 7 days. Keep the link: it is what the transfer is received with.";
const RECEIVED_TEXT: &str = "Received: 10.00 #12 is in your balance.";
const TAKEN_BACK_TEXT: &str = "Taken back: 10.00 cfe is in your balance again.";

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
                            let frame = psio::from_pssz::<(Frame,)>(&envelope.body).unwrap().0;
                            self.screen = text(&frame);
                            self.red = in_colour(&frame, RED);
                            self.green = in_colour(&frame, GREEN);
                            self.cursor = frame.cursor;
                            self.frame = frame;
                        }
                        "hint" => {
                            self.hint = psio::from_pssz::<(String,)>(&envelope.body).unwrap().0
                        }
                        "quit" => self.quit = true,
                        // THE CLIENT'S OWN REQUESTS. `carry`: the terminal client finishes a transfer on the other
                        // network and says how it went (`self.carries`); a client without it (the browser's
                        // terminal) answers that it has no such request. `identity`: where this client is.
                        "carry" => {
                            let (network, seq, body): (String, u64, String) =
                                psio::from_pssz(&envelope.body).unwrap();
                            self.asked.push((
                                "carry".to_string(),
                                format!("{network}|{seq}|{}", !body.is_empty()),
                            ));
                            match &self.carries {
                                Some(text) => client::reply(
                                    view,
                                    envelope.request,
                                    OK,
                                    psio::to_pssz(&(!self.not_arrived, text.clone())),
                                ),
                                None => client::reply(
                                    view,
                                    envelope.request,
                                    ERROR,
                                    psio::to_pssz(&"no such request: carry".to_string()),
                                ),
                            }
                        }
                        "identity" => client::reply(
                            view,
                            envelope.request,
                            OK,
                            psio::to_pssz(&psibase_client_plugin::term::Identity {
                                user: "alice".to_string(),
                                network: "chain-a.example".to_string(),
                                accounts: vec![],
                            }),
                        ),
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
        let own = |signed_out: bool, body: Vec<u8>| {
            if signed_out {
                (ERROR, psio::to_pssz(&NOT_SIGNED_IN.to_string()))
            } else {
                (OK, body)
            }
        };
        // (A page asked for with a cursor: the next rows of a list.)
        let mut further = false;
        // (The first call of the read that is to be held back.)
        let mut held_load = false;
        let (method, body) = match envelope.method.as_str() {
            // The two lists of the chain, a page at a time. A page asked
            // with a cursor is written down (it is no read of a load);
            // what is locked comes with the first page only.
            "holdings" => {
                let a: args::holdings = psio::from_pssz(&envelope.body).unwrap();
                let later = match &a.page.after {
                    Some(after) => {
                        self.asked
                            .push(("holdings".to_string(), format!("after {after}")));
                        true
                    }
                    None => {
                        self.loads += 1;
                        false
                    }
                };
                further = later;
                held_load = !later && self.hold_load == Some(self.loads);
                let rows: Vec<api::WrappedToken> = self
                    .holdings
                    .wrapped
                    .edges
                    .iter()
                    .map(|edge| edge.node.clone())
                    .collect();
                match (&self.refuse_more, later) {
                    (Some(why), true) => refused(why),
                    _ => (
                        OK,
                        psio::to_pssz(&api::Holdings {
                            wrapped: page_of(&rows, &a.page, &self.wrapped_empty_at),
                            locked: match later {
                                true => Vec::new(),
                                false => self.holdings.locked.clone(),
                            },
                        }),
                    ),
                }
            }
            // (The page that was asked for, of either list of transfers:
            // the view lists the first rows of each, not all of them, and
            // the answer says whether more follow. Of those sent a page
            // asked with a cursor, the older ones, is written down.)
            "sent" => {
                let a: args::sent = psio::from_pssz(&envelope.body).unwrap();
                if let Some(after) = &a.page.after {
                    self.asked
                        .push(("sent".to_string(), format!("after {after}")));
                    further = true;
                }
                match (&self.refuse_more, further) {
                    (Some(why), true) => refused(why),
                    _ => own(
                        self.signed_out,
                        psio::to_pssz(&page_of(&self.sent, &a.page, &[])),
                    ),
                }
            }
            "waiting" => {
                let a: args::waiting = psio::from_pssz(&envelope.body).unwrap();
                own(
                    self.signed_out,
                    psio::to_pssz(&page_of(&self.waiting, &a.page, &[])),
                )
            }
            "deposits" => {
                let a: args::deposits = psio::from_pssz(&envelope.body).unwrap();
                if let Some(after) = &a.page.after {
                    self.asked
                        .push(("deposits".to_string(), format!("after {after}")));
                    further = true;
                }
                match (&self.refuse_more, further) {
                    (Some(why), true) => refused(why),
                    _ => own(
                        self.signed_out,
                        psio::to_pssz(&page_of(&self.deposits, &a.page, &self.deposits_empty_at)),
                    ),
                }
            }
            // `send_to`: to a network kept on this device (chain-b.example is, and any the view kept with
            // `use_provider`); another is refused as not seen yet. AS THE PLUGIN KEEPS WHAT WAS SENT: a
            // transfer's number counts those to ITS network, from 0 (chain-b.example is one chain, any other
            // network here another), and the newest stands first.
            "send_to" => {
                let a: args::send_to = psio::from_pssz(&envelope.body).unwrap();
                self.asked.push((
                    "send_to".to_string(),
                    format!("{}|{}|{}|{}", a.token, a.amount, a.to, a.days),
                ));
                let network =
                    a.to.split_once('@')
                        .map(|(_, network)| network.trim().to_string())
                        .unwrap_or_default();
                match &self.refuse {
                    Some(why) => refused(why),
                    None if !network.is_empty() && network != "chain-b.example" && !self.kept.contains(&network) => refused(&format!("not-met: You have not sent to {network} before. Look at it first (meet {network}), then send.")),
                    None => {
                        let to_chain = match network.as_str() {
                            "" | "chain-b.example" => there(),
                            _ => third(),
                        };
                        let token_name = self.sent_as.clone().unwrap_or_else(|| a.token.trim().to_lowercase());
                        let receipt = api::SendReceipt { id: "f00d".to_string(), block: 12, seq: None, link: String::new(), text: SENT_TEXT.to_string(), token_name, to_chain: to_chain.clone() };
                        if self.no_number {
                            (OK, psio::to_pssz(&receipt))
                        } else {
                            let seq = self.sent.iter().filter(|row| row.to_chain == to_chain).count() as u64;
                            if !self.not_kept {
                                self.sent.insert(0, api::Progress { to_chain, ..progress(seq, state::SENT) });
                            }
                            (OK, psio::to_pssz(&api::SendReceipt { seq: Some(seq), link: link_of(&here(), seq), ..receipt }))
                        }
                    }
                }
            }
            "meet" => {
                let a: args::meet = psio::from_pssz(&envelope.body).unwrap();
                self.asked.push(("meet".to_string(), a.network.clone()));
                match self.cannot_meet {
                    true => refused(&format!("not-allowed: bridge may not contact relay.{}: it is not on your list of outside hosts", a.network)),
                    false => (OK, psio::to_pssz(&api::ChainSeen { chain: third(), name: "NewNet".to_string(), name_time: 1_797_000_000, provider: a.network, ..Default::default() })),
                }
            }
            "use_provider" => {
                let a: args::use_provider = psio::from_pssz(&envelope.body).unwrap();
                self.asked.push((
                    "use_provider".to_string(),
                    format!("{}|{}", a.provider, a.chain),
                ));
                match &self.refuse_use {
                    Some(why) => refused(why),
                    None => {
                        self.kept.push(a.provider);
                        (OK, Vec::new())
                    }
                }
            }
            "used_providers" => (
                OK,
                psio::to_pssz(&vec![api::UsedProvider {
                    provider: "chain-b.example".to_string(),
                    chain: there(),
                }]),
            ),
            "take_back" => {
                let a: args::take_back = psio::from_pssz(&envelope.body).unwrap();
                self.asked
                    .push(("take_back".to_string(), format!("{}|{}", a.to_chain, a.seq)));
                match &self.refuse {
                    Some(why) => refused(why),
                    None => {
                        for row in self
                            .sent
                            .iter_mut()
                            .filter(|row| row.to_chain == a.to_chain && row.seq == a.seq)
                        {
                            row.state = state::TAKEN_BACK.to_string();
                        }
                        (
                            OK,
                            psio::to_pssz(&api::Receipt {
                                id: "cafe".to_string(),
                                block: 14,
                                text: TAKEN_BACK_TEXT.to_string(),
                            }),
                        )
                    }
                }
            }
            "receive" => {
                let a: args::receive = psio::from_pssz(&envelope.body).unwrap();
                self.asked.push((
                    "receive".to_string(),
                    format!("{}|{}|{}", a.from_chain, a.seq, a.body),
                ));
                match &self.refuse {
                    Some(why) => refused(why),
                    None => {
                        self.waiting
                            .retain(|row| !(row.from_chain == a.from_chain && row.seq == a.seq));
                        (
                            OK,
                            psio::to_pssz(&api::Received {
                                text: RECEIVED_TEXT.to_string(),
                                taken: true,
                            }),
                        )
                    }
                }
            }
            "void" => {
                let a: args::void = psio::from_pssz(&envelope.body).unwrap();
                self.asked
                    .push(("void".to_string(), format!("{}|{}", a.from_chain, a.seq)));
                match &self.refuse {
                    Some(why) => refused(why),
                    None => {
                        for row in self
                            .waiting
                            .iter_mut()
                            .filter(|row| row.from_chain == a.from_chain && row.seq == a.seq)
                        {
                            row.state = state::VOIDED.to_string();
                        }
                        (OK, Vec::new())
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
                        (
                            OK,
                            psio::to_pssz(&api::Receipt {
                                id: "beef".to_string(),
                                block: 13,
                                text: "10.00 #12 is in your balance.".to_string(),
                            }),
                        )
                    }
                }
            }
            "add_link" => {
                let a: args::add_link = psio::from_pssz(&envelope.body).unwrap();
                self.asked.push((
                    "add_link".to_string(),
                    format!("{}|{}|{}", a.from_chain, a.seq, a.body),
                ));
                match (self.signed_out, &self.refuse, &self.found) {
                    (true, _, _) => refused(NOT_SIGNED_IN),
                    (false, Some(why), _) => refused(why),
                    (false, None, None) => refused("a chain is named by its id: 64 hex digits"),
                    (false, None, Some(found)) => {
                        self.waiting.push(found.clone());
                        (OK, psio::to_pssz(found))
                    }
                }
            }
            "transfer" => {
                let a: args::transfer = psio::from_pssz(&envelope.body).unwrap();
                self.asked.push((
                    "transfer".to_string(),
                    format!("{}|{}|{}", a.from_chain, a.seq, a.body),
                ));
                (OK, psio::to_pssz(self.found.as_ref().unwrap()))
            }
            "chains" => own(self.signed_out, psio::to_pssz(&self.chains)),
            "provider" => {
                let a: args::provider = psio::from_pssz(&envelope.body).unwrap();
                self.asked.push(("provider".to_string(), a.chain.clone()));
                match &self.refuse_provider {
                    Some(why) => refused(why),
                    None => (
                        OK,
                        psio::to_pssz(&self.providers.get(&a.chain).cloned().unwrap_or_default()),
                    ),
                }
            }
            "set_provider" => {
                let a: args::set_provider = psio::from_pssz(&envelope.body).unwrap();
                self.asked.push((
                    "set_provider".to_string(),
                    format!("{}|{}", a.chain, a.root),
                ));
                match &self.refuse {
                    Some(why) => refused(why),
                    None => {
                        match a.root.trim().is_empty() {
                            true => self.providers.remove(&a.chain),
                            false => self.providers.insert(a.chain, a.root.trim().to_string()),
                        };
                        (OK, Vec::new())
                    }
                }
            }
            "forget_link" => {
                let a: args::forget_link = psio::from_pssz(&envelope.body).unwrap();
                self.asked.push((
                    "forget_link".to_string(),
                    format!("{}|{}", a.from_chain, a.seq),
                ));
                self.waiting
                    .retain(|row| !(row.from_chain == a.from_chain && row.seq == a.seq));
                (OK, Vec::new())
            }
            other => panic!("the view asked its plugin for {other}"),
        };
        // (The plugin's word goes out before its answer.)
        const ACTS: [&str; 9] = [
            "send_to",
            "take_back",
            "use_provider",
            "take",
            "receive",
            "void",
            "add_link",
            "forget_link",
            "set_provider",
        ];
        if self.announce && method == OK && ACTS.contains(&envelope.method.as_str()) {
            client::request(view, PLUGIN, 0, "transfers_changed", psio::to_pssz(&()));
        }
        if (further && self.hold_more) || held_load || self.hold == Some(envelope.method.as_str()) {
            self.held.push((envelope.request, method, body));
            return;
        }
        client::reply(view, envelope.request, method, body);
    }

    /// The answers that were held back arrive now, in the order they
    /// were asked for; and a page asked for from here on is answered at
    /// once again.
    fn let_go(&mut self) -> &str {
        self.hold_more = false;
        self.hold = None;
        self.hold_load = None;
        for (request, method, body) in std::mem::take(&mut self.held) {
            client::reply(view, request, method, body);
        }
        self.serve();
        &self.screen
    }

    /// As `let_go`, and the read of this number (`loads` counts them) is
    /// held back in its turn: the reads come one at a time.
    fn let_go_until(&mut self, load: usize) -> &str {
        self.hold_more = false;
        self.hold = None;
        self.hold_load = Some(load);
        for (request, method, body) in std::mem::take(&mut self.held) {
            client::reply(view, request, method, body);
        }
        self.serve();
        &self.screen
    }

    /// Opens the view at 120x30. ONCE IN A TEST: the view is one for its
    /// thread, and reads everything only when it is first given a size.
    fn open(self) -> Played {
        self.open_at(120, 30)
    }

    fn open_at(mut self, cols: u16, rows: u16) -> Played {
        client::reset();
        client::login(
            view,
            if self.signed_out { "" } else { "bob" },
            PLUGIN,
            &here(),
        );
        client::request(view, HOST, 0, "resize", psio::to_pssz(&(cols, rows)));
        self.serve();
        self
    }

    /// The client's window changed its size.
    fn resize(&mut self, cols: u16, rows: u16) -> &str {
        client::request(view, HOST, 0, "resize", psio::to_pssz(&(cols, rows)));
        self.serve();
        &self.screen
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

    fn keys(&mut self, text: &str) -> &str {
        for ch in text.chars() {
            self.key(&ch.to_string());
        }
        &self.screen
    }

    fn asked(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.asked)
    }

    /// The row of the screen that has `what`, with its spaces as one.
    #[track_caller]
    fn row_with(&self, what: &str) -> String {
        words(
            self.screen
                .lines()
                .find(|line| line.contains(what))
                .unwrap_or_else(|| panic!("no row has “{what}”:\n{}", self.screen)),
        )
    }

    /// The n-th row below the one that has `what`.
    #[track_caller]
    fn rows_below(&self, what: &str, n: usize) -> String {
        let mut lines = self.screen.lines().skip_while(|line| !line.contains(what));
        lines
            .next()
            .unwrap_or_else(|| panic!("no row has “{what}”:\n{}", self.screen));
        words(lines.nth(n - 1).unwrap_or_default())
    }

    /// The row below the one that has `what`.
    #[track_caller]
    fn row_below(&self, what: &str) -> String {
        let mut lines = self.screen.lines().skip_while(|line| !line.contains(what));
        lines
            .next()
            .unwrap_or_else(|| panic!("no row has “{what}”:\n{}", self.screen));
        words(lines.next().unwrap_or_default())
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
        token_name: "cfe".to_string(),
        amount: "10.00".to_string(),
        units: 1000,
        receiver: "bob".to_string(),
        locked: true,
        state: state.to_string(),
        problem: String::new(),
        link: link_of(&here(), seq),
        has_body: true,
        expires: 0,
        expired: false,
        arrived: false,
        arrived_by: String::new(),
    }
}

/// A transfer the person was given a link to, with its body: what the
/// link says, and how far the relay app says it is.
fn waiting(seq: u64, state: &str) -> api::Waiting {
    api::Waiting {
        from_chain: there(),
        seq,
        state: state.to_string(),
        kept: true,
        has_body: true,
        token: 12,
        token_name: "#12".to_string(),
        amount: "10.00".to_string(),
        units: 1000,
        receiver: "bob".to_string(),
        ..Default::default()
    }
}

fn deposit() -> api::Deposit {
    api::Deposit {
        token: 12,
        token_name: "#12".to_string(),
        amount: "10.00".to_string(),
        units: 1000,
    }
}

fn holdings() -> api::Holdings {
    api::Holdings {
        wrapped: connection(vec![
            api::WrappedToken {
                token: 12,
                token_name: "#12".to_string(),
                home_chain: there(),
                home_token: 3,
            },
            api::WrappedToken {
                token: 8,
                token_name: "tea".to_string(),
                home_chain: "cc".repeat(32),
                home_token: 1,
            },
        ]),
        locked: vec![api::Locked {
            token: 7,
            token_name: "cfe".to_string(),
            chain: there(),
            amount: "1240.00".to_string(),
            units: 124_000,
        }],
    }
}

/// The screen's words with every run of spaces and line breaks as one space.
fn words(screen: &str) -> String {
    screen.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn steps(screen: &str) -> Vec<String> {
    screen
        .lines()
        .filter(|line| line.trim_start().starts_with('('))
        .map(words)
        .collect()
}

// ---- the menu ----

#[test]
fn it_opens_on_the_menu_when_nothing_arrived_with_received_first() {
    let mut played = Played {
        sent: vec![progress(0, state::SENT)],
        waiting: vec![waiting(0, state::READY)],
        holdings: holdings(),
        ..Default::default()
    }
    .open();
    let screen = played.screen.clone();
    let entries: Vec<String> = screen
        .lines()
        .filter(|line| {
            line.starts_with("  ")
                && line.chars().nth(3) == Some(' ')
                && line.chars().nth(2).is_some_and(|c| c.is_ascii_lowercase())
        })
        .map(words)
        .collect();
    assert_eq!(
        entries,
        [
            "w Received, not yet in your balance 1 you were given",
            "s Send to another network",
            "o On its way 1 transfer you sent",
            "h Tokens from other networks, and what is held here 2 tokens",
        ],
        "{screen}"
    );
    assert_eq!(
        played.hint,
        "w arrived and waiting   s send   o sent   h other networks' tokens   Esc leave"
    );
    assert!(played.asked().is_empty(), "opening asks only to read");
    played.key("Esc");
    assert!(played.quit);
}

#[test]
fn it_opens_on_what_was_received_when_something_is_in_a_deposit() {
    let played = Played {
        deposits: vec![deposit()],
        waiting: vec![waiting(4, state::READY)],
        ..Default::default()
    }
    .open();
    assert!(
        played
            .screen
            .starts_with("Received, not yet in your balance"),
        "{}",
        played.screen
    );
    assert_eq!(
        played.row_with("Enter take into balance"),
        "▸ 10.00 #12 Enter take into balance"
    );
    assert_eq!(played.hint, DEPOSIT_KEYS);
}

#[test]
fn nobody_signed_in_sees_what_is_here_and_is_told_to_sign_in() {
    let mut played = Played {
        signed_out: true,
        holdings: holdings(),
        ..Default::default()
    }
    .open();
    assert!(
        played
            .screen
            .contains("  Sign in to send, and to receive what waits for you."),
        "{}",
        played.screen
    );
    assert_eq!(
        played.row_with("  h   "),
        "h Tokens from other networks, and what is held here 2 tokens"
    );
    // The wrapped tokens are shown to anybody.
    let screen = played.key("h").to_string();
    assert!(screen.contains("#12") && screen.contains("tea"), "{screen}");
}

// ---- send ----

#[test]
fn send_is_a_form_with_the_days_and_one_press_and_then_shows_the_transfer_on_its_way() {
    let mut played = Played::default().open();
    let screen = played.key("s").to_string();
    assert_eq!(played.hint, "Tab the next field   Enter send   Esc back");
    let labels: Vec<&str> = screen.lines().skip(2).take(4).map(str::trim).collect();
    assert!(
        labels[0].starts_with("Token")
            && labels[1].starts_with("Amount")
            && labels[2].starts_with("To"),
        "{screen}"
    );
    // The days: seven, unless the person says otherwise.
    assert!(
        labels[3].starts_with("Valid for (days)") && labels[3].ends_with('7'),
        "{screen}"
    );
    let said_below = words(&screen);
    for sentence in [
        "Token: its name or its number. To: name@network, as in bob@closed.localhost.",
        "Your tokens are held here, and the receiver gets the same amount on the other network. It can be sent back at any time.",
        "If it does not arrive in the days you give it (1 to 22) you can take it back.",
        "Enter sends. The first time you send to a network it is shown to you first; Enter again sends to it.",
    ] {
        assert!(said_below.contains(sentence), "the form does not say: {sentence}\n{screen}");
    }

    played.keys("cfe");
    played.key("Tab");
    played.keys("10");
    played.key("Tab");
    played.keys("bob@chain-b.example");
    // The days: 7 is there; the person makes it 3.
    played.key("Tab");
    played.key("Backspace");
    played.keys("3");
    assert!(played.asked().is_empty(), "typing asks nothing");
    let screen = played.key("Enter").to_string();
    // (The client is asked to finish it on the other network; this one has no such request: the browser's terminal.)
    assert_eq!(
        played.asked(),
        [
            said("send_to", "cfe|10|bob@chain-b.example|3"),
            said("carry", "chain-b.example|0|true")
        ]
    );
    // It is ON ITS WAY: that screen, the transfer selected, said plainly in green, with where it is finished.
    assert!(screen.starts_with("On its way"), "{screen}");
    assert_eq!(played.row_with("▸"), "▸ 10.00 cfe to bob number 0");
    assert_eq!(played.green, "Sent 10 cfe to bob@chain-b.example, as number 0. It is on its way. Finish it on the bridge's page: https://home.chain-a.example/@bridge/");
    assert_eq!(played.red, "");
    assert!(
        played
            .hint
            .starts_with("↑↓ a transfer   t take back one that was not received"),
        "{}",
        played.hint
    );
}

/// A NETWORK NOT SENT TO BEFORE is shown first, by its address and the name it has confirmed here; nothing is
/// sent until the person presses Enter again, and then it is kept and sent to.
/// What is said of a send names THE TOKEN THE PLUGIN SENT, by its own
/// label, and not the text that was typed for it (one word typed here is
/// the bridge's own token of that name).
#[test]
fn what_is_said_of_a_send_names_the_token_by_the_plugins_label_not_by_what_was_typed() {
    let mut played = Played {
        sent_as: Some("bridge.open-gold".to_string()),
        ..Played::default()
    }
    .open();
    played.key("s");
    played.keys("Open-Gold");
    played.key("Tab");
    played.keys("10");
    played.key("Tab");
    played.keys("bob@chain-b.example");
    played.key("Enter");
    assert_eq!(
        played.asked()[0],
        said("send_to", "Open-Gold|10|bob@chain-b.example|7")
    );
    assert_eq!(played.green, "Sent 10 bridge.open-gold to bob@chain-b.example, as number 0. It is on its way. Finish it on the bridge's page: https://home.chain-a.example/@bridge/");
}

#[test]
fn the_first_send_to_a_network_shows_it_and_sends_on_the_second_enter() {
    let mut played = Played {
        carries: Some("Arrived on new.example.".to_string()),
        ..Default::default()
    }
    .open();
    played.key("s");
    played.keys("cfe");
    played.key("Tab");
    played.keys("10");
    played.key("Tab");
    played.keys("bob@new.example");
    let screen = played.key("Enter").to_string();
    assert_eq!(
        played.asked(),
        [
            said("send_to", "cfe|10|bob@new.example|7"),
            said("meet", "new.example")
        ]
    );
    assert_eq!(played.green, "You have not sent to new.example before. calls itself NewNet, as of 2026-12-11 · new.example. Check the name, then press Enter again to send.");
    assert!(
        screen.starts_with("Send to another network") && screen.contains("bob@new.example"),
        "the form stays, as typed: {screen}"
    );
    // The address changed after it was shown: what was shown is not what Enter sends to.
    played.key("Backspace");
    played.keys("e");
    played.key("Enter");
    assert_eq!(
        played.asked(),
        [
            said("send_to", "cfe|10|bob@new.example|7"),
            said("meet", "new.example")
        ],
        "shown again, not sent"
    );
    // ENTER AGAIN: kept for that network, and sent.
    let screen = played.key("Enter").to_string();
    assert_eq!(
        played.asked(),
        [
            said("use_provider", &format!("new.example|{}", third())),
            said("send_to", "cfe|10|bob@new.example|7"),
            said("carry", "new.example|0|true")
        ]
    );
    assert!(screen.starts_with("On its way"), "{screen}");
    // THE TERMINAL CLIENT finished it on the other network: its own words are shown after what was sent.
    assert_eq!(
        played.green,
        "Sent 10 cfe to bob@new.example, as number 0. Arrived on new.example."
    );
}

/// WHERE ENTER SENDS WITHOUT ANOTHER LOOK, THE FORM SAYS TO WHAT. The
/// view's line names the network when it is shown, and gives way to the
/// next thing that is said, while Enter stays armed for that network.
/// The form's own line stays as long as Enter is armed, and no longer.
#[test]
fn while_enter_sends_to_a_network_just_shown_the_form_says_which() {
    const ARMED: &str = "Enter sends to the network shown to you: calls itself NewNet, as of 2026-12-11 · new.example.";
    let mut played = Played::default().open();
    played.key("s");
    played.keys("cfe");
    played.key("Tab");
    played.keys("10");
    played.key("Tab");
    played.keys("bob@new.example");
    // Before the network is shown, Enter looks at it: no such line.
    assert!(
        !played.screen.contains("the network shown to you"),
        "{}",
        played.screen
    );
    played.key("Enter");
    assert!(played
        .green
        .starts_with("You have not sent to new.example before."));
    assert_eq!(played.row_with("the network shown to you"), ARMED);
    played.asked();
    // THE SEND IS REFUSED. The refusal takes the view's line, and the
    // network's name goes with it; Enter is armed still (the next one
    // sends, and looks at nothing), and the form says to what.
    played.refuse = Some("the wallet has not that much".to_string());
    played.key("Enter");
    assert_eq!(
        played.asked(),
        [
            said("use_provider", &format!("new.example|{}", third())),
            said("send_to", "cfe|10|bob@new.example|7")
        ]
    );
    assert_eq!(played.red, "the wallet has not that much");
    assert!(
        !played.screen.contains("You have not sent to"),
        "{}",
        played.screen
    );
    assert_eq!(played.row_with("the network shown to you"), ARMED);
    // Another field typed into: To names that network still, and so
    // does the line.
    played.key("Up");
    played.keys("0");
    assert_eq!(played.row_with("the network shown to you"), ARMED);
    // THE ADDRESS TYPED OVER: Enter would look again, and the line is
    // gone.
    played.key("Down");
    played.key("Backspace");
    assert!(
        !played.screen.contains("the network shown to you"),
        "{}",
        played.screen
    );
    played.keys("e");
    assert!(
        !played.screen.contains("the network shown to you"),
        "{}",
        played.screen
    );
}

/// WHAT IS TYPED WHILE A NETWORK IS LOOKED AT IS KEPT. The answer puts
/// nothing back over the form: it only arms Enter for the network that
/// was shown, where the form's To still names it. An amount corrected
/// meanwhile is the amount the screen shows, and the amount that is sent.
#[test]
fn what_is_typed_while_a_network_is_looked_at_is_kept_and_is_what_is_sent() {
    let mut played = Played::default().open();
    played.key("s");
    played.keys("cfe");
    played.key("Tab");
    played.keys("10");
    played.key("Tab");
    played.keys("bob@new.example");
    // Enter: the network was not sent to before, and it is looked at.
    // That asks the other network, and takes a while.
    played.hold = Some("meet");
    played.key("Enter");
    assert_eq!(
        played.asked(),
        [
            said("send_to", "cfe|10|bob@new.example|7"),
            said("meet", "new.example")
        ]
    );
    // Meanwhile the amount is corrected: 10 becomes 105.
    played.key("BackTab");
    played.keys("5");
    assert_eq!(field(&played.screen, "Amount"), "105");
    // The network is shown. The form is as the person has it, with the
    // cursor in the field they are typing into.
    played.let_go();
    assert_eq!(field(&played.screen, "Amount"), "105", "{}", played.screen);
    let amount = played
        .screen
        .lines()
        .position(|line| line.starts_with("  Amount"))
        .unwrap();
    assert_eq!(played.cursor.map(|(_, y)| y as usize), Some(amount));
    assert_eq!(played.green, "You have not sent to new.example before. calls itself NewNet, as of 2026-12-11 · new.example. Check the name, then press Enter again to send.");
    // Enter again sends what the form shows.
    played.key("Enter");
    assert_eq!(
        played.asked(),
        [
            said("use_provider", &format!("new.example|{}", third())),
            said("send_to", "cfe|105|bob@new.example|7"),
            said("carry", "new.example|0|true")
        ]
    );
}

/// WHERE THE ADDRESS WAS CHANGED MEANWHILE, the network that was looked
/// at is not the one the form names now. Enter is not armed for it and
/// "Check the name…" is not said: the next Enter looks at the network
/// that stands there.
#[test]
fn an_address_changed_while_its_network_is_looked_at_is_not_armed_for_enter() {
    let mut played = Played::default().open();
    played.key("s");
    played.keys("cfe");
    played.key("Tab");
    played.keys("10");
    played.key("Tab");
    played.keys("bob@new.example");
    played.hold = Some("meet");
    played.key("Enter");
    played.asked();
    // The address is changed while the look is out.
    played.keys("s");
    played.let_go();
    assert_eq!(field(&played.screen, "To"), "bob@new.examples");
    assert_eq!(
        played.green,
        "Not sent: the address was changed before new.example was shown to you."
    );
    // Enter keeps nothing for new.example and sends nothing: the
    // network that stands there is looked at, and shown.
    played.key("Enter");
    assert_eq!(
        played.asked(),
        [
            said("send_to", "cfe|10|bob@new.examples|7"),
            said("meet", "new.examples")
        ]
    );
    assert_eq!(played.green, "You have not sent to new.examples before. calls itself NewNet, as of 2026-12-11 · new.examples. Check the name, then press Enter again to send.");
}

/// IN THE BROWSER'S TERMINAL a network not sent to before cannot be asked (a page may contact no host the
/// person has not listed): the view sends nothing and hands the person to the bridge's page, the form filled.
#[test]
fn where_the_client_cannot_ask_a_new_network_the_person_is_handed_to_the_bridges_page_with_the_form_filled(
) {
    let mut played = Played {
        cannot_meet: true,
        ..Default::default()
    }
    .open();
    played.key("s");
    played.keys("cfe");
    played.key("Tab");
    played.keys("2.5");
    played.key("Tab");
    played.keys("bob@new.example");
    let screen = played.key("Enter").to_string();
    assert_eq!(
        played.asked(),
        [
            said("send_to", "cfe|2.5|bob@new.example|7"),
            said("meet", "new.example")
        ]
    );
    assert_eq!(
        played.green,
        "You have not sent to new.example before. Send it from the bridge's page, which can show you that network first: https://home.chain-a.example/@bridge/?to=bob%40new.example&token=cfe&amount=2.5"
    );
    assert_eq!(played.red, "");
    assert!(
        screen.starts_with("Send to another network") && screen.contains("bob@new.example"),
        "the form stays: {screen}"
    );
}

/// The link that stands under the list of what is on its way: its rows
/// joined. Empty: no transfer's details are shown.
fn link_shown(screen: &str) -> String {
    let rows: Vec<&str> = screen
        .lines()
        .skip_while(|line| !line.starts_with("/receive?"))
        .take_while(|line| !line.is_empty())
        .collect();
    rows.concat()
}

/// EVERY link the screen shows, from its top: each one's rows joined.
/// (The link of a transfer just sent that no row lists stands over the
/// list; a marked row's stands under it.)
fn links_shown(screen: &str) -> Vec<String> {
    let mut links: Vec<String> = Vec::new();
    let mut within = false;
    for line in screen.lines() {
        match (line.starts_with("/receive?"), within) {
            (true, _) => {
                links.push(line.to_string());
                within = true;
            }
            (false, true) if !line.is_empty() => {
                links.last_mut().expect("a link began").push_str(line)
            }
            _ => within = false,
        }
    }
    links
}

const SENT_KEYS: &str =
    "↑↓ a transfer   t take back one that was not received   r read again   Esc back";
const SENT_KEYS_NO_ROW: &str = "↑↓ a transfer   r read again   Esc back";
/// What is said after a send, with the transfer's number, ONCE A READ
/// LISTS THE TRANSFER: where it is finished, on the bridge's page, which
/// lists what this device kept.
fn sent_10(seq: u64) -> String {
    format!("{} It is on its way. Finish it on the bridge's page: https://home.chain-a.example/@bridge/", sent_only(seq))
}

/// What is said of it until then, and of a transfer no read lists: that
/// it was sent, and its number. Nothing of a place to finish it at.
fn sent_only(seq: u64) -> String {
    format!("Sent 10 cfe to bob@chain-b.example, as number {seq}.")
}

/// What stands over the link of a transfer just sent that no row lists.
const ITS_LINK: &str = "Anyone can receive it on the other network with this link. Keep the link: the transfer is not received without it.";

/// What the send form shows in one of its fields.
#[track_caller]
fn field(screen: &str, label: &str) -> String {
    screen
        .lines()
        .find_map(|line| {
            line.strip_prefix(&format!("  {label}"))
                .filter(|rest| rest.is_empty() || rest.starts_with(' '))
        })
        .map(|rest| rest.trim().to_string())
        .unwrap_or_else(|| panic!("the form has no field {label}:\n{screen}"))
}

/// The send form filled, ready for Enter.
fn form_filled(played: &mut Played) {
    played.key("s");
    played.keys("cfe");
    played.key("Tab");
    played.keys("10");
    played.key("Tab");
    played.keys("bob@chain-b.example");
}

/// AFTER A SEND THE MARK IS ON THE TRANSFER THAT WAS SENT, found by what
/// names it, and the details and the link under the list are its own.
/// AS THE PLUGIN DOES, it says that something changed before it answers:
/// the view's read on that word is out when the answer comes, and the
/// lists the view holds then are older than the send.
#[test]
fn after_a_send_the_mark_is_on_the_transfer_that_was_sent() {
    let mut played = Played {
        sent: vec![progress(0, state::SENT), progress(1, state::SENT)],
        announce: true,
        ..Default::default()
    }
    .open_at(120, 60);
    form_filled(&mut played);
    // Enter sends. The read on the plugin's word is held back.
    played.hold_load = Some(played.loads + 1);
    played.key("Enter");
    // It is said that it was sent, and its screen is shown. The lists
    // are from before the send: the new transfer is not on it. NOTHING
    // IS MARKED, and no other transfer's details or link are shown as
    // if they were its own. WHERE IT IS FINISHED IS NOT SAID YET: the
    // bridge's page lists what this device kept, and no read has shown
    // that this transfer is among it.
    assert!(played.screen.starts_with("On its way"), "{}", played.screen);
    assert_eq!(played.green, sent_only(2));
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    assert_eq!(link_shown(&played.screen), "");
    assert_eq!(played.hint, SENT_KEYS_NO_ROW);
    // The read comes, and the one after it: the mark is on the transfer
    // sent, the link shown is its link, and now it is said where it is
    // finished.
    played.let_go();
    assert_eq!(
        marked(&played.screen),
        ["▸ 10.00 cfe to bob number 2"],
        "{}",
        played.screen
    );
    assert_eq!(link_shown(&played.screen), link_of(&here(), 2));
    assert_eq!(played.green, sent_10(2));
    assert_eq!(played.hint, SENT_KEYS);
}

/// Without a read held back: the same, at once.
#[test]
fn a_second_send_marks_the_second_transfer_not_the_first() {
    let mut played = Played {
        announce: true,
        ..Default::default()
    }
    .open_at(120, 60);
    for seq in 0..2 {
        form_filled(&mut played);
        played.key("Enter");
        assert_eq!(
            marked(&played.screen),
            [format!("▸ 10.00 cfe to bob number {seq}")],
            "{}",
            played.screen
        );
        assert_eq!(link_shown(&played.screen), link_of(&here(), seq));
        played.key("Esc");
    }
}

/// THE TRANSFER SENT IS NOT AMONG THOSE LISTED (this device could not
/// keep it: the newest are listed first, so one it kept is there):
/// nothing is marked. Not the first row, whose link would stand under
/// "Sent …". "Sent …" names its number and its network, and the screen
/// says that this number to that network is not among those listed.
/// ITS LINK IS SHOWN THERE, over the list: the receipt had it, no row
/// is there to show it, and the transfer is received with nothing else.
/// AND NOTHING SENDS THE PERSON TO THE BRIDGE'S PAGE to finish it: that
/// page lists what this device kept, and this transfer is not there.
#[test]
fn a_send_whose_transfer_is_not_among_those_listed_marks_nothing() {
    let mut played = Played {
        sent: (0..20).map(|seq| progress(seq, state::SENT)).collect(),
        not_kept: true,
        ..Default::default()
    }
    .open_at(120, 60);
    const NOT_LISTED: &str = "Number 20 to chain-b.example is not among the transfers listed here.";
    form_filled(&mut played);
    played.key("Enter");
    assert!(played.screen.starts_with("On its way"), "{}", played.screen);
    let not_listed = format!("{} {NOT_LISTED} {ITS_LINK}", sent_only(20));
    assert_eq!(played.green, not_listed);
    assert!(
        !played.screen.contains("bridge's page"),
        "{}",
        played.screen
    );
    assert_eq!(sent_rows(&played.screen).len(), 20);
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    // (The one link shown is the transfer's own, as the receipt had it:
    // it stands over the rows, under the words that name the transfer.)
    assert_eq!(links_shown(&played.screen), [link_of(&here(), 20)]);
    let line_of = |what: &str| {
        played
            .screen
            .lines()
            .position(|line| line.contains(what))
            .unwrap_or_else(|| panic!("no line with “{what}”:\n{}", played.screen))
    };
    assert!(line_of(NOT_LISTED) < line_of("/receive?"));
    assert!(line_of("/receive?") < line_of("number 19"));
    assert_eq!(played.hint, SENT_KEYS_NO_ROW);
    // t takes nothing back.
    played.asked();
    played.key("t");
    assert_eq!(played.asked(), Vec::<(String, String)>::new());
    // Everything is read again: the same twenty. Nothing is marked, and
    // it is still said.
    played.key("r");
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    assert_eq!(played.green, not_listed);
    assert_eq!(links_shown(&played.screen), [link_of(&here(), 20)]);
    // ↓ marks the first row, for everyone to see, and its link is shown
    // under the rows. The screen still says that number 20 is not
    // listed, with that transfer's link over the rows: the details are
    // not taken for those of the transfer just sent.
    played.key("Down");
    assert_eq!(marked(&played.screen), ["▸ 10.00 cfe to bob number 0"]);
    assert_eq!(
        links_shown(&played.screen),
        [link_of(&here(), 20), link_of(&here(), 0)]
    );
    assert_eq!(played.hint, SENT_KEYS);
    assert_eq!(played.green, not_listed);
    // The screen left and opened again says nothing of it.
    played.key("Esc");
    played.key("o");
    assert!(played.screen.starts_with("On its way"), "{}", played.screen);
    assert!(!played.screen.contains(NOT_LISTED), "{}", played.screen);
    assert!(!played.screen.contains(ITS_LINK), "{}", played.screen);
    assert_eq!(links_shown(&played.screen), [link_of(&here(), 0)]);
}

/// What the screen of what is on its way says of number 2 to
/// chain-b.example where no row lists it.
const NUMBER_2_NOT_LISTED: &str =
    "Number 2 to chain-b.example is not among the transfers listed here.";
/// What is said after "Sent …" on another screen: where its link is.
const LINK_THERE: &str =
    "It is not among the transfers listed here. Its link is shown under \"On its way\".";

/// THE FORM WAS LEFT WHILE THE SEND WAS OUT, and this device could not
/// keep the transfer: no screen opens, and no row lists it. ITS LINK IS
/// NOT LOST. It is said where it is shown; the screen of what is on its
/// way shows it when it is opened, with the words that name the
/// transfer, and leaving that screen ends them.
#[test]
fn the_link_of_a_transfer_not_listed_is_kept_for_its_screen_where_the_form_was_left() {
    let mut played = Played {
        sent: sent_of(2),
        not_kept: true,
        ..Default::default()
    }
    .open_at(120, 60);
    form_filled(&mut played);
    played.hold = Some("send_to");
    played.key("Enter");
    played.key("Esc");
    played.let_go();
    // The menu stays. It is said that it was sent, that it is not
    // listed, and where its link is: nothing of the bridge's page.
    assert!(played.screen.starts_with("Bridge"), "{}", played.screen);
    assert_eq!(played.green, format!("{} {LINK_THERE}", sent_only(2)));
    assert_eq!(links_shown(&played.screen), Vec::<String>::new());
    // Another screen opened and left first does not end it.
    played.key("w");
    played.key("Esc");
    // ITS SCREEN: the words that name it and its link stand over the
    // rows. The first row is marked, as ever, with its own link under
    // the rows.
    played.key("o");
    assert!(played.screen.starts_with("On its way"), "{}", played.screen);
    assert_eq!(played.green, format!("{NUMBER_2_NOT_LISTED} {ITS_LINK}"));
    assert_eq!(sent_marked(&played.screen), [1]);
    assert_eq!(
        links_shown(&played.screen),
        [link_of(&here(), 2), link_of(&here(), 1)]
    );
    // That screen left: it was shown, and is not shown again.
    played.key("Esc");
    played.key("o");
    assert_eq!(played.green, "", "{}", played.screen);
    assert_eq!(links_shown(&played.screen), [link_of(&here(), 1)]);
}

/// A TRANSFER SENT FROM A FORM THAT WAS LEFT IS NEVER MARKED BY A READ,
/// also not on the screen of what is on its way while nothing is marked
/// there: that screen was not opened for it, and the person is doing
/// something else on it.
#[test]
fn a_transfer_sent_from_a_form_that_was_left_is_not_marked_by_the_read_that_shows_it() {
    let mut played = Played {
        sent: sent_of(2),
        ..Default::default()
    }
    .open_at(120, 60);
    form_filled(&mut played);
    played.hold = Some("send_to");
    played.key("Enter");
    played.key("Esc");
    // The person opens the screen of what is on its way: its first row
    // is marked. That row goes (it is no longer kept here), and a read
    // finds it gone: nothing is marked. (The transfer that was sent is
    // kept by now, and that read lists it.)
    played.key("o");
    assert_eq!(sent_marked(&played.screen), [1]);
    played.sent.retain(|row| row.seq != 1);
    played.key("r");
    assert_eq!(sent_numbers(&played.screen), [2, 0]);
    assert_eq!(sent_marked(&played.screen), Vec::<u64>::new());
    // The send is answered, and the read after it lists the transfer:
    // it is said that it was sent and where it is finished, and NOTHING
    // IS MARKED.
    played.let_go();
    assert_eq!(sent_numbers(&played.screen), [2, 0]);
    assert_eq!(sent_marked(&played.screen), Vec::<u64>::new());
    assert_eq!(played.green, sent_10(2));
}

/// THE SAME, WHERE THE READ THAT TELLS COMES AFTER "Sent …" WAS SAID:
/// until it is in, only that it was sent is said; the read that began
/// after the send does not list the transfer, and says the rest.
#[test]
fn a_read_that_does_not_list_a_transfer_sent_from_a_form_left_says_where_its_link_is() {
    let mut played = Played {
        sent: sent_of(2),
        not_kept: true,
        announce: true,
        ..Default::default()
    }
    .open_at(120, 60);
    form_filled(&mut played);
    // The send's answer is held back, and so is the read on the
    // plugin's word. Esc leaves the form.
    played.hold = Some("send_to");
    played.hold_load = Some(played.loads + 1);
    played.key("Enter");
    played.key("Esc");
    // Both come; the read that began after the send is held in its turn.
    let after = played.loads + 1;
    played.let_go_until(after);
    assert!(played.screen.starts_with("Bridge"), "{}", played.screen);
    assert_eq!(played.green, sent_only(2));
    // It comes, and does not list the transfer.
    played.let_go();
    assert!(played.screen.starts_with("Bridge"), "{}", played.screen);
    assert_eq!(played.green, format!("{} {LINK_THERE}", sent_only(2)));
    played.key("o");
    assert_eq!(played.green, format!("{NUMBER_2_NOT_LISTED} {ITS_LINK}"));
    assert_eq!(
        links_shown(&played.screen),
        [link_of(&here(), 2), link_of(&here(), 1)]
    );
}

/// THE CLIENT FINISHED IT ON THE OTHER NETWORK (the terminal client: it
/// says that the transfer arrived), and this device could not keep it:
/// it is said that it is not listed, and ITS LINK IS NOT SHOWN as what
/// it is received with: it was received.
#[test]
fn a_transfer_not_listed_that_the_client_says_arrived_is_shown_with_no_link() {
    let mut played = Played {
        sent: sent_of(2),
        not_kept: true,
        carries: Some("Arrived on chain-b.example.".to_string()),
        ..Default::default()
    }
    .open_at(120, 60);
    form_filled(&mut played);
    played.key("Enter");
    assert!(played.screen.starts_with("On its way"), "{}", played.screen);
    assert_eq!(
        played.green,
        format!(
            "{} Arrived on chain-b.example. {NUMBER_2_NOT_LISTED}",
            sent_only(2)
        )
    );
    assert_eq!(links_shown(&played.screen), Vec::<String>::new());
    assert_eq!(marked(&played.screen), Vec::<String>::new());
}

/// THE CLIENT COULD NOT FINISH IT (it says what stands in the way, and
/// that the transfer did not arrive), and this device could not keep
/// it: the link is shown, over the rows. Here the read that tells comes
/// after the client's words.
#[test]
fn a_transfer_not_listed_that_the_client_could_not_finish_is_shown_with_its_link() {
    const IN_THE_WAY: &str = "Not received on chain-b.example: nobody is signed in there.";
    let mut played = Played {
        sent: sent_of(2),
        not_kept: true,
        announce: true,
        carries: Some(IN_THE_WAY.to_string()),
        not_arrived: true,
        ..Default::default()
    }
    .open_at(120, 60);
    form_filled(&mut played);
    played.hold_load = Some(played.loads + 1);
    played.key("Enter");
    assert_eq!(played.green, format!("{} {IN_THE_WAY}", sent_only(2)));
    assert_eq!(links_shown(&played.screen), Vec::<String>::new());
    played.let_go();
    assert_eq!(
        played.green,
        format!(
            "{} {IN_THE_WAY} {NUMBER_2_NOT_LISTED} {ITS_LINK}",
            sent_only(2)
        )
    );
    assert_eq!(links_shown(&played.screen), [link_of(&here(), 2)]);
    assert_eq!(marked(&played.screen), Vec::<String>::new());
}

/// AND WHERE THE CLIENT SAYS THAT IT ARRIVED before the read that tells
/// is in: that read shows no link either.
#[test]
fn a_read_that_does_not_list_a_transfer_the_client_says_arrived_shows_no_link() {
    let mut played = Played {
        sent: sent_of(2),
        not_kept: true,
        announce: true,
        carries: Some("Arrived on chain-b.example.".to_string()),
        ..Default::default()
    }
    .open_at(120, 60);
    form_filled(&mut played);
    played.hold_load = Some(played.loads + 1);
    played.key("Enter");
    played.let_go();
    assert_eq!(
        played.green,
        format!(
            "{} Arrived on chain-b.example. {NUMBER_2_NOT_LISTED}",
            sent_only(2)
        )
    );
    assert_eq!(links_shown(&played.screen), Vec::<String>::new());
}

/// WHERE IT IS FINISHED IS SAID IN THE PLACE OF "Sent …" ONLY WHILE THAT
/// LINE STANDS. The person ended what the view said (the screen's key,
/// pressed on it) before the read that lists the transfer is in: that
/// read says nothing again.
#[test]
fn a_read_that_lists_a_transfer_sent_says_nothing_over_a_line_that_was_ended() {
    let mut played = Played {
        sent: sent_of(2),
        announce: true,
        ..Default::default()
    }
    .open_at(120, 60);
    form_filled(&mut played);
    played.hold_load = Some(played.loads + 1);
    played.key("Enter");
    assert_eq!(played.green, sent_only(2));
    played.key("o");
    assert_eq!(played.green, "", "{}", played.screen);
    played.let_go();
    assert_eq!(sent_numbers(&played.screen), [2, 1, 0]);
    assert_eq!(played.green, "", "{}", played.screen);
}

/// A READ THAT WAS OUT WHEN THE TRANSFER WAS SENT holds a list older than
/// the send. It does not show the transfer, and leaves it wanted: the
/// read that began after the send marks it.
#[test]
fn a_read_that_was_out_when_a_transfer_was_sent_leaves_it_wanted() {
    let mut played = Played {
        sent: vec![progress(0, state::SENT), progress(1, state::SENT)],
        ..Default::default()
    }
    .open_at(120, 60);
    form_filled(&mut played);
    // Something changed elsewhere, and everything is read again: the
    // answer to what was sent is held back. This read began before the
    // send.
    played.hold = Some("sent");
    client::request(view, PLUGIN, 0, "transfers_changed", psio::to_pssz(&()));
    played.serve();
    let out = played.loads;
    // Enter sends. That read is still out: nothing is marked.
    played.key("Enter");
    assert!(played.screen.starts_with("On its way"), "{}", played.screen);
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    // IT COMES, with the list as it was before the send, and the read
    // that began after the send is held back in its turn. Nothing is
    // marked, and nothing is said of a transfer not listed, nor of
    // where it is finished: this read cannot tell.
    played.let_go_until(out + 1);
    assert_eq!(played.loads, out + 1);
    assert_eq!(sent_rows(&played.screen).len(), 2);
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    assert_eq!(played.green, sent_only(2));
    assert_eq!(links_shown(&played.screen), Vec::<String>::new());
    // THE READ THAT BEGAN AFTER THE SEND shows it, and marks it: and it
    // is said where it is finished.
    played.let_go();
    assert_eq!(marked(&played.screen), ["▸ 10.00 cfe to bob number 2"]);
    assert_eq!(link_shown(&played.screen), link_of(&here(), 2));
    assert_eq!(played.green, sent_10(2));
}

/// KEYS IN FLIGHT on that screen: a row the person marks before the read
/// comes keeps the mark, and t acts on that one.
#[test]
fn a_transfer_marked_before_the_read_that_shows_the_one_sent_keeps_the_mark() {
    let mut played = Played {
        sent: vec![progress(0, state::SENT), progress(1, state::SENT)],
        announce: true,
        ..Default::default()
    }
    .open_at(120, 60);
    form_filled(&mut played);
    played.hold_load = Some(played.loads + 1);
    played.key("Enter");
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    played.key("Down");
    assert_eq!(marked(&played.screen), ["▸ 10.00 cfe to bob number 0"]);
    played.let_go();
    assert_eq!(marked(&played.screen), ["▸ 10.00 cfe to bob number 0"]);
    assert_eq!(link_shown(&played.screen), link_of(&here(), 0));
    played.asked();
    played.key("t");
    assert_eq!(
        played.asked(),
        [said("take_back", &format!("{}|0", there()))]
    );
}

/// The rows of the screen of what is on its way, in order, each with
/// its mark.
fn sent_rows(screen: &str) -> Vec<String> {
    screen
        .lines()
        .filter(|line| line.contains("10.00 cfe to bob   number "))
        .map(words)
        .collect()
}

/// TWO NETWORKS. A transfer's number counts those to ITS network, so the
/// same amount of the same token to the same name on two networks, with
/// like numbers, is ONE LINK. The transfer sent is marked by the network
/// it went to and its number: not by its link, and not by the number
/// alone, which the other network's transfer has too.
#[test]
fn a_send_to_a_second_network_marks_its_own_transfer_not_the_others_with_the_like_number() {
    let seen = |chain: String, name: &str, provider: &str| api::ChainSeen {
        chain,
        name: name.to_string(),
        name_time: 1_797_000_000,
        provider: provider.to_string(),
        ..Default::default()
    };
    // One transfer went to chain-b.example, as its number 0. new.example
    // is another network this device knows; nothing was sent there yet.
    let mut played = Played {
        sent: vec![progress(0, state::SENT)],
        kept: vec!["new.example".to_string()],
        chains: vec![
            seen(there(), "Beta", "chain-b.example"),
            seen(third(), "NewNet", "new.example"),
        ],
        announce: true,
        ..Default::default()
    }
    .open_at(120, 60);
    played.key("s");
    played.keys("cfe");
    played.key("Tab");
    played.keys("10");
    played.key("Tab");
    played.keys("bob@new.example");
    played.key("Enter");
    // It is number 0 of ITS network. The two rows read alike, and their
    // links are one link.
    assert_eq!(
        played.asked(),
        [
            said("send_to", "cfe|10|bob@new.example|7"),
            said("carry", "new.example|0|true")
        ]
    );
    assert_eq!(
        (played.sent[0].to_chain.clone(), played.sent[0].seq),
        (third(), 0)
    );
    assert_eq!(
        (played.sent[1].to_chain.clone(), played.sent[1].seq),
        (there(), 0)
    );
    assert_eq!(played.sent[0].link, played.sent[1].link);
    // THE MARK IS ON THE ONE THAT WAS SENT, the newest and so the first
    // row, and the details under the list are its own: its network.
    // EACH ROW NAMES ITS NETWORK beside its number: but for that the
    // two would read alike.
    assert_eq!(
        sent_rows(&played.screen),
        [
            "▸ 10.00 cfe to bob number 0 to new.example",
            "10.00 cfe to bob number 0 to chain-b.example"
        ],
        "{}",
        played.screen
    );
    assert_eq!(
        played.row_with("To: "),
        "To: calls itself NewNet, as of 2026-12-11 · new.example"
    );
    // t asks to take back that one.
    played.key("t");
    assert_eq!(
        played.asked(),
        [said("take_back", &format!("{}|0", third()))]
    );
}

/// Another network as the plugin lists it: its id, the name it has
/// confirmed here, and the address this device reaches it at.
fn network(chain: String, name: &str, provider: &str) -> api::ChainSeen {
    api::ChainSeen {
        chain,
        name: name.to_string(),
        name_time: 1_797_000_000,
        provider: provider.to_string(),
        ..Default::default()
    }
}

/// A NUMBER IS SAID AND SHOWN WITH ITS NETWORK. Numbers count the
/// transfers to one network, so a transfer that is not listed can have
/// the number of one that is, of another network. The sentence names
/// the network of the transfer it means, and each row names its own.
#[test]
fn a_number_not_listed_is_said_with_its_network_over_a_like_number_of_another() {
    // Three went to chain-b.example: its numbers 2, 1 and 0. Nothing was
    // sent to new.example, which this device knows; and it cannot keep
    // what it sends now.
    let mut played = Played {
        sent: sent_of(3),
        kept: vec!["new.example".to_string()],
        chains: vec![
            network(there(), "Beta", "chain-b.example"),
            network(third(), "NewNet", "new.example"),
        ],
        not_kept: true,
        announce: true,
        ..Default::default()
    }
    .open_at(120, 60);
    played.key("s");
    played.keys("cfe");
    played.key("Tab");
    played.keys("10");
    played.key("Tab");
    played.keys("bob@new.example");
    played.key("Enter");
    // It is number 0 of new.example, and it is not listed. Number 0 of
    // chain-b.example is: its row says whose number that is.
    assert!(played.screen.starts_with("On its way"), "{}", played.screen);
    assert_eq!(
        played.green,
        format!("Sent 10 cfe to bob@new.example, as number 0. Number 0 to new.example is not among the transfers listed here. {ITS_LINK}")
    );
    assert_eq!(
        sent_rows(&played.screen),
        [
            "10.00 cfe to bob number 2 to chain-b.example",
            "10.00 cfe to bob number 1 to chain-b.example",
            "10.00 cfe to bob number 0 to chain-b.example"
        ],
        "{}",
        played.screen
    );
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    // (The link shown is its own: number 0 from here, as the receipt
    // had it. No row's.)
    assert_eq!(links_shown(&played.screen), [link_of(&here(), 0)]);
}

/// WHERE THIS DEVICE KNOWS NO ADDRESS of a transfer's network, or the
/// row with the address would be wider than the screen, the network
/// stands on a line under the row, as the other lists name theirs.
#[test]
fn a_sent_row_names_its_network_under_it_where_it_has_no_address_or_no_room() {
    const LONG: &str = "a-network-with-a-long-name.example.org:8443";
    let mut played = Played {
        sent: vec![
            api::Progress {
                to_chain: third(),
                ..progress(0, state::SENT)
            },
            progress(0, state::SENT),
        ],
        chains: vec![
            network(there(), "Beta", LONG),
            network(third(), "NewNet", ""),
        ],
        ..Default::default()
    }
    .open_at(60, 40);
    played.key("o");
    let lines: Vec<String> = played.screen.lines().map(words).collect();
    let rows: Vec<usize> = (0..lines.len())
        .filter(|at| lines[*at].contains("10.00 cfe to bob number 0"))
        .collect();
    assert_eq!(
        rows.iter()
            .map(|at| lines[*at].as_str())
            .collect::<Vec<_>>(),
        ["▸ 10.00 cfe to bob number 0", "10.00 cfe to bob number 0"],
        "{}",
        played.screen
    );
    // No address is known of the first one's network: under its row,
    // what is known of it.
    assert_eq!(
        lines[rows[0] + 1..rows[1]].join(" "),
        "To: calls itself NewNet, as of 2026-12-11 · address not known",
        "{}",
        played.screen
    );
    // The second one's address does not fit its row on sixty columns:
    // under it too, laid out by the screen's width. (An empty line
    // follows the list.)
    let under: Vec<&str> = lines[rows[1] + 1..]
        .iter()
        .map(String::as_str)
        .take_while(|line| !line.is_empty())
        .collect();
    assert_eq!(
        under.join(" "),
        format!("To: calls itself Beta, as of 2026-12-11 · {LONG}"),
        "{}",
        played.screen
    );
    // On a wider screen it stands on the row.
    played.resize(120, 40);
    assert_eq!(
        sent_rows(&played.screen),
        [
            "▸ 10.00 cfe to bob number 0".to_string(),
            format!("10.00 cfe to bob number 0 to {LONG}")
        ],
        "{}",
        played.screen
    );
}

/// A SCREEN'S KEY PRESSED ON A LIST SCREEN ends what the view said, as
/// the menu's keys do. After a send, `o` opens the screen of what is on
/// its way again with its first row marked: "Sent …, as number N." does
/// not stay over that row, with another transfer's details and link.
#[test]
fn a_screens_key_pressed_on_a_list_screen_ends_what_the_view_said() {
    let mut played = Played {
        sent: sent_of(3),
        deposits: deposits_of(3),
        holdings: holdings(),
        not_kept: true,
        ..Default::default()
    }
    .open_at(120, 60);
    // (It opened on what was received: `s` is a screen's key there.)
    form_filled(&mut played);
    played.key("Enter");
    assert!(
        played
            .green
            .starts_with("Sent 10 cfe to bob@chain-b.example, as number 3."),
        "{}",
        played.green
    );
    assert_eq!(sent_marked(&played.screen), Vec::<u64>::new());
    // ON THE SCREEN OF WHAT IS ON ITS WAY, `o`: the same screen, entered
    // again. Its first row is marked, with its details, and nothing is
    // said of the transfer that was sent.
    played.key("o");
    assert!(played.screen.starts_with("On its way"), "{}", played.screen);
    assert_eq!(sent_marked(&played.screen), [2]);
    assert_eq!(link_shown(&played.screen), link_of(&here(), 2));
    assert_eq!(played.green, "", "{}", played.screen);
    // ON THE FIRST SCREEN: what a take said does not go along.
    played.key("w");
    played.key("Enter");
    assert_eq!(played.green, "10.00 #12 is in your balance.");
    played.key("o");
    assert!(played.screen.starts_with("On its way"), "{}", played.screen);
    assert_eq!(played.green, "", "{}", played.screen);
    // ON THE TOKENS' SCREEN: a take that is answered after the person
    // went there is said there, and a screen's key ends it.
    played.key("w");
    played.hold = Some("take");
    played.key("Enter");
    played.key("h");
    played.let_go();
    assert!(played.screen.starts_with(TOKENS), "{}", played.screen);
    assert_eq!(played.green, "10.00 #12 is in your balance.");
    played.key("o");
    assert!(played.screen.starts_with("On its way"), "{}", played.screen);
    assert_eq!(played.green, "", "{}", played.screen);
}

/// A SEND WHOSE NUMBER COULD NOT BE READ YET names no transfer: none is
/// marked by the read that follows, and no other's details or link
/// stand under the list. The plugin keeps no row of it and its receipt
/// has no link: IT IS SAID THAT IT WAS SENT AND IS NOT LISTED ON THIS
/// DEVICE, and nothing of finishing it anywhere.
#[test]
fn a_send_without_a_number_marks_no_transfer() {
    let mut played = Played {
        sent: vec![progress(0, state::SENT), progress(1, state::SENT)],
        no_number: true,
        announce: true,
        ..Default::default()
    }
    .open_at(120, 60);
    form_filled(&mut played);
    played.key("Enter");
    assert!(played.screen.starts_with("On its way"), "{}", played.screen);
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    assert_eq!(link_shown(&played.screen), "");
    assert_eq!(
        played.green,
        "Sent 10 cfe to bob@chain-b.example. Its number could not be read: it is not listed on this device."
    );
    // (The client is not asked to finish a transfer with no number.)
    assert_eq!(
        played.asked(),
        [said("send_to", "cfe|10|bob@chain-b.example|7")]
    );
    played.key("r");
    assert_eq!(marked(&played.screen), Vec::<String>::new());
}

/// The transfers sent as the plugin lists them, the newest first: the
/// numbers `n - 1` down to 0, all to one network.
fn sent_of(n: u64) -> Vec<api::Progress> {
    (0..n).rev().map(|seq| progress(seq, state::SENT)).collect()
}

/// The number a row of that screen shows for its transfer.
#[track_caller]
fn number_of(row: &str) -> u64 {
    row.split("number ")
        .nth(1)
        .and_then(|rest| rest.split(' ').next())
        .and_then(|number| number.parse().ok())
        .unwrap_or_else(|| panic!("no number in “{row}”"))
}

/// The numbers of the transfers that screen lists, in its order.
#[track_caller]
fn sent_numbers(screen: &str) -> Vec<u64> {
    sent_rows(screen).iter().map(|row| number_of(row)).collect()
}

/// The numbers of those that carry the mark.
#[track_caller]
fn sent_marked(screen: &str) -> Vec<u64> {
    sent_rows(screen)
        .iter()
        .filter(|row| row.starts_with('▸'))
        .map(|row| number_of(row))
        .collect()
}

const SENT_KEYS_MORE: &str =
    "↑↓ a transfer   t take back one that was not received   m more   r read again   Esc back";
const SENT_KEYS_NO_ROW_MORE: &str = "↑↓ a transfer   m more   r read again   Esc back";

/// WHAT WAS SENT IS LISTED THE NEWEST FIRST, twenty of them, and `m`
/// brings older ones under those shown, as it does for the other lists.
#[test]
fn the_transfers_sent_are_listed_the_newest_first_and_m_brings_older_ones() {
    let mut played = Played {
        sent: sent_of(45),
        ..Default::default()
    }
    .open_at(120, 400);
    played.key("o");
    // The newest twenty, in the plugin's order. The list's line says
    // that it goes on, and the keys name m.
    assert_eq!(
        sent_numbers(&played.screen),
        (25..45).rev().collect::<Vec<u64>>()
    );
    assert_eq!(
        played.row_below("On its way"),
        "There may be more than these 20. m more"
    );
    assert_eq!(played.hint, SENT_KEYS_MORE);
    assert!(played.asked().is_empty(), "opening asks only to read");
    // ONE PRESS, ONE CALL, for the page after the last row shown: the
    // twenty before these. The mark stays where it was, on the newest.
    played.key("m");
    assert_eq!(played.asked(), [said("sent", "after C19")]);
    assert_eq!(
        sent_numbers(&played.screen),
        (5..45).rev().collect::<Vec<u64>>()
    );
    assert_eq!(
        played.row_below("On its way"),
        "There may be more than these 40. m more"
    );
    assert_eq!(sent_marked(&played.screen), [44]);
    // Again: the last five, and the list has ended. Its line is gone,
    // the keys name m no longer, and a press asks nothing.
    played.key("m");
    assert_eq!(played.asked(), [said("sent", "after C39")]);
    assert_eq!(
        sent_numbers(&played.screen),
        (0..45).rev().collect::<Vec<u64>>()
    );
    assert!(!played.screen.contains("may be more"), "{}", played.screen);
    assert_eq!(played.hint, SENT_KEYS);
    played.key("m");
    assert!(played.asked().is_empty(), "the list has ended");
    // The menu counts the transfers it holds; after a read, which shows
    // the newest twenty again, it says that there are more.
    played.key("Esc");
    assert_eq!(
        played.row_with("  o   "),
        "o On its way 45 transfers you sent"
    );
    client::request(view, PLUGIN, 0, "transfers_changed", psio::to_pssz(&()));
    played.serve();
    assert_eq!(
        played.row_with("  o   "),
        "o On its way 20 or more transfers you sent"
    );
}

/// While `m` fetches older transfers the list's line says so, and a
/// second press asks nothing. A press that failed says why on that line,
/// the rows stay, and the key works again.
#[test]
fn while_m_fetches_older_transfers_the_line_says_so_and_a_failure_is_said_there() {
    let mut played = Played {
        sent: sent_of(30),
        hold_more: true,
        ..Default::default()
    }
    .open_at(120, 400);
    played.key("o");
    played.key("m");
    assert_eq!(played.asked(), [said("sent", "after C19")]);
    assert_eq!(played.row_below("On its way"), "Loading…");
    assert_eq!(played.hint, SENT_KEYS, "no m while the call is out");
    played.key("m");
    assert!(played.asked().is_empty(), "one call at a time");
    played.let_go();
    assert_eq!(sent_numbers(&played.screen).len(), 30);
    assert!(!played.screen.contains("Loading…"), "{}", played.screen);
    // Read again: the newest twenty. A press that is refused says why.
    played.key("r");
    assert_eq!(sent_numbers(&played.screen).len(), 20);
    played.refuse_more = Some("this device's store is busy".to_string());
    played.key("m");
    assert_eq!(
        played.row_below("On its way"),
        "Could not load more: this device's store is busy. m more"
    );
    assert_eq!(sent_numbers(&played.screen).len(), 20);
    assert_eq!(played.hint, SENT_KEYS_MORE);
    played.refuse_more = None;
    played.key("m");
    assert_eq!(sent_numbers(&played.screen).len(), 30);
}

/// THE MARK OF THAT SCREEN STAYS WITH ITS TRANSFER, by the network it
/// went to and its number. A transfer sent meanwhile stands first and
/// moves every row down by one: the mark is on the same transfer, the
/// link under the list is its own, and `t` acts on it.
#[test]
fn the_mark_of_what_is_on_its_way_stays_with_its_transfer_after_a_read() {
    let mut played = Played {
        sent: sent_of(5),
        ..Default::default()
    }
    .open_at(120, 60);
    played.key("o");
    played.key("Down");
    played.key("Down");
    assert_eq!(sent_marked(&played.screen), [2]);
    // Another transfer was sent from this device: the newest.
    played.sent.insert(0, progress(5, state::SENT));
    played.key("r");
    assert_eq!(sent_numbers(&played.screen), [5, 4, 3, 2, 1, 0]);
    assert_eq!(sent_marked(&played.screen), [2], "{}", played.screen);
    assert_eq!(link_shown(&played.screen), link_of(&here(), 2));
    played.key("t");
    assert_eq!(
        played.asked(),
        [said("take_back", &format!("{}|2", there()))]
    );
    // (Taken back, it stays listed, and marked.)
    assert_eq!(sent_marked(&played.screen), [2]);
}

/// BY THE NETWORK AND THE NUMBER, NOT BY THE NUMBER ALONE. A transfer to
/// another network, with the like number, stands before the one that is
/// marked: a read leaves the mark on its own transfer, and `t` takes
/// that one back.
#[test]
fn the_mark_of_what_is_on_its_way_is_not_moved_to_a_like_number_of_another_network() {
    let other = api::Progress {
        to_chain: third(),
        ..progress(1, state::SENT)
    };
    // (The newest first: number 1 to the other network, then numbers 1
    // and 0 to this one.)
    let mut played = Played {
        sent: vec![other, progress(1, state::SENT), progress(0, state::SENT)],
        ..Default::default()
    }
    .open_at(120, 60);
    let marked_at = |screen: &str| {
        sent_rows(screen)
            .iter()
            .position(|row| row.starts_with('▸'))
    };
    played.key("o");
    assert_eq!(sent_numbers(&played.screen), [1, 1, 0]);
    played.key("Down");
    assert_eq!(marked_at(&played.screen), Some(1));
    played.key("r");
    assert_eq!(marked_at(&played.screen), Some(1), "{}", played.screen);
    played.key("t");
    assert_eq!(
        played.asked(),
        [said("take_back", &format!("{}|1", there()))]
    );
    assert_eq!(marked_at(&played.screen), Some(1), "{}", played.screen);
}

/// A TRANSFER THAT `m` BROUGHT is past the first page. After a read,
/// which shows the newest twenty again, NOTHING IS MARKED: not the
/// twentieth row, where a mark held to its number would stand. `t`
/// twice takes back one transfer and asks nothing more.
#[test]
fn after_m_and_a_take_back_nothing_is_marked_and_t_again_does_nothing() {
    let mut played = Played {
        sent: sent_of(30),
        ..Default::default()
    }
    .open_at(120, 400);
    played.key("o");
    played.key("m");
    played.key("row:25");
    assert_eq!(sent_marked(&played.screen), [4]);
    played.asked();
    played.key("t");
    assert_eq!(
        played.asked(),
        [said("take_back", &format!("{}|4", there()))]
    );
    // Everything was read again: the newest twenty, and the transfer
    // that was marked is not among them.
    assert_eq!(
        sent_numbers(&played.screen),
        (10..30).rev().collect::<Vec<u64>>()
    );
    assert_eq!(sent_marked(&played.screen), Vec::<u64>::new());
    assert_eq!(played.green, TAKEN_BACK_TEXT);
    assert_eq!(played.hint, SENT_KEYS_NO_ROW_MORE);
    played.key("t");
    assert_eq!(played.asked(), Vec::<(String, String)>::new());
    // ↓ marks a row again, for everyone to see: the place the row had
    // is past the rows shown, so the last of them.
    played.key("Down");
    assert_eq!(sent_marked(&played.screen), [10]);
}

/// KEYS IN FLIGHT, and the row they marked goes away. A transfer `m`
/// brought is marked before the read that shows the one just sent, and
/// that read lists the newest twenty, without it. NOTHING IS MARKED:
/// the mark does not pass to the transfer just sent, as it would where
/// nothing had been marked.
#[test]
fn a_mark_gone_by_the_read_that_shows_the_transfer_sent_leaves_nothing_marked() {
    let mut played = Played {
        sent: sent_of(30),
        announce: true,
        ..Default::default()
    }
    .open_at(120, 400);
    // The older ones are brought: the view holds all thirty.
    played.key("o");
    played.key("m");
    played.key("Esc");
    form_filled(&mut played);
    played.hold_load = Some(played.loads + 1);
    played.key("Enter");
    assert!(played.screen.starts_with("On its way"), "{}", played.screen);
    assert_eq!(sent_numbers(&played.screen).len(), 30);
    assert_eq!(sent_marked(&played.screen), Vec::<u64>::new());
    // ↑ marks the last row: one of those m brought.
    played.key("Up");
    assert_eq!(sent_marked(&played.screen), [0]);
    // The reads come: the newest twenty, the transfer sent first. The
    // marked row is not among them.
    played.let_go();
    assert_eq!(sent_numbers(&played.screen)[..2], [30, 29]);
    assert_eq!(sent_numbers(&played.screen).len(), 20);
    assert_eq!(
        sent_marked(&played.screen),
        Vec::<u64>::new(),
        "{}",
        played.screen
    );
    assert_eq!(link_shown(&played.screen), "");
    played.asked();
    played.key("t");
    assert_eq!(played.asked(), Vec::<(String, String)>::new());
}

#[test]
fn the_days_left_empty_are_seven_and_days_that_are_no_number_are_refused_by_the_form() {
    let mut played = Played::default().open();
    played.key("s");
    played.keys("cfe");
    for _ in 0..3 {
        played.key("Tab");
    }
    played.key("Backspace");
    played.key("Enter");
    assert_eq!(
        played.asked()[0],
        said("send_to", "cfe|||7"),
        "empty: the seven days"
    );
    // Not a number: said in red, and the plugin is not asked.
    played.key("Esc");
    played.key("s");
    for _ in 0..3 {
        played.key("Tab");
    }
    played.keys("x");
    let screen = played.key("Enter").to_string();
    assert_eq!(played.red, "a transfer is given 1 to 22 days to arrive");
    assert!(played.asked().is_empty());
    assert!(
        screen.starts_with("Send to another network"),
        "the form stays: {screen}"
    );
    // A number the plugin refuses (23) is the plugin's to refuse: it is asked.
    played.key("Backspace");
    played.key("Backspace");
    played.keys("23");
    played.refuse = Some("a transfer is given 1 to 22 days to be received".to_string());
    played.key("Enter");
    assert_eq!(played.asked(), [said("send_to", "|||23")]);
    assert_eq!(
        played.red,
        "a transfer is given 1 to 22 days to be received"
    );
}

#[test]
fn a_refused_send_is_shown_in_red_in_the_plugins_words_and_the_form_stays() {
    let mut played = Played {
        refuse: Some("chain: insufficient balance".to_string()),
        ..Default::default()
    }
    .open();
    played.key("s");
    played.keys("cfe");
    played.key("Tab");
    played.keys("999999");
    let screen = played.key("Enter").to_string();
    assert_eq!(played.asked(), [said("send_to", "cfe|999999||7")]);
    // The service's words, without the kind of failure before them.
    assert_eq!(played.red, "insufficient balance");
    assert_eq!(played.green, "");
    assert!(
        screen.starts_with("Send to another network") && screen.contains("999999"),
        "what was typed is still there: {screen}"
    );
    // Not signed in (a session that ended): said as what to do.
    played.refuse = Some(NOT_SIGNED_IN.to_string());
    played.key("Enter");
    assert_eq!(
        played.red,
        "Sign in to send, and to receive what waits for you."
    );
    // A long refusal is shown whole, over as many rows as it needs.
    let long = "This chain does not accept transfers from that chain: its producers have endorsed no channel for it. And one more sentence so that it is longer than the screen is wide, which it now is.";
    played.refuse = Some(long.to_string());
    played.key("Enter");
    assert_eq!(played.red, long);
}

// ---- on its way ----

#[test]
fn on_its_way_says_of_each_transfer_what_this_chain_knows_and_what_can_be_done() {
    let mut no_link = progress(2, state::CAN_TAKE_BACK);
    no_link.has_body = false;
    let mut unknown = progress(5, state::UNKNOWN);
    unknown.problem = "no provider of that chain is entered".to_string();
    let mut home = progress(6, state::SENT);
    (home.locked, home.token_name) = (false, "#12".to_string());
    let rows = vec![
        progress(0, state::SENT),
        progress(1, state::CAN_TAKE_BACK),
        no_link,
        progress(3, state::TAKEN_BACK),
        progress(4, state::NOT_SENT),
        unknown,
        home,
    ];
    let mut played = Played {
        sent: rows,
        ..Default::default()
    }
    .open();
    let screen = played.key("o").to_string();
    assert!(screen.starts_with("On its way"), "{screen}");
    assert_eq!(
        screen
            .lines()
            .filter(|line| line.contains(" to bob   number "))
            .count(),
        7,
        "a row for each: {screen}"
    );
    // (the two steps, the sentence, whether the link is shown)
    let expected: [(&[&str; 2], &str, bool); 7] = [
        (&["(1) Held here done", "(2) Arrived on the other network not known here"], "On its way. It arrives when it is opened on the other network.", true),
        (&["(1) Held here done", "(2) Arrived on the other network not received in time"], "It did not arrive in time and was cancelled there. t takes it back.", false),
        (&["(1) Held here done", "(2) Arrived on the other network not received in time"], "It did not arrive in time and was cancelled there. To take it back you need the device it was sent from.", false),
        (&["(1) Held here done", "(2) Arrived on the other network not received in time"], "It did not arrive in time, and you took it back.", false),
        (&["(1) Held here not known", "(2) Arrived on the other network not known here"], "Not shown as sent yet. r reads again.", false),
        (&["(1) Held here not known", "(2) Arrived on the other network not known here"], "Whether it was sent could not be read: no provider of that chain is entered", false),
        (&["(1) On its way home from here done", "(2) Arrived on the other network not known here"], "On its way. It arrives when it is opened on the other network.", true),
    ];
    for (at, (two, sentence, link)) in expected.into_iter().enumerate() {
        let screen = played.screen.clone();
        assert_eq!(
            played.row_with("▸"),
            format!(
                "▸ 10.00 {} to bob number {at}",
                if at == 6 { "#12" } else { "cfe" }
            )
        );
        assert_eq!(steps(&screen), two, "transfer {at}:\n{screen}");
        // (A sentence is laid out by the screen's width: it may take two rows.)
        assert!(
            words(&screen).contains(sentence),
            "transfer {at}:\n{screen}"
        );
        // THE LINK is printed only while it can still be received with it.
        assert_eq!(
            screen.contains("/receive?from="),
            link,
            "transfer {at}:\n{screen}"
        );
        assert_eq!(words(&screen).contains("Anyone can receive it on the other network with this link, until then. Keep the link: without it the transfer can be neither received nor taken back."), link);
        played.key("Down");
    }
    assert!(
        played.asked().is_empty(),
        "looking asks nothing but to read"
    );
    // Nothing sent: said.
    played.sent.clear();
    assert!(played
        .key("r")
        .contains("  Nothing you sent from this device is on its way."));
}

#[test]
fn the_link_under_on_its_way_can_be_copied_whole_on_a_narrow_screen() {
    let mut played = Played {
        sent: vec![progress(0, state::SENT)],
        ..Default::default()
    }
    .open_at(120, 40);
    played.key("o");
    for cols in [40u16, 57, 80, 120] {
        let screen = played.resize(cols, 40).to_string();
        let link = link_of(&here(), 0);
        // FROM THE FIRST COLUMN, in rows as wide as the screen, nothing
        // before and nothing between: the rows joined are the link.
        let rows: Vec<&str> = screen
            .lines()
            .skip_while(|line| !line.starts_with("/receive?"))
            .take_while(|line| !line.is_empty())
            .collect();
        assert_eq!(rows.concat(), link, "{cols} columns:\n{screen}");
        assert_eq!(rows.len(), link.len().div_ceil(cols as usize));
        assert!(
            rows[..rows.len() - 1]
                .iter()
                .all(|row| row.chars().count() == cols as usize),
            "every row but the last is as wide as the screen"
        );
        // And it reads back as what it is.
        assert_eq!(
            link_parts(&rows.concat()),
            Some((here(), 0, BODY.to_string()))
        );
    }
}

#[test]
fn t_takes_back_the_selected_transfer_and_a_refusal_is_shown_in_red() {
    let mut played = Played {
        sent: vec![progress(0, state::SENT), progress(1, state::CAN_TAKE_BACK)],
        ..Default::default()
    }
    .open();
    played.key("o");
    played.key("Down");
    let screen = played.key("t").to_string();
    assert_eq!(
        played.asked(),
        [said("take_back", &format!("{}|1", there()))]
    );
    assert_eq!(played.green, TAKEN_BACK_TEXT);
    // Read again: it is shown as taken back.
    assert_eq!(
        played.row_below("(2) "),
        "It did not arrive in time, and you took it back.",
        "{screen}"
    );
    // One that cannot be taken back: the plugin's words, in red; it is asked all the same.
    played.key("Up");
    let not_yet = "That transfer cannot be taken back yet: it has not been voided on the other chain, or this chain has not been told. Until it expires it can still be received there.";
    played.refuse = Some(not_yet.to_string());
    played.key("t");
    assert_eq!(
        played.asked(),
        [said("take_back", &format!("{}|0", there()))]
    );
    assert_eq!((played.red.as_str(), played.green.as_str()), (not_yet, ""));
    // The chain's refusal.
    played.refuse = Some("chain: the token's issuer has frozen it".to_string());
    played.key("t");
    assert_eq!(played.red, "the token's issuer has frozen it");
}

// ---- received and waiting ----

#[test]
fn a_waiting_transfer_shows_what_its_link_says_and_how_far_it_is_on_the_row_below() {
    let state_of = |said: &str| waiting(0, said);
    let mut unknown = state_of(state::UNKNOWN);
    unknown.problem =
        "no provider of that chain is entered: enter one in the Relay app".to_string();
    let cases: Vec<(api::Waiting, &str)> = vec![
        (state_of(state::RECEIVED), "Received."),
        (state_of(state::READY), "Ready: Enter receives it."),
        (state_of(state::WAITING), "Sent only a moment ago: it can be received shortly."),
        (state_of(state::EXPIRED), "Expired, not received. v voids it; its sender then takes it back."),
        (state_of(state::VOIDED), "Cancelled: it was not received in time. Its sender takes it back."),
        (state_of(state::LOST), "Expired, and the time to void it has passed."),
        (state_of(state::NOT_SENT), "That network knows no such transfer."),
        (state_of(state::NOT_RECEIVED), "Not received here yet. p enters that network's address, to see more and to receive it."),
        (unknown, "Not known: no provider of that chain is entered: enter one in the Relay app"),
    ];
    let mut played = Played::default().open();
    played.key("w");
    for (row, sentence) in cases {
        played.waiting = vec![row.clone()];
        let screen = played.key("r").to_string();
        assert_eq!(
            played.row_with("▸"),
            "▸ 10.00 #12 for bob number 0",
            "{screen}"
        );
        assert_eq!(
            played.rows_below("▸", 2),
            sentence,
            "{}:\n{screen}",
            row.state
        );
        assert_eq!(
            played.row_below("▸"),
            "From: name not confirmed yet · address not known",
            "{screen}"
        );
    }
    // WHAT THE BRIDGE WOULD REFUSE takes the place of the state.
    let mut refused = waiting(1, state::READY);
    refused.refused = "its receiver is not an account here".to_string();
    // A LINK WITHOUT A BODY says so; a NOTICE is named as one.
    let bare = api::Waiting {
        from_chain: there(),
        seq: 2,
        state: state::READY.to_string(),
        kept: true,
        ..Default::default()
    };
    let notice = api::Waiting {
        from_chain: there(),
        seq: 3,
        state: state::READY.to_string(),
        kept: true,
        has_body: true,
        ..Default::default()
    };
    played.waiting = vec![refused, bare, notice];
    let screen = played.key("r").to_string();
    assert_eq!(
        played.rows_below("number 1", 2),
        "The bridge would refuse it: its receiver is not an account here.",
        "{screen}"
    );
    assert_eq!(played.row_with("number 2"), "number 2");
    assert_eq!(played.rows_below("number 2", 2), "This link is incomplete: it does not say what the transfer is, so it cannot be received from here.");
    assert_eq!(played.row_with("number 3"), "number 3");
    assert_eq!(played.rows_below("number 3", 2), "Not a transfer: that network's word that a transfer sent from here did not arrive in time.");
    assert!(
        words(&screen).contains(
            "Enter receives one, in two steps: it is received here, then taken into your balance."
        ),
        "{screen}"
    );
    // Nothing: said, with how one is opened.
    played.waiting.clear();
    let screen = played.key("r").to_string();
    assert!(
        screen.contains("  Nothing.")
            && screen.contains("  No transfer you were given is waiting. l opens one by its link."),
        "{screen}"
    );
}

#[test]
fn enter_takes_what_arrived_or_receives_with_the_kept_link_and_v_voids_and_f_forgets() {
    let mut played = Played {
        deposits: vec![deposit()],
        waiting: vec![
            waiting(4, state::READY),
            waiting(5, state::EXPIRED),
            waiting(6, state::READY),
        ],
        ..Default::default()
    }
    .open();
    // (It opened here: something arrived.) The deposit first: Enter takes it.
    played.key("Enter");
    assert_eq!(played.asked(), [said("take", "12")]);
    assert_eq!(played.green, "10.00 #12 is in your balance.");
    assert!(played.screen.contains("  Nothing."), "{}", played.screen);
    // (The row is gone: nothing is marked. The mark does not move down
    // to the transfers by itself; ↓ marks the row at its place now.)
    assert!(!played.screen.contains('▸'), "{}", played.screen);
    played.key("Down");
    // THE TRANSFER: Enter receives it, by its chain and number, WITH NO
    // BODY: the plugin has the link's.
    assert_eq!(played.row_with("▸"), "▸ 10.00 #12 for bob number 4");
    played.key("Enter");
    assert_eq!(
        played.asked(),
        [said("receive", &format!("{}|4|", there()))]
    );
    assert_eq!(
        (played.green.as_str(), played.red.as_str()),
        (RECEIVED_TEXT, "")
    );
    assert!(
        !played.screen.contains("…   number 4"),
        "it is off the list: {}",
        played.screen
    );
    // (Its row is gone, and again nothing is marked: not the next
    // transfer. ↓ marks that one.)
    assert!(!played.screen.contains('▸'), "{}", played.screen);
    played.key("Down");
    // v VOIDS the expired one: the plugin is asked, with the chain and the number.
    assert_eq!(played.row_with("▸"), "▸ 10.00 #12 for bob number 5");
    played.key("v");
    assert_eq!(played.asked(), [said("void", &format!("{}|5", there()))]);
    assert_eq!(
        played.green,
        "Cancelled. The network it came from is told, and its sender can then take it back there."
    );
    assert_eq!(
        played.rows_below("number 5", 2),
        "Cancelled: it was not received in time. Its sender takes it back."
    );
    // f FORGETS the next.
    played.key("Down");
    played.key("f");
    assert_eq!(
        played.asked(),
        [said("forget_link", &format!("{}|6", there()))]
    );
    assert_eq!(
        played.green,
        "Transfer number 6 is no longer shown here. It can still be received by its link."
    );
    assert!(
        !played.screen.contains("…   number 6"),
        "its row is gone: {}",
        played.screen
    );
}

#[test]
fn a_refusal_of_a_receive_a_void_or_a_take_is_shown_in_red_in_its_own_words() {
    let mut played = Played {
        deposits: vec![deposit()],
        waiting: vec![waiting(4, state::READY)],
        ..Default::default()
    }
    .open();
    played.refuse = Some("chain: the receiver rejects this token".to_string());
    played.key("Enter");
    assert_eq!(played.asked(), [said("take", "12")]);
    assert_eq!(played.red, "the receiver rejects this token");
    played.key("Down");
    for (sentence, shown) in [
        ("This link is not that transfer's: it may be the link of another transfer.", "This link is not that transfer's: it may be the link of another transfer."),
        ("no-provider: no provider of chain bbbbbbbb is entered: enter the host of a network that runs it", "no-provider: no provider of chain bbbbbbbb is entered: enter the host of a network that runs it"),
        ("The bridge would refuse it: the token's issuer has frozen it.", "The bridge would refuse it: the token's issuer has frozen it."),
        ("declined: you did not approve the transaction", "you did not approve the transaction"),
    ] {
        played.refuse = Some(sentence.to_string());
        played.key("Enter");
        assert_eq!(played.asked(), [said("receive", &format!("{}|4|", there()))]);
        assert_eq!((played.red.as_str(), played.green.as_str()), (shown, ""));
        assert!(played.screen.contains("number 4"), "it still waits");
    }
    played.refuse =
        Some("the message has not expired: the service it is for can still accept it".to_string());
    played.key("v");
    assert_eq!(played.asked(), [said("void", &format!("{}|4", there()))]);
    assert_eq!(
        played.red,
        "the message has not expired: the service it is for can still accept it"
    );
}

// ---- a link ----

#[test]
fn a_link_gives_the_chain_the_number_and_the_body() {
    let parts = Some((here(), 7, BODY.to_string()));
    // A full URL, as the sender's page shows it; the bare path; the query alone.
    assert_eq!(
        link_parts(&format!(
            "https://bridge.chain-b.example/receive?from={}&n=7&body={BODY}",
            here()
        )),
        parts
    );
    // (The same link as the terminal writes it: the bridge's place in the network's Home.)
    assert_eq!(
        link_parts(&format!(
            "https://home.chain-b.example/@bridge/receive?from={}&n=7&body={BODY}",
            here()
        )),
        parts
    );
    assert_eq!(
        link_parts(&format!("/receive?from={}&n=7&body={BODY}", here())),
        parts
    );
    assert_eq!(
        link_parts(&format!("from={}&n=7&body={BODY}", here())),
        parts
    );
    // Copied with a space or a line end around it; its parts in another order.
    assert_eq!(
        link_parts(&format!("  /receive?from={}&n=7&body={BODY}\n", here())),
        parts
    );
    assert_eq!(
        link_parts(&format!("/receive?body={BODY}&n=7&from={}", here())),
        parts
    );
    // WITHOUT A BODY: the chain and the number, and no body.
    assert_eq!(
        link_parts(&format!("/receive?from={}&n=7", here())),
        Some((here(), 7, String::new()))
    );
    assert_eq!(
        link_parts(&format!("/receive?from={}&n=7&body=", here())),
        Some((here(), 7, String::new()))
    );
    // NOT A LINK: no number; a number that is none; no chain; nothing of it.
    assert_eq!(
        link_parts(&format!("/receive?from={}&body={BODY}", here())),
        None
    );
    assert_eq!(
        link_parts(&format!("/receive?from={}&n=seven&body={BODY}", here())),
        None
    );
    assert_eq!(link_parts(&format!("/receive?n=7&body={BODY}")), None);
    assert_eq!(link_parts("the link bob sent me"), None);
    assert_eq!(link_parts(""), None);
    // (What the chain's id must be is the plugin's to say: the view passes on what is there.)
    assert_eq!(
        link_parts("/receive?from=bbbb&n=1"),
        Some(("bbbb".to_string(), 1, String::new()))
    );
}

#[test]
fn l_opens_one_field_for_a_pasted_link_and_the_transfer_is_kept_and_selected() {
    let mut played = Played {
        waiting: vec![waiting(0, state::READY)],
        found: Some(waiting(9, state::READY)),
        ..Default::default()
    }
    .open();
    played.key("w");
    let screen = played.key("l").to_string();
    assert_eq!(
        played.hint,
        "paste the link the sender gave you   Enter open   Esc cancel"
    );
    // ONE FIELD.
    assert!(screen.contains("Open a transfer by its link"), "{screen}");
    assert_eq!(
        screen
            .lines()
            .filter(|line| line.starts_with("  Link   "))
            .count()
            + screen.lines().filter(|line| *line == "  Link").count(),
        1,
        "{screen}"
    );
    let link = format!(
        "https://bridge.chain-b.example/receive?from={}&n=9&body={BODY}",
        there()
    );
    let screen = played.keys(&link).to_string();
    assert!(
        words(&screen).contains(&format!("Link {}", &link[..60])),
        "what is pasted is shown: {screen}"
    );
    assert!(played.asked().is_empty());
    played.key("Enter");
    // KEPT: the plugin is given the three parts, the body as the link has it.
    assert_eq!(
        played.asked(),
        [said("add_link", &format!("{}|9|{BODY}", there()))]
    );
    assert_eq!(
        played.row_with("▸"),
        "▸ 10.00 #12 for bob number 9",
        "the new one is selected:\n{}",
        played.screen
    );
    assert!(!played.screen.contains("Open a transfer by its link"));
    assert_eq!((played.red.as_str(), played.green.as_str()), ("", ""));
    assert!(
        played
            .hint
            .starts_with("Enter take or receive   l open a link"),
        "{}",
        played.hint
    );
    // Enter now receives it.
    played.key("Enter");
    assert_eq!(
        played.asked(),
        [said("receive", &format!("{}|9|", there()))]
    );
}

/// What the view says of a link that is kept and whose transfer the list
/// does not show.
const KEPT_NOT_LISTED: &str = "Kept. It is not among the transfers listed here.";

/// The numbers of the transfers given that the screen lists, in order.
fn given(screen: &str) -> Vec<String> {
    screen
        .lines()
        .filter(|line| line.contains("for bob"))
        .map(|line| line.rsplit(' ').next().unwrap_or_default().to_string())
        .collect()
}

#[test]
fn a_link_whose_transfer_is_not_among_those_listed_leaves_nothing_marked() {
    // Twenty transfers were given, as many as the screen lists, and
    // three deposits arrived. The link's transfer is kept after them.
    let mut played = Played {
        deposits: deposits_of(3),
        waiting: (1..=20).map(|seq| waiting(seq, state::READY)).collect(),
        found: Some(waiting(30, state::READY)),
        ..Default::default()
    }
    .open_at(120, 200);
    assert_eq!(given(&played.screen).len(), 20);
    // (A deposit is taken first: nothing is marked, and its place is
    // known for ↑ and ↓.)
    played.key("row:1");
    played.key("Enter");
    assert_eq!(played.asked(), [said("take", "2")]);
    // l, the link, Enter: it is kept.
    played.key("l");
    played.keys(&link_of(&there(), 30));
    played.key("Enter");
    assert_eq!(
        played.asked(),
        [said("add_link", &format!("{}|30|{BODY}", there()))]
    );
    assert_eq!(played.waiting.len(), 21);
    // The list that was read does not hold it: the same twenty are
    // listed. NOTHING IS MARKED: not the first row of the screen, and
    // not the first transfer.
    assert!(!played.screen.contains("Open a transfer by its link"));
    assert_eq!(given(&played.screen).len(), 20);
    assert!(!given(&played.screen).contains(&"30".to_string()));
    assert_eq!(
        marked(&played.screen),
        Vec::<String>::new(),
        "{}",
        played.screen
    );
    // AND THE VIEW SAYS SO: the link is kept, and its transfer is not
    // one of those listed. The line of keys names the arrows, and no key
    // of a row.
    assert_eq!(played.green, KEPT_NOT_LISTED);
    assert_eq!(played.red, "");
    assert_eq!(played.hint, RECEIVED_KEYS_NO_ROW);
    // Enter takes nothing and receives nothing; nor do v and f act.
    played.key("Enter");
    played.key("v");
    played.key("f");
    assert_eq!(played.asked(), Vec::<(String, String)>::new());
    // (Nothing is marked for another reason than a row gone: ↓ marks
    // the screen's first row, not the place of the deposit taken.)
    played.key("Down");
    assert_eq!(
        marked(&played.screen),
        ["▸ 1.00 #1 Enter take into balance"]
    );
}

/// THE WANT OF A LINK'S TRANSFER ENDS WITH THE FIRST READ THAT BEGAN
/// AFTER THE LINK WAS KEPT. A later read that happens to show the
/// transfer marks nothing: the person may be anywhere on the screen by
/// then, and a mark that comes by itself is a row Enter acts on.
#[test]
fn a_link_not_listed_is_not_marked_by_a_later_read_that_shows_it() {
    let mut played = Played {
        waiting: (1..=20).map(|seq| waiting(seq, state::READY)).collect(),
        found: Some(waiting(30, state::READY)),
        ..Default::default()
    }
    .open_at(120, 200);
    played.key("w");
    played.key("l");
    played.keys(&link_of(&there(), 30));
    played.key("Enter");
    // The read that followed does not hold it: nothing is marked, and
    // the view says that it is kept and not listed.
    assert!(!given(&played.screen).contains(&"30".to_string()));
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    assert_eq!(played.green, KEPT_NOT_LISTED);
    // A transfer listed is received elsewhere, and everything is read
    // again: the new one is among the twenty now. IT IS NOT MARKED, and
    // Enter receives nothing.
    played.waiting.remove(0);
    client::request(view, PLUGIN, 0, "transfers_changed", psio::to_pssz(&()));
    played.serve();
    assert_eq!(given(&played.screen).len(), 20);
    assert!(given(&played.screen).contains(&"30".to_string()));
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    played.asked();
    played.key("Enter");
    assert_eq!(played.asked(), Vec::<(String, String)>::new());
}

/// THE SENTENCE IS SAID ALSO WHERE THE PERSON MARKED A ROW MEANWHILE,
/// and where a field of that screen is open: it moves no mark and closes
/// no field.
#[test]
fn a_link_not_listed_is_said_with_a_row_marked_and_with_a_field_open() {
    let mut played = Played {
        waiting: (1..=20).map(|seq| waiting(seq, state::READY)).collect(),
        found: Some(waiting(30, state::READY)),
        ..Default::default()
    }
    .open_at(120, 200);
    played.key("w");
    // A link is kept; the read that follows is held back, and ↓ marks
    // a row meanwhile.
    played.key("l");
    played.keys(&link_of(&there(), 30));
    played.hold_load = Some(played.loads + 1);
    played.key("Enter");
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    played.key("Down");
    assert_eq!(played.row_with("▸"), "▸ 10.00 #12 for bob number 1");
    assert_eq!(played.green, "");
    // The read comes and does not show the link's transfer: it is said,
    // and the mark stays where the person put it.
    played.let_go();
    assert_eq!(played.green, KEPT_NOT_LISTED);
    assert_eq!(played.row_with("▸"), "▸ 10.00 #12 for bob number 1");
    // Another link; this time the person opens the link's field again
    // and types before the read comes.
    played.found = Some(waiting(31, state::READY));
    played.key("l");
    played.keys(&link_of(&there(), 31));
    played.hold_load = Some(played.loads + 1);
    played.key("Enter");
    played.key("l");
    played.keys("/rec");
    assert_eq!(played.green, "");
    // It is said, and the field stays open with what was typed.
    played.let_go();
    assert_eq!(played.green, KEPT_NOT_LISTED);
    assert!(
        played.screen.starts_with("Open a transfer by its link"),
        "{}",
        played.screen
    );
    // (Under the field's heading, over the field: the field is first on
    // its screen.)
    assert_eq!(
        played.row_below("Open a transfer by its link"),
        KEPT_NOT_LISTED
    );
    assert_eq!(
        played.rows_below("Open a transfer by its link", 2),
        "Link /rec"
    );
}

/// A READ THAT WAS OUT WHEN THE LINK WAS KEPT, and does not show its
/// transfer, leaves it wanted: the read that began after the link was
/// kept is the one that marks it, or says that it is not listed.
#[test]
fn a_read_that_was_out_when_a_link_was_kept_leaves_its_transfer_wanted() {
    let mut played = Played {
        waiting: (1..=20).map(|seq| waiting(seq, state::READY)).collect(),
        found: Some(waiting(30, state::READY)),
        announce: true,
        ..Default::default()
    }
    .open_at(120, 200);
    played.key("w");
    played.key("l");
    played.keys(&link_of(&there(), 30));
    // Enter keeps it. The plugin says that something changed before it
    // answers: the view's read on that word is out when the link is
    // kept, and is held back here.
    let out = played.loads + 1;
    played.hold_load = Some(out);
    played.key("Enter");
    assert_eq!(played.loads, out);
    // THAT READ COMES, and the one that began after the link was kept is
    // held back in its turn. The first does not show the transfer (it
    // is the twenty-first): nothing is marked, and nothing is said yet.
    played.let_go_until(out + 1);
    assert_eq!(played.loads, out + 1);
    assert!(!given(&played.screen).contains(&"30".to_string()));
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    assert_eq!(played.green, "");
    // Meanwhile a transfer listed is received elsewhere. THE READ THAT
    // BEGAN AFTER THE LINK WAS KEPT shows the new one, and marks it.
    played.waiting.remove(0);
    played.let_go();
    assert!(given(&played.screen).contains(&"30".to_string()));
    assert_eq!(played.row_with("▸"), "▸ 10.00 #12 for bob number 30");
    assert_eq!(played.green, "");
}

/// KEYS IN FLIGHT: an arrow, then Enter, and the read that shows the
/// link's transfer lands between the two. Enter acts on the row the
/// arrow marked, and on no other.
#[test]
fn an_arrow_and_enter_with_the_read_landing_between_act_on_the_arrows_row() {
    let mut played = Played {
        deposits: deposits_of(2),
        waiting: vec![waiting(4, state::READY), waiting(5, state::READY)],
        found: Some(waiting(9, state::READY)),
        announce: true,
        ..Default::default()
    }
    .open_at(120, 60);
    played.key("l");
    played.keys(&link_of(&there(), 9));
    played.hold_load = Some(played.loads + 1);
    played.key("Enter");
    played.asked();
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    // ↓ marks the screen's first row, a deposit.
    played.key("Down");
    assert_eq!(
        marked(&played.screen),
        ["▸ 1.00 #1 Enter take into balance"]
    );
    // The read lands, and the one after it: the new transfer is listed.
    // The mark has not moved to it.
    played.let_go();
    assert_eq!(given(&played.screen), ["4", "5", "9"]);
    assert_eq!(
        marked(&played.screen),
        ["▸ 1.00 #1 Enter take into balance"]
    );
    // Enter takes that deposit. It does not receive the link's transfer.
    played.key("Enter");
    assert_eq!(played.asked(), [said("take", "1")]);
}

/// A LINK'S TRANSFER OPENS NO SCREEN: where the person left the list
/// before the read that shows it came, the screen they are on stays; and
/// nothing is said there of a transfer that is not listed.
#[test]
fn a_read_that_lands_on_another_screen_marks_and_says_nothing_of_a_link() {
    let mut played = Played {
        waiting: (1..=19).map(|seq| waiting(seq, state::READY)).collect(),
        found: Some(waiting(25, state::READY)),
        ..Default::default()
    }
    .open_at(120, 200);
    let on_the_menu = |played: &Played| {
        assert!(
            played.screen.contains("  s   Send to another network")
                && !played.screen.contains("Waiting for you"),
            "{}",
            played.screen
        );
        assert_eq!(played.green, "");
    };
    // A link is kept, and the read that follows is held back. Esc leaves
    // the list for the menu. The read comes and shows the transfer (the
    // twentieth listed): the menu stays.
    played.key("w");
    played.key("l");
    played.keys(&link_of(&there(), 25));
    played.hold_load = Some(played.loads + 1);
    played.key("Enter");
    played.key("Esc");
    on_the_menu(&played);
    played.let_go();
    on_the_menu(&played);
    assert_eq!(
        played.row_with("  w   "),
        "w Received, not yet in your balance 20 you were given"
    );
    // Another, which the list does not show (the twenty-first): the
    // menu stays, and nothing is said over it.
    played.found = Some(waiting(30, state::READY));
    played.key("w");
    played.key("l");
    played.keys(&link_of(&there(), 30));
    played.hold_load = Some(played.loads + 1);
    played.key("Enter");
    played.key("Esc");
    played.let_go();
    on_the_menu(&played);
    assert_eq!(
        played.row_with("  w   "),
        "w Received, not yet in your balance 20 or more you were given"
    );
    // Back on the list its first row is marked, as ever.
    played.key("w");
    assert_eq!(played.row_with("▸"), "▸ 10.00 #12 for bob number 1");
}

/// WHAT THE VIEW SAYS IS SEEN ON AN ORDINARY TERMINAL (80 by 24): it
/// stands under the screen's heading, before the rows. Twenty transfers
/// take more lines than such a screen has, and the view does not scroll:
/// said under them, nothing of it would be seen. AND A FIELD THAT IS
/// TYPED INTO IS ON THAT SCREEN, for the same reason: it stands first,
/// before the lists, with the cursor in it.
#[test]
fn what_the_view_says_is_seen_on_a_screen_of_24_rows() {
    let mut played = Played {
        sent: (0..20).map(|seq| progress(seq, state::SENT)).collect(),
        waiting: (1..=20).map(|seq| waiting(seq, state::READY)).collect(),
        found: Some(waiting(30, state::READY)),
        ..Default::default()
    }
    .open_at(80, 24);
    const FIRST: &str = "Received, not yet in your balance";
    const LINK: &str = "Open a transfer by its link";
    const ADDRESS: &str = "Where that network is";
    // The row of the screen a field is on.
    let row_of = |screen: &str, field: &str| {
        screen
            .lines()
            .position(|line| line.starts_with(field))
            .unwrap_or_else(|| panic!("no row of the screen has the field “{field}”:\n{screen}"))
            as u16
    };
    // (The list is longer than the screen: its last rows are not on it.
    // The marked row is.)
    played.key("w");
    assert_eq!(played.screen.lines().count(), 24);
    assert!(
        played.screen.contains("number 1") && !played.screen.contains("number 20"),
        "{}",
        played.screen
    );
    assert_eq!(played.row_with("▸"), "▸ 10.00 #12 for bob number 1");
    // THE LINK'S FIELD IS ON THIS SCREEN: it opens first on it, before
    // the lists, and the cursor is in it. (Under the twenty rows it was
    // typed into below the screen.)
    let screen = played.key("l").to_string();
    assert_eq!(screen.lines().count(), 24);
    assert!(screen.starts_with(LINK), "{screen}");
    assert_eq!(row_of(&screen, "  Link"), 1, "{screen}");
    assert_eq!(played.cursor, Some((9, 1)), "{screen}");
    // (The lists follow it, each under its heading.)
    assert!(
        screen.contains(FIRST) && screen.contains("number 1"),
        "{screen}"
    );
    // What is pasted is seen there.
    let link = link_of(&there(), 30);
    let screen = played.keys(&link).to_string();
    assert!(
        screen
            .lines()
            .nth(1)
            .is_some_and(|row| row.starts_with(&format!("  Link   {}", &link[..60]))),
        "{screen}"
    );
    // A link is kept, and its transfer is not among those listed: the
    // sentence that says so is the row under the heading.
    played.key("Enter");
    assert_eq!(played.green, KEPT_NOT_LISTED, "{}", played.screen);
    assert!(played.screen.starts_with(FIRST), "{}", played.screen);
    assert_eq!(played.row_below(FIRST), KEPT_NOT_LISTED);
    // A refusal, in red: what is typed is no link. The field stays open,
    // and the refusal stands under the field's heading, over what was
    // typed, with the cursor after it.
    played.key("l");
    played.keys("x");
    played.key("Enter");
    let no_link = "that is not a transfer's link: paste the whole link the sender gave you";
    assert_eq!(played.red, no_link, "{}", played.screen);
    assert!(played.screen.starts_with(LINK), "{}", played.screen);
    assert_eq!(played.row_below(LINK), no_link);
    assert_eq!(
        played.screen.lines().nth(2),
        Some("  Link   x"),
        "{}",
        played.screen
    );
    assert_eq!(played.cursor, Some((10, 2)), "{}", played.screen);
    // THE FIELD OF A NETWORK'S ADDRESS, likewise: on a transfer's row p
    // opens it first on the screen, the cursor is in it, and what is
    // typed is seen.
    played.key("Esc");
    played.key("Down");
    let screen = played.key("p").to_string();
    assert_eq!(screen.lines().count(), 24);
    assert!(screen.starts_with(ADDRESS), "{screen}");
    let row = row_of(&screen, "  Root host");
    assert_eq!(played.cursor, Some((14, row)), "{screen}");
    assert!(
        screen.contains(FIRST) && screen.contains("number 1"),
        "{screen}"
    );
    let screen = played.keys("new.example").to_string();
    assert_eq!(
        screen.lines().nth(row as usize),
        Some("  Root host   new.example"),
        "{screen}"
    );
    assert_eq!(played.cursor, Some((25, row)), "{screen}");
    // And on the screen of what is on its way, with twenty listed: that
    // it was sent is said under the heading, and the row of what was
    // sent, marked, is on the screen.
    played.key("Esc");
    played.key("Esc");
    form_filled(&mut played);
    played.key("Enter");
    assert!(played.screen.starts_with("On its way"), "{}", played.screen);
    assert!(
        played.row_with("▸").contains("number 20"),
        "{}",
        played.screen
    );
    assert!(
        played
            .row_below("On its way")
            .starts_with("Sent 10 cfe to bob@chain-b.example"),
        "{}",
        played.screen
    );
    assert!(played
        .green
        .starts_with("Sent 10 cfe to bob@chain-b.example"));
}

#[test]
fn a_link_kept_while_a_read_is_out_is_marked_by_the_read_that_shows_it() {
    let mut played = Played {
        deposits: deposits_of(2),
        waiting: vec![waiting(4, state::READY), waiting(5, state::READY)],
        found: Some(waiting(9, state::READY)),
        announce: true,
        ..Default::default()
    }
    .open_at(120, 60);
    played.key("l");
    played.keys(&link_of(&there(), 9));
    // Enter keeps it. AS THE PLUGIN DOES, it says that something changed
    // before it answers: the view reads on that word, and that read is
    // out when the answer comes. It is held back here.
    played.hold_load = Some(played.loads + 1);
    played.key("Enter");
    assert_eq!(
        played.asked(),
        [said("add_link", &format!("{}|9|{BODY}", there()))]
    );
    // The lists on the screen are from before the link was kept: the new
    // transfer is not on it. NOTHING IS MARKED meanwhile: not the first
    // transfer, which Enter would receive.
    assert!(!played.screen.contains("Open a transfer by its link"));
    assert_eq!(given(&played.screen), ["4", "5"]);
    assert_eq!(
        marked(&played.screen),
        Vec::<String>::new(),
        "{}",
        played.screen
    );
    played.key("Enter");
    assert_eq!(played.asked(), Vec::<(String, String)>::new());
    // The read comes, and the one that follows it: the mark is on the
    // new transfer, and Enter receives that one.
    played.let_go();
    assert_eq!(given(&played.screen), ["4", "5", "9"]);
    assert_eq!(played.row_with("▸"), "▸ 10.00 #12 for bob number 9");
    played.key("Enter");
    assert_eq!(
        played.asked(),
        [said("receive", &format!("{}|9|", there()))]
    );
}

#[test]
fn a_row_marked_before_the_read_that_shows_a_new_link_keeps_the_mark() {
    let mut played = Played {
        deposits: deposits_of(2),
        waiting: vec![waiting(4, state::READY), waiting(5, state::READY)],
        found: Some(waiting(9, state::READY)),
        announce: true,
        ..Default::default()
    }
    .open_at(120, 60);
    played.key("l");
    played.keys(&link_of(&there(), 9));
    played.hold_load = Some(played.loads + 1);
    played.key("Enter");
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    // Before the read comes, the person marks a row. (No row went away,
    // so no place is known: ↑ marks the screen's last row, which is the
    // second transfer listed.)
    played.key("Up");
    assert_eq!(played.row_with("▸"), "▸ 10.00 #12 for bob number 5");
    // The read shows the new transfer, under that one. The mark stays
    // where the person put it; it does not jump to the new transfer.
    played.let_go();
    assert_eq!(given(&played.screen), ["4", "5", "9"]);
    assert_eq!(played.row_with("▸"), "▸ 10.00 #12 for bob number 5");
}

#[test]
fn a_row_taken_before_the_read_that_shows_a_new_link_leaves_nothing_marked() {
    let mut played = Played {
        deposits: deposits_of(2),
        waiting: vec![waiting(4, state::READY), waiting(5, state::READY)],
        found: Some(waiting(9, state::READY)),
        announce: true,
        ..Default::default()
    }
    .open_at(120, 60);
    played.key("l");
    played.keys(&link_of(&there(), 9));
    played.hold_load = Some(played.loads + 1);
    played.key("Enter");
    played.asked();
    // Before the read comes, the person marks the second deposit and
    // takes it.
    played.key("row:1");
    played.key("Enter");
    assert_eq!(played.asked(), [said("take", "2")]);
    // The read shows the new transfer, and the deposit no longer.
    // NOTHING IS MARKED: the mark of a row that went away does not pass
    // to the link's transfer either, and Enter again receives nothing.
    played.let_go();
    assert_eq!(listed(&played.screen, TAKE), ["#1"]);
    assert_eq!(given(&played.screen), ["4", "5", "9"]);
    assert_eq!(
        marked(&played.screen),
        Vec::<String>::new(),
        "{}",
        played.screen
    );
    played.key("Enter");
    assert_eq!(played.asked(), Vec::<(String, String)>::new());
}

#[test]
fn a_link_shown_to_somebody_signed_out_meanwhile_is_marked_where_it_stands() {
    let mut played = Played {
        deposits: deposits_of(2),
        waiting: vec![waiting(4, state::READY)],
        found: Some(api::Waiting {
            kept: false,
            ..waiting(9, state::READY)
        }),
        ..Default::default()
    }
    .open_at(120, 60);
    // The account was signed out elsewhere: the lists of the last read
    // are still on the screen. A link is opened: it is shown, not kept.
    played.signed_out = true;
    played.key("l");
    played.keys(&link_of(&there(), 9));
    played.key("Enter");
    assert_eq!(
        played.green,
        "Sign in to keep it in this list, and to receive it."
    );
    // It stands under the transfers listed, AND IS MARKED THERE: not the
    // screen's first row, which is a deposit.
    assert_eq!(given(&played.screen), ["4", "9"]);
    assert_eq!(played.row_with("▸"), "▸ 10.00 #12 for bob number 9");
}

/// f ON A TRANSFER THAT IS ONLY SHOWN takes its row from the screen, and
/// NOTHING IS MARKED then, as after any row that went away: a read that
/// brings rows later marks none of them by itself. f on another row
/// leaves the shown one where it is.
#[test]
fn f_on_a_transfer_that_is_only_shown_leaves_nothing_marked() {
    let mut played = Played {
        deposits: deposits_of(2),
        waiting: vec![waiting(4, state::READY)],
        found: Some(api::Waiting {
            kept: false,
            ..waiting(9, state::READY)
        }),
        ..Default::default()
    }
    .open_at(120, 60);
    // The account was signed out elsewhere, and a link is opened: it is
    // shown under the transfer listed, and marked.
    played.signed_out = true;
    played.key("l");
    played.keys(&link_of(&there(), 9));
    played.key("Enter");
    assert_eq!(given(&played.screen), ["4", "9"]);
    assert_eq!(played.row_with("▸"), "▸ 10.00 #12 for bob number 9");
    // f ON THE OTHER TRANSFER forgets that one. The lists are read again
    // (nobody is signed in: they are empty), and the shown one stays.
    played.key("Up");
    assert_eq!(played.row_with("▸"), "▸ 10.00 #12 for bob number 4");
    played.asked();
    played.key("f");
    assert_eq!(
        played.asked(),
        [said("forget_link", &format!("{}|4", there()))]
    );
    assert_eq!(given(&played.screen), ["9"]);
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    // f ON THE SHOWN ONE: it is gone, and nothing was asked. Nothing is
    // marked, and the line of keys names no key of a row.
    played.key("Down");
    assert_eq!(played.row_with("▸"), "▸ 10.00 #12 for bob number 9");
    played.key("f");
    assert_eq!(played.asked(), Vec::<(String, String)>::new());
    assert_eq!(given(&played.screen), Vec::<String>::new());
    assert_eq!(played.hint, "l open a link   r read again   Esc back");
    // The account is signed in again elsewhere, and everything is read:
    // two deposits are listed. NEITHER IS MARKED BY ITSELF, and Enter
    // takes nothing.
    played.signed_out = false;
    client::request(view, PLUGIN, 0, "transfers_changed", psio::to_pssz(&()));
    played.serve();
    assert_eq!(listed(&played.screen, TAKE), ["#1", "#2"]);
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    assert_eq!(played.hint, RECEIVED_KEYS_NO_ROW);
    played.key("Enter");
    assert_eq!(played.asked(), Vec::<(String, String)>::new());
    // The place the shown row had is known: ↑ marks the row before it.
    played.key("Up");
    assert_eq!(
        marked(&played.screen),
        ["▸ 1.00 #1 Enter take into balance"]
    );
}

#[test]
fn a_paste_arrives_a_key_a_character_and_its_line_end_opens_the_link() {
    // HOW A PASTE REACHES A VIEW: psicl reads the terminal a key at a time
    // (it asks for no bracketed paste), and the web terminal turns pasted
    // text into one key a character, a line's end into Enter
    // (packages/user/Cli/ui/src/keys.ts, `keysOfText`). So a pasted link
    // is typed into the field, and one copied with its line end opens.
    let mut played = Played {
        found: Some(waiting(9, state::READY)),
        ..Default::default()
    }
    .open();
    played.key("w");
    played.key("l");
    let link = format!(
        "  https://bridge.chain-b.example/receive?from={}&n=9&body={BODY}",
        there()
    );
    played.keys(&link);
    assert!(played.asked().is_empty());
    // (The line end of the paste.)
    played.key("Enter");
    assert_eq!(
        played.asked(),
        [said("add_link", &format!("{}|9|{BODY}", there()))]
    );
    assert!(!played.screen.contains("Open a transfer by its link"));
    assert_eq!(played.red, "");
}

#[test]
fn what_is_not_a_link_or_names_no_chain_is_said_in_red_and_the_field_stays() {
    let mut played = Played {
        ..Default::default()
    }
    .open();
    played.key("w");
    played.key("l");
    played.keys("the link bob sent me");
    let screen = played.key("Enter").to_string();
    assert_eq!(
        played.red,
        "that is not a transfer's link: paste the whole link the sender gave you"
    );
    assert!(played.asked().is_empty(), "the plugin is not asked");
    assert!(
        screen.contains("  Link   the link bob sent me"),
        "what was typed is still there: {screen}"
    );
    // A link whose chain is no chain's id: the plugin's refusal, in its words.
    for _ in 0.."the link bob sent me".len() {
        played.key("Backspace");
    }
    played.keys("/receive?from=bbbb&n=1");
    played.key("Enter");
    assert_eq!(played.asked(), [said("add_link", "bbbb|1|")]);
    assert_eq!(played.red, "a chain is named by its id: 64 hex digits");
    // The most that are kept.
    played.refuse = Some(
        "100 transfers are kept here, and that is the most: receive or forget one first"
            .to_string(),
    );
    played.key("Enter");
    assert_eq!(
        played.red,
        "100 transfers are kept here, and that is the most: receive or forget one first"
    );
    // Esc: back to the list, and nothing was kept.
    let screen = played.key("Esc").to_string();
    assert!(
        !screen.contains("Open a transfer by its link")
            && screen.contains("No transfer you were given is waiting."),
        "{screen}"
    );
}

#[test]
fn a_link_opened_with_nobody_signed_in_is_shown_and_not_kept() {
    let mut played = Played {
        signed_out: true,
        found: Some(api::Waiting {
            kept: false,
            ..waiting(9, state::READY)
        }),
        ..Default::default()
    }
    .open();
    played.key("w");
    played.key("l");
    played.keys(&link_of(&there(), 9));
    let screen = played.key("Enter").to_string();
    // The plugin refuses to keep it for nobody, and is asked to show it.
    assert_eq!(
        played.asked(),
        [
            said("add_link", &format!("{}|9|{BODY}", there())),
            said("transfer", &format!("{}|9|{BODY}", there()))
        ]
    );
    assert_eq!(
        played.row_with("number 9"),
        "▸ 10.00 #12 for bob number 9",
        "{screen}"
    );
    assert_eq!(
        played.rows_below("number 9", 2),
        "Ready: Enter receives it."
    );
    assert_eq!(
        played.green,
        "Sign in to keep it in this list, and to receive it."
    );
    // f takes it off the screen: nothing was kept, so the plugin is not asked.
    played.key("f");
    assert!(played.asked().is_empty());
    assert!(!played.screen.contains("number 9"), "{}", played.screen);
}

// ---- the provider of the other chain ----

/// The rows a person would find cut at 80 columns: as wide as the
/// screen, with words in them (the link's rows have none).
fn cut_at_eighty(screen: &str) -> Vec<&str> {
    screen
        .lines()
        .filter(|line| line.trim_end().chars().count() >= 80 && line.trim_end().contains(' '))
        .collect()
}

#[test]
fn p_opens_one_field_with_the_provider_kept_and_enter_keeps_what_is_typed() {
    let mut played = Played {
        deposits: vec![deposit()],
        waiting: vec![waiting(4, state::NOT_RECEIVED)],
        ..Default::default()
    }
    .open_at(80, 40);
    played.providers.insert(there(), "old.example".to_string());
    // NO LINK ROW IS SELECTED (the deposit is): p does nothing.
    let before = played.screen.clone();
    played.key("p");
    assert!(played.asked().is_empty());
    assert_eq!(played.screen, before);

    // ON A TRANSFER'S ROW: the plugin is asked what is kept for ITS chain,
    // and one field opens with it, to be changed.
    played.key("Down");
    let screen = played.key("p").to_string();
    assert_eq!(played.asked(), [said("provider", &there())]);
    assert_eq!(
        played.hint,
        "type that network's address (example.org:8443)   Enter keep   Esc cancel"
    );
    assert!(screen.starts_with("Where that network is\n"), "{screen}");
    assert!(words(&screen).contains("Where each other network is found. It is filled in when you send to one by its address; p changes it."), "{screen}");
    assert_eq!(
        screen
            .lines()
            .filter(|line| line.starts_with("  Root host"))
            .collect::<Vec<_>>(),
        ["  Root host   old.example"]
    );
    // The cursor is after what is kept, and nothing is cut at 80 columns.
    let row = screen
        .lines()
        .position(|line| line.starts_with("  Root host"))
        .unwrap();
    assert_eq!(
        played.cursor,
        Some(("  Root host   old.example".len() as u16, row as u16))
    );
    assert_eq!(cut_at_eighty(&screen), Vec::<&str>::new(), "{screen}");
    // The field is first on the screen, and the list follows it.
    assert!(row < 5, "{screen}");
    assert!(
        screen.contains("\nWaiting for you\n") && screen.contains("number 4"),
        "{screen}"
    );

    // TYPED OVER, AND ENTER: the plugin is given the chain and the root.
    for _ in 0.."old.example".len() {
        played.key("Backspace");
    }
    played.keys("chain-b.example:8443");
    assert!(played.screen.contains("  Root host   chain-b.example:8443"));
    assert!(played.asked().is_empty(), "typing asks nothing");
    let screen = played.key("Enter").to_string();
    assert_eq!(
        played.asked(),
        [said(
            "set_provider",
            &format!("{}|chain-b.example:8443", there())
        )]
    );
    assert_eq!(
        (played.green.as_str(), played.red.as_str()),
        ("Kept: that network is at chain-b.example:8443.", "")
    );
    assert!(
        !screen.contains("Root host") && !screen.contains("Where that network is"),
        "the field is closed: {screen}"
    );
    assert!(
        played
            .hint
            .starts_with("Enter take or receive   l open a link"),
        "{}",
        played.hint
    );
    assert_eq!(
        played.loads, 2,
        "and everything is read again: what could not be said of the transfer may be known now"
    );

    // AGAIN: what was kept is there. EMPTIED, AND ENTER: none is kept.
    played.key("Down");
    assert!(played
        .key("p")
        .contains("  Root host   chain-b.example:8443"));
    for _ in 0.."chain-b.example:8443".len() {
        played.key("Backspace");
    }
    played.key("Enter");
    assert_eq!(
        played.asked(),
        [
            said("provider", &there()),
            said("set_provider", &format!("{}|", there()))
        ]
    );
    assert_eq!(played.green, "No address is kept for that network now.");
    assert!(played.providers.is_empty());
}

#[test]
fn esc_leaves_the_provider_as_it_was_and_a_refusal_is_shown_in_red_with_the_field_open() {
    let mut played = Played {
        waiting: vec![waiting(4, state::NOT_RECEIVED)],
        ..Default::default()
    }
    .open_at(80, 40);
    played.key("w");
    // Nothing is kept: the field opens empty.
    let screen = played.key("p").to_string();
    assert_eq!(
        screen
            .lines()
            .filter(|line| line.starts_with("  Root host"))
            .collect::<Vec<_>>(),
        ["  Root host"]
    );
    // ESC: nothing is kept, and only the read was asked.
    played.keys("chain-b.example");
    let screen = played.key("Esc").to_string();
    assert_eq!(played.asked(), [said("provider", &there())]);
    assert!(
        !screen.contains("Root host") && played.providers.is_empty(),
        "{screen}"
    );
    assert!(
        played
            .hint
            .starts_with("Enter take or receive   l open a link"),
        "{}",
        played.hint
    );

    // A REFUSAL OF WHAT WAS TYPED: in red, in its own words; the field
    // stays open with what was typed.
    played.key("p");
    played.keys("not a host");
    played.refuse = Some(
        "that is not a host: give the root host of a network that runs that chain".to_string(),
    );
    let screen = played.key("Enter").to_string();
    assert_eq!(
        played.asked(),
        [
            said("provider", &there()),
            said("set_provider", &format!("{}|not a host", there()))
        ]
    );
    assert_eq!(
        (played.red.as_str(), played.green.as_str()),
        (
            "that is not a host: give the root host of a network that runs that chain",
            ""
        )
    );
    assert!(
        screen.contains("  Root host   not a host") && screen.starts_with("Where that network is"),
        "{screen}"
    );
    assert_eq!(
        played.row_below("Where that network is"),
        "that is not a host: give the root host of a network that runs that chain"
    );
    assert_eq!(cut_at_eighty(&screen), Vec::<&str>::new(), "{screen}");
    assert_eq!(
        played.hint,
        "type that network's address (example.org:8443)   Enter keep   Esc cancel"
    );
    // Not signed in (a session that ended): said as what to do.
    played.refuse = Some(NOT_SIGNED_IN.to_string());
    played.key("Enter");
    assert_eq!(
        played.red,
        "Sign in to send, and to receive what waits for you."
    );
    // Corrected: kept. (Spaces around what was typed are not part of it.)
    played.refuse = None;
    for _ in 0.."not a host".len() {
        played.key("Backspace");
    }
    played.keys(" chain-b.example ");
    played.key("Enter");
    assert_eq!(
        played.asked().last(),
        Some(&said(
            "set_provider",
            &format!("{}| chain-b.example ", there())
        ))
    );
    assert_eq!(played.green, "Kept: that network is at chain-b.example.");

    // WHAT IS KEPT CANNOT BE READ (the relay app is not there): said in
    // red, and no field opens.
    played.refuse_provider = Some("no such app: relay".to_string());
    let screen = played.key("p").to_string();
    assert_eq!(played.red, "no such app: relay");
    assert!(!screen.contains("Root host"), "{screen}");
    // And with no transfer in the list, p does nothing at all.
    played.waiting.clear();
    played.key("r");
    played.asked();
    played.key("p");
    assert!(played.asked().is_empty());
}

// ---- a chain, as it is shown ----

fn seen(name: &str, name_time: i64, same_name: bool, provider: &str) -> api::ChainSeen {
    api::ChainSeen {
        chain: there(),
        name: name.to_string(),
        name_time,
        same_name,
        provider: provider.to_string(),
        problem: String::new(),
    }
}

#[test]
fn a_chain_is_said_by_the_name_it_has_proven_and_the_provider_entered_never_by_its_id() {
    // WITH A NAME: the name and the day it was proven, beside the provider.
    assert_eq!(
        chain_words(
            Some(&seen("ChainB", 1_797_000_000, false, "chain-b.example")),
            &there()
        ),
        "calls itself ChainB, as of 2026-12-11 · chain-b.example"
    );
    // WITHOUT: that none is proven yet, and the provider.
    assert_eq!(
        chain_words(Some(&seen("", 0, false, "chain-b.example")), &there()),
        "name not confirmed yet · chain-b.example"
    );
    // NO PROVIDER.
    assert_eq!(
        chain_words(Some(&seen("ChainB", 1_797_000_000, false, "")), &there()),
        "calls itself ChainB, as of 2026-12-11 · address not known"
    );
    assert_eq!(
        chain_words(Some(&seen("", 0, false, "")), &there()),
        "name not confirmed yet · address not known"
    );
    // A chain the plugin's list does not have: as one of which nothing is known.
    assert_eq!(
        chain_words(None, &there()),
        "name not confirmed yet · address not known"
    );
    // ANOTHER CHAIN HERE USES THE SAME NAME: never the name alone. The
    // provider and a short id come first, and it is said.
    assert_eq!(
        chain_words(Some(&seen("ChainB", 1_797_000_000, true, "chain-b.example")), &there()),
        "chain-b.example · id bbbbbbbb… · calls itself ChainB, as of 2026-12-11 (another network here uses the same name)"
    );
    assert_eq!(
        chain_words(Some(&seen("ChainB", 1_797_000_000, true, "")), &there()),
        "address not known · id bbbbbbbb… · calls itself ChainB, as of 2026-12-11 (another network here uses the same name)"
    );
    // Only then is anything of the id shown.
    for one in [
        seen("ChainB", 1, false, "chain-b.example"),
        seen("", 0, false, ""),
        seen("", 0, true, "x.example"),
    ] {
        assert!(
            !chain_words(Some(&one), &there()).contains("bbbb"),
            "{}",
            chain_words(Some(&one), &there())
        );
    }
}

#[test]
fn a_day_is_written_from_the_other_chains_seconds() {
    assert_eq!(day_of(0), "1970-01-01");
    assert_eq!(day_of(86_399), "1970-01-01");
    assert_eq!(day_of(86_400), "1970-01-02");
    // A leap day, and the days around it; a century that is no leap year's neighbour.
    assert_eq!(day_of(1_709_164_800), "2024-02-29");
    assert_eq!(day_of(1_709_164_799), "2024-02-28");
    assert_eq!(day_of(1_709_251_200), "2024-03-01");
    assert_eq!(day_of(951_782_400), "2000-02-29");
    // 2026-12-08, its first second and its last.
    assert_eq!(day_of(1_796_688_000), "2026-12-08");
    assert_eq!(day_of(1_796_774_399), "2026-12-08");
    assert_eq!(day_of(1_796_774_400), "2026-12-09");
    assert_eq!(day_of(1_797_000_000), "2026-12-11");
}

/// A shortened chain id: eight hex digits and "…".
fn short_ids(screen: &str) -> Vec<String> {
    let letters: Vec<char> = screen.chars().collect();
    let mut found = Vec::new();
    for at in 0..letters.len().saturating_sub(8) {
        if letters[at + 8] == '…' && letters[at..at + 8].iter().all(|c| c.is_ascii_hexdigit()) {
            found.push(letters[at..at + 9].iter().collect());
        }
    }
    found
}

#[test]
fn no_screen_shows_a_chain_by_its_id_but_where_two_chains_here_use_one_name() {
    let mut played = Played {
        sent: vec![progress(0, state::SENT), progress(1, state::CAN_TAKE_BACK)],
        waiting: vec![waiting(4, state::EXPIRED), waiting(5, state::READY)],
        deposits: vec![deposit()],
        holdings: holdings(),
        chains: vec![seen("ChainB", 1_797_000_000, false, "chain-b.example")],
        ..Default::default()
    }
    .open_at(100, 50);
    /// Every screen, each of its rows selected in turn, the provider's field and the link's too.
    fn walk(played: &mut Played) -> Vec<String> {
        let mut screens = vec![played.screen.clone()];
        played.key("Esc");
        screens.push(played.screen.clone());
        for key in ["s", "o", "w", "h"] {
            screens.push(played.key(key).to_string());
            if key != "s" {
                for _ in 0..3 {
                    screens.push(played.key("Down").to_string());
                }
            }
            if key == "w" {
                // A press of each kind, for what the view says after it.
                screens.push(played.key("p").to_string());
                screens.push(played.key("Enter").to_string());
                screens.push(played.key("l").to_string());
                screens.push(played.key("Esc").to_string());
                played.key("Down");
                screens.push(played.key("v").to_string());
                screens.push(played.key("f").to_string());
            }
            if key == "o" {
                screens.push(played.key("t").to_string());
            }
            played.key("Esc");
        }
        // Back to what was received, for the next walk.
        played.key("w");
        screens
    }
    for screen in walk(&mut played) {
        assert_eq!(
            short_ids(&screen),
            Vec::<String>::new(),
            "a shortened chain id is shown:\n{screen}"
        );
        assert!(
            !screen.contains(&there()[..16]),
            "a chain's id is shown:\n{screen}"
        );
    }
    // The chain is said by its name and its provider where it is shown.
    played.key("Esc");
    let screen = played.key("o").to_string();
    assert!(
        words(&screen).contains("To: calls itself ChainB, as of 2026-12-11 · chain-b.example"),
        "{screen}"
    );
    played.key("Esc");
    played.key("w");

    // TWO CHAINS HERE USE ONE NAME: there, and only there, a short id is
    // shown, with the provider before the name.
    played.sent = vec![progress(0, state::SENT)];
    played.waiting = vec![waiting(6, state::READY)];
    played.chains = vec![seen("ChainB", 1_797_000_000, true, "chain-b.example")];
    played.key("r");
    played.key("Esc");
    let screen = played.key("o").to_string();
    assert!(words(&screen).contains("To: chain-b.example · id bbbbbbbb… · calls itself ChainB, as of 2026-12-11 (another network here uses the same name)"), "{screen}");
    assert_eq!(short_ids(&screen), ["bbbbbbbb…"]);
    // (The link's own text has the sending chain's id in it: this chain's, whole, never shortened.)
    played.key("Esc");
    let screen = played.key("w").to_string();
    assert_eq!(short_ids(&screen), ["bbbbbbbb…"], "{screen}");
}

// ---- wrapped and locked ----

#[test]
fn wrapped_tokens_and_what_is_locked_are_shown_and_a_wrapped_token_is_sent_back_from_there() {
    let mut played = Played {
        holdings: holdings(),
        ..Default::default()
    }
    .open();
    let screen = played.key("h").to_string();
    assert!(screen.starts_with("Tokens from other networks"), "{screen}");
    assert_eq!(played.row_with("▸"), "▸ #12 token 3 at home b send back");
    assert_eq!(played.row_with("tea"), "tea token 1 at home b send back");
    assert_eq!(
        played.row_below("Held here for other networks"),
        "cfe 1240.00"
    );
    assert_eq!(
        played.rows_below("Held here for other networks", 2),
        "For: name not confirmed yet · address not known"
    );
    assert_eq!(
        played.row_below("▸"),
        "Home: name not confirmed yet · address not known"
    );
    assert_eq!(
        played.hint,
        "↑↓ a token   b send it back   r read again   Esc back"
    );
    // b: the send form, with the token and its home chain filled in, the amount to type.
    played.key("Down");
    let screen = played.key("b").to_string();
    assert!(screen.starts_with("Send to another network"), "{screen}");
    assert_eq!(played.row_with("  Token"), "Token 8");
    // (This device has not sent to its home network: who receives it, and where, is typed.)
    assert!(
        screen.lines().any(|line| line.trim_end() == "  To"),
        "{screen}"
    );
    played.keys("4");
    assert_eq!(played.row_with("  Amount"), "Amount 4");
    assert!(played.asked().is_empty());
    // Nothing here: said.
    played.holdings = api::Holdings::default();
    played.key("Esc");
    played.key("h");
    let screen = played.key("r").to_string();
    assert!(
        screen.contains("  None: no token of another network has arrived here.")
            && screen.contains("  Nothing you sent is held here."),
        "{screen}"
    );
}

// ---- a list that goes on ----

/// So many deposits, of the tokens 1, 2, …: each `1.00 #<token>`.
fn deposits_of(n: u32) -> Vec<api::Deposit> {
    (1..=n)
        .map(|token| api::Deposit {
            token,
            token_name: format!("#{token}"),
            amount: "1.00".to_string(),
            units: 100,
        })
        .collect()
}

/// So many wrapped tokens here, and nothing locked.
fn wrapped_of(n: u32) -> api::Holdings {
    api::Holdings {
        wrapped: connection(
            (1..=n)
                .map(|token| api::WrappedToken {
                    token,
                    token_name: format!("#{token}"),
                    home_chain: there(),
                    home_token: token,
                })
                .collect(),
        ),
        locked: Vec::new(),
    }
}

/// The tokens of the rows of the screen that have `what`, in order.
fn listed(screen: &str, what: &str) -> Vec<String> {
    screen
        .lines()
        .filter(|line| line.contains(what))
        .map(|line| {
            line.split_whitespace()
                .find(|word| word.starts_with('#'))
                .unwrap_or_default()
                .to_string()
        })
        .collect()
}

const TAKE: &str = "Enter take into balance";
const SEND_BACK: &str = "b send back";

/// The headings of the two lists that are read by pages.
const RECEIVED: &str = "Received, not yet in your balance";
const TOKENS: &str = "Tokens from other networks";
/// The client's line of keys on their two screens: as it is, and while
/// the screen's list goes on (`m` is named then, and only then).
const RECEIVED_KEYS: &str = "Enter take or receive   l open a link   p address   v cancel   f forget   r read again   Esc back";
/// The same with a DEPOSIT marked: p, v and f are a transfer's keys, do
/// nothing on a deposit, and are not named.
const DEPOSIT_KEYS: &str = "Enter take or receive   l open a link   r read again   Esc back";
const DEPOSIT_KEYS_MORE: &str =
    "Enter take or receive   m more   l open a link   r read again   Esc back";
const RECEIVED_KEYS_MORE: &str = "Enter take or receive   m more   l open a link   p address   v cancel   f forget   r read again   Esc back";
const TOKENS_KEYS: &str = "↑↓ a token   b send it back   r read again   Esc back";
const TOKENS_KEYS_MORE: &str = "↑↓ a token   b send it back   m more   r read again   Esc back";
/// The same two lines WHERE NOTHING IS MARKED: the arrows, which mark a
/// row again, and no key of a row.
const RECEIVED_KEYS_NO_ROW: &str = "↑↓ a row   l open a link   r read again   Esc back";
const RECEIVED_KEYS_NO_ROW_MORE: &str =
    "↑↓ a row   m more   l open a link   r read again   Esc back";
const TOKENS_KEYS_NO_ROW: &str = "↑↓ a token   m more   r read again   Esc back";

#[test]
fn a_list_that_goes_on_says_so_in_its_count_and_under_its_heading() {
    // More of each list than one page holds. (A screen tall enough to
    // show a whole page: the view does not scroll.)
    let mut played = Played {
        deposits: deposits_of(120),
        holdings: wrapped_of(120),
        ..Default::default()
    }
    .open_at(120, 300);
    // It opens on what was received: the first page, and one line that
    // says the list goes on, UNDER THE HEADING, before the rows.
    assert_eq!(listed(&played.screen, TAKE).len(), 100);
    assert_eq!(
        played.row_below(RECEIVED),
        "There may be more than these 100. m more"
    );
    assert_eq!(
        played.rows_below(RECEIVED, 2),
        "▸ 1.00 #1 Enter take into balance",
        "the rows come after it"
    );
    assert_eq!(played.screen.matches("There may be more").count(), 1);
    // The client's line of keys names m while the list goes on.
    assert_eq!(played.hint, DEPOSIT_KEYS_MORE);
    // ON AN ORDINARY SCREEN, 30 rows, where the hundred rows do not fit
    // (the view does not scroll), the line is seen: it is not under them.
    played.resize(120, 30);
    assert!(listed(&played.screen, TAKE).len() < 30);
    assert_eq!(
        played.row_below(RECEIVED),
        "There may be more than these 100. m more"
    );
    played.resize(120, 300);
    // The menu counts the rows shown, and says there are more. Its keys
    // name no m.
    played.key("Esc");
    assert_eq!(
        played.row_with("Received, not yet"),
        "w Received, not yet in your balance 100 or more to take"
    );
    assert_eq!(
        played.row_with("Tokens from other networks"),
        "h Tokens from other networks, and what is held here 100 or more tokens"
    );
    assert!(!played.hint.contains("m more"), "{}", played.hint);
    played.key("h");
    assert_eq!(listed(&played.screen, SEND_BACK).len(), 100);
    assert_eq!(
        played.row_below(TOKENS),
        "There may be more than these 100. m more"
    );
    assert_eq!(played.hint, TOKENS_KEYS_MORE);
    assert!(played.asked().is_empty(), "no further page was asked for");
}

/// THE MENU'S COUNTS OF THE TRANSFERS SENT AND GIVEN are of the first
/// twenty of each list, which is what one read brings. Where the plugin's
/// answer says more follow, the count says "or more"; where it says none
/// do, the number is the list's own.
#[test]
fn the_count_of_twenty_transfers_says_or_more_only_where_more_follow() {
    // Twenty-one were sent: more follow the twenty read. Twenty were
    // given: they are all of them.
    let played = Played {
        sent: (0..21).map(|seq| progress(seq, state::SENT)).collect(),
        waiting: (0..20).map(|seq| waiting(seq, state::READY)).collect(),
        ..Default::default()
    }
    .open();
    assert_eq!(
        played.row_with("  o   "),
        "o On its way 20 or more transfers you sent"
    );
    assert_eq!(
        played.row_with("  w   "),
        "w Received, not yet in your balance 20 you were given"
    );
}

#[test]
fn the_count_of_twenty_transfers_given_says_or_more_where_more_follow() {
    // The other way round: twenty sent, and no more; twenty-one given.
    let played = Played {
        sent: (0..20).map(|seq| progress(seq, state::SENT)).collect(),
        waiting: (0..21).map(|seq| waiting(seq, state::READY)).collect(),
        ..Default::default()
    }
    .open();
    assert_eq!(
        played.row_with("  o   "),
        "o On its way 20 transfers you sent"
    );
    assert_eq!(
        played.row_with("  w   "),
        "w Received, not yet in your balance 20 or more you were given"
    );
}

#[test]
fn fewer_transfers_than_a_read_brings_are_counted_as_they_are() {
    let played = Played {
        sent: (0..19).map(|seq| progress(seq, state::SENT)).collect(),
        waiting: (0..3).map(|seq| waiting(seq, state::READY)).collect(),
        ..Default::default()
    }
    .open();
    assert_eq!(
        played.row_with("  o   "),
        "o On its way 19 transfers you sent"
    );
    assert_eq!(
        played.row_with("  w   "),
        "w Received, not yet in your balance 3 you were given"
    );
}

#[test]
fn a_row_of_the_menu_is_laid_out_by_the_screens_width_and_none_is_cut() {
    // The first page of each list has no row and says there may be more;
    // two transfers were given. That is the most the menu says of a row.
    let mut played = Played {
        deposits: vec![deposit()],
        deposits_empty_at: vec![0],
        holdings: wrapped_of(1),
        wrapped_empty_at: vec![0],
        waiting: vec![waiting(4, state::READY), waiting(5, state::READY)],
        ..Default::default()
    }
    .open();
    // The rows of the menu, from its first: each line as it is drawn.
    let menu = |screen: &str, lines: usize| {
        screen
            .lines()
            .map(str::trim_end)
            .skip_while(|line| !line.starts_with("  w   "))
            .take(lines)
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    // WIDE ENOUGH (120): a row is one line.
    assert_eq!(
        menu(&played.screen, 4),
        [
            "  w   Received, not yet in your balance   none so far; there may be more   2 you were given",
            "  s   Send to another network",
            "  o   On its way",
            "  h   Tokens from other networks, and what is held here   none so far; there may be more",
        ]
    );
    // AN ORDINARY TERMINAL (80): what does not fit after a row's name
    // stands under it. Nothing is cut.
    let screen = played.resize(80, 30).to_string();
    assert_eq!(
        menu(&screen, 6),
        [
            "  w   Received, not yet in your balance   none so far; there may be more",
            "      2 you were given",
            "  s   Send to another network",
            "  o   On its way",
            "  h   Tokens from other networks, and what is held here",
            "      none so far; there may be more",
        ]
    );
    assert_eq!(cut_at_eighty(&screen), Vec::<&str>::new(), "{screen}");
    // A click on either line of a row is that row's key.
    let keys: Vec<Option<&str>> = (0..6)
        .map(|line| {
            let first = screen
                .lines()
                .position(|line| line.starts_with("  w   "))
                .unwrap();
            played.frame.hit_at(10, (first + line) as u16)
        })
        .collect();
    assert_eq!(
        keys,
        [
            Some("w"),
            Some("w"),
            Some("s"),
            Some("o"),
            Some("h"),
            Some("h")
        ]
    );
    // NARROWER (60): the same, a line sooner.
    let screen = played.resize(60, 30).to_string();
    assert_eq!(
        menu(&screen, 6),
        [
            "  w   Received, not yet in your balance",
            "      none so far; there may be more   2 you were given",
            "  s   Send to another network",
            "  o   On its way",
            "  h   Tokens from other networks, and what is held here",
            "      none so far; there may be more",
        ]
    );
}

#[test]
fn where_no_row_came_and_more_may_follow_it_never_says_nothing() {
    // The chain looked at tokens he has nothing of and stopped: the first
    // page of each list has no row, and more may follow.
    let mut played = Played {
        deposits: vec![deposit()],
        deposits_empty_at: vec![0],
        holdings: wrapped_of(1),
        wrapped_empty_at: vec![0],
        ..Default::default()
    }
    .open();
    // No row: it opens on the menu, and the counts say that none came so
    // far and that more may follow (never "0 or more").
    assert_eq!(
        played.row_with("Received, not yet"),
        "w Received, not yet in your balance none so far; there may be more"
    );
    assert_eq!(
        played.row_with("Tokens from other networks"),
        "h Tokens from other networks, and what is held here none so far; there may be more"
    );
    assert!(!played.screen.contains("0 or more"), "{}", played.screen);
    played.key("w");
    assert_eq!(
        played.row_below(RECEIVED),
        "None among the tokens looked at so far; there may be more. m more"
    );
    assert!(!played.screen.contains("Nothing."), "{}", played.screen);
    // m asks for what follows, once; what is held for him is found.
    played.key("m");
    assert_eq!(played.asked(), [said("deposits", "after C-1x")]);
    assert_eq!(
        played.row_below(RECEIVED),
        "▸ 10.00 #12 Enter take into balance"
    );
    assert!(
        !played.screen.contains("may be more"),
        "the list has ended:\n{}",
        played.screen
    );
    // Where a list has ended, m asks nothing.
    played.key("m");
    assert!(played.asked().is_empty());
    // The wrapped tokens the same.
    played.key("h");
    assert_eq!(
        played.row_below(TOKENS),
        "None among the tokens looked at so far; there may be more. m more"
    );
    assert!(
        !played.screen.contains("None: no token"),
        "{}",
        played.screen
    );
    played.key("m");
    assert_eq!(played.asked(), [said("holdings", "after C-1x")]);
    assert_eq!(listed(&played.screen, SEND_BACK), ["#1"]);
    assert!(!played.screen.contains("may be more"), "{}", played.screen);
}

#[test]
fn m_brings_the_next_rows_under_those_shown_and_a_selected_transfer_stays_selected() {
    let mut played = Played {
        deposits: deposits_of(250),
        holdings: wrapped_of(120),
        waiting: vec![waiting(4, state::READY)],
        ..Default::default()
    }
    .open_at(120, 400);
    // The transfer he was given is listed under the deposits: select it.
    played.key("row:100");
    assert!(
        played.row_with("number 4").starts_with('▸'),
        "{}",
        played.row_with("number 4")
    );
    // ONE PRESS, ONE CALL, for the page after the last row shown; its
    // rows go under those shown, and the line counts the rows shown now.
    played.key("m");
    assert_eq!(played.asked(), [said("deposits", "after C99")]);
    assert_eq!(listed(&played.screen, TAKE).len(), 200);
    assert_eq!(
        played.row_with("There may be more"),
        "There may be more than these 200. m more"
    );
    assert_eq!(played.hint, RECEIVED_KEYS_MORE);
    assert!(
        played.row_with("number 4").starts_with('▸'),
        "the same transfer is still selected"
    );
    played.key("m");
    assert_eq!(played.asked(), [said("deposits", "after C199")]);
    // Every deposit once, in the list's order; and the list has ended.
    assert_eq!(
        listed(&played.screen, TAKE),
        (1..=250).map(|n| format!("#{n}")).collect::<Vec<_>>()
    );
    assert!(!played.screen.contains("may be more"));
    assert!(played.row_with("number 4").starts_with('▸'));
    // (The list has ended: the keys name m no longer.)
    assert_eq!(played.hint, RECEIVED_KEYS);
    played.key("Esc");
    assert_eq!(
        played.row_with("Received, not yet"),
        "w Received, not yet in your balance 250 to take 1 you were given"
    );
    // The wrapped tokens the same.
    played.key("h");
    assert_eq!(played.hint, TOKENS_KEYS_MORE);
    played.key("m");
    assert_eq!(played.asked(), [said("holdings", "after C99")]);
    assert_eq!(
        listed(&played.screen, SEND_BACK),
        (1..=120).map(|n| format!("#{n}")).collect::<Vec<_>>()
    );
    assert!(!played.screen.contains("may be more"));
    assert_eq!(played.hint, TOKENS_KEYS);
    played.key("Esc");
    assert_eq!(
        played.row_with("Tokens from other networks"),
        "h Tokens from other networks, and what is held here 120 tokens"
    );
}

/// The numbers `#a` to `#b`, as `listed` gives the rows of a list.
fn numbered(from: u32, to: u32) -> Vec<String> {
    (from..=to).map(|n| format!("#{n}")).collect()
}

const MAY_BE_MORE_100: &str = "There may be more than these 100. m more";
const NONE_SO_FAR: &str = "None among the tokens looked at so far; there may be more. m more";

#[test]
fn while_m_fetches_the_lists_line_says_loading_and_a_second_m_asks_nothing() {
    let mut played = Played {
        deposits: deposits_of(150),
        holdings: wrapped_of(150),
        hold_more: true,
        ..Default::default()
    }
    .open_at(120, 400);
    // The call is out: the list's line says so, in the place of what
    // said there may be more, and names no key.
    played.key("m");
    assert_eq!(played.asked(), [said("deposits", "after C99")]);
    assert_eq!(played.row_below(RECEIVED), "Loading…");
    assert!(
        !played.screen.contains("may be more") && !played.screen.contains("m more"),
        "{}",
        played.screen
    );
    assert_eq!(listed(&played.screen, TAKE).len(), 100);
    // A SECOND PRESS MEANWHILE makes no second call.
    played.key("m");
    assert!(played.asked().is_empty(), "one call at a time");
    assert_eq!(played.row_below(RECEIVED), "Loading…");
    // The answer comes: its rows under those shown, each deposit once;
    // the list has ended, and its line is gone.
    played.let_go();
    assert_eq!(listed(&played.screen, TAKE), numbered(1, 150));
    assert!(
        !played.screen.contains("Loading…") && !played.screen.contains("may be more"),
        "{}",
        played.screen
    );
    // The wrapped tokens the same.
    played.hold_more = true;
    played.key("Esc");
    played.key("h");
    played.key("m");
    played.key("m");
    assert_eq!(played.asked(), [said("holdings", "after C99")]);
    assert_eq!(played.row_with("Loading"), "Loading…");
    assert!(
        !played.screen.contains("may be more") && !played.screen.contains("m more"),
        "{}",
        played.screen
    );
    assert_eq!(listed(&played.screen, SEND_BACK).len(), 100);
    played.let_go();
    assert_eq!(listed(&played.screen, SEND_BACK), numbered(1, 150));
    assert!(!played.screen.contains("Loading…"), "{}", played.screen);
}

#[test]
fn while_m_fetches_the_line_of_keys_does_not_name_m() {
    let mut played = Played {
        deposits: deposits_of(250),
        holdings: wrapped_of(250),
        hold_more: true,
        ..Default::default()
    }
    // (Two lines a token: 200 of them are 400 lines.)
    .open_at(120, 500);
    assert_eq!(played.hint, DEPOSIT_KEYS_MORE);
    // The call is out: m does nothing now, and the client's line of
    // keys does not name it.
    played.key("m");
    assert_eq!(played.asked(), [said("deposits", "after C99")]);
    assert_eq!(played.hint, DEPOSIT_KEYS);
    // The answer comes, and the list still goes on: m is named again.
    played.let_go();
    assert_eq!(listed(&played.screen, TAKE).len(), 200);
    assert_eq!(played.hint, DEPOSIT_KEYS_MORE);
    // The wrapped tokens the same.
    played.hold_more = true;
    played.key("Esc");
    played.key("h");
    assert_eq!(played.hint, TOKENS_KEYS_MORE);
    played.key("m");
    assert_eq!(played.asked(), [said("holdings", "after C99")]);
    assert_eq!(played.hint, TOKENS_KEYS);
    played.let_go();
    assert_eq!(listed(&played.screen, SEND_BACK).len(), 200);
    assert_eq!(played.hint, TOKENS_KEYS_MORE);
}

#[test]
fn a_press_of_m_that_brought_no_row_says_so_where_rows_are_shown() {
    // After the first hundred of each list the chain looked at tokens
    // with nothing and stopped: an answer with no row that says more
    // follow.
    let mut played = Played {
        deposits: deposits_of(150),
        deposits_empty_at: vec![100],
        holdings: wrapped_of(150),
        wrapped_empty_at: vec![100],
        ..Default::default()
    }
    .open_at(120, 400);
    const NO_MORE_JUST_NOW: &str =
        "No more among the tokens looked at just now; there may be more than these 100. m more";
    played.key("m");
    assert_eq!(played.asked(), [said("deposits", "after C99")]);
    assert_eq!(played.row_below(RECEIVED), NO_MORE_JUST_NOW);
    assert_eq!(listed(&played.screen, TAKE).len(), 100);
    // On an ordinary terminal, 80 wide, and on a narrow one, 60 wide,
    // none of the sentence is cut off: it is laid out by the screen's
    // width. (At 80 the sentence alone, 78 letters after its two blanks,
    // would just fit on one line: 60 is where a line not laid out is
    // cut.)
    for cols in [80, 60] {
        played.resize(cols, 400);
        assert!(
            words(&played.screen).contains(NO_MORE_JUST_NOW),
            "{cols} wide: {}",
            played.screen
        );
    }
    played.resize(120, 400);
    // Pressed again: it goes on from where that answer stopped; the rows
    // come, the list has ended, and nothing is said of it any more.
    played.key("m");
    assert_eq!(played.asked(), [said("deposits", "after C99x")]);
    assert_eq!(listed(&played.screen, TAKE), numbered(1, 150));
    assert!(
        !played.screen.contains("may be more") && !played.screen.contains("No more among"),
        "{}",
        played.screen
    );
    // The wrapped tokens the same.
    played.key("Esc");
    played.key("h");
    played.key("m");
    assert_eq!(played.asked(), [said("holdings", "after C99")]);
    assert_eq!(played.row_with("No more among"), NO_MORE_JUST_NOW);
    assert_eq!(listed(&played.screen, SEND_BACK).len(), 100);
    played.key("m");
    assert_eq!(played.asked(), [said("holdings", "after C99x")]);
    assert_eq!(listed(&played.screen, SEND_BACK), numbered(1, 150));
    assert!(
        !played.screen.contains("may be more") && !played.screen.contains("No more among"),
        "{}",
        played.screen
    );
}

#[test]
fn where_no_row_is_shown_and_m_again_brought_none_the_line_stays_as_it_was() {
    // Twice the chain looked at tokens with nothing and stopped, before
    // it came to the one row of each list.
    let mut played = Played {
        deposits: vec![deposit()],
        deposits_empty_at: vec![0, 0],
        holdings: wrapped_of(1),
        wrapped_empty_at: vec![0, 0],
        ..Default::default()
    }
    .open();
    played.key("w");
    assert_eq!(played.row_below(RECEIVED), NONE_SO_FAR);
    played.key("m");
    assert_eq!(played.asked(), [said("deposits", "after C-1x")]);
    assert_eq!(played.row_below(RECEIVED), NONE_SO_FAR);
    assert!(
        !played.screen.contains("Nothing.") && !played.screen.contains("just now"),
        "{}",
        played.screen
    );
    played.key("m");
    assert_eq!(played.asked(), [said("deposits", "after C-1xx")]);
    assert_eq!(
        played.row_below(RECEIVED),
        "▸ 10.00 #12 Enter take into balance"
    );
    assert!(!played.screen.contains("may be more"), "{}", played.screen);
    // The wrapped tokens the same.
    played.key("Esc");
    played.key("h");
    assert_eq!(played.row_below(TOKENS), NONE_SO_FAR);
    played.key("m");
    assert_eq!(played.asked(), [said("holdings", "after C-1x")]);
    assert_eq!(played.row_below(TOKENS), NONE_SO_FAR);
    assert!(
        !played.screen.contains("None: no token") && !played.screen.contains("just now"),
        "{}",
        played.screen
    );
    played.key("m");
    assert_eq!(played.asked(), [said("holdings", "after C-1xx")]);
    assert_eq!(listed(&played.screen, SEND_BACK), ["#1"]);
    assert!(!played.screen.contains("may be more"), "{}", played.screen);
}

#[test]
fn a_press_of_m_that_failed_says_why_on_the_lists_line_and_m_works_again() {
    let mut played = Played {
        deposits: deposits_of(150),
        holdings: wrapped_of(150),
        refuse_more: Some("the node did not answer.".to_string()),
        ..Default::default()
    }
    .open_at(120, 400);
    played.key("m");
    assert_eq!(played.asked(), [said("deposits", "after C99")]);
    // ON THE LIST'S LINE, in the colour of a refusal, the reason as it
    // was given and one full stop; the rows as they were. It is said
    // there only: not in the view's line of messages besides.
    const FAILED: &str = "Could not load more: the node did not answer. m more";
    assert_eq!(played.row_below(RECEIVED), FAILED);
    assert_eq!(played.red, FAILED);
    assert_eq!(listed(&played.screen, TAKE).len(), 100);
    assert!(!played.screen.contains("may be more"), "{}", played.screen);
    // m works again: the same rows are asked for, and they come; the
    // sentence is gone.
    played.refuse_more = None;
    played.key("m");
    assert_eq!(played.asked(), [said("deposits", "after C99")]);
    assert_eq!(listed(&played.screen, TAKE), numbered(1, 150));
    assert!(
        !played.screen.contains("Could not load more") && played.red.is_empty(),
        "{}",
        played.screen
    );
    // The wrapped tokens the same; the reason is the sentence a person
    // is shown, without the failure's kind.
    played.refuse_more = Some("not-allowed: the bridge may not ask that host".to_string());
    played.key("Esc");
    played.key("h");
    played.key("m");
    assert_eq!(played.asked(), [said("holdings", "after C99")]);
    const NOT_ALLOWED: &str = "Could not load more: the bridge may not ask that host. m more";
    assert_eq!(played.row_with("Could not load more"), NOT_ALLOWED);
    assert_eq!(played.red, NOT_ALLOWED);
    assert_eq!(listed(&played.screen, SEND_BACK).len(), 100);
    // A read of everything starts the list again: what was said of the
    // press is gone, and the line says there may be more.
    played.key("r");
    assert_eq!(played.row_with("There may be more"), MAY_BE_MORE_100);
    assert!(
        !played.screen.contains("Could not load more") && played.red.is_empty(),
        "{}",
        played.screen
    );
    played.refuse_more = None;
    played.key("m");
    assert_eq!(played.asked(), [said("holdings", "after C99")]);
    assert_eq!(listed(&played.screen, SEND_BACK), numbered(1, 150));
}

#[test]
fn a_reason_that_ends_its_own_sentence_is_given_no_full_stop_more() {
    let mut played = Played {
        deposits: deposits_of(150),
        ..Default::default()
    }
    .open_at(120, 400);
    // (After a press that failed m works again: each press here fails
    // with the next reason.)
    for (reason, said) in [
        (
            "is the node still there?",
            "Could not load more: is the node still there? m more",
        ),
        (
            "the node is gone!",
            "Could not load more: the node is gone! m more",
        ),
        (
            "the node did not answer.",
            "Could not load more: the node did not answer. m more",
        ),
        (
            "the node did not answer",
            "Could not load more: the node did not answer. m more",
        ),
    ] {
        played.refuse_more = Some(reason.to_string());
        played.key("m");
        assert_eq!(played.row_below(RECEIVED), said);
    }
}

#[test]
fn an_answer_that_comes_after_the_list_was_read_again_is_dropped() {
    let mut played = Played {
        deposits: deposits_of(150),
        holdings: wrapped_of(150),
        hold_more: true,
        ..Default::default()
    }
    .open_at(120, 400);
    // More is asked for, and before the answer comes everything is read
    // again (r), from a list that changed meanwhile: its first deposit
    // was taken elsewhere.
    played.key("m");
    assert_eq!(played.asked(), [said("deposits", "after C99")]);
    played.deposits.remove(0);
    played.key("r");
    // The list from its start. Its line says there may be more, and no longer
    // that a call is out.
    assert_eq!(listed(&played.screen, TAKE), numbered(2, 101));
    assert_eq!(played.row_below(RECEIVED), MAY_BE_MORE_100);
    // THE LATE ANSWER (what followed the hundredth row of the list as it
    // was) is dropped: its rows are not put under those of the list as
    // it is, and the line stays.
    played.let_go();
    assert_eq!(
        listed(&played.screen, TAKE),
        numbered(2, 101),
        "the late answer's rows are not shown"
    );
    assert_eq!(played.row_below(RECEIVED), MAY_BE_MORE_100);
    // m then asks for what follows the list as it is: every deposit once.
    played.key("m");
    assert_eq!(played.asked(), [said("deposits", "after C99")]);
    assert_eq!(listed(&played.screen, TAKE), numbered(2, 150));
    assert!(!played.screen.contains("may be more"), "{}", played.screen);
    // A LATE FAILURE the same, with the wrapped tokens: nothing is said
    // of it on the list that was read again.
    played.key("Esc");
    played.key("h");
    played.hold_more = true;
    played.refuse_more = Some("the node did not answer".to_string());
    played.key("m");
    assert_eq!(played.asked(), [said("holdings", "after C99")]);
    played.refuse_more = None;
    played.key("r");
    played.let_go();
    assert_eq!(played.row_with("There may be more"), MAY_BE_MORE_100);
    assert!(
        !played.screen.contains("Could not load more") && played.red.is_empty(),
        "{}",
        played.screen
    );
    assert_eq!(listed(&played.screen, SEND_BACK).len(), 100);
}

// ---- the mark across a read ----

/// The rows of the screen that carry the mark, with their spaces as one.
fn marked(screen: &str) -> Vec<String> {
    screen
        .lines()
        .filter(|line| line.starts_with('▸'))
        .map(words)
        .collect()
}

#[test]
fn after_m_and_a_take_nothing_is_marked_and_enter_again_does_nothing() {
    let mut played = Played {
        deposits: deposits_of(250),
        waiting: vec![waiting(4, state::READY)],
        ..Default::default()
    }
    .open_at(120, 400);
    // THE MARK FOLLOWS ITS ROW BY WHAT IT IS: the third deposit is
    // marked, the first is taken elsewhere, and everything is read again.
    played.key("row:2");
    assert_eq!(
        marked(&played.screen),
        ["▸ 1.00 #3 Enter take into balance"]
    );
    played.deposits.remove(0);
    played.key("r");
    assert_eq!(
        marked(&played.screen),
        ["▸ 1.00 #3 Enter take into balance"]
    );
    // Enter takes it, and it is gone: NOTHING IS MARKED, not the deposit
    // that stands at its place now.
    played.key("Enter");
    assert_eq!(played.asked(), [said("take", "3")]);
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    // The road that was wrong: m twice (all 248 are shown), the 150th
    // deposit is marked, and Enter takes it.
    played.key("m");
    played.key("m");
    let shown = listed(&played.screen, TAKE);
    assert_eq!(shown.len(), 248);
    let taken = shown[149].clone();
    played.key("row:149");
    assert_eq!(
        marked(&played.screen),
        [format!("▸ 1.00 {taken} Enter take into balance")]
    );
    played.asked();
    played.key("Enter");
    assert_eq!(played.asked(), [said("take", &taken[1..])]);
    // The screen was read again: the first hundred are shown, and the
    // place that was marked is not among them. NOTHING IS MARKED: not a
    // deposit, and not the transfer given, which stands under the
    // deposits at the number the mark had.
    let shown = listed(&played.screen, TAKE);
    assert_eq!(shown.len(), 100);
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    // Enter takes nothing more, and does not receive the transfer.
    played.key("Enter");
    assert_eq!(played.asked(), Vec::<(String, String)>::new());
    // ↓ marks a row again, for everyone to see before a key acts on it:
    // the place the row had is past the rows shown, so the last of them.
    played.key("Down");
    let rows = marked(&played.screen);
    assert!(
        rows.len() == 1 && rows[0].ends_with("number 4"),
        "the mark is on {rows:?}"
    );
}

#[test]
fn a_marked_transfer_keeps_its_mark_after_a_read_that_shortens_the_deposits() {
    let mut played = Played {
        deposits: deposits_of(150),
        waiting: vec![waiting(4, state::READY), waiting(5, state::READY)],
        ..Default::default()
    }
    .open_at(120, 400);
    played.key("m");
    assert_eq!(listed(&played.screen, TAKE).len(), 150);
    // The first of the two transfers given is marked: it stands under
    // the 150 deposits.
    played.key("row:150");
    let on = |played: &Played, seq: u64| {
        let rows = marked(&played.screen);
        assert!(
            rows.len() == 1 && rows[0].ends_with(&format!("number {seq}")),
            "the mark is on {rows:?}, not on transfer number {seq}"
        );
    };
    on(&played, 4);
    // Read again: the first hundred deposits are shown, fifty rows fewer
    // above it. The mark is on the same transfer.
    played.key("r");
    assert_eq!(listed(&played.screen, TAKE).len(), 100);
    on(&played, 4);
    // By what it is, not by its place among the transfers: another was
    // given, and is listed before it.
    played.waiting.insert(0, waiting(3, state::READY));
    played.key("r");
    on(&played, 4);
    // Enter receives it, and it is gone from the list. Nothing is
    // marked: not the transfer after it, which Enter again would receive.
    played.asked();
    played.key("Enter");
    let asked = played.asked();
    assert_eq!(asked[0].0, "receive", "{asked:?}");
    assert!(asked[0].1.contains("|4|"), "{asked:?}");
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    played.key("Enter");
    assert_eq!(played.asked(), Vec::<(String, String)>::new());
    // ↓ marks the one that stands at its place now.
    played.key("Down");
    on(&played, 5);
}

#[test]
fn the_transfer_whose_address_is_typed_is_marked_again_after_a_read_meanwhile() {
    let mut played = Played {
        deposits: deposits_of(150),
        waiting: vec![waiting(4, state::READY), waiting(5, state::READY)],
        ..Default::default()
    }
    .open_at(120, 400);
    // After m, the first transfer given is marked (under 150 deposits),
    // and p opens the address of its network to be typed.
    played.key("m");
    played.key("row:150");
    played.key("p");
    assert!(
        played.screen.contains("Where that network is"),
        "{}",
        played.screen
    );
    // Something changed meanwhile: everything is read again, and the
    // first hundred deposits are shown.
    client::request(view, PLUGIN, 0, "transfers_changed", psio::to_pssz(&()));
    played.serve();
    assert_eq!(listed(&played.screen, TAKE).len(), 100);
    // Esc goes back to the row it was opened from: the same transfer.
    played.key("Esc");
    let rows = marked(&played.screen);
    assert!(
        rows.len() == 1 && rows[0].ends_with("number 4"),
        "the mark is on {rows:?}"
    );
}

#[test]
fn a_transfer_that_goes_away_while_its_address_is_typed_leaves_nothing_marked() {
    let mut played = Played {
        deposits: deposits_of(3),
        waiting: vec![
            waiting(4, state::READY),
            waiting(5, state::READY),
            waiting(6, state::READY),
        ],
        ..Default::default()
    }
    .open_at(120, 60);
    // The second transfer given is marked, and p opens the address of
    // its network to be typed.
    played.key("row:4");
    assert!(marked(&played.screen)[0].ends_with("number 5"));
    played.key("p");
    assert!(
        played.screen.contains("Where that network is"),
        "{}",
        played.screen
    );
    // Meanwhile that transfer is received elsewhere, and everything is
    // read again.
    played.waiting.remove(1);
    client::request(view, PLUGIN, 0, "transfers_changed", psio::to_pssz(&()));
    played.serve();
    // Esc goes back to the list with NOTHING MARKED: not the transfer
    // that stands at its place now. Enter receives nothing.
    played.key("Esc");
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    played.asked();
    played.key("Enter");
    assert_eq!(played.asked(), Vec::<(String, String)>::new());
    // The place it had is still known: ↓ marks the row that is there now.
    played.key("Down");
    let rows = marked(&played.screen);
    assert!(
        rows.len() == 1 && rows[0].ends_with("number 6"),
        "the mark is on {rows:?}"
    );
}

/// ESC FROM THE LINK'S FIELD goes back to the row that was marked when
/// the field opened, by what that row is, as Esc from the address's
/// field does: not to the screen's first row, which Enter would take.
#[test]
fn esc_from_the_links_field_goes_back_to_the_row_that_was_marked() {
    let mut played = Played {
        deposits: deposits_of(150),
        waiting: vec![
            waiting(4, state::READY),
            waiting(5, state::READY),
            waiting(6, state::READY),
        ],
        hold_more: true,
        ..Default::default()
    }
    .open_at(120, 400);
    let on = |played: &Played, seq: u64| {
        let rows = marked(&played.screen);
        assert!(
            rows.len() == 1 && rows[0].ends_with(&format!("number {seq}")),
            "the mark is on {rows:?}, not on transfer number {seq}"
        );
    };
    let open = |played: &mut Played| {
        played.key("l");
        assert!(
            played.screen.contains("Open a transfer by its link"),
            "{}",
            played.screen
        );
    };
    // The second transfer given is marked, under the hundred deposits
    // shown. l opens the field, something is typed, and Esc gives it up:
    // the mark is where it was.
    played.key("row:101");
    on(&played, 5);
    open(&mut played);
    played.keys("/rec");
    played.key("Esc");
    assert!(!played.screen.contains("Open a transfer by its link"));
    on(&played, 5);
    // m asks for more of the deposits, and its answer comes while a link
    // is typed: fifty rows more above the transfers. Esc: the same one.
    played.key("m");
    open(&mut played);
    played.let_go();
    assert_eq!(listed(&played.screen, TAKE).len(), 150);
    played.key("Esc");
    on(&played, 5);
    // A read lands while a link is typed (a deposit was taken elsewhere,
    // and the first hundred are shown again). Esc: the same one.
    open(&mut played);
    played.deposits.remove(0);
    client::request(view, PLUGIN, 0, "transfers_changed", psio::to_pssz(&()));
    played.serve();
    assert_eq!(listed(&played.screen, TAKE).len(), 100);
    played.key("Esc");
    on(&played, 5);
    // THE ROW GOES AWAY while a link is typed: Esc goes back to the list
    // with nothing marked, and Enter receives nothing.
    open(&mut played);
    played.waiting.remove(1);
    client::request(view, PLUGIN, 0, "transfers_changed", psio::to_pssz(&()));
    played.serve();
    played.key("Esc");
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    played.asked();
    played.key("Enter");
    assert_eq!(played.asked(), Vec::<(String, String)>::new());
    // Nothing was marked when the field opened: nothing is after Esc, and
    // the place of the row that went is still known for the arrows.
    open(&mut played);
    played.key("Esc");
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    played.key("Down");
    on(&played, 6);
}

#[test]
fn enter_twice_on_a_deposit_takes_one_and_the_next_is_not_marked() {
    let mut played = Played {
        deposits: deposits_of(3),
        waiting: vec![waiting(4, state::READY)],
        ..Default::default()
    }
    .open_at(120, 60);
    assert_eq!(
        marked(&played.screen),
        ["▸ 1.00 #1 Enter take into balance"]
    );
    // Enter takes the deposit that is marked, and it is gone. NOTHING IS
    // MARKED: not the deposit that stands at its place now.
    played.key("Enter");
    assert_eq!(played.asked(), [said("take", "1")]);
    assert_eq!(listed(&played.screen, TAKE), ["#2", "#3"]);
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    // Enter again takes nothing, and receives nothing.
    played.key("Enter");
    assert_eq!(played.asked(), Vec::<(String, String)>::new());
    assert_eq!(listed(&played.screen, TAKE), ["#2", "#3"]);
}

#[test]
fn f_twice_forgets_one_transfer_and_the_next_is_not_marked() {
    let mut played = Played {
        deposits: deposits_of(2),
        waiting: vec![
            waiting(4, state::READY),
            waiting(5, state::READY),
            waiting(6, state::READY),
        ],
        ..Default::default()
    }
    .open_at(120, 60);
    played.key("row:2");
    assert!(marked(&played.screen)[0].ends_with("number 4"));
    // f forgets the transfer that is marked. NOTHING IS MARKED: not the
    // transfer that stands at its place now.
    played.key("f");
    assert_eq!(
        played.asked(),
        [said("forget_link", &format!("{}|4", there()))]
    );
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    assert_eq!(given(&played.screen), ["5", "6"]);
    // f again forgets nothing; nor do Enter and v act on a row.
    played.key("f");
    played.key("Enter");
    played.key("v");
    assert_eq!(played.asked(), Vec::<(String, String)>::new());
    assert_eq!(given(&played.screen), ["5", "6"]);
}

#[test]
fn after_a_take_down_marks_the_row_that_took_the_place_and_up_the_one_before() {
    let mut played = Played {
        deposits: deposits_of(6),
        waiting: vec![waiting(4, state::READY)],
        ..Default::default()
    }
    .open_at(120, 60);
    let on = |played: &Played, token: u32| {
        assert_eq!(
            marked(&played.screen),
            [format!("▸ 1.00 #{token} Enter take into balance")]
        );
    };
    // The row at the third place is marked and taken: nothing is marked.
    let take = |played: &mut Played, token: u32| {
        played.key("row:2");
        on(played, token);
        played.key("Enter");
        assert_eq!(played.asked(), [said("take", &token.to_string())]);
        assert_eq!(marked(&played.screen), Vec::<String>::new());
    };
    // ↓ MARKS THE ROW THAT STANDS AT ITS PLACE NOW: the fourth deposit.
    take(&mut played, 3);
    played.key("Down");
    on(&played, 4);
    // (From there the keys go on as ever: the place is forgotten.)
    played.key("Up");
    on(&played, 2);
    // ↑ MARKS THE ONE BEFORE THAT PLACE: the second deposit.
    take(&mut played, 4);
    played.key("Up");
    on(&played, 2);
    // The place is the one the row had when it went away. A read after
    // that marks no row, and the place is still known.
    take(&mut played, 5);
    played.key("r");
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    played.key("Down");
    on(&played, 6);
    // Where the screen is left and opened again, its first row is marked
    // as ever.
    take(&mut played, 6);
    played.key("Esc");
    played.key("w");
    on(&played, 1);
}

/// WHERE NOTHING IS MARKED THE LINE OF KEYS NAMES THE ARROWS, which mark
/// a row again, and none of Enter, p, v and f, which do nothing then. By
/// each road that ends with nothing marked: a take, a receive, a forget,
/// and a row gone by another's doing.
#[test]
fn where_nothing_is_marked_the_line_of_keys_names_the_arrows_and_no_key_of_a_row() {
    let mut played = Played {
        deposits: deposits_of(3),
        waiting: vec![
            waiting(4, state::READY),
            waiting(5, state::READY),
            waiting(6, state::READY),
        ],
        ..Default::default()
    }
    .open_at(120, 60);
    let nothing_marked = |played: &Played| {
        assert_eq!(marked(&played.screen), Vec::<String>::new());
        assert_eq!(played.hint, RECEIVED_KEYS_NO_ROW);
    };
    // (A KEY OF A TRANSFER IS NAMED ONLY WITH A TRANSFER MARKED: on a
    // deposit, whose label begins with #, p, v and f do nothing.)
    let on = |played: &Played, what: &str| {
        let rows = marked(&played.screen);
        assert!(
            rows.len() == 1 && rows[0].contains(what),
            "the mark is on {rows:?}, not on {what}"
        );
        let keys = match what.starts_with('#') {
            true => DEPOSIT_KEYS,
            false => RECEIVED_KEYS,
        };
        assert_eq!(played.hint, keys);
    };
    on(&played, "#1");
    // (And they do nothing there: nothing is asked.)
    played.key("p");
    played.key("v");
    played.key("f");
    assert_eq!(played.asked(), Vec::<(String, String)>::new());
    on(&played, "#1");
    // A TAKE. An arrow marks a row, and the keys of a row are named again.
    played.key("Enter");
    assert_eq!(played.asked(), [said("take", "1")]);
    nothing_marked(&played);
    played.key("Down");
    on(&played, "#2");
    // A RECEIVE: the first transfer, under the two deposits.
    played.key("row:2");
    on(&played, "number 4");
    played.key("Enter");
    assert_eq!(
        played.asked(),
        [said("receive", &format!("{}|4|", there()))]
    );
    nothing_marked(&played);
    // A FORGET.
    played.key("row:2");
    on(&played, "number 5");
    played.key("f");
    assert_eq!(
        played.asked(),
        [said("forget_link", &format!("{}|5", there()))]
    );
    nothing_marked(&played);
    // A ROW GONE BY ANOTHER'S DOING: the last transfer is marked, and is
    // received elsewhere.
    played.key("Down");
    on(&played, "number 6");
    played.waiting.clear();
    client::request(view, PLUGIN, 0, "transfers_changed", psio::to_pssz(&()));
    played.serve();
    nothing_marked(&played);
    // THE LAST ROWS GO: the screen has no row, and the line names no
    // arrows either.
    played.key("Up");
    on(&played, "#3");
    played.key("Enter");
    played.key("Up");
    on(&played, "#2");
    played.key("Enter");
    assert_eq!(played.asked(), [said("take", "3"), said("take", "2")]);
    assert_eq!(listed(&played.screen, TAKE), Vec::<String>::new());
    assert_eq!(played.hint, "l open a link   r read again   Esc back");
}

/// The same where the list goes on: the arrows, and m.
#[test]
fn where_nothing_is_marked_and_the_list_goes_on_the_line_names_the_arrows_and_m() {
    let mut played = Played {
        deposits: deposits_of(150),
        ..Default::default()
    }
    .open_at(120, 300);
    assert_eq!(played.hint, DEPOSIT_KEYS_MORE);
    played.key("Enter");
    assert_eq!(played.asked(), [said("take", "1")]);
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    assert_eq!(played.hint, RECEIVED_KEYS_NO_ROW_MORE);
}

/// A SCREEN WITH NO ROW names neither the arrows nor a key of a row.
#[test]
fn a_screen_with_no_row_names_no_arrows_and_no_key_of_a_row() {
    let mut played = Played::default().open();
    played.key("w");
    assert_eq!(played.hint, "l open a link   r read again   Esc back");
    played.key("Esc");
    played.key("h");
    assert_eq!(played.hint, "r read again   Esc back");
    played.key("Esc");
    played.key("o");
    assert_eq!(played.hint, "r read again   Esc back");
}

#[test]
fn the_screen_is_drawn_at_the_end_of_each_read_while_another_is_out() {
    let mut played = Played {
        deposits: deposits_of(3),
        announce: true,
        ..Default::default()
    }
    .open_at(120, 60);
    // Enter takes the first deposit. The plugin says that something
    // changed before it answers, and the view reads on that word; the
    // answer finds that read out, so one more follows it. THAT SECOND
    // READ IS HELD BACK.
    played.hold_load = Some(played.loads + 2);
    played.key("Enter");
    assert_eq!(played.asked(), [said("take", "1")]);
    assert_eq!(
        played.loads, 3,
        "one read at the start, and two for the take"
    );
    // The first of the two is in, and the keys act on its lists. THE
    // SCREEN SHOWS THOSE LISTS: the deposit taken is not on it.
    assert_eq!(
        listed(&played.screen, TAKE),
        ["#2", "#3"],
        "{}",
        played.screen
    );
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    // So Enter again takes nothing: no row is marked, on the screen or
    // for the keys.
    played.key("Enter");
    assert_eq!(played.asked(), Vec::<(String, String)>::new());
    // The second read comes: the same.
    played.let_go();
    assert_eq!(listed(&played.screen, TAKE), ["#2", "#3"]);
    assert_eq!(marked(&played.screen), Vec::<String>::new());
}

#[test]
fn an_answer_to_m_that_comes_while_an_address_is_typed_leaves_the_mark_on_its_transfer() {
    let mut played = Played {
        deposits: deposits_of(150),
        waiting: vec![waiting(4, state::READY), waiting(5, state::READY)],
        hold_more: true,
        ..Default::default()
    }
    .open_at(120, 400);
    // The first transfer given is marked, under the hundred deposits
    // shown. m asks for more of them, and its answer is held back.
    played.key("row:100");
    played.key("m");
    assert_eq!(played.asked(), [said("deposits", "after C99")]);
    // Before it comes, p opens the address of that transfer's network.
    played.key("p");
    assert!(
        played.screen.contains("Where that network is"),
        "{}",
        played.screen
    );
    // The answer comes while the address is typed: fifty deposits more,
    // above the transfers.
    played.let_go();
    assert_eq!(listed(&played.screen, TAKE).len(), 150);
    // Esc goes back to the row it was opened from: the same transfer, not
    // the deposit that stands at its old place.
    played.key("Esc");
    let rows = marked(&played.screen);
    assert!(
        rows.len() == 1 && rows[0].ends_with("number 4"),
        "the mark is on {rows:?}"
    );
}

#[test]
fn a_read_that_lands_while_p_asks_what_is_kept_leaves_the_mark_on_its_transfer() {
    let mut played = Played {
        deposits: deposits_of(3),
        waiting: vec![waiting(4, state::READY), waiting(5, state::READY)],
        ..Default::default()
    }
    .open_at(120, 60);
    // The first transfer given is marked, under three deposits. p asks
    // what is kept for its network, and the answer is held back.
    played.key("row:3");
    played.hold = Some("provider");
    played.key("p");
    assert_eq!(played.asked(), [said("provider", &there())]);
    // Meanwhile the first deposit is taken elsewhere, and everything is
    // read again: the transfer stands one row higher, and is marked.
    played.deposits.remove(0);
    client::request(view, PLUGIN, 0, "transfers_changed", psio::to_pssz(&()));
    played.serve();
    assert_eq!(listed(&played.screen, TAKE).len(), 2);
    assert!(marked(&played.screen)[0].ends_with("number 4"));
    // The answer comes, and the address's field opens. Esc goes back to
    // the same transfer: not to the row at the number it had before.
    played.let_go();
    assert!(
        played.screen.contains("Where that network is"),
        "{}",
        played.screen
    );
    played.key("Esc");
    let rows = marked(&played.screen);
    assert!(
        rows.len() == 1 && rows[0].ends_with("number 4"),
        "the mark is on {rows:?}"
    );
}

#[test]
fn a_screen_left_while_a_call_of_the_address_is_out_is_not_opened_again() {
    let mut played = Played {
        deposits: deposits_of(3),
        waiting: vec![waiting(4, state::READY), waiting(5, state::READY)],
        ..Default::default()
    }
    .open_at(120, 60);
    let on_the_menu = |played: &Played| {
        assert!(
            played.screen.contains("  s   Send to another network")
                && !played.screen.contains("Where that network is")
                && !played.screen.contains("Waiting for you"),
            "{}",
            played.screen
        );
    };
    // p asks what is kept for the network of the first transfer given;
    // the answer is held back, and Esc leaves the list meanwhile.
    played.key("row:3");
    played.hold = Some("provider");
    played.key("p");
    played.key("Esc");
    on_the_menu(&played);
    // The answer comes: no field opens over the menu.
    played.let_go();
    on_the_menu(&played);
    // Again, and this time an address is typed and Enter keeps it: that
    // answer is held back, and Esc twice leaves the field and the list.
    played.key("w");
    played.key("row:3");
    played.key("p");
    played.keys("new.example");
    played.hold = Some("set_provider");
    played.key("Enter");
    played.key("Esc");
    played.key("Esc");
    on_the_menu(&played);
    // The answer comes: it is said that the address is kept, and the
    // menu stays. The list is not opened again.
    played.let_go();
    assert_eq!(played.green, "Kept: that network is at new.example.");
    on_the_menu(&played);
}

/// THE SAME FOR THE LINK'S ENTER, whose call asks the other network and
/// can be slow: where the field was left meanwhile, no screen opens and
/// no mark is set. The link is kept all the same.
#[test]
fn a_links_field_left_while_the_link_is_opened_opens_no_screen_and_moves_no_mark() {
    let mut played = Played {
        waiting: vec![waiting(4, state::READY), waiting(5, state::READY)],
        found: Some(waiting(9, state::READY)),
        ..Default::default()
    }
    .open_at(120, 60);
    let link_typed = |played: &mut Played, seq: u64| {
        played.key("l");
        played.keys(&link_of(&there(), seq));
    };
    // The second transfer is marked. A link is typed, and Enter opens
    // it: the answer is held back. Esc gives the field up meanwhile.
    played.key("w");
    played.key("Down");
    link_typed(&mut played, 9);
    played.hold = Some("add_link");
    played.key("Enter");
    assert_eq!(
        played.asked(),
        [said("add_link", &format!("{}|9|{BODY}", there()))]
    );
    played.key("Esc");
    assert_eq!(played.row_with("▸"), "▸ 10.00 #12 for bob number 5");
    // The answer comes: the link is kept and its transfer listed. THE
    // MARK IS WHERE THE PERSON HAS IT, and Enter receives that one.
    played.let_go();
    assert_eq!(given(&played.screen), ["4", "5", "9"]);
    assert_eq!(played.row_with("▸"), "▸ 10.00 #12 for bob number 5");
    // That it is kept is said: Esc gave up the field, not the link.
    assert_eq!(played.green, "The link is kept.");
    // Another link, and this time the person goes on to the send form
    // and types there before the answer comes.
    played.found = Some(waiting(10, state::READY));
    link_typed(&mut played, 10);
    played.hold = Some("add_link");
    played.key("Enter");
    played.key("Esc");
    played.key("Esc");
    played.key("s");
    played.keys("cf");
    played.asked();
    let on_the_form = |played: &Played, token: &str| {
        assert!(
            played.screen.starts_with("Send to another network"),
            "{}",
            played.screen
        );
        assert_eq!(played.row_with("Token "), format!("Token {token}"));
    };
    // THE FORM STAYS, and the next key is one of the form's.
    played.let_go();
    on_the_form(&played, "cf");
    played.keys("e");
    on_the_form(&played, "cfe");
    assert_eq!(played.asked(), Vec::<(String, String)>::new());
    // The link was kept: the menu counts it.
    played.key("Esc");
    assert_eq!(
        played.row_with("  w   "),
        "w Received, not yet in your balance 4 you were given"
    );
    // A link that is only shown (the account was signed out elsewhere):
    // the same. The menu stays, and nothing is said over it.
    played.signed_out = true;
    played.found = Some(api::Waiting {
        kept: false,
        ..waiting(11, state::READY)
    });
    played.key("w");
    link_typed(&mut played, 11);
    played.hold = Some("transfer");
    played.key("Enter");
    played.key("Esc");
    played.key("Esc");
    played.let_go();
    assert!(
        played.screen.starts_with("Bridge") && !played.screen.contains("Waiting for you"),
        "{}",
        played.screen
    );
    assert_eq!(played.green, "");
    // It is shown all the same, under the transfers listed, when the
    // person opens the list.
    played.key("w");
    assert_eq!(given(&played.screen), ["4", "5", "9", "10", "11"]);
}

/// AND FOR THE FIRST READ: it opens the screen of what arrived only
/// where the person is still on the menu when it comes.
#[test]
fn the_first_read_opens_no_screen_over_one_the_person_chose_meanwhile() {
    // The first read is held back: the menu is shown, with no counts.
    let mut played = Played {
        deposits: deposits_of(2),
        hold_load: Some(1),
        ..Default::default()
    }
    .open();
    assert!(played.screen.starts_with("Bridge"), "{}", played.screen);
    // The person opens the send form and types.
    played.key("s");
    played.keys("cf");
    let on_the_form = |played: &Played, token: &str| {
        assert!(
            played.screen.starts_with("Send to another network"),
            "{}",
            played.screen
        );
        assert_eq!(played.row_with("Token "), format!("Token {token}"));
    };
    // The read comes: two deposits arrived. THE FORM STAYS, and the
    // next key is one of the form's.
    played.let_go();
    on_the_form(&played, "cf");
    played.keys("e");
    on_the_form(&played, "cfe");
    assert!(played.asked().is_empty());
    // The menu says what arrived.
    played.key("Esc");
    assert_eq!(
        played.row_with("  w   "),
        "w Received, not yet in your balance 2 to take"
    );
}

/// The menu the person came back to is not the menu the view opened on:
/// the first read opens no screen over it either.
#[test]
fn the_first_read_opens_no_screen_over_the_menu_the_person_came_back_to() {
    let mut played = Played {
        deposits: deposits_of(2),
        hold_load: Some(1),
        ..Default::default()
    }
    .open();
    played.key("s");
    played.key("Esc");
    assert!(played.screen.starts_with("Bridge"), "{}", played.screen);
    // The read comes: the menu stays, and says what arrived.
    played.let_go();
    assert!(played.screen.starts_with("Bridge"), "{}", played.screen);
    assert_eq!(
        played.row_with("  w   "),
        "w Received, not yet in your balance 2 to take"
    );
}

/// AND FOR A SEND: where the form was left while the call was out, the
/// screen of what is on its way is not opened; that it was sent is said.
/// A network not sent to before: the form is not put back, and it is
/// said that nothing was sent.
#[test]
fn a_send_form_left_while_the_send_is_out_is_not_put_back_and_opens_no_screen() {
    let mut played = Played::default().open();
    let form_filled = |played: &mut Played, to: &str| {
        played.key("s");
        played.keys("cfe");
        played.key("Tab");
        played.keys("10");
        played.key("Tab");
        played.keys(to);
    };
    let on_the_menu = |played: &Played| {
        assert!(
            played.screen.starts_with("Bridge")
                && played.screen.contains("  s   Send to another network"),
            "{}",
            played.screen
        );
    };
    // Enter sends: the answer is held back, and Esc leaves the form.
    form_filled(&mut played, "bob@chain-b.example");
    played.hold = Some("send_to");
    played.key("Enter");
    played.key("Esc");
    on_the_menu(&played);
    // The answer comes. THE MENU STAYS; it is said that it was sent, and
    // the client is asked to finish it, as ever.
    played.let_go();
    on_the_menu(&played);
    assert_eq!(played.green, "Sent 10 cfe to bob@chain-b.example, as number 0. It is on its way. Finish it on the bridge's page: https://home.chain-a.example/@bridge/");
    assert_eq!(
        played.asked(),
        [
            said("send_to", "cfe|10|bob@chain-b.example|7"),
            said("carry", "chain-b.example|0|true")
        ]
    );
    assert_eq!(
        played.row_with("  o   "),
        "o On its way 1 transfer you sent"
    );
    // A network not sent to before: it is looked at first, and that
    // answer is held back. Esc leaves the form.
    form_filled(&mut played, "bob@new.example");
    played.hold = Some("meet");
    played.key("Enter");
    played.key("Esc");
    played.let_go();
    // THE FORM IS NOT PUT BACK over the menu, and Enter is not asked
    // for: it says that nothing was sent.
    on_the_menu(&played);
    assert_eq!(played.green, NOT_SENT_LEFT);
    assert_eq!(
        played.asked(),
        [
            said("send_to", "cfe|10|bob@new.example|7"),
            said("meet", "new.example")
        ]
    );
}

/// What the view says where the form was left before a network not sent
/// to before was shown: words of that press only.
const NOT_SENT_LEFT: &str = "Not sent: you left the form before new.example was shown to you.";

/// ONE PRESS SENDS ONCE: while a call of a form is out, Enter on that
/// form does nothing. Not a second send, and not a second look at a
/// network. When the call is answered, also with a refusal, the form
/// takes Enter again.
#[test]
fn enter_on_a_form_whose_call_is_out_does_nothing() {
    let mut played = Played::default().open_at(120, 60);
    let form_filled = |played: &mut Played, to: &str| {
        played.key("s");
        played.keys("cfe");
        played.key("Tab");
        played.keys("10");
        played.key("Tab");
        played.keys(to);
    };
    let send_to = |to: &str| said("send_to", &format!("cfe|10|{to}|7"));
    // Enter sends: the answer is held back. Enter again, and again.
    form_filled(&mut played, "bob@chain-b.example");
    played.hold = Some("send_to");
    played.key("Enter");
    played.key("Enter");
    played.key("Enter");
    assert_eq!(played.asked(), [send_to("bob@chain-b.example")]);
    // ANOTHER FORM IS ANOTHER: the person leaves this one, fills a new
    // one, and its Enter sends while the first send is still out.
    played.key("Esc");
    form_filled(&mut played, "amy@chain-b.example");
    played.key("Enter");
    played.key("Enter");
    assert_eq!(played.asked(), [send_to("amy@chain-b.example")]);
    // The answers come: two transfers are on their way, no more.
    played.let_go();
    assert!(played.screen.starts_with("On its way"), "{}", played.screen);
    assert_eq!(played.sent.len(), 2);
    played.key("Esc");
    played.asked();
    // A REFUSAL ENDS THE CALL: the form takes Enter again.
    form_filled(&mut played, "bob@chain-b.example");
    played.refuse = Some("the wallet has not that much".to_string());
    played.key("Enter");
    assert_eq!(played.red, "the wallet has not that much");
    played.refuse = None;
    played.key("Enter");
    assert_eq!(
        played.asked(),
        [
            send_to("bob@chain-b.example"),
            send_to("bob@chain-b.example"),
            said("carry", "chain-b.example|2|true")
        ]
    );
    played.key("Esc");
    // A NETWORK NOT SENT TO BEFORE is looked at first: that answer is
    // held back, and Enter again asks nothing, not to look either.
    form_filled(&mut played, "bob@new.example");
    played.hold = Some("meet");
    played.key("Enter");
    played.key("Enter");
    played.key("Enter");
    assert_eq!(
        played.asked(),
        [send_to("bob@new.example"), said("meet", "new.example")]
    );
    // It is shown, and the form takes Enter again. That the network is
    // kept is refused once: said in red, and Enter works after that.
    played.let_go();
    assert!(
        played
            .green
            .starts_with("You have not sent to new.example before."),
        "{}",
        played.green
    );
    let used = "new.example was used for another chain before";
    played.refuse_use = Some(used.to_string());
    played.key("Enter");
    assert_eq!(played.red, used);
    let keep = said("use_provider", &format!("new.example|{}", third()));
    assert_eq!(played.asked(), [keep.clone()]);
    played.refuse_use = None;
    played.key("Enter");
    assert_eq!(
        played.asked(),
        [
            keep,
            send_to("bob@new.example"),
            said("carry", "new.example|0|true")
        ]
    );
    assert!(played.screen.starts_with("On its way"), "{}", played.screen);
}

/// A FORM LEFT AND ANOTHER OPENED IS ANOTHER FORM: the answer to the
/// first one's Enter does not put its fields back over the new one, and
/// opens no screen over it.
#[test]
fn a_form_left_and_another_opened_is_not_put_back_over_the_new_one() {
    let mut played = Played::default().open();
    let form_filled = |played: &mut Played, to: &str| {
        played.key("s");
        played.keys("cfe");
        played.key("Tab");
        played.keys("10");
        played.key("Tab");
        played.keys(to);
    };
    let typed = |played: &Played| {
        assert!(
            played.screen.starts_with("Send to another network"),
            "{}",
            played.screen
        );
        (
            field(&played.screen, "Token"),
            field(&played.screen, "Amount"),
            field(&played.screen, "To"),
        )
    };
    let as_typed = ("te".to_string(), String::new(), String::new());
    // A network not sent to before is looked at first: that answer is
    // held back. The person leaves the form, opens another and types.
    form_filled(&mut played, "bob@new.example");
    played.hold = Some("meet");
    played.key("Enter");
    played.key("Esc");
    played.key("s");
    played.keys("te");
    played.asked();
    // The answer comes. THE NEW FORM STAYS AS TYPED: the fields of the
    // one that was left are not put back over it.
    played.let_go();
    assert_eq!(typed(&played), as_typed);
    assert_eq!(played.green, NOT_SENT_LEFT);
    // And Enter on it is the new form's: the network the old one named
    // is not kept, and the old one's transfer is not sent.
    played.refuse = Some("write who receives it as name@network".to_string());
    played.key("Enter");
    assert_eq!(played.asked(), [said("send_to", "te|||7")]);
    played.refuse = None;
    played.key("Esc");
    // A send is out: its answer is held back. The person leaves the
    // form, opens another and types. The answer comes: THE SCREEN OF
    // WHAT IS ON ITS WAY DOES NOT OPEN OVER THE NEW FORM; that it was
    // sent is said.
    form_filled(&mut played, "bob@chain-b.example");
    played.hold = Some("send_to");
    played.key("Enter");
    played.key("Esc");
    played.key("s");
    played.keys("te");
    played.let_go();
    assert_eq!(typed(&played), as_typed);
    assert!(
        played
            .green
            .starts_with("Sent 10 cfe to bob@chain-b.example"),
        "{}",
        played.green
    );
}

/// THE SAME FOR THE TWO FIELDS of the first screen: one that was left,
/// and opened again, is not closed by the answer to the first one's
/// Enter, and what is typed in it stays.
#[test]
fn a_field_left_and_opened_again_is_not_closed_by_the_first_ones_answer() {
    let mut played = Played {
        waiting: vec![waiting(4, state::READY), waiting(5, state::READY)],
        found: Some(waiting(9, state::READY)),
        ..Default::default()
    }
    .open_at(120, 60);
    // A link is typed, and Enter opens it: the answer is held back. Esc
    // gives the field up, l opens it again, and another link is begun.
    played.key("w");
    played.key("l");
    played.keys(&link_of(&there(), 9));
    played.hold = Some("add_link");
    played.key("Enter");
    played.key("Esc");
    played.key("l");
    played.keys("/receive?from=");
    // The answer comes: the link is kept, and its transfer listed. THE
    // FIELD STAYS OPEN, with what was typed in it.
    played.let_go();
    assert_eq!(given(&played.screen), ["4", "5", "9"]);
    assert!(
        played.screen.contains("Open a transfer by its link"),
        "{}",
        played.screen
    );
    assert_eq!(played.row_with("  Link   "), "Link /receive?from=");
    assert_eq!(played.green, "The link is kept.");
    // Esc goes back to the row that was marked, not to the new transfer.
    played.key("Esc");
    assert_eq!(played.row_with("▸"), "▸ 10.00 #12 for bob number 4");
    // THE ADDRESS'S FIELD: Enter keeps an address, and that answer is
    // held back. Esc, and p opens the field again; a letter is typed.
    played.key("p");
    played.keys("new.example");
    played.hold = Some("set_provider");
    played.key("Enter");
    played.key("Esc");
    played.key("p");
    played.keys("x");
    // The answer comes: it is said that the address is kept, and THE
    // FIELD STAYS OPEN, with what was typed in it.
    played.let_go();
    assert_eq!(played.green, "Kept: that network is at new.example.");
    assert!(
        played.screen.contains("Where that network is"),
        "{}",
        played.screen
    );
    assert_eq!(played.row_with("  Root host   "), "Root host new.examplex");
}

/// AND FOR p: where the list was left and opened again while its call
/// was out, the answer opens no field over it.
#[test]
fn an_answer_to_p_opens_no_field_over_the_list_opened_again() {
    let mut played = Played {
        waiting: vec![waiting(4, state::READY), waiting(5, state::READY)],
        ..Default::default()
    }
    .open_at(120, 60);
    played.key("w");
    played.hold = Some("provider");
    played.key("p");
    played.key("Esc");
    played.key("w");
    played.key("Down");
    played.let_go();
    assert!(
        played.screen.contains("Waiting for you")
            && !played.screen.contains("Where that network is"),
        "{}",
        played.screen
    );
    assert_eq!(played.row_with("▸"), "▸ 10.00 #12 for bob number 5");
}

/// AND FOR b on the tokens' screen, which asks where the token's home
/// network is before it opens the form: where that screen was left
/// meanwhile, no form opens.
#[test]
fn b_opens_no_form_where_the_tokens_screen_was_left_meanwhile() {
    let mut played = Played {
        holdings: holdings(),
        ..Default::default()
    }
    .open();
    played.key("h");
    played.hold = Some("used_providers");
    played.key("b");
    played.key("Esc");
    assert!(played.screen.starts_with("Bridge"), "{}", played.screen);
    played.let_go();
    assert!(played.screen.starts_with("Bridge"), "{}", played.screen);
    // (With its answer at once the form opens, as ever.)
    played.key("h");
    played.key("b");
    assert!(
        played.screen.starts_with("Send to another network"),
        "{}",
        played.screen
    );
    assert_eq!(field(&played.screen, "To"), "@chain-b.example");
}

/// WHAT IS SAID STAYS where the answer to p comes after the list was
/// left: it opens no field there, and empties no line.
#[test]
fn what_is_said_stays_where_the_answer_to_p_comes_after_the_list_was_left() {
    let mut played = Played {
        waiting: vec![waiting(4, state::READY), waiting(5, state::READY)],
        ..Default::default()
    }
    .open_at(120, 60);
    // A transfer is forgotten, and it is said. Then p on the other: its
    // answer is held back, and Esc leaves the list.
    played.key("w");
    played.key("f");
    let forgotten =
        "Transfer number 4 is no longer shown here. It can still be received by its link.";
    assert_eq!(played.green, forgotten);
    played.key("Down");
    assert_eq!(played.row_with("▸"), "▸ 10.00 #12 for bob number 5");
    played.hold = Some("provider");
    played.key("p");
    played.key("Esc");
    assert_eq!(played.green, forgotten);
    // The answer comes: the menu stays, and so does what was said.
    played.let_go();
    assert!(played.screen.starts_with("Bridge"), "{}", played.screen);
    assert_eq!(played.green, forgotten);
}

#[test]
fn a_read_that_lands_while_an_address_is_kept_leaves_the_mark_on_its_transfer() {
    let mut played = Played {
        deposits: deposits_of(3),
        waiting: vec![waiting(4, state::READY), waiting(5, state::READY)],
        ..Default::default()
    }
    .open_at(120, 60);
    // An address is typed for the network of the first transfer given.
    // Enter keeps it: the answer to that is held back.
    played.key("row:3");
    played.key("p");
    played.keys("new.example");
    played.asked();
    played.hold = Some("set_provider");
    played.key("Enter");
    assert_eq!(
        played.asked(),
        [said("set_provider", &format!("{}|new.example", there()))]
    );
    // Meanwhile the first deposit is taken elsewhere, and everything is
    // read again.
    played.deposits.remove(0);
    client::request(view, PLUGIN, 0, "transfers_changed", psio::to_pssz(&()));
    played.serve();
    // The answer comes: the list again, with the mark on the same
    // transfer, not on the row at the number it had before.
    played.let_go();
    assert_eq!(listed(&played.screen, TAKE).len(), 2);
    let rows = marked(&played.screen);
    assert!(
        rows.len() == 1 && rows[0].ends_with("number 4"),
        "the mark is on {rows:?}"
    );
}

#[test]
fn while_a_link_or_an_address_is_typed_m_is_a_letter_and_no_key_is_named() {
    let mut played = Played {
        deposits: deposits_of(150),
        waiting: vec![waiting(4, state::READY)],
        ..Default::default()
    }
    .open_at(120, 300);
    assert_eq!(played.row_below(RECEIVED), MAY_BE_MORE_100);
    // l opens the field a link is typed in. The list still says that it
    // may go on, and names no key: here m is a letter of the link.
    played.key("l");
    assert_eq!(
        played.row_below(RECEIVED),
        "There may be more than these 100."
    );
    assert!(!played.screen.contains("m more"), "{}", played.screen);
    assert!(!played.hint.contains("m more"), "{}", played.hint);
    played.asked();
    played.keys("mm");
    assert!(
        played.screen.contains("\n  Link   mm\n"),
        "{}",
        played.screen
    );
    assert!(played.asked().is_empty(), "m asked for nothing");
    assert_eq!(listed(&played.screen, TAKE).len(), 100);
    // Esc: back on the list, and the key is named again.
    played.key("Esc");
    assert_eq!(played.row_below(RECEIVED), MAY_BE_MORE_100);
    assert_eq!(played.hint, DEPOSIT_KEYS_MORE);
    // The same where the address of a network is typed (p on the
    // transfer given, the row under the hundred deposits).
    played.key("row:100");
    played.key("p");
    assert!(
        played.screen.contains("Where that network is"),
        "{}",
        played.screen
    );
    assert_eq!(
        played.row_below(RECEIVED),
        "There may be more than these 100."
    );
    assert!(!played.screen.contains("m more"), "{}", played.screen);
    assert!(!played.hint.contains("m more"), "{}", played.hint);
    played.asked();
    played.key("m");
    assert!(
        played.screen.contains("\n  Root host   m\n"),
        "{}",
        played.screen
    );
    assert!(played.asked().is_empty(), "m asked for nothing");
    assert_eq!(listed(&played.screen, TAKE).len(), 100);
}

#[test]
fn a_list_emptied_leaves_nothing_marked_and_enter_does_nothing() {
    let mut played = Played {
        deposits: vec![deposit()],
        waiting: vec![waiting(4, state::READY)],
        ..Default::default()
    }
    .open();
    // The one transfer given is marked, and forgotten: the transfers
    // have no row left. Nothing is marked: the mark does not move to the
    // deposit above. Enter does nothing.
    played.key("Down");
    assert!(marked(&played.screen)[0].ends_with("number 4"));
    played.key("f");
    assert_eq!(played.asked()[0].0, "forget_link");
    assert!(played.screen.contains(TAKE), "{}", played.screen);
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    played.key("Enter");
    assert!(played.asked().is_empty(), "no row is marked");
    // ↑ marks a row again: the one before the place the transfer had,
    // which is the deposit.
    played.key("Up");
    assert_eq!(
        marked(&played.screen),
        ["▸ 10.00 #12 Enter take into balance"]
    );
    // Enter takes it, and the deposits have no row left either.
    played.key("Enter");
    assert_eq!(played.asked(), [said("take", "12")]);
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    played.key("Enter");
    assert!(played.asked().is_empty());
}

#[test]
fn where_nothing_is_marked_m_brings_rows_and_marks_none() {
    // The first page of the deposits comes with no row and says there
    // may be more; m brings the one deposit.
    let mut played = Played {
        deposits: vec![deposit()],
        deposits_empty_at: vec![0],
        waiting: vec![waiting(4, state::READY)],
        ..Default::default()
    }
    .open();
    // (No deposit row: it opened on the menu.) The transfer given is the
    // one row, and is marked; m puts the deposit above it, and the mark
    // stays on the transfer.
    played.key("w");
    played.key("m");
    assert_eq!(listed(&played.screen, TAKE), ["#12"]);
    assert!(marked(&played.screen)[0].ends_with("number 4"));
    // The deposit is marked; a read shows the first page again, which
    // has no row: the deposits have none left, and nothing is marked.
    played.key("Up");
    assert_eq!(
        marked(&played.screen),
        ["▸ 10.00 #12 Enter take into balance"]
    );
    played.key("r");
    assert!(listed(&played.screen, TAKE).is_empty());
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    // m brings the deposit again: still nothing is marked.
    played.asked();
    played.key("m");
    assert_eq!(played.asked(), [said("deposits", "after C-1x")]);
    assert_eq!(listed(&played.screen, TAKE), ["#12"]);
    assert_eq!(marked(&played.screen), Vec::<String>::new());
}

#[test]
fn the_mark_of_the_tokens_screen_stays_on_its_token_or_on_none_after_a_read() {
    let mut played = Played {
        holdings: wrapped_of(150),
        ..Default::default()
    }
    .open_at(120, 400);
    played.key("h");
    played.key("row:49");
    assert_eq!(
        marked(&played.screen),
        ["▸ #50 token 50 at home b send back"]
    );
    // A token before it is no longer here; everything is read again.
    // The mark is on the same token, one place up.
    played.holdings.wrapped.edges.remove(0);
    played.key("r");
    assert_eq!(
        marked(&played.screen),
        ["▸ #50 token 50 at home b send back"]
    );
    // The marked token itself is no longer here: nothing is marked, and
    // b opens no form. ↓ marks the token that stands at its place now.
    assert_eq!(played.hint, TOKENS_KEYS_MORE);
    played.holdings.wrapped.edges.remove(48);
    played.key("r");
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    // (The line of keys does not name b, which does nothing now.)
    assert_eq!(played.hint, TOKENS_KEYS_NO_ROW);
    assert!(played.key("b").contains(TOKENS), "{}", played.screen);
    played.key("Down");
    assert_eq!(
        marked(&played.screen),
        ["▸ #51 token 51 at home b send back"]
    );
    assert_eq!(played.hint, TOKENS_KEYS_MORE);
    // After m, a token past the first hundred is marked; a read shows
    // the first hundred again, and it is not among them: nothing is
    // marked. ↓ marks the last of them (its place is past them).
    played.key("m");
    let shown = listed(&played.screen, SEND_BACK);
    assert_eq!(shown.len(), 148);
    played.key("row:120");
    assert!(
        marked(&played.screen)[0].starts_with(&format!("▸ {} token", shown[120])),
        "{:?}",
        marked(&played.screen)
    );
    played.key("r");
    assert_eq!(listed(&played.screen, SEND_BACK), shown[..100]);
    assert_eq!(marked(&played.screen), Vec::<String>::new());
    played.key("Down");
    assert!(
        marked(&played.screen)[0].starts_with(&format!("▸ {} token", shown[99])),
        "{:?}",
        marked(&played.screen)
    );
}

// ---- reading again ----

#[test]
fn the_view_reads_again_when_the_plugin_says_something_changed_and_on_r() {
    let mut played = Played::default().open();
    played.key("w");
    assert_eq!(played.loads, 1);
    played.deposits.push(deposit());
    client::request(view, PLUGIN, 0, "transfers_changed", psio::to_pssz(&()));
    played.serve();
    assert_eq!(played.loads, 2);
    assert!(
        played
            .screen
            .contains("10.00 #12   Enter take into balance"),
        "{}",
        played.screen
    );
    played.waiting.push(waiting(3, state::READY));
    played.key("r");
    assert_eq!(played.loads, 3);
    assert!(played.screen.contains("number 3"), "{}", played.screen);
}

// ---- what a person can read ----

#[test]
fn the_days_field_is_set_apart_from_its_label_and_the_cursor_is_in_it() {
    let mut played = Played::default().open();
    let screen = played.key("s").to_string();
    let row = screen
        .lines()
        .position(|line| line.contains("Valid for (days)"))
        .expect("the days' row");
    let line = screen.lines().nth(row).unwrap();
    // A space between the label and what is typed, as every other field has.
    assert!(
        line.contains("Valid for (days) "),
        "the label runs into the field: “{line}”"
    );
    // In the days' field, the cursor is after what is typed.
    for _ in 0..3 {
        played.key("Tab");
    }
    assert_eq!(
        played.cursor,
        Some((line.chars().count() as u16, row as u16)),
        "“{line}”"
    );
}

#[test]
fn no_line_of_any_screen_is_cut_off_at_eighty_columns() {
    // An ordinary terminal, 80 wide. A line that fills all 80 columns may
    // have been cut: none does but the link's rows (no space in them), which are meant to
    // (the link is laid out to the screen's width, to be copied whole).
    // A row of data (an amount, a token, a chain, a number) is short of 80
    // with the data here; the view's own sentences are laid out by width.
    let mut too_long = Vec::new();
    let mut played = Played {
        sent: vec![progress(1, state::CAN_TAKE_BACK), progress(0, state::SENT)],
        waiting: vec![waiting(0, state::EXPIRED)],
        deposits: vec![deposit()],
        holdings: holdings(),
        ..Default::default()
    }
    .open_at(80, 60);
    // (It opened on what was received: back to the menu first.)
    played.key("Esc");
    for key in ["", "s", "o", "w", "h"] {
        if !key.is_empty() {
            played.key(key);
        }
        for selected in 0..2 {
            for line in played.screen.lines().filter(|line| {
                line.trim_end().chars().count() >= 80 && line.trim_end().contains(' ')
            }) {
                too_long.push(format!("[{key}] {} columns: {line}", line.chars().count()));
            }
            // The next row of the screen, where it has rows (the form has fields).
            if selected == 0 && key != "" {
                played.key("Down");
            }
        }
        if !key.is_empty() {
            played.key("Esc");
        }
    }
    assert!(!played.quit);
    too_long.sort();
    too_long.dedup();
    assert!(
        too_long.is_empty(),
        "cut off at 80 columns:\n{}",
        too_long.join("\n")
    );
}

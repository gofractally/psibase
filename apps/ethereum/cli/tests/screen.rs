//! The bridge's view on a terminal, as text. Its prepared queries are
//! opened on THE PLUGIN ITSELF behind the host the plugin's own tests play
//! (a node the test answers for, the service's events as a subscriber is
//! sent them, the wallet's and the relay's plugins): the bytes the view
//! reads are the bytes the plugin writes, and what the view asks to have
//! done is done by the plugin's intents. Only the terminal and the wiring
//! of `src/lib.rs` are not here; `Open` below does what that wiring does,
//! in the same order.

#[path = "../../client-plugin/tests/live_host/mod.rs"]
mod live_host;

use ethbridge::ui::{batch_status, status, BridgeUi, Payment};
use ethereum_cli_view::model::{
    lines, tab_regions, wrapped, Ask, Heard, Kind, Model, Refusal, ACTIVITY, EXPLORER, NO_SIGNATURE,
};
use ethereum_cli_view::queries;
use live_host::*;
use psibase_client_plugin::kind;

/// ETH's token here.
const TOKEN: u32 = 7;
/// Another coin the bridge has (an ERC20 coin): the node always has it,
/// and the screen shows ETH all the same.
const COIN: u32 = 9;
const VAULT: &str = "00000000000000000000000000000000000000aa";
const TO: &str = "ffcf8fdee72ac11b5c542428b35eef5769c409f0";

/// The requests of the view's three queries that stay open.
const PUBLIC: u64 = 101;
const MINE: u64 = 102;
const RELAY_STATE: u64 = 103;
const WALLET_STATE: u64 = 104;

fn public_says(reserve: u64, locked: u64, batch: &str, batches: &[String]) -> String {
    format!(
        r#""bridge":{{"chainId":1337,"vault":"{VAULT}","paused":false,"feeBps":10,"publisherBps":5000,"withdrawalFee":1000,"batchSize":2,"treasury":"treasury","signers":[{{"index":0,"provider":"sigone","address":"{a}"}},{{"index":1,"provider":"sigtwo","address":"{b}"}},{{"index":2,"provider":"sigtri","address":"{c}"}}],"batch":{batch}}},"coins":[{{"token":{TOKEN},"contract":"{eth}","decimals":18,"places":8,"reserve":{reserve},"locked":{locked}}},{{"token":{COIN},"contract":"{coin}","decimals":6,"places":6,"reserve":77000000,"locked":5000000}}],"batches":[{}]"#,
        batches.join(","),
        a = "11".repeat(20),
        b = "22".repeat(20),
        c = "33".repeat(20),
        eth = "00".repeat(20),
        coin = "c0".repeat(20),
    )
}

/// A batch as the query service says it: 800,000 of ETH to one receiver;
/// `ready`: its two signatures are gathered. (A block of zeros: none yet.)
fn batch_says(nonce: u64, state: u8, gathered: u8, ready: bool) -> String {
    let signatures = if ready {
        format!(r#""{}","{}""#, "51".repeat(65), "52".repeat(65))
    } else {
        String::new()
    };
    format!(
        r#"{{"nonce":{nonce},"status":{state},"gathered":{gathered},"made":1700000100,"settled":0,"block":"{block}","digest":"{digest}","payments":[{{"token":{TOKEN},"receiver":"{TO}","units":800000}}],"signatures":[{signatures}]}}"#,
        block = "00".repeat(32),
        digest = "d1".repeat(32),
    )
}

fn withdrawal_says(id: u64, state: u8, batch: &str) -> String {
    format!(
        r#"{{"id":{id},"token":{TOKEN},"receiver":"{TO}","amount":500000,"fee":1000,"created":1700000000,"finished":0,"status":{state},"batch":{batch}}}"#
    )
}

fn mine_says(held: u64, withdrawals: &[String]) -> String {
    format!(
        r#""mine":{{"held":{held},"deposits":[{{"id":1,"token":{TOKEN},"amount":1000000,"credited":999000,"fee":1000,"bounty":500,"publisher":"publisher","block":"{}","time":1700000000}}],"withdrawals":[{}]}}"#,
        "e4".repeat(32),
        withdrawals.join(",")
    )
}

fn detail_says(published: &str, call: &str) -> String {
    format!(
        r#""batch":{{"batch":{},"published":{published},"call":"{call}"}}"#,
        batch_says(0, 0, 0, !call.is_empty())
    )
}

/// A bridge with 1,000,000 units in its vault and one batch (0, not
/// signed), holding 999,000 for alicesmith, who has one deposit and one queued
/// withdrawal (5). Signers 1 and 2 have published their signatures of
/// batch 0.
fn node(query: &str) -> Result<String, String> {
    Ok(if query.contains("bridge {") {
        public_says(1_000_000, 0, "0", &[batch_says(0, 0, 0, false)])
    } else if query.contains("mine(owner") {
        mine_says(999_000, &[withdrawal_says(5, 0, "null")])
    } else if query.contains("batch(nonce: 0)") {
        detail_says("[false,true,true]", "")
    } else {
        return Err(format!("the test's node has no answer to {query}"));
    })
}

/// The view, open on the plugin.
struct Open {
    model: Model,
    /// The live query of the batch in front, while one is: its request,
    /// and the batch.
    detail: Option<(u64, u64)>,
    next: u64,
    /// The plugin's live query of the wallet's plugin, once it is open.
    wallet: u64,
}

impl Open {
    /// The view is opened: as `watch` of the view's wiring does. The
    /// node is not played yet: nothing is answered.
    fn new() -> Open {
        open(PUBLIC, queries::public::Variables {}.request().unwrap());
        open(MINE, queries::mine::Variables {}.request().unwrap());
        open(RELAY_STATE, queries::relay::Variables {}.request().unwrap());
        open(
            WALLET_STATE,
            queries::wallet::Variables {}.request().unwrap(),
        );
        let mut model = Model::default();
        (model.cols, model.rows) = (120, 40);
        Open {
            model,
            detail: None,
            next: 200,
            wallet: 0,
        }
    }

    /// alicesmith's view, with everything answered: followed, the wallet
    /// saying what is held, the relay's app saying the relay.
    fn shown() -> (Open, u64) {
        start("alicesmith");
        let mut view = Open::new();
        let subscription = subscription();
        let asked = serve_with(&node);
        assert_eq!(asked.len(), 2, "one read for each: {asked:?}");
        block(subscription, 40, vec![]);
        view.wallet = wallet_queries()[0].0;
        wallet_says(view.wallet, 40, true, TOKEN, "0.00999000");
        relay_says(relay_queries()[0].0, 40, true, 9010, 11, 13);
        view.pushed();
        (view, subscription)
    }

    /// The answers that came since are put into the model, in order.
    fn pushed(&mut self) {
        for item in items(PUBLIC) {
            self.model.public(Ok(item));
        }
        for item in items(MINE) {
            self.model.mine(Ok(item));
        }
        for item in items(RELAY_STATE) {
            self.model.relay(Ok(item));
        }
        for item in items(WALLET_STATE) {
            self.model.wallet(Ok(item));
        }
        if let Some((request, nonce)) = self.detail {
            for item in items(request) {
                self.model.batch(nonce, Ok(item));
            }
        }
    }

    /// A key, as `pressed` of the view's wiring takes one: the model is
    /// told it, and the batch's query follows what is in front. What the
    /// model asks to have done is returned, not done.
    fn key(&mut self, code: &str) -> Vec<Ask> {
        let asks = self.model.press(code, false);
        if let Some(change) = self.model.ask_batch() {
            if let Some((before, _)) = self.detail.take() {
                withdraw(before);
            }
            if let Some(nonce) = change {
                self.next += 1;
                open(
                    self.next,
                    queries::batch::Variables { nonce }.request().unwrap(),
                );
                self.detail = Some((self.next, nonce));
            }
        }
        self.pushed();
        asks
    }

    fn keys(&mut self, text: &str) {
        for c in text.chars() {
            assert_eq!(self.key(&c.to_string()), vec![], "{c}");
        }
    }

    /// The plugin is asked, as `run` of the view's wiring asks it: the
    /// call's request.
    fn send(&mut self, ask: &Ask) -> u64 {
        self.next += 1;
        let (method, body) = match ask {
            Ask::Withdraw { address, amount } => {
                ("withdraw", psio::to_pssz(&(address.clone(), *amount)))
            }
            Ask::Cancel { request } => ("cancel", psio::to_pssz(&(*request,))),
            Ask::MakeBatch => ("make_batch", psio::to_pssz(&())),
            Ask::Gather { batch, signer } => ("gather", psio::to_pssz(&(*batch, *signer))),
            Ask::DepositCall { amount } => ("deposit_call", psio::to_pssz(&(*amount,))),
            Ask::BatchCall { nonce } => ("batch_call", psio::to_pssz(&(*nonce,))),
            Ask::ClaimCall { recipient } => ("claim_call", psio::to_pssz(&(recipient.clone(),))),
            Ask::Prove { .. } | Ask::Leave => panic!("not the plugin's: {ask:?}"),
        };
        call(self.next, method, body);
        self.pushed();
        self.next
    }

    /// The plugin's answer to that call is told to the model.
    fn hear(&mut self, ask: Ask, request: u64) {
        let heard = match (&ask, answered(request).expect("answered")) {
            (Ask::DepositCall { .. } | Ask::BatchCall { .. } | Ask::ClaimCall { .. }, Ok(body)) => {
                Ok(Heard::Call(psio::from_pssz(&body).unwrap()))
            }
            (_, Ok(body)) => Ok(Heard::Sent(psio::from_pssz(&body).unwrap())),
            (_, Err(why)) => {
                let error = psibase_client_plugin::Error::new(why);
                Err(Refusal {
                    kind: error.kind().to_string(),
                    text: error.text().to_string(),
                })
            }
        };
        self.model.heard(ask, heard);
        self.pushed();
    }

    fn text(&self) -> String {
        lines(&self.model)
            .0
            .iter()
            .map(|row| row.text())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The keys of the lines that can be pointed at, in order.
    fn hits(&self) -> Vec<String> {
        lines(&self.model)
            .0
            .iter()
            .filter_map(|row| row.hit.clone())
            .collect()
    }

    /// The line that starts with `head` (after its indent).
    fn line(&self, head: &str) -> String {
        self.text()
            .lines()
            .find(|line| line.trim_start().starts_with(head))
            .unwrap_or_else(|| panic!("no line {head:?} in:\n{}", self.text()))
            .to_string()
    }
}

/// The faults this catches: a view that says "live" of what nobody keeps
/// current (a visitor's is as of when it was read); the bridge's figures
/// put on the wrong line; a failure of the read shown as an empty bridge.
#[test]
fn the_bridge_screen_says_whether_it_follows_the_chain_and_as_of_which_block() {
    // Before anything is answered.
    start("");
    let mut view = Open::new();
    assert!(
        view.text().contains("reading the bridge…"),
        "{}",
        view.text()
    );
    // A visitor: read once, not followed.
    let asked = serve_with(&node);
    assert_eq!(asked.len(), 1, "what is everybody's alone: {asked:?}");
    view.pushed();
    let text = view.text();
    assert!(
        text.contains("as of block 30") && text.contains("not followed: nobody is signed in"),
        "{text}"
    );
    assert!(
        text.contains("Signed in as      nobody (reads only)"),
        "{text}"
    );
    assert!(text.contains("In the vault      0.01000000 ETH"), "{text}");
    assert!(
        text.contains(&format!("Vault             0x{VAULT}")),
        "{text}"
    );
    assert!(text.contains("Outstanding       batch 0"), "{text}");
    assert!(
        text.contains("Deposit fee       0.1%   (50% of it"),
        "{text}"
    );
    assert!(text.contains("Withdrawal fee    0.00001000 ETH"), "{text}");
    assert!(text.contains(&format!("    3  sigtri       0x{}", "33".repeat(20))));
    // (The relay's app has not answered.)
    assert!(text.contains("Finalized slot    …"), "{text}");

    // Signed in and followed: live, as of the block the node said last.
    let (mut view, subscription) = Open::shown();
    let text = view.text();
    assert!(text.contains("live  ·  block 40"), "{text}");
    assert!(text.contains("Signed in as      alicesmith"), "{text}");
    assert!(text.contains("Finalized slot    9010"), "{text}");
    // The service says the totals: the screen follows, and nothing is read.
    block(
        subscription,
        44,
        vec![event(BridgeUi::Coin {
            token: TOKEN,
            contract: [0; 20],
            decimals: 18,
            places: 8,
            reserve: 3_000_000,
            locked: 501_000,
        })],
    );
    view.pushed();
    let text = view.text();
    assert!(text.contains("live  ·  block 44"), "{text}");
    assert!(text.contains("In the vault      0.03000000 ETH"), "{text}");
    assert!(text.contains("Locked            0.00501000 ETH"), "{text}");
    // (ETH's counts say nothing of the outstanding batch: it is batch 0
    // until the service says that batch settled.)
    assert!(text.contains("Outstanding       batch 0"), "{text}");
    block(
        subscription,
        45,
        vec![event(BridgeUi::Batch {
            nonce: 0,
            status: batch_status::SETTLED,
            gathered: 0b011,
            made: 1_700_000_100,
            settled: 1_700_000_900,
            block: [0xc0; 32],
            digest: [0xd1; 32],
            payments: psio::pssz::BoundedList(vec![Payment {
                token: TOKEN,
                receiver: bytes(TO),
                units: 800_000,
            }]),
            signatures: psio::pssz::BoundedList(vec![[0x51; 65], [0x52; 65]]),
        })],
    );
    view.pushed();
    let text = view.text();
    assert!(text.contains("live  ·  block 45"), "{text}");
    assert!(text.contains("Outstanding       no batch"), "{text}");
    assert!(queries().is_empty(), "the view and the plugin read nothing");

    // A read the node refuses: its words, not an empty bridge.
    start("alicesmith");
    let mut view = Open::new();
    serve_with(&|_| Err("the node is not answering".to_string()));
    view.pushed();
    let text = view.text();
    assert!(text.contains("the node is not answering"), "{text}");
    assert!(!text.contains("not set up"), "{text}");
}

/// A TERMINAL HAS NO VAULT. The view asks the plugin once, as it opens, to
/// ask the vault (`wallet_open`, as `resize` of the view's wiring does);
/// the terminal's client has no vault call at all ("no such method"), the
/// plugin says so in the wallet's answer, and the view shows the plugin's
/// words in ONE line. The plugin's tables on the device are played empty.
///
/// The faults this catches: the wallet's state not shown on a terminal, or
/// shown as a failure of the bridge; the words made by the view; a key or
/// an outside host asked for by a view that can have neither.
#[test]
fn a_terminal_says_in_one_line_that_the_wallet_is_in_the_browser() {
    use psibase_client_plugin::envelope::{ERROR, OK};
    use psibase_client_plugin::host::api::args;
    use psibase_client_plugin::store::Store;
    const SAID: &str =
        "A terminal has no vault: your own Ethereum addresses and coins are in the browser.";
    let (mut view, _subscription) = Open::shown();
    // (The plugin reads its tables on the device to answer the wallet:
    // there is nothing in them.)
    let device = Store::default();
    let mut vault_asked = Vec::new();
    let mut play = |view: &mut Open| {
        for _ in 0..100 {
            let mut any = false;
            for e in take("table_get") {
                let a: args::table_get = psio::from_pssz(&e.body).unwrap();
                reply(e.request, OK, psio::to_pssz(&device.get(&a.table, &a.key)));
                any = true;
            }
            for e in take("table_range") {
                let a: args::table_range = psio::from_pssz(&e.body).unwrap();
                let rows = device.range(&a.table, &a.page).unwrap();
                reply(e.request, OK, psio::to_pssz(&rows));
                any = true;
            }
            for method in ["vault_status", "vault_names", "vault_xpub", "vault_sign"] {
                for e in take(method) {
                    vault_asked.push(method);
                    let why = format!("no such method: {method}");
                    reply(e.request, ERROR, psio::to_pssz(&why));
                    any = true;
                }
            }
            if !any {
                break;
            }
        }
        view.pushed();
    };
    play(&mut view);
    assert_eq!(
        view.model.wallet_said, "",
        "nothing is said before it is asked"
    );
    assert!(!view.text().contains("has no vault"), "{}", view.text());

    // As the view opens: the one call.
    call(300, "wallet_open", psio::to_pssz(&(String::new(), 0u32)));
    play(&mut view);
    assert_eq!(answered(300), Some(Ok(vec![])), "not a failure");
    assert_eq!(vault_asked, ["vault_status"], "its state, and nothing more");
    assert!(take("outside").is_empty() && take("table_apply").is_empty());
    let text = view.text();
    let said: Vec<&str> = text
        .lines()
        .filter(|line| line.contains("vault:"))
        .collect();
    assert_eq!(said, [format!("  {SAID}")], "{text}");
    assert!(view.model.public_failed.is_empty() && view.model.mine_failed.is_empty());
    // The line is on the first screen, and on no other.
    view.key("2");
    assert!(!view.text().contains(SAID), "{}", view.text());
    view.key("1");
    assert!(view.text().contains(SAID));
}

/// The fault this catches: a refusal that is longer than the terminal is
/// wide cut off at the edge (a chain's refusal of one step of several
/// says where it stopped).
#[test]
fn a_long_message_is_shown_whole_on_several_lines() {
    let long = "step 2 of 3: the relay does not hold that block; the 1 before it were published";
    let parts = wrapped(long, 30);
    assert!(parts.len() > 1 && parts.iter().all(|line| line.chars().count() <= 30));
    assert_eq!(parts.join(" "), long);
    let mut model = Model::default();
    (model.cols, model.rows) = (34, 24);
    model.heard(Ask::MakeBatch, Err(Refusal::words(long)));
    let rows = lines(&model).0;
    let said: Vec<String> = rows
        .iter()
        .filter(|row| row.parts[0].0 == Kind::Bad)
        .map(|row| row.text().trim().to_string())
        .collect();
    assert_eq!(said.join(" "), long);
    assert!(said.len() > 1);
    // Kinds of failure a person is told in other words.
    for (kind, text, shown) in [
        (
            kind::DECLINED,
            "you did not approve it",
            "Not done: you did not approve it.",
        ),
        (
            kind::NOT_SIGNED_IN,
            "sign in first",
            "sign in first (F1, then Sign in)",
        ),
        (
            kind::OUT_OF_FUEL,
            "alicesmith has none",
            "Out of fuel: alicesmith has none",
        ),
    ] {
        model.heard(
            Ask::MakeBatch,
            Err(Refusal {
                kind: kind.to_string(),
                text: text.to_string(),
            }),
        );
        assert_eq!(model.message, shown);
        assert!(model.failed);
    }
}

/// The faults this catches: a row or an action that a person cannot point
/// at; the tabs' regions drifting from where the titles are drawn.
#[test]
fn every_row_and_every_action_can_be_pointed_at() {
    let (mut view, _) = Open::shown();
    // The tabs: each title's region is where its text is on the first line.
    let first = lines(&view.model).0[0].text();
    let chars: Vec<char> = first.chars().collect();
    for (n, (at, width, key)) in tab_regions().into_iter().enumerate() {
        assert_eq!(key, (n + 1).to_string());
        let title: String = chars[at as usize..(at + width) as usize].iter().collect();
        assert_eq!(
            title.trim(),
            format!("{key} {}", ethereum_cli_view::model::TABS[n])
        );
    }
    // Each screen's actions.
    for (tab, keys) in [
        ("2", vec!["d"]),
        ("3", vec!["w"]),
        ("6", vec!["m", "c", "p"]),
    ] {
        view.key(tab);
        assert_eq!(view.hits(), keys, "screen {tab}");
    }
    // The lists: every row.
    view.key("4");
    assert_eq!(view.model.tab, ACTIVITY);
    assert_eq!(view.hits(), ["row:0"]);
    assert!(view.line("#5").contains("queued"), "{}", view.text());
    view.key("Tab");
    assert!(view.text().contains("Your deposits"), "{}", view.text());
    assert!(
        view.line("#1").contains(
            "0.01000000 ETH  credited       0.00999000 ETH  proof published by publisher"
        ),
        "{}",
        view.text()
    );
    view.key("5");
    assert_eq!(view.model.tab, EXPLORER);
    assert_eq!(view.hits(), ["row:0"]);
    // Pointing at the chosen batch opens it; its actions can be pointed at.
    view.key("row:0");
    serve_with(&node);
    view.pushed();
    assert_eq!(view.hits(), ["g", "Esc"]);
    // The keys that are gone do nothing: nothing is read again, no page
    // is turned.
    view.key("Esc");
    for gone in ["r", "n", "p"] {
        assert_eq!(view.key(gone), vec![]);
    }
    assert!(queries().is_empty(), "the view never asks again");
    assert_eq!(view.key("Esc"), vec![Ask::Leave]);
}

/// The faults this catches: a withdrawal sent with what was typed for
/// something else; what the bridge holds not following the wallet; what
/// the user did not showing until the chain said it, or showing twice
/// once it did; a refusal leaving the row there.
#[test]
fn a_withdrawal_is_two_things_typed_and_shows_at_once_until_the_chain_says_it() {
    let (mut view, subscription) = Open::shown();
    view.key("3");
    assert!(
        view.text()
            .contains("The bridge holds for you   0.00999000 ETH"),
        "{}",
        view.text()
    );
    assert!(
        view.text().contains("a fee of 0.00001000 ETH"),
        "{}",
        view.text()
    );
    // What is held follows the wallet's word, with nothing read.
    wallet_says(view.wallet, 41, true, TOKEN, "0.02000000");
    view.pushed();
    assert!(
        view.text()
            .contains("The bridge holds for you   0.02000000 ETH"),
        "{}",
        view.text()
    );
    assert!(queries().is_empty());
    view.key("w");
    view.keys(&format!("0x{TO}"));
    assert_eq!(view.key("Enter"), vec![]);
    assert!(view.text().contains(&format!("To (0x…)        0x{TO}")));
    // An amount that is none is said, and nothing is asked.
    view.keys("lots");
    assert_eq!(view.key("Enter"), vec![]);
    assert!(view.model.failed, "{}", view.text());
    view.key("w");
    view.keys(&format!("0x{TO}"));
    view.key("Enter");
    view.keys("0.005");
    let asks = view.key("Enter");
    assert_eq!(
        asks,
        vec![Ask::Withdraw {
            address: format!("0x{TO}"),
            amount: 500_000
        }]
    );
    assert!(view.text().contains("Asking for the withdrawal…"));
    let request = view.send(&asks[0]);
    // AT ONCE, before the chain said anything: on Activity, marked.
    view.key("4");
    let text = view.text();
    assert!(text.contains("sending…"), "{text}");
    assert!(
        view.line("#new")
            .contains("0.00500000 ETH  asking… (not yet said)"),
        "{text}"
    );
    assert!(view.line("#5").contains("queued"), "{text}");
    // REFUSED: the row goes, and the refusal is said.
    let sent = submitted();
    assert_eq!(sent[0].1, ["withdraw"]);
    refused(sent[0].0, "chain: ETH bridge paused");
    view.hear(asks[0].clone(), request);
    let text = view.text();
    assert!(
        !text.contains("#new") && !text.contains("sending…"),
        "{text}"
    );
    assert!(
        text.contains("ETH bridge paused") && view.model.failed,
        "{text}"
    );

    // Asked again, applied, and then said by the service: one row.
    let request = view.send(&asks[0]);
    applied_in(submitted()[0].0, &"ab".repeat(32), 45);
    view.hear(asks[0].clone(), request);
    let text = view.text();
    assert!(
        text.contains("The withdrawal is asked for · transaction abababababab…"),
        "{text}"
    );
    assert!(text.contains("#new"), "still pending: {text}");
    block(
        subscription,
        45,
        vec![event(BridgeUi::Request {
            owner: account("alicesmith"),
            id: 9,
            token: TOKEN,
            receiver: bytes(TO),
            amount: 500_000,
            fee: 1000,
            created: 1_700_000_500,
            finished: 0,
            status: status::QUEUED,
            batch: None,
        })],
    );
    view.pushed();
    let text = view.text();
    assert!(
        !text.contains("#new") && !text.contains("sending…"),
        "{text}"
    );
    assert!(view.line("#9").contains("queued"), "{text}");
    assert_eq!(view.hits(), ["row:0", "row:1"]);

    // CANCEL the chosen one (the newest, 9): cancelling at once, then said.
    let asks = view.key("c");
    assert_eq!(asks, vec![Ask::Cancel { request: 9 }]);
    let request = view.send(&asks[0]);
    assert!(view.line("#9").contains("cancelling…"), "{}", view.text());
    applied_in(submitted()[0].0, &"cd".repeat(32), 46);
    view.hear(asks[0].clone(), request);
    block(
        subscription,
        46,
        vec![event(BridgeUi::Request {
            owner: account("alicesmith"),
            id: 9,
            token: TOKEN,
            receiver: bytes(TO),
            amount: 500_000,
            fee: 1000,
            created: 1_700_000_500,
            finished: 1_700_000_900,
            status: status::CANCELLED,
            batch: None,
        })],
    );
    view.pushed();
    assert!(view.line("#9").contains("cancelled"), "{}", view.text());
    // What is cancelled cannot be cancelled again: said, and nothing asked.
    assert_eq!(view.key("c"), vec![]);
    assert!(view.model.failed && view.text().contains("only a queued withdrawal"));
    assert!(queries().is_empty(), "nothing was read for any of it");
}

/// The faults this catches: an Ethereum transaction sent by the client
/// (it holds no key: the call is shown); the value or the data shown
/// otherwise than the plugin said them.
#[test]
fn an_ethereum_call_is_shown_and_never_sent() {
    let (mut view, _) = Open::shown();
    view.key("2");
    view.key("d");
    view.keys("0.1");
    let asks = view.key("Enter");
    assert_eq!(asks, vec![Ask::DepositCall { amount: 10_000_000 }]);
    let request = view.send(&asks[0]);
    view.hear(asks[0].clone(), request);
    let text = view.text();
    assert!(text.contains("Deposit 0.10000000 ETH into the vault, to be credited to alicesmith"));
    assert!(text.contains("Nothing was sent."), "{text}");
    assert!(text.contains("chain   1337"), "{text}");
    assert!(text.contains(&format!("to      0x{VAULT}")), "{text}");
    assert!(text.contains("value   100000000000000000 wei"), "{text}");
    let alicesmith = format!("{:016x}", account("alicesmith").value);
    let data = format!("0x13765838{}{alicesmith}", "00".repeat(24));
    assert!(text.contains(&format!("data    {data}")), "{text}");
    assert!(
        text.contains(&format!(
            "cast send 0x{VAULT} {data} --value 100000000000000000 --rpc-url $ETH_RPC_URL --interactive"
        )),
        "{text}"
    );
    assert!(submitted().is_empty(), "nothing is sent anywhere");
    assert!(queries().is_empty(), "and nothing is read for it");
    // Esc closes the call, and the screen is the Deposit again.
    view.key("Esc");
    assert!(view.text().contains("Deposit ETH"));
    // Collecting names a recipient: no value.
    view.key("6");
    view.key("c");
    view.keys(TO);
    let asks = view.key("Enter");
    assert_eq!(
        asks,
        vec![Ask::ClaimCall {
            recipient: TO.to_string()
        }]
    );
    let request = view.send(&asks[0]);
    view.hear(asks[0].clone(), request);
    let text = view.text();
    assert!(
        text.contains(&format!("Collect what batches kept of ETH for 0x{TO}")),
        "{text}"
    );
    assert!(
        !text.contains("value   ") && !text.contains("--value"),
        "{text}"
    );
}

/// The faults this catches: a batch's detail read by the view, or kept
/// open after the batch is left; a signature offered for gathering that
/// is not published, or is gathered already; the call offered before two
/// signatures are gathered; the detail not following the service's word.
#[test]
fn a_batch_says_what_it_waits_for_and_offers_the_step_that_is_due() {
    let (mut view, subscription) = Open::shown();
    view.key("5");
    assert!(
        view.line("batch 0")
            .contains("0.00800000 ETH  1 payment(s)  ○○○  0 of 2 signatures gathered"),
        "{}",
        view.text()
    );
    // Opened: ONE read of the batch, made by the plugin for the query.
    assert_eq!(view.key("Enter"), vec![]);
    assert!(
        view.text().contains("reading the batch…"),
        "{}",
        view.text()
    );
    let asked = serve_with(&node);
    assert_eq!(asked.len(), 1, "{asked:?}");
    view.pushed();
    let text = view.text();
    assert!(text.contains("Batch 0  ·  0.00800000 ETH"), "{text}");
    assert!(
        text.contains("0 of 2 signatures gathered: 2 more published and ready to gather"),
        "{text}"
    );
    assert!(
        view.line("Signer 1").contains("waiting for the provider"),
        "{text}"
    );
    assert!(
        view.line("Signer 2").contains("published: ready to gather"),
        "{text}"
    );
    assert!(
        text.contains(&format!("0.00800000 ETH  to 0x{TO}")),
        "{text}"
    );
    assert!(
        text.contains(&format!("digest {}", "d1".repeat(32))),
        "{text}"
    );
    assert_eq!(view.hits(), ["g", "Esc"]);
    // The call is not offered yet; asked for all the same, the plugin refuses.
    let asks = view.key("x");
    assert_eq!(asks, vec![Ask::BatchCall { nonce: 0 }]);
    let request = view.send(&asks[0]);
    view.hear(asks[0].clone(), request);
    assert!(
        view.model.failed && view.text().contains("does not have two signatures yet"),
        "{}",
        view.text()
    );

    // g: the first signer whose signature is published and not gathered.
    let asks = view.key("g");
    assert_eq!(
        asks,
        vec![Ask::Gather {
            batch: 0,
            signer: 1
        }]
    );
    let request = view.send(&asks[0]);
    let sent = submitted();
    assert_eq!(sent[0].1, ["gather"]);
    applied_in(sent[0].0, &"ab".repeat(32), 45);
    view.hear(asks[0].clone(), request);
    assert!(view.text().contains("The signature is gathered"));
    assert!(queries().is_empty(), "the service will say it");
    // The service says the batch: the detail is read again by the plugin.
    let batch = |gathered: u8, ready: bool, state: u8| {
        event(BridgeUi::Batch {
            nonce: 0,
            status: state,
            gathered,
            made: 1_700_000_100,
            settled: 0,
            block: [0; 32],
            digest: [0xd1; 32],
            payments: psio::pssz::BoundedList(vec![Payment {
                token: TOKEN,
                receiver: bytes(TO),
                units: 800_000,
            }]),
            signatures: psio::pssz::BoundedList(if ready {
                vec![[0x51; 65], [0x52; 65]]
            } else {
                vec![]
            }),
        })
    };
    block(
        subscription,
        45,
        vec![batch(0b010, false, batch_status::OUTSTANDING)],
    );
    assert_eq!(serve_with(&node).len(), 1);
    view.pushed();
    assert!(
        view.line("Signer 2").contains("gathered"),
        "{}",
        view.text()
    );
    assert_eq!(
        view.key("g"),
        vec![Ask::Gather {
            batch: 0,
            signer: 2
        }]
    );
    // Two gathered: the call is offered, and shown from what the plugin holds.
    block(
        subscription,
        46,
        vec![batch(0b110, true, batch_status::OUTSTANDING)],
    );
    let asked = serve_with(&|query| {
        if query.contains("batch(nonce: 0)") {
            Ok(detail_says("[false,true,true]", "00ff10"))
        } else {
            node(query)
        }
    });
    assert_eq!(asked.len(), 1, "{asked:?}");
    view.pushed();
    assert!(
        view.text().contains("signed: anybody can execute it"),
        "{}",
        view.text()
    );
    assert_eq!(view.hits(), ["x", "Esc"]);
    // (Nothing is waiting to be gathered: said, not asked.)
    assert_eq!(view.key("g"), vec![]);
    assert_eq!(view.model.message, NO_SIGNATURE);
    let asks = view.key("x");
    let request = view.send(&asks[0]);
    view.hear(asks[0].clone(), request);
    let text = view.text();
    assert!(text.contains("Execute batch 0"), "{text}");
    assert!(text.contains("data    0x00ff10"), "{text}");
    assert!(queries().is_empty(), "the call is said from what is held");
    view.key("Esc");
    // Settled: nothing more to do to it.
    block(
        subscription,
        47,
        vec![batch(0b110, true, batch_status::SETTLED)],
    );
    serve_with(&node);
    view.pushed();
    assert!(view
        .text()
        .contains("settled: its execution on Ethereum was proved here"));
    assert_eq!(view.hits(), ["Esc"]);
    // Left: the batch's query is let go of, and the list is in front.
    let (request, _) = view.detail.expect("open");
    view.key("Esc");
    assert!(view.detail.is_none());
    assert!(view.line("batch 0").contains("●●"), "{}", view.text());
    block(
        subscription,
        48,
        vec![batch(0b111, true, batch_status::SETTLED)],
    );
    assert!(
        queries().is_empty(),
        "nobody shows the batch: it is not read"
    );
    assert!(
        items(request).is_empty(),
        "a query let go of is answered no more"
    );
}

/// The fault this catches: a list longer than the screen cut off where
/// the screen ends, with the chosen row out of sight.
#[test]
fn a_list_longer_than_the_screen_keeps_the_chosen_row_in_sight() {
    start("alicesmith");
    let mut view = Open::new();
    let subscription = subscription();
    let many: Vec<String> = (1..=30)
        .rev()
        .map(|id| withdrawal_says(id, 0, "null"))
        .collect();
    serve_with(&|query| {
        if query.contains("mine(owner") {
            Ok(mine_says(999_000, &many))
        } else {
            node(query)
        }
    });
    block(subscription, 40, vec![]);
    view.pushed();
    (view.model.cols, view.model.rows) = (120, 19);
    view.key("4");
    // Ten rows fit: the newest ten.
    assert_eq!(view.hits().len(), 10);
    assert!(view
        .text()
        .contains("30 in all, the newest first  ·  showing 1 to 10"));
    for _ in 0..12 {
        view.key("Down");
    }
    assert_eq!(view.model.selected, 12);
    let hits = view.hits();
    assert_eq!((hits.first().unwrap().as_str(), hits.len()), ("row:3", 10));
    let chosen: Vec<String> = lines(&view.model)
        .0
        .iter()
        .filter(|row| row.parts[0].0 == Kind::Chosen)
        .map(|row| row.text())
        .collect();
    assert_eq!(chosen.len(), 1);
    assert!(chosen[0].trim_start().starts_with("#18 "), "{chosen:?}");
    assert!(queries().is_empty());
}

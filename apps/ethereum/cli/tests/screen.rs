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
/// ANOTHER COIN OF THE BRIDGE'S (an ERC20 coin, of 6 decimal places): its
/// token and its contract. The node always has it, with counts of its own:
/// what the screen shows of ETH is ETH's, and what it shows of the coin is
/// the coin's, each with its own places.
const COIN: u32 = 9;
const COIN_CONTRACT: &str = "c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0";
const VAULT: &str = "00000000000000000000000000000000000000aa";
const TO: &str = "ffcf8fdee72ac11b5c542428b35eef5769c409f0";

/// The requests of the view's three queries that stay open.
const PUBLIC: u64 = 101;
const MINE: u64 = 102;
const RELAY_STATE: u64 = 103;
const WALLET_STATE: u64 = 104;

fn public_says(reserve: u64, locked: u64, batch: &str, batches: &[String]) -> String {
    format!(
        r#""bridge":{{"chainId":1337,"vault":"{VAULT}","paused":false,"feeBps":10,"publisherBps":5000,"nextFeeBps":10,"nextPublisherBps":5000,"nextFeeAt":0,"withdrawalFee":1000,"batchSize":2,"treasury":"treasury","signers":[{{"index":0,"provider":"sigone","address":"{a}"}},{{"index":1,"provider":"sigtwo","address":"{b}"}},{{"index":2,"provider":"sigtri","address":"{c}"}}],"batch":{batch}}},"coins":[{{"token":{TOKEN},"contract":"{eth}","decimals":18,"places":8,"reserve":{reserve},"locked":{locked}}},{{"token":{COIN},"contract":"{COIN_CONTRACT}","decimals":6,"places":6,"reserve":77000000,"locked":5000000}}],"batches":[{}]"#,
        batches.join(","),
        a = "11".repeat(20),
        b = "22".repeat(20),
        c = "33".repeat(20),
        eth = "00".repeat(20),
    )
}

/// A batch as the query service says it: 800,000 of ETH to one receiver,
/// and 3,000,000 of the other coin to the same; `ready`: its two
/// signatures are gathered. (A block of zeros: none yet.)
fn batch_says(nonce: u64, state: u8, gathered: u8, ready: bool) -> String {
    let signatures = if ready {
        format!(r#""{}","{}""#, "51".repeat(65), "52".repeat(65))
    } else {
        String::new()
    };
    format!(
        r#"{{"nonce":{nonce},"status":{state},"gathered":{gathered},"made":1700000100,"settled":0,"block":"{block}","digest":"{digest}","payments":[{{"token":{TOKEN},"receiver":"{TO}","units":800000}},{{"token":{COIN},"receiver":"{TO}","units":3000000}}],"signatures":[{signatures}]}}"#,
        block = "00".repeat(32),
        digest = "d1".repeat(32),
    )
}

fn withdrawal_says(id: u64, state: u8, batch: &str) -> String {
    withdrawal_of(id, TOKEN, 500_000, 1000, state, batch)
}

/// A withdrawal of the coin whose token is `token`, as the query service
/// says one.
fn withdrawal_of(id: u64, token: u32, amount: u64, fee: u64, state: u8, batch: &str) -> String {
    format!(
        r#"{{"id":{id},"token":{token},"receiver":"{TO}","amount":{amount},"fee":{fee},"created":1700000000,"finished":0,"status":{state},"batch":{batch}}}"#
    )
}

/// alicesmith's own rows as the query service says them: one deposit of
/// ETH and one of the other coin (250, of which 249.75 was credited), and
/// these withdrawals.
fn mine_says(held: u64, withdrawals: &[String]) -> String {
    format!(
        r#""mine":{{"held":{held},"deposits":[{{"id":2,"token":{COIN},"amount":250000000,"credited":249750000,"fee":250000,"bounty":125000,"publisher":"publisher","block":"{block}","time":1700000100}},{{"id":1,"token":{TOKEN},"amount":1000000,"credited":999000,"fee":1000,"bounty":500,"publisher":"publisher","block":"{block}","time":1700000000}}],"withdrawals":[{}]}}"#,
        withdrawals.join(","),
        block = "e4".repeat(32),
    )
}

/// What the node answers of what the bridge holds for an account: of ETH
/// and of the other coin, in the order of their tokens.
fn held_says(eth: u64, coin: u64) -> String {
    format!(r#""held":[{eth},{coin}]"#)
}

fn detail_says(published: &str, call: &str) -> String {
    format!(
        r#""batch":{{"batch":{},"published":{published},"call":"{call}"}}"#,
        batch_says(0, 0, 0, !call.is_empty())
    )
}

/// A bridge with 1,000,000 units of ETH in its vault, 77 of its other
/// coin, and one batch (0, not signed), holding 999,000 units of ETH and
/// 249.75 of the coin for alicesmith, who has a deposit of each and one
/// queued withdrawal (5, of ETH). Signers 1 and 2 have published their
/// signatures of batch 0.
fn node(query: &str) -> Result<String, String> {
    Ok(if query.contains("bridge {") {
        public_says(1_000_000, 0, "0", &[batch_says(0, 0, 0, false)])
    } else if query.contains("mine(owner") {
        mine_says(999_000, &[withdrawal_says(5, 0, "null")])
    } else if query.contains(r#"held(owner: "alicesmith", tokens: [7, 9])"#) {
        held_says(999_000, 249_750_000)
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
    /// saying what is held of each coin (and no name of any token yet),
    /// the relay's app saying the relay.
    fn shown() -> (Open, u64) {
        start("alicesmith");
        let mut view = Open::new();
        let subscription = subscription();
        let asked = serve_with(&node);
        assert_eq!(
            asked.len(),
            3,
            "what is everybody's, her rows, and what is held of the coins: {asked:?}"
        );
        block(subscription, 40, vec![]);
        view.wallet = wallet_queries()[0].0;
        view.wallet_holds(40, "0.00999000", "249.750000", &[]);
        relay_says(relay_queries()[0].0, 40, true, 9010, 11, 13);
        view.pushed();
        (view, subscription)
    }

    /// The wallet's word, whole: what the bridge holds for the account of
    /// ETH and of the other coin, and what it calls these tokens (number,
    /// name, label).
    fn wallet_holds(&mut self, block: u32, eth: &str, coin: &str, tokens: &[(u32, &str, &str)]) {
        wallet_says_all(
            self.wallet,
            block,
            true,
            &[(TOKEN, 16, 0, eth), (COIN, 16, 0, coin)],
            tokens,
        );
        self.pushed();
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
    /// call's request. (Of the two calls that move a coin in, the first:
    /// `hear` asks for the second once the first is answered, as `run`
    /// does.)
    fn send(&mut self, ask: &Ask) -> u64 {
        self.next += 1;
        let (method, body) = match ask {
            Ask::Withdraw {
                token,
                address,
                amount,
            } => (
                "withdraw",
                psio::to_pssz(&(*token, address.clone(), *amount)),
            ),
            Ask::Cancel { request } => ("cancel", psio::to_pssz(&(*request,))),
            Ask::MakeBatch => ("make_batch", psio::to_pssz(&())),
            Ask::Gather { batch, signer } => ("gather", psio::to_pssz(&(*batch, *signer))),
            Ask::DepositCall {
                token,
                amount,
                approve: true,
            } => ("approve_call", psio::to_pssz(&(*token, *amount))),
            Ask::DepositCall { token, amount, .. } => {
                ("deposit_call", psio::to_pssz(&(*token, *amount)))
            }
            Ask::RegisterCall { contract } => {
                ("register_call", psio::to_pssz(&(contract.clone(),)))
            }
            Ask::BatchCall { nonce } => ("batch_call", psio::to_pssz(&(*nonce,))),
            Ask::ClaimCall { token, recipient } => {
                ("claim_call", psio::to_pssz(&(*token, recipient.clone())))
            }
            // (A deposit the person brings over themselves is the
            // plugin's too, behind another host than this file plays: its
            // tests are `client-plugin/tests/own.rs`, and this view's of
            // it are at the end of this file, from that plugin's answers.)
            Ask::Prove { .. }
            | Ask::Leave
            | Ask::DepositAdd { .. }
            | Ask::DepositRead
            | Ask::DepositBring { .. }
            | Ask::DepositForget { .. }
            | Ask::ServersOwn { .. }
            | Ask::BeaconsOwn { .. } => panic!("not played here: {ask:?}"),
        };
        call(self.next, method, body);
        self.pushed();
        self.next
    }

    /// The plugin's answer to that call is told to the model.
    fn hear(&mut self, ask: Ask, request: u64) {
        let refusal = |why: String| {
            let error = psibase_client_plugin::Error::new(why);
            Refusal {
                kind: error.kind().to_string(),
                text: error.text().to_string(),
            }
        };
        let call_of =
            |body: Vec<u8>| psio::from_pssz::<ethereum_client_plugin::api::EthCall>(&body).unwrap();
        let heard = match (&ask, answered(request).expect("answered")) {
            // The coin allowed the vault: now the vault's deposit, and
            // both calls are shown, in that order; or neither.
            (
                Ask::DepositCall {
                    token,
                    amount,
                    approve: true,
                },
                Ok(allow),
            ) => {
                self.next += 1;
                call(self.next, "deposit_call", psio::to_pssz(&(*token, *amount)));
                answered(self.next)
                    .expect("answered")
                    .map(|deposit| Heard::Calls(vec![call_of(allow), call_of(deposit)]))
                    .map_err(refusal)
            }
            (
                Ask::DepositCall { .. }
                | Ask::RegisterCall { .. }
                | Ask::BatchCall { .. }
                | Ask::ClaimCall { .. },
                Ok(body),
            ) => Ok(Heard::Calls(vec![call_of(body)])),
            (_, Ok(body)) => Ok(Heard::Sent(psio::from_pssz(&body).unwrap())),
            (_, Err(why)) => Err(refusal(why)),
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

    /// The words of the line that starts with `head`, a space between.
    fn words(&self, head: &str) -> String {
        words(&self.line(head))
    }

    /// The line after the one that starts with `head`: its words.
    fn under(&self, head: &str) -> String {
        let text = self.text();
        let mut lines = text.lines();
        lines
            .find(|line| line.trim_start().starts_with(head))
            .unwrap_or_else(|| panic!("no line {head:?} in:\n{text}"));
        words(lines.next().unwrap_or_default())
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

/// A line's words, with one space between them. (Of a whole screen: what
/// it says, whatever lines a long sentence was folded over.)
fn words(line: &str) -> String {
    line.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A screen with every space and line end taken out: a call's data, which
/// is folded over as many lines as it needs, is in this whole.
fn run(text: &str) -> String {
    text.split_whitespace().collect()
}

/// No line of the screen is longer than the terminal is wide: nothing is
/// cut at its edge.
fn fits(view: &Open) {
    let text = view.text();
    for line in text.lines() {
        assert!(
            line.chars().count() <= usize::from(view.model.cols),
            "a line the terminal would cut: {line:?} in\n{text}"
        );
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
    // EVERY COIN, to a visitor too: what is in the vault of it and what is
    // locked, each with its own places; nothing is held for nobody. The
    // coin whose token nobody has named to this client is shown by its
    // token's number, with its contract's address under it.
    assert_eq!(
        view.words("Coins"),
        "Coins held for you in the vault locked",
        "{text}"
    );
    assert_eq!(view.words("eth "), "eth 0.01000000 0.00000000", "{text}");
    assert_eq!(view.words("eth.#9"), "eth.#9 77.000000 5.000000", "{text}");
    assert_eq!(view.under("eth.#9"), format!("0x{COIN_CONTRACT}"), "{text}");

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

/// ANOTHER FEE THE BRIDGE HAS ANNOUNCED is said under the fee, with its
/// two shares and when it begins, in UTC (a terminal's own clock and zone
/// are not asked); where none is announced, nothing is said of one.
///
/// The faults this catches: an announced fee not shown, or shown where
/// none is; its time written wrong (a leap day, the end of a year).
#[test]
fn a_fee_that_is_announced_is_said_under_the_fee_with_when_it_begins() {
    use ethereum_cli_view::model::utc;
    assert_eq!(
        [
            0,
            951_782_399,
            951_782_400,
            1_700_090_000,
            1_709_251_199,
            1_735_689_600
        ]
        .map(utc),
        [
            "1970-01-01 00:00:00 UTC",
            "2000-02-28 23:59:59 UTC",
            "2000-02-29 00:00:00 UTC",
            "2023-11-15 23:13:20 UTC",
            "2024-02-29 23:59:59 UTC",
            "2025-01-01 00:00:00 UTC",
        ]
    );
    // None announced: the fee, and nothing of another.
    start("");
    let mut view = Open::new();
    serve_with(&node);
    view.pushed();
    let text = view.text();
    assert!(
        text.contains("Deposit fee       0.1%   (50% of it") && !text.contains("Announced fee"),
        "{text}"
    );
    // Announced: 1%, none of it the publisher's.
    let announced = |query: &str| {
        node(query).map(|said| {
            assert!(!said.contains("\"bridge\"") || said.contains("\"nextFeeAt\":0,"));
            said.replace(
                r#""nextFeeBps":10,"nextPublisherBps":5000,"nextFeeAt":0,"#,
                r#""nextFeeBps":100,"nextPublisherBps":0,"nextFeeAt":1700090000,"#,
            )
        })
    };
    start("");
    let mut view = Open::new();
    serve_with(&announced);
    view.pushed();
    let text = view.text();
    assert!(
        text.contains("Deposit fee       0.1%   (50% of it to whoever publishes the proof first)")
            && text
                .contains("Announced fee     1%   (0% of it to whoever publishes the proof first)")
            && text.contains("for deposits proven from 2023-11-15 23:13:20 UTC on"),
        "{text}"
    );
    fits(&view);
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
        (
            "2",
            vec!["coin:7", "coin:9", "d", "b", "h", "r", "o", "n", "e"],
        ),
        ("3", vec!["coin:7", "coin:9", "w"]),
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
    assert_eq!(view.hits(), ["row:0", "row:1"]);
    assert_eq!(
        view.words("#1"),
        "#1 0.01000000 eth credited 0.00999000 proof published by publisher",
        "{}",
        view.text()
    );
    // (What the vault keeps: nothing, where no Ethereum node was asked.)
    view.key("Tab");
    assert!(
        view.text().contains("Kept by the vault for you") && view.text().contains("  none"),
        "{}",
        view.text()
    );
    assert_eq!(view.hits(), Vec::<String>::new());
    assert_eq!(
        view.key("Enter"),
        vec![],
        "nothing is kept: nothing to send on"
    );
    view.key("Tab");
    assert!(view.text().contains("Your withdrawals"), "{}", view.text());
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
        view.text().contains("Withdraw ETH") && view.text().contains("The bridge holds for you"),
        "{}",
        view.text()
    );
    // (ETH, the first of the bridge's coins, is the one chosen.)
    assert_eq!(view.words("> eth"), "> eth 0.00999000", "{}", view.text());
    assert!(
        view.text().contains("a fee of 0.00001000 ETH"),
        "{}",
        view.text()
    );
    // What is held follows the wallet's word, with nothing read.
    view.wallet_holds(41, "0.02000000", "249.750000", &[]);
    assert_eq!(view.words("> eth"), "> eth 0.02000000", "{}", view.text());
    assert!(queries().is_empty());
    assert!(
        view.text()
            .contains("w   Withdraw eth: an Ethereum address, then an amount"),
        "{}",
        view.text()
    );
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
            token: TOKEN,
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
            .contains("0.00500000 eth  asking… (not yet said)"),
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
    assert_eq!(
        asks,
        vec![Ask::DepositCall {
            token: TOKEN,
            amount: 10_000_000,
            approve: false
        }],
        "ETH has no contract to allow the vault: its deposit is one call"
    );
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
    // (The command is longer than the terminal is wide: it is all there,
    // on the lines it needs, and no line is cut.)
    assert!(
        words(&text).contains(&format!(
            "cast send 0x{VAULT} {data} --value 100000000000000000 --rpc-url $ETH_RPC_URL --interactive"
        )),
        "{text}"
    );
    fits(&view);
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
            token: TOKEN,
            recipient: TO.to_string()
        }]
    );
    let request = view.send(&asks[0]);
    view.hear(asks[0].clone(), request);
    let text = view.text();
    assert!(
        text.contains(&format!("Send on what the vault keeps of eth for 0x{TO}")),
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
        view.line("batch 0").contains(
            "0.00800000 eth, 3.000000 eth.#9  2 payment(s)  ○○○  0 of 2 signatures gathered"
        ),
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
    assert!(
        text.contains("Batch 0  ·  0.00800000 eth, 3.000000 eth.#9"),
        "{text}"
    );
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
    // Each payment with its own coin and that coin's places.
    assert!(
        text.contains(&format!("0.00800000 eth  to 0x{TO}"))
            && text.contains(&format!("3.000000 eth.#9  to 0x{TO}")),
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
            payments: psio::pssz::BoundedList(vec![
                Payment {
                    token: TOKEN,
                    receiver: bytes(TO),
                    units: 800_000,
                },
                Payment {
                    token: COIN,
                    receiver: bytes(TO),
                    units: 3_000_000,
                },
            ]),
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
    assert!(
        text.contains(
            "Execute batch 0: 0.00800000 eth to 1 recipient, 3.000000 eth.#9 to 1 recipient"
        ),
        "{text}"
    );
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

// ------------------------------------------------------------ every coin

/// The other coin's row, said by the service as a subscriber is sent it.
fn coin_request(id: u64, amount: u64, state: u8) -> Vec<u8> {
    event(BridgeUi::Request {
        owner: account("alicesmith"),
        id,
        token: COIN,
        receiver: bytes(TO),
        amount,
        fee: 0,
        created: 1_700_000_500,
        finished: 0,
        status: state,
        batch: None,
    })
}

/// EVERY COIN OF THE BRIDGE IS SHOWN AS ITSELF, wherever the terminal shows
/// one: on the first screen (what is held, in the vault and locked), in the
/// account's deposits, in a batch's sums and in its payments; each amount
/// with the coin's own places; and by what the token service calls its
/// token, as the wallet's app says it, which the screen follows with
/// nothing read.
///
/// The faults this catches: a coin's amount written with ETH's eight
/// places (249.75 of a coin of six would read 2.4975); a coin's rows left
/// out, or drawn as ETH's; a coin called by anything but the plugin's
/// label; a name not followed when the token is named.
#[test]
fn every_coin_is_shown_as_itself_with_its_own_places() {
    let (mut view, subscription) = Open::shown();
    let text = view.text();
    // THE FIRST SCREEN: a line a coin. ETH's own lines are as they were.
    assert!(text.contains("In the vault      0.01000000 ETH"), "{text}");
    assert_eq!(
        view.words("eth "),
        "eth 0.00999000 0.01000000 0.00000000",
        "{text}"
    );
    assert_eq!(
        view.words("eth.#9"),
        "eth.#9 249.750000 77.000000 5.000000",
        "{text}"
    );
    // (Its token has no name: its contract says what it is. Nothing on
    // this device says what that contract calls itself.)
    assert_eq!(view.under("eth.#9"), format!("0x{COIN_CONTRACT}"), "{text}");
    assert!(!text.contains("calls itself"), "{text}");

    // The service says the coin's counts: the coin's line follows, with the
    // coin's places, and ETH's lines stand.
    block(
        subscription,
        41,
        vec![event(BridgeUi::Coin {
            token: COIN,
            contract: bytes(COIN_CONTRACT),
            decimals: 6,
            places: 6,
            reserve: 80_500_000,
            locked: 7_250_000,
        })],
    );
    view.pushed();
    assert_eq!(
        view.words("eth.#9"),
        "eth.#9 249.750000 80.500000 7.250000",
        "{}",
        view.text()
    );
    assert_eq!(
        view.words("eth "),
        "eth 0.00999000 0.01000000 0.00000000",
        "{}",
        view.text()
    );
    assert!(view.text().contains("In the vault      0.01000000 ETH"));

    // HER DEPOSITS: each names its coin.
    view.key("4");
    view.key("Tab");
    assert_eq!(
        view.words("#2"),
        "#2 250.000000 eth.#9 credited 249.750000 proof published by publisher",
        "{}",
        view.text()
    );
    assert_eq!(
        view.words("#1"),
        "#1 0.01000000 eth credited 0.00999000 proof published by publisher",
        "{}",
        view.text()
    );
    // THE BATCHES: what each pays, coin by coin.
    view.key("5");
    assert!(
        view.line("batch 0")
            .contains("0.00800000 eth, 3.000000 eth.#9  2 payment(s)"),
        "{}",
        view.text()
    );

    // THE TOKEN SERVICE NAMES THE COIN'S TOKEN `usdt` (the wallet's app
    // says so): every line of the coin says `eth.usdt`, with nothing read,
    // and its contract's address is no longer needed to say which it is.
    view.wallet_holds(
        42,
        "0.00999000",
        "249.750000",
        &[(TOKEN, "eth", "eth"), (COIN, "usdt", "eth.usdt")],
    );
    assert!(
        view.line("batch 0")
            .contains("0.00800000 eth, 3.000000 eth.usdt  2 payment(s)"),
        "{}",
        view.text()
    );
    view.key("1");
    let text = view.text();
    assert_eq!(
        view.words("eth.usdt"),
        "eth.usdt 249.750000 80.500000 7.250000",
        "{text}"
    );
    assert!(
        !text.contains("eth.#9") && !text.contains(COIN_CONTRACT),
        "{text}"
    );
    // (Activity still shows her deposits: the list chosen there is kept.)
    view.key("4");
    assert_eq!(
        view.words("#2"),
        "#2 250.000000 eth.usdt credited 249.750000 proof published by publisher",
        "{}",
        view.text()
    );
    assert!(queries().is_empty(), "nothing was read for any of it");
}

/// A WITHDRAWAL IS OF THE COIN CHOSEN: the amount typed is read with that
/// coin's places, the plugin is asked for that coin's token, and the row
/// that shows at once, and then the chain's, are that coin's.
///
/// The faults this catches: a coin's withdrawal asked with ETH's token, or
/// listed under ETH; an amount of a coin of six places read as one of
/// eight (2.5 would be asked as 250,000,000 units: a hundred times more);
/// more places typed than the coin has sent on; the coin chosen lost when
/// an answer comes.
#[test]
fn a_withdrawal_is_of_the_coin_chosen_and_is_listed_as_that_coins() {
    let (mut view, subscription) = Open::shown();
    view.key("3");
    // Both coins, with what the bridge holds of each; ETH is chosen.
    assert_eq!(view.words("> eth"), "> eth 0.00999000", "{}", view.text());
    assert_eq!(view.words("eth.#9"), "eth.#9 249.750000", "{}", view.text());
    // The coin after is chosen (Down; or its line pointed at): the action
    // says which, and an answer that comes meanwhile does not undo it.
    view.key("Down");
    assert_eq!(view.words("> eth.#9"), "> eth.#9 249.750000");
    view.wallet_holds(41, "0.00999000", "200.000000", &[]);
    assert_eq!(
        view.words("> eth.#9"),
        "> eth.#9 200.000000",
        "{}",
        view.text()
    );
    assert!(
        view.text()
            .contains("w   Withdraw eth.#9: an Ethereum address, then an amount"),
        "{}",
        view.text()
    );
    view.key("coin:7");
    assert!(
        view.text().contains("w   Withdraw eth: "),
        "{}",
        view.text()
    );
    view.key("coin:9");
    view.key("w");
    view.keys(&format!("0x{TO}"));
    view.key("Enter");
    assert!(
        view.text().contains("Amount of eth.#9   "),
        "{}",
        view.text()
    );
    // More places than the coin has: said, and nothing is asked.
    view.keys("0.0000025");
    assert_eq!(view.key("Enter"), vec![]);
    assert!(
        view.model.failed && view.text().contains("at most 6 decimal places"),
        "{}",
        view.text()
    );
    view.key("w");
    view.keys(&format!("0x{TO}"));
    view.key("Enter");
    view.keys("2.5");
    let asks = view.key("Enter");
    assert_eq!(
        asks,
        vec![Ask::Withdraw {
            token: COIN,
            address: format!("0x{TO}"),
            amount: 2_500_000
        }],
        "the coin's token, and 2.5 of a coin of six places"
    );
    let request = view.send(&asks[0]);
    // AT ONCE: the coin's row, not ETH's, and ETH's queued row as it was.
    view.key("4");
    assert!(
        view.line("#new")
            .contains("2.500000 eth.#9  asking… (not yet said)"),
        "{}",
        view.text()
    );
    assert_eq!(
        view.words("#5"),
        format!("#5 0.00500000 eth queued to {}…{}", &TO[..8], &TO[32..]),
        "{}",
        view.text()
    );
    let sent = submitted();
    assert_eq!(sent[0].1, ["withdraw"]);
    applied_in(sent[0].0, &"ab".repeat(32), 45);
    view.hear(asks[0].clone(), request);
    // The service says the request, of the coin: one row of it, the coin's.
    block(
        subscription,
        45,
        vec![coin_request(12, 2_500_000, status::QUEUED)],
    );
    view.pushed();
    let text = view.text();
    assert!(!text.contains("#new"), "{text}");
    assert!(
        view.line("#12").contains("2.500000 eth.#9  queued"),
        "{text}"
    );
    assert_eq!(view.hits(), ["row:0", "row:1"]);
}

/// A COIN IS MOVED IN BY TWO CALLS, shown in the order they are to be
/// sent: the coin's own `approve` for the vault, then the vault's
/// `depositToken`; each with the plugin's words and everything of it
/// whole. A COIN IS BROUGHT OVER by its contract's address: the vault's
/// `register`, shown as a call. Nothing is sent, and nothing is read.
///
/// The faults this catches: the deposit shown without the allowance it
/// needs, or before it; the allowance asked of the vault and not of the
/// coin; an amount of the coin at ETH's scale; a contract registered that
/// the bridge has already, with words of the view's own.
#[test]
fn a_coin_is_moved_in_by_two_calls_and_brought_over_by_one() {
    let (mut view, _) = Open::shown();
    view.key("2");
    assert!(view.text().contains("Deposit ETH"), "{}", view.text());
    assert_eq!(view.words("> eth"), "> eth 0.00999000", "{}", view.text());
    view.key("Down");
    assert!(
        view.text().contains("d   Deposit eth.#9: say how much"),
        "{}",
        view.text()
    );
    view.key("d");
    assert!(
        view.text().contains("Amount of eth.#9   "),
        "{}",
        view.text()
    );
    view.keys("2.5");
    let asks = view.key("Enter");
    assert_eq!(
        asks,
        vec![Ask::DepositCall {
            token: COIN,
            amount: 2_500_000,
            approve: true
        }]
    );
    let request = view.send(&asks[0]);
    view.hear(asks[0].clone(), request);
    let text = view.text();
    let allow = format!(
        "Step 1 of 2: Allow the vault (0x{VAULT}) to take 2.500000 eth.#9 from you: a call to the coin at 0x{COIN_CONTRACT}"
    );
    let deposit = format!(
        "Step 2 of 2: Deposit 2.500000 eth.#9 (the coin at 0x{COIN_CONTRACT}) into the vault, to be credited to alicesmith."
    );
    // (Each is longer than the terminal is wide, and is there whole.)
    let says = words(&text);
    let (first, second) = (says.find(&allow), says.find(&deposit));
    assert!(
        first.is_some() && second.is_some() && first < second,
        "the allowance first, then the deposit: {text}"
    );
    assert!(
        text.contains("Nothing was sent. Send these with your own Ethereum wallet, in this order:"),
        "{text}"
    );
    // The allowance is a call TO THE COIN, for the vault, of 2,500,000 of
    // the coin's smallest parts; the deposit is a call to the vault.
    let amount = format!("{:064x}", 2_500_000u64);
    let approve = format!("0x095ea7b3{}{VAULT}{amount}", "00".repeat(12));
    let alicesmith = format!("{:016x}", account("alicesmith").value);
    let take = format!(
        "0x7a203236{zeros}{COIN_CONTRACT}{amount}{}{alicesmith}",
        "00".repeat(24),
        zeros = "00".repeat(12)
    );
    let to: Vec<&str> = text
        .lines()
        .filter(|line| line.starts_with("  to      "))
        .collect();
    assert_eq!(
        to,
        [
            format!("  to      0x{COIN_CONTRACT}"),
            format!("  to      0x{VAULT}")
        ],
        "{text}"
    );
    // THE DATA OF EACH, WHOLE: a call's data is longer than a terminal is
    // wide, and a call cut at the terminal's edge could not be sent. So is
    // the ready command of each.
    let whole = run(&text);
    let (first, second) = (
        whole.find(&format!(
            "data{approve}castsend0x{COIN_CONTRACT}{approve}--rpc-url"
        )),
        whole.find(&format!("data{take}castsend0x{VAULT}{take}--rpc-url")),
    );
    assert!(
        first.is_some() && second.is_some() && first < second,
        "{text}"
    );
    assert_eq!(
        text.lines()
            .filter(|line| line.starts_with("  data    "))
            .count(),
        2,
        "{text}"
    );
    fits(&view);
    // (Both calls, and the line under them, on a terminal of 34 lines.)
    assert!(
        text.contains("It counts here only when its proof is published")
            && text.lines().count() <= 34,
        "{} lines: {text}",
        text.lines().count()
    );
    assert!(
        !text.contains("value   ") && !text.contains("--value"),
        "no ETH goes with either: {text}"
    );
    view.key("Esc");
    assert!(view.text().contains("Deposit ETH"), "{}", view.text());

    // BRING A COIN OVER: its contract's address, as typed; the plugin says
    // the call. One the bridge has already is refused in the plugin's words.
    let new = format!("0x{}", "d1".repeat(20));
    view.key("b");
    assert!(view.text().contains("Contract (0x…)   "), "{}", view.text());
    view.keys(&new);
    let asks = view.key("Enter");
    assert_eq!(
        asks,
        vec![Ask::RegisterCall {
            contract: new.clone()
        }]
    );
    let request = view.send(&asks[0]);
    view.hear(asks[0].clone(), request);
    let text = view.text();
    assert!(
        text.contains(&format!("Register the coin at {new} with the vault.")),
        "{text}"
    );
    assert!(text.contains(&format!("to      0x{VAULT}")), "{text}");
    assert!(
        text.contains(&format!(
            "data    0x4420e486{}{}",
            "00".repeat(12),
            "d1".repeat(20)
        )),
        "{text}"
    );
    view.key("Esc");
    view.key("b");
    view.keys(&format!("0x{COIN_CONTRACT}"));
    let asks = view.key("Enter");
    let request = view.send(&asks[0]);
    view.hear(asks[0].clone(), request);
    assert!(
        view.model.failed
            && view
                .text()
                .contains("the bridge has that coin already: eth.#9"),
        "{}",
        view.text()
    );
    assert!(submitted().is_empty(), "nothing is sent anywhere");
    assert!(queries().is_empty(), "and nothing is read for it");
}

// ------------------------------- what is on the device, and an Ethereum node

use psibase_client_plugin::store::{Store, Write};
use serde_json::{json, Value};

/// Plays everything the plugin asks until it asks nothing more: the node
/// (`node`), the plugin's tables on this device (`device`), and an
/// Ethereum node behind the client's `outside` call (`ethereum`: what it
/// answers one JSON-RPC request).
fn played(
    device: &mut Store,
    node: &dyn Fn(&str) -> Result<String, String>,
    ethereum: &dyn Fn(&Value) -> Value,
) {
    use psibase_client_plugin::envelope::OK;
    use psibase_client_plugin::host::{api::args, OutsideResponse};
    for _ in 0..200 {
        let mut any = !serve_with(node).is_empty();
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
        for e in take("table_apply") {
            let a: args::table_apply = psio::from_pssz(&e.body).unwrap();
            reply(e.request, OK, psio::to_pssz(&device.apply(&a.writes)));
            any = true;
        }
        for e in take("outside") {
            let asked: args::outside = psio::from_pssz(&e.body).unwrap();
            let requests: Vec<Value> = serde_json::from_slice(&asked.request.body).unwrap();
            let answers: Vec<Value> = requests
                .iter()
                .map(|r| json!({ "jsonrpc": "2.0", "id": r["id"], "result": ethereum(r) }))
                .collect();
            let answer = OutsideResponse {
                status: 200,
                content_type: "application/json".to_string(),
                body: serde_json::to_vec(&answers).unwrap(),
            };
            reply(e.request, OK, psio::to_pssz(&answer));
            any = true;
        }
        if !any {
            return;
        }
    }
    panic!("the plugin never stopped asking");
}

/// alicesmith's view with everything answered, as [`Open::shown`], on a
/// device whose tables are `device`'s.
fn shown_on(device: &mut Store, node: &dyn Fn(&str) -> Result<String, String>) -> (Open, u64) {
    start("alicesmith");
    play_tables(false);
    let mut view = Open::new();
    let subscription = subscription();
    played(device, node, &|_| Value::Null);
    block(subscription, 40, vec![]);
    view.wallet = wallet_queries()[0].0;
    view.wallet_holds(40, "0.00999000", "249.750000", &[]);
    relay_says(relay_queries()[0].0, 40, true, 9010, 11, 13);
    played(device, node, &|_| Value::Null);
    view.pushed();
    (view, subscription)
}

/// WHAT A COIN'S CONTRACT CALLS ITSELF IS A STRANGER'S WORD. Here the
/// account's own wallet on this device holds the coin's contract on its
/// list, with the symbol the contract answered: "USDT". The coin's token
/// has no name, so the terminal shows it as `eth.#9`, and UNDER it the
/// contract's address and, in quotes, what that contract calls itself:
/// never where the coin's name is, on any screen or in any call's words.
/// Once the token service names the token, the name is the token
/// service's and the contract's claim is not drawn at all.
///
/// The faults this catches: a contract's own symbol shown as the coin's
/// name (any contract may say "USDT"); the claim drawn without its quotes
/// or away from the address it is the claim of.
#[test]
fn what_a_contract_calls_itself_is_drawn_as_its_own_claim_and_never_as_the_coins_name() {
    use ethereum_client_plugin::wallet::KeptCoin;
    let mut device = Store::default();
    let listed = KeptCoin {
        chain_id: 1337,
        contract: COIN_CONTRACT.to_string(),
        symbol: "USDT".to_string(),
        name: "Tether USD".to_string(),
        decimals: Some(6),
        added: 1,
    };
    assert!(device.apply(&[Write {
        table: "WalletCoin".to_string(),
        key: psio::to_key(&(1337u64, COIN_CONTRACT.to_string())),
        value: Some(psio::to_pssz(&listed)),
        check: false,
        expect: None,
    }]));
    let (mut view, _) = shown_on(&mut device, &node);
    // What the contract says, with its quotes taken away: it must be
    // nowhere else on a screen.
    let unquoted = |text: &str| text.replace("calls itself “USDT”", "");
    let claim = format!("0x{COIN_CONTRACT} calls itself “USDT”");
    // The first screen.
    let text = view.text();
    assert_eq!(
        view.words("eth.#9"),
        "eth.#9 249.750000 77.000000 5.000000",
        "{text}"
    );
    assert_eq!(view.under("eth.#9"), claim, "{text}");
    assert!(!unquoted(&text).contains("USDT"), "{text}");
    // Withdraw and Deposit: the coin is chosen by the plugin's label.
    for (tab, action) in [
        ("3", "w   Withdraw eth.#9: "),
        ("2", "d   Deposit eth.#9: "),
    ] {
        view.key(tab);
        view.key("coin:9");
        let text = view.text();
        assert_eq!(view.under("> eth.#9"), claim, "{text}");
        assert!(text.contains(action), "{text}");
        assert!(!unquoted(&text).contains("USDT"), "{text}");
    }
    // Her rows, the batches, and the words of the calls that move it in.
    // (Her withdrawals, none of the coin; her deposits; the batches.)
    for (key, coin) in [("4", false), ("Tab", true), ("5", true)] {
        view.key(key);
        let text = view.text();
        assert_eq!(text.contains("eth.#9"), coin, "{text}");
        assert!(!text.contains("USDT"), "{text}");
    }
    view.key("2");
    view.key("d");
    view.keys("1");
    let asks = view.key("Enter");
    let request = view.send(&asks[0]);
    view.hear(asks[0].clone(), request);
    let text = view.text();
    assert!(
        text.contains("1.000000 eth.#9") && !text.contains("USDT"),
        "{text}"
    );
    view.key("Esc");

    // THE TOKEN SERVICE NAMES THE TOKEN `usdt`: the coin is `eth.usdt`, by
    // the token service's word, and the contract's claim is gone.
    view.wallet_holds(
        41,
        "0.00999000",
        "249.750000",
        &[(TOKEN, "eth", "eth"), (COIN, "usdt", "eth.usdt")],
    );
    view.key("1");
    let text = view.text();
    assert_eq!(
        view.words("eth.usdt"),
        "eth.usdt 249.750000 77.000000 5.000000",
        "{text}"
    );
    assert!(
        !text.contains("USDT") && !text.contains("calls itself") && !text.contains("eth.#9"),
        "{text}"
    );
}

/// WHAT THE VAULT KEEPS (a payment of a batch that an address refused) is
/// listed with its coin and its address, as an Ethereum node said when the
/// plugin's wallet read (`wallet_read`, played here: the node is asked the
/// vault's `claimable` for the coin and the address of each of the
/// account's paid withdrawals). The row chosen offers the call that sends
/// it on: the plugin's `claim_call` for THAT ROW'S coin and address.
///
/// The faults this catches: what is kept of a coin listed as ETH, or with
/// ETH's places; the call asked for another coin than the one kept, or for
/// another address; a row of the list that cannot be pointed at.
#[test]
fn what_the_vault_keeps_is_listed_with_its_coin_and_offers_the_call_that_sends_it_on() {
    const REFUSER: &str = "254dffcd3277c0b1660f6d42efbb754edababc2b";
    // Two paid withdrawals: 1.5 of the coin to TO, and 0.0005 ETH to an
    // address that refused it.
    let paid = move |query: &str| -> Result<String, String> {
        if query.contains("mine(owner") {
            let eth = format!(
                r#"{{"id":8,"token":{TOKEN},"receiver":"{REFUSER}","amount":50000,"fee":1000,"created":1700000000,"finished":1700000900,"status":2,"batch":0}}"#
            );
            Ok(mine_says(
                999_000,
                &[eth, withdrawal_of(7, COIN, 1_500_000, 0, status::PAID, "0")],
            ))
        } else {
            node(query)
        }
    };
    let mut device = Store::default();
    let (mut view, _) = shown_on(&mut device, &paid);
    view.key("4");
    view.key("Tab");
    view.key("Tab");
    let text = view.text();
    assert!(
        text.contains("Kept by the vault for you") && text.contains("  none"),
        "no Ethereum node was asked yet: {text}"
    );

    // THE READ (the plugin's own door to an Ethereum node, which this view
    // never opens: it is played here as the page asks for it). The node
    // says the vault keeps 0.0005 ETH for the refuser and 1.5 of the coin
    // for TO.
    let asked = std::cell::RefCell::new(Vec::new());
    let ethereum = |request: &Value| -> Value {
        match request["method"].as_str().unwrap() {
            "eth_chainId" => json!("0x539"),
            "eth_call" => {
                let call = &request["params"][0];
                assert_eq!(
                    call["to"].as_str().unwrap().trim_start_matches("0x"),
                    VAULT,
                    "the vault is asked"
                );
                let data = call["data"].as_str().unwrap().trim_start_matches("0x");
                assert_eq!((data.len(), &data[..8]), (136, "d4570c1c"), "claimable");
                let (coin, who) = (&data[32..72], &data[96..136]);
                asked.borrow_mut().push((coin.to_string(), who.to_string()));
                let kept: u128 = match (coin, who) {
                    (coin, REFUSER) if coin == "00".repeat(20) => 50_000 * 10_000_000_000,
                    (COIN_CONTRACT, TO) => 1_500_000,
                    _ => 0,
                };
                json!(format!("0x{kept:064x}"))
            }
            other => panic!("the played Ethereum node was asked {other}"),
        }
    };
    call(
        301,
        "servers_own",
        psio::to_pssz(&("https://node.example".to_string(),)),
    );
    played(&mut device, &paid, &ethereum);
    assert_eq!(answered(301), Some(Ok(vec![])));
    assert!(asked.borrow().is_empty(), "naming a node asks it nothing");
    call(302, "wallet_read", psio::to_pssz(&()));
    played(&mut device, &paid, &ethereum);
    assert_eq!(answered(302), Some(Ok(vec![])));
    let mut pairs = asked.borrow().clone();
    pairs.sort();
    assert_eq!(
        pairs,
        [
            ("00".repeat(20), REFUSER.to_string()),
            (COIN_CONTRACT.to_string(), TO.to_string())
        ],
        "each paid withdrawal's coin and address, and no other"
    );
    view.pushed();

    // THE LIST: each with its own coin, that coin's places, and the
    // address whole.
    let text = view.text();
    assert_eq!(
        view.words("0.00050000 eth"),
        format!("0.00050000 eth kept for 0x{REFUSER}"),
        "{text}"
    );
    assert_eq!(
        view.words("1.500000 eth.#9"),
        format!("1.500000 eth.#9 kept for 0x{TO}"),
        "{text}"
    );
    assert_eq!(view.hits(), ["row:0", "row:1"]);
    // THE CALL for the first row: ETH (the coin of all zeros to the vault),
    // for the address that refused it.
    let asks = view.key("Enter");
    assert_eq!(
        asks,
        vec![Ask::ClaimCall {
            token: TOKEN,
            recipient: REFUSER.to_string()
        }]
    );
    let request = view.send(&asks[0]);
    view.hear(asks[0].clone(), request);
    let text = view.text();
    assert!(
        text.contains(&format!(
            "Send on what the vault keeps of eth for 0x{REFUSER}"
        )),
        "{text}"
    );
    assert!(
        run(&text).contains(&format!(
            "data0xb4ba9e11{}{}{REFUSER}castsend",
            "00".repeat(32),
            "00".repeat(12)
        )),
        "{text}"
    );
    view.key("Esc");
    // ... and for the second: THE COIN KEPT, and its own address.
    view.key("Down");
    let asks = view.key("c");
    assert_eq!(
        asks,
        vec![Ask::ClaimCall {
            token: COIN,
            recipient: TO.to_string()
        }]
    );
    let request = view.send(&asks[0]);
    view.hear(asks[0].clone(), request);
    let text = view.text();
    assert!(
        text.contains(&format!(
            "Send on what the vault keeps of eth.#9 for 0x{TO}"
        )),
        "{text}"
    );
    assert!(
        run(&text).contains(&format!(
            "data0xb4ba9e11{zeros}{COIN_CONTRACT}{zeros}{TO}castsend",
            zeros = "00".repeat(12)
        )),
        "{text}"
    );
    fits(&view);
    assert!(submitted().is_empty(), "nothing is sent anywhere");
}

/// The fault this catches: more coins than the screen has lines for
/// pushing the rest of the screen out of sight, or the chosen coin out of
/// the list.
#[test]
fn more_coins_than_the_screen_has_room_for_keep_the_chosen_one_in_sight() {
    start("alicesmith");
    let mut view = Open::new();
    // A bridge with ETH and eleven coins more, none of them named.
    let coins: Vec<String> = (0..12u32)
        .map(|n| match n {
            0 => format!(
                r#"{{"token":{TOKEN},"contract":"{}","decimals":18,"places":8,"reserve":1000000,"locked":0}}"#,
                "00".repeat(20)
            ),
            n => format!(
                r#"{{"token":{},"contract":"{}","decimals":6,"places":6,"reserve":{n}000000,"locked":0}}"#,
                TOKEN + n,
                format!("{:02x}", 0xc0 + n).repeat(20)
            ),
        })
        .collect();
    let tokens: Vec<String> = (0..12u32).map(|n| (TOKEN + n).to_string()).collect();
    let held = format!(
        r#"held(owner: "alicesmith", tokens: [{}])"#,
        tokens.join(", ")
    );
    serve_with(&|query| {
        if query.contains("bridge {") {
            let public = public_says(1_000_000, 0, "null", &[]);
            let (before, after) = (
                public.split("\"coins\":[").next().unwrap(),
                public.split("],\"batches\"").nth(1).unwrap(),
            );
            Ok(format!(
                "{before}\"coins\":[{}],\"batches\"{after}",
                coins.join(",")
            ))
        } else if query.contains(&held) {
            Ok(format!(r#""held":[{}]"#, vec!["0"; 12].join(",")))
        } else {
            node(query)
        }
    });
    view.pushed();
    (view.model.cols, view.model.rows) = (120, 34);
    // The first screen: as many coins as it has lines for, and how many
    // there are; the lines below them are still there.
    let text = view.text();
    assert!(
        text.contains("12 coins in all  ·  the first 4 shown: Deposit (2) lists every one"),
        "{text}"
    );
    assert!(text.contains("Custody: two of three signers"), "{text}");
    assert!(text.lines().count() <= 34, "{} lines", text.lines().count());
    // Withdraw: the chosen coin stays in the list as it moves down.
    view.key("3");
    for _ in 0..11 {
        view.key("Down");
    }
    let text = view.text();
    assert!(
        text.contains("w   Withdraw eth.#18: an Ethereum address"),
        "{text}"
    );
    assert!(view.line("> eth.#18").contains("eth.#18"), "{text}");
    assert!(
        text.contains("12 coins in all  ·  showing 6 to 12") && text.lines().count() <= 34,
        "{text}"
    );
    // (The last coin: Down goes no further.)
    view.key("Down");
    assert!(view.text().contains("w   Withdraw eth.#18: "));
}

// ---------------------------------------------------------------------------
// A DEPOSIT THE PERSON BRINGS OVER THEMSELVES, on the Deposit screen.
//
// The bytes are the plugin's own answers to this view's `moves` query, kept
// by the plugin's test `what_the_pages_tests_read_of_a_deposit_on_its_way`
// (client-plugin/tests/own.rs: the plugin behind the host that plays a
// device's tables, a development Ethereum node and its test beacon chain):
// the evidence's deposit of 0.01 ETH for alicesmith, named by its hash, with
// her own Ethereum node and beacon node named. What the view asks to have
// done is held here as the `Ask` its wiring hands to the plugin.
// ---------------------------------------------------------------------------

fn own_fixture(name: &str) -> psibase_client_plugin::live::Live {
    let file = format!("{}/tests/fixtures/{name}.bin", env!("CARGO_MANIFEST_DIR"));
    psibase_client_plugin::live::Live {
        block: 40,
        pending: false,
        followed: true,
        answer: std::fs::read(&file).unwrap_or_else(|_| panic!("{file}")),
    }
}

/// The view on the Deposit screen, with the plugin's answer `name` of the
/// deposits she follows.
fn deposit_screen(name: &str) -> Open {
    let (mut view, _) = Open::shown();
    view.key("2");
    view.model.moves(Ok(own_fixture(name)));
    view
}

/// The hash of the first deposit the model holds.
fn first_hash(view: &Open) -> String {
    view.model.moves.as_ref().expect("the deposits").deposits[0]
        .hash
        .clone()
}

/// The faults this catches: a state of the view's own making; `o` asking
/// for a deposit whose proof is not ready, or for another's; a second `o`
/// while the first is under way; `x` for one that is being brought over,
/// or held back from one the plugin would take off (its rule is the one
/// rule: whatever is not being brought over now); words of the view's own
/// where the plugin has them.
#[test]
fn a_deposit_she_brings_over_is_the_plugins_row_and_o_publishes_the_one_that_is_ready() {
    // None followed: the keys, and that neither node is named.
    let mut view = deposit_screen("moves.none.answer");
    let text = view.text();
    assert!(
        text.contains("A deposit you bring over yourself, once Ethereum has made it final"),
        "{text}"
    );
    // (Where the list is kept is said in the plugin's words, and in no
    // others.)
    assert!(
        words(&text).contains("Kept on this device only. On another device, name a deposit by its Ethereum transaction's hash."),
        "{text}"
    );
    assert!(!text.contains("(kept on this device)"), "{text}");
    assert_eq!(
        view.words("n   Your Ethereum node:"),
        "n Your Ethereum node: none"
    );
    assert_eq!(
        view.words("e   Your beacon node:"),
        "e Your beacon node: none"
    );
    assert!(!text.contains("x   Take"), "{text}");
    assert_eq!(view.key("o"), vec![]);
    assert!(view.model.failed);
    assert_eq!(
        view.model.message,
        "no deposit's proof is ready: r reads, and each deposit says when to come back"
    );
    assert_eq!(view.key("x"), vec![]);
    assert_eq!(
        view.model.message,
        "there is no deposit to take off the list now"
    );
    assert_eq!(view.model.input, None);

    // Its proof is ready: its line, the plugin's sentence under it, and
    // her two nodes as the plugin holds them.
    view.model.moves(Ok(own_fixture("moves.ready.answer")));
    let hash = first_hash(&view);
    assert_eq!(hash.len(), 64);
    let line = view.words(&format!("0x{}", &hash[..8]));
    assert_eq!(
        line,
        format!(
            "0x{}…{} proof ready 0.01000000 eth for @alicesmith",
            &hash[..8],
            &hash[56..]
        )
    );
    let said = words(&view.text());
    assert!(
        said.contains("Final on Ethereum, and its proof is checked on this device. Bring it over sends 3 proof steps in 1 transaction of this network."),
        "{said}"
    );
    assert_eq!(
        view.words("n   Your Ethereum node:"),
        "n Your Ethereum node: node.example"
    );
    assert_eq!(
        view.words("e   Your beacon node:"),
        "e Your beacon node: beacon.example"
    );
    fits(&view);
    // It is not over, and not being brought over: `x` is offered and is
    // for it (the plugin takes off the list whatever is not being brought
    // over now).
    assert!(
        view.text().contains("x   Take a deposit off the list"),
        "{}",
        view.text()
    );
    assert_eq!(
        view.key("x"),
        vec![Ask::DepositForget { hash: hash.clone() }]
    );
    // `o`: that deposit, once, and it is said which.
    assert_eq!(
        view.key("o"),
        vec![Ask::DepositBring { hash: hash.clone() }]
    );
    assert_eq!(
        view.model.message,
        format!("Bringing 0x{}…{} over…", &hash[..8], &hash[56..])
    );
    // Under way, by the plugin's word: `o` asks for nothing, and `x` is
    // neither offered nor for it.
    view.model.moves(Ok(own_fixture("moves.bringing.answer")));
    assert!(
        view.words(&format!("0x{}", &hash[..8]))
            .contains("bringing it over…"),
        "{}",
        view.text()
    );
    assert!(!view.text().contains("x   Take"), "{}", view.text());
    assert_eq!(view.key("o"), vec![]);
    assert_eq!(view.key("x"), vec![]);
    assert_eq!(view.model.input, None);
    // Credited: said; and it is over, so `x` takes it off the list.
    view.model.moves(Ok(own_fixture("moves.credited.answer")));
    assert!(
        view.words(&format!("0x{}", &hash[..8]))
            .contains(" credited "),
        "{}",
        view.text()
    );
    assert!(words(&view.text()).contains("Credited."), "{}", view.text());
    assert!(view.text().contains("x   Take a deposit off the list"));
    assert_eq!(view.key("o"), vec![]);
    let forget = Ask::DepositForget { hash: hash.clone() };
    assert_eq!(view.key("x"), vec![forget.clone()]);
    // (Done: said which one it was.)
    view.model.heard(forget, Ok(Heard::Done));
    assert_eq!(
        view.model.message,
        format!("0x{}…{} is taken off the list.", &hash[..8], &hash[56..])
    );
}

/// The faults this catches: `o` or `x` acting on the first deposit that
/// qualifies where there are several (the person never said which); a
/// deposit chosen by digits that fit more than one, or none; one that is
/// not drawn being out of reach.
#[test]
fn with_several_it_can_be_for_o_and_x_ask_which_by_the_first_digits_of_its_hash() {
    // Two whose proof is ready. (The second is the plugin's row again
    // under another hash, which shares its first four digits with the
    // first: no answer of the plugin's tests has two that are ready.)
    let mut view = deposit_screen("moves.ready.answer");
    let first = first_hash(&view);
    let other = {
        let fifth = if &first[4..5] == "0" { "1" } else { "0" };
        format!("{}{fifth}{}", &first[..4], &first[5..])
    };
    let moves = view.model.moves.as_mut().expect("the deposits");
    let mut second = moves.deposits[0].clone();
    second.hash = other.clone();
    moves.deposits.push(second);
    (view.model.cols, view.model.rows) = (120, 50);

    // `o`: nothing is asked of the plugin; which one is asked of her.
    assert_eq!(view.key("o"), vec![]);
    assert!(
        view.text()
            .contains("Bring which over? The first digits of its hash (0x…)"),
        "{}",
        view.text()
    );
    // (Digits both begin with: neither.)
    view.keys(&first[..4]);
    assert_eq!(view.key("Enter"), vec![]);
    assert!(view.model.failed);
    assert_eq!(
        view.model.message,
        format!(
            "more than one begins with 0x{}: type more of it",
            &first[..4]
        )
    );
    // (Digits none begins with.)
    assert_eq!(view.key("o"), vec![]);
    let none = if &first[..1] == "f" { "e" } else { "f" };
    view.keys(none);
    assert_eq!(view.key("Enter"), vec![]);
    assert_eq!(
        view.model.message,
        format!("none of them begins with 0x{none}")
    );
    // (Nothing typed.)
    assert_eq!(view.key("o"), vec![]);
    assert_eq!(view.key("Enter"), vec![]);
    assert_eq!(
        view.model.message,
        "the first digits of its hash, as its line shows them"
    );
    // The second, by five digits, with `0x` and in capitals: that one.
    assert_eq!(view.key("o"), vec![]);
    view.keys(&format!("0x{}", other[..5].to_uppercase()));
    assert_eq!(
        view.key("Enter"),
        vec![Ask::DepositBring {
            hash: other.clone()
        }]
    );
    assert_eq!(
        view.model.message,
        format!("Bringing 0x{}…{} over…", &other[..8], &other[56..])
    );
    // `x` the same way: the first, by its five digits.
    assert_eq!(view.key("x"), vec![]);
    assert!(
        view.text()
            .contains("Take which off the list? The first digits of its hash (0x…)"),
        "{}",
        view.text()
    );
    view.keys(&first[..5]);
    assert_eq!(
        view.key("Enter"),
        vec![Ask::DepositForget {
            hash: first.clone()
        }]
    );
    // Esc leaves the question, and nothing is asked.
    assert_eq!(view.key("x"), vec![]);
    assert_eq!(view.key("Esc"), vec![]);
    assert_eq!(view.model.input, None);
}

/// The faults this catches: a hash or an address judged or changed by the
/// view (the plugin reads what was typed); a read asked for by anything
/// but its key; a refusal not said in the plugin's words.
#[test]
fn h_names_a_deposit_r_reads_and_n_and_e_name_her_nodes_each_as_typed() {
    let mut view = deposit_screen("moves.none.answer");
    // h: the hash, as typed.
    assert_eq!(view.key("h"), vec![]);
    assert!(
        view.text().contains("The deposit's transaction hash (0x…)"),
        "{}",
        view.text()
    );
    view.keys("0xAb12");
    assert_eq!(
        view.key("Enter"),
        vec![Ask::DepositAdd {
            hash: "0xAb12".to_string()
        }]
    );
    assert_eq!(view.model.message, "Reading Ethereum…");
    // (The plugin refuses what is no hash, in its words.)
    view.model.heard(
        Ask::DepositAdd {
            hash: "0xAb12".to_string(),
        },
        Err(Refusal {
            kind: kind::PLUGIN.to_string(),
            text: "a transaction's hash is 64 hex digits".to_string(),
        }),
    );
    assert!(view.model.failed);
    assert!(
        view.model
            .message
            .contains("a transaction's hash is 64 hex digits"),
        "{}",
        view.model.message
    );
    // r: one read.
    assert_eq!(view.key("r"), vec![Ask::DepositRead]);
    view.model.heard(Ask::DepositRead, Ok(Heard::Done));
    assert_eq!(
        (view.model.message.as_str(), view.model.failed),
        ("", false)
    );
    // n and e: her nodes, as typed (and trimmed of the spaces around).
    assert_eq!(view.key("n"), vec![]);
    assert!(
        view.text()
            .contains("Your Ethereum node (https://…, empty for none)"),
        "{}",
        view.text()
    );
    view.keys(" https://node.example/rpc  ");
    let ask = Ask::ServersOwn {
        address: "https://node.example/rpc".to_string(),
    };
    assert_eq!(view.key("Enter"), vec![ask.clone()]);
    view.model.heard(ask, Ok(Heard::Done));
    assert_eq!(view.model.message, "Your Ethereum node is set.");
    assert_eq!(view.key("e"), vec![]);
    view.keys("  https://beacon.example ");
    let ask = Ask::BeaconsOwn {
        address: "https://beacon.example".to_string(),
    };
    assert_eq!(view.key("Enter"), vec![ask.clone()]);
    view.model.heard(ask, Ok(Heard::Done));
    assert_eq!(view.model.message, "Your beacon node is set.");
    // On another screen these keys are not these.
    view.key("3");
    for key in ["h", "r", "o", "x", "n", "e"] {
        let asks = view.key(key);
        assert!(
            !asks.iter().any(|ask| matches!(
                ask,
                Ask::DepositAdd { .. }
                    | Ask::DepositRead
                    | Ask::DepositBring { .. }
                    | Ask::DepositForget { .. }
                    | Ask::ServersOwn { .. }
                    | Ask::BeaconsOwn { .. }
            )),
            "{key}: {asks:?}"
        );
        view.key("Esc");
    }
}

/// The faults this catches: the deposits pushing the coins, or the keys,
/// off a small terminal; a deposit that is not drawn and not said to be.
#[test]
fn in_a_small_terminal_the_newest_deposit_is_drawn_whole_and_the_rest_are_counted() {
    // Two on the list (what is no deposit, and the credited one).
    let mut view = deposit_screen("moves.nothing.answer");
    let hashes: Vec<String> = view
        .model
        .moves
        .as_ref()
        .unwrap()
        .deposits
        .iter()
        .map(|d| d.hash.clone())
        .collect();
    assert_eq!(hashes.len(), 2);
    // Room for both.
    (view.model.cols, view.model.rows) = (120, 50);
    let text = view.text();
    assert!(
        text.contains(&format!("0x{}", &hashes[0][..8]))
            && text.contains(&format!("0x{}", &hashes[1][..8])),
        "{text}"
    );
    assert!(text.contains("nothing to bring over"), "{text}");
    assert!(!text.contains("more, not drawn"), "{text}");
    fits(&view);
    // 24 lines: the newest whole, the other counted; the coins and every
    // key are still there.
    (view.model.cols, view.model.rows) = (120, 24);
    let text = view.text();
    assert!(text.contains(&format!("0x{}", &hashes[0][..8])), "{text}");
    assert!(!text.contains(&format!("0x{}", &hashes[1][..8])), "{text}");
    assert!(
        text.contains("… and 1 more, not drawn: a taller window shows them"),
        "{text}"
    );
    let hits = view.hits();
    for key in ["d", "b", "h", "r", "o", "x", "n", "e"] {
        assert!(hits.iter().any(|hit| hit == key), "{key}: {hits:?}");
    }
    assert!(hits.iter().any(|hit| hit.starts_with("coin:")), "{hits:?}");
    // (`x` asks which of the two, and the one that is not drawn can be
    // named.)
    assert_ne!(hashes[0][..6], hashes[1][..6]);
    assert_eq!(view.key("x"), vec![]);
    view.keys(&hashes[1][..6]);
    assert_eq!(
        view.key("Enter"),
        vec![Ask::DepositForget {
            hash: hashes[1].clone()
        }]
    );
}

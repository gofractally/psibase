//! THE WALK: a person trades on the chain through the exchange's terminal
//! view, key by key, with no browser.
//!
//! What runs: the terminal view's own model (`ex_cli_view::model`: the
//! keys, the forms, the lines it draws), its prepared queries opened on
//! the exchange's real client plugin, and the plugin over the played host
//! of [`rig`] — whose chain is the tester's, with the real `tokens`, `ex`,
//! `ex+1` and `ex+2`. Every transaction the plugin builds is pushed to that
//! chain as the person's own; every event the plugin folds is the chain's,
//! and the mock is kept beside it only as the second opinion it is in the
//! other join tests.
//!
//! WHERE IT STOPS (this tree has a tester and no node, no supervisor and
//! no clpsi):
//! - the two modules the package carries are not what runs here: the same
//!   crates are linked into the test;
//! - the wallet's plugin is PLAYED (`played::wallet_answer`): it answers
//!   the exchange's `request_payment` as the wallet's rules W1 and W3 say
//!   and adds the person's own `tokens.transfer` to the exchange's
//!   transaction, which the REAL token service then does. The wallet's own
//!   question to the person, its plugin's code and the supervisor's
//!   consent for a call between two apps' plugins are not walked;
//! - signing: the tester pushes the person's transaction unsigned. What
//!   the terminal's own gate does with a transaction no view's call
//!   accounts for is kept by the rig as clpsi has it (`rig.rs`, "THE
//!   TERMINAL'S OWN GATE"): one sent under a permission is pushed, a plain
//!   one is not.
//! - the second account (the taker) has no view: its actions are pushed as
//!   its own transactions.

use super::super::bench::acct;
use super::played::{take, Step};
use super::rig::Rig;
use super::*;
use ex_cli_view::model::{lines, Ask, Model, Screen, Slot};
use ex_client_plugin::api::state;
use psibase::*;
use serde_json::{json, Value};

/// The terminal view open on the rig's plugin (as cli-view/tests/screen.rs
/// opens it on the mock's host).
pub struct Open {
    pub rig: Rig,
    pub model: Model,
    watches: Vec<(Slot, Vec<u8>, u64)>,
    /// How many intents the view asked of its plugin.
    pub asked: usize,
}

impl Open {
    pub fn over(mut rig: Rig, user: &str) -> Open {
        rig.sign_in(user);
        let mut open = Open {
            rig,
            model: Model::default(),
            watches: Vec::new(),
            asked: 0,
        };
        open.model.signed_in(user);
        open.sync();
        open
    }

    /// What the terminal does after every key and every answer: the queries
    /// the screen needs are opened, the others withdrawn, the answers drawn.
    pub fn sync(&mut self) {
        for _ in 0..20 {
            let wanted = self.model.wanted();
            let mut moved = false;
            let (keep, gone): (Vec<_>, Vec<_>) = std::mem::take(&mut self.watches)
                .into_iter()
                .partition(|(slot, request, _)| {
                    wanted.iter().any(|(s, r)| s == slot && r == request)
                });
            self.watches = keep;
            for (_, _, id) in gone {
                self.rig.unwatch(id);
                moved = true;
            }
            for (slot, request) in wanted {
                if !self.watches.iter().any(|(s, _, _)| *s == slot) {
                    let id = self.rig.watch(request.clone());
                    self.watches.push((slot, request, id));
                    moved = true;
                }
            }
            for (slot, _, id) in self.watches.clone() {
                for item in self.rig.watched(id) {
                    self.model.item(slot, Ok(item));
                    moved = true;
                }
            }
            if !moved {
                return;
            }
        }
        panic!("the view never came to rest");
    }

    /// Every ask there is: none of them reads.
    fn run(&mut self, asks: Vec<Ask>) {
        for ask in asks {
            self.asked += 1;
            let receipt = match ask {
                Ask::PlaceLimit(order) => self.rig.intent("place_limit", psio::to_pssz(&(order,))),
                Ask::Take {
                    market,
                    side,
                    amount,
                    worst_price,
                    at_least,
                } => self.rig.intent(
                    "take",
                    psio::to_pssz(&(market, side, amount, worst_price, at_least)),
                ),
                Ask::Cancel(order) => self.rig.intent("cancel", psio::to_pssz(&(order,))),
                Ask::CancelAll(market) => self.rig.intent("cancel_all", psio::to_pssz(&(market,))),
                Ask::SetExpiry {
                    order,
                    expires,
                    auto,
                } => self
                    .rig
                    .intent("set_expiry", psio::to_pssz(&(order, expires, auto))),
                Ask::Claim(order) => self.rig.intent("claim", psio::to_pssz(&(order,))),
                Ask::Deposit { token, amount } => self.rig.intent(
                    "deposit",
                    psio::to_pssz(&(token, amount, "SPOT".to_string(), None::<u32>, false)),
                ),
                Ask::Withdraw { token, amount } => {
                    self.rig.intent("withdraw", psio::to_pssz(&(token, amount)))
                }
                Ask::EnterPool {
                    market,
                    base,
                    quote,
                    at_least,
                } => self.rig.intent(
                    "enter_pool",
                    psio::to_pssz(&(market, base, quote, at_least)),
                ),
                Ask::ExitPool { market, shares } => self
                    .rig
                    .intent("exit_pool", psio::to_pssz(&(market, shares, 0u64, 0u64))),
                Ask::Refresh => {
                    self.rig.view("refresh", psio::to_pssz(&())).unwrap();
                    continue;
                }
                Ask::Leave => continue,
            };
            self.model.heard(Ok(receipt));
        }
    }

    pub fn press(&mut self, key: &str) -> &mut Open {
        // (As the terminal's module does: the device's clock with the key.)
        self.model.now = (psibase_client_plugin::now_ms() / 1000) as u32;
        let asks = self.model.press(key);
        self.sync();
        self.run(asks);
        self.sync();
        self
    }

    pub fn keys(&mut self, keys: &str) -> &mut Open {
        for key in keys.split(' ') {
            self.press(key);
        }
        self
    }

    pub fn typed(&mut self, text: &str) -> &mut Open {
        for c in text.chars() {
            self.press(&c.to_string());
        }
        self
    }

    /// The chain makes a block `seconds` later; the plugin hears its
    /// events; the view is handed what changed. No key is pressed.
    pub fn block_after(&mut self, seconds: u32) -> &mut Open {
        self.rig.roll_after(seconds);
        self.sync();
        self
    }

    pub fn block(&mut self) -> &mut Open {
        self.block_after(1)
    }

    pub fn text(&self) -> String {
        lines(&self.model).join("\n")
    }

    pub fn line(&self, with: &str) -> String {
        lines(&self.model)
            .into_iter()
            .find(|l| l.contains(with))
            .unwrap_or_else(|| panic!("no line says {with:?}:\n{}", self.text()))
    }

    /// The methods of the transactions the plugin had applied since last asked, one list a transaction.
    pub fn sent(&mut self) -> Vec<Vec<String>> {
        std::mem::take(&mut self.rig.applied)
            .iter()
            .map(|steps| {
                steps
                    .iter()
                    .map(|s| match s {
                        Step::Ex(method, _) => method.clone(),
                        Step::Pay { .. } => "pay".to_string(),
                    })
                    .collect()
            })
            .collect()
    }
}

pub fn cells(line: &str) -> Vec<&str> {
    line.split_whitespace().collect()
}

/// The real query service's public root, asked by nobody.
fn public(rig: &mut Rig, selection: &str) -> Value {
    let body = rig.ask(None, &format!("{{ public {{ {selection} }} }}"));
    let v: Value = serde_json::from_str(&body).unwrap();
    assert!(v.get("errors").is_none(), "{selection}: {body}");
    v["data"]["public"].clone()
}

/// Nothing was read of the node and nothing subscribed to since last asked.
fn quiet(open: &mut Open, when: &str) {
    let (reads, subscribed) = (open.rig.reads_taken(), open.rig.subscribed_taken());
    assert!(
        reads.is_empty() && subscribed.is_empty(),
        "{when}: read {reads:?}, subscribed {subscribed:?}"
    );
}

#[psibase::test_case(packages("Tokens", "Ex"))]
fn a_person_trades_on_the_chain_through_the_terminal_view(chain: Chain) -> Result<(), Error> {
    let mut rig = Rig::new(chain);
    rig.person(ALICE);
    rig.person(BOB);
    // Two tokens, made in the token service by their issuer (a token is made in the wallet, not here).
    let (base, quote) = (rig.token(4), rig.token(2));
    for person in [ALICE, BOB] {
        rig.give(person, base, 5_000_0000);
        rig.give(person, quote, 900_000_00);
    }
    // The second account puts its tokens in the exchange with its own two actions.
    rig.deposit(BOB, base, 1_000_0000);
    rig.deposit(BOB, quote, 300_000_00);

    // ---- the view opens: no market, and nothing of the person's in the exchange
    let mut open = Open::over(rig, ALICE);
    assert!(
        open.text()
            .starts_with("Exchange   [Markets]  Orders   Balances   History "),
        "{}",
        open.text()
    );
    assert!(open.model.markets_known && open.model.markets.is_empty());
    open.press("3");
    assert!(
        open.model.mine_known && open.model.balances.is_empty(),
        "a token no market has is on no screen of the terminal: {}",
        open.text()
    );

    // ---- the first deposit and the market. No screen of the terminal names a token no market has, and none
    // makes a market (the page has both in one dialog): the two are asked of the plugin as that dialog asks.
    // THE DEPOSIT IS THE WALLET'S: the exchange's plugin asks the wallet's for a payment into the person's row
    // here and sends `open` and that payment as ONE transaction of the person's.
    for (token, amount) in [(base, 2_000_0000u64), (quote, 400_000_00u64)] {
        let receipt = open.rig.intent(
            "deposit",
            psio::to_pssz(&(token, amount, "SPOT".to_string(), None::<u32>, false)),
        );
        assert_eq!(receipt.state, state::APPLIED, "{receipt:?}");
    }
    let receipt = open.rig.intent(
        "create_market",
        psio::to_pssz(&(base, quote, 1_000_0000u64, 200_000_00u64, 3000u32)),
    );
    assert_eq!(receipt.state, state::APPLIED, "{receipt:?}");
    assert_eq!(
        open.sent(),
        [
            vec!["open", "pay"],
            vec!["open", "pay"],
            vec!["createMarket"]
        ]
    );
    let asked: Vec<(u32, String, String)> = open
        .rig
        .wallet
        .payments
        .iter()
        .map(|p| (p.token, p.amount.clone(), p.memo.clone()))
        .collect();
    assert_eq!(
        asked,
        [
            (base, "2000.0000".to_string(), "deposit".to_string()),
            (quote, "400000.00".to_string(), "deposit".to_string())
        ],
        "what the wallet was asked for"
    );
    open.block();
    // The market's two tokens and its pool's shares, by the chain's events: what is in the exchange, what is in the wallet.
    let rows: Vec<Vec<String>> = lines(&open.model)
        .iter()
        .filter(|l| l.contains(".#"))
        .map(|l| {
            cells(l.trim_start_matches('›'))
                .into_iter()
                .map(String::from)
                .collect()
        })
        .collect();
    // (The pool's shares are called by their pool, the market's two tokens and "Pool": two words of the row.)
    assert_eq!(
        rows,
        vec![
            vec!["mint1.#1", "1,000", "0", "0", "3,000"],
            vec!["mint1.#2", "200,000", "0", "0", "500,000"],
            vec!["mint1.#1/mint1.#2", "Pool", "1,000", "0", "0", "0"]
        ],
        "{}",
        open.text()
    );
    // The load was its subscription: the node was not read beside it.
    assert_eq!(open.rig.reads_taken(), Vec::<String>::new());
    open.rig.subscribed_taken();

    // ---- a deposit by keys, through the wallet again
    open.press("d");
    assert!(
        open.text().contains("Deposit mint1.#1")
            && open.line("In wallet").contains("3,000 mint1.#1"),
        "{}",
        open.text()
    );
    open.typed("250.5").press("Enter");
    assert_eq!(
        (open.model.screen, open.model.message.as_str()),
        (Screen::Balances, "Deposited")
    );
    assert_eq!(open.sent(), [["open", "pay"]]);
    open.block();
    assert_eq!(
        cells(&open.line("mint1.#1 ")),
        ["›", "mint1.#1", "1,250.5", "0", "0", "2,749.5"]
    );
    let alice = acct(ALICE);
    assert_eq!(
        (open.rig.b.spot(alice, base), open.rig.b.wallet(alice, base)),
        (1_250_5000, 2_749_5000),
        "the token service's own rows"
    );
    quiet(&mut open, "a deposit");

    // ---- the market, and a sell order that rests
    open.keys("1 Enter");
    assert_eq!(open.model.screen, Screen::Market);
    for words in [
        "mint1.#1/mint1.#2",
        "Order book",
        "No orders",
        "No trades yet",
    ] {
        assert!(open.text().contains(words), "{words}\n{}", open.text());
    }
    open.press("s").typed("4").press("Tab").typed("205");
    assert_eq!(cells(&open.line("Rests at")), ["Rests", "at", "205.078125"]);
    assert!(
        open.line("Available").contains("1,250.5 mint1.#1")
            && open.line("You get").contains("820.31 mint1.#2"),
        "{}",
        open.text()
    );
    open.press("Enter");
    assert_eq!(open.model.message, "Order placed");
    assert_eq!(open.sent(), [["placeLimit"]]);
    open.press("Esc").block();
    let sellers = lines(&open.model)
        .iter()
        .position(|l| l.trim() == "Sellers")
        .unwrap();
    assert_eq!(
        cells(&lines(&open.model)[sellers + 1]),
        ["205.08", "4", "mint1.#1"]
    );
    // The page's candles of the market, open on the same plugin beside the terminal's screen.
    let candles = open.rig.open(
        include_str!("../../../ui/src/queries/candles.graphql"),
        r#"{"market":1,"interval":60,"last":5}"#,
    );
    assert_eq!(open.rig.latest(&candles)["data"]["candles"], json!([]));
    // (What a market shown for the first time is loaded with: the ONE subscription, opened anew with the
    // market's part beside the others; and the candles the page asked for, read once.)
    let reads = open.rig.reads_taken();
    assert!(
        reads.len() == 1 && reads[0].contains("candles("),
        "{reads:?}"
    );
    let subscribed = open.rig.subscribed_taken();
    assert!(
        subscribed.last().is_some_and(|text| [
            "base: public {",
            "m1: public {",
            "mine: me(user: \"alice1\") {"
        ]
        .iter()
        .all(|part| text.contains(part))),
        "the one subscription names every part in use: {subscribed:?}"
    );
    open.rig.subscribed_taken();

    // ---- THE SECOND ACCOUNT BUYS THROUGH IT, AND THE PERSON PRESSES NOTHING
    open.rig.act(BOB, &take(1, 0, 14_0000, 1_000, 1)).unwrap();
    open.sync();
    let (remaining, by_shares) = open.rig.mock.model.order_figures(1).expect("alice's order");
    // TO COLLECT IS WHAT A CLAIM PAYS (shown = paid). Her order is ALONE in its generation, so a claim pays
    // ALL the generation is due (point 6, 3): the whole of what the buyer paid for the fill, which was
    // rounded up to an atom. The figure by her shares rounds that atom away, and is not what is shown.
    let claimable = open
        .rig
        .mock
        .model
        .order_pays(1)
        .expect("what a claim pays");
    assert!(
        remaining > 0 && remaining < 4_0000 && claimable > 0,
        "the buy took the pool to the order's price and a part of the order"
    );
    assert_eq!(by_shares, Some(claimable - 1), "the case: an atom apart");
    // The tape, the last price, the day and the book:
    assert_eq!(
        cells(&open.line("Price ")),
        [
            "Price", "205.08", "mint1.#2", "High", "205.08", "Low", "205.08", "Volume", "14",
            "mint1.#1"
        ]
    );
    assert_eq!(cells(&open.line("  Buy "))[1..], ["Buy", "205.08", "14"]);
    assert_eq!(
        cells(&lines(&open.model)[sellers + 1]),
        ["205.08", &model_amount(remaining, 4), "mint1.#1"]
    );
    // her order and her balances:
    let order = open.model.orders[0].clone();
    assert_eq!((order.remaining, order.claimable), (remaining, claimable));
    let held = |open: &Open, token: u32| {
        open.model
            .balances
            .iter()
            .find(|b| b.token.id == token)
            .map(|b| (b.spot, b.in_orders, b.claimable))
            .unwrap()
    };
    assert_eq!(
        (held(&open, base), held(&open, quote)),
        ((1_246_5000, remaining, 0), (200_000_00, 0, claimable))
    );
    // the candle:
    let candle = open.rig.latest(&candles)["data"]["candles"].clone();
    let traded = open.rig.mock.model.markets[&1].clone();
    assert_eq!(candle.as_array().map(Vec::len), Some(1), "{candle}");
    assert_eq!(
        (
            candle[0]["base"].as_u64(),
            candle[0]["close"]["m"].as_u64(),
            candle[0]["close"]["x"].as_i64()
        ),
        (
            Some(14_0000),
            traded.last.map(|p| p.m as u64),
            traded.last.map(|p| p.x as i64)
        ),
        "{candle}"
    );
    // ALL OF IT BY THE CHAIN'S EVENTS: the node was not read and nothing was subscribed to again.
    quiet(&mut open, "another's trade");
    // The list of markets too, and the orders tab: what the plugin holds, shown.
    open.press("Esc");
    assert_eq!(
        cells(&open.line("mint1.#1/mint1.#2"))[..3],
        ["›", "mint1.#1/mint1.#2", "205.08"]
    );
    open.press("2");
    assert_eq!(
        cells(&open.line("Sell")),
        [
            "›",
            "mint1.#1/mint1.#2",
            "Sell",
            "205.08",
            &model_amount(remaining, 4),
            "mint1.#1",
            &model_amount(claimable, 2),
            "mint1.#2",
            "—"
        ]
    );

    // ---- collect what it earned, cancel what is left
    // What is collected is what the row said: all her generation is due.
    let due: u64 = open
        .rig
        .mock
        .model
        .levels
        .values()
        .flat_map(|l| l.gens.values())
        .map(|g| g.due)
        .sum();
    assert_eq!(due, claimable);
    open.press("l");
    assert_eq!(open.model.message, "Collected");
    open.block().press("c");
    assert_eq!(open.model.message, "Order cancelled");
    assert_eq!(open.sent(), [["claim"], ["cancel"]]);
    open.block();
    assert!(open.text().contains("No open orders"), "{}", open.text());
    assert_eq!(
        (held(&open, base), held(&open, quote)),
        ((1_246_5000 + remaining, 0, 0), (200_000_00 + due, 0, 0))
    );
    assert_eq!(
        (open.rig.b.spot(alice, base), open.rig.b.spot(alice, quote)),
        (1_246_5000 + remaining, 200_000_00 + due),
        "the token service's own rows"
    );

    // ---- the pool: in with the shares the preview says, out by shares
    open.keys("1 Enter p");
    assert_eq!(open.model.screen, Screen::Pool);
    let m = open.rig.mock.model.markets[&1].clone();
    assert_eq!(
        open.line("Pool size").trim(),
        format!(
            "Pool size    {} mint1.#1 + {} mint1.#2",
            model_amount(m.x + m.fx, 4),
            model_amount(m.y + m.fy, 2)
        ),
        "the pool's reserves with the fees it holds"
    );
    assert_eq!(
        cells(&open.line("Your shares")),
        ["Your", "shares", "10,000,000"]
    );
    open.press("e").typed("10").press("Tab").typed("2000");
    let preview = open
        .model
        .pool
        .entered
        .clone()
        .expect("the plugin's preview");
    open.press("Enter");
    assert_eq!(open.model.message, "Entered");
    open.block();
    let shares = |open: &Open| {
        open.rig
            .mock
            .model
            .ledger
            .balance(&model::Address::spot(ALICE), 3)
    };
    assert_eq!(
        shares(&open),
        10_000_000 + preview.shares,
        "what the preview said is what the service gave"
    );
    assert_eq!(
        open.rig.b.spot(alice, 3),
        shares(&open),
        "the token service's own row of the pool's shares"
    );
    open.press("x").typed("1000").press("Enter");
    assert_eq!(open.model.message, "Exited");
    assert_eq!(open.sent(), [["enterPool"], ["exitPool"]]);
    open.block();
    assert_eq!(
        open.rig.b.spot(alice, 3),
        10_000_000 + preview.shares - 1000
    );
    assert_eq!(
        cells(&open.line("Your shares"))[2],
        model_amount(10_000_000 + preview.shares - 1000, 0)
    );
    quiet(&mut open, "collecting, cancelling, the pool");

    // ---- a market order of her own: a trade she makes as the taker.
    open.keys("Esc s t").typed("1").press("Tab").typed("1");
    open.press("Enter");
    assert_eq!(open.model.message, "Order placed", "{}", open.text());
    assert_eq!(open.sent(), [["take"]]);
    open.block();
    quiet(
        &mut open,
        "her market order, while no view shows the history",
    );

    // ---- history. HER TRADES are the exchange's own lines of her (`me.history`): read as of the block of her
    // last action, and shown as the chain says them. HER DEPOSITS, HER PAYOUTS AND HER POOL'S LINES are her
    // transfers with the exchange, as the wallet says them: one page of her own history, asked of the wallet
    // once (`Rig::with_of`: read from the real token service by the wallet's own query), and no read of the
    // exchange's query service for them. (The history's walk over pages is tested on the mock only:
    // client-plugin/tests.)
    open.rig.wallet.with_opened.clear();
    open.keys("Esc Esc 4");
    open.block();
    let reads = open.rig.reads_taken();
    assert!(
        reads.len() == 1 && reads[0].contains("history(last: 100)"),
        "{reads:?}"
    );
    assert_eq!(
        open.rig.wallet.with_opened,
        [None],
        "her newest transfers, asked of the wallet once: they are all she has"
    );
    // Her lines as the chain's own service says them, and the mock the same.
    let (said, _) = open.rig.both(
        "her lines",
        Some(ALICE),
        &format!("query {{ me(user: \"{ALICE}\") {{ history(last: 20) {{ n kind time side base quote baseToken quoteToken }} }} }}"),
    );
    assert!(
        open.rig.differences.is_empty(),
        "her lines, the service's and the mock's: {:#?}",
        open.rig.differences
    );
    let said: Value = serde_json::from_str(&said).unwrap();
    let said = said["data"]["me"]["history"]
        .as_array()
        .unwrap_or_else(|| panic!("{said}"))
        .clone();
    let number = |v: &Value| -> u64 {
        v.as_u64()
            .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
            .unwrap_or_else(|| panic!("a number: {v}"))
    };
    // THE EXCHANGE'S OWN LINES OF HER, by kind: (the time; what the line gave her: a buy the base, a sell the
    // quote, a payout what was paid; a pool entered or left: what was pooled of the base and of the quote).
    let of = |kind: &str| -> Vec<&Value> { said.iter().filter(|l| l["kind"] == kind).collect() };
    let gave = |l: &Value| {
        let (base, quote) = (number(&l["base"]), number(&l["quote"]));
        let of_base = match l["kind"] == "TOOK" {
            true => l["side"] == "BUY",
            false => base != 0,
        };
        (
            number(&l["time"]) as u32,
            number(&l[if of_base { "baseToken" } else { "quoteToken" }]),
            if of_base { base } else { quote },
        )
    };
    let pooled = |l: &Value| {
        let part = |v: &Value| Some(number(v)).filter(|atoms| *atoms != 0);
        (
            number(&l["time"]) as u32,
            part(&l["base"]),
            part(&l["quote"]),
        )
    };
    assert_eq!(
        said.len(),
        of("TOOK").len() + of("PAID").len() + of("ENTERED").len() + of("EXITED").len(),
        "a line of another kind: {said:?}"
    );
    assert!(
        !of("TOOK").is_empty() && !of("PAID").is_empty(),
        "she traded and was paid out above: {said:?}"
    );
    // (She made the market, which is its pool's first entry, entered the pool and left it.)
    assert_eq!(
        (of("ENTERED").len(), of("EXITED").len()),
        (2, 1),
        "{said:?}"
    );
    assert!(open.model.history_known);
    let shown = |what: &str| -> Vec<&ex_cli_view::model::HistoryRow> {
        open.model
            .history
            .iter()
            .filter(|e| e.what == what)
            .collect()
    };
    let moved = |e: &&ex_cli_view::model::HistoryRow| (e.time, e.token as u64, e.amount);
    // HER TRADES: the view holds them as the chain's own lines say them.
    assert_eq!(
        shown("FILL").iter().map(moved).collect::<Vec<_>>(),
        of("TOOK").into_iter().map(gave).collect::<Vec<_>>(),
        "the view holds her trades as the chain says them"
    );
    // HER PAYOUTS AND HER POOL'S LINES, read from her transfers: each says what the exchange's own line of the
    // same action says (the exchange still writes one; the view shows the transfer's alone, once).
    assert_eq!(
        shown("PAYOUT").iter().map(moved).collect::<Vec<_>>(),
        of("PAID").into_iter().map(gave).collect::<Vec<_>>(),
        "a payout is the transfer of what the exchange's line says was paid"
    );
    for (what, kind) in [("ENTER", "ENTERED"), ("EXIT", "EXITED")] {
        assert_eq!(
            shown(what)
                .iter()
                .map(|e| (e.time, e.base, e.quote))
                .collect::<Vec<_>>(),
            of(kind).into_iter().map(pooled).collect::<Vec<_>>(),
            "{what}: the shares' transfer says what was pooled as the exchange's line says it"
        );
    }
    // HER DEPOSITS, which no line of the exchange's says: every transfer into her exchange balance that the
    // exchange put no data on, as the mock's token service logged the same plays (newest first).
    let deposited: Vec<(u32, u64, u64)> = open
        .rig
        .mock
        .tokens
        .log
        .iter()
        .rev()
        .filter(|r| {
            r.to == model::Address::spot(ALICE)
                && r.from != model::Address::spot(ALICE)
                && r.data.is_empty()
        })
        .map(|r| (r.time(), r.token as u64, r.amount))
        .collect();
    assert!(deposited.len() >= 3, "her deposits above: {deposited:?}");
    assert_eq!(
        shown("DEPOSIT").iter().map(moved).collect::<Vec<_>>(),
        deposited,
        "the view holds her deposits as the token service recorded them"
    );
    assert_eq!(
        open.model.history.len(),
        said.len() + deposited.len(),
        "and no line besides: {:?}",
        open.model.history
    );
    let kinds: Vec<&str> = open.model.history.iter().map(|e| e.what.as_str()).collect();
    let text = lines(&open.model);
    assert_eq!(
        text.iter()
            .filter(|l| l.contains("Bought") || l.contains("Sold"))
            .count(),
        kinds.iter().filter(|k| **k == "FILL").count(),
        "{}",
        open.text()
    );
    assert_eq!(
        (
            text.iter().filter(|l| l.contains("Enter pool")).count(),
            text.iter().filter(|l| l.contains("Exit pool")).count()
        ),
        (2, 1),
        "{}",
        open.text()
    );
    assert!(!open.text().contains("No history yet"), "{}", open.text());
    assert!(
        open.model
            .unread
            .iter()
            .all(|(screen, _)| *screen != Screen::History),
        "{:?}",
        open.model.unread
    );

    // ---- the end: every record the exchange handed its index was indexed, and both sides hold the same.
    let indexed = public(&mut open.rig, "indexed(market: 1) { handed done }")["indexed"].clone();
    assert!(
        indexed["handed"].as_u64().is_some_and(|n| n > 0) && indexed["handed"] == indexed["done"],
        "{indexed}"
    );
    // (A read of the token service is a transaction of the tester's: the same one twice needs a new block.)
    open.block();
    for person in [ALICE, BOB] {
        for token in [base, quote, 3] {
            let ledger = &open.rig.mock.model.ledger;
            let model = (
                ledger.balance(&model::Address::wallet(person), token),
                ledger.balance(&model::Address::spot(person), token),
            );
            assert_eq!(
                (
                    open.rig.b.wallet(acct(person), token),
                    open.rig.b.spot(acct(person), token)
                ),
                model,
                "{person}'s token {token}: own balance, exchange balance"
            );
        }
    }
    open.rig.b.sound();
    Ok(())
}

/// THE PERMISSION IN ADVANCE, ON THE CHAIN: an order given a time in the
/// terminal's own form is cancelled at that time by the plugin, as the
/// person's own transaction on the real service, with no key pressed.
#[psibase::test_case(packages("Tokens", "Ex"))]
fn an_order_given_a_time_at_the_terminal_is_cancelled_on_the_chain_at_that_time_with_no_key(
    chain: Chain,
) -> Result<(), Error> {
    let mut rig = Rig::new(chain);
    rig.person(ALICE);
    let (base, quote) = (rig.token(4), rig.token(2));
    rig.give(ALICE, base, 5_000_0000);
    rig.give(ALICE, quote, 900_000_00);
    let mut open = Open::over(rig, ALICE);
    for (token, amount) in [(base, 2_000_0000u64), (quote, 400_000_00u64)] {
        assert_eq!(
            open.rig
                .intent(
                    "deposit",
                    psio::to_pssz(&(token, amount, "SPOT".to_string(), None::<u32>, false))
                )
                .state,
            state::APPLIED
        );
    }
    assert_eq!(
        open.rig
            .intent(
                "create_market",
                psio::to_pssz(&(base, quote, 1_000_0000u64, 200_000_00u64, 3000u32))
            )
            .state,
        state::APPLIED
    );
    open.block();
    open.sent();
    let alice = acct(ALICE);
    let before = open.rig.b.spot(alice, base);

    // ---- by keys: a sell of 4 at 260, to end in 1 hour. Sending the form IS the permission.
    open.keys("1 Enter s")
        .typed("4")
        .press("Tab")
        .typed("260")
        .press("e");
    let at = open.model.now + 3_600;
    let stamp = ex_cli_view::model::short_stamp(at);
    assert_eq!(
        open.line("cancels at").trim(),
        format!("cancels at {stamp} while this app is open on one of your devices")
    );
    open.press("Enter");
    assert_eq!(open.model.message, "Order placed");
    assert_eq!(open.sent(), [["placeLimit"]]);
    open.block().keys("Esc Esc 2");
    let rows = lines(&open.model);
    let row = rows.iter().position(|l| l.contains("Sell")).unwrap();
    assert!(
        rows[row].ends_with(&format!("cancels at {stamp}"))
            && rows[row + 1].trim() == "while this app is open on one of your devices",
        "{}",
        open.text()
    );
    assert_eq!(
        open.rig.b.spot(alice, base),
        before - 4_0000,
        "the token service's own row: the order holds 4"
    );
    // ONE sleep was asked of the host, toward that time; nothing left under a permission yet.
    assert_eq!(open.rig.slept.len(), 1, "{:?}", open.rig.slept);
    assert!(open.rig.under.is_empty() && open.rig.unsent.is_empty());
    open.rig.reads_taken();
    open.rig.subscribed_taken();

    // ---- a block a second before the time: nothing.
    let asked = open.asked;
    let now = (psibase_client_plugin::now_ms() / 1000) as u32;
    open.block_after(at - now - 1);
    assert!(
        open.sent().is_empty() && open.rig.under.is_empty(),
        "not before its time"
    );
    // ---- THE TIME PASSES. NO KEY IS PRESSED: the view asks its plugin for nothing, and the ONE cancel is on the chain.
    open.block_after(2);
    assert_eq!(
        open.sent(),
        [["cancel"]],
        "refused: {:?}, not sent: {:?}",
        open.rig.refused,
        open.rig.unsent
    );
    assert_eq!(open.asked, asked, "the view asked for nothing");
    // It left under the person's permission, in words the terminal shows; a plain transaction nobody asked for is not signed there.
    assert_eq!(
        (open.rig.under.clone(), open.rig.unsent.len()),
        (vec!["cancel order 1 at the time you set".to_string()], 0)
    );
    open.block();
    assert!(open.text().contains("No open orders"), "{}", open.text());
    assert_eq!(
        open.rig.b.spot(alice, base),
        before,
        "the token service's own row: the 4 are back"
    );
    assert!(
        open.rig.mock.model.order_figures(1).is_none(),
        "and the order is gone"
    );
    // The wait read nothing and subscribed to nothing. It was the host's minutes, one sleep after another (a host
    // answers a sleep after a minute at the most); with no time ahead nothing is waited for, and nothing is sent again.
    quiet(&mut open, "the cancel at its time");
    let slept = open.rig.slept.len();
    assert!((59..=62).contains(&slept), "an hour: {slept}");
    open.block_after(3_600);
    open.block();
    assert!(open.sent().is_empty() && open.rig.refused.is_empty());
    assert_eq!(
        open.rig.slept.len(),
        slept,
        "{:?}",
        &open.rig.slept[slept..]
    );

    // ---- the permission withdrawn on the open order: the time passes, nothing is sent, the row asks.
    open.keys("1 Enter s")
        .typed("4")
        .press("Tab")
        .typed("260")
        .keys("e Enter");
    assert_eq!(open.sent(), [["placeLimit"]]);
    let at = open.model.now + 3_600;
    open.block().keys("Esc Esc 2").press("a");
    assert_eq!(open.model.message, "Asks at that time");
    assert!(
        open.line("Sell")
            .ends_with(&format!("asks at {}", ex_cli_view::model::short_stamp(at))),
        "{}",
        open.text()
    );
    open.block_after(3_700);
    open.block();
    assert!(
        open.line("Sell").ends_with("Expired: cancel?"),
        "{}",
        open.text()
    );
    assert!(
        open.sent().is_empty() && open.rig.under.len() == 1,
        "withdrawn: nothing was sent"
    );
    open.press("Enter");
    assert_eq!(open.model.message, "Order cancelled");
    assert_eq!(open.sent(), [["cancel"]]);
    open.block();
    assert!(open.text().contains("No open orders"));
    assert_eq!(open.rig.b.spot(alice, base), before);
    open.rig.b.sound();
    Ok(())
}

/// An amount as the terminal says it (its own function).
fn model_amount(atoms: u64, precision: u32) -> String {
    ex_cli_view::model::amount(atoms, precision, precision)
}

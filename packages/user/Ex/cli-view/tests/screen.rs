//! The exchange's view on a terminal, as text, key by key.
//!
//! WHAT THE VIEW SHOWS it is handed by the exchange's own plugin: the
//! view's prepared queries are opened on the real plugin, which runs here
//! over the plugin's played host (../client-plugin/tests/common: the mock
//! exchange driven by the model, its index, the mock token service and
//! wallet). So the bytes the view reads are the bytes the plugin writes,
//! and every read of the node is counted. WHAT THE VIEW ASKS ITS PLUGIN TO
//! DO goes to the plugin's own methods.

#[path = "../../client-plugin/tests/common/mod.rs"]
mod common;
use common::*;
use ex_cli_view::model::{self, lines, Ask, Model, Screen, Slot};
use ex_client_plugin::api::state;

struct Open {
    host: Host,
    model: Model,
    /// The live queries open: which, its request, its number at the host.
    watches: Vec<(Slot, Vec<u8>, u64)>,
    /// Every query ever opened, by slot.
    opened: Vec<Slot>,
    /// How many intents the view asked of its plugin.
    asked: usize,
    // (THE PLUGIN IS HANDED ITS ACTIONS' ANSWERS by the played host, as by the host this view is made for: a
    // receipt says what the action's own answer says became of it. `host.hands`: a host that hands none, where
    // the receipt of an action of two shapes says applied and no more.)
}

impl Open {
    /// alice's view over a chain with one market (1 000.0000 of token 1 against 200 000.00 of token 2: 200.00 each).
    fn new() -> Open {
        Open::over(Host::with_market(), "alice")
    }

    fn over(mut host: Host, user: &str) -> Open {
        if host.user != user {
            host.sign_in(user);
        }
        let mut open = Open {
            host,
            model: Model::default(),
            watches: Vec::new(),
            opened: Vec::new(),
            asked: 0,
        };
        open.model.signed_in(user);
        open.sync();
        open
    }

    /// What the terminal does after every key and every answer: the queries
    /// the screen needs are opened, the others withdrawn, the answers drawn.
    fn sync(&mut self) {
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
                self.host.unwatch(id);
                moved = true;
            }
            for (slot, request) in wanted {
                if !self.watches.iter().any(|(s, _, _)| *s == slot) {
                    let id = self.host.watch(request.clone());
                    self.watches.push((slot, request, id));
                    self.opened.push(slot);
                    moved = true;
                }
            }
            for (slot, _, id) in self.watches.clone() {
                for item in self.host.watched(id) {
                    self.model.item(slot, Ok(item));
                    // (As the terminal's module does with every answer: a press that waited for it goes now.)
                    let asks = self.model.due();
                    self.run(asks);
                    moved = true;
                }
            }
            if !moved {
                return;
            }
        }
        panic!("the view never came to rest");
    }

    /// An intent as `module.rs` hands it to the model: the receipt, or the failed call's kind and text as the
    /// model words them.
    fn intent(&mut self, method: &str, body: Vec<u8>) -> model::Heard {
        match self.host.view(method, body) {
            Ok(receipt) => Ok(psio::from_pssz(&receipt).unwrap()),
            Err(failure) => {
                let (kind, text) = failure.split_once(": ").unwrap_or(("", failure.as_str()));
                Err(model::failed(kind, text))
            }
        }
    }

    /// EVERY ASK THERE IS: none of them reads. (A read among the asks does not build here.)
    fn run(&mut self, asks: Vec<Ask>) {
        for ask in asks {
            self.asked += 1;
            let receipt = match ask {
                Ask::PlaceLimit(order) => self.intent("place_limit", psio::to_pssz(&(order,))),
                Ask::Take {
                    market,
                    side,
                    amount,
                    worst_price,
                    at_least,
                } => self.intent(
                    "take",
                    psio::to_pssz(&(market, side, amount, worst_price, at_least)),
                ),
                Ask::Cancel(order) => self.intent("cancel", psio::to_pssz(&(order,))),
                Ask::CancelAll(market) => self.intent("cancel_all", psio::to_pssz(&(market,))),
                Ask::Claim(order) => self.intent("claim", psio::to_pssz(&(order,))),
                Ask::PlaceStop(stop) => self.intent("place_stop", psio::to_pssz(&(stop,))),
                Ask::SendStop { id, .. } => self.intent("send_stop", psio::to_pssz(&(id,))),
                Ask::CancelStop(id) => self.intent("cancel_stop", psio::to_pssz(&(id,))),
                Ask::DismissStop(id) => self.intent("dismiss_stop", psio::to_pssz(&(id,))),
                // (THE ONE QUESTION: its answer is no receipt, as `module.rs` hands it to the model.)
                Ask::AllowAuto => {
                    let answer = match self.host.view("allow_auto", psio::to_pssz(&())) {
                        Ok(on) => Ok(psio::from_pssz(&on).unwrap()),
                        Err(failure) => {
                            let (kind, text) =
                                failure.split_once(": ").unwrap_or(("", failure.as_str()));
                            Err(model::failed(kind, text))
                        }
                    };
                    self.model.allowed(answer);
                    continue;
                }
                Ask::Deposit { token, amount } => self.intent(
                    "deposit",
                    psio::to_pssz(&(token, amount, "SPOT".to_string(), None::<u32>, false)),
                ),
                Ask::Withdraw { token, amount } => {
                    self.intent("withdraw", psio::to_pssz(&(token, amount)))
                }
                Ask::EnterPool {
                    market,
                    base,
                    quote,
                    at_least,
                } => self.intent(
                    "enter_pool",
                    psio::to_pssz(&(market, base, quote, at_least)),
                ),
                Ask::ExitPool { market, shares } => {
                    self.intent("exit_pool", psio::to_pssz(&(market, shares, 0u64, 0u64)))
                }
                Ask::Refresh => {
                    self.host.view("refresh", psio::to_pssz(&())).unwrap();
                    continue;
                }
                Ask::Leave => continue,
            };
            self.model.heard(receipt);
        }
    }

    fn press(&mut self, key: &str) -> &mut Open {
        // (As the terminal's module does: the device's clock with the key.)
        self.model.now = (psibase_client_plugin::now_ms() / 1000) as u32;
        let asks = self.model.press(key);
        self.sync();
        self.run(asks);
        self.sync();
        self
    }

    fn keys(&mut self, keys: &str) -> &mut Open {
        for key in keys.split(' ') {
            self.press(key);
        }
        self
    }

    fn typed(&mut self, text: &str) -> &mut Open {
        for c in text.chars() {
            self.press(&c.to_string());
        }
        self
    }

    /// The chain makes a block; the plugin hears its events; the view is handed what changed.
    fn block(&mut self) -> &mut Open {
        self.host.block();
        self.sync();
        self
    }

    fn text(&self) -> String {
        lines(&self.model).join("\n")
    }

    /// (A line the screen lacks is said at the test's own line that asked for it.)
    #[track_caller]
    fn line(&self, with: &str) -> String {
        match lines(&self.model).into_iter().find(|l| l.contains(with)) {
            Some(line) => line,
            None => panic!("no line says {with:?}:\n{}", self.text()),
        }
    }

    fn sent(&self) -> Vec<String> {
        self.host
            .applied
            .iter()
            .flatten()
            .map(|s| match s {
                Step::Ex(method, _) => method.clone(),
                Step::Pay { .. } => "pay".to_string(),
            })
            .collect()
    }
}

fn cells(line: &str) -> Vec<&str> {
    line.split_whitespace().collect()
}

/// The page's `baseFloor` (ui/src/lib/price.ts): `quote` atoms at the grid price `m * 2^x`, in base atoms,
/// rounded down. What a bid's row holds is quote; both views say it in the base.
fn base_floor(quote: u64, (m, x): (u32, i32)) -> u64 {
    let (quote, m) = (quote as u128, m as u128);
    let base = if x >= 0 {
        quote / (m << x)
    } else {
        (quote << -x) / m
    };
    base as u64
}

#[test]
fn the_markets_and_one_market_with_its_book_its_tape_and_its_last_price_follow_the_chain_by_themselves(
) {
    let mut open = Open::new();
    let text = open.text();
    assert!(
        text.starts_with("Exchange   [Markets]  Orders   Balances   History "),
        "{text}"
    );
    // The pool's price until there is a trade: 200 000.00 / 1 000.0000.
    assert_eq!(
        cells(&open.line("issuer.#1/issuer.#2")),
        ["›", "issuer.#1/issuer.#2", "200.00", "—", "—"]
    );
    open.press("Enter");
    assert_eq!(open.model.screen, Screen::Market);
    let text = open.text();
    for words in [
        "Order book",
        "Sellers",
        "Buyers",
        "No orders",
        "Trades",
        "No trades yet",
        "b   Buy",
        "s   Sell",
        "p   Pool",
    ] {
        assert!(text.contains(words), "{words}\n{text}");
    }
    open.host.reads_taken();
    // Others trade; the person presses nothing.
    open.host.act("bob", limit(1, 1, 5_0000, 210, 100)).unwrap();
    open.host.act("bob", limit(1, 0, 3_0000, 190, 100)).unwrap();
    open.host
        .act("carol", take(1, 0, 1_0000, 300, 100))
        .unwrap();
    open.block();
    open.block();
    let text = open.text();
    assert!(
        !text.contains("No orders") && !text.contains("No trades yet"),
        "{text}"
    );
    let market = &open.host.chain.model.markets[&1];
    let last = market.last.unwrap();
    // The price reached, m * 2^x atoms per atom, in units (four places against two) rounded to two places.
    let hundredths = ((((last.m as u128) * 20_000) >> (-(last.x as i32)) as u32) + 1) / 2;
    let shown = format!("{}.{:02}", hundredths / 100, hundredths % 100);
    assert!(
        hundredths > 200_00 && hundredths < 201_00,
        "the buy moved the price up a little: {shown}"
    );
    assert!(
        open.line("Price ")
            .starts_with(&format!("  Price {shown} issuer.#2")),
        "{text}"
    );
    // The seller's level: 5 of the base. The buyer's holds 3 * 190.00 of the quote, and is said in THE PAGE'S
    // UNIT, the base: what that buys at the level's price.
    let sellers = lines(&open.model)
        .iter()
        .position(|l| l.trim() == "Sellers")
        .unwrap();
    assert_eq!(
        cells(&lines(&open.model)[sellers + 1])[1..],
        ["5", "issuer.#1"]
    );
    let buyers = lines(&open.model)
        .iter()
        .position(|l| l.trim() == "Buyers")
        .unwrap();
    // (Its price is the grid's at or under 1.9, so a little under 570.00: the model's own figure.)
    let bid = open
        .host
        .chain
        .model
        .levels
        .iter()
        .find(|((_, side, _), _)| *side == 0)
        .and_then(|(_, level)| level.gens.values().next())
        .unwrap()
        .r;
    assert!(bid > 569_00 && bid < 570_00);
    let level = open.model.market.as_ref().unwrap().book.iter();
    let level = level.clone().find(|l| l.0 == "BUY").unwrap().clone();
    assert_eq!(level.2, bid, "the level's row is the chain's");
    let buys = base_floor(bid, level.1);
    assert!((2_9999..=3_0000).contains(&buys), "{buys}");
    assert_eq!(
        cells(&lines(&open.model)[buyers + 1])[1..],
        [&model::amount(buys, 4, 4)[..], "issuer.#1"]
    );
    let trade = cells(&open.line("  Buy "))
        .into_iter()
        .map(String::from)
        .collect::<Vec<_>>();
    assert_eq!(trade[1], "Buy");
    assert_eq!(trade[3], "1");
    // The list row too, back on the first screen: the day's volume is the model's.
    open.press("Esc");
    assert_eq!(
        cells(&open.line("issuer.#1/issuer.#2"))[2..],
        [&shown[..], "—", "1", "issuer.#1"]
    );
    // All of it by the plugin's events: the node was not read.
    assert_eq!(open.host.reads_taken(), Vec::<String>::new());
}

#[test]
fn a_limit_order_at_any_price_says_where_it_rests_and_is_sent_only_on_enter() {
    let mut open = Open::new();
    open.keys("Enter b");
    assert_eq!(open.model.screen, Screen::Order);
    assert!(
        open.text()
            .contains("Buy issuer.#1   [Limit]  Market   Stop    Standard"),
        "{}",
        open.text()
    );
    // What is typed is made a number as it is typed.
    open.typed("0x1,.5.0");
    assert_eq!(open.model.order.amount, "1.50");
    open.press("Tab").typed("19.123456");
    // Any price: it rests at the grid price at or under it, and the plugin says which.
    let rests = open.line("Rests at");
    let grid = cells(&rests)[2].parse::<f64>().unwrap();
    assert!(
        grid <= 19.123456 && grid > 19.10 && grid != 19.123456,
        "{rests}"
    );
    assert!(open.line("Available").contains("10,000,000 issuer.#2"));
    // 1.5 at the grid price it rests at, rounded up to the quote's atom: what the model then holds for it.
    let pays = open.line("You pay");
    assert!(open.sent().is_empty(), "typing sends nothing");
    open.press("Enter");
    assert_eq!(open.sent(), ["placeLimit"]);
    assert_eq!(open.model.message, "Order placed");
    // The order is in no list of the view before the chain says so.
    open.press("Esc").press("Esc").press("2");
    assert!(
        open.model.orders.is_empty() && open.text().contains("No open orders"),
        "{}",
        open.text()
    );
    open.block();
    let row = open.line("issuer.#1/issuer.#2");
    assert_eq!(cells(&row)[..3], ["›", "issuer.#1/issuer.#2", "Buy"]);
    assert!(
        (cells(&row)[3].parse::<f64>().unwrap() - grid).abs() < 0.005 && row.ends_with("—"),
        "{row}"
    );
    let order = open.host.chain.model.orders.values().next().unwrap();
    assert_eq!((order.owner.as_str(), order.side), ("alice", 0));
    let held = open
        .host
        .chain
        .model
        .levels
        .values()
        .next()
        .unwrap()
        .gens
        .values()
        .next()
        .unwrap()
        .r;
    assert_eq!(
        cells(&pays)[2..],
        [&model::amount(held, 2, 2)[..], "issuer.#2"],
        "the total said before sending is what was placed"
    );
}

#[test]
fn what_the_preview_refuses_is_said_in_the_pages_words_and_not_sent() {
    let mut open = Open::new();
    open.keys("Enter s Enter");
    assert_eq!(open.model.message, "Enter an amount");
    open.typed("2").press("Enter");
    assert_eq!(open.model.message, "Enter a price");
    // A sell under the pool's price would trade now: post only refuses it.
    open.press("k").press("Tab").typed("5");
    assert!(
        open.text().contains("This price would trade now"),
        "{}",
        open.text()
    );
    open.press("Enter");
    assert_eq!(open.model.message, "This price would trade now");
    assert_eq!(
        open.asked, 0,
        "what the preview refuses is not asked of the plugin at all"
    );
    // A market order asks for a worst price, and takes on Enter.
    open.keys("Esc s t").typed("2").press("Enter");
    assert_eq!(open.model.message, "Enter a worst price");
    open.press("Tab").typed("15");
    assert!(open.line("You get").contains("≈ "), "{}", open.text());
    open.press("Enter");
    assert_eq!(open.sent(), ["take"]);
    assert_eq!(open.model.message, "Order placed");
}

/// A TRANSACTION THE HOST FAILED. The plugin's receipt has the failure as it came, its kind before its text
/// (the page says a kind in a few fixed words). The terminal says THE SENTENCE, as it says a failed call's,
/// and never the kind.
#[test]
fn a_press_the_host_failed_is_said_by_its_sentence_and_never_by_its_kind() {
    let mut open = Open::new();
    open.keys("Enter b").typed("1.5").press("Tab").typed("19");
    open.host.fail_submit = Some("out-of-fuel: alice has no fuel".into());
    open.press("Enter");
    assert_eq!(open.model.message, "Alice has no fuel");
}

/// AN AMOUNT THAT IS TOO SMALL IS SAID WITH WHAT IS ENOUGH, in the page's words, and is not sent. A market
/// order is held by the exchange's least ALONE: what it hands over with its fee, in the token it pays with,
/// held to one whole token (the base has four places: 10,000 atoms; the quote two: 100). A limit order is
/// held by the minimum of its price, in base, and not by that least.
#[test]
fn an_amount_too_small_is_said_with_what_is_enough_and_is_not_sent() {
    let mut open = Open::new();
    // (This host's chain starts with the figure at one atom: `ex` sets the service's own default.)
    open.host
        .act("ex", Action::SetMinTake { n: 10_000 })
        .unwrap();
    open.block();
    // A market sale of half a token of the base.
    open.keys("Enter s t").typed("0.5").press("Tab").typed("15");
    assert!(
        open.text().contains("\n  Minimum 1 issuer.#1\n"),
        "{}",
        open.text()
    );
    open.press("Enter");
    assert_eq!(open.model.message, "Minimum 1 issuer.#1");
    // A market purchase that would pay 0.80 of the quote: under one whole token of it.
    open.keys("Esc b t")
        .typed("0.004")
        .press("Tab")
        .typed("1000");
    assert!(
        open.text().contains("\n  Minimum 1 issuer.#2\n"),
        "{}",
        open.text()
    );
    open.press("Enter");
    assert_eq!(open.model.message, "Minimum 1 issuer.#2");
    // A LIMIT order under the minimum of its price (at 100.00 one grid position is 0.002) says that minimum.
    open.keys("Esc b").typed("0.0005").press("Tab").typed("100");
    assert!(
        open.text()
            .contains("\n  Minimum 0.002 issuer.#1 at this price\n"),
        "{}",
        open.text()
    );
    open.press("Enter");
    assert_eq!(open.model.message, "Minimum 0.002 issuer.#1 at this price");
    assert_eq!(
        (open.asked, open.sent().len()),
        (0, 0),
        "what is too small is not asked of the plugin at all"
    );
    // The limit order is not held by the least of a market order: the 0.004 that could not be bought at the
    // market (it would pay 0.40) is placed at 100.00.
    open.keys("Esc b")
        .typed("0.004")
        .press("Tab")
        .typed("100")
        .press("Enter");
    assert_eq!(
        (open.sent(), open.model.message.as_str()),
        (vec!["placeLimit".to_string()], "Order placed")
    );
    // And a market sale that hands over one whole token with its fee is taken.
    open.keys("Esc s t")
        .typed("1")
        .press("Tab")
        .typed("15")
        .press("Enter");
    assert_eq!(open.sent(), ["placeLimit", "take"]);
}

#[test]
fn an_open_order_is_cancelled_and_what_it_earned_is_collected_from_the_orders_tab() {
    let mut open = Open::new();
    open.host.intent(
        "place_limit",
        psio::to_pssz(&(api::OrderInput {
            market: 1,
            mode: "SPOT".into(),
            side: "SELL".into(),
            amount: 4_0000,
            limit: api::RatioInput {
                quote: 205,
                base: 100,
            },
            kind: "STANDARD".into(),
            expires: None,
            auto: false,
        },)),
    );
    open.block().press("2");
    let row = open.line("Sell");
    assert!(
        row.contains("4 issuer.#1") && row.contains("0 issuer.#2"),
        "{row}"
    );
    assert!(!open.text().contains("Collect"), "nothing to collect yet");
    // Bob buys through it: what is left and what is to collect follow, with no key pressed.
    open.host.act("bob", take(1, 0, 20_0000, 1_000, 1)).unwrap();
    open.block();
    let order = open.model.orders[0].clone();
    assert!(order.claimable > 0 && order.remaining < 4_0000, "{order:?}");
    assert!(open.text().contains("l   Collect"));
    open.press("l");
    assert_eq!(
        (open.sent(), open.model.message.as_str()),
        (
            vec!["placeLimit".to_string(), "claim".to_string()],
            "Collected"
        )
    );
    open.block();
    if !open.model.orders.is_empty() {
        open.press("c");
        assert_eq!(open.model.message, "Order cancelled");
        open.block();
    }
    assert!(open.text().contains("No open orders"), "{}", open.text());
}

/// How many orders `who` has open in `market`, on the chain.
fn open_in(open: &Open, who: &str, market: u32) -> usize {
    let orders = open.host.chain.model.orders.values();
    orders
        .filter(|o| o.owner == who && o.market == market)
        .count()
}

/// The cursor is put on the first of the person's orders that is in `market`.
fn choose(open: &mut Open, market: u32) {
    for _ in 0..open.model.orders.len() {
        open.press("Up");
    }
    for _ in 0..open.model.orders.len() {
        if open.model.orders[open.model.chosen].market == market {
            return;
        }
        open.press("Down");
    }
    panic!("no order in market {market}:\n{}", open.text());
}

/// The cursor is put on the person's order `id`.
fn on(open: &mut Open, id: u64) {
    let at = open.model.orders.iter().position(|o| o.id == id);
    for _ in 0..open.model.orders.len() {
        open.press("Up");
    }
    for _ in 0..at.expect("the order is listed") {
        open.press("Down");
    }
    assert_eq!(open.model.orders[open.model.chosen].id, id);
}

/// `key` on the first of her orders in `market`, and the block that follows.
fn on_market(open: &mut Open, market: u32, key: &str) {
    choose(open, market);
    open.press(key);
    open.block();
}

/// A market as the view names it.
fn pair(open: &Open, market: u32) -> String {
    let m = open.model.markets.iter().find(|m| m.id == market);
    open.model.pair(m.expect("the market"))
}

/// alice's view over a chain with a second market (token 1 against token 3).
fn two_markets() -> Open {
    let mut host = Host::with_market();
    let second = Action::CreateMarket {
        base: BASE,
        quote: OTHER,
        base_amount: 10_000_000,
        quote_amount: 5_000_000,
        fee_ppm: 1000,
        base_name: String::new(),
        quote_name: String::new(),
    };
    host.act("carol", second).unwrap();
    host.block();
    Open::over(host, "alice")
}

/// "CANCEL ALL" ON THE TERMINAL: key `C` on the Orders screen, for the market of the order chosen, where the
/// person has more than one order. One letter's case beside `c` must not cancel a market's orders by a slip:
/// the view ASKS, Enter sends, and any other key keeps the orders and does nothing else.
#[test]
fn cancel_all_is_asked_first_and_only_enter_sends_it() {
    let mut open = two_markets();
    // Two of hers in market 1, one of hers in market 2, one of bob's in market 1.
    for _ in 0..2 {
        open.host
            .act("alice", limit(1, 0, 1_000, 150, 100))
            .unwrap();
    }
    open.host.act("alice", limit(2, 0, 1_000, 40, 100)).unwrap();
    open.host.act("bob", limit(1, 0, 1_000, 150, 100)).unwrap();
    open.block().press("2");
    assert_eq!(open.model.orders.len(), 3, "{}", open.text());
    let (first, other) = (pair(&open, 1), pair(&open, 2));
    let offer = format!("  C   Cancel all {first}");
    let question = format!("  Cancel all your orders in {first}?");

    // ONE order in a market: not offered, and the key asks nothing.
    choose(&mut open, 2);
    assert!(!open.text().contains("C   Cancel all"), "{}", open.text());
    open.press("C");
    assert!(!open.text().contains("Cancel all"), "{}", open.text());

    // More than one: offered for THAT market, beside the one order's own keys.
    choose(&mut open, 1);
    let shown = lines(&open.model);
    assert!(shown.contains(&offer), "{}", open.text());
    assert!(shown.contains(&"  c   Cancel".to_string()));
    assert!(!open.text().contains(&format!("Cancel all {other}")));

    // THE KEY ASKS. Nothing is sent; the question stands in the place of the keys.
    open.press("C");
    let shown = lines(&open.model);
    let at = shown.iter().position(|l| *l == question);
    let at = at.unwrap_or_else(|| panic!("not asked:\n{}", open.text()));
    assert_eq!(
        &shown[at + 1..at + 3],
        ["  Enter   Cancel all", "  Esc   Keep them"]
    );
    assert!(!shown.contains(&"  c   Cancel".to_string()), "{shown:?}");
    assert!(!shown.contains(&offer), "{shown:?}");
    assert_eq!((open.asked, open.sent().len()), (0, 0));
    assert_eq!(open.model.hint(), "Enter cancel all · Esc keep them");

    // ANY OTHER KEY KEEPS THE ORDERS and does nothing else: Esc does not leave the view, `c` does not cancel
    // the order chosen, a tab's number does not change the screen.
    for key in ["Esc", "c", "3", "C"] {
        if open.model.asking_all.is_none() {
            open.press("C");
        }
        assert!(open.text().contains(&question), "{key}: {}", open.text());
        open.press(key);
        assert!(!open.text().contains(&question), "{key}: {}", open.text());
        assert_eq!(
            (open.asked, open.sent().len(), open.model.screen),
            (0, 0, Screen::Orders),
            "{key}"
        );
        assert!(lines(&open.model).contains(&offer), "{key}");
    }
    assert_eq!(open_in(&open, "alice", 1), 2);
    // (Enter with no question up is not a "cancel all" either.)
    open.press("Enter");
    assert_eq!((open.asked, open.sent().len()), (0, 0));

    // ENTER SENDS IT: her orders in that market, and only those.
    open.keys("C Enter");
    assert_eq!(
        (open.sent(), open.model.message.as_str(), open.asked),
        (vec!["cancelAll".to_string()], model::CANCELLED_ALL, 1)
    );
    assert_eq!(
        (
            open_in(&open, "alice", 1),
            open_in(&open, "alice", 2),
            open_in(&open, "bob", 1)
        ),
        (0, 1, 1)
    );
    open.block();
    assert_eq!(open.model.orders.len(), 1, "{}", open.text());
    assert!(!open.text().contains("Cancel all"), "{}", open.text());
}

/// ONE "CANCEL ALL" CANCELS 32 ORDERS AT THE MOST. Where the plugin's receipt says that more of hers are still
/// open in that market, the view says so and offers the same key again, for as long as one of the orders she
/// had there at the press is open.
#[test]
fn a_cancel_all_that_leaves_orders_open_says_so_and_the_same_key_takes_the_rest() {
    // One order of hers in the other market (older than every one below), 33 in market 1.
    let mut open = two_markets();
    open.host.act("alice", limit(2, 0, 1_000, 40, 100)).unwrap();
    for _ in 0..33 {
        open.host
            .act("alice", limit(1, 0, 1_000, 150, 100))
            .unwrap();
    }
    open.block().press("2");
    assert_eq!(open.model.orders.len(), 34);
    assert!(!open.text().contains(model::MORE_OPEN));
    choose(&mut open, 1);
    open.keys("C Enter");
    assert_eq!(
        (open.sent(), open.model.message.as_str()),
        (vec!["cancelAll".to_string()], model::CANCELLED_MORE)
    );
    open.block();
    assert_eq!(
        (open.model.orders.len(), open_in(&open, "alice", 1)),
        (2, 1)
    );
    // ONE is left there: the note, and under it the key, offered for the one order because the note stands.
    let offer = format!("  C   Cancel all {}", pair(&open, 1));
    let note = format!("  {}", model::MORE_OPEN);
    choose(&mut open, 1);
    let shown = lines(&open.model);
    let at = shown.iter().position(|l| *l == note);
    let at = at.unwrap_or_else(|| panic!("no note:\n{}", open.text()));
    assert_eq!(shown[at + 1], offer);
    // (It is that market's: on her order in the other one there is no note and nothing to cancel "all" of.)
    choose(&mut open, 2);
    assert!(!open.text().contains("Cancel all"), "{}", open.text());
    assert!(!open.text().contains(model::MORE_OPEN), "{}", open.text());
    open.press("C");
    assert!(open.model.asking_all.is_none());
    on_market(&mut open, 2, "c");
    choose(&mut open, 1);

    // ANOTHER ACTION'S RECEIPT SAYS NOTHING OF IT: a newer order of hers, cancelled by its own key, leaves the
    // note standing (the one she had at the press is still open).
    assert_eq!(open.model.orders.len(), 1);
    let old = open.model.orders[0].id;
    her_order(&mut open, "BUY", 1_000, 150);
    open.block();
    assert_eq!(open.model.orders.len(), 2);
    let newer = open.model.orders.iter().map(|o| o.id).max().unwrap();
    assert!(newer > old);
    on(&mut open, newer);
    assert!(lines(&open.model).contains(&note), "{}", open.text());
    open.press("c");
    assert_eq!(open.model.message, "Order cancelled");
    open.block();
    assert_eq!(open.model.orders.len(), 1);
    assert!(lines(&open.model).contains(&note), "{}", open.text());

    // THE NOTE IS OF THE ORDERS SHE HAD AT THE PRESS. An order placed after it does not hold it up: with the
    // old one gone (cancelled by its own key) the new one is one order, with no note and no "cancel all".
    her_order(&mut open, "BUY", 1_000, 150);
    open.block();
    on(&mut open, old);
    open.press("c");
    assert_eq!(open.model.message, "Order cancelled");
    open.block();
    assert_eq!(open.model.orders.len(), 1);
    assert!(open.model.orders[0].id > old);
    let shown = lines(&open.model);
    assert!(
        !shown.contains(&note) && !shown.contains(&offer),
        "{}",
        open.text()
    );

    // THE SAME KEY AGAIN takes the rest, asked as the first was; then nothing is said to be left.
    let mut open = Open::new();
    for _ in 0..33 {
        open.host
            .act("alice", limit(1, 0, 1_000, 150, 100))
            .unwrap();
    }
    open.block().keys("2 C Enter");
    open.block();
    assert!(lines(&open.model).contains(&note), "{}", open.text());
    open.press("C");
    assert_eq!(open.sent().len(), 1, "the second press asks too");
    open.press("Enter");
    assert_eq!(
        (open.sent().len(), open.model.message.as_str()),
        (2, model::CANCELLED_ALL)
    );
    // (Said with the receipt: the note does not wait for the list to follow.)
    assert!(!open.text().contains(model::MORE_OPEN), "{}", open.text());
    assert_eq!(
        open.model.orders.len(),
        1,
        "the list follows with the block"
    );
    open.block();
    assert_eq!(open_in(&open, "alice", 1), 0);
    assert!(open.text().contains("No open orders"), "{}", open.text());
}

/// The stamp the view shows for a time.
fn stamp(at: u32) -> String {
    model::short_stamp(at)
}

#[test]
fn a_time_chosen_in_the_order_form_is_the_permission_and_the_order_is_cancelled_then_with_no_key() {
    let mut open = Open::new();
    open.keys("Enter s");
    // Until cancelled, unless a time is chosen.
    assert_eq!(
        cells(&open.line("  Expires")),
        ["Expires", "Until", "cancelled"]
    );
    assert!(
        open.text().contains("e   Expires: 1 hour") && !open.text().contains("while Exchange"),
        "{}",
        open.text()
    );
    open.typed("4").press("Tab").typed("260").press("e");
    let at = open.model.now + 3_600;
    // The form says what the app will do, and while what: sending it IS the person's permission. (Her
    // switch is on: the played host's, where a test says nothing.)
    assert_eq!(cells(&open.line("  Expires")), ["Expires", "1", "hour"]);
    assert_eq!(
        open.line("cancels at").trim(),
        format!(
            "cancels at {} while Exchange is open on this device",
            stamp(at)
        )
    );
    open.press("Enter");
    assert_eq!(
        (open.sent(), open.model.message.as_str()),
        (vec!["placeLimit".to_string()], "Order placed")
    );
    // (The form keeps the choice for the next order, and shows it.)
    assert_eq!(cells(&open.line("  Expires")), ["Expires", "1", "hour"]);
    open.block().keys("Esc Esc 2");
    // Its row says the same: what happens at the time, and while what.
    let rows = lines(&open.model);
    let row = rows.iter().position(|l| l.contains("Sell")).unwrap();
    assert!(
        rows[row].ends_with(&format!("cancels at {}", stamp(at))),
        "{}",
        rows[row]
    );
    assert_eq!(
        rows[row + 1].trim(),
        "while Exchange is open on this device"
    );
    // NO KEY OF THE ORDER'S OWN gives or withdraws that: it is the person's switch's to say, for every order.
    let asked = open.asked;
    open.press("a");
    assert!(
        open.asked == asked && !open.text().contains("  a   "),
        "{}",
        open.text()
    );
    // The hour passes. Nobody presses a key: the view asks its plugin for nothing, and the ONE cancel leaves.
    let left = (at - (psibase_client_plugin::now_ms() / 1000) as u32) as u64;
    open.host.wait((left - 1) * 1000);
    open.sync();
    assert_eq!(open.sent(), ["placeLimit"], "not before its time");
    open.host.wait(2_000);
    open.sync();
    assert_eq!(
        (open.sent(), open.asked),
        (vec!["placeLimit".to_string(), "cancel".to_string()], asked)
    );
    open.block();
    assert!(open.text().contains("No open orders"), "{}", open.text());
    // A form opened anew is until cancelled again; a market order has no time.
    open.keys("1 Enter s");
    assert_eq!(
        cells(&open.line("  Expires")),
        ["Expires", "Until", "cancelled"]
    );
    open.keys("e e");
    assert!(
        cells(&open.line("  Expires")) == ["Expires", "1", "day"]
            && open.text().contains("e   Expires: 1 week"),
        "{}",
        open.text()
    );
    open.press("t");
    assert!(!open.text().contains("Expires"), "{}", open.text());
}

// ------------------------------------------------------------------ the person's switch, and stops
//
// WHETHER THE EXCHANGE SENDS BY ITSELF (an order's cancel at its time, a stop's order at its price) IS THE
// PERSON'S SWITCH'S TO SAY: the host's "Background transactions" for the exchange on this device, for every
// order and stop of the device at the moment each is reached. No order and no stop has a choice of its own.
// On: the forms and the rows say that it happens, and while what. Off: they say that the row asks then, and
// the person's own key sends. THE ONE QUESTION is the host's, put at the person's key alone.

/// alice's view over the one market, on a host where the person's switch is as `background` says when the app
/// opens (none: the exchange never asked, and the switch is off).
fn switched(background: Option<bool>) -> Open {
    let mut host = Host::with_market();
    host.background = background;
    host.sign_in("alice");
    Open::over(host, "alice")
}

/// A sale of 4 at 260.00 that ends in a day is typed and sent, and the Orders screen opened: its time.
fn a_sale_with_a_day(open: &mut Open) -> u32 {
    open.keys("Enter s")
        .typed("4")
        .press("Tab")
        .typed("260")
        .keys("e e");
    let at = open.model.now + 86_400;
    open.press("Enter").block().keys("Esc Esc 2");
    at
}

/// The keys the screen offers, as its lines name them.
fn keys_shown(open: &Open) -> Vec<String> {
    let key = |line: &str| {
        ["Enter   ", "b   ", "c   ", "C   ", "d   ", "l   "]
            .iter()
            .any(|key| line.starts_with(key))
    };
    let shown = lines(&open.model);
    let shown = shown.iter().map(|line| line.trim());
    shown.filter(|line| key(line)).map(String::from).collect()
}

#[test]
fn while_the_switch_is_off_an_orders_time_asks_and_allowed_at_the_one_question_the_app_cancels_it()
{
    // (The exchange never asked on this host: the switch is off. The person allows when asked.)
    let mut open = switched(None);
    open.keys("Enter s")
        .typed("4")
        .press("Tab")
        .typed("260")
        .keys("e e");
    let at = open.model.now + 86_400;
    // The form says what happens at that time as the switch stands: the order's row asks.
    assert_eq!(
        open.line("asks at").trim(),
        format!("asks at {}", stamp(at))
    );
    open.press("Enter").block().keys("Esc Esc 2");
    let shown = lines(&open.model);
    let row = shown.iter().position(|l| l.contains("Sell")).unwrap();
    assert!(
        shown[row].ends_with(&format!("asks at {}", stamp(at)))
            && !open.text().contains("while Exchange"),
        "{}",
        open.text()
    );
    // THE ONE QUESTION is offered where a row asks so. Nobody was asked by the opening or by the placing.
    assert_eq!(
        (keys_shown(&open), open.host.asked.len()),
        (
            vec![
                "c   Cancel".to_string(),
                "b   Send without asking".to_string()
            ],
            0
        )
    );
    // Her key: the host puts its question, once. Allowed: the same row says that the app cancels it then, and
    // while what; the key leaves.
    open.press("b");
    let put: Vec<bool> = open.host.asked.iter().map(|asked| asked.1).collect();
    assert_eq!(put, [true]);
    let shown = lines(&open.model);
    assert_eq!(
        (
            shown[row].ends_with(&format!("cancels at {}", stamp(at))),
            shown[row + 1].trim(),
            keys_shown(&open)
        ),
        (
            true,
            "while Exchange is open on this device",
            vec!["c   Cancel".to_string()]
        ),
        "{}",
        open.text()
    );
}

#[test]
fn while_the_switch_is_off_an_order_past_its_time_asks_and_enter_is_the_persons_own_cancel() {
    let mut open = switched(Some(false));
    a_sale_with_a_day(&mut open);
    // The day passes: nothing is sent; the row asks, and Enter is the person's own cancel.
    open.host.wait(86_401_000);
    open.sync();
    assert!(
        open.line("Sell").ends_with("Expired: cancel?"),
        "{}",
        open.text()
    );
    assert_eq!(
        (open.sent(), keys_shown(&open)),
        (
            vec!["placeLimit".to_string()],
            vec![
                "Enter   Cancel".to_string(),
                "b   Send without asking".to_string()
            ]
        )
    );
    open.press("Enter");
    assert_eq!(open.sent(), ["placeLimit", "cancel"]);
    open.block();
    assert!(open.text().contains("No open orders"));
}

/// A stop is typed in the open market's form (from the list of markets, the market, or its form): the side
/// (`s` or `b`), the amount, the trigger price and the worst price.
fn stop_typed(open: &mut Open, side: &str, amount: &str, trigger: &str, worst: &str) {
    match open.model.screen {
        Screen::Markets => open.press("Enter"),
        Screen::Order => open.press("Esc"),
        _ => &mut *open,
    };
    open.keys(&format!("{side} t t"))
        .typed(amount)
        .press("Tab")
        .typed(trigger)
        .press("Tab")
        .typed(worst);
}

/// The stop of [`stop_typed`] is placed, and the Orders screen opened.
fn stop_placed(open: &mut Open, side: &str, amount: &str, trigger: &str, worst: &str) {
    stop_typed(open, side, amount, trigger, worst);
    open.press("Enter").keys("Esc Esc 2");
}

/// The pool's price (200.00) falls through 195.00: bob sells into it, in a block.
fn the_price_falls(open: &mut Open) {
    open.host.act("bob", take(1, 1, 400_000, 1, 1_000)).unwrap();
    open.block();
}

/// The list of stops on the Orders screen: its head, then each stop's row and what stands under it.
#[track_caller]
fn stops_shown(open: &Open) -> Vec<String> {
    let shown = lines(&open.model);
    let Some(head) = shown.iter().position(|l| l.contains("  State")) else {
        panic!("no list of stops:\n{}", open.text());
    };
    let rows = shown[head..].iter().take_while(|l| !l.is_empty());
    rows.cloned().collect()
}

/// What the stop form says of a stop the price is already past (nothing: the form says no such thing).
fn already(open: &Open) -> String {
    let shown = lines(&open.model);
    let said = shown.iter().find(|l| l.contains("Already reached"));
    said.map(|l| l.trim().to_string()).unwrap_or_default()
}

const SELLS_AT_195: &str =
    "    sells when the price reaches 195.00 while Exchange is open on this device";

/// A STOP ON THE TERMINAL. Key `t` goes round a limit order, a market order, a stop. A stop has an amount, a
/// trigger price and a worst price. Under the fields the form says what it will do, in the words its row
/// says afterwards.
#[test]
fn a_stop_is_typed_in_the_order_form_with_a_trigger_price_and_a_worst_price() {
    let mut open = Open::new();
    open.keys("Enter s t t");
    assert!(
        open.text()
            .contains("Sell issuer.#1    Limit   Market  [Stop]"),
        "{}",
        open.text()
    );
    // Enter asks for each thing in its turn, and places nothing.
    open.press("Enter");
    let no_amount = open.model.message.clone();
    open.typed("0.1").press("Enter");
    let no_trigger = open.model.message.clone();
    open.press("Tab").typed("195").press("Enter");
    let no_worst = open.model.message.clone();
    assert_eq!(
        (no_amount.as_str(), no_trigger.as_str(), no_worst.as_str()),
        (
            "Enter an amount",
            "Enter a trigger price",
            "Enter a worst price"
        )
    );
    // The form says what the stop will do, and while what.
    assert_eq!(open.line("when the price reaches"), SELLS_AT_195[2..]);
    open.press("Tab").typed("120");
    // Its three fields, and what she has to sell, in one column.
    let shown = lines(&open.model);
    let at = shown.iter().position(|l| l.contains("Amount")).unwrap();
    let has = open.model.balances.iter().find(|b| b.token.id == BASE);
    assert_eq!(
        shown[at..at + 4],
        [
            "  Amount        0.1 issuer.#1".to_string(),
            "  Trigger price 195 issuer.#2".to_string(),
            "› Worst price   120_ issuer.#2".to_string(),
            format!(
                "  Available     {} issuer.#1",
                model::amount(has.unwrap().spot, 4, 4)
            ),
        ]
    );
    assert!(
        open.text()
            .ends_with("\n\n  Enter   Place stop\n  t   Limit"),
        "{}",
        open.text()
    );
}

/// A STOP RESTS ON THIS DEVICE: nothing of it is on the chain until its price is reached. With the person's
/// switch on, its ONE order goes by itself when the pool's price reaches the trigger.
#[test]
fn a_stop_placed_is_nothing_on_the_chain_and_its_one_order_leaves_by_itself_when_its_price_is_reached(
) {
    let mut open = Open::new();
    stop_typed(&mut open, "s", "0.1", "195", "120");
    // Enter places it: nothing is on the chain, and the form is a stop's again, empty.
    open.press("Enter");
    let form = &open.model.order;
    assert_eq!(
        (
            open.model.message.as_str(),
            open.asked,
            open.sent().len(),
            form.stop,
            form.trigger.as_str()
        ),
        ("Stop placed", 1, 0, true, "")
    );
    // The pool's price falls through the trigger. Nobody presses a key: the view asks its plugin for
    // nothing, and the ONE order leaves.
    let asked = open.asked;
    the_price_falls(&mut open);
    assert_eq!((open.sent(), open.asked), (vec!["take".to_string()], asked));
    // Done: its state says it all, and the row has no key.
    open.block().keys("Esc Esc 2");
    let stops = stops_shown(&open);
    assert_eq!(
        (
            columns(&stops[1])[4].as_str(),
            stops.len(),
            keys_shown(&open).len()
        ),
        ("Done", 2, 0)
    );
}

/// A STOP'S ROW, on the Orders screen: the market, the side, the price at which it acts, the amount and its
/// state; and under it the form's own line.
#[test]
fn a_stops_row_says_its_market_side_price_amount_and_state_and_under_it_what_it_does() {
    let mut open = Open::new();
    stop_placed(&mut open, "s", "0.1", "195", "120");
    let stops = stops_shown(&open);
    assert_eq!(
        (columns(&stops[0]), columns(&stops[1])),
        (
            ["Market", "Side", "Price", "Amount", "State"]
                .map(String::from)
                .to_vec(),
            [
                "› issuer.#1/issuer.#2",
                "Stop sell",
                "195.00",
                "0.1 issuer.#1",
                "Armed"
            ]
            .map(String::from)
            .to_vec()
        )
    );
    assert_eq!(
        (&stops[2..], keys_shown(&open)),
        (
            &[SELLS_AT_195.to_string()][..],
            vec!["c   Cancel".to_string()]
        )
    );
}

/// "ARMED" ONLY WHERE A STOP'S ORDER GOES BY ITSELF. With the person's switch off the same stop will ask: its
/// state says that it waits, and the line under it says that it asks.
#[test]
fn a_stop_that_will_ask_says_waiting_and_not_armed() {
    let mut open = switched(Some(false));
    stop_placed(&mut open, "s", "0.1", "195", "120");
    let stops = stops_shown(&open);
    assert_eq!(
        (columns(&stops[1])[4].as_str(), stops[2].trim()),
        ("Waiting", "asks when the price reaches 195.00")
    );
}

#[test]
fn while_the_switch_is_off_a_stop_asks_when_its_price_is_reached_and_enter_on_its_row_sends_it() {
    let mut open = switched(Some(false));
    stop_typed(&mut open, "s", "0.1", "195", "120");
    assert_eq!(
        open.line("when the price reaches"),
        "  asks when the price reaches 195.00"
    );
    open.press("Enter").keys("Esc Esc 2");
    assert_eq!(
        (&stops_shown(&open)[2..], keys_shown(&open)),
        (
            &["    asks when the price reaches 195.00".to_string()][..],
            vec![
                "c   Cancel".to_string(),
                "b   Send without asking".to_string()
            ]
        )
    );
    // The price falls through the trigger: nothing is sent. The row asks, and Enter is her own press.
    the_price_falls(&mut open);
    assert_eq!(
        (
            &stops_shown(&open)[2..],
            keys_shown(&open),
            open.sent().len()
        ),
        (
            &["    Stop reached: sell?".to_string()][..],
            vec![
                "Enter   Sell".to_string(),
                "c   Cancel".to_string(),
                "b   Send without asking".to_string()
            ],
            0
        )
    );
    open.press("Enter");
    assert_eq!(
        (open.sent(), open.model.message.as_str()),
        (vec!["take".to_string()], "Sold")
    );
    open.block();
    assert_eq!(columns(&stops_shown(&open)[1])[4], "Done");
}

/// A BUY STOP SAYS "BUYS" WHERE A SELL STOP SAYS "SELLS": in the form and on its row.
#[test]
fn a_buy_stop_says_buys_where_a_sell_stop_says_sells() {
    let mut open = Open::new();
    stop_typed(&mut open, "b", "0.1", "205", "300");
    let says = "buys when the price reaches 205.00 while Exchange is open on this device";
    assert_eq!(open.line("when the price reaches").trim(), says);
    open.press("Enter").keys("Esc Esc 2");
    let stops = stops_shown(&open);
    assert_eq!(
        (columns(&stops[1])[1].as_str(), stops[2].trim()),
        ("Stop buy", says)
    );
}

/// And in its question, and in the word said of the press: the switch off, and the price risen through the
/// trigger (bob buys).
#[test]
fn a_buy_stop_that_asks_says_buy_in_its_question_and_bought_of_the_press() {
    let mut open = switched(Some(false));
    stop_placed(&mut open, "b", "0.1", "205", "300");
    open.host.act("bob", take(1, 0, 20_0000, 1_000, 1)).unwrap();
    open.block();
    assert_eq!(
        (
            stops_shown(&open)[2].as_str(),
            keys_shown(&open)[0].as_str()
        ),
        ("    Stop reached: buy?", "Enter   Buy")
    );
    open.press("Enter");
    assert_eq!(
        (open.sent(), open.model.message.as_str()),
        (vec!["take".to_string()], "Bought")
    );
}

/// Each time the host was asked the one question: whether it PUT it to the person (it answers with no
/// question where the switch already says).
fn put(open: &Open) -> Vec<bool> {
    open.host.asked.iter().map(|asked| asked.1).collect()
}

/// THE ONE QUESTION ("Send without asking"): the host's, put at the person's key alone, never by a screen
/// opening. Its key stands in the stop form while the switch is off, and on the Orders screen only where a
/// row asks because it is off.
#[test]
fn the_one_question_is_put_at_the_persons_key_alone_and_never_by_a_screen_or_by_typing() {
    let mut open = switched(None);
    open.host.person = Person::NotNow;
    // No row asks: the Orders screen has no such key, and `b` there asks nobody.
    open.press("2").press("b");
    assert_eq!(
        (
            open.text().contains("Send without asking"),
            open.asked,
            open.host.asked.len()
        ),
        (false, 0, 0)
    );
    // The stop form has it while the switch is off; typing a stop asks nobody.
    open.press("1");
    stop_typed(&mut open, "s", "0.1", "195", "120");
    assert_eq!(
        (
            open.text()
                .ends_with("\n  t   Limit\n  b   Send without asking"),
            open.host.asked.len()
        ),
        (true, 0),
        "{}",
        open.text()
    );
    // Her key: the host puts its question.
    open.press("b");
    assert_eq!(put(&open), [true]);
}

/// AFTER AN ASK ANSWERED NO THE KEY STAYS, and from then on the line that says where the switch is changed
/// stands under it, in the stop form and on the Orders screen: the host may answer every later ask with no
/// question.
#[test]
fn after_the_one_question_is_answered_no_its_key_stays_with_where_the_switch_is_changed() {
    let mut open = switched(None);
    open.host.person = Person::NotNow;
    stop_typed(&mut open, "s", "0.1", "195", "120");
    // Her key: the host puts its question. She says "Not now".
    open.press("b");
    assert!(
        open.text()
            .ends_with("\n  b   Send without asking\n      Change with clpsi background"),
        "{}",
        open.text()
    );
    // Placed, its row asks: the Orders screen has the key too, with the line under it.
    open.press("Enter").keys("Esc Esc 2");
    assert!(
        open.text().ends_with(
            "\n  c   Cancel\n  b   Send without asking\n      Change with clpsi background"
        ),
        "{}",
        open.text()
    );
    // SHE TURNS THE SWITCH ON WHERE THE LINE SAYS. Her next press is answered yes with no question: the row
    // says that the app sells, and while what; the key and its line leave.
    open.host.background = Some(true);
    open.press("b");
    assert_eq!(
        (
            put(&open),
            &stops_shown(&open)[2..],
            open.text().contains("Send without asking"),
            open.text().contains("Change with")
        ),
        (
            vec![true, false],
            &[SELLS_AT_195.to_string()][..],
            false,
            false
        ),
        "{}",
        open.text()
    );
}

/// THE CURSOR GOES ON FROM THE ORDERS TO THE STOPS, and a key acts on the row it is on: `c` on a stop cancels
/// the stop and leaves the order resting. A stop the person cancelled is not listed.
#[test]
fn the_cursor_goes_on_from_the_orders_to_the_stops_and_a_key_acts_on_the_row_it_is_on() {
    let mut open = Open::new();
    open.keys("Enter s")
        .typed("4")
        .press("Tab")
        .typed("260")
        .press("Enter")
        .block();
    stop_placed(&mut open, "s", "0.1", "195", "120");
    let marked = |open: &Open| -> Vec<String> {
        let shown = lines(&open.model);
        let marked = shown.iter().filter(|l| l.starts_with('›'));
        marked.map(|l| columns(l)[1].clone()).collect()
    };
    assert_eq!(marked(&open), ["Sell"]);
    // (One row down is the stop; there is no row under it.)
    open.keys("Down Down");
    assert_eq!(
        (marked(&open), keys_shown(&open)),
        (
            vec!["Stop sell".to_string()],
            vec!["c   Cancel".to_string()]
        )
    );
    open.press("c");
    assert_eq!(
        (
            open.model.message.as_str(),
            open.sent(),
            open.model.orders.len(),
            open.text().contains("Stop sell")
        ),
        ("Stop cancelled", vec!["placeLimit".to_string()], 1, false)
    );
}

/// SENT, AND NO ANSWER CAME: the row says that its order was sent and that what became of it is not known,
/// never that anything was sold. Nothing sends it again and it is not cancelled; the person puts it away
/// with a key of its own.
#[test]
fn a_stop_whose_order_was_sent_and_no_answer_came_says_so_and_is_put_away_with_its_own_key() {
    let mut open = switched(Some(false));
    stop_placed(&mut open, "s", "0.1", "195", "120");
    the_price_falls(&mut open);
    // Her press: the order leaves, the chain takes it, and no reply comes.
    open.host.no_reply = Some(true);
    open.press("Enter");
    open.host.no_reply = None;
    open.block();
    let stops = stops_shown(&open);
    assert_eq!(
        (
            columns(&stops[1])[4].as_str(),
            &stops[2..],
            keys_shown(&open)
        ),
        (
            "Sent",
            &["    Sent. No answer came: check your orders and balances.".to_string()][..],
            vec!["d   Dismiss".to_string()]
        )
    );
    let asked = open.asked;
    open.press("Enter").press("c");
    assert_eq!(
        (open.asked, open.sent()),
        (asked, vec!["take".to_string()]),
        "a sent stop is neither sent again nor cancelled"
    );
    open.press("d");
    assert_eq!(
        (
            open.model.message.as_str(),
            open.text().contains("No open orders")
        ),
        ("Dismissed", true),
        "{}",
        open.text()
    );
}

/// COLLECTED, NOT DONE, on a stop's row: the exchange took its order as a collection only. The row still
/// asks; under its question it says from how many and that the order was not placed, and the same key sends
/// it again. (Dave's sale of the model's own play, which collects from twelve and then goes.)
#[test]
fn a_stop_whose_order_only_collected_says_so_under_its_row_and_enter_sends_it_again() {
    let twelve =
        |step: &serde_json::Value| step["expect"]["result"]["collected"] == serde_json::json!(12);
    let mut host = Host::played("cover-collect-for-payment", twelve, "dave");
    host.background = Some(false);
    host.sign_in("dave");
    let mut open = Open::over(host, "dave");
    // (A sell stop far above the price: reached as it is placed.)
    stop_placed(&mut open, "s", "1", "1000000", "0.01");
    open.press("Enter");
    let only = "Collected from 12 covered borrowers. Your order was not placed: send it again.";
    assert_eq!(
        (open.model.message.as_str(), &stops_shown(&open)[2..]),
        (
            only,
            &["    Stop reached: sell?".to_string(), format!("    {only}")][..]
        )
    );
    open.press("Enter");
    assert_eq!(
        (open.sent(), open.model.message.as_str()),
        (vec!["take".to_string(), "take".to_string()], "Sold")
    );
}

/// A STOP'S WORST PRICE ON THE WRONG SIDE OF ITS TRIGGER could never trade when the stop is reached: the form
/// says so before the press, and Enter places nothing. AT the trigger is not past it.
#[test]
fn a_worst_price_on_the_wrong_side_of_a_stops_trigger_is_said_in_the_form_and_nothing_is_placed() {
    let mut open = Open::new();
    stop_typed(&mut open, "s", "0.1", "195", "196");
    assert!(
        open.text()
            .contains("\n  Worst price above the trigger price\n"),
        "{}",
        open.text()
    );
    open.press("Enter");
    assert_eq!(
        (open.model.message.as_str(), open.asked),
        ("Worst price above the trigger price", 0)
    );
    stop_typed(&mut open, "b", "0.1", "205", "204");
    open.press("Enter");
    assert_eq!(
        (open.model.message.as_str(), open.asked),
        ("Worst price under the trigger price", 0)
    );
    stop_typed(&mut open, "s", "0.1", "195", "195");
    let said = open.text().contains("Worst price above");
    open.press("Enter");
    assert_eq!(
        (said, open.model.message.as_str(), open.asked),
        (false, "Stop placed", 1)
    );
}

/// THE PRICE IS ALREADY PAST THE STOP BEING TYPED (the pool stands at 200.00): the form says before the
/// press what placing it does. The switch on: its order goes at once, never worse than the worst price
/// typed.
#[test]
fn a_stop_already_past_its_price_is_said_in_the_form_to_go_at_once_and_at_what_worst_price() {
    let mut open = Open::new();
    // (The market's picture is live: a block has followed its opening.)
    open.press("Enter").block();
    open.keys("s t t").typed("0.1").press("Tab").typed("205");
    assert_eq!(already(&open), "Already reached: sells at once");
    open.press("Tab").typed("190");
    assert_eq!(
        already(&open),
        "Already reached: sells at once, at 190.00 or better"
    );
    // And so it is: placed, its ONE order leaves in that press.
    open.press("Enter");
    assert_eq!(
        (open.model.message.as_str(), open.sent()),
        ("Stop placed", vec!["take".to_string()])
    );
    // A buy stop under the price.
    stop_typed(&mut open, "b", "0.1", "195", "210");
    assert_eq!(
        already(&open),
        "Already reached: buys at once, at 210.00 or better"
    );
}

/// The switch off: such a stop asks at once, and the form says so by its row's own words and the key that
/// stands under them.
#[test]
fn with_the_switch_off_a_stop_already_past_its_price_is_said_in_the_form_to_ask_at_once() {
    let mut open = switched(Some(false));
    stop_typed(&mut open, "s", "0.1", "205", "190");
    assert_eq!(
        already(&open),
        "Already reached: sells when you press Enter on \"Stop reached: sell?\""
    );
    // And so it is: placed, nothing is sent, and its row asks at once.
    open.press("Enter").keys("Esc Esc 2");
    assert_eq!(
        (
            stops_shown(&open)[2].as_str(),
            keys_shown(&open)[0].as_str(),
            open.sent().len()
        ),
        ("    Stop reached: sell?", "Enter   Sell", 0)
    );
}

/// WHERE THE MARKET'S PICTURE IS NOT LIVE nothing is looked at when a stop is placed: the form does not say
/// "at once" of a stop the price is past.
#[test]
fn a_stop_past_its_price_is_not_said_to_go_at_once_where_the_market_is_not_live() {
    let mut host = Host::with_market();
    host.follows = false;
    let mut open = Open::over(host, "alice");
    stop_typed(&mut open, "s", "0.1", "205", "190");
    assert_eq!(
        (
            open.text().contains("Not live"),
            open.line("when the price reaches").trim()
        ),
        (
            true,
            "sells when the price reaches 205.00 while Exchange is open on this device"
        )
    );
}

/// IN A NARROW TERMINAL a stop's state is the first column to give way, and is not lost with it: it stands
/// under the stop's row, before what the stop does.
#[test]
fn in_a_narrow_terminal_a_stops_state_gives_way_and_is_said_under_its_row() {
    let mut open = Open::new();
    stop_placed(&mut open, "s", "0.1", "195", "120");
    open.model.cols = 60;
    let shown = lines(&open.model);
    let head = shown.iter().position(|l| l.starts_with("  Market"));
    let head = head.expect("the list of stops");
    assert_eq!(
        (columns(&shown[head]), &shown[head + 2..head + 4]),
        (
            ["Market", "Side", "Price", "Amount"]
                .map(String::from)
                .to_vec(),
            &["    Armed".to_string(), SELLS_AT_195.to_string()][..]
        ),
        "{}",
        open.text()
    );
}

/// The person's OTHER device, on the Orders screen, holding two stops that wait on the device that placed
/// them: one that sells by itself there (at 195.00), one that asks there (at 190.00). The price has fallen
/// through both, and this device's own switch is off.
fn two_stops_of_another_device() -> Open {
    let stop = |quote: u64, auto: bool| {
        psio::to_pssz(&(api::StopInput {
            market: 1,
            side: "SELL".into(),
            trigger: api::RatioInput { quote, base: 100 },
            amount: 1_000,
            worst_price: api::RatioInput {
                quote: 12,
                base: 10,
            },
            at_least: 0,
            auto,
        },))
    };
    let mut host = Host::with_market();
    host.intent("place_stop", stop(195, true));
    host.intent("place_stop", stop(190, false));
    // The person's other device, holding the same records; its own switch is off.
    host.store.tables.remove("Device");
    host.background = Some(false);
    host.sign_in("alice");
    let mut open = Open::over(host, "alice");
    open.press("2");
    // The price falls through both.
    open.host.act("bob", take(1, 1, 800_000, 1, 1_000)).unwrap();
    open.block();
    open
}

/// A STOP OF ANOTHER DEVICE OF THE PERSON'S is said as that device recorded it, and as another device's:
/// this device says nothing of it acting "on this device", its switch says nothing of it, and it has no
/// question for it though its price is reached. One that waits there is cancelled there: the line under what
/// it does says so.
#[test]
fn a_stop_of_another_device_is_said_as_one_and_that_it_is_cancelled_on_the_device_that_placed_it() {
    let open = two_stops_of_another_device();
    let stops = stops_shown(&open);
    let under = |price: &str| {
        let row = stops
            .iter()
            .position(|l| columns(l).get(2).map(String::as_str) == Some(price));
        let row = row.unwrap_or_else(|| panic!("no stop at {price}:\n{}", open.text()));
        let state = columns(&stops[row])[4].clone();
        // (the two lines under the row; one that is not there is said as an empty one)
        let line = |i: usize| stops.get(row + i).cloned().unwrap_or_default();
        [state, line(1), line(2)]
    };
    assert_eq!(
        (under("195.00"), under("190.00"), stops.len()),
        (
            [
                "On another device".to_string(),
                "    sells when the price reaches 195.00".to_string(),
                "    Cancel it on the device that placed it".to_string()
            ],
            [
                "On another device".to_string(),
                "    asks when the price reaches 190.00".to_string(),
                "    Cancel it on the device that placed it".to_string()
            ],
            7
        ),
        "{}",
        open.text()
    );
}

/// THIS DEVICE HAS NO KEY FOR A STOP THAT WAITS ON ANOTHER: none that sends it, none that asks for it, and
/// none that cancels it (the device that placed it holds it and would send its order all the same).
#[test]
fn this_device_offers_no_key_for_a_stop_that_waits_on_another_device() {
    let mut open = two_stops_of_another_device();
    let mut offered = vec![keys_shown(&open)];
    open.press("Down");
    offered.push(keys_shown(&open));
    assert_eq!(
        (offered, open.sent().len()),
        (vec![Vec::<String>::new(), Vec::new()], 0),
        "{}",
        open.text()
    );
}

/// `c` PRESSED ON SUCH A ROW IS NO KEY: nothing is asked of the plugin, nothing is said, and the stop is
/// listed as it was.
#[test]
fn c_pressed_on_a_stop_that_waits_on_another_device_cancels_nothing_and_says_nothing() {
    let mut open = two_stops_of_another_device();
    let before = (open.asked, open.model.message.clone(), stops_shown(&open));
    open.press("c");
    assert_eq!(
        (open.asked, open.model.message.clone(), stops_shown(&open)),
        before
    );
}

/// What the chain's own rules say a take did: base, quote, fee, levels.
fn took(outcome: &ex_model::Outcome) -> (u64, u64, u64, u32) {
    match &outcome.result {
        ex_model::Answer::Take(t) => (t.base, t.quote, t.fee, t.levels),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_history_says_a_trade_in_one_line_at_the_average_she_paid_and_never_the_markets_last_price() {
    let mut open = Open::new();
    // Bob's sell orders above the pool's price (200.00): at 205.00, 210.00 and 215.00.
    for (amount, hundredths) in [(5_000, 205), (5_000, 210), (500_000, 215)] {
        open.host
            .act("bob", limit(1, 1, amount, hundredths, 100))
            .unwrap();
    }
    open.block();
    // She buys 40 at any price: from the pool and through the three levels.
    let (base, quote, _, levels) = took(
        &open
            .host
            .act("alice", take(1, 0, 400_000, 1_000, 1))
            .unwrap(),
    );
    assert_eq!((base, levels), (400_000, 3));
    // And has an order of her own placed, which rests.
    open.host
        .act("alice", limit(1, 0, 2_000, 150, 100))
        .unwrap();
    open.block();
    open.press("4");
    assert_eq!(open.model.screen, Screen::History);
    let shown = lines(&open.model);
    assert_eq!(
        cells(&shown[shown.iter().position(|l| l.contains("Time")).unwrap()]),
        ["Time", "What", "Market", "Amount", "Price"]
    );
    // ONE line of the take, however many transfers it was.
    let bought = shown
        .iter()
        .filter(|l| l.contains("Bought"))
        .collect::<Vec<_>>();
    assert_eq!(bought.len(), 1, "{}", open.text());
    assert!(
        !open.text().contains("Trade")
            && !open.text().contains("Paid")
            && !open.text().contains("Fee"),
        "{}",
        open.text()
    );
    // HER PRICE: the quote she paid for the base she got, of all of it (atoms of two places against four,
    // rounded to the two places shown): the chain's own figures.
    let hundredths = ((quote as u128 * 20_000 / base as u128) + 1) / 2;
    let average = format!("{}.{:02}", hundredths / 100, hundredths % 100);
    assert_eq!(
        cells(bought[0])[2..],
        [
            "Bought",
            "issuer.#1/issuer.#2",
            "+40",
            "issuer.#1",
            &average[..]
        ],
        "{}",
        open.text()
    );
    // It is no level's price, and it is not the market's last price (the price the take reached).
    assert!(
        hundredths > 205_00 && hundredths < 215_00 && hundredths != 210_00,
        "{average}"
    );
    let last = open.host.chain.model.markets[&1].last.unwrap();
    let reached = ((((last.m as u128) * 20_000) >> (-(last.x as i32)) as u32) + 1) / 2;
    assert!(
        reached >= 215_00,
        "the price reached is the last level's: {reached}"
    );
    open.keys("1 Enter");
    assert!(
        open.line("Price ").starts_with(&format!(
            "  Price {}.{:02} issuer.#2",
            reached / 100,
            reached % 100
        )),
        "{}",
        open.text()
    );
    // Her order that only rests is no line of the history: nothing traded, and nothing was paid.
    open.keys("Esc 4");
    assert!(!open.text().contains("Order placed"), "{}", open.text());
    // What she sells is said so, at what she got for it.
    let (base, quote, _, _) = took(
        &open
            .host
            .act("alice", take(1, 1, 100_000, 1, 1_000))
            .unwrap(),
    );
    open.block();
    let hundredths = ((quote as u128 * 20_000 / base as u128) + 1) / 2;
    let sold = cells(&open.line("Sold"))
        .into_iter()
        .map(String::from)
        .collect::<Vec<_>>();
    assert_eq!(
        sold[2..],
        [
            "Sold".to_string(),
            "issuer.#1/issuer.#2".into(),
            format!("+{}", model::amount(quote, 2, 4)),
            "issuer.#2".into(),
            format!("{}.{:02}", hundredths / 100, hundredths % 100)
        ],
        "{}",
        open.text()
    );
    assert_eq!(
        lines(&open.model)
            .iter()
            .filter(|l| l.contains("Bought"))
            .count(),
        1
    );
}

/// An order of alice's, placed as the page would: `amount` of the base at `hundredths` / 100 quote atoms a base atom.
fn her_order(open: &mut Open, side: &str, amount: u64, hundredths: u64) {
    open.host.intent(
        "place_limit",
        psio::to_pssz(&(api::OrderInput {
            market: 1,
            mode: "SPOT".into(),
            side: side.into(),
            amount,
            limit: api::RatioInput {
                quote: hundredths,
                base: 100,
            },
            kind: "STANDARD".into(),
            expires: None,
            auto: false,
        },)),
    );
}

/// The row of one of her resting orders in the history's first group (a payout's line names the order too).
fn resting_row(open: &Open, id: u64) -> String {
    lines(&open.model)
        .into_iter()
        .find(|l| l.contains(&format!(" #{id} ")) && !l.contains(model::PAID_OUT))
        .unwrap_or_else(|| panic!("no row of order {id}:\n{}", open.text()))
}

#[test]
fn the_history_begins_with_her_resting_orders_and_a_payout_is_a_line_that_names_its_order() {
    let mut open = Open::new();
    // Her sell order of 4.0000 at 205.00.
    her_order(&mut open, "SELL", 4_0000, 205);
    open.block().press("4");
    let id = open.model.orders[0].id;
    let number = format!("#{id}");
    // Nothing traded and nothing was paid: no line; her order, with what rests of it and what is to collect.
    assert_eq!(
        cells(&open.line("Open order")),
        ["Open", "order", "Side", "Price", "Amount", "left", "To", "collect"]
    );
    let row = resting_row(&open, id);
    let row = cells(&row);
    assert_eq!(
        [&row[..3], &row[4..]].concat(),
        [
            "issuer.#1/issuer.#2",
            &number[..],
            "Sell",
            "4",
            "issuer.#1",
            "—"
        ],
        "{}",
        open.text()
    );
    // (Its price: the grid's own, at or next above the 205.00 she typed.)
    let price = row[3].parse::<f64>().unwrap();
    assert!((205.0..205.5).contains(&price), "{price}");
    assert!(
        !open.text().contains("No history yet") && !open.text().contains("Time"),
        "{}",
        open.text()
    );
    // Bob buys into it: less of it rests and its proceeds wait, with no key pressed. A fill of her resting
    // order is no line of hers.
    open.host.act("bob", take(1, 0, 14_0000, 1_000, 1)).unwrap();
    open.block();
    let order = open.model.orders[0].clone();
    assert!(
        order.remaining > 0 && order.remaining < 4_0000 && order.claimable > 0,
        "{order:?}"
    );
    let waiting = model::amount(order.claimable, 2, 2);
    assert_eq!(
        cells(&resting_row(&open, id))[4..],
        [
            &model::amount(order.remaining, 4, 4)[..],
            "issuer.#1",
            &waiting[..],
            "issuer.#2"
        ],
        "{}",
        open.text()
    );
    assert!(!open.text().contains("Time"), "{}", open.text());
    // SHOWN = PAID: what her row says is to collect is what the claim pays (her order is alone in its
    // generation, so all the generation is due: point 6, 3).
    assert_eq!(
        Some(order.claimable),
        open.host.chain.model.order_pays(id),
        "the row and the claim"
    );
    let pays = waiting;
    // She collects: the payout is a line that names the order, and nothing is to collect of it.
    open.keys("2 l");
    assert_eq!(open.model.message, "Collected");
    open.block().press("4");
    assert_eq!(
        cells(&open.line(model::PAID_OUT))[2..],
        [
            "Order",
            "paid",
            "out",
            &number[..],
            "issuer.#1/issuer.#2",
            &format!("+{pays}")[..],
            "issuer.#2",
            "—"
        ],
        "{}",
        open.text()
    );
    assert_eq!(
        cells(&resting_row(&open, id))[4..],
        [&model::amount(order.remaining, 4, 4)[..], "issuer.#1", "—"],
        "{}",
        open.text()
    );
    // The group is above the lines.
    let shown = lines(&open.model);
    let at = |with: &str| shown.iter().position(|l| l.contains(with)).unwrap();
    assert!(at("Open order") < at("Time") && at("Time") < at(model::PAID_OUT));
    // More of her sell order is bought; a buy order of hers under the price is sold into. Then all her orders
    // in the market are cancelled in one (as the page's "Cancel all" does): ONE line of what they paid, of
    // each token, which names no order. No order rests, so the group is gone.
    open.host.act("bob", take(1, 0, 1_0000, 1_000, 1)).unwrap();
    her_order(&mut open, "BUY", 2_0000, 204);
    // A BUY ORDER'S ROW, before anything sold into it: what rests is said in the base, as the page says it (its
    // row holds quote: what that buys at the order's price), here and on the Orders screen; nothing to collect.
    open.block();
    let bid = open.model.orders.iter().find(|o| o.side == "BUY");
    let bid = bid.expect("her buy order").clone();
    let rests = base_floor(bid.remaining, bid.price);
    assert!((1_9999..=2_0000).contains(&rests), "{rests} of {bid:?}");
    let row = resting_row(&open, bid.id);
    assert_eq!(
        cells(&row)[2..],
        [
            "Buy",
            cells(&row)[3],
            &model::amount(rests, 4, 4)[..],
            "issuer.#1",
            "—"
        ],
        "{}",
        open.text()
    );
    open.press("2");
    let row = open.line("Buy ");
    assert_eq!(
        cells(&row)[3..7],
        [
            &model::amount(rests, 4, 4)[..],
            "issuer.#1",
            "0",
            "issuer.#1"
        ],
        "{row}"
    );
    open.press("4");
    open.host.act("bob", take(1, 1, 6_0000, 1, 1_000)).unwrap();
    open.block();
    // SHOWN = PAID: what the row of each says is to collect is what its cancel pays (all its generation is
    // due, each being alone in its own).
    let paid = |side: &str| {
        let order = open
            .model
            .orders
            .iter()
            .find(|o| o.side == side)
            .unwrap_or_else(|| panic!("her {side} order: {:?}", open.model.orders));
        assert!(order.claimable > 0, "{order:?}");
        assert_eq!(
            Some(order.claimable),
            open.host.chain.model.order_pays(order.id),
            "the row and the cancel: {order:?}"
        );
        order.claimable
    };
    let (base, quote) = (
        model::amount(paid("BUY"), 4, 4),
        model::amount(paid("SELL"), 2, 2),
    );
    let to_collect = base.clone();
    // (A buy order's row: what rests of it and what is to collect are both of the base.)
    let bid = open
        .model
        .orders
        .iter()
        .find(|o| o.side == "BUY")
        .unwrap()
        .clone();
    let row = resting_row(&open, bid.id);
    let row = cells(&row);
    assert_eq!(
        [&row[2..3], &row[4..]].concat(),
        [
            "Buy",
            &model::amount(base_floor(bid.remaining, bid.price), 4, 4)[..],
            "issuer.#1",
            &to_collect[..],
            "issuer.#1"
        ],
        "{}",
        open.text()
    );
    open.host.intent("cancel_all", psio::to_pssz(&(1u32,)));
    open.block();
    let shown = lines(&open.model);
    let at = |with: &str| shown.iter().position(|l| l.contains(with)).unwrap();
    assert_eq!(
        cells(&shown[at(model::PAID_OUT_ALL)])[2..],
        [
            "Cancelled",
            "orders",
            "paid",
            "out",
            "issuer.#1/issuer.#2",
            &format!("+{base}")[..],
            "issuer.#1",
            "—"
        ],
        "{}",
        open.text()
    );
    // (The other token it paid, under the first.)
    assert_eq!(
        cells(&shown[at(model::PAID_OUT_ALL) + 1]),
        [&format!("+{quote}")[..], "issuer.#2"],
        "{}",
        open.text()
    );
    assert!(
        open.model.orders.is_empty() && !open.text().contains("Open order"),
        "{}",
        open.text()
    );
    // Newest first: the sum of the cancel above the order's own payout.
    assert!(at(model::PAID_OUT_ALL) < at(&format!("{} {number}", model::PAID_OUT)));
}

/// HER HISTORY MAY LACK HER LAST ACTION (the exchange's index had not taken its record when her lines were
/// read): the screen is marked as a picture that is not live is, and does not say "none"; `r` reads it again.
/// Nothing reads it by itself: a block that is heard of afterwards changes neither the screen nor the mark.
#[test]
fn a_history_that_may_lack_her_last_action_says_not_live_and_r_reads_it_again() {
    let mut open = Open::new();
    open.press("4");
    assert!(
        open.text().ends_with("  No history yet") && !open.text().contains("Not live"),
        "{}",
        open.text()
    );
    // The index stands still: it takes no record. She sells 1 at the market, by keys.
    open.host.chain.index_stopped = true;
    open.keys("1 Enter s t").typed("1").press("Tab").typed("1");
    open.press("Enter");
    assert_eq!(open.sent(), ["take"]);
    open.block();
    open.keys("Esc Esc 4");
    assert_eq!(open.model.screen, Screen::History);
    assert_eq!(
        lines(&open.model)[1],
        "Not live   r   Refresh",
        "{}",
        open.text()
    );
    assert!(
        !open.text().contains("No history yet") && !open.text().contains(model::SOLD),
        "her trade is done and its line is not here: the screen does not say none\n{}",
        open.text()
    );
    // `r` reads her lines again, once (the index still stands: nothing more is there).
    open.host.reads_taken();
    open.press("r");
    let reads = open.host.reads_taken();
    assert_eq!(
        reads.iter().filter(|r| r.contains("history(")).count(),
        1,
        "{reads:?}"
    );
    assert_eq!(lines(&open.model)[1], "Not live   r   Refresh");
    // The index runs again and later blocks are heard of: nothing is read for it, and the screen says what
    // it said.
    open.host.chain.index_stopped = false;
    open.block();
    open.block();
    let reads = open.host.reads_taken();
    assert!(
        !reads.iter().any(|r| r.contains("history(")),
        "no block reads her lines again: {reads:?}"
    );
    assert!(
        lines(&open.model)[1] == "Not live   r   Refresh" && !open.text().contains(model::SOLD),
        "{}",
        open.text()
    );
    // `r`: her line is there and the mark is gone.
    open.press("r");
    assert!(
        open.text().contains(model::SOLD) && !open.text().contains("Not live"),
        "{}",
        open.text()
    );
}

#[test]
fn balances_deposit_through_the_wallet_and_withdraw() {
    let mut open = Open::new();
    open.press("3");
    let row = open.line("issuer.#1 ");
    assert_eq!(
        cells(&row),
        ["›", "issuer.#1", "100,000", "0", "0", "50,000"]
    );
    open.press("d");
    assert!(
        open.text().contains("Deposit issuer.#1")
            && open.line("In wallet").contains("50,000 issuer.#1"),
        "{}",
        open.text()
    );
    open.press("Enter");
    assert_eq!(open.model.message, "Enter an amount");
    open.typed("60000").press("Enter");
    assert_eq!(open.model.message, "Not enough balance");
    assert_eq!(open.asked, 0, "more than the wallet holds is not asked for");
    // The wallet must ask the person first, and this terminal is shown no view of the wallet's: the call ends
    // in the wallet's own words, and they are what is said. Nothing is sent.
    open.host.wallet.approve = false;
    open.keys("Backspace Backspace Backspace Backspace Backspace")
        .typed("12.5")
        .press("Enter");
    assert_eq!(
        open.model.message,
        "Wallet needs your OK: @ex wants to move 12.5000 issuer.#1.",
        "{}",
        open.text()
    );
    assert!(
        open.text().contains(&open.model.message) && open.model.screen == Screen::Fund,
        "{}",
        open.text()
    );
    assert!(open.sent().is_empty());
    assert_eq!(
        open.host.wallet.waiting().len(),
        1,
        "the request is on the wallet's record"
    );
    // The person allows it in the wallet, and asks again: the row is opened and the wallet's transfer sent, in one.
    open.host.wallet.approve = true;
    open.press("Enter");
    assert_eq!(open.sent(), ["open", "pay"]);
    assert!(open.host.wallet.waiting().is_empty());
    assert_eq!(
        (open.model.screen, open.model.message.as_str()),
        (Screen::Balances, "Deposited")
    );
    assert_eq!(
        cells(&open.line("issuer.#1 "))[2],
        "100,000",
        "not before the chain says so"
    );
    open.block();
    assert_eq!(cells(&open.line("issuer.#1 "))[2], "100,012.5");
    open.press("w").typed("0.5").press("Enter");
    assert_eq!(open.model.message, "Withdrawn");
    open.block();
    assert_eq!(cells(&open.line("issuer.#1 "))[2], "100,012");
    // History says both, newest first.
    open.host.block_after(2);
    open.press("4");
    let said: Vec<String> = lines(&open.model)
        .iter()
        .filter(|l| l.contains("issuer.#1"))
        .map(|l| cells(l)[2..].join(" "))
        .collect();
    // (Neither is a trade: no price.)
    assert_eq!(
        said,
        ["Withdraw −0.5 issuer.#1 —", "Deposit +12.5 issuer.#1 —"],
        "{}",
        open.text()
    );
}

#[test]
fn a_list_that_could_not_be_read_says_why_and_is_not_shown_as_an_empty_one() {
    // The history, where the node could not finish the read of the person's transfers (`MockTokens::ends`).
    let mut host = Host::with_market();
    host.chain.tokens.ends = Some(ENDED.into());
    let mut open = Open::over(host, "alice");
    open.press("4");
    let last = |open: &Open| lines(&open.model).last().cloned().unwrap_or_default();
    // Marked "Not available", with the key that asks again: never "none", and no word of what the node said.
    assert_eq!(
        last(&open),
        "  Not available   r   Refresh",
        "{}",
        open.text()
    );
    assert!(
        !open.text().contains("No history yet") && !open.model.history_known,
        "{}",
        open.text()
    );
    assert!(
        !open.text().contains("refused")
            && !open.text().contains(ENDED)
            && !open.text().contains("500"),
        "{}",
        open.text()
    );
    // ANY failure of that read, and not those words: the same mark whatever fails it.
    assert!(
        open.model
            .unread
            .iter()
            .any(|(screen, why)| *screen == Screen::History && why.contains(ENDED)),
        "the words are kept, and read by nothing: {:?}",
        open.model.unread
    );
    // The key asks again: the node is asked once more, and where it answers now the rows are shown (here: none).
    let asked = open.host.chain.tokens.calls;
    open.press("r");
    assert_eq!(
        open.host.chain.tokens.calls - asked,
        1,
        "Refresh asks for the history again"
    );
    assert_eq!(
        last(&open),
        "  Not available   r   Refresh",
        "it is refused again: {}",
        open.text()
    );
    open.host.chain.tokens.ends = None;
    open.press("r");
    assert!(
        open.text().ends_with("  No history yet") && !open.text().contains("Not available"),
        "an answer with no rows is none: {}",
        open.text()
    );
    // The balances, where the wallet cannot say what the exchange holds: its words, on that screen. Her
    // open order is shown all the same: it is the exchange's own to say.
    const WORDS: &str = "the wallet could not read what the exchange holds";
    let mut host = Host::with_market();
    host.wallet.fail_held = Some(WORDS.into());
    host.act("alice", limit(1, 0, 2_000, 150, 100)).unwrap();
    host.block();
    let mut open = Open::over(host, "alice");
    assert!(
        !open.text().contains(WORDS),
        "the list of markets is no screen of hers: {}",
        open.text()
    );
    open.press("2");
    assert_eq!(
        cells(&open.line("Buy"))[..4],
        ["›", "issuer.#1/issuer.#2", "Buy", "150.00"],
        "{}",
        open.text()
    );
    assert!(!open.text().contains(WORDS), "{}", open.text());
    open.press("3");
    assert_eq!(last(&open), format!("  {WORDS}"), "{}", open.text());
    assert!(
        !open.text().contains("issuer.#1 "),
        "no balance is made up: {}",
        open.text()
    );
    // It is NOT LIVE, by the answer's own word (`followed`). The wallet's query stands, and when the wallet
    // can say the rows it does: the balances, and live, with no key pressed.
    assert!(
        open.text().contains("Not live   r   Refresh"),
        "{}",
        open.text()
    );
    open.host.wallet.fail_held = None;
    open.block();
    assert_eq!(
        cells(&open.line("issuer.#1 "))[..3],
        ["›", "issuer.#1", "100,000"],
        "{}",
        open.text()
    );
    assert!(
        !open.text().contains(WORDS) && !open.text().contains("Not live"),
        "{}",
        open.text()
    );
}

#[test]
fn the_pool_is_entered_with_the_shares_the_preview_says_and_left_by_shares() {
    let mut open = Open::new();
    open.keys("Enter p");
    assert_eq!(open.model.screen, Screen::Pool);
    assert!(
        open.line("Pool size")
            .contains("1,000 issuer.#1 + 200,000 issuer.#2"),
        "{}",
        open.text()
    );
    assert_eq!(cells(&open.line("Your shares")), ["Your", "shares", "0"]);
    open.press("e").typed("10").press("Tab").typed("2000");
    let preview = open
        .model
        .pool
        .entered
        .clone()
        .expect("the plugin's preview");
    assert!(
        preview.shares > 0
            && open.line("Shares").contains(
                &preview
                    .shares
                    .to_string()
                    .chars()
                    .rev()
                    .take(3)
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect::<String>()
            )
    );
    open.press("Enter");
    assert_eq!(
        (open.sent(), open.model.message.as_str()),
        (vec!["enterPool".to_string()], "Entered")
    );
    // Sent with the preview's shares as the least to take: fewer is refused by the service, never taken.
    let sent = open
        .host
        .applied
        .iter()
        .flatten()
        .find_map(|s| {
            if let Step::Ex(method, data) = s {
                model_action(method, data).ok()
            } else {
                None
            }
        })
        .unwrap();
    assert!(
        matches!(sent, Action::EnterPool { at_least, .. } if at_least == preview.shares),
        "{sent:?}"
    );
    open.block();
    let held = open.host.chain.model.ledger.balance(
        &Address::spot("alice"),
        open.host.chain.model.markets[&1].share_token,
    );
    assert_eq!(
        held, preview.shares,
        "what the preview said is what the service gave"
    );
    assert!(open.text().contains("Your part"), "{}", open.text());
    // Leaving: more than is held is refused here; what is held leaves.
    open.press("x")
        .typed(&(held + 1).to_string())
        .press("Enter");
    assert_eq!(open.model.message, "More than your shares");
    open.press("Backspace").press("Backspace").press("Enter");
    assert_eq!(open.sent(), ["enterPool", "exitPool"]);
    open.block();
    let left = open.host.chain.model.ledger.balance(
        &Address::spot("alice"),
        open.host.chain.model.markets[&1].share_token,
    );
    assert_eq!(left, held - (held + 1) / 100);
    // THE HISTORY HAS BOTH, each with what was pooled of each token, the second under the first: an entry
    // paid it out of her exchange balance (−), an exit was paid it (+). Newest first.
    open.keys("Esc Esc 4");
    open.block();
    let pooled: Vec<(String, Option<u64>, Option<u64>)> = open
        .model
        .history
        .iter()
        .map(|e| (e.what.clone(), e.base, e.quote))
        .collect();
    let [(exit, Some(out_base), Some(out_quote)), (enter, Some(in_base), Some(in_quote))] =
        &pooled[..]
    else {
        panic!("her two lines: {pooled:?}")
    };
    assert_eq!((exit.as_str(), enter.as_str()), ("EXIT", "ENTER"));
    assert_eq!(
        (*in_base, *in_quote),
        preview.paid_in,
        "what the preview said would be paid in"
    );
    let shown = lines(&open.model);
    let at = |with: &str| shown.iter().position(|l| l.contains(with)).unwrap();
    assert!(at("Exit pool") < at("Enter pool"), "{}", open.text());
    for (word, sign, base, quote) in [
        ("Enter pool", "−", *in_base, *in_quote),
        ("Exit pool", "+", *out_base, *out_quote),
    ] {
        assert_eq!(
            cells(&shown[at(word)])[2..],
            [
                word.split(' ').next().unwrap(),
                "pool",
                "issuer.#1/issuer.#2",
                &format!("{sign}{}", model::amount(base, 4, 4))[..],
                "issuer.#1",
                "—"
            ],
            "{}",
            open.text()
        );
        assert_eq!(
            cells(&shown[at(word) + 1]),
            [
                &format!("{sign}{}", model::amount(quote, 2, 2))[..],
                "issuer.#2"
            ],
            "{}",
            open.text()
        );
    }
}

/// TWO TOKENS FAR APART IN PLACES AND IN WORTH: token 1 has 4 places, token 2 has 8 and one of it pays for about
/// 81,000 of token 1 (alice's pool: 1,000,000 against 12.34). alice has 12.78345678 of token 2 left.
fn far_apart() -> Open {
    let mut ledger = Ledger::default();
    for (id, precision, each) in [(1u32, 4u8, 20_000_000_000u64), (2, 8, 2_512_345_678)] {
        ledger
            .create(
                id,
                Token {
                    precision,
                    flags: flags::LISTABLE,
                    may_proxy: 0,
                    issuer: "issuer".into(),
                    supply: 0,
                    denies_ex: false,
                },
            )
            .unwrap();
        ledger.accepted.insert(id);
        for person in ["alice", "bob"] {
            ledger
                .issue(&Address::spot(person), id, each, terms::SPOT)
                .unwrap();
        }
    }
    let mut host = Host::on(ledger);
    host.chain
        .act(
            "alice",
            &Action::CreateMarket {
                base: 1,
                quote: 2,
                base_amount: 10_000_000_000,
                quote_amount: 1_234_000_000,
                fee_ppm: 3000,
                base_name: String::new(),
                quote_name: String::new(),
            },
        )
        .unwrap();
    host.block();
    Open::over(host, "alice")
}

#[test]
fn two_tokens_far_apart_in_places_and_in_worth_are_read_to_their_last_digit() {
    let mut open = far_apart();
    // THE PRICE, 12.34 / 1,000,000: four digits that say something. (Five places say 0.00001 of every price near it.)
    assert_eq!(
        cells(&open.line("issuer.#1/issuer.#2"))[..3],
        ["›", "issuer.#1/issuer.#2", "0.00001234"]
    );
    // A bid of 30 at a price typed with all its places: where it rests, and what it holds, to the last place of token 2.
    open.keys("Enter b");
    open.typed("30").press("Tab").typed("0.00000987");
    assert_eq!(
        open.model.order.price, "0.00000987",
        "the price is typed whole"
    );
    let grid = cells(&open.line("Rests at"))[2].parse::<f64>().unwrap();
    assert!(
        grid <= 0.00000987 && grid > 0.00000985,
        "{}",
        open.line("Rests at")
    );
    open.press("Enter");
    assert_eq!(open.model.message, "Order placed");
    open.block();
    let held = open
        .host
        .chain
        .model
        .levels
        .values()
        .next()
        .unwrap()
        .gens
        .values()
        .next()
        .unwrap()
        .r;
    assert!(
        held > 29_000 && held < 30_000 && held % 10_000 != 0,
        "{held}: 30 at about 0.0000098 is some 0.000295 of token 2"
    );
    open.press("Esc");
    assert_eq!(open.model.screen, Screen::Market);
    // (The book says it in the base, as the page does: what the quote held buys at the level's price, to the
    // base's last place. It was held rounded up, so that is the 30 typed or an atom over.)
    let level = open.model.market.as_ref().unwrap().book[0].clone();
    assert_eq!((level.0.as_str(), level.2), ("BUY", held));
    let buys = base_floor(held, level.1);
    assert!((300_000..=300_001).contains(&buys), "{buys}");
    let bid = open
        .text()
        .lines()
        .find(|l| l.contains("issuer.#1") && l.contains("0.0000098"))
        .map(str::to_string)
        .unwrap_or_else(|| open.text());
    assert_eq!(
        cells(&bid)[1..],
        [&model::amount(buys, 4, 4)[..], "issuer.#1"],
        "{}",
        open.text()
    );
    // bob sells 50 to the pool: the tape says the price with its digits.
    open.host
        .act("bob", take(1, 1, 500_000, 1, 1_000_000_000))
        .unwrap();
    open.block();
    let trade = open.line("Sell ");
    assert!(
        cells(&trade)
            .iter()
            .any(|c| c.starts_with("0.0000123") && c.len() == 10)
            && trade.trim_end().ends_with(" 50"),
        "{trade}\n{}",
        open.text()
    );
    // BALANCES: what is left of token 2 and what the bid holds, each to its last place.
    open.press("Esc").press("3");
    let spot = 2_512_345_678 - 1_234_000_000 - held;
    assert_eq!(
        cells(&open.line("issuer.#2 "))[..3],
        [
            "issuer.#2",
            &model::amount(spot, 8, 8)[..],
            &model::amount(held, 8, 8)[..]
        ]
    );
    assert!(
        model::amount(spot, 8, 8).len() > 9,
        "{}",
        model::amount(spot, 8, 8)
    );
    // THE POOL: its size, in both tokens' own places.
    open.keys("1");
    open.keys("Enter p");
    let pool = open
        .host
        .chain
        .model
        .markets
        .values()
        .next()
        .unwrap()
        .clone();
    let size = open.line("Pool size");
    assert!(
        size.contains(&format!(
            "+ {} issuer.#2",
            model::amount(pool.y + pool.fy, 8, 8)
        )),
        "{size}"
    );
    assert!(model::amount(pool.y + pool.fy, 8, 8).len() > 8, "{size}");
}

#[test]
fn nobody_signed_in_sees_the_markets_and_nothing_of_a_person() {
    let mut open = Open::over(Host::with_market(), "");
    assert!(open.text().contains("issuer.#1/issuer.#2"));
    assert!(
        !open.opened.contains(&Slot::Mine),
        "no query of a person is opened"
    );
    for tab in ["2", "3", "4"] {
        assert!(
            open.press(tab).text().ends_with("  Sign in"),
            "{}",
            open.text()
        );
    }
    assert!(!open.opened.contains(&Slot::History));
    open.keys("1 Enter b")
        .typed("1")
        .press("Tab")
        .typed("19")
        .press("Enter");
    assert_eq!(open.model.message, "Sign in");
    assert!(open.sent().is_empty());
    assert!(open.line("Available").ends_with("—"));
}

#[test]
fn a_view_that_is_not_live_says_so_and_reads_again_only_when_the_person_says() {
    let mut host = Host::with_market();
    host.follows = false;
    let mut open = Open::over(host, "alice");
    open.press("Enter");
    assert!(
        open.text().contains("Not live   r   Refresh"),
        "{}",
        open.text()
    );
    open.host.reads_taken();
    open.host.subscribed_taken();
    open.host
        .act("bob", take(1, 0, 5_0000, 3_000, 100))
        .unwrap();
    open.block();
    open.host.wait(600_000);
    open.sync();
    assert!(
        open.text().contains("No trades yet"),
        "nothing arrives by itself"
    );
    assert!(
        open.host.reads_taken().is_empty() && open.host.subscribed_taken().is_empty(),
        "and nothing is read for it"
    );
    open.press("r");
    assert!(!open.text().contains("No trades yet"), "{}", open.text());
    assert!(open.text().contains("Not live"));
    // The node has a place again. Nothing is asked of it by itself (no timer asks again): the person's next
    // press subscribes, and the words go; from then on it follows by itself.
    open.host.place();
    open.sync();
    open.press("r");
    assert!(!open.text().contains("Not live"), "{}", open.text());
    open.host.reads_taken();
    open.host
        .act("bob", take(1, 0, 5_0000, 3_000, 100))
        .unwrap();
    let before = open.text();
    open.block();
    open.block();
    assert!(open.text() != before, "live again");
    assert_eq!(
        open.host.reads_taken(),
        Vec::<String>::new(),
        "by events: nothing is read"
    );
}

#[test]
fn a_screen_opens_only_the_queries_it_shows_and_withdraws_them_when_left() {
    let mut open = Open::new();
    let slots = |open: &Open| open.watches.iter().map(|w| w.0).collect::<Vec<_>>();
    assert_eq!(slots(&open), [Slot::List, Slot::Mine]);
    open.press("Enter");
    assert_eq!(slots(&open), [Slot::List, Slot::Mine, Slot::Market]);
    open.press("b").typed("1");
    assert_eq!(
        slots(&open),
        [Slot::List, Slot::Mine, Slot::Market],
        "no price yet: no preview is asked for"
    );
    open.press("Tab").typed("19");
    assert_eq!(
        slots(&open),
        [
            Slot::List,
            Slot::Mine,
            Slot::Market,
            Slot::Price,
            Slot::Quote
        ]
    );
    open.keys("Esc Esc 4");
    assert_eq!(slots(&open), [Slot::List, Slot::Mine, Slot::History]);
    assert!(open.text().ends_with("  No history yet"), "{}", open.text());
    open.press("1");
    assert_eq!(slots(&open), [Slot::List, Slot::Mine]);
    // A screen shown again is what the plugin holds: opening it reads nothing of the node again.
    open.host.reads_taken();
    open.keys("Enter Esc Enter");
    assert!(open.host.reads_taken().is_empty());
}

#[test]
fn the_words_are_the_pages() {
    assert_eq!(
        [
            model::amount(1, 4, 4),
            model::amount(12_345_678, 4, 2),
            model::amount(1_000_0000, 4, 4)
        ],
        ["0.0001", "1,234.56", "1,000"]
    );
    assert_eq!(
        [model::fixed(1234.5, 2), model::fixed(0.000123, 5)],
        ["1,234.50", "0.00012"]
    );
    // A printed price is rounded to the places shown, never cut.
    assert_eq!(
        [
            model::places("1234.56789", 3),
            model::places("20", 3),
            model::places("0.5", 0),
            model::places("999.995", 2),
            model::places("1.0449", 2)
        ],
        ["1,234.568", "20.000", "1", "1,000.00", "1.04"]
    );
    assert_eq!(
        [
            model::clean("0012.3.4x", 2),
            model::clean(".5", 4),
            model::clean("7.123", 0)
        ],
        ["12.34", "0.5", "7123"]
    );
    assert_eq!(model::atoms("12.5", 4), 125_000);
    assert_eq!(
        [
            model::clock(1_800_000_000 + 3_661),
            model::short_stamp(1_781_000_000)
        ],
        ["09:01:01", "06-09 10:13"]
    );
    // What both views say in the same words: read from the page's source.
    let source = |name: &str| {
        std::fs::read_to_string(format!("{}/../ui/src/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    };
    let page = [
        "view.ts",
        "app.tsx",
        "components/account.tsx",
        "components/dialogs.tsx",
        "components/form.tsx",
        "components/market.tsx",
        "components/charts.tsx",
    ]
    .map(source)
    .join("\n");
    // The terminal's screens, walked.
    let mut open = Open::new();
    let mut said = open.text();
    open.host.intent(
        "place_limit",
        psio::to_pssz(&(api::OrderInput {
            market: 1,
            mode: "SPOT".into(),
            side: "SELL".into(),
            amount: 4_0000,
            limit: api::RatioInput {
                quote: 205,
                base: 100,
            },
            kind: "STANDARD".into(),
            expires: Some(open.host.chain.time + 60),
            auto: false,
        },)),
    );
    open.host.act("bob", take(1, 0, 20_0000, 1_000, 1)).unwrap();
    // (A trade of her own: the history has a line.)
    open.host
        .act("alice", take(1, 0, 1_0000, 1_000, 1))
        .unwrap();
    open.block();
    for keys in [
        "Enter",
        "b",
        "1",
        "Tab",
        "1 9",
        "Enter",
        "k",
        "t",
        "1 Tab 9 9 9",
        "Esc",
        "p",
        "e",
        "5",
        "Esc",
        "x",
        "Esc Esc Esc",
        "2",
        "3",
        "d",
        "Enter",
        "Esc",
        "w",
        "Esc",
        "4",
    ] {
        said += "\n";
        said += &open.keys(keys).text();
    }
    // (Her lines are read as of the block of her last action: the history is shown when the node has
    // finished that block.)
    said += "\n";
    said += &open.block().text();
    open.host.wait(61_000);
    open.sync();
    said += &open.press("2").text();
    for words in [
        "Order book",
        "Sellers",
        "Buyers",
        "Trades",
        "Price",
        "Amount",
        "Volume",
        "High",
        "Low",
        "Buy",
        "Sell",
        "Pool",
        "Limit",
        "Market",
        "Standard",
        "Post only",
        "Rests at",
        "Available",
        "You pay",
        "Fee",
        "Order placed",
        "Enter pool",
        "Exit pool",
        "Pool size",
        "Your shares",
        "Shares",
        "Side",
        "Amount left",
        "To collect",
        "Expires",
        "Expired: cancel?",
        "Cancel",
        "Collect",
        "Token",
        "In orders",
        "In wallet",
        "Deposit",
        "Withdraw",
        "Enter an amount",
        "Time",
        "What",
        "Open order",
        model::BOUGHT,
    ] {
        assert!(page.contains(words), "the page does not say: {words}");
        assert!(
            said.contains(words),
            "the terminal does not say: {words}\n{said}"
        );
    }
    // (Said only with shares held or after an action: the tests above walk there.)
    for words in [
        "Your part",
        "You get",
        "You receive",
        "Returned",
        "Collected",
        "Order cancelled",
        model::CANCELLED_ALL,
        model::CANCELLED_MORE,
        "More orders are still open. Press Cancel all again.",
        "Cancel all",
        model::SOLD,
        model::PAID_OUT,
        model::PAID_OUT_ALL,
        "Not live",
        "Not available",
        "Refresh",
        "No open orders",
        "No history yet",
        "No trades yet",
        "No orders",
        "Enter a worst price",
        "Sign in",
    ] {
        assert!(page.contains(words), "the page does not say: {words}");
    }
    // Words of refusal and of history kinds: the page's own tables, entry for entry.
    for refused in [
        "no order",
        "would cross",
        "insufficient funds",
        "order too small",
        "filled too little",
        "nothing done",
        "too many orders",
        "insufficient shares",
        "pool too small",
    ] {
        assert!(
            page.contains(&format!("\"{refused}\": \"{}\"", model::words(refused))),
            "the page's words for: {refused}"
        );
    }
    // The exchange's refusal that names an amount of collateral is never said with its atoms as they came.
    assert_eq!(
        [
            model::words("needs more collateral: 12345"),
            model::words("needs more collateral: soon")
        ],
        ["More collateral needed", "Needs more collateral: soon"]
    );
    for what in ["DEPOSIT", "WITHDRAW", "ENTER", "EXIT"] {
        assert!(
            page.contains(&format!("{what}: \"{}\"", model::what_word(what))),
            "the page's word for: {what}"
        );
    }
    // No word of how it is made is on any screen.
    for inside in [
        "pssz",
        "pql",
        "plugin",
        "query",
        "subscription",
        "atoms",
        "seq",
        "block",
        "event",
        "generation",
    ] {
        assert!(
            !said.to_lowercase().contains(inside),
            "the terminal says: {inside}\n{said}"
        );
    }
    let _ = state::APPLIED;
}

/// The scenario of the width tests: alice with a line of every kind the history has here, an order that the app
/// cancels at its time with proceeds to collect, and a buy order.
fn a_full_view() -> Open {
    let mut open = Open::new();
    // Orders of both sides traded into and cancelled in one: the line with both tokens' sums.
    her_order(&mut open, "SELL", 4_0000, 205);
    open.host.act("bob", take(1, 0, 14_0000, 1_000, 1)).unwrap();
    open.host.act("bob", take(1, 0, 1_0000, 1_000, 1)).unwrap();
    her_order(&mut open, "BUY", 2_0000, 204);
    open.host.act("bob", take(1, 1, 6_0000, 1, 1_000)).unwrap();
    open.block();
    open.host.intent("cancel_all", psio::to_pssz(&(1u32,)));
    open.block();
    // A trade of her own; then the two that rest, one of them with a time and the permission.
    open.host
        .act("alice", take(1, 0, 1_0000, 1_000, 1))
        .unwrap();
    let ends = open.host.chain.time + 3_600;
    open.host.intent(
        "place_limit",
        psio::to_pssz(&(api::OrderInput {
            market: 1,
            mode: "SPOT".into(),
            side: "SELL".into(),
            amount: 1_234_5678,
            limit: api::RatioInput {
                quote: 230,
                base: 100,
            },
            kind: "STANDARD".into(),
            expires: Some(ends),
            auto: true,
        },)),
    );
    open.host.act("bob", take(1, 0, 80_0000, 1_000, 1)).unwrap();
    her_order(&mut open, "BUY", 2_0000, 150);
    open.block();
    open
}

/// The cells of a list's line: its columns stand two spaces apart or more, and a cell holds single spaces at
/// the most.
fn columns(line: &str) -> Vec<String> {
    let cells = line.split("  ").map(str::trim);
    cells.filter(|c| !c.is_empty()).map(String::from).collect()
}

/// The list whose head begins with `first` (or, where that column gave way, with the name after the `|`), as
/// the screen shown draws it in a terminal `cols` wide: its head and its rows. (Not the words said UNDER an
/// order's row, which are no row of the list: four spaces in.)
fn list(open: &mut Open, cols: u16, first: &str) -> Vec<String> {
    open.model.cols = cols;
    let shown = lines(&open.model);
    let heads: Vec<String> = first.split('|').map(|h| format!("  {h}")).collect();
    let at = shown
        .iter()
        .position(|l| heads.iter().any(|h| l.starts_with(h)));
    let at = at.unwrap_or_else(|| panic!("no list of {first}:\n{}", shown.join("\n")));
    let rows = shown[at..].iter().take_while(|l| !l.is_empty());
    rows.filter(|l| !l.starts_with("    ") || l.starts_with("     "))
        .cloned()
        .collect()
}

/// THE LIST IS DRAWN AT EVERY WIDTH from its own down to 20 columns: the columns named `lesser` give way in
/// that order, whole, each exactly when the list no longer fits with it, and no other column ever does; no
/// cell that stays is cut.
fn gives_way(open: &mut Open, first: &str, lesser: &[&str]) {
    let wide = list(open, 0, first);
    let heads = columns(&wide[0]);
    let widest = wide.iter().map(|l| l.chars().count()).max().unwrap();
    let (mut gone, mut before) = (0, widest);
    for cols in (20..=widest as u16 + 1).rev() {
        let at = list(open, cols, first);
        let width = at.iter().map(|l| l.chars().count()).max().unwrap();
        let head = columns(&at[0]);
        let n = heads.len() - head.len();
        assert!(n <= lesser.len(), "{first} at {cols}: {head:?}");
        let kept = |h: &&String| !lesser[..n].contains(&h.as_str());
        let kept: Vec<String> = heads.iter().filter(kept).cloned().collect();
        assert_eq!(head, kept, "{first} at {cols}: not the least needed first");
        // ONLY WHEN IT TAKES IT, AND ONLY AS MANY: the list fits, or nothing lesser is left to give way; and a
        // column gives way at the first width the list did not fit with it.
        assert!(
            width <= cols as usize || n == lesser.len(),
            "{first} at {cols}: {width} wide with lesser columns left"
        );
        if n != gone {
            assert_eq!(
                (n, before),
                (gone + 1, cols as usize + 1),
                "{first} at {cols}"
            );
        }
        (gone, before) = (n, width);
        // NO CELL IS CUT: a row's cells are whole cells of the same row drawn wide, in their order; and a row
        // that has every cell lost exactly the cells of the columns that gave way.
        assert_eq!(at.len(), wide.len(), "{first} at {cols}");
        for (row, was) in at.iter().zip(&wide).skip(1) {
            let (row, was) = (columns(row), columns(was));
            let mut rest = was.iter();
            for cell in &row {
                assert!(
                    rest.any(|w| w == cell),
                    "{first} at {cols}: {cell:?} of {was:?}"
                );
            }
            if was.len() == heads.len() {
                let whole = was.iter().zip(&heads);
                let whole = whole.filter(|(_, h)| !lesser[..n].contains(&h.as_str()));
                let whole: Vec<String> = whole.map(|(cell, _)| cell.clone()).collect();
                assert_eq!(row, whole, "{first} at {cols}");
            }
        }
    }
    assert_eq!(
        gone,
        lesser.len(),
        "{first}: never so narrow that all gave way"
    );
    open.model.cols = 0;
}

/// A TERMINAL OF 80 COLUMNS (and any other width). A list's columns are as wide as their widest cell; where
/// its rows are still wider than the terminal, WHOLE columns give way, the least needed first, in the page's
/// own order where it is narrow. An amount and an order's number are never cut in the middle; the columns
/// that hold what an order still has and what it paid never give way.
#[test]
fn in_a_narrow_terminal_whole_lesser_columns_give_way_and_no_amount_is_cut() {
    let mut open = a_full_view();
    let ends = open.model.orders.iter().find_map(|o| o.expires).unwrap();
    // THE RULE, list by list, at every width.
    open.press("1");
    gives_way(&mut open, "Market", &["Volume", "Today"]);
    open.press("2");
    gives_way(&mut open, "Market", &["Expires", "Side"]);
    open.press("3");
    gives_way(&mut open, "Token", &["In wallet", "In orders"]);
    open.press("4");
    gives_way(&mut open, "Open order", &["Side", "Price"]);
    gives_way(&mut open, "Time|What", &["Price", "Market", "Time"]);

    // AT 80 COLUMNS, with names as long as these (a pair of 19 letters), no line of a list screen is wider
    // than the terminal, and this is what gave way:
    open.model.cols = 80;
    let mut heads = Vec::new();
    for key in ["1", "2", "3", "4"] {
        open.press(key);
        for line in lines(&open.model) {
            assert!(line.chars().count() <= 80, "{key}: {line:?}");
        }
        let first = ["Market", "Market", "Token", "Open order"][key.parse::<usize>().unwrap() - 1];
        heads.push(columns(&list(&mut open, 80, first)[0]).join(" | "));
    }
    heads.push(columns(&list(&mut open, 80, "Time|What")[0]).join(" | "));
    assert_eq!(
        heads,
        [
            "Market | Price | Today | Volume",
            // (An order's time is said under its row instead: below.)
            "Market | Side | Price | Amount left | To collect",
            "Token | Available | In orders | To collect | In wallet",
            "Open order | Side | Price | Amount left | To collect",
            // (The average price of a trade.)
            "Time | What | Market | Amount",
        ]
    );
    // AN ORDER'S TIME IS NOT LOST with its column: its words stand under the order's row, before the words
    // of what the app does by itself, which stand there at any width.
    open.press("2");
    let shown = lines(&open.model);
    let row = shown.iter().position(|l| l.contains("Sell")).unwrap();
    let under = format!("cancels at {} {}", stamp(ends), model::WHILE_THIS_DEVICE);
    assert_eq!(shown[row + 1], format!("    {under}"), "{}", open.text());
    assert!(!open.line("Buy ").contains("—"), "{}", open.line("Buy "));
    assert!(
        !shown[row + 3].starts_with("    "),
        "an order with no time has nothing under it"
    );
    // (Wide enough, the time is in its column and only the app's own words are under the row.)
    open.model.cols = 0;
    let shown = lines(&open.model);
    assert!(
        shown[row].ends_with(&format!("cancels at {}", stamp(ends))),
        "{}",
        shown[row]
    );
    assert_eq!(shown[row + 1], format!("    {}", model::WHILE_THIS_DEVICE));

    // THE WIDTH IS THE TERMINAL'S, not the person's: another account signed in draws in the same width.
    open.model.cols = 80;
    open.model.signed_in("bob");
    assert_eq!(open.model.cols, 80);
}

/// WAITING IS NOT "NONE". While the history's first answer is still out, the screen says nothing of it: no
/// "No history yet", no mark, no key to press. The words come with the answer.
#[test]
fn a_history_whose_first_answer_is_still_out_says_nothing_of_it() {
    let mut open = Open::new();
    open.host.hold = vec!["read", "read_at"];
    open.press("4");
    assert_eq!(open.model.screen, Screen::History);
    assert!(open.host.held_out() > 0, "the history's read is out");
    let shown = lines(&open.model);
    assert_eq!(shown.len(), 2, "the tabs and nothing under them: {shown:?}");
    for words in [
        "No history yet",
        model::NOT_LIVE,
        model::NOT_AVAILABLE,
        "Refresh",
    ] {
        assert!(!open.text().contains(words), "{words}: {}", open.text());
    }
    open.host.answer_held();
    open.sync();
    assert_eq!(lines(&open.model)[2], "  No history yet", "{}", open.text());
}

/// AN ACCOUNT IS A NUMBER (long account names, gofractally/psibase#2608): a
/// name the coding does not hold is hashed, and the text of its number
/// (`#` and 13 characters) is another text of the same account. The view
/// is told who is signed in as text and holds the NUMBER: the same person
/// under the other text keeps what the view held of them; another account
/// keeps nothing of the one before; nobody is nobody.
#[test]
fn the_same_account_under_the_other_text_of_its_number_is_the_same_person_to_the_view() {
    let mut model = Model::default();
    model.signed_in("tkbznonku");
    model.message = "Placed".into();
    model.history_known = true;
    // The same number, as its text: nothing of the person's is dropped.
    model.signed_in("#lahl5g6q6hxia");
    assert_eq!(
        (model.message.as_str(), model.history_known),
        ("Placed", true),
        "the same account"
    );
    // Another account: nothing of the one before stays.
    model.signed_in("bob");
    assert_eq!((model.message.as_str(), model.history_known), ("", false));
    // Nobody: what was bob's is nobody's.
    model.message = "Placed".into();
    model.signed_in("");
    assert_eq!((model.message.as_str(), model.user), ("", 0));
}

/// alice's view over two markets whose creator gave short names. The first names both its tokens (BTC, USD).
/// The second names its base alone, and by ANOTHER name (XBT): a name is a market's own, said of the token
/// there and nowhere else; its quote has none there.
fn named_markets() -> Open {
    let mut host = Host::start();
    for (quote, quote_amount, base_name, quote_name) in [
        (QUOTE, 20_000_000, "BTC", "USD"),
        (OTHER, 5_000_000, "XBT", ""),
    ] {
        host.act(
            "carol",
            Action::CreateMarket {
                base: BASE,
                quote,
                base_amount: 10_000_000,
                quote_amount,
                fee_ppm: 3000,
                base_name: base_name.into(),
                quote_name: quote_name.into(),
            },
        )
        .unwrap();
    }
    host.block();
    Open::over(host, "alice")
}

/// The history's lines under its heading, each as its cells with one space between: a line's own without its
/// time and its price, a line under it as it stands.
fn history_said(open: &Open) -> Vec<String> {
    let shown = lines(&open.model);
    let head = shown
        .iter()
        .position(|l| l.contains("Time") && l.contains("What"))
        .unwrap_or_else(|| panic!("no history:\n{}", open.text()));
    shown[head + 1..]
        .iter()
        .map(|l| {
            let c = cells(l);
            // (A line's own begins with its time, "01-15 08:00", and ends with its price or a dash.)
            if c[0].len() == 5 && c[0].as_bytes()[2] == b'-' {
                c[2..c.len() - 1].join(" ")
            } else {
                c.join(" ")
            }
        })
        .collect()
}

/// A MARKET'S SHORT NAMES ARE WHAT ITS TOKENS ARE CALLED WHEREVER THE VIEW NAMES A TOKEN OF THAT MARKET: the
/// list, the market with its book, the order form and what it refuses, the pool, an open order, a line of the
/// history. A token the market gave no name is called what it was called before. A balance, a deposit and a
/// withdrawal are of no market: the token's own name.
#[test]
fn a_market_says_its_tokens_by_the_short_names_it_was_given_and_a_token_given_none_as_before() {
    let mut open = named_markets();
    // (The least a market order hands over, at one whole token: what is too small is said with the token.)
    open.host
        .act("ex", Action::SetMinTake { n: 10_000 })
        .unwrap();
    open.block();
    // THE LIST: a market is the pair of its names. The second market's quote has none there.
    assert_eq!(
        cells(&open.line("BTC/USD")),
        ["›", "BTC/USD", "200.00", "—", "—"]
    );
    assert_eq!(
        cells(&open.line("XBT/")),
        ["XBT/issuer.#3", "5,000.00", "—", "—"]
    );
    // bob offers 5 at 210.00 and carol buys 1: the day's volume is said in the base, by its name here.
    open.host.act("bob", limit(1, 1, 5_0000, 210, 100)).unwrap();
    open.host
        .act("carol", take(1, 0, 1_0000, 300, 100))
        .unwrap();
    open.block();
    open.block();
    assert_eq!(cells(&open.line("BTC/USD"))[3..], ["—", "1", "BTC"]);
    // THE MARKET: its heading, its price, its volume and its book.
    open.press("Enter");
    assert_eq!(open.model.screen, Screen::Market);
    let shown = lines(&open.model);
    assert!(shown.iter().any(|l| l == "  BTC/USD"), "{}", open.text());
    let price = open.line("Price ");
    assert_eq!(cells(&price)[2], "USD", "{price}");
    assert!(price.ends_with("Volume 1 BTC"), "{price}");
    let sellers = shown.iter().position(|l| l.trim() == "Sellers").unwrap();
    assert_eq!(cells(&shown[sellers + 1])[1..], ["5", "BTC"]);
    // WHAT IS TOO SMALL, with what is enough: of a market sale the base, of a market purchase the quote, of a
    // limit order the base at its price.
    open.keys("s t").typed("0.5").press("Tab").typed("15");
    assert!(
        open.text().contains("\n  Minimum 1 BTC\n"),
        "{}",
        open.text()
    );
    open.keys("Esc b t")
        .typed("0.004")
        .press("Tab")
        .typed("1000");
    assert!(
        open.text().contains("\n  Minimum 1 USD\n"),
        "{}",
        open.text()
    );
    open.keys("Esc b").typed("0.0005").press("Tab").typed("100");
    assert!(
        open.text()
            .contains("\n  Minimum 0.002 BTC at this price\n"),
        "{}",
        open.text()
    );
    // THE ORDER FORM: what is bought, what pays for it.
    open.keys("Esc b").typed("1.5").press("Tab").typed("190");
    assert!(
        open.text()
            .contains("Buy BTC   [Limit]  Market   Stop    Standard"),
        "{}",
        open.text()
    );
    assert_eq!(cells(&open.line("Amount "))[1..], ["1.5", "BTC"]);
    assert_eq!(cells(&open.line("› Price"))[3], "USD");
    assert_eq!(
        cells(&open.line("Available")),
        ["Available", "10,000,000", "USD"]
    );
    assert_eq!(cells(&open.line("You pay"))[3], "USD");
    open.press("Enter");
    assert_eq!(open.model.message, "Order placed");
    open.block();
    // THE POOL.
    open.keys("Esc p");
    assert_eq!(open.model.screen, Screen::Pool);
    assert!(
        lines(&open.model).iter().any(|l| l == "  BTC/USD   Pool"),
        "{}",
        open.text()
    );
    let size = open.line("Pool size");
    let size = cells(&size);
    assert_eq!((size[3], size[4], size[6]), ("BTC", "+", "USD"));
    // She buys 2 and sells 1 in each market.
    let mut takes = |market: u32, side: u8, worst: (u64, u64)| {
        let action = take(market, side, 1_0000 * (2 - side as u64), worst.0, worst.1);
        took(&open.host.act("alice", action).unwrap()).1
    };
    takes(1, 0, (300, 100));
    let sold = takes(1, 1, (1, 1_000));
    takes(2, 0, (1, 1));
    let sold_second = takes(2, 1, (1, 1_000_000));
    open.block();
    // HER OPEN ORDER: the market, what is left of it and what it would collect.
    open.keys("Esc Esc 2");
    let row = open.line("Buy");
    let row = cells(&row);
    assert_eq!(
        (row[1], &row[4..]),
        ("BTC/USD", &["1.5", "BTC", "0", "BTC", "—"][..]),
        "{}",
        open.text()
    );
    // A BALANCE IS OF NO MARKET: the token's own name. So is what is deposited.
    open.press("3");
    assert_eq!(cells(&open.line("issuer.#1 "))[..2], ["›", "issuer.#1"]);
    assert!(
        open.text().contains("\n  issuer.#2 ") && !open.text().contains("BTC"),
        "{}",
        open.text()
    );
    open.press("d").typed("12.5").press("Enter");
    assert_eq!(open.model.message, "Deposited");
    open.block();
    // THE HISTORY: a line of a market says its tokens by that market's names; the deposit by the token's own.
    open.host.block_after(2);
    open.press("4");
    let said = history_said(&open);
    assert_eq!(
        said,
        [
            "Deposit +12.5 issuer.#1".to_string(),
            format!(
                "Sold XBT/issuer.#3 +{} issuer.#3",
                model::amount(sold_second, 0, 0)
            ),
            "Bought XBT/issuer.#3 +2 XBT".into(),
            format!("Sold BTC/USD +{} USD", model::amount(sold, 2, 2)),
            "Bought BTC/USD +2 BTC".into(),
        ],
        "{}",
        open.text()
    );
    // (And her open order, over them: the market by its names, what is left in the base's.)
    let resting = open.line("BTC/USD #");
    assert_eq!(cells(&resting)[2..], ["Buy", row[3], "1.5", "BTC", "—"]);
    // THE SECOND MARKET: its base by the name given there, its quote as before.
    open.keys("1 Down Enter");
    assert!(
        lines(&open.model).iter().any(|l| l == "  XBT/issuer.#3"),
        "{}",
        open.text()
    );
    assert_eq!(cells(&open.line("Price "))[2], "issuer.#3");
}

/// What an action borrowed and what it paid back of a loan: its own transfers so marked.
fn lent(out: &ex_model::Outcome) -> (u64, u64) {
    let sum = |what: &str| -> u64 {
        out.transfers
            .iter()
            .filter(|t| t.data.w == what)
            .map(|t| t.amount)
            .sum()
    };
    (
        sum(ex_model::margin::transfer::BORROW.0),
        sum(ex_model::margin::transfer::REPAY.0),
    )
}

/// What an action of alice's did to her loan in market 1, by the chain's own rows: what it borrowed, what it
/// paid back, and how much of what it paid was interest (the payment less what the loan's own sum fell by).
struct Did {
    out: ex_model::Outcome,
    borrowed: u64,
    repaid: u64,
    interest: u64,
}

fn does(open: &mut Open, action: Action) -> Did {
    let principal = |open: &Open| {
        let positions = &open.host.chain.model.s2.margin.positions;
        positions
            .get(&("alice".to_string(), 1))
            .map_or(0, |p| p.principal)
    };
    let before = principal(open);
    let out = open.host.act("alice", action).unwrap();
    let (borrowed, repaid) = lent(&out);
    let interest = repaid - (before + borrowed - principal(open));
    open.block();
    Did {
        out,
        borrowed,
        repaid,
        interest,
    }
}

/// THE MARGIN ACCOUNT'S LINES OF THE HISTORY. Funds moved say where to. A trade that borrowed says, on a line
/// under it, what it borrowed. A loan made when an order was posted is a line that names the order, its amount
/// what was borrowed. An order that paid her something and paid the loan back says both: the payout, and under
/// it what was paid back and how much of that was interest. AN ORDER THAT PAID HER NOTHING, all it gave back
/// going to the loan, IS NO PAYOUT: its line is the payment, its amount what was paid back, and so for the
/// orders one "Cancel all" cancelled. The figures of a loan are of the token owed, said by its name in that
/// market. A spot trade has no such line.
#[test]
fn the_history_says_funds_moved_a_loan_and_a_payment_with_its_interest_in_the_tokens_owed() {
    let mut host = Host::start();
    host.act(
        "ex",
        Action::Two(ex_model::stage2::Action2::SetOpen { bits: 3 }),
    )
    .unwrap();
    // (1: 10,000 of token 1, here BTC, against 2,000,000.00 of token 2, which the market gave no name.)
    host.act(
        "carol",
        Action::CreateMarket {
            base: BASE,
            quote: QUOTE,
            base_amount: 100_000_000,
            quote_amount: 200_000_000,
            fee_ppm: 1000,
            base_name: "BTC".into(),
            quote_name: String::new(),
        },
    )
    .unwrap();
    host.block();
    let mut open = Open::over(host, "alice");
    let sell = |amount: u64, limit: (u64, u64)| {
        Action::PlaceLimit(OrderInput {
            market: 1,
            mode: 1,
            side: 1,
            amount,
            limit: Ratio {
                quote: limit.0,
                base: limit.1,
            },
            kind: 0,
        })
    };
    let order_of = |did: &Did| match &did.out.result {
        ex_model::Answer::Place(placed) => placed.order,
        other => panic!("{other:?}"),
    };
    let (market, token) = (1, QUOTE);
    // 200,000.00 into the market's margin account.
    let amount = 20_000_000;
    let moved_in = does(
        &mut open,
        Action::ToMargin {
            market,
            token,
            amount,
        },
    );
    // A short sale of 100 from it: the account holds none of the base, so the sale borrows it.
    let short = does(
        &mut open,
        Action::Take {
            market: 1,
            mode: 1,
            side: 1,
            amount: 1_000_000,
            worst_price: Ratio {
                quote: 1,
                base: 1_000,
            },
            at_least: 0,
        },
    );
    let (_, got, _, _) = took(&short.out);
    assert!(short.borrowed > 1_000_000, "{}", short.borrowed);
    // An order to sell 50 more at 225.00, which rests: its loan is made when it is posted.
    let first = does(&mut open, sell(500_000, (9, 4)));
    assert_eq!(first.borrowed, 500_000);
    // And one to sell 50 at 199.00, a little over the pool's price. Bob buys 90: through the pool and into
    // that order, which is left partly filled.
    let second = does(&mut open, sell(500_000, (199, 100)));
    open.host.act("bob", take(1, 0, 900_000, 1_000, 1)).unwrap();
    open.block();
    // Ten days on she cancels the first. It earned nothing, and what it gives back pays the loan, the interest
    // of the ten days in it: she is paid nothing.
    open.host.block_after(10 * 86_400);
    open.sync();
    let cancelled = does(
        &mut open,
        Action::Cancel {
            order: order_of(&first),
        },
    );
    assert!(
        cancelled.interest > 0 && cancelled.interest < cancelled.repaid,
        "{} of {}",
        cancelled.interest,
        cancelled.repaid
    );
    // A spot purchase.
    open.host
        .act("alice", take(1, 0, 50_000, 1_000, 1))
        .unwrap();
    open.block();
    // A day on she cancels the second: what it earned is paid to her margin account, and what it gives back
    // pays the loan.
    open.host.block_after(86_400);
    open.sync();
    let held = |open: &Open| {
        let ledger = &open.host.chain.model.ledger;
        ledger.balance(&Address::margin("alice", 1), QUOTE)
    };
    let before = held(&open);
    let paid = does(
        &mut open,
        Action::Cancel {
            order: order_of(&second),
        },
    );
    let earned = held(&open) - before;
    assert!(
        earned > 0 && paid.repaid > 0 && paid.repaid < second.borrowed && paid.interest > 0,
        "{earned}, {} of {}, {}",
        paid.repaid,
        second.borrowed,
        paid.interest
    );
    // Two more orders that rest, and a day on one "cancel all": neither earned anything.
    let third = does(&mut open, sell(200_000, (9, 4)));
    let fourth = does(&mut open, sell(300_000, (9, 4)));
    open.host.block_after(86_400);
    open.sync();
    let all = does(&mut open, Action::CancelAll { market: 1 });
    assert!(all.interest > 0 && all.interest < all.repaid);
    // Funds out of the margin account, twice: to her exchange balance (from there her own transfer takes them
    // to her wallet; no single action does both).
    let amount = 1_000_000;
    let out = does(
        &mut open,
        Action::ToSpot {
            market,
            token,
            amount,
        },
    );
    let amount = 2_000_000;
    let back = does(
        &mut open,
        Action::ToSpot {
            market,
            token,
            amount,
        },
    );
    // (No move paid anything back or borrowed: its line stands alone.)
    for moved in [&moved_in, &out, &back] {
        assert_eq!((moved.borrowed, moved.repaid), (0, 0));
    }
    open.press("4");
    assert_eq!(open.model.screen, Screen::History);
    let btc = |atoms: u64| model::amount(atoms, 4, 4);
    assert_eq!(
        history_said(&open),
        [
            "Moved to spot BTC/issuer.#2 −20,000 issuer.#2".to_string(),
            "Moved to spot BTC/issuer.#2 −10,000 issuer.#2".into(),
            // (The orders one "cancel all" cancelled paid her nothing: the line is the payment.)
            format!(
                "Repaid from cancelled orders BTC/issuer.#2 −{} BTC",
                btc(all.repaid)
            ),
            format!("of which interest {} BTC", btc(all.interest)),
            format!(
                "Borrowed for order #{} BTC/issuer.#2 +{} BTC",
                order_of(&fourth),
                btc(fourth.borrowed)
            ),
            format!(
                "Borrowed for order #{} BTC/issuer.#2 +{} BTC",
                order_of(&third),
                btc(third.borrowed)
            ),
            // (An order that paid her something: a payout, and under it what of the loan it paid back.)
            format!(
                "Order paid out #{} BTC/issuer.#2 +{} issuer.#2",
                order_of(&second),
                model::amount(earned, 2, 2)
            ),
            format!("Repaid {} BTC", btc(paid.repaid)),
            format!("of which interest {} BTC", btc(paid.interest)),
            "Bought BTC/issuer.#2 +5 BTC".into(),
            // (An order that paid her nothing: the line is the payment, and nothing is said twice.)
            format!(
                "Repaid from order #{} BTC/issuer.#2 −{} BTC",
                order_of(&first),
                btc(cancelled.repaid)
            ),
            format!("of which interest {} BTC", btc(cancelled.interest)),
            // (A loan's own line has what was borrowed as its amount, and no line under it.)
            format!(
                "Borrowed for order #{} BTC/issuer.#2 +{} BTC",
                order_of(&second),
                btc(second.borrowed)
            ),
            format!(
                "Borrowed for order #{} BTC/issuer.#2 +50 BTC",
                order_of(&first)
            ),
            format!("Sold BTC/issuer.#2 +{} issuer.#2", model::amount(got, 2, 2)),
            format!("Borrowed {} BTC", btc(short.borrowed)),
            "Moved to margin BTC/issuer.#2 +200,000 issuer.#2".into(),
        ],
        "{}",
        open.text()
    );
}

/// A FORCED COVER IN THE HISTORY, in the page's words. Alice owes on a loan (a short sale: BTC; a purchase:
/// USD); bob's trades move the price against her hour by hour, and once the market's average has followed far
/// enough one of them (an action of his, not hers) makes the exchange sell some of her collateral for the loan.
/// Her history then has the line "Forced cover": what was sold of her collateral, out of the account, at the
/// cover's own price; and under it what of the loan that paid back, and the charge in the token it was taken
/// in (the one sold). The figures are the plugin's own of that line.
#[test]
fn the_history_says_a_forced_cover_what_it_sold_what_it_paid_back_and_its_charge() {
    // (Her loan's side, what she puts in first, and the side of bob's trades: against her.)
    for (short, own, against) in [
        (true, (QUOTE, 200_000u64), 0u8),
        (false, (BASE, 100_000), 1),
    ] {
        let mut open = margin_markets("alice");
        let put = Action::ToMargin {
            market: 1,
            token: own.0,
            amount: own.1,
        };
        does(&mut open, put);
        does(&mut open, margin_take(short as u8, 200_000));
        let owed = |open: &Open| {
            let book = &open.host.chain.model.s2.margin;
            book.positions
                .get(&("alice".to_string(), 1))
                .map_or(0, |p| p.units)
        };
        let opened = owed(&open);
        // (One trade moves the price only so far from the market's average: hour by hour.)
        for _ in 0..12 {
            open.host.block_after(3_600);
            let worst = if against == 0 { (1_000, 1) } else { (1, 1_000) };
            open.host
                .act("bob", take(1, against, 3_000_000, worst.0, worst.1))
                .unwrap();
            open.block();
            if owed(&open) < opened {
                break;
            }
        }
        assert!(owed(&open) < opened, "this play covers her");
        open.press("4");
        assert_eq!(open.model.screen, Screen::History);
        let said = open.host.now(
            "{ history(last: 100, what: [\"FORCED_COVER\"]) { side base quote fee feeToken repaid loanToken avg { quote base } } }",
        );
        let c = &said["history"][0];
        // (A short: BTC was owed and bought back with her USD. A purchase on loan: her BTC was sold for the USD owed.)
        let (side, loan, sold) = if short {
            ("BUY", BASE, QUOTE)
        } else {
            ("SELL", QUOTE, BASE)
        };
        assert_eq!(
            (
                c["side"].as_str(),
                figure(&c["loanToken"]),
                figure(&c["feeToken"])
            ),
            (Some(side), loan as u64, sold as u64),
            "{said}"
        );
        let of = |token: u32, atoms: &serde_json::Value| match token {
            BASE => format!("{} BTC", model::amount(figure(atoms), 4, 4)),
            _ => format!("{} USD", model::amount(figure(atoms), 2, 2)),
        };
        // (The newest line is the first under the heading: its own cells, then the two lines under it.)
        let shown = lines(&open.model);
        let head = shown
            .iter()
            .position(|l| l.contains("Time") && l.contains("What"))
            .unwrap_or_else(|| panic!("no history:\n{}", open.text()));
        let price = model::fixed(
            figure(&c["avg"]["quote"]) as f64 / figure(&c["avg"]["base"]) as f64 * 100.0,
            2,
        );
        let was_sold = if short { &c["quote"] } else { &c["base"] };
        assert_eq!(
            [
                cells(&shown[head + 1])[2..].join(" "),
                cells(&shown[head + 2]).join(" "),
                cells(&shown[head + 3]).join(" ")
            ],
            [
                format!("Forced cover BTC/USD −{} {price}", of(sold, was_sold)),
                format!("Repaid {}", of(loan, &c["repaid"])),
                format!("Charge {}", of(sold, &c["fee"])),
            ],
            "{}",
            open.text()
        );
    }
}

/// A FORCED COVER ON THE MARKET'S TAPE, in the history's own words for it. Alice owes on a loan (a short sale:
/// BTC; a purchase: USD); bob's trades move the price against her hour by hour, and one of them makes the
/// exchange sell some of her collateral for the loan. The market's Trades then have a row for the cover, under
/// bob's own trade of that action: the cover's own time, Sell (her BTC was sold for the USD owed) or Buy (BTC
/// was bought back with her USD), its own price, the BTC it was of, and "Forced cover" behind it. A trade's row
/// is as it was, with nothing behind it. The side, the amount and the time are the exchange's own word of the
/// cover (its event to everybody); the price is the plugin's of that row.
#[test]
fn the_tape_says_a_forced_cover_in_the_historys_words_and_a_trade_as_before() {
    use ex_model::cover::CoverEvent;
    use ex_model::stage2::Event2;
    for (short, own, against) in [
        (true, (QUOTE, 200_000u64), 0u8),
        (false, (BASE, 100_000), 1),
    ] {
        let mut open = margin_markets("alice");
        let put = Action::ToMargin {
            market: 1,
            token: own.0,
            amount: own.1,
        };
        does(&mut open, put);
        does(&mut open, margin_take(short as u8, 200_000));
        let owed = |open: &Open| {
            let book = &open.host.chain.model.s2.margin;
            book.positions
                .get(&("alice".to_string(), 1))
                .map_or(0, |p| p.units)
        };
        let opened = owed(&open);
        let mut covering = None;
        for _ in 0..12 {
            open.host.block_after(3_600);
            let worst = if against == 0 { (1_000, 1) } else { (1, 1_000) };
            let out = open
                .host
                .act("bob", take(1, against, 3_000_000, worst.0, worst.1))
                .unwrap();
            open.block();
            if owed(&open) < opened {
                covering = Some(out);
                break;
            }
        }
        // (The exchange's own word of each cover of that action: the token owed, what was bought of it, what
        // was sold for it, and the cover's own time.)
        let made: Vec<(u32, u64, u64, u32)> = covering
            .expect("this play covers her")
            .more
            .events
            .iter()
            .filter_map(|e| match e {
                Event2::Cover(CoverEvent::CoverMade {
                    token,
                    bought,
                    sold,
                    time,
                    ..
                }) => Some((*token, *bought, *sold, *time)),
                _ => None,
            })
            .collect();
        assert!(!made.is_empty(), "his trade covered her");
        open.press("Enter");
        assert_eq!(open.model.screen, Screen::Market);
        let said = open
            .host
            .now("{ trades(market: 1, last: 12) { px { text } } }");
        let rows = said["trades"].as_array().expect("the tape");
        let shown = lines(&open.model);
        let head = shown
            .iter()
            .position(|l| l.trim() == "Trades")
            .unwrap_or_else(|| panic!("no tape:\n{}", open.text()));
        let tape: Vec<Vec<&str>> = shown[head + 1..]
            .iter()
            .take_while(|l| !l.trim().is_empty())
            .map(|l| cells(l))
            .collect();
        assert_eq!(tape.len(), rows.len(), "{}", open.text());
        // His own trade is the newest row, and nothing stands behind it; the covers of his action are under it,
        // the newest first, each with the words behind it; and no other row has them.
        assert_eq!(tape[0].len(), 4, "{:?}", tape[0]);
        let marked = tape
            .iter()
            .filter(|row| row.ends_with(&["Forced", "cover"]))
            .count();
        assert_eq!(marked, made.len(), "{}", open.text());
        for (at, &(token, bought, sold, time)) in made.iter().rev().enumerate() {
            // (A short: BTC was owed and bought back. A purchase on loan: her BTC was sold for the USD owed.)
            let (word, loan, base) = if short {
                ("Buy", BASE, bought)
            } else {
                ("Sell", QUOTE, sold)
            };
            assert_eq!(token, loan);
            let price = model::places(rows[1 + at]["px"]["text"].as_str().unwrap(), 2);
            assert_eq!(
                tape[1 + at],
                [
                    &model::clock(time)[..],
                    word,
                    &price[..],
                    &model::amount(base, 4, 4)[..],
                    "Forced",
                    "cover"
                ],
                "{}",
                open.text()
            );
        }
    }
}

/// What a table's rows are of: each row's first cell, whole, with the spaces inside it (the rows from `from`
/// down to the first empty line).
fn named(open: &Open, from: usize) -> Vec<String> {
    lines(&open.model)[from..]
        .iter()
        .take_while(|l| !l.trim().is_empty())
        .map(|l| {
            let row: String = l.chars().skip(2).collect();
            row.split("  ").next().unwrap().to_string()
        })
        .collect()
}

/// A POOL'S SHARES ARE CALLED BY THEIR POOL, its two tokens by the names that market gave them, wherever the
/// view names them: a balance, the form that deposits or withdraws them, a line of the history, a market made of
/// them. The token service's word for such a token (an issuer and a number) is on no screen. In a market whose
/// maker gave the shares a short name they go by that name.
#[test]
fn a_pools_shares_are_called_by_their_pool_and_never_by_the_token_services_word_for_them() {
    let mut open = named_markets();
    // She enters both pools: 10 of each market's base.
    for (market, base, quote) in [(1u32, 100_000u64, 200_000u64), (2, 100_000, 50_000)] {
        let receipt = open
            .host
            .intent("enter_pool", psio::to_pssz(&(market, base, quote, 0u64)));
        assert_eq!(receipt.state, state::APPLIED, "{:?}", receipt.refused);
    }
    // carol makes a market of the first pool's shares (token 4) against token 3, naming neither, and one of
    // the second pool's shares (token 5) against token 2, where she names the shares LP.
    for (base, quote, base_name) in [(4u32, OTHER, ""), (5, QUOTE, "LP")] {
        let made = Action::CreateMarket {
            base,
            quote,
            base_amount: 1_000_000,
            quote_amount: 1_000_000,
            fee_ppm: 3000,
            base_name: base_name.into(),
            quote_name: String::new(),
        };
        open.host.act("carol", made).unwrap();
    }
    open.block();
    // THE LIST: a market of a pool's shares is the pool's name and the other token; where its maker named
    // the shares, that name.
    assert_eq!(
        named(&open, 3),
        [
            "BTC/USD",
            "XBT/issuer.#3",
            "BTC/USD Pool/issuer.#3",
            "LP/issuer.#2"
        ],
        "{}",
        open.text()
    );
    // HER BALANCES: the shares of each pool, by the pool.
    open.press("3");
    assert_eq!(
        named(&open, 3),
        [
            "issuer.#1",
            "issuer.#2",
            "issuer.#3",
            "BTC/USD Pool",
            "XBT/issuer.#3 Pool"
        ],
        "{}",
        open.text()
    );
    // THE FORM: she withdraws one share of the first pool, and deposits half of it again.
    open.keys("Down Down Down w");
    assert_eq!(
        lines(&open.model)[2..5],
        [
            "  Withdraw BTC/USD Pool",
            "› Amount       _ BTC/USD Pool",
            "  Available    10 BTC/USD Pool"
        ],
        "{}",
        open.text()
    );
    open.typed("1").press("Enter");
    assert_eq!(open.model.message, "Withdrawn");
    open.block();
    open.keys("Down Down Down d");
    assert_eq!(
        lines(&open.model)[2..5],
        [
            "  Deposit BTC/USD Pool",
            "› Amount       _ BTC/USD Pool",
            "  In wallet    1 BTC/USD Pool"
        ],
        "{}",
        open.text()
    );
    open.typed("0.5").press("Enter");
    assert_eq!(open.model.message, "Deposited");
    open.block();
    // THE HISTORY: both, newest first.
    open.host.block_after(2);
    open.press("4");
    assert_eq!(
        history_said(&open)[..2],
        ["Deposit +0.5 BTC/USD Pool", "Withdraw −1 BTC/USD Pool"],
        "{}",
        open.text()
    );
    // THE MARKET MADE OF THE SHARES: its heading, and what its price is in.
    open.keys("1 Down Down Enter");
    assert_eq!(lines(&open.model)[2], "  BTC/USD Pool/issuer.#3");
    open.keys("b");
    assert!(
        open.text().contains("Buy BTC/USD Pool   [Limit]"),
        "{}",
        open.text()
    );
}

/// SHARES OF A POOL OF SHARES OF A POOL, and on: each is called by its pool, whose shares are called by theirs.
/// Past the fourth the innermost pool is cut short, and is still not named by the token service's word.
#[test]
fn shares_of_pools_of_pools_are_named_through_four_pools_and_cut_short_past_them() {
    let mut host = Host::start();
    let make = |host: &mut Host, base: u32, quote: u32, base_amount: u64| {
        let made = Action::CreateMarket {
            base,
            quote,
            base_amount,
            quote_amount: 1_000,
            fee_ppm: 3000,
            base_name: String::new(),
            quote_name: String::new(),
        };
        host.act("carol", made).unwrap();
    };
    // Market 1 of tokens 1 and 2 (its shares: token 4); market 2 of those shares and token 3 (token 5); and so
    // to market 6, of the shares of market 5.
    make(&mut host, BASE, QUOTE, 10_000_000);
    for (shares, amount) in (4u32..).zip([1_000_000u64, 100_000, 10_000, 1_000, 100]) {
        make(&mut host, shares, OTHER, amount);
    }
    host.block();
    let open = Open::over(host, "carol");
    let first = "issuer.#1/issuer.#2";
    assert_eq!(
        named(&open, 3),
        [
            first.to_string(),
            format!("{first} Pool/issuer.#3"),
            format!("{first} Pool/issuer.#3 Pool/issuer.#3"),
            format!("{first} Pool/issuer.#3 Pool/issuer.#3 Pool/issuer.#3"),
            // (Four pools deep: written whole.)
            format!("{first} Pool/issuer.#3 Pool/issuer.#3 Pool/issuer.#3 Pool/issuer.#3"),
            // (Five: the innermost is cut short.)
            "… Pool/issuer.#3 Pool/issuer.#3 Pool/issuer.#3 Pool/issuer.#3 Pool/issuer.#3"
                .to_string(),
        ],
        "{}",
        open.text()
    );
}

/// `user`'s view over [`margin_host`]'s chain.
fn margin_markets(user: &str) -> Open {
    Open::over(margin_host(), user)
}

/// A chain with margin open and two markets by carol, each with short names: 1, BTC/USD (10,000 BTC against
/// 2,000,000.00 USD), and 2, XBT/EUR (the same base against token 3).
fn margin_host() -> Host {
    margin_host_on(ledger())
}

/// The same chain, on which `who` has what alice has (anybody but the ledger's three is issued it).
fn margin_host_of(who: &str) -> Host {
    let mut ledger = ledger();
    if !["alice", "bob", "carol"].contains(&who) {
        for id in [BASE, QUOTE, OTHER] {
            ledger
                .issue(&Address::spot(who), id, 1_000_000_000, terms::SPOT)
                .unwrap();
            ledger
                .issue(&Address::wallet(who), id, 500_000_000, terms::OWN)
                .unwrap();
        }
    }
    margin_host_on(ledger)
}

fn margin_host_on(ledger: Ledger) -> Host {
    let mut host = Host::on(ledger);
    host.act(
        "ex",
        Action::Two(ex_model::stage2::Action2::SetOpen { bits: 3 }),
    )
    .unwrap();
    for (quote, base_amount, quote_amount, base_name, quote_name) in [
        (QUOTE, 100_000_000, 200_000_000, "BTC", "USD"),
        (OTHER, 10_000_000, 5_000_000, "XBT", "EUR"),
    ] {
        host.act(
            "carol",
            Action::CreateMarket {
                base: BASE,
                quote,
                base_amount,
                quote_amount,
                fee_ppm: 1000,
                base_name: base_name.into(),
                quote_name: quote_name.into(),
            },
        )
        .unwrap();
    }
    host.block();
    host
}

/// A figure of the plugin's answer: a number, or a number's text.
fn figure(v: &serde_json::Value) -> u64 {
    v.as_u64()
        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        .unwrap_or_else(|| panic!("a number: {v}"))
}

/// WHAT THE PLUGIN SAYS of the signed-in person's margin account of market 1 now: the figures the screen is
/// to show. (They are held to the chain in the plugin's own tests.)
fn told(open: &mut Open) -> serde_json::Value {
    open.host.now(
        "{ positions(market: 1) { held { base quote } owes { token amount interestDay level holds at { base quote } inADay { base quote } near profit { amount loss ppm } } } marginMarket(market: 1) { openMarginPpm } }",
    )
}

/// WHAT THE LOAN HAS WON OR LOST, THE SCREEN'S LINES of market 1 from what the plugin says of the loan, by
/// this test's own hand: the page's "Profit / loss", a shape and a sign, the amount in USD (2 decimals), and
/// the same in hundredths of a percent, to the nearest (a half away from nothing; one that rounds to nothing
/// has no sign); under it what the figure counts, in the words of the page's tip. Where the plugin says none:
/// the one line, with a dash.
fn profit_lines(owes: &serde_json::Value) -> Vec<String> {
    let p = &owes["profit"];
    if p.is_null() {
        return vec!["Profit / loss —".to_string()];
    }
    let (shape, sign) = match p["loss"].as_bool().expect("loss") {
        true => ("▼", "−"),
        false => ("▲", "+"),
    };
    let hundredths = (figure(&p["ppm"]) + 50) / 100;
    let share = match hundredths {
        0 => "0.00%".to_string(),
        h => format!("{sign}{}.{:02}%", h / 100, h % 100),
    };
    vec![
        format!(
            "Profit / loss {shape} {sign}{} USD {share}",
            model::amount(figure(&p["amount"]), 2, 2),
        ),
        "Interest so far counted in, the closing fee left out".to_string(),
    ]
}

/// A SHARE OF PROFIT OR LOSS IS SAID TO THE NEAREST HUNDREDTH OF A PERCENT, a half away from nothing, with its
/// sign: 6.569% lost reads −6.57% (cut, it read −6.56%), 6.565% won +6.57%, 6.5649% won +6.56%, 22.4557%
/// lost −22.46%, and 0.005% lost −0.01%. The plugin's millionths, written by the screen.
#[test]
fn a_share_of_profit_is_said_to_the_nearest_hundredth() {
    assert_eq!(
        [
            model::share(65_690, true),
            model::share(65_650, false),
            model::share(65_649, false),
            model::share(224_557, true),
            model::share(50, true),
            model::share(24_000, false),
        ],
        ["−6.57%", "+6.57%", "+6.56%", "−22.46%", "−0.01%", "+2.40%"]
    );
}

/// A SHARE THAT ROUNDS TO NOTHING HAS NO SIGN: 0.00%, never −0.00% nor +0.00%, of a loss and of a gain,
/// at nothing and just under half a hundredth.
#[test]
fn a_share_that_rounds_to_nothing_has_no_sign() {
    assert_eq!(
        [
            model::share(0, true),
            model::share(49, true),
            model::share(0, false),
            model::share(49, false),
        ],
        ["0.00%", "0.00%", "0.00%", "0.00%"]
    );
}

/// THE FORCED-COVER PRICE'S LINE of market 1, from what the plugin says of the loan (`owes`), by this test's
/// own hand: the page's "Liq. price"; the price as USD a BTC (USD of 2 decimals over BTC of 4), to the two
/// places a price of this market is said to; "≈" before it; and the same a day on behind it. None: the plugin
/// says no price, and the screen has no such line.
fn liq_line(owes: &serde_json::Value) -> Option<String> {
    let price = |p: &serde_json::Value| {
        model::fixed(
            figure(&p["quote"]) as f64 / figure(&p["base"]) as f64 * 100.0,
            2,
        )
    };
    (!owes["at"].is_null()).then(|| {
        format!(
            "Liq. price ≈ {} ≈ {} in a day",
            price(&owes["at"]),
            price(&owes["inADay"])
        )
    })
}

/// The Margin screen under its head line, each line as its cells with one space between.
fn account(open: &Open) -> Vec<String> {
    let shown = lines(&open.model);
    let head = shown
        .iter()
        .position(|l| l.ends_with("   Margin"))
        .unwrap_or_else(|| panic!("no margin screen:\n{}", open.text()));
    shown[head + 1..]
        .iter()
        .map(|l| cells(l).join(" "))
        .collect()
}

/// A level in millionths as the page says it, by this test's own hand: times, two places, cut.
fn times(level: u64) -> String {
    format!("{}.{:02}x", level / 1_000_000, level % 1_000_000 / 10_000)
}

fn margin_take(side: u8, amount: u64) -> Action {
    Action::Take {
        market: 1,
        mode: 1,
        side,
        amount,
        worst_price: match side {
            1 => Ratio {
                quote: 1,
                base: 1_000,
            },
            _ => Ratio {
                quote: 1_000,
                base: 1,
            },
        },
        at_least: 0,
    }
}

/// A MARKET'S MARGIN ACCOUNT, in the page's words and a trader's figures alone: what is borrowed, in the
/// token owed by its name in this market; what a day of it costs; the collateral; the margin level in times,
/// with what a loan must have where the level is under it; the largest level the plugin says as "over"; and
/// THE FORCED-COVER PRICE as the plugin says it (the page's "Liq. price"), with "≈" and the same a day on.
/// The market's screen names the key; the account's query is open on its screen alone.
#[test]
fn a_markets_margin_screen_says_what_is_borrowed_its_cost_a_day_the_collateral_and_the_level() {
    let mut open = margin_markets("alice");
    let slots = |open: &Open| open.watches.iter().map(|w| w.0).collect::<Vec<_>>();
    open.press("Enter");
    assert_eq!(open.line("Margin"), "  m   Margin", "{}", open.text());
    assert!(open.model.hint().contains("m margin"));
    open.press("m");
    assert_eq!(
        slots(&open),
        [Slot::List, Slot::Mine, Slot::Market, Slot::Position]
    );
    assert_eq!(open.model.hint(), "Esc back");

    // NOTHING IN IT, then 2,000.00 USD moved in: nothing is borrowed, and they are her collateral.
    assert_eq!(open.line("   Margin"), "  BTC/USD   Margin");
    assert_eq!(account(&open), ["Nothing borrowed", "Collateral —"]);
    let usd = Action::ToMargin {
        market: 1,
        token: QUOTE,
        amount: 200_000,
    };
    does(&mut open, usd);
    assert_eq!(account(&open), ["Nothing borrowed", "Collateral 2,000 USD"]);

    // THE LARGEST SHORT SALE that collateral carries (the plugin says how much): BTC is borrowed.
    let asked = "{ quote(market: 1, mode: \"MARGIN\", side: \"SELL\", amount: 100000000, limitQuote: 1, limitBase: 1000, atLeast: 0) { refusal { most } } }";
    let most = figure(&open.host.now(asked)["quote"]["refusal"]["most"]);
    does(&mut open, margin_take(1, most));
    let said = told(&mut open);
    let (o, held) = (&said["positions"][0]["owes"], &said["positions"][0]["held"]);
    assert_eq!(
        account(&open)[..5],
        [
            format!("Borrowed {} BTC", model::amount(figure(&o["amount"]), 4, 4)),
            format!(
                "Interest {} BTC a day",
                model::amount(figure(&o["interestDay"]), 4, 4)
            ),
            format!(
                "Collateral {} USD",
                model::amount(figure(&held["quote"]), 2, 2)
            ),
            format!("Margin level {}", times(figure(&o["level"]))),
            liq_line(o).expect("this play has a forced-cover price"),
        ],
        "{said}"
    );

    // THE PRICE MOVES AGAINST HER: the level is under what a loan must have, and the screen says so.
    open.host
        .act("bob", take(1, 0, 3_000_000, 1_000, 1))
        .unwrap();
    open.block();
    let said = told(&mut open);
    let o = &said["positions"][0]["owes"];
    assert_eq!(o["holds"], false, "this play moves the price far enough");
    assert_eq!(
        account(&open)[3],
        format!(
            "Margin level {} Under {}",
            times(figure(&o["level"])),
            times(figure(&said["marginMarket"]["openMarginPpm"]))
        ),
        "{said}"
    );

    // SHE PAYS NEARLY ALL OF IT BACK: the collateral is thousands of times what the loan needs, and the level
    // is said as over the largest figure there is. (The payment leaves an atom of the BTC in the account: what
    // it holds of both tokens is said.)
    let nearly = Action::ToMargin {
        market: 1,
        token: BASE,
        amount: figure(&o["amount"]) - 20,
    };
    does(&mut open, nearly);
    let said = told(&mut open);
    let (o, held) = (&said["positions"][0]["owes"], &said["positions"][0]["held"]);
    assert_eq!(
        account(&open)[0..4],
        [
            format!("Borrowed {} BTC", model::amount(figure(&o["amount"]), 4, 4)),
            format!(
                "Interest {} BTC a day",
                model::amount(figure(&o["interestDay"]), 4, 4)
            ),
            format!(
                "Collateral {} BTC + {} USD",
                model::amount(figure(&held["base"]), 4, 4),
                model::amount(figure(&held["quote"]), 2, 2)
            ),
            "Margin level over 4,294x".to_string(),
        ],
        "{said}"
    );
    // (So small a loan against so much is covered only at a price of millions: said all the same.)
    assert_eq!(account(&open).get(4).cloned(), liq_line(o), "{said}");

    // LEFT: Esc is the market again, and the account's query is withdrawn.
    open.press("Esc");
    assert_eq!(open.model.screen, Screen::Market);
    assert_eq!(slots(&open), [Slot::List, Slot::Mine, Slot::Market]);
}

/// A LOAN OF THE QUOTE TOKEN (a purchase on loan) is said in the quote, and its collateral is the base.
#[test]
fn a_loan_of_the_quote_is_said_in_the_quote_and_its_collateral_in_the_base() {
    let mut open = margin_markets("alice");
    let btc = Action::ToMargin {
        market: 1,
        token: BASE,
        amount: 100_000,
    };
    does(&mut open, btc);
    does(&mut open, margin_take(0, 200_000));
    open.keys("Enter m");
    let said = told(&mut open);
    let (o, held) = (&said["positions"][0]["owes"], &said["positions"][0]["held"]);
    assert_eq!(
        account(&open)[..5],
        [
            format!("Borrowed {} USD", model::amount(figure(&o["amount"]), 2, 2)),
            format!(
                "Interest {} USD a day",
                model::amount(figure(&o["interestDay"]), 2, 2)
            ),
            format!(
                "Collateral {} BTC",
                model::amount(figure(&held["base"]), 4, 4)
            ),
            format!("Margin level {}", times(figure(&o["level"]))),
            liq_line(o).expect("this play has a forced-cover price"),
        ],
        "{said}"
    );
}

/// The Margin screen's lines from "Profit / loss" on.
fn profit_shown(open: &Open) -> Vec<String> {
    let all = account(open);
    let from = all
        .iter()
        .position(|l| l.starts_with("Profit / loss"))
        .unwrap_or(all.len());
    all[from..].to_vec()
}

/// WHAT THE LOAN HAS WON OR LOST is the screen's last figure, as the plugin says it and in the page's words:
/// a loss and a gain, each with what the figure counts under it; and a dash, with nothing under it, where
/// the plugin says none (all of the loan still waits in an order).
#[test]
fn a_markets_margin_screen_says_what_the_loan_has_won_or_lost() {
    // Another's purchase moves the price up: A SHORT SALE on loan has lost, A PURCHASE on loan has won.
    let play = |collateral: u32, side: u8| {
        let mut open = margin_markets("alice");
        let funds = Action::ToMargin {
            market: 1,
            token: collateral,
            amount: 200_000,
        };
        does(&mut open, funds);
        does(&mut open, margin_take(side, 100_000));
        open.keys("Enter m");
        open.host
            .act("bob", take(1, 0, 3_000_000, 1_000, 1))
            .unwrap();
        open.block();
        let owes = told(&mut open)["positions"][0]["owes"].clone();
        (profit_shown(&open), owes)
    };
    let ((short, lost), (long, won)) = (play(QUOTE, 1), play(BASE, 0));
    assert_eq!(
        (
            lost["profit"]["loss"].as_bool(),
            won["profit"]["loss"].as_bool()
        ),
        (Some(true), Some(false)),
        "the play: {lost} {won}"
    );
    assert_eq!(
        [short, long],
        [profit_lines(&lost), profit_lines(&won)],
        "{lost} {won}"
    );

    // ALL OF THE LOAN STILL WAITS IN AN ORDER (a sale on loan above the market): none is said.
    let mut open = margin_markets("alice");
    let funds = Action::ToMargin {
        market: 1,
        token: QUOTE,
        amount: 200_000,
    };
    does(&mut open, funds);
    let waits = Action::PlaceLimit(OrderInput {
        market: 1,
        mode: 1,
        side: 1,
        amount: 50_000,
        limit: Ratio { quote: 9, base: 4 },
        kind: 0,
    });
    does(&mut open, waits);
    open.keys("Enter m");
    let owes = told(&mut open)["positions"][0]["owes"].clone();
    assert_eq!(
        (owes["amount"].is_null(), owes["profit"].is_null()),
        (false, true),
        "the play: {owes}"
    );
    assert_eq!(profit_shown(&open), ["Profit / loss —"], "{owes}");
}

/// NEAR A FORCED COVER, where the plugin says so, is said behind the level in the page's words, where
/// "Under" stands until then.
#[test]
fn a_loan_near_its_forced_cover_is_said_so_behind_the_level() {
    let mut open = margin_markets("alice");
    let funds = Action::ToMargin {
        market: 1,
        token: QUOTE,
        amount: 200_000,
    };
    does(&mut open, funds);
    let asked = "{ quote(market: 1, mode: \"MARGIN\", side: \"SELL\", amount: 100000000, limitQuote: 1, limitBase: 1000, atLeast: 0) { refusal { most } } }";
    let most = figure(&open.host.now(asked)["quote"]["refusal"]["most"]);
    does(&mut open, margin_take(1, most));
    open.keys("Enter m");
    // The price moves against her step by step, until the plugin says she is near. (The pool stops a
    // twentieth from its slow average: half an hour between the steps lets the average follow.)
    let mut seen = Vec::new();
    for _ in 0..16 {
        let said = told(&mut open);
        let o = &said["positions"][0]["owes"];
        seen.push((
            o["holds"].as_bool().expect("holds"),
            o["near"].as_bool().expect("near"),
            figure(&o["level"]),
            figure(&said["marginMarket"]["openMarginPpm"]),
            account(&open)[3].clone(),
        ));
        if seen.last().is_some_and(|s| s.1) {
            break;
        }
        open.host.block_after(1_800);
        open.host
            .act("bob", take(1, 0, 2_000_000, 1_000, 1))
            .unwrap();
        open.block();
    }
    // (THE PLAY: she stands well, then under the market's figure and not near, then near.)
    let kinds: Vec<(bool, bool)> = seen.iter().map(|s| (s.0, s.1)).collect();
    assert!(
        kinds.contains(&(true, false))
            && kinds.contains(&(false, false))
            && kinds.last() == Some(&(false, true)),
        "{seen:?}"
    );
    let written: Vec<String> = seen
        .iter()
        .map(|(holds, near, level, needed, _)| {
            let behind = match (near, holds) {
                (true, _) => " ▲ Near liq. price".to_string(),
                (false, false) => format!(" Under {}", times(*needed)),
                (false, true) => String::new(),
            };
            format!("Margin level {}{behind}", times(*level))
        })
        .collect();
    assert_eq!(
        seen.iter().map(|s| s.4.clone()).collect::<Vec<_>>(),
        written,
        "{seen:?}"
    );
}

/// THE ACCOUNT SHOWN IS THE OPEN MARKET'S, OF WHO IS SIGNED IN. While another market's account is still
/// held and this one's answer is out, nothing of the other is shown. Another person signed in is shown
/// nothing of the one before. Nobody signed in: no account is asked for.
#[test]
fn the_margin_screen_shows_the_open_markets_account_of_who_is_signed_in_and_no_other() {
    let mut open = margin_markets("alice");
    let usd = Action::ToMargin {
        market: 1,
        token: QUOTE,
        amount: 200_000,
    };
    does(&mut open, usd);
    does(&mut open, margin_take(1, 100_000));
    open.keys("Enter m");
    assert!(
        account(&open)[0].starts_with("Borrowed 10"),
        "{}",
        open.text()
    );

    // The second market: until its account is answered, the first's is not shown under its name.
    open.keys("Esc Esc Down Enter");
    open.model.press("m");
    assert_eq!(open.line("   Margin"), "  XBT/EUR   Margin");
    assert_eq!(account(&open), ["…"], "the answer is still out");
    open.sync();
    assert_eq!(account(&open), ["Nothing borrowed", "Collateral —"]);

    // Back on the first, another person signed in: nothing of alice's stays on the screen.
    open.keys("Esc Esc Up Enter m");
    assert!(
        account(&open)[0].starts_with("Borrowed 10"),
        "{}",
        open.text()
    );
    open.model.signed_in("bob");
    assert_eq!(account(&open), ["…"], "bob's answer is still out");

    // Nobody signed in: the screen says so, and no account is asked for.
    let mut open = margin_markets("");
    open.keys("Enter m");
    assert_eq!(account(&open), ["Sign in"]);
    assert!(!open.opened.contains(&Slot::Position));
}

/// A MARGIN LEVEL IS SAID IN TIMES, two places, CUT (never said higher than it is), grouped; the plugin's
/// largest figure stands for anything over it and is said as "over".
#[test]
fn a_margin_level_is_said_in_times_cut_to_two_places() {
    let said: Vec<String> = [
        1_600_000,
        1_268_800,
        1_999_999,
        1_009_999,
        999_999,
        0,
        1_234_567_891,
        u32::MAX - 1,
        u32::MAX,
    ]
    .into_iter()
    .map(model::times)
    .collect();
    assert_eq!(
        said,
        [
            "1.60x",
            "1.26x",
            "1.99x",
            "1.00x",
            "0.99x",
            "0.00x",
            "1,234.56x",
            "4,294.96x",
            "over 4,294x"
        ]
    );
}

/// AN ACCOUNT THE WALLET HAS NOT SAID (it cannot read what the exchange holds) is not shown as an empty one:
/// the screen says that the balances could not be read, under the mark of a picture that is not live. When
/// the wallet can say it, it is shown, with no key pressed.
#[test]
fn a_margin_account_the_wallet_has_not_said_is_not_shown_as_an_empty_one() {
    let mut host = margin_host();
    host.wallet.fail_held = Some("the wallet could not read what the exchange holds".into());
    let mut open = Open::over(host, "alice");
    open.keys("Enter m");
    assert_eq!(
        account(&open),
        [
            model::NO_BALANCES,
            "the wallet could not read what the exchange holds"
        ],
        "{}",
        open.text()
    );
    assert_eq!(lines(&open.model)[1], "Not live   r   Refresh");
    open.host.wallet.fail_held = None;
    open.block();
    assert_eq!(account(&open), ["Nothing borrowed", "Collateral —"]);
}

// ------------------------------------------------- rows the wallet could not say (issue 3015)

/// What the played wallet fails the read of the person's rows with: no word of a person's.
const UNREAD: &str = "the node could not be asked for what ex holds";
/// A name the coding of names does not hold: the account's number is a hash of it.
const HASHED: &str = "tkbznonku";

/// `who`'s view over [`margin_host_of`]'s chain, where the wallet cannot say what the exchange holds for them.
fn unread_view(who: &str) -> Open {
    let mut host = margin_host_of(who);
    host.wallet.fail_held = Some(UNREAD.into());
    Open::over(host, who)
}

/// The first line that says `with`, as its cells; the two lines under it; and the line the terminal draws
/// dim (the model's `detail`; none: "").
fn noted(open: &Open, with: &str) -> [String; 4] {
    let shown = lines(&open.model);
    let at = shown
        .iter()
        .position(|l| l.contains(with))
        .unwrap_or_else(|| panic!("no line says {with:?}:\n{}", open.text()));
    let line = |at: usize| shown.get(at).cloned().unwrap_or_default();
    let dim = model::detail(&open.model, &shown).map(line);
    [
        cells(&shown[at]).join(" "),
        line(at + 1),
        line(at + 2),
        dim.unwrap_or_default(),
    ]
}

/// How often the screen says that the balances could not be read.
fn says_unread(open: &Open) -> usize {
    lines(&open.model)
        .iter()
        .filter(|l| l.contains(model::NO_BALANCES))
        .count()
}

/// WHERE THE WALLET COULD NOT SAY THE PERSON'S ROWS, EVERY PLACE THAT WOULD SHOW A BALANCE OF THEIRS SAYS SO:
/// in a person's words, once, with what failed the read under it as the one dim line of the screen. Never
/// nothing, and never a figure: not an empty margin account, not "Available 0", not "Your shares 0". When the
/// wallet says the rows, the screen is what a view that never met the failure shows, with no key pressed.
fn where_the_rows_could_not_be_read_the_account_says_so(who: &str) {
    let mut open = unread_view(who);
    let said = |under: &str| -> [String; 4] {
        [
            under.to_string(),
            format!("  {}", model::NO_BALANCES),
            format!("  {UNREAD}"),
            format!("  {UNREAD}"),
        ]
    };
    // THE MARGIN ACCOUNT.
    open.keys("Enter m");
    assert_eq!(
        noted(&open, "   Margin"),
        said("BTC/USD Margin"),
        "{who}:\n{}",
        open.text()
    );
    // THE ORDER FORM: what she could sell, and what she could pay with.
    open.keys("Esc s");
    assert_eq!(
        noted(&open, "Available"),
        said("Available —"),
        "{who}:\n{}",
        open.text()
    );
    // THE POOL: her shares.
    open.keys("Esc p");
    assert_eq!(
        noted(&open, "Your shares"),
        said("Your shares —"),
        "{who}:\n{}",
        open.text()
    );
    // THE BALANCES: the list's own place, and no row made up.
    open.keys("Esc Esc 3");
    let shown = lines(&open.model);
    assert_eq!(
        (
            shown[shown.len() - 3..].to_vec(),
            model::detail(&open.model, &shown)
        ),
        (
            vec![
                String::new(),
                format!("  {}", model::NO_BALANCES),
                format!("  {UNREAD}")
            ],
            Some(shown.len() - 1)
        ),
        "{who}:\n{}",
        open.text()
    );

    // THE WALLET SAYS THE ROWS: with no key pressed the list is the true one, and so is every other place.
    open.host.wallet.fail_held = None;
    open.block();
    let places = ["1 Enter s", "Esc p", "Esc m"];
    let mut recovered = vec![open.text()];
    recovered.extend(places.map(|keys| open.keys(keys).text()));
    // (A view that never met the failure, over the same chain. Started when this one is done with: the
    // plugin under the two is one.)
    let mut fresh = Open::over(margin_host_of(who), who);
    let mut never = vec![fresh.press("3").text()];
    never.extend(places.map(|keys| fresh.keys(keys).text()));
    assert_eq!(recovered, never, "{who}");
}

#[test]
fn where_the_rows_could_not_be_read_the_account_says_so_under_a_name_that_is_spelled() {
    where_the_rows_could_not_be_read_the_account_says_so("alice");
}

#[test]
fn where_the_rows_could_not_be_read_the_account_says_so_under_a_name_that_is_hashed() {
    where_the_rows_could_not_be_read_the_account_says_so(HASHED);
}

/// NO ORDER IS SENT BLIND. Where what the order would do could not be read (the wallet could not say her
/// rows), Enter sends nothing and says why, in the words the account says it in; the form says them once
/// before the press. When the wallet says the rows the form is what a view that never met the failure shows
/// (no key pressed, and the refusal's words gone), and Enter sends the order.
fn an_order_whose_reading_failed_is_not_sent(who: &str) {
    let mut open = unread_view(who);
    open.keys("Enter b").typed("1").press("Tab").typed("150");
    let before = (says_unread(&open), open.text().contains("You pay"));
    open.press("Enter");
    assert_eq!(
        (
            open.asked,
            open.sent().len(),
            open.model.message.as_str(),
            open.model.failed
        ),
        (0, 0, model::NO_BALANCES, true),
        "{who}:\n{}",
        open.text()
    );
    assert_eq!(before, (1, false), "{who}: the form before the press");

    open.host.wallet.fail_held = None;
    open.block();
    let recovered = open.text();
    open.press("Enter");
    assert_eq!(
        (open.sent(), open.model.message.as_str()),
        (vec!["placeLimit".to_string()], "Order placed"),
        "{who}"
    );
    // (A view that never met the failure, over the same chain. Started when this one is done with: the
    // plugin under the two is one.)
    let mut fresh = Open::over(margin_host_of(who), who);
    fresh.keys("Enter b").typed("1").press("Tab").typed("150");
    assert!(fresh.text().contains("You pay"), "{}", fresh.text());
    assert_eq!(recovered, fresh.text(), "{who}");
}

#[test]
fn an_order_whose_reading_failed_is_not_sent_under_a_name_that_is_spelled() {
    an_order_whose_reading_failed_is_not_sent("alice");
}

#[test]
fn an_order_whose_reading_failed_is_not_sent_under_a_name_that_is_hashed() {
    an_order_whose_reading_failed_is_not_sent(HASHED);
}

/// THE POOL'S ENTER IS NEVER SILENT. Where her rows could not be read: leaving is refused in the words the
/// account says it in (shares that could not be read are not "more than your shares"), and so is entering,
/// whose form says no shares of a reading that failed. When the wallet says the rows the form is what a view
/// that never met the failure shows, and Enter enters.
fn a_pool_form_whose_reading_failed_says_why_on_enter(who: &str) {
    let mut open = unread_view(who);
    open.keys("Enter p x").typed("5").press("Enter");
    assert_eq!(
        (open.asked, open.model.message.as_str(), open.model.failed),
        (0, model::NO_BALANCES, true),
        "{who}: leaving\n{}",
        open.text()
    );
    open.keys("Esc e").typed("10").press("Tab").typed("2000");
    assert_eq!(
        (says_unread(&open), open.text().contains("\n  Shares ")),
        (1, false),
        "{who}:\n{}",
        open.text()
    );
    open.press("Enter");
    assert_eq!(
        (open.asked, open.model.message.as_str(), open.model.failed),
        (0, model::NO_BALANCES, true),
        "{who}: entering\n{}",
        open.text()
    );

    open.host.wallet.fail_held = None;
    open.block();
    let recovered = open.text();
    open.press("Enter");
    assert_eq!(
        (open.sent(), open.model.message.as_str()),
        (vec!["enterPool".to_string()], "Entered"),
        "{who}"
    );
    // (A view that never met the failure, over the same chain. Started when this one is done with: the
    // plugin under the two is one.)
    let mut fresh = Open::over(margin_host_of(who), who);
    fresh
        .keys("Enter p e")
        .typed("10")
        .press("Tab")
        .typed("2000");
    assert!(fresh.text().contains("\n  Shares "), "{}", fresh.text());
    assert_eq!(recovered, fresh.text(), "{who}");
}

#[test]
fn a_pool_form_whose_reading_failed_says_why_on_enter_under_a_name_that_is_spelled() {
    a_pool_form_whose_reading_failed_says_why_on_enter("alice");
}

#[test]
fn a_pool_form_whose_reading_failed_says_why_on_enter_under_a_name_that_is_hashed() {
    a_pool_form_whose_reading_failed_says_why_on_enter(HASHED);
}

/// ENTER BEFORE THE ORDER'S READING HAS COME WAITS FOR IT, as the page's button does: nothing is sent without
/// the preview's check. The screen says that it waits; when the reading comes the order is refused in the
/// reading's words, or sent; any key before that withdraws the press. (The model is handed the last key and
/// Enter with no answer between them, as a terminal hands it two keys in a row.)
fn an_order_entered_before_its_reading_waits_for_it(who: &str) {
    let mut open = Open::over(margin_host_of(who), who);
    let last = |open: &Open| lines(&open.model).last().cloned().unwrap_or_default();
    // A SALE OF MORE THAN SHE HOLDS (100,000 BTC), at a price over the market's, where all of it would rest:
    // the reading refuses it.
    open.keys("Enter s Tab").typed("250").press("Tab");
    open.typed("200000");
    let typed = open.model.press("0");
    let entered = open.model.press("Enter");
    assert_eq!(
        (
            typed.len(),
            entered.len(),
            open.model.waiting,
            last(&open).as_str()
        ),
        (0, 0, true, "  …"),
        "{who}:\n{}",
        open.text()
    );
    open.sync();
    assert_eq!(
        (
            open.asked,
            open.model.message.as_str(),
            open.model.failed,
            open.model.waiting
        ),
        (0, "Not enough balance", true, false),
        "{who}:\n{}",
        open.text()
    );
    // A PURCHASE SHE CAN PAY: sent when its reading has come.
    open.keys("Esc b Tab").typed("150").press("Tab");
    open.model.press("1");
    open.model.press("Enter");
    open.sync();
    assert_eq!(
        (open.sent(), open.model.message.as_str(), open.model.waiting),
        (vec!["placeLimit".to_string()], "Order placed", false),
        "{who}:\n{}",
        open.text()
    );
    // ANY KEY WITHDRAWS THE PRESS: the reading comes, and nothing more is sent.
    open.keys("Esc b Tab").typed("150").press("Tab");
    open.model.press("1");
    open.model.press("Enter");
    open.model.press("Tab");
    open.sync();
    assert_eq!(
        (
            open.asked,
            open.model.waiting,
            open.text().contains("You pay")
        ),
        (1, false, true),
        "{who}:\n{}",
        open.text()
    );
}

#[test]
fn an_order_entered_before_its_reading_waits_for_it_under_a_name_that_is_spelled() {
    an_order_entered_before_its_reading_waits_for_it("alice");
}

#[test]
fn an_order_entered_before_its_reading_waits_for_it_under_a_name_that_is_hashed() {
    an_order_entered_before_its_reading_waits_for_it(HASHED);
}

/// THE SAME OF THE POOL: Enter before the entry's reading has come waits for it, and enters with the shares it
/// says. Never silence, and never an entry without the reading.
fn a_pool_entry_entered_before_its_reading_waits_for_it(who: &str) {
    let mut open = Open::over(margin_host_of(who), who);
    open.keys("Enter p e").typed("10").press("Tab").typed("200");
    let typed = open.model.press("0");
    let entered = open.model.press("Enter");
    assert_eq!(
        (
            typed.len(),
            entered.len(),
            open.model.waiting,
            lines(&open.model).last().cloned()
        ),
        (0, 0, true, Some("  …".to_string())),
        "{who}:\n{}",
        open.text()
    );
    open.sync();
    assert_eq!(
        (open.sent(), open.model.message.as_str(), open.model.waiting),
        (vec!["enterPool".to_string()], "Entered", false),
        "{who}:\n{}",
        open.text()
    );
}

#[test]
fn a_pool_entry_entered_before_its_reading_waits_for_it_under_a_name_that_is_spelled() {
    a_pool_entry_entered_before_its_reading_waits_for_it("alice");
}

#[test]
fn a_pool_entry_entered_before_its_reading_waits_for_it_under_a_name_that_is_hashed() {
    a_pool_entry_entered_before_its_reading_waits_for_it(HASHED);
}

/// WHERE A MOVE WENT is the margin account or the exchange balance. A line
/// that names the wallet, as lines once could, is worded as a line that
/// names a place nobody knows: by its kind alone.
#[test]
fn a_line_given_the_name_wallet_has_no_destination() {
    let moved = |to: Option<&str>| {
        model::line_word(&model::HistoryRow {
            what: "MOVE".into(),
            to: to.map(String::from),
            ..Default::default()
        })
    };
    assert_eq!(
        [
            moved(Some("MARGIN")),
            moved(Some("SPOT")),
            moved(Some("WALLET")),
            moved(Some("ELSEWHERE")),
            moved(None)
        ],
        ["Moved to margin", "Moved to spot", "MOVE", "MOVE", "MOVE"]
    );
}

/// COLLECTED, NOT DONE (settled 25 Dec). At the most one action
/// may collect from covered borrowers, its payment still short, an order is
/// accepted as a collection only. The model's own play of it
/// (`cover-collect-for-payment`) as far as the sale its vector says is a
/// collection only; dave types that sale as a market order. The plugin is
/// handed its action's answer by the host (`Applied.answers`).
///
/// - BEFORE THE SEND the form says what it says of any sale (nothing here
///   holds that: its preview is the plugin's own reading of what it holds,
///   and that holds nobody else's loans).
/// - AFTER IT: from how many was collected, and that the order was not
///   placed: said as a thing that did not happen, with no price, and THE
///   FORM AS IT WAS TYPED.
/// - Enter again (the most meanwhile raised) sends the same order, and it
///   is placed.
#[test]
fn an_order_that_only_collected_says_so_keeps_what_was_typed_and_enter_sends_it_again() {
    let collected = |step: &serde_json::Value| step["expect"]["result"]["collected"].is_number();
    let host = Host::played("cover-collect-for-payment", collected, "dave");
    let mut open = Open::over(host, "dave");
    open.keys("Enter s t").typed("1").press("Tab").typed("0.01");

    open.press("Enter");
    assert_eq!(
        (open.model.message.as_str(), open.model.failed),
        (
            "Collected from 1 covered borrower. Your order was not placed: send it again.",
            true
        )
    );
    let form = &open.model.order;
    assert_eq!(
        (
            form.sell,
            form.market,
            form.amount.as_str(),
            form.price.as_str()
        ),
        (true, true, "1", "0.01"),
        "the form is as it was typed"
    );

    let mut params = open.host.chain.model.s2.markets[&1].params;
    params.cover.collect_most = 64;
    let set = ex_model::stage2::Action2::SetParams { market: 1, params };
    open.host.act("ex", Action::Two(set)).unwrap();
    open.block();
    open.press("Enter");
    assert_eq!(
        (open.sent(), open.model.message.as_str(), open.model.failed),
        (
            vec!["take".to_string(), "take".to_string()],
            "Order placed",
            false
        )
    );
}

/// WHAT A COLLECTION ONLY IS SAID WITH, by what was asked and by how many
/// (one borrower, or several); and A RESULT THAT COULD NOT BE READ (the
/// receipt's `UNREAD`) is said as neither placed nor collected, the form
/// as it was typed.
#[test]
fn a_collection_only_is_said_by_what_was_asked_and_an_unread_result_as_neither() {
    use ex_client_plugin::api::outcome;
    let order = api::OrderInput {
        market: 1,
        mode: "SPOT".into(),
        side: "SELL".into(),
        amount: 1,
        limit: api::RatioInput { quote: 1, base: 1 },
        kind: "STANDARD".into(),
        expires: None,
        auto: false,
    };
    let said = |ask: Ask, count: u32| model::collected_only(count, ask.not_done());
    assert_eq!(
        [
            said(Ask::PlaceLimit(order), 12),
            said(Ask::Cancel(7), 1),
            said(
                Ask::ExitPool {
                    market: 1,
                    shares: 1
                },
                64
            ),
        ],
        [
            "Collected from 12 covered borrowers. Your order was not placed: send it again.",
            "Collected from 1 covered borrower. Your request did not go through: send it again.",
            "Collected from 64 covered borrowers. Your request did not go through: send it again.",
        ]
    );

    let mut open = Open::new();
    open.keys("Enter s t").typed("2").press("Tab").typed("15");
    // (The order is asked of the plugin; what the plugin then says of it is given here.)
    let _asked = open.model.press("Enter");
    open.model.heard(Ok(api::Receipt {
        outcome: Some(outcome::UNREAD.into()),
        ..api::Receipt::applied("tx")
    }));
    assert_eq!(
        (
            open.model.message.as_str(),
            open.model.failed,
            open.model.order.amount.as_str(),
            open.model.order.price.as_str()
        ),
        (
            "Sent. The result could not be read: check your orders and balances.",
            true,
            "2",
            "15"
        )
    );
}

// APPLIED, AND NO ANSWER HANDED. A word shown says only what the view knows: with the action's own answer,
// what was done ("Order placed", "Order cancelled": the tests above, the host handing the answers); with none
// handed (`Hands::Nothing`: the plugin is handed no answer of its actions, as on a node whose reply carries none),
// that the transaction went through and nothing of its effect, by what was asked. What became of it is what
// the lists then show.

/// An order from the form: "Order submitted", never "Order placed".
#[test]
fn an_order_with_no_answer_handed_is_said_as_submitted_and_never_as_placed() {
    let mut open = Open::new();
    open.host.hands = Hands::Nothing;
    open.keys("Enter b").typed("1.5").press("Tab").typed("19");
    open.press("Enter");
    assert_eq!(
        (open.sent(), open.model.message.as_str()),
        (vec!["placeLimit".to_string()], "Order submitted")
    );
}

/// An order's own cancel: "Cancel submitted", never "Order cancelled".
#[test]
fn a_cancel_with_no_answer_handed_is_said_as_submitted_and_never_as_cancelled() {
    let mut open = Open::new();
    open.host.hands = Hands::Nothing;
    open.host
        .act("alice", limit(1, 0, 1_000, 150, 100))
        .unwrap();
    open.block().press("2").press("c");
    assert_eq!(
        (open.sent(), open.model.message.as_str()),
        (vec!["cancel".to_string()], "Cancel submitted")
    );
}

/// Alice's 33 orders in market 1 (one more than a "cancel all" cancels) and one in market 2; the Orders
/// screen, one of market 1 chosen, and "cancel all" sent with no answer handed.
fn a_cancel_all_sent_with_no_answer_handed() -> Open {
    let mut open = two_markets();
    open.host.hands = Hands::Nothing;
    open.host.act("alice", limit(2, 0, 1_000, 40, 100)).unwrap();
    for _ in 0..33 {
        open.host
            .act("alice", limit(1, 0, 1_000, 150, 100))
            .unwrap();
    }
    open.block().press("2");
    choose(&mut open, 1);
    open.keys("C Enter");
    open
}

/// A "cancel all": "Cancel submitted", never that all were cancelled.
#[test]
fn a_cancel_all_with_no_answer_handed_is_said_as_submitted() {
    let open = a_cancel_all_sent_with_no_answer_handed();
    assert_eq!(
        (open.sent(), open.model.message.as_str()),
        (vec!["cancelAll".to_string()], "Cancel submitted")
    );
}

/// A "cancel all" that is not known to be done says NOTHING OF ORDERS STILL OPEN: the note that more are open
/// (the receipt's `more`, which the plugin reads itself) is of a cancel that was done. The one order left is
/// in the list, as the chain says it.
#[test]
fn a_cancel_all_with_no_answer_handed_says_nothing_of_orders_left() {
    let mut open = a_cancel_all_sent_with_no_answer_handed();
    open.block();
    choose(&mut open, 1);
    assert_eq!(
        (
            open_in(&open, "alice", 1),
            open.text().contains(model::MORE_OPEN)
        ),
        (1, false),
        "{}",
        open.text()
    );
}

/// THE WORDS, by what was asked: one pattern, and none of them a word of a thing done.
#[test]
fn what_is_said_with_no_answer_handed_is_by_what_was_asked() {
    let order = api::OrderInput {
        market: 1,
        mode: "SPOT".into(),
        side: "SELL".into(),
        amount: 1,
        limit: api::RatioInput { quote: 1, base: 1 },
        kind: "STANDARD".into(),
        expires: None,
        auto: false,
    };
    let take = Ask::Take {
        market: 1,
        side: "SELL".into(),
        amount: 1,
        worst_price: api::RatioInput { quote: 1, base: 1 },
        at_least: 0,
    };
    let enter = Ask::EnterPool {
        market: 1,
        base: 1,
        quote: 1,
        at_least: 1,
    };
    let exit = Ask::ExitPool {
        market: 1,
        shares: 1,
    };
    assert_eq!(
        [
            Ask::PlaceLimit(order).submitted(),
            take.submitted(),
            Ask::Cancel(7).submitted(),
            Ask::CancelAll(1).submitted(),
            enter.submitted(),
            exit.submitted(),
            Ask::Claim(7).submitted(),
        ],
        [
            "Order submitted",
            "Order submitted",
            "Cancel submitted",
            "Cancel submitted",
            "Pool entry submitted",
            "Pool exit submitted",
            "Submitted",
        ]
    );
}

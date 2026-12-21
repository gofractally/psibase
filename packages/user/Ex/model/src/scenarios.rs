//! The scripts the vector files are made from. INPUTS ONLY: every `expect`
//! and `final` is written by the model (`ex-vec gen`), then reviewed; the
//! pinned and hand-computed figures are held by tests/hand.rs.
//!
//! The usual market: tokens 1 (base) and 2 (quote), both of precision 4;
//! alice creates it with 1,000,000,000 base and 100,000,000,000 quote
//! (price 100) and fee 1,000 ppm. Near 100 the grid's prices are m/8:
//! `p(801)` is 100.125.

use serde_json::{json, Value};

pub struct V {
    pub(crate) v: Value,
    pub(crate) clock: u32,
}

pub(crate) type Step = (&'static str, Value);

const RICH: u64 = 10_000_000_000_000;

pub fn vec(name: &str, rules: &[&str], note: &str) -> V {
    V {
        v: json!({ "v": 1, "name": name, "rules": rules, "note": note, "config": { "max_levels": 32, "min_take": "10000" }, "tokens": [], "accounts": [], "funds": [], "steps": [] }),
        clock: 1000,
    }
}

impl V {
    pub fn token(mut self, id: u32, precision: u8) -> V {
        self.v["tokens"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "id": id, "precision": precision, "listable": true }));
        self
    }
    pub fn token_as(mut self, t: Value) -> V {
        self.v["tokens"].as_array_mut().unwrap().push(t);
        self
    }
    fn account(&mut self, a: &str) {
        let list = self.v["accounts"].as_array_mut().unwrap();
        if a != "ex" && !list.iter().any(|x| x == a) {
            list.push(json!(a));
        }
    }
    pub fn fund(mut self, account: &str, token: u32, spot: u64) -> V {
        self.account(account);
        self.v["funds"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "account": account, "token": token, "spot": spot.to_string() }));
        self
    }
    pub fn fund_as(mut self, f: Value) -> V {
        self.account(f["account"].as_str().unwrap());
        self.v["funds"].as_array_mut().unwrap().push(f);
        self
    }
    pub fn wallet(mut self, account: &str, token: u32, amount: u64) -> V {
        self.account(account);
        self.v["funds"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "account": account, "token": token, "wallet": amount.to_string() }));
        self
    }
    /// Marks the vector as one the real Tokens cannot play (README).
    pub fn model_only(mut self, why: &str) -> V {
        self.v["modelOnly"] = json!(why);
        self
    }
    pub fn max_levels(mut self, n: u32) -> V {
        self.v["config"]["max_levels"] = json!(n);
        self
    }
    /// The least take the vector plays at (the default is the service's
    /// own, 10,000 atoms): 1 where the vector's takes are of a few atoms.
    pub fn min_take(mut self, n: u64) -> V {
        self.v["config"]["min_take"] = json!(n.to_string());
        self
    }
    pub fn at(mut self, time: u32) -> V {
        self.clock = time;
        self
    }
    pub fn step(mut self, sender: &str, s: Step) -> V {
        self.account(sender);
        self.v["steps"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "time": self.clock, "sender": sender, "action": s.0, "args": s.1 }));
        self.clock += 1;
        self
    }
    /// Tokens 1 and 2 of precision 4, four rich accounts.
    pub fn people(mut self) -> V {
        self = self.token(1, 4).token(2, 4);
        for a in ["alice", "bob", "carol", "dave"] {
            self = self.fund(a, 1, RICH).fund(a, 2, RICH);
        }
        self
    }
    /// The usual market, number 1, created by alice.
    pub fn usual(self) -> V {
        self.people()
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1000))
    }
    pub fn done(self) -> (String, Value) {
        (self.v["name"].as_str().unwrap().to_string(), self.v)
    }
}

/// THE LEAST TAKE (point 6, (b)): `take-least-*`. Tokens of 6 decimals
/// where the figure itself is shown (one whole token is 1,000,000 atoms,
/// over the default of 10,000), coarse tokens where the bound of one whole
/// token is.
fn least_takes() -> Vec<(String, Value)> {
    let six = |name: &str, rules: &[&str], note: &str, quote: u64| {
        let mut v = vec(name, rules, note).token(1, 6).token(2, 6);
        for a in ["alice", "bob", "carol"] {
            v = v.fund(a, 1, RICH).fund(a, 2, RICH);
        }
        v.step("alice", create(1, 2, 1_000_000_000, quote, 1000))
    };
    let mut coarse = vec("take-least-coarse", &["9"], "The least take is never more than ONE WHOLE TOKEN of the token paid with: min(max(1, figure), 10^precision). The base has 2 decimals (one token is 100 atoms), the quote none (one token is one atom); the figure is the default, 10,000. A sell of 98 hands over 99 with its fee of 1: `order too small`. A sell of 99 hands over 100, one whole token: taken (the figure alone would refuse it). A buy of one atom pays with a token that has no decimals: its least is one atom, and it is taken.")
        .token(1, 2)
        .token(2, 0);
    for a in ["alice", "bob", "carol"] {
        coarse = coarse.fund(a, 1, RICH).fund(a, 2, RICH);
    }
    vec![
        six("take-least-default", &["9"], "Point 6, (b): a take that would hand over less than the least is refused `order too small`. The least is the configuration's figure, 10,000 atoms on a fresh service, of the token the take PAYS WITH; what is measured is what the take hands over, the amount traded and its fee. Pool 1,000,000,000 : 1,000,000,000 at 0.1%, tokens of 6 decimals. A buy of 9,988 costs 9,989 and a fee of 10: 9,999, refused. A buy of 9,989 costs 9,990 and 10: 10,000, taken. A sell of 9,989 hands over 9,989 and a fee of 10: 9,999, refused; of 9,990: 10,000, taken. Measured on the FILL: a sell of 1,000,000 whose worst price lets only a few thousand atoms through is refused whole (and `filled too little` comes first where `atLeast` asks for more); with a worst price that lets more than the least through it is filled in part. `take` only: a limit order of 5,000 that is filled at once is held by N5, not by the least take.", 1_000_000_000)
            .step("carol", take(1, BUY, 9_988, ANY_BUY, 0))
            .step("carol", take(1, BUY, 9_989, ANY_BUY, 0))
            .step("bob", take(1, SELL, 9_989, ANY_SELL, 0))
            .step("bob", take(1, SELL, 9_990, ANY_SELL, 0))
            .step("bob", take(1, SELL, 1_000_000, (999_990, 1_000_000), 0))
            .step("bob", take(1, SELL, 1_000_000, (999_990, 1_000_000), 1_000_000))
            .step("bob", take(1, SELL, 1_000_000, (999_970, 1_000_000), 0))
            .step("carol", limit(1, SELL, 5_000, (1, 2)))
            .done(),
        six("take-least-side", &["9"], "The least take is measured on what the taker HANDS OVER, not on what he gets. Pool 1,000,000,000 : 100,000,000,000 (a price of 100) at 0.1%, tokens of 6 decimals, the default figure of 10,000. A sell of 9,989 hands over 9,999 base with its fee and is refused, though it would be paid about 998,000 quote atoms. A buy of 100 base atoms is taken: it hands over 10,001 quote and a fee of 11, though it gets only 100 atoms. A buy of 99 hands over 9,911 and is refused.", 100_000_000_000)
            .step("bob", take(1, SELL, 9_989, ANY_SELL, 0))
            .step("carol", take(1, BUY, 100, ANY_BUY, 0))
            .step("carol", take(1, BUY, 99, ANY_BUY, 0))
            .done(),
        coarse
            .step("alice", create(1, 2, 1_000_000, 1_000_000, 1000))
            .step("bob", take(1, SELL, 98, ANY_SELL, 0))
            .step("bob", take(1, SELL, 99, ANY_SELL, 0))
            .step("carol", take(1, BUY, 1, ANY_BUY, 0))
            .done(),
        six("take-least-set", &["9", "11b"], "Rule 11b: only `ex` sets the least take (`not owner`); any number, and the least is max(1, figure) atoms held to one whole token. `configChanged` says both figures of the configuration whichever was set. Pool 1,000,000,000 : 1,000,000,000 at 0.1%, tokens of 6 decimals. At 250: a sell of 248 hands over 249 and is refused, a sell of 249 hands over 250 and is taken (the default would refuse it). At 0 and at 1 a buy of one atom is taken: both mean no least. `setMaxLevels` then says the least take as it stands. At 20,000,000, more than one whole token (1,000,000 atoms): a sell of 998,999 hands over 999,999 with its fee of 1,000 and is refused; a sell of 999,000 hands over one whole token and is taken.", 1_000_000_000)
            .step("mallory", set_least(1))
            .step("ex", set_least(250))
            .step("bob", take(1, SELL, 248, ANY_SELL, 0))
            .step("bob", take(1, SELL, 249, ANY_SELL, 0))
            .step("ex", set_least(0))
            .step("carol", take(1, BUY, 1, ANY_BUY, 0))
            .step("ex", set_least(1))
            .step("carol", take(1, BUY, 1, ANY_BUY, 0))
            .step("ex", set_max(8))
            .step("ex", set_least(20_000_000))
            .step("bob", take(1, SELL, 998_999, ANY_SELL, 0))
            .step("bob", take(1, SELL, 999_000, ANY_SELL, 0))
            .done(),
    ]
}

/// The grid price `m / 8` as a limit.
pub fn p(m: u64) -> (u64, u64) {
    (m, 8)
}
/// The grid's top, (1023, 54): 18,428,729,675,200,069,632 quote atoms a base atom.
pub const GRID_TOP: (u64, u64) = (1023 << 54, 1);
/// The grid's bottom, (512, -64): one quote atom for 2^55 base atoms.
pub const GRID_BOTTOM: (u64, u64) = (1, 1 << 55);
pub const ANY_BUY: (u64, u64) = (u64::MAX, 1);
pub const ANY_SELL: (u64, u64) = (1, u64::MAX);
pub const BUY: u8 = 0;
pub const SELL: u8 = 1;

fn n(v: u64) -> String {
    v.to_string()
}
pub fn open(token: u32) -> Step {
    ("open", json!({ "token": token }))
}
pub fn create(base: u32, quote: u32, x: u64, y: u64, fee: u32) -> Step {
    (
        "createMarket",
        json!({ "base": base, "quote": quote, "baseAmount": n(x), "quoteAmount": n(y), "feePpm": fee }),
    )
}
/// Point (e): `createMarket` with its two last, optional fields: a name that is `None` is
/// a key not written, as an older caller sends the action.
pub fn create_named(
    (base, quote): (u32, u32),
    (x, y): (u64, u64),
    fee: u32,
    names: [Option<&str>; 2],
) -> Step {
    let (name, mut args) = create(base, quote, x, y, fee);
    for (key, given) in ["baseName", "quoteName"].into_iter().zip(names) {
        if let Some(text) = given {
            args[key] = json!(text);
        }
    }
    (name, args)
}
pub fn enter(market: u32, base: u64, quote: u64, at_least: u64) -> Step {
    (
        "enterPool",
        json!({ "market": market, "base": n(base), "quote": n(quote), "atLeast": n(at_least) }),
    )
}
/// Rule 4b, the read: what of the market's other token goes with `amount` of `token`.
pub fn proportion(market: u32, token: u32, amount: u64) -> Step {
    (
        "inProportion",
        json!({ "market": market, "token": token, "amount": n(amount) }),
    )
}
/// Rule 4c: enters with `amount` of `token` and what goes with it of the
/// market's other token, if that is at most `at_most`.
pub fn enter_in(market: u32, token: u32, amount: u64, at_most: u64) -> Step {
    (
        "enterInProportion",
        json!({ "market": market, "token": token, "amount": n(amount), "atMost": n(at_most) }),
    )
}
pub fn exit(market: u32, shares: u64, least: (u64, u64)) -> Step {
    (
        "exitPool",
        json!({ "market": market, "shares": n(shares), "atLeast": { "base": n(least.0), "quote": n(least.1) } }),
    )
}
pub fn order(market: u32, mode: u8, side: u8, amount: u64, limit: (u64, u64), kind: u8) -> Step {
    (
        "placeLimit",
        json!({ "order": { "market": market, "mode": mode, "side": side, "amount": n(amount), "limit": { "quote": n(limit.0), "base": n(limit.1) }, "kind": kind } }),
    )
}
/// A standard limit order: takes, then rests back.
pub fn limit(market: u32, side: u8, amount: u64, at: (u64, u64)) -> Step {
    order(market, 0, side, amount, at, 0)
}
/// Post only.
pub fn post(market: u32, side: u8, amount: u64, at: (u64, u64)) -> Step {
    order(market, 0, side, amount, at, 1)
}
pub fn cancel(id: u64) -> Step {
    ("cancel", json!({ "order": n(id) }))
}
pub fn cancel_all(market: u32) -> Step {
    ("cancelAll", json!({ "market": market }))
}
pub fn claim(id: u64) -> Step {
    ("claim", json!({ "order": n(id) }))
}
pub fn take_as(
    market: u32,
    mode: u8,
    side: u8,
    amount: u64,
    worst: (u64, u64),
    at_least: u64,
) -> Step {
    (
        "take",
        json!({ "market": market, "mode": mode, "side": side, "amount": n(amount), "worstPrice": { "quote": n(worst.0), "base": n(worst.1) }, "atLeast": n(at_least) }),
    )
}
pub fn take(market: u32, side: u8, amount: u64, worst: (u64, u64), at_least: u64) -> Step {
    take_as(market, 0, side, amount, worst, at_least)
}
pub fn set_max(v: u32) -> Step {
    ("setMaxLevels", json!({ "n": v }))
}
pub fn set_least(v: u64) -> Step {
    ("setMinTake", json!({ "n": n(v) }))
}
pub fn move_tokens(token: u32, from: &str, to: &str, amount: u64) -> Step {
    (
        "tokens.transfer",
        json!({ "token": token, "from": from, "to": to, "amount": n(amount) }),
    )
}
pub fn margin(action: &'static str) -> Step {
    (action, json!({ "market": 1, "token": 1, "amount": "1" }))
}

pub fn all() -> Vec<(String, Value)> {
    let mut out = vec![];
    out.extend(basics());
    out.extend(names());
    out.extend(book());
    out.extend(takes());
    out.extend(least_takes());
    out.extend(pools());
    out.extend(proportions());
    out.extend(entries_in_proportion());
    out.extend(edges());
    out.extend(adversarial());
    // Stage 2 (vectors-2.md): the families of the sub-stages built.
    out.extend(crate::scenarios2::all());
    out
}

/// Point (e): THE MARKET'S SHORT NAMES (`names-*`).
fn names() -> Vec<(String, Value)> {
    // Tokens 1 and 2, a pool of 1,000,000 atoms of each, at `fee`.
    let named = |fee: u32, base: Option<&str>, quote: Option<&str>| {
        create_named((1, 2), (1_000_000, 1_000_000), fee, [base, quote])
    };
    vec![
        vec("names-given", &["3"], "Point (e), THE MARKET'S SHORT NAMES: the creator names the two tokens as this market shows them. `createMarket`'s last two fields, `baseName` and `quoteName`, are each optional and each 0 to 8 characters of A to Z and 0 to 9. (1) `BTC` and `USD`: event 0 carries both as its last two fields, and the market's query answers them. (2) Eight characters, a digit among them, and the quote's name not written: event 0 says the empty text for it, and so does the query. (3) An empty name is a name not given; one character is a name. (4) A trade later: the names are the row's, no action changes them. Two markets need not have different names: these three are one pair of tokens at three fees.")
            .people()
            .step("alice", named(1000, Some("BTC"), Some("USD")))
            .step("alice", named(2000, Some("ABCDEFG8"), None))
            .step("alice", named(3000, Some(""), Some("0")))
            .step("bob", take(1, BUY, 10_000, ANY_BUY, 0))
            .done(),
        vec("names-absent", &["3"], "Point (e), THE OLDER CALLER: (1) `createMarket` sent with its five fields and neither name (the two keys are not in the step's `args`) is read as before, and event 0 carries the two names, empty. (2) Both names sent empty: the same.")
            .people()
            .step("alice", create(1, 2, 1_000_000, 1_000_000, 1000))
            .step("alice", named(2000, Some(""), Some("")))
            .done(),
        vec("names-too-long", &["3"], "Point (e): a name of nine characters is refused, `bad name`: as the base's name (1), as the quote's (2), letters or digits. (3) Eight are kept.")
            .people()
            .step("alice", named(1000, Some("ABCDEFGHI"), Some("USD")))
            .step("alice", named(1000, Some("BTC"), Some("123456789")))
            .step("alice", named(1000, Some("ABCDEFGH"), Some("12345678")))
            .done(),
        vec("names-lowercase", &["3"], "Point (e): a lowercase letter is refused, `bad name`: a name all in lowercase (1), one letter of the quote's name (2). The page converts what is typed; the action does not. (3) In capitals it is a market.")
            .people()
            .step("alice", named(1000, Some("btc"), Some("USD")))
            .step("alice", named(1000, Some("BTC"), Some("Usd")))
            .step("alice", named(1000, Some("BTC"), Some("USD")))
            .done(),
        vec("names-bad-character", &["3"], "Point (e): a character that is neither a capital letter A to Z nor a digit is refused, `bad name`: a hyphen (1), a space (2), a full stop (3), a capital letter outside A to Z (4: a C with a cedilla). (5) Without them it is a market.")
            .people()
            .step("alice", named(1000, Some("BT-C"), Some("USD")))
            .step("alice", named(1000, Some("BTC"), Some("US D")))
            .step("alice", named(1000, Some("BTC."), Some("USD")))
            .step("alice", named(1000, Some("BT\u{c7}"), Some("USD")))
            .step("alice", named(1000, Some("BTC"), Some("USD")))
            .done(),
        vec("names-refusal-place", &["3"], "Point (e), where `bad name` stands among rule 3's refusals: with the checks of the arguments' form, after `bad fee` and before anything is read of what exists. (1) A bad name and a fee over the most: `bad fee`. (2) A market. (3) A bad name for that same pair and fee: `bad name`, not `market exists`. (4) A bad name and a pool of nothing: `bad name`, not `pool too small`.")
            .people()
            .step("alice", named(100_001, Some("btc"), None))
            .step("alice", named(1000, Some("BTC"), Some("USD")))
            .step("alice", named(1000, Some("btc"), None))
            .step(
                "alice",
                create_named((1, 2), (0, 0), 2000, [Some("btc"), None]),
            )
            .done(),
    ]
}

fn basics() -> Vec<(String, Value)> {
    vec![
        // The format's example, with its expectations from the model.
        vec("pool-leg-pinned", &["0", "3", "9", "N2", "N4", "TS A1"], "Trade's pinned pool leg (trade-spec-stage1.md section 3 and A1) as a take bounded by the Ratio 801/8 = 100.125.")
            .token(1, 4)
            .token(2, 4)
            .fund("alice", 1, 1_000_000_000)
            .fund("alice", 2, 100_000_000_000)
            .fund("bob", 2, 200_000_000)
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1000))
            .step("bob", take(1, BUY, 1_000_000, p(801), 0))
            .step("bob", take(1, BUY, 1_000_000, p(801), 1_000_000))
            .done(),
        vec("open-once", &["0", "1", "2", "S1", "E6"], "Rule 0: a spot row is opened once, on 0x23, by its owner's action; the deposit and the withdrawal are the person's own transfers; nobody else can pay into or take from the row.")
            .token(1, 4)
            .wallet("alice", 1, 1000)
            .wallet("bob", 1, 1000)
            .step("bob", move_tokens(1, "bob.bob.0.0", "ex.bob.16.0", 10))
            .step("alice", open(1))
            .step("alice", move_tokens(1, "alice.alice.0.0", "ex.alice.16.0", 500))
            .step("alice", open(1))
            .step("alice", move_tokens(1, "ex.alice.16.0", "alice.alice.0.0", 200))
            .step("alice", open(9))
            .step("bob", move_tokens(1, "ex.alice.16.0", "bob.bob.0.0", 1))
            .step("bob", move_tokens(1, "bob.bob.0.0", "ex.alice.16.0", 1))
            .step("alice", move_tokens(1, "ex.alice.16.0", "alice.alice.0.0", 301))
            .done(),
        vec("create-refusals", &["3", "N6", "E2"], "Rule 3: every refusal in the order written (`pool too small`: no atom of the base, no atom of the quote); then a market, of one atom of each (N6: the least there is); `market exists` in both orientations; the same pair at another fee is a market of its own.")
            .people()
            .token_as(json!({ "id": 5, "precision": 4, "listable": false }))
            .fund("alice", 5, RICH)
            .step("alice", create(1, 1, 1_000_000, 1_000_000, 1000))
            .step("alice", create(9, 2, 1_000_000, 1_000_000, 1000))
            .step("alice", create(1, 9, 1_000_000, 1_000_000, 1000))
            .step("alice", create(5, 2, 1_000_000, 1_000_000, 1000))
            .step("alice", create(1, 5, 1_000_000, 1_000_000, 1000))
            .step("alice", create(1, 2, 1_000_000, 1_000_000, 100_001))
            .step("alice", create(1, 2, 0, 1_000_000, 1000))
            .step("alice", create(1, 2, 1_000_000, 0, 1000))
            .step("alice", create(1, 2, RICH + 1, 1_000_000, 1000))
            .step("alice", create(1, 2, 1_000_000, RICH + 1, 1000))
            .step("alice", create(1, 2, 1, 1, 1000))
            .step("bob", create(1, 2, 1_000_000, 1_000_000, 1000))
            .step("bob", create(2, 1, 1_000_000, 1_000_000, 1000))
            .step("bob", create(2, 1, 1_000_000, 1_000_000, 100_000))
            .step("bob", create(1, 2, 1_000_000, 1_000_000, 0))
            .done(),
        vec("create-first-shares", &["3", "I4", "I5"], "The first shares are the base amount (TS 3), whatever the quote; the share token is the next token id and has the base's precision.")
            .people()
            .step("alice", create(1, 2, 20_000, 1_000_000, 3000))
            .step("alice", create(2, 1, 1_000_000, 20_000, 2000))
            .done(),
        vec("create-precisions", &["3", "N6"], "N6: one atom of each token is the least pool, whatever the base's precision: 0, 6 and 8 (Tokens allows no more than 8). No whole unit is asked for and no number of atoms; only an amount of nothing is `pool too small`.")
            .token(1, 0)
            .token(2, 6)
            .token(3, 8)
            .fund("alice", 1, RICH)
            .fund("alice", 2, RICH)
            .fund("alice", 3, RICH)
            .step("alice", create(1, 2, 0, 5_000, 1000))
            .step("alice", create(1, 2, 1, 5_000, 1000))
            .step("alice", create(2, 1, 1, 0, 2000))
            .step("alice", create(2, 1, 1, 1, 2000))
            .step("alice", create(3, 1, 0, 0, 1000))
            .step("alice", create(3, 1, 2_047, 1, 1000))
            .done(),
        vec("place-least-pool", &["6", "N6", "TS A2", "TS 6"], "N6 where an order is placed (TS A2: a bid crosses the pool when one atom can be bought within its price). Market 1 is the least pool there is, one atom of each: its last atom is not for sale, so a bid crosses nothing at any price and rests, post only too, at four times the pool's price. Market 2 holds two base atoms to one quote atom: one atom is bought for 1 and the pool then stands at 2. A post-only bid at 2 `would cross`; one grid position under 2 rests; a plain bid at 2 takes that one atom from the pool (1, and a fee of 1) and rests the other 99; the pool is then at its last base atom and a post-only bid at 2 rests.")
            .people()
            .step("alice", create(1, 2, 1, 1, 1000))
            .step("bob", post(1, BUY, 100, (4, 1)))
            .step("alice", create(1, 2, 2, 1, 2000))
            .step("bob", post(2, BUY, 100, (2, 1)))
            .step("bob", post(2, BUY, 100, (1023, 512)))
            .step("bob", limit(2, BUY, 100, (2, 1)))
            .step("bob", post(2, BUY, 100, (2, 1)))
            .done(),
        vec("place-margin-not-open", &["12", "6", "9"], "Rule 12 and the `mode` of rules 6 and 9: everything of margin answers `margin not open` in stage 1.")
            .usual()
            .step("bob", margin("toMargin"))
            .step("bob", margin("toSpot"))
            .step("bob", margin("withdrawMargin"))
            .step("bob", order(1, 1, BUY, 1000, p(799), 1))
            .step("bob", take_as(1, 1, BUY, 1000, p(801), 0))
            .done(),
    ]
}

fn book() -> Vec<(String, Value)> {
    let mut out = vec![
        vec("place-refusals", &["6", "N2", "N3", "N5", "E2"], "Rule 6: every refusal in the order written, post only; then orders that rest. `bad kind` is asked with kind 3, a kind no build has (2 is LEND, stage 2's lend order: a build that has lend orders answers it by rule 6L). The minimum at 100 is ceil(10^4 / 800) = 13 base atoms.")
            .usual()
            .step("bob", post(9, BUY, 1000, p(799)))
            .step("bob", order(9, 1, BUY, 1000, p(799), 1))
            .step("bob", order(1, 1, 2, 1000, p(799), 1))
            .step("bob", order(1, 0, 2, 1000, p(799), 3))
            .step("bob", order(1, 0, BUY, 0, p(799), 3))
            .step("bob", order(1, 0, BUY, 0, (0, 8), 1))
            .step("bob", post(1, BUY, 0, p(799)))
            .step("bob", post(1, BUY, 1000, (0, 8)))
            .step("bob", post(1, BUY, 1000, (8, 0)))
            .step("bob", post(1, BUY, 1000, (1, u64::MAX)))
            .step("bob", post(1, BUY, 12, p(800)))
            .step("bob", post(1, BUY, RICH, p(800)))
            .step("bob", post(1, SELL, RICH + 1, p(801)))
            .step("bob", post(1, BUY, 1000, p(801)))
            .step("bob", post(1, SELL, 1000, p(799)))
            .step("bob", post(1, BUY, 13, p(800)))
            .step("bob", post(1, SELL, 13, p(801)))
            .step("carol", post(1, BUY, 1000, p(801)))
            .step("carol", post(1, SELL, 1000, p(800)))
            .step("carol", post(1, BUY, 1000, p(802)))
            .done(),
        vec("place-minimum", &["6", "N5"], "N5 where a price is under one quote atom a base atom: at 0.125 (512, -12), precision 0, the minimum is one atom by MINB but 8 atoms by quote_floor(b, P) >= 1; at 0.25, 4 atoms.")
            .token(1, 0)
            .token(2, 0)
            .fund("alice", 1, RICH)
            .fund("alice", 2, RICH)
            .fund("bob", 1, RICH)
            .fund("bob", 2, RICH)
            .step("alice", create(1, 2, 1_000_000, 125_000, 1000))
            .step("bob", post(1, BUY, 7, (1, 8)))
            .step("bob", post(1, BUY, 8, (1, 8)))
            .step("bob", post(1, SELL, 3, (1, 4)))
            .step("bob", post(1, SELL, 4, (1, 4)))
            .done(),
        vec("place-join-pinned", &["6", "9", "TS 6", "TS A1"], "Trade's pinned level: an ask at (801, -3) of 300,000; a buy reaches it by the pinned pool leg (624,414) and takes 200,000 for 20,025,000, fee 20,025, acc += 1231320166920112570368, due += 20,025,000; an order of 50,000 joining afterwards gets 150,000 shares; the first maker has earned 20,025,000.")
            .usual()
            .step("bob", post(1, SELL, 300_000, p(801)))
            .step("carol", take(1, BUY, 824_414, p(801), 824_414))
            .step("dave", post(1, SELL, 50_000, p(801)))
            .step("bob", claim(1))
            .done(),
        vec("place-nearly-empty", &["6", "8", "E5", "TS A4", "TS A5"], "TS A4: an open generation with S > R * 65536 is closed as it is when the next order would join it, and a new one is opened; the old order gets its last R back by claim and, alone in its generation, all the level was paid; with it gone the generation is removed (E5) and nothing is left for the pot.")
            .usual()
            .step("carol", take(1, BUY, 624_414, p(801), 0))
            .step("bob", post(1, SELL, 10_000_000, p(801)))
            .step("carol", take(1, BUY, 9_999_900, p(801), 9_999_900))
            .step("dave", post(1, SELL, 50_000, p(801)))
            .step("bob", claim(1))
            .step("carol", take(1, BUY, 50_000, p(801), 50_000))
            .step("dave", claim(2))
            .done(),
        vec("back-between", &["6", "N3"], "N3: a typed price between two grid prices rests BACK: a buy at 100.1 rests at 100.0, a sell at 100.1 at 100.125 (the nearest would be 100.125 for both); a price on the grid rests there.")
            .usual()
            .step("bob", post(1, BUY, 1000, (1001, 10)))
            .step("bob", post(1, SELL, 1000, (1001, 10)))
            .step("carol", post(1, SELL, 1000, (20045, 200)))
            .step("carol", post(1, BUY, 1000, (19955, 200)))
            .step("dave", post(1, BUY, 1000, p(799)))
            .step("dave", post(1, SELL, 1000, p(802)))
            .done(),
        vec("back-out-of-range", &["6", "N3"], "N3: a buy limit under the smallest price (512 * 2^-64 = 2^-55) has no price at or under it: `bad price`. At exactly 2^-55 it has one (the order is then only too small). A sell at the top of what a Ratio can say, 2^64 - 1, rests at the next price up, (512, 55) = 2^64.")
            .usual()
            .step("bob", post(1, BUY, 1000, (1, 36028797018963969)))
            .step("bob", post(1, BUY, 1000, (1, 36028797018963968)))
            .step("bob", post(1, SELL, 1000, (u64::MAX, 1)))
            .done(),
        vec("claim-partial", &["8", "E4", "E5", "E6", "I3", "TS A5", "TS A6"], "Rule 8: two makers of 13 and 14 atoms in one ask generation; a part fill; claims that pay and keep the order; a claim with nothing to pay (`nothing done`); the fill of the rest closes the generation; the claims then remove the orders, and the last, alone by then, is paid what is left of `due`, the atom the other's rounding left with it (point 6, 3): nothing goes PAID -> POOL.")
            .min_take(1)
            .usual()
            .step("carol", take(1, BUY, 624_414, p(801), 0))
            .step("bob", post(1, SELL, 13, p(801)))
            .step("dave", post(1, SELL, 14, p(801)))
            .step("carol", take(1, BUY, 10, p(801), 10))
            .step("bob", claim(1))
            .step("bob", claim(1))
            .step("carol", take(1, BUY, 17, p(801), 17))
            .step("dave", claim(2))
            .step("bob", claim(1))
            .step("bob", claim(1))
            .done(),
        vec("claim-two-generations", &["8", "I3"], "A claim is paid from its own generation's due: generation 0 of the level is filled and closed, generation 1 is part filled; each maker claims what its own generation was paid.")
            .usual()
            .step("carol", take(1, BUY, 624_414, p(801), 0))
            .step("bob", post(1, SELL, 1000, p(801)))
            .step("carol", take(1, BUY, 1000, p(801), 1000))
            .step("dave", post(1, SELL, 3000, p(801)))
            .step("carol", take(1, BUY, 500, p(801), 500))
            .step("dave", claim(2))
            .step("bob", claim(1))
            .step("carol", take(1, BUY, 2500, p(801), 2500))
            .step("dave", claim(2))
            .done(),
        vec("claim-refusals", &["8"], "Rule 8: `no order`, `not owner`, `nothing done`.")
            .usual()
            .step("bob", post(1, SELL, 1000, p(801)))
            .step("bob", claim(7))
            .step("carol", claim(1))
            .step("bob", claim(1))
            .done(),
        vec("claim-bid-pinned", &["8", "9", "TS G1", "TS Q1"], "Trade's pinned bid: a bid level at (799, -3) holding 999,949 quote can buy at most 10,012 base; a sell reaches it by a pool leg of 625,586 and sells 5,000 into it for 499,375. Then the level is sold down until it cannot buy one atom more: it is closed in that take (Q1) and its last R goes back to its order by claim.")
            .min_take(1)
            .usual()
            .step("bob", post(1, BUY, 10_012, p(799)))
            .step("carol", take(1, SELL, 630_586, p(799), 630_586))
            .step("carol", take(1, SELL, 5_012, p(799), 5_012))
            .step("carol", take(1, SELL, 5_012, p(799), 0))
            .step("bob", claim(1))
            .done(),
        vec("claim-past-u64-ask", &["8", "7", "I3", "TS A5"], "Rule 8's last line (2026-12-19): an order that was PAID stands at its level's `acc`, so what it can claim is what it earned since, never a figure since it joined. An ask of 3 atoms at the grid's top (1023, 54), P = 18,428,729,675,200,069,632 quote atoms a base atom (precisions 0 and 8): a buy of 1,000,000 takes all the pool sells (999,999: its last atom stays) and one atom of the ask, which is sold for P and claimed; the quote goes back to the buyer by three transfers of Tokens (spot to wallet, wallet to wallet, wallet to spot); a second ask of 1 atom joins with floor(1 * 3 / 2) = 1 share; one more atom is sold for P. Order 1 has then earned 1.75 P since it joined, more than a u64 holds: by the rule before, `claim` and `cancel` of it were `overflow` for good and its proceeds could not leave. It is paid 3 * (P / 4) = 13,821,547,256,400,052,224 and order 2 P / 4 = 4,607,182,418,800,017,408; the cancels give back the atom each still has resting, and nothing stays unclaimed.")
            .token(1, 0)
            .token(2, 8)
            .fund("alice", 1, 1 << 40)
            .fund("alice", 2, 1 << 40)
            .fund("mallory", 1, 1 << 40)
            .fund("mallory", 2, 1 << 40)
            .fund("bob", 1, 1 << 40)
            .fund("bob", 2, 18_440_000_000_000_000_000)
            .step("alice", create(1, 2, 1_000_000, 1_000_000, 100))
            .step("mallory", limit(1, SELL, 3, GRID_TOP))
            .step("bob", take(1, BUY, 1_000_000, GRID_TOP, 0))
            .step("mallory", claim(1))
            .step("mallory", move_tokens(2, "ex.mallory.16.0", "mallory.mallory.0.0", 18_428_730_774_711_697_408))
            .step("mallory", move_tokens(2, "mallory.mallory.0.0", "bob.bob.0.0", 18_428_730_774_711_697_408))
            .step("bob", move_tokens(2, "bob.bob.0.0", "ex.bob.16.0", 18_428_730_774_711_697_408))
            .step("mallory", limit(1, SELL, 1, GRID_TOP))
            .step("bob", take(1, BUY, 1, GRID_TOP, 0))
            .step("mallory", claim(1))
            .step("mallory", claim(2))
            .step("mallory", cancel(1))
            .step("mallory", cancel(2))
            .done(),
        vec("claim-past-u64-bid", &["8", "7", "I3", "TS A5"], "The mirror of `claim-past-u64-ask` for a bid, whose proceeds are BASE: a bid for 2^64 - 1 base atoms at the grid's bottom (512, -64), one quote atom for 2^55 base atoms, rests 512 quote atoms. A sell of 10^12 - 1,000,000 through the pool (on its kept product, 10^12, the pool then holds its last quote atom; the hand-over gives the rest to the level) and of 2^63 + 2^55 - 1 into the level takes 256 of them; the bidder claims that base and passes it back to the seller by three transfers of Tokens; a sell of 2^63 - 1 takes 255 more. The order has then earned 2^64 + 2^55 - 2 base since it joined, more than a u64 holds, with no second order at the level. It is paid the 2^63 - 1 it earned since it was last paid, and the cancel gives back the quote atom still resting.")
            .token(1, 0)
            .token(2, 8)
            .fund("alice", 1, 1 << 40)
            .fund("alice", 2, 1 << 40)
            .fund("mallory", 1, 1 << 40)
            .fund("mallory", 2, 1 << 40)
            .fund("bob", 1, 9_300_000_000_000_000_000)
            .step("alice", create(1, 2, 1_000_000, 1_000_000, 100))
            .step("mallory", limit(1, BUY, u64::MAX, GRID_BOTTOM))
            .step("bob", take(1, SELL, 1_000_000_000_000 - 1_000_000 + (1 << 63) + (1 << 55) - 1, GRID_BOTTOM, 0))
            .step("mallory", claim(1))
            .step("mallory", move_tokens(1, "ex.mallory.16.0", "mallory.mallory.0.0", (1 << 63) + (1 << 55) - 1))
            .step("mallory", move_tokens(1, "mallory.mallory.0.0", "bob.bob.0.0", (1 << 63) + (1 << 55) - 1))
            .step("bob", move_tokens(1, "bob.bob.0.0", "ex.bob.16.0", (1 << 63) + (1 << 55) - 1))
            .step("bob", take(1, SELL, (1 << 63) - 1, GRID_BOTTOM, 0))
            .step("mallory", claim(1))
            .step("mallory", cancel(1))
            .done(),
        vec("cancel-plain", &["7", "E4", "E6", "I2"], "Rule 7: `no order`, `not owner`; a cancel with nothing earned (one transfer); a cancel after a part fill (the rest LEVEL -> SPOT, the proceeds PAID -> SPOT); a second cancel finds no order.")
            .usual()
            .step("carol", take(1, BUY, 624_414, p(801), 0))
            .step("bob", post(1, SELL, 1000, p(801)))
            .step("bob", post(1, BUY, 1000, p(790)))
            .step("bob", cancel(9))
            .step("carol", cancel(1))
            .step("bob", cancel(2))
            .step("carol", take(1, BUY, 400, p(801), 400))
            .step("bob", cancel(1))
            .step("bob", cancel(1))
            .done(),
    ];
    let mut many = vec("cancel-all", &["7b"], "Rule 7b: 34 orders of one account; cancelAll removes the 32 of lowest id and answers cancelled 32, more true (19 Dec: the answer says whether more of the sender's orders of the market remain beyond the last one it judged); again: 2, more false; again: `nothing done`. Another account's orders are not touched.").usual().step("carol", post(1, BUY, 100, p(700)));
    for i in 0..34 {
        many = many.step("bob", post(1, BUY, 100, p(700 + i)));
    }
    out.push(
        many.step("bob", cancel_all(9))
            .step("dave", cancel_all(1))
            .step("bob", cancel_all(1))
            .step("bob", cancel_all(1))
            .step("bob", cancel_all(1))
            .done(),
    );
    out
}

fn takes() -> Vec<(String, Value)> {
    let mut out = vec![
        vec("take-pool-pinned", &["9", "N2", "N4", "I1", "I6", "TS A1"], "The pinned pool leg as a buy, then a sell of the same pool back down to 100 as a Ratio: the fee of a sell is in base, on top.")
            .usual()
            .step("bob", take(1, BUY, 1_000_000, p(801), 0))
            .step("bob", take(1, SELL, 1_000_000, p(800), 0))
            .step("bob", take(1, SELL, 1_000_000, p(800), 0))
            .done(),
        vec("take-pool-bound", &["9", "N2"], "The Ratio bound hit exactly and one atom either side. A buy of 1,000,000 from this pool costs 100,100,101 and leaves it at exactly 100,100,100,101 / 999,000,000. With that limit a buy of 2,000,000 takes exactly 1,000,000; with the limit's quote one less it takes less; one more, no more than 1,000,000 (the next atom is still dearer). Three markets of the same pool (three fees).")
            .people()
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1000))
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 2000))
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 3000))
            .step("bob", take(1, BUY, 2_000_000, (100_100_100_101, 999_000_000), 0))
            .step("bob", take(2, BUY, 2_000_000, (100_100_100_100, 999_000_000), 0))
            .step("bob", take(3, BUY, 2_000_000, (100_100_100_102, 999_000_000), 0))
            .done(),
        vec("take-pool-minimum", &["9", "N6", "I6"], "N6 in a take: no reserve is ever empty, and nothing more is kept. Pool 20,000 base to 4,000 quote. A buy of 15,000 leaves 5,000; a buy of 10,000 with no worst price is sold all but the pool's last atom, 4,999 for 16,000 * 4,999 = 79,984,000 (the product stays 80,000,000), and the rest of the order comes back; one more atom: `nothing done`. Then sells with no worst price. 1,000,000 are paid 80,000,000 - ceil(80,000,000 / 1,000,001) = 79,999,920 and leave 80 quote atoms. Of 1,000,000,000,000 the pool takes what it pays for and no more: 78,999,999, up to a base reserve of 80,000,000 (the product kept), for 79; the pool is down to its last quote atom and the rest of the order comes back. There a sell would be paid nothing: `nothing done`.")
            .people()
            .step("alice", create(1, 2, 20_000, 4_000, 1000))
            .step("bob", take(1, BUY, 15_000, ANY_BUY, 0))
            .step("bob", take(1, BUY, 10_000, ANY_BUY, 0))
            .step("bob", take(1, BUY, 1, ANY_BUY, 0))
            .step("bob", take(1, SELL, 1_000_000, ANY_SELL, 0))
            .step("bob", take(1, SELL, 1_000_000_000_000, ANY_SELL, 0))
            .step("bob", take(1, SELL, 1_000_000, ANY_SELL, 0))
            .done(),
        vec("take-pool-nothing-paid", &["9", "TS H2", "TS N1"], "TS H2 and N1: a sell's pool leg that would pay nothing is not made. Pool 1,000,000 base to 5,000 quote: a sell of 100 would receive floor(5000 * 100 / 1000100) = 0: `nothing done`. A sell of 300 receives 1.")
            .token(1, 0)
            .token(2, 0)
            .fund("alice", 1, RICH)
            .fund("alice", 2, RICH)
            .fund("bob", 1, RICH)
            .step("alice", create(1, 2, 1_000_000, 5_000, 1000))
            .step("bob", take(1, SELL, 100, ANY_SELL, 0))
            .step("bob", take(1, SELL, 300, ANY_SELL, 0))
            .done(),
        vec("take-pool-product", &["9", "I6"], "The pool is priced from the product it keeps (1,000 x 1 = 1,000; a trade does not change it), and a buy costs at least one atom. Pool 1,000 base to 1 quote, precision 0, no fee. A buy of 1 costs ceil(1000 / 999) - 1 = 1: the pool stands at 999 : 2 and holds more than its product asks. By the formula the next 499 would cost ceil(1000 / 500) - 2 = 0: they cost ONE atom (nobody is handed base for nothing), pool 500 : 3. 250 more cost ceil(1000 / 250) - 3 = 1: 250 : 4, on the curve again. Selling 250 back is paid 4 - ceil(1000 / 500) = 2 and selling 500 more 2 - ceil(1000 / 1000) = 1: the pool is 1,000 : 1 again, and what the first legs rounded has been given back.")
            .token(1, 0)
            .token(2, 0)
            .fund("alice", 1, RICH)
            .fund("alice", 2, RICH)
            .fund("bob", 1, RICH)
            .fund("bob", 2, RICH)
            .step("alice", create(1, 2, 1_000, 1, 0))
            .step("bob", take(1, BUY, 1, ANY_BUY, 0))
            .step("bob", take(1, BUY, 499, ANY_BUY, 0))
            .step("bob", take(1, BUY, 250, ANY_BUY, 0))
            .step("bob", take(1, SELL, 250, ANY_SELL, 0))
            .step("bob", take(1, SELL, 500, ANY_SELL, 0))
            .done(),
        vec("take-refusals", &["9", "E2"], "Rule 9: every refusal in the order written.")
            .usual()
            .fund("erin", 2, 1000)
            .step("bob", take(9, BUY, 1000, p(801), 0))
            .step("bob", take_as(9, 1, BUY, 1000, p(801), 0))
            .step("bob", take_as(1, 1, 2, 1000, p(801), 0))
            .step("bob", take(1, 2, 0, p(801), 0))
            .step("bob", take(1, BUY, 0, (0, 8), 0))
            .step("bob", take(1, BUY, 1000, (0, 8), 0))
            .step("bob", take(1, BUY, 1000, (8, 0), 0))
            .step("erin", take(1, BUY, 1000, p(801), 0))
            .step("bob", take(1, BUY, 1_000_000, p(801), 624_415))
            .step("bob", take(1, BUY, 1000, p(800), 0))
            .step("bob", take(1, BUY, 1000, p(800), 1))
            .step("bob", take(1, SELL, 1000, p(801), 0))
            .done(),
        vec("take-level-three", &["9", "E4", "I3", "N7"], "One take crossing three levels: asks of 1,001 at 100.125, 2,003 at 100.25 and 3,001 at 100.375 (each payment is rounded up); a buy of 2,000,000 up to 100.375. L + 3 = 6 transfers: three deliveries LEVEL -> SPOT, one payment SPOT -> PAID for all three, one SPOT -> POOL (pool legs and every fee), one POOL -> SPOT.")
            .usual()
            .step("bob", post(1, SELL, 1001, p(801)))
            .step("bob", post(1, SELL, 2003, p(802)))
            .step("bob", post(1, SELL, 3001, p(803)))
            .step("carol", take(1, BUY, 2_000_000, p(803), 0))
            .step("bob", claim(1))
            .step("bob", claim(2))
            .step("bob", claim(3))
            .done(),
        vec("take-level-sell-three", &["9", "E4", "I3"], "The mirror: bids at 99.875, 99.75 and 99.625; a sell down to 99.625. The level's row pays the taker quote; the taker's base for the levels goes to PAID; the fee is base, to the pot.")
            .usual()
            .step("bob", post(1, BUY, 1000, p(799)))
            .step("bob", post(1, BUY, 2000, p(798)))
            .step("bob", post(1, BUY, 3000, p(797)))
            .step("carol", take(1, SELL, 3_000_000, p(797), 0))
            .step("bob", claim(1))
            .step("bob", claim(2))
            .step("bob", claim(3))
            .done(),
        vec("take-level-beyond-limit", &["9", "TS A8"], "TS A8: a level beyond the limit is never taken. An ask at 100.25; a buy up to 100.125 takes the pool to its limit and stops.")
            .usual()
            .step("bob", post(1, SELL, 1000, p(802)))
            .step("carol", take(1, BUY, 2_000_000, p(801), 0))
            .done(),
        vec("take-worst-before-ask", &["9", "TS A8"], "The taker's worst price is tested on the pool as its reserves stand after the leg, also when an ask waits ahead (rule 9; point 6, 4: both bounds hold, and the smaller ends the leg). A market whose base is the cheap token: 100,000,000,000 base to 1,000,000,000 quote (0.01), an ask of 1,000,000 at 657 / 65536 (0.010025). A buy of 125,000,000 up to that same price: on the kept product the hand-over to the ask would be after 124,887,725 base; with one atom more than 124,887,716 the pool's reserves would stand above the taker's price, so the pool leg is 124,887,716 and the ask sells the other 112,284.")
            .people()
            .step("alice", create(1, 2, 100_000_000_000, 1_000_000_000, 1000))
            .step("bob", post(1, SELL, 1_000_000, (657, 65536)))
            .step("carol", take(1, BUY, 125_000_000, (657, 65536), 0))
            .step("bob", claim(1))
            .done(),
        vec("take-level-nothing-paid", &["9", "TS H2", "TS G1"], "TS H2: a sell's level leg that would pay nothing is not made and the take ends. A bid at 0.125: a sell of 7 would receive floor(0.875) = 0: `nothing done`; a sell of 8 receives 1 and pays the fee 1 on top.")
            .token(1, 0)
            .token(2, 0)
            .fund("alice", 1, RICH)
            .fund("alice", 2, RICH)
            .fund("bob", 1, RICH)
            .fund("bob", 2, RICH)
            .step("alice", create(1, 2, 1_000_000, 125_000, 1000))
            .step("bob", post(1, BUY, 800, (1, 8)))
            .step("bob", take(1, SELL, 7, (1, 8), 0))
            .step("bob", take(1, SELL, 8, (1, 8), 0))
            .done(),
        vec("take-level-passed-over", &["9", "7", "N7", "TS G1", "TS X2"], "TS G1 and X2: two bids of 13 at 99.875 (1,299 quote each); a sell of 25 into the level; one order is cancelled: the level holds 51 quote and cannot buy one atom, but is still open. The next sell closes it and passes it over (it counts toward max_levels, not in `levels`) and fills the bid below.")
            .min_take(1)
            .usual()
            .step("carol", take(1, SELL, 5_000_000, p(799), 0))
            .step("bob", post(1, BUY, 13, p(799)))
            .step("dave", post(1, BUY, 13, p(799)))
            .step("bob", post(1, BUY, 1000, p(798)))
            .step("carol", take(1, SELL, 25, p(799), 25))
            .step("dave", cancel(2))
            .step("carol", take(1, SELL, 2_000_000, p(798), 0))
            .step("bob", claim(1))
            .done(),
        vec("take-level-bid-whole", &["9", "8"], "Point 6, (a): a bid taken WHOLE is paid the base its whole locked quote buys. A bid for 200,003 at 99.75 locks 19,950,300 quote (19,950,299.25 rounded up). A sell of 3,000,000 at any price: 2,799,996 go through the pool and the bid is taken whole: the seller hands over 200,004 base for it (19,950,300 / 99.75, rounded UP) and gets all 19,950,300 from the level's row. The claim pays the maker 200,004 base and no quote comes back: the row is empty. (Before point 6 the bid sold 200,003 for 19,950,299 and its last quote atom went back to the maker with his claim.)")
            .usual()
            .step("bob", post(1, BUY, 200_003, p(798)))
            .step("carol", take(1, SELL, 3_000_000, ANY_SELL, 0))
            .step("bob", claim(1))
            .done(),
        vec("take-level-bid-rest-whole", &["9", "8"], "Point 6, (a), at its bound: a bid filled in part, and its rest taken whole by a seller who hands over EXACTLY the base that buys it. The pool is first walked down to 99.75, so that each sell goes to the level alone. A bid for 200,003 at 99.75 (19,950,300 quote); a sell of 100,000 gets 9,975,000 and leaves 9,975,300, which 100,004 base buy (100,003.0075 rounded up): the sell of 100,004 gets all 9,975,300. The maker is paid 200,004 base.")
            .usual()
            .step("carol", take(1, SELL, 5_000_000, p(798), 0))
            .step("bob", post(1, BUY, 200_003, p(798)))
            .step("carol", take(1, SELL, 100_000, p(798), 100_000))
            .step("carol", take(1, SELL, 100_004, p(798), 100_004))
            .step("bob", claim(1))
            .done(),
        vec("take-level-bid-one-under", &["9", "8", "TS G1"], "Point 6, (a), one atom under its bound: as take-level-bid-rest-whole, but the second sell is of 100,003, one atom less than buys the rest. It is not the bid taken whole: it gets its price rounded DOWN, 9,975,299, and one quote atom stays in the level's row. The level cannot buy an atom with it and is closed (TS G1); the maker's claim pays 200,003 base and gives the quote atom back.")
            .usual()
            .step("carol", take(1, SELL, 5_000_000, p(798), 0))
            .step("bob", post(1, BUY, 200_003, p(798)))
            .step("carol", take(1, SELL, 100_000, p(798), 100_000))
            .step("carol", take(1, SELL, 100_003, p(798), 100_003))
            .step("bob", claim(1))
            .done(),
    ];
    let five = |name: &str, rules: &[&str], note: &str| {
        let mut v = vec(name, rules, note).usual();
        for i in 0..5 {
            v = v.step("bob", post(1, SELL, 1000, p(801 + i)));
        }
        v
    };
    out.push(
        five("take-limit-stops", &["9", "N7"], "N7 with max_levels = 3: five ask levels of 1,000; a buy for all of them stops after the third level (pool legs are not counted) and the rest is not taken; asking for all (`atLeast`) is `filled too little`; a part `atLeast` passes.")
            .max_levels(3)
            .step("carol", take(1, BUY, 3_000_000, p(805), 3_000_000))
            .step("carol", take(1, BUY, 3_000_000, p(805), 1_100_000))
            .step("carol", take(1, BUY, 3_000_000, p(805), 0))
            .step("carol", take(1, BUY, 3_000_000, p(805), 0))
            .done(),
    );
    out.push(
        five("take-limit-set", &["11", "N7", "9"], "Rule 11: only `ex` sets max_levels (`not owner`), 1 to 1,024 (`bad number`); the take after it crosses one level.")
            .step("alice", set_max(1))
            .step("ex", set_max(0))
            .step("ex", set_max(1025))
            .step("ex", set_max(1024))
            .step("ex", set_max(1))
            .step("carol", take(1, BUY, 3_000_000, p(805), 0))
            .done(),
    );
    out.push(
        vec("take-limit-passed-over", &["9", "N7", "TS X2", "TS K1"], "A passed-over level uses the level limit up: with max_levels = 1 the sell that meets the bid level that cannot buy closes it and makes no leg after it: `nothing done`, and nothing is closed (the refusal changes nothing). The same order as a limit order rests nothing either (K1).")
            .min_take(1)
            .usual()
            .step("carol", take(1, SELL, 5_000_000, p(799), 0))
            .step("bob", post(1, BUY, 13, p(799)))
            .step("dave", post(1, BUY, 13, p(799)))
            .step("bob", post(1, BUY, 1000, p(798)))
            .step("carol", take(1, SELL, 25, p(799), 25))
            .step("dave", cancel(2))
            .step("ex", set_max(1))
            .step("carol", take(1, SELL, 2_000_000, p(798), 0))
            .step("carol", limit(1, SELL, 2_000_000, p(798)))
            .done(),
    );
    out.push(
        vec("rest-back", &["6", "9", "N3", "E2"], "Rule 6, standard: a buy of 2,000,000 up to 100.35 takes the pool to that Ratio exactly and the remainder rests BACK at 100.25 (the nearest grid price, 100.375, is past the limit); it offers quote_ceil(remainder, 100.25). A sell down to 99.65 rests at 99.75.")
            .usual()
            .step("bob", limit(1, BUY, 2_000_000, (2007, 20)))
            .step("carol", limit(1, SELL, 4_000_000, (1993, 20)))
            .done(),
    );
    out.push(
        five("rest-not-after-limit", &["6", "N7", "TS K1"], "Rule 6: a take that the level limit stopped rests nothing: the remainder is returned (never taken from the spot row).")
            .max_levels(2)
            .step("carol", limit(1, BUY, 3_000_000, p(805)))
            .done(),
    );
    out.push(
        vec("rest-limit-by-count", &["6", "N7", "TS K1"], "TS K1: the rest goes by the same count as the loop. max_levels = 2 and exactly two ask levels, the second at the order's limit: the take crosses both and has base left; nothing more could trade and a bid at the limit would not cross, yet nothing rests, because the count was used up.")
            .usual()
            .max_levels(2)
            .step("bob", post(1, SELL, 1000, p(801)))
            .step("bob", post(1, SELL, 1000, p(802)))
            .step("carol", limit(1, BUY, 3_000_000, p(802)))
            .done(),
    );
    out.push(
        vec("rest-under-minimum", &["6", "N5"], "Rule 6: a remainder under the minimum (13 atoms at 100.125) is not rested and nothing is paid for it: a buy of 624,414 + 12 up to 100.125 returns 12; an order of 12 is `order too small` at once; of 13 it rests.")
            .usual()
            .step("bob", limit(1, BUY, 624_426, p(801)))
            .step("bob", limit(1, BUY, 12, p(801)))
            .step("bob", limit(1, BUY, 13, p(801)))
            .done(),
    );
    out.push(
        vec("rest-refusals", &["6", "E2"], "Rule 6, standard: a remainder that would rest but that SPOT cannot fund refuses the whole action `insufficient funds`, the take included.")
            .usual()
            .fund("erin", 2, 70_000_000)
            .step("erin", limit(1, BUY, 2_000_000, p(801)))
            .step("erin", limit(1, BUY, 624_414, p(801)))
            .done(),
    );
    out
}

fn pools() -> Vec<(String, Value)> {
    let worked = |v: V| {
        v.token(1, 4)
            .token(2, 4)
            .fund("alice", 1, RICH)
            .fund("alice", 2, RICH)
            .fund("bob", 1, RICH)
            .fund("bob", 2, RICH)
            .fund("carol", 1, RICH)
            .fund("carol", 2, RICH)
            .step("alice", create(1, 2, 1_000_000_000, 2_000_000_000, 1000))
    };
    vec![
        worked(vec("enter-worked-example", &["4", "N4", "I1", "I5", "TS A1"], "The example of design 1.10 recomputed WITH the fee pot: pool 1,000,000,000 / 2,000,000,000, 1,000,000,000 shares, fee 1,000 ppm; the entrant brings 100,000,000 base and no quote. The design's figures (48,784,455 converted; 48,784,454 shares) had the fee inside the reserves."))
            .step("bob", enter(1, 100_000_000, 0, 0))
            .done(),
        worked(vec("enter-proportion", &["4", "TS 4"], "Both tokens in the pool's proportion: no conversion, no fee; then out of proportion both ways (a little base too much; a little quote too much): the excess side is converted."))
            .step("bob", enter(1, 1_000_000, 2_000_000, 1_000_000))
            .step("bob", enter(1, 1_100_000, 2_000_000, 0))
            .step("bob", enter(1, 1_000_000, 2_300_000, 0))
            .done(),
        worked(vec("enter-quote-only", &["4"], "The mirror of the worked example: 200,000,000 quote and no base; the entrant BUYS base from the pool, the fee is quote."))
            .step("bob", enter(1, 0, 200_000_000, 0))
            .done(),
        vec("enter-refusals", &["4", "E2"], "Rule 4: `no market`, `zero amount`, `insufficient funds` (base, quote), `too few shares` (under atLeast; and an entry too small for one share).")
            .usual()
            .fund("erin", 1, 1000)
            .step("bob", enter(9, 1000, 0, 0))
            .step("bob", enter(1, 0, 0, 0))
            .step("erin", enter(1, 1001, 0, 0))
            .step("erin", enter(1, 1000, 1, 0))
            .step("bob", enter(1, 1_000_000, 100_000_000, 1_000_001))
            .step("bob", enter(1, 1, 0, 0))
            .step("bob", enter(1, 1_000_000, 100_000_000, 1_000_000))
            .done(),
        vec("enter-through-levels", &["4", "E4", "I3", "B10"], "Single-token entry through pool AND levels: a bid of 2,000,000 at 99.875 stands; the entrant brings 40,000,000 base. The pool is sold down to 99.875, then the level is sold into (its quote goes LEVEL -> POOL, the entrant's base for it SPOT -> PAID), then the pool again.")
            .usual()
            .step("carol", post(1, BUY, 2_000_000, p(799)))
            .step("bob", enter(1, 40_000_000, 0, 0))
            .step("carol", claim(1))
            .done(),
        vec("enter-through-bid-whole", &["4", "9"], "Point 6, (a), in an entry: a bid the conversion takes WHOLE is paid the base its whole locked quote buys, as in a take. A bid for 2,000,003 at 99.75 locks 199,500,300 quote (199,500,299.25 rounded up); the entrant brings 40,000,000 base. The pool is sold down to 99.75, then the bid is taken whole: 2,000,004 base for it (199,500,300 / 99.75, rounded UP) go SPOT -> PAID and all 199,500,300 quote go LEVEL -> POOL; then the pool again. The maker's claim pays 2,000,004 base and no quote comes back.")
            .usual()
            .step("carol", post(1, BUY, 2_000_003, p(798)))
            .step("bob", enter(1, 40_000_000, 0, 0))
            .step("carol", claim(1))
            .done(),
        vec("enter-through-asks", &["4", "E4", "I3"], "The mirror: an ask of 2,000,000 at 100.125; the entrant brings 4,000,000,000 quote and buys base from pool and level (the level's base goes LEVEL -> POOL).")
            .usual()
            .step("carol", post(1, SELL, 2_000_000, p(801)))
            .step("bob", enter(1, 0, 4_000_000_000, 0))
            .step("carol", claim(1))
            .done(),
        vec("enter-level-part", &["4"], "The conversion ends inside a level: a bid of 50,000,000 base at 99.875 is more than the entrant needs; the level leg takes only what brings the holding into proportion.")
            .usual()
            .step("carol", post(1, BUY, 50_000_000, p(799)))
            .step("bob", enter(1, 10_000_000, 0, 0))
            .done(),
        vec("enter-stopped-by-limit", &["4", "N7"], "The conversion stops at the level limit (max_levels = 1): two bid levels; the entry crosses one, and what it could not convert is returned (it never leaves the spot row).")
            .usual()
            .max_levels(1)
            .step("carol", post(1, BUY, 1_000_000, p(799)))
            .step("carol", post(1, BUY, 1_000_000, p(798)))
            .step("bob", enter(1, 40_000_000, 0, 0))
            .done(),
        vec("exit-with-pot", &["5", "N6", "I5", "TS 5", "TS A1"], "Rule 5: after trades have filled the pot, leaving receives floor of the reserves AND of the pot per share; `insufficient shares` (0; more than held; a stranger), `too little` (either side), `pool too small` (N6: the shares there are cannot ALL leave, for that would empty the pool; all but one can, and the pool is then 2 base atoms and 100 quote atoms under the one share, which cannot leave), `no market`.")
            .usual()
            .step("bob", take(1, BUY, 1_000_000, p(801), 0))
            .step("bob", take(1, SELL, 3_000_000, p(799), 0))
            .step("carol", enter(1, 5_000_000, 500_000_000, 0))
            .step("carol", exit(9, 1000, (0, 0)))
            .step("carol", exit(1, 0, (0, 0)))
            .step("bob", exit(1, 1000, (0, 0)))
            .step("carol", exit(1, 1000, (1001, 0)))
            .step("carol", exit(1, 1000, (0, 100_100)))
            .step("carol", exit(1, 1000, (1000, 99_000)))
            .step("alice", exit(1, 1_000_000_000, (0, 0)))
            .step("carol", exit(1, 4_998_993, (0, 0)))
            .step("carol", exit(1, 4_000_000, (0, 0)))
            .step("carol", exit(1, 998_992, (0, 0)))
            .step("carol", exit(1, 1, (0, 0)))
            .done(),
        vec("shares-market-on-share-token", &["3", "4", "5", "6", "9", "D 1.11"], "A market whose base is another market's share token (token 3): the same rules, no special case. Alice lists her shares of market 1 against token 2; bob buys shares there and leaves market 1 with them; carol enters market 2 and gets its share token (4); a market on THAT share token too.")
            .usual()
            .step("alice", create(3, 2, 100_000_000, 20_000_000_000, 3000))
            .step("alice", post(2, SELL, 1_000_000, (1640, 8)))
            .step("bob", take(2, BUY, 5_000_000, (1640, 8), 0))
            .step("bob", exit(1, 1_000_000, (0, 0)))
            .step("carol", enter(2, 0, 1_000_000_000, 0))
            .step("alice", create(4, 3, 1_000_000, 1_000_000, 0))
            .step("alice", claim(1))
            .done(),
    ]
}

/// Rule 4b. The amounts an entry is made with are the answers of the step
/// before it, typed here; `tests/hand.rs` holds each to its figure worked by
/// hand, and that the entry then converts nothing.
fn proportions() -> Vec<(String, Value)> {
    vec![
        vec("proportion-both-tokens", &["4b", "4", "TS A1"], "Rule 4b, the read `inProportion`: the least amount of the market's other token with which the given amount is not in excess by rule 4's own test, on the pool's ROWS (reserve plus fee pot). Asked by an account that holds nothing and has no row (erin). With an empty pot the usual market answers 100 quote a base exactly; after a buy and a sell both pots hold something and the answers are no longer whole: each is rounded UP. One atom of either token; then an entry with the answered amounts from the base side (carol) and from the quote side (dave) converts nothing: `sold`, `bought` and `fee` are 0 and no `traded` is sent. A second market on the same two tokens the other way round (base 2, quote 1) is answered from its own pool.")
            .usual()
            .step("erin", proportion(1, 1, 1_000_000))
            .step("bob", take(1, BUY, 1_000_000, p(801), 0))
            .step("bob", take(1, SELL, 3_000_000, p(799), 0))
            .step("erin", proportion(1, 1, 1_000_000))
            .step("erin", proportion(1, 2, 100_000_000))
            .step("erin", proportion(1, 1, 1))
            .step("erin", proportion(1, 2, 1))
            .step("carol", enter(1, 1_000_000, 99_874_938, 0))
            .step("erin", proportion(1, 2, 250_000_000))
            .step("dave", enter(1, 2_503_131, 250_000_000, 0))
            .step("alice", create(2, 1, 5_000_000_000, 70_000_000, 3000))
            .step("erin", proportion(2, 1, 1_000_000))
            .step("erin", proportion(2, 2, 1_000_000))
            .step("erin", proportion(1, 1, 1_000_000))
            .done(),
        vec("proportion-refusals", &["4b", "TS A3"], "Rule 4b's refusals, in their order: `no market` (whatever the token and the amount); `not this market's token` (a token that does not exist; the market's own share token, which does), before the amount is looked at; `zero amount` (either token); `overflow` when the answer does not fit a u64. The usual market answers 100 quote a base exactly: 184,467,440,737,095,516 base is the most whose answer fits (18,446,744,073,709,551,600), one atom more is `overflow`, and so is 2^64 - 1; 2^64 - 1 quote is answered (184,467,440,737,095,517 base, rounded up). The sender holds nothing: a read takes nothing and needs nothing.")
            .usual()
            .step("erin", proportion(9, 9, 0))
            .step("erin", proportion(1, 9, 0))
            .step("erin", proportion(1, 3, 0))
            .step("erin", proportion(1, 3, 1000))
            .step("erin", proportion(1, 1, 0))
            .step("erin", proportion(1, 2, 0))
            .step("erin", proportion(1, 1, u64::MAX))
            .step("erin", proportion(1, 1, 184_467_440_737_095_516))
            .step("erin", proportion(1, 1, 184_467_440_737_095_517))
            .step("erin", proportion(1, 2, u64::MAX))
            .done(),
        vec("proportion-at-a-level", &["4b", "4", "TS G1"], "Rule 4b where a level rests at the pool's own price, on either side. FIRST an ask of 2,000,000 at 100.125 that a buy has walked the pool up to and partly filled: the answered amounts enter from the base side and from the quote side with no leg (the ask is not touched). THEN the pool is sold down to 99.875, where a bid is left that cannot buy one atom (TS G1: two bids of 13, a sell of 25 into them, one cancelled: 51 quote) above a bid of 1,000 at 99.75. From the base side the answer is over by under an atom of quote: the entry looks at the asks and touches nothing. From the quote side the answer is over by under an atom of BASE, so rule 4 looks at the bids: it closes the bid that cannot buy and passes it over (one `levelChanged`, closed), and still makes no leg: `sold`, `bought`, `fee` and `levels` are 0.")
            .min_take(1)
            .usual()
            .step("bob", post(1, SELL, 2_000_000, p(801)))
            .step("carol", take(1, BUY, 1_500_000, p(801), 0))
            .step("erin", proportion(1, 1, 1_000_000))
            .step("dave", enter(1, 1_000_000, 100_125_151, 0))
            .step("erin", proportion(1, 2, 100_000_000))
            .step("dave", enter(1, 998_751, 100_000_000, 0))
            .step("carol", take(1, SELL, 5_000_000, p(799), 0))
            .step("bob", post(1, BUY, 13, p(799)))
            .step("dave", post(1, BUY, 13, p(799)))
            .step("bob", post(1, BUY, 1000, p(798)))
            .step("carol", take(1, SELL, 25, p(799), 25))
            .step("dave", cancel(3))
            .step("erin", proportion(1, 1, 1_000_000))
            .step("dave", enter(1, 1_000_000, 99_875_026, 0))
            .step("erin", proportion(1, 2, 100_000_000))
            .step("dave", enter(1, 1_001_252, 100_000_000, 0))
            .done(),
        vec("proportion-far-apart", &["4b", "4", "N6"], "Rule 4b between tokens of very different atoms: base of precision 8 (4,000,000,000 atoms, 40 units), quote of precision 0 (90,000), fee 3,000 ppm; one quote atom is worth some 44,444 base atoms. One base atom is answered with one quote atom (the least whole amount), one quote atom with 44,445 base atoms. After a buy and a sell the pots hold 7 quote atoms and 150,000 base atoms, which the answers count (one quote atom: 43,339). One atom of each is in proportion and still buys no whole share while a pot holds something: rule 4's own `too few shares`. The entries with the answers for 7 quote atoms and for 123,456,789,012 base atoms convert nothing; what comes back (43,318 and 38,727 base atoms) is under one quote atom's worth. Near the top: 400,000,000,000,000 quote is answered in base, 430,000,000,000,000 is `overflow`.")
            .token(1, 8)
            .token(2, 0)
            .fund("alice", 1, RICH)
            .fund("alice", 2, RICH)
            .fund("bob", 1, RICH)
            .fund("bob", 2, RICH)
            .step("alice", create(1, 2, 4_000_000_000, 90_000, 3000))
            .step("erin", proportion(1, 1, 1))
            .step("erin", proportion(1, 2, 1))
            .step("bob", take(1, BUY, 100_000_000, ANY_BUY, 0))
            .step("bob", take(1, SELL, 50_000_000, ANY_SELL, 0))
            .step("erin", proportion(1, 1, 1))
            .step("erin", proportion(1, 2, 1))
            .step("bob", enter(1, 1, 1, 0))
            .step("erin", proportion(1, 2, 7))
            .step("bob", enter(1, 303_368, 7, 0))
            .step("erin", proportion(1, 1, 123_456_789_012))
            .step("bob", enter(1, 123_456_789_012, 2_848_712, 0))
            .step("erin", proportion(1, 2, 400_000_000_000_000))
            .step("erin", proportion(1, 2, 430_000_000_000_000))
            .done(),
    ]
}

/// Rule 4c. Each state is one of the `proportion-` vectors' (rule 4b), so
/// the amount of the other token that an entry here takes is the answer
/// the read gives there; `tests/hand.rs` holds the figures.
fn entries_in_proportion() -> Vec<(String, Value)> {
    const ANY: u64 = u64::MAX;
    vec![
        vec("proportion-enter-both-tokens", &["4c", "4b", "4", "TS A1"], "Rule 4c, `enterInProportion(market, token, amount, atMost)`: rule 4's entry of `amount` of one token and of rule 4b's figure for it of the other, `ceil(amount * other row / token row)` on the pool's rows (reserve plus fee pot), where that is at most `atMost`. After a buy and a sell both pots hold something. The BASE is the given token (carol: 1,000,000 base with at most 200,000,000 quote; the figure is 99,874,938), then the QUOTE (dave: 250,000,000 quote with at most 3,000,000 base; the figure is 2,503,131). Neither sells anything although `atMost` is well over the figure: `sold`, `bought`, `fee` and `levels` are 0, `returned` is nothing, no `traded` is sent, and the three transfers (the two payments into the pool, the shares) name no trade. `paidIn` is what left the sender's row: what the whole shares cost, at most the two amounts; all the sender held besides is where it was (`final.rows`). A second market on the same two tokens the other way round (base 2, quote 1) is entered from its own pool, by either token, with no bound at all (`atMost` 2^64 - 1 is no amount anybody holds: it is a bound, not a payment).")
            .usual()
            .step("bob", take(1, BUY, 1_000_000, p(801), 0))
            .step("bob", take(1, SELL, 3_000_000, p(799), 0))
            .step("carol", enter_in(1, 1, 1_000_000, 200_000_000))
            .step("dave", enter_in(1, 2, 250_000_000, 3_000_000))
            .step("alice", create(2, 1, 5_000_000_000, 70_000_000, 3000))
            .step("dave", enter_in(2, 1, 1_000_000, ANY))
            .step("carol", enter_in(2, 2, 1_000_000, ANY))
            .done(),
        vec("proportion-enter-at-most", &["4c", "4b"], "Rule 4c's bound: `atMost` equal to rule 4b's figure is accepted, one atom under it is `too much`. FIRST where the proportion is exact (the usual market as created, 100 quote a base): 1,000,000 base asks for 100,000,000 quote exactly; 99,999,999 is `too much`, 100,000,000 enters, and both amounts are paid in whole. THEN, with something in both pots, where it is not: the read answers 99,874,938 (rounded up) for 1,000,000 base; 99,874,937 is `too much`, 99,874,938 enters. From the quote side the same: the read answers 2,503,131 base for 250,000,000 quote; 2,503,130 is `too much`, 2,503,131 enters. A bound of nothing is `too much` whatever the amount. A refused entry changes nothing.")
            .usual()
            .step("carol", enter_in(1, 1, 1_000_000, 99_999_999))
            .step("carol", enter_in(1, 1, 1_000_000, 100_000_000))
            .step("bob", take(1, BUY, 1_000_000, p(801), 0))
            .step("bob", take(1, SELL, 3_000_000, p(799), 0))
            .step("erin", proportion(1, 1, 1_000_000))
            .step("carol", enter_in(1, 1, 1_000_000, 99_874_937))
            .step("carol", enter_in(1, 1, 1_000_000, 99_874_938))
            .step("erin", proportion(1, 2, 250_000_000))
            .step("dave", enter_in(1, 2, 250_000_000, 2_503_130))
            .step("dave", enter_in(1, 2, 250_000_000, 2_503_131))
            .step("dave", enter_in(1, 2, 1, 0))
            .done(),
        vec("proportion-enter-refusals", &["4c", "4b", "4", "E2"], "Rule 4c's refusals, in their order. Rule 4b's first, as the read gives them: `no market` (whatever the rest); `not this market's token` (a token that does not exist; the market's own share token) before the amount is looked at; `zero amount` before `atMost` is; `overflow` when the other token's amount does not fit a u64, before `atMost` is looked at. Then `too much`, by an account that holds nothing (erin): the bound is tested before the funds. Then rule 4's own, with the two amounts: `insufficient funds` where the sender lacks either (erin, nothing; frank, who holds 5,000,000 base and 99,999,999 quote: 1,000,000 base asks for 100,000,000 quote, one atom more than he holds, and 5,000,001 base is more than he holds). What the sender must hold is the two amounts, never `atMost`: with a bound of 2^64 - 1 frank enters 999,999 base and 99,999,900 quote. `too few shares`: one quote atom asks for one base atom, and one share costs 100 quote atoms.")
            .usual()
            .fund("frank", 1, 5_000_000)
            .fund("frank", 2, 99_999_999)
            .step("erin", enter_in(9, 9, 0, 0))
            .step("erin", enter_in(9, 1, 5, ANY))
            .step("erin", enter_in(1, 9, 0, 0))
            .step("erin", enter_in(1, 3, 0, 0))
            .step("erin", enter_in(1, 3, 1000, ANY))
            .step("erin", enter_in(1, 1, 0, 0))
            .step("erin", enter_in(1, 2, 0, ANY))
            .step("erin", enter_in(1, 1, u64::MAX, 0))
            .step("erin", enter_in(1, 1, 184_467_440_737_095_517, ANY))
            .step("erin", enter_in(1, 1, 184_467_440_737_095_516, 18_446_744_073_709_551_599))
            .step("erin", enter_in(1, 1, 184_467_440_737_095_516, 18_446_744_073_709_551_600))
            .step("erin", enter_in(1, 1, 1_000_000, 99_999_999))
            .step("erin", enter_in(1, 1, 1_000_000, 100_000_000))
            .step("frank", enter_in(1, 1, 1_000_000, ANY))
            .step("frank", enter_in(1, 1, 5_000_001, ANY))
            .step("frank", enter_in(1, 1, 999_999, ANY))
            .step("bob", enter_in(1, 2, 1, ANY))
            .done(),
        vec("proportion-enter-at-a-level", &["4c", "4", "TS G1"], "Rule 4c where a level rests at the pool's own price, on either side (the states of `proportion-at-a-level`). FIRST an ask of 2,000,000 at 100.125 that a buy has walked the pool up to and partly filled: an entry from the base side (1,000,000 base; the figure is 100,125,151 quote) and one from the quote side (100,000,000 quote; 998,751 base) make no leg and do not touch the ask. THEN the pool is sold down to 99.875, where a bid is left that cannot buy one atom (TS G1: 51 quote) above a bid of 1,000 at 99.75. From the base side (the figure is 99,875,026 quote) nothing of the book is touched. From the quote side the figure, 1,001,252 base, is over by under an atom of BASE, so rule 4 looks at the bids: it closes the bid that cannot buy and passes it over (one `levelChanged`, closed), as `enterPool` with the same two amounts does, and still makes no leg: `sold`, `bought`, `fee` and `levels` are 0 and nothing is on the tape.")
            .min_take(1)
            .usual()
            .step("bob", post(1, SELL, 2_000_000, p(801)))
            .step("carol", take(1, BUY, 1_500_000, p(801), 0))
            .step("dave", enter_in(1, 1, 1_000_000, ANY))
            .step("dave", enter_in(1, 2, 100_000_000, 1_000_000))
            .step("carol", take(1, SELL, 5_000_000, p(799), 0))
            .step("bob", post(1, BUY, 13, p(799)))
            .step("dave", post(1, BUY, 13, p(799)))
            .step("bob", post(1, BUY, 1000, p(798)))
            .step("carol", take(1, SELL, 25, p(799), 25))
            .step("dave", cancel(3))
            .step("dave", enter_in(1, 1, 1_000_000, 100_000_000))
            .step("dave", enter_in(1, 2, 100_000_000, 1_001_252))
            .done(),
        vec("proportion-enter-far-apart", &["4c", "4", "N6"], "Rule 4c between tokens of very different atoms (the market of `proportion-far-apart`): base of precision 8, quote of precision 0, fee 3,000 ppm; after a buy and a sell the pots hold 150,000 base atoms and 7 quote atoms, and one quote atom is worth some 43,339 base atoms. One quote atom with at most 43,338 base atoms is `too much`; with 43,339 the two are in proportion and still buy no whole share while a pot holds something: rule 4's own `too few shares`. 7 quote atoms with at most exactly the figure, 303,368 base atoms: 263,331 shares for 260,050 base atoms and the 7; the 43,318 base atoms the shares do not cost never leave the sender's row. From the other side 123,456,789,012 base atoms with at most 3,000,000 quote atoms (the figure is 2,848,712). An entry several thousand times the pool, 200,000,000 quote atoms with no bound. Near the top: 400,000,000,000,000 quote atoms ask for more base than the sender holds (`insufficient funds`), 430,000,000,000,000 for more than a u64 (`overflow`).")
            .token(1, 8)
            .token(2, 0)
            .fund("alice", 1, RICH)
            .fund("alice", 2, RICH)
            .fund("bob", 1, RICH)
            .fund("bob", 2, RICH)
            .step("alice", create(1, 2, 4_000_000_000, 90_000, 3000))
            .step("bob", take(1, BUY, 100_000_000, ANY_BUY, 0))
            .step("bob", take(1, SELL, 50_000_000, ANY_SELL, 0))
            .step("bob", enter_in(1, 2, 1, 43_338))
            .step("bob", enter_in(1, 2, 1, 43_339))
            .step("bob", enter_in(1, 2, 7, 303_368))
            .step("bob", enter_in(1, 1, 123_456_789_012, 3_000_000))
            .step("bob", enter_in(1, 2, 200_000_000, ANY))
            .step("bob", enter_in(1, 2, 400_000_000_000_000, ANY))
            .step("bob", enter_in(1, 2, 430_000_000_000_000, ANY))
            .done(),
    ]
}

fn edges() -> Vec<(String, Value)> {
    let low = |v: V| {
        v.token(1, 0)
            .token(2, 8)
            .fund("alice", 1, RICH)
            .fund("alice", 2, RICH)
            .fund("bob", 1, RICH)
            .fund("bob", 2, 1_000_000_000_000)
    };
    let mut out = vec![
        vec("rounding-one-atom", &["9", "N4", "TS 1"], "One atom each way: a buy of 1 base atom pays ceil and a fee of at least one atom; a sell of 1 atom receives floor and pays a fee of one atom on top.")
            .min_take(1)
            .usual()
            .step("bob", take(1, BUY, 1, ANY_BUY, 1))
            .step("bob", take(1, SELL, 1, ANY_SELL, 1))
            .done(),
        low(vec("rounding-grid-top", &["6", "9", "N1", "N3", "TS A3"], "The top of what a u64 can pay: an ask at (1023, 54), 18,428,729,675,200,069,632 quote atoms a base atom (precisions 0 and 8; the edge is the size of the price, not the precision). The pool sells all but its last atom on the way there (999,999 of 1,000,000). One atom of the level costs a u64; two do not fit: `overflow` (an amount paid). A buyer who can pay the pool's leg (999,999,000,000 and its fee, of his 2,000,000,000,000) and not the one atom: `insufficient funds`. A bid whose offer does not fit: `overflow`."))
            .fund("bob", 2, 1_000_000_000_000)
            .step("alice", create(1, 2, 1_000_000, 1_000_000, 1000))
            .step("alice", post(1, SELL, 5, (18_428_729_675_200_069_632, 1)))
            .step("bob", take(1, BUY, 1_000_001, (18_428_729_675_200_069_632, 1), 0))
            .step("bob", take(1, BUY, 1_000_000, (18_428_729_675_200_069_632, 1), 0))
            .step("bob", post(1, BUY, 2, (18_428_729_675_200_069_632, 1)))
            .done(),
        low(vec("rounding-wide-product", &["6", "N2", "N3"], "N2's comparison needs more than 128 bits: the limit 18446744073709551615 / 1152921504606846976 (15.99...) against every grid price up to 1023 * 2^64. A buy rests at (1023, -6) = 15.984375."))
            .step("alice", create(1, 2, 1_000_000, 20_000_000, 1000))
            .step("bob", post(1, BUY, 100, (u64::MAX, 1 << 60)))
            .done(),
        vec("rounding-wide-shares", &["6", "TS A4", "TS 6"], "A level's shares need more than 128 bits in between (TS A4): an ask of 2^62 atoms is sold down to 2^47 (S / R = 2^15, under the 65536 that would close it); an order of 2^61 joining gets floor(2^61 * 2^62 / 2^47) = 2^76 shares; the next order of 2^61 multiplies 2^61 by about 2^76 (137 bits). Token 1's whole supply is 2^63 + 2^44: within the u64 a token's supply must fit.")
            .token(1, 0)
            .token(2, 0)
            .fund("alice", 1, 1 << 44)
            .fund("alice", 2, RICH)
            .fund("bob", 1, 1 << 62)
            .fund("carol", 2, RICH)
            .fund("dave", 1, 1 << 61)
            .fund("erin", 1, 1 << 61)
            .step("alice", create(1, 2, 1 << 44, 4096, 1000))
            .step("carol", take(1, BUY, 1 << 44, (1, 1 << 30), 0))
            .step("bob", post(1, SELL, 1 << 62, (1, 1 << 30)))
            .step("carol", take(1, BUY, (1 << 62) - (1 << 47), (1, 1 << 30), (1 << 62) - (1 << 47)))
            .step("dave", post(1, SELL, 1 << 61, (1, 1 << 30)))
            .step("erin", post(1, SELL, 1 << 61, (1, 1 << 30)))
            .step("carol", take(1, BUY, 1 << 40, (1, 1 << 30), 1 << 40))
            .step("dave", claim(2))
            .step("erin", claim(3))
            .done(),
        vec("rounding-u64-max", &["9", "6", "TS A3"], "Amounts at the u64 maximum are compared, never overflowed (TS A3): a buy of 2^64 - 1 up to 100.125 takes the pinned 624,414; with `atLeast` 2^64 - 1 it is `filled too little`; a post only sell of 2^64 - 1 is `insufficient funds`.")
            .usual()
            .step("bob", take(1, BUY, u64::MAX, p(801), u64::MAX))
            .step("bob", take(1, BUY, u64::MAX, p(801), 0))
            .step("bob", post(1, SELL, u64::MAX, p(802)))
            .done(),
        vec("rounding-precision-8", &["3", "6", "N5"], "Tokens' largest precision, 8, as base: one whole unit is 10^8 atoms, and the minimum order at (901, -20) is ceil(10^8 / 901) = 110,988 atoms: one atom under is `order too small`.")
            .token(1, 8)
            .token(2, 0)
            .fund("alice", 1, RICH)
            .fund("alice", 2, RICH)
            .fund("bob", 1, RICH)
            .fund("bob", 2, RICH)
            .step("alice", create(1, 2, 250_000_000, 200_000, 1000))
            .step("bob", post(1, SELL, 110_987, (901, 1 << 20)))
            .step("bob", post(1, SELL, 110_988, (901, 1 << 20)))
            .step("bob", take(1, BUY, 100_000, ANY_BUY, 0))
            .done(),
        vec("rejected-still-paid", &["E6", "8", "9", "tokens A10"], "tokens-contract.md A10: a person who set \"reject\" on a token is still paid into SPOT by a fill and by a claim (the trustee's deposit does not consult the setting).")
            .min_take(1)
            .usual()
            .step("bob", ("tokens.setReject", json!({ "token": 2, "on": true })))
            .step("bob", ("tokens.setReject", json!({ "token": 1, "on": true })))
            .step("carol", take(1, BUY, 624_414, p(801), 0))
            .step("bob", post(1, SELL, 1000, p(801)))
            .step("carol", take(1, BUY, 600, p(801), 600))
            .step("bob", claim(1))
            .step("bob", take(1, SELL, 1000, ANY_SELL, 0))
            .done(),
        vec("rejected-listing", &["3", "tokens A12", "tokens C3"], "The listing rule as it can be met on chain (tokens-contract.md A12, C3): `token not listable` for a token that lacks one of the three settings (7, 8, 9) and for a proxied token (5 may proxy ACCEPT, 6 TRANSFER: Tokens creates such a token only WITHOUT the three settings, so on chain it fails the rule twice over; the proxy clause alone is `rejected-proxy-rule`, model only); `token frozen` for a frozen spot row (base, then quote); and Tokens' own text when the issuer denied `ex` (only \"refused\" is compared).")
            .people()
            .token_as(json!({ "id": 5, "precision": 4, "flags": 0, "mayProxy": 2 }))
            .token_as(json!({ "id": 6, "precision": 4, "flags": 0, "mayProxy": 1 }))
            .token_as(json!({ "id": 7, "precision": 4, "flags": 6, "mayProxy": 0 }))
            .token_as(json!({ "id": 8, "precision": 4, "flags": 5, "mayProxy": 0 }))
            .token_as(json!({ "id": 9, "precision": 4, "flags": 3, "mayProxy": 0 }))
            .token_as(json!({ "id": 10, "precision": 4, "flags": 7, "mayProxy": 0 }))
            .token_as(json!({ "id": 11, "precision": 4, "flags": 7, "deniesEx": true }))
            .fund_as(json!({ "account": "alice", "token": 10, "spot": "10000000", "frozen": true }))
            .wallet("alice", 11, 10_000_000)
            .step("alice", create(5, 2, 1_000_000, 1_000_000, 1000))
            .step("alice", create(1, 6, 1_000_000, 1_000_000, 1000))
            .step("alice", create(7, 2, 1_000_000, 1_000_000, 1000))
            .step("alice", create(8, 2, 1_000_000, 1_000_000, 1000))
            .step("alice", create(1, 9, 1_000_000, 1_000_000, 1000))
            .step("alice", create(10, 2, 1_000_000, 1_000_000, 100_001))
            .step("alice", create(1, 10, 1_000_000, 1_000_000, 1000))
            .step("alice", open(11))
            .done(),
        vec("rejected-proxy-rule", &["3", "tokens C3"], "MODEL ONLY. Rule 3's proxy clause by itself: a token with all three settings that may proxy ACCEPT (5) or TRANSFER (6) is `token not listable`; another proxy bit (10) does not matter. Tokens creates no such token (a proxied token keeps take, freeze and cancel), so no chain can play this; the clause stays in the rule as a second lock.")
            .model_only("Tokens does not create a proxied token with the three settings")
            .people()
            .token_as(json!({ "id": 5, "precision": 4, "flags": 7, "mayProxy": 2 }))
            .token_as(json!({ "id": 6, "precision": 4, "flags": 7, "mayProxy": 1 }))
            .token_as(json!({ "id": 10, "precision": 4, "flags": 7, "mayProxy": 4 }))
            .fund("alice", 5, 10_000_000)
            .fund("alice", 6, 10_000_000)
            .fund("alice", 10, 10_000_000)
            .step("alice", create(5, 2, 1_000_000, 1_000_000, 1000))
            .step("alice", create(1, 6, 1_000_000, 1_000_000, 1000))
            .step("alice", create(10, 2, 1_000_000, 1_000_000, 1000))
            .done(),
        vec("events-closed-generation", &["6", "7", "8", "E5", "TS A4"], "live.md R-B and section 3: bob (6,000,000) and dave (4,000,000) share an ask generation; it is sold down to R = 100 and closed by alice's joining order (levelChanged of generation 0 with open = false, R = 100, S = 10,000,000, then generation 1). Bob's cancel in the CLOSED generation sends its levelChanged again: the figures of a closed generation are frozen at the close, so the event repeats them and dave's remaining, floor(4,000,000 * 100 / 10,000,000) = 40, does not move. Dave's claim empties it (E5: no generation is left to report).")
            .usual()
            .step("carol", take(1, BUY, 624_414, p(801), 0))
            .step("bob", post(1, SELL, 6_000_000, p(801)))
            .step("dave", post(1, SELL, 4_000_000, p(801)))
            .step("carol", take(1, BUY, 9_999_900, p(801), 9_999_900))
            .step("alice", post(1, SELL, 50_000, p(801)))
            .step("bob", cancel(1))
            .step("dave", claim(2))
            .step("carol", take(1, BUY, 50_000, p(801), 50_000))
            .step("alice", claim(3))
            .done(),
        vec("events-alone-leftover", &["8", "7", "E5"], "SHOWN = PAID where the figure by an order's shares says nothing. Bob (6,000,000) and dave (4,000,000) share an OPEN ask generation; carol buys 9,999,900 of it for 1,001,239,988. Bob claims 600,743,992 and dave 400,495,995, each by his shares, and each claim sends the generation's levelChanged with what it is still due (a claim moves `due`; R, S and acc stand): 400,495,996, then 1, the atom the two roundings left. Bob cancels: dave is ALONE, and the event of bob's leaving says due = 1, n = 1. Dave's order is paid up by its shares (it stands at the level's `acc`), and his claim is paid that atom: ONE event, the generation's levelChanged with due = 0, and no orderChanged, for nothing of his order changed. His next claim is `nothing done`; his cancel sweeps the generation.")
            .usual()
            .step("carol", take(1, BUY, 624_414, p(801), 0))
            .step("bob", post(1, SELL, 6_000_000, p(801)))
            .step("dave", post(1, SELL, 4_000_000, p(801)))
            .step("carol", take(1, BUY, 9_999_900, p(801), 9_999_900))
            .step("bob", claim(1))
            .step("dave", claim(2))
            .step("bob", cancel(1))
            .step("dave", claim(2))
            .step("dave", claim(2))
            .step("dave", cancel(2))
            .done(),
        vec("claim-open-generation-swept", &["7", "E5", "6"], "E5 as of list 12 (the stress driver's finding F1, once `found/found-dust-4`): mallory's ask of 2,229,304 at 2,512 is partly sold (the level sells 467,492 for 1,174,339,904 quote) and cancelled while its generation is still OPEN. She is paid her remaining base and, being alone in the generation, ALL the level took in (point 6, 3; by her shares, `floor(s * acc)`, it was one atom less, and that atom was swept PAID -> POOL). `unclaimed` is 0, PAID holds nothing, the generation's row is gone, and ONE `levelChanged` says generation 0 with R = 0, S = 0, open = false. Bob's ask at the same price then starts generation 1: a number is not used twice.")
            .token(1, 8)
            .token(2, 0)
            .fund("alice", 1, RICH)
            .fund("alice", 2, RICH)
            .fund("mallory", 1, RICH)
            .fund("bob", 1, RICH)
            .fund("carol", 2, RICH)
            .step("alice", create(1, 2, 1_500_000_000, 3_750_000_000_000, 1000))
            .step("mallory", post(1, SELL, 2_229_304, (2512, 1)))
            .step("carol", take(1, BUY, 1_500_000_000, (2508, 1), 0))
            .step("carol", take(1, BUY, 1_660_328, (2512, 1), 0))
            .step("mallory", cancel(1))
            .step("bob", post(1, SELL, 2_229_304, (2512, 1)))
            .done(),
        vec("events-px-small-take", &["9"], "Lists 13, 14 (the stress driver's finding F2): `traded` carries `px`, the price REACHED by the final fill, as `Px { m, x }` = m * 2^x with 2^31 <= m < 2^32, and `last` is set from it by every trade. A pool at 1.0000 (m 2147483648, x -31), base precision 4. A take of 1 base atom pays 2 quote and a fee of 1; its `px` is the pool's price after it, 713000002 / 712999999 taken down: m 2147483657, not 2.0. A take of 20 atoms (the least order there, which printed 1.05 under list 12) and one of 100,000 say the pool's price after them too, and a sale of 1 atom moves it 6 steps of 2^-31 back. `final.queries` holds `market.last`, the last `px`.")
            .min_take(1)
            .token(1, 4)
            .token(2, 8)
            .fund("alice", 1, RICH)
            .fund("alice", 2, RICH)
            .fund("mallory", 1, RICH)
            .fund("mallory", 2, RICH)
            .step("alice", create(1, 2, 713_000_000, 713_000_000, 3000))
            .step("mallory", take(1, BUY, 1, ANY_BUY, 0))
            .step("mallory", take(1, BUY, 20, ANY_BUY, 0))
            .step("mallory", take(1, BUY, 100_000, ANY_BUY, 0))
            .step("mallory", take(1, SELL, 1, ANY_SELL, 0))
            .done(),
        vec("events-px-level-fill", &["9", "4"], "Lists 13, 14: `px` when the final fill comes from a level is that level's grid price, exact: 100.125 = (801, -3) is m 3359637504 (801 * 2^22), x -25. Carol's buy walks the pool to bob's ask at 100.125 and takes a part of it: that px. Her next buy, up to 100.25, takes the rest of the level and ends in the pool: px = the pool's price after it, 100124921961 / 998752339 taken down, m 3363831807: ONE step under 100.25 (802 * 2^22 = 3363831808), because the pool stops at the last whole atom under the limit, not on it. Dave's entry with quote only converts through the pool and ends in erin's ask at 100.375: px = m 3368026112 (803 * 2^22), and `market.last` is that.")
            .usual()
            .fund("erin", 1, RICH)
            .step("bob", post(1, SELL, 6_000_000, p(801)))
            .step("erin", post(1, SELL, 900_000_000, p(803)))
            .step("carol", take(1, BUY, 1_000_000, p(801), 0))
            .step("carol", take(1, BUY, 7_000_000, p(802), 0))
            .step("dave", enter(1, 0, 2_000_000_000, 0))
            .done(),
        vec("events-enter-conversion", &["4", "M"], "Rule 4 (list 8): an entry in the pool's own proportion converts nothing and is not on the tape; an entry with quote only buys base from bob's ask and from the pool and emits `traded` with side 0 and the conversion's base, quote and fee; an entry with base only sells and emits it with side 1. List (17): every transfer of an entry that converted names that trade (`data.t` = the `seq` its `traded` carries); the transfers of the entry that converted nothing name none.")
            .usual()
            .step("dave", enter(1, 1_000_000, 100_000_000, 0))
            .step("carol", take(1, BUY, 625_039, p(801), 0))
            .step("bob", post(1, SELL, 1001, p(801)))
            .step("dave", enter(1, 0, 1_000_000_000, 0))
            .step("dave", enter(1, 1_000_000, 0, 0))
            .done(),
        vec("events-open-config", &["0", "3", "11"], "Rules 0 and 11 and event 0: `open` opens the row once, a second `open` changes nothing, and neither emits anything; the person's own deposit and withdrawal are Tokens transfers and emit nothing of `ex` (a balance is read from the token service, never said by `ex`: there is no rule 13 and no event 5); `setMaxLevels` emits configChanged; marketCreated carries the base precision and `sidePoolOf` (0, then 1 for a market whose base or quote is market 1's share token).")
            .people()
            .wallet("erin", 1, 500)
            .step("erin", open(1))
            .step("erin", open(1))
            .step("erin", move_tokens(1, "erin.erin.0.0", "ex.erin.16.0", 300))
            .step("erin", move_tokens(1, "ex.erin.16.0", "erin.erin.0.0", 100))
            .step("erin", open(9))
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1000))
            .step("alice", create(3, 2, 1_000_000, 200_000_000, 3000))
            .step("alice", create(1, 3, 1_000_000, 1_000_000, 0))
            .step("bob", set_max(5))
            .step("ex", set_max(5))
            .done(),
        vec("history-two-takes-one-second", &["9", "M"], "List (17): every transfer of a trade names it: `data.t` is the `seq` the action's `traded` carries, and nothing else tells two trades apart. A market with NO fee. Carol walks the pool up to bob's ask at 100.125 and into it. Then, in ONE second: dave buys 8 atoms wholly from that level (801 quote: its fill, his payment into PAID); erin sells into the pool, which is then the better price; dave buys 8 atoms again, wholly from the pool, for 801 quote too (his payment, the pool's fill). Dave's two takes are equal in market, side, order, base, quote and fee, their four transfers follow one another in the token service's sequence in the order ONE take's would, and only `t` says they are two. Carol's take and a placing that traded (frank's, whose rest names the trade too) name theirs; a placing that did not trade, a cancel and a claim name none.")
            .min_take(1)
            .people()
            .fund("erin", 1, RICH)
            .fund("frank", 2, RICH)
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 0))
            .step("bob", post(1, SELL, 6_000_000, p(801)))
            .step("carol", take(1, BUY, 1_000_000, p(801), 0))
            .at(2000)
            .step("dave", take(1, BUY, 8, p(801), 8))
            .at(2000)
            .step("erin", take(1, SELL, 300_000, ANY_SELL, 0))
            .at(2000)
            .step("dave", take(1, BUY, 8, p(801), 8))
            .step("frank", limit(1, BUY, 8_000_000, p(801)))
            .step("frank", limit(1, BUY, 50_000, p(790)))
            .step("frank", cancel(3))
            .step("bob", claim(1))
            .done(),
        vec("timeless-long-rest", &["T0", "6", "7", "8", "9"], "T0: an order has no time. An order placed at time 1,000 fills, is claimed and cancelled 95 years of seconds later exactly as it would the next second (only `traded` carries the time).")
            .usual()
            .step("carol", take(1, BUY, 624_414, p(801), 0))
            .step("bob", post(1, SELL, 1000, p(801)))
            .step("bob", post(1, BUY, 1000, p(799)))
            .at(3_000_000_000)
            .step("carol", take(1, BUY, 400, p(801), 400))
            .step("bob", claim(1))
            .step("bob", cancel(1))
            .step("bob", cancel(2))
            .done(),
        timeless("timeless-a-second-apart", 1),
        timeless("timeless-ten-years-apart", 315_360_000),
    ];
    // I3 and E4 over a long mixed sequence.
    let mut v = vec("paid-long-mixed", &["E4", "E5", "I1", "I2", "I3", "6", "7", "8", "9"], "I3 and E4 across a long mixed sequence: three makers on six levels, a taker crossing them both ways, claims and cancels in between; PAID equals `unclaimed` equals the sum of `due` at every step; what is left of a generation's `R` ends in the pot, and nothing of its `due` is left when its last order has gone (it is paid all of it).").usual();
    let makers = ["bob", "carol", "dave"];
    let mut id = 0u64;
    for round in 0..6u64 {
        for (i, who) in makers.iter().enumerate() {
            let i = i as u64;
            v = v.step(
                who,
                post(1, SELL, 13 + 7 * i + round, p(801 + (i + round) % 3)),
            );
            v = v.step(
                who,
                post(1, BUY, 17 + 5 * i + round, p(799 - (i + round) % 3)),
            );
            id += 2;
        }
        v = v.step("alice", take(1, BUY, 2_500_000 + 31 * round, p(803), 0));
        v = v.step("alice", take(1, SELL, 5_000_000 + 17 * round, p(797), 0));
        v = v.step("alice", take(1, BUY, 5_000_000, p(800), 0));
        let (a, b, c) = (round % 3, (round + 1) % 3, (round + 2) % 3);
        v = v.step(makers[a as usize], claim(id - 6 + 2 * a + 1));
        v = v.step(makers[b as usize], cancel(id - 6 + 2 * b + 2));
        v = v.step(makers[c as usize], claim(id - 6 + 2 * c + 2));
    }
    for who in makers {
        v = v.step(who, cancel_all(1));
    }
    out.push(v.done());
    out.push(
        vec("paid-dust", &["E5", "E4", "I3"], "`due` and `unclaimed` to the last atom (point 6, 3): two asks of 13 and 14 atoms are filled by one take for 2,704. Bob's claim is paid by its shares, 13/27 of 2,704 rounded down: 1,301. Dave's order is then alone in its generation and is paid ALL that is left of `due`, 1,403: its own 14/27, 1,402, and the atom the rounding left. Nothing goes PAID -> POOL, and `unclaimed` falls to 0 with that claim.")
            .min_take(1)
            .usual()
            .step("carol", take(1, BUY, 624_414, p(801), 0))
            .step("bob", post(1, SELL, 13, p(801)))
            .step("dave", post(1, SELL, 14, p(801)))
            .step("carol", take(1, BUY, 27, p(801), 27))
            .step("bob", claim(1))
            .step("dave", claim(2))
            .done(),
    );
    // S1 over every action.
    out.push(
        vec("spot-every-action", &["S1", "I4", "0", "3", "4", "5", "6", "7", "7b", "8", "9", "11"], "S1 over every action: bob only places two orders and then does nothing; alice, carol and `ex` send every action there is, filling bob's orders both ways. Bob's spot rows are never debited after his own last action; they only receive (his claims are his own).")
            .usual()
            .step("carol", take(1, BUY, 624_414, p(801), 0))
            .step("bob", post(1, SELL, 5000, p(801)))
            .step("bob", post(1, BUY, 5000, p(799)))
            .step("carol", open(1))
            .step("carol", create(2, 1, 1_000_000, 1_000_000, 500))
            .step("carol", enter(1, 1_000_000, 0, 0))
            .step("carol", take(1, BUY, 2_000_000, p(802), 0))
            .step("carol", take(1, SELL, 6_000_000, p(798), 0))
            .step("carol", limit(1, BUY, 100_000, p(800)))
            .step("carol", cancel(1))
            .step("carol", claim(2))
            .step("carol", cancel_all(1))
            .step("carol", exit(1, 1000, (0, 0)))
            .step("ex", set_max(16))
            .step("alice", take(1, BUY, 3_000_000, p(803), 0))
            .step("bob", claim(1))
            .step("bob", claim(2))
            .done(),
    );
    out
}

/// The same steps with `gap` seconds between blocks (T0).
fn timeless(name: &str, gap: u32) -> (String, Value) {
    let steps: Vec<(&str, Step)> = vec![
        ("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1000)),
        ("carol", take(1, BUY, 624_414, p(801), 0)),
        ("bob", post(1, SELL, 1001, p(801))),
        ("bob", post(1, BUY, 1000, p(799))),
        ("dave", limit(1, BUY, 2_000_000, p(802))),
        ("carol", take(1, SELL, 3_000_000, p(799), 0)),
        ("dave", enter(1, 1_000_000, 0, 0)),
        ("bob", claim(1)),
        ("bob", claim(2)),
        ("dave", cancel_all(1)),
        ("dave", exit(1, 1000, (0, 0))),
        ("bob", cancel(2)),
        ("bob", cancel(2)),
    ];
    let mut v = vec(name, &["T0", "3", "4", "5", "6", "7", "7b", "8", "9"], "T0: the same thirteen steps as the other `timeless-` vector with a different gap between blocks (a second, ten years). Results, refusals, transfers, rows and query answers are the same in both; only the `time` of each step and of `traded` differ (tests/hand.rs compares the two files). The last two steps name an order that is gone (filled and claimed): `no order`, what the cancel of a second device meets.").people();
    let mut at = 1000;
    for (who, s) in steps {
        v = v.at(at).step(who, s);
        at += gap;
    }
    v.done()
}

/// adv-time: `crowd` strangers rest on far levels in one block and stay for
/// years; then the same take, claim and cancels.
fn adv_time(name: &str, crowd: u64, note: &str) -> (String, Value) {
    let mut v = vec(name, &["T0", "6", "7", "8", "9", "S1"], note).usual();
    v = v.at(2000).step("carol", take(1, BUY, 624_414, p(801), 0));
    for i in 0..crowd {
        let who = format!("crowd{i}");
        v = v.fund(&who, 1, 1_000_000).fund(&who, 2, 1_000_000);
        v = v
            .at(3000)
            .step(&who, post(1, SELL, 100 + i, p(810 + i % 20)));
        v = v
            .at(3000)
            .step(&who, post(1, BUY, 100 + i, p(790 - i % 20)));
    }
    v = v.at(3000).step("bob", post(1, SELL, 1001, p(801)));
    v = v.at(3000).step("bob", post(1, BUY, 1000, p(799)));
    let later = 3000 + 20 * 31_536_000;
    v = v.at(later).step("dave", take(1, BUY, 500, p(801), 500));
    v = v.at(later).step("bob", claim(2 * crowd + 1));
    v = v.at(later).step("bob", cancel(2 * crowd + 1));
    v = v.at(later).step("bob", cancel(2 * crowd + 2));
    for i in 0..crowd.min(8) {
        v = v.at(later).step(&format!("crowd{i}"), cancel_all(1));
    }
    v.done()
}

fn adversarial() -> Vec<(String, Value)> {
    let mut out = vec![];
    out.push(adv_time("adv-time-alone", 0, "adv-time, the measure: bob's two orders alone on the book, left twenty years; dave takes 500 from the ask, bob claims and cancels. Compare with `adv-time-crowd`."));
    out.push(adv_time("adv-time-crowd", 40, "adv-time: forty strangers place eighty orders in the same block as bob's and leave them twenty years. Dave's take, bob's claim and bob's cancels make exactly the transfers, results and events of `adv-time-alone` (tests/adversarial.rs compares the two): no action does work for orders it neither trades with nor names, whatever their number or age. Eight of the crowd then cancel in one block, each in their own action for their own two orders."));
    // First-entrant share inflation.
    let mut v = vec("adv-first-inflation", &["3", "4", "5", "I6"], "adv-first: mallory creates the least pool there is of the base, ONE atom (and 4,096 quote), so the one share there is stands for the whole pool; she cannot gift to the pool's row (`NoDeposits`), and swells the share by trading with herself at a fee of 10%. She cannot hand the pool base for nothing either: of each sell of 20,000 the pool takes the 4,095 it pays for (it is then down to its last quote atom) and the rest comes back, and each buy takes the 4,095 it sells back. So all that swells the share is the fee she pays into her own pot, 455 a trade: after 40 trades the one share stands for 9,101 base and 13,196 quote. Victor then enters with 1,000,000 base and 204,800 quote. With `atLeast` from the figures he saw he is refused (`too few shares`); without it he is minted the whole shares his holding pays for (22) and pays for those and no more; left at once, they give back what he paid in less at most two atoms a token: the first entrant chose no price he pays and took nothing from him.")
        .min_take(1)
        .token(1, 4)
        .token(2, 4)
        .fund("mallory", 1, RICH)
        .fund("mallory", 2, RICH)
        .wallet("mallory", 1, 1_000_000)
        .fund("victor", 1, RICH)
        .fund("victor", 2, RICH)
        .step("mallory", create(1, 2, 1, 4_096, 100_000))
        .step("mallory", move_tokens(1, "mallory.mallory.0.0", "ex.ex.18.1", 1_000_000));
    for _ in 0..20 {
        v = v
            .step("mallory", take(1, SELL, 20_000, ANY_SELL, 0))
            .step("mallory", take(1, BUY, 10_000, ANY_BUY, 0));
    }
    out.push(
        v.step("victor", enter(1, 1_000_000, 204_800, 1_000_000))
            .step("victor", enter(1, 1_000_000, 204_800, 0))
            .step("victor", exit(1, 22, (0, 0)))
            .done(),
    );

    // Minimum orders on every next grid position.
    let mut v = vec("adv-dust-minimum-orders", &["6", "9", "N5", "N7"], "adv-dust: mallory puts a minimum order (13 atoms) on each of 40 grid positions above the pool to shorten takers' orders. A take is cut at max_levels = 32 levels, never fails, and fills each level at that level's own price and never past its limit; the rest of the order is returned, and a second take goes on from there. Mallory's orders fill at the prices she asked: no gain beyond that.").usual().step("victor", open(1)).fund("victor", 2, RICH);
    for i in 0..40 {
        v = v
            .step("mallory", post(1, SELL, 13, p(801 + i)))
            .fund("mallory", 1, 1000);
    }
    out.push(
        v.step("victor", take(1, BUY, 400_000_000, p(900), 0))
            .step("victor", take(1, BUY, 400_000_000, p(900), 0))
            .step("victor", limit(1, BUY, 400_000_000, p(900)))
            .done(),
    );

    // Rounding extraction over many small trades.
    let mut v = vec("adv-rounding-small-trades", &["9", "4", "5", "N4", "I6"], "adv-rounding: mallory makes 60 round trips of one atom and of near-minimum sizes (buy then sell the same base), and enters and leaves the pool with dust. Every rounding is against her: her base ends where it began, her quote lower; the pot only grows.").min_take(1).usual().fund("mallory", 1, 1_000_000).fund("mallory", 2, 100_000_000);
    for i in 0..60u64 {
        let d = 1 + (i % 5) * 3;
        v = v
            .step("mallory", take(1, BUY, d, ANY_BUY, d))
            .step("mallory", take(1, SELL, d, ANY_SELL, d));
    }
    for _ in 0..5 {
        v = v
            .step("mallory", enter(1, 10, 1000, 0))
            .step("mallory", exit(1, 5, (0, 0)));
    }
    out.push(v.done());

    // Single-token entry sandwich.
    out.push(
        vec("adv-sandwich-entry", &["4", "9"], "adv-sandwich: a clean entry of 10,000,000 base gives victor 4,985,065 shares (market 2: the same pool, untouched). In market 1 mallory sells base just before his entry and buys it back just after. With `atLeast` set to the clean figure victor is refused; without it he gets fewer shares, the loss bounded by the pool's move.")
            .people()
            .fund("mallory", 1, RICH)
            .fund("mallory", 2, RICH)
            .fund("victor", 1, RICH)
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1000))
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1001))
            .step("victor", enter(2, 10_000_000, 0, 0))
            .step("mallory", take(1, SELL, 50_000_000, ANY_SELL, 0))
            .step("victor", enter(1, 10_000_000, 0, 4_985_000))
            .step("victor", enter(1, 10_000_000, 0, 0))
            .step("mallory", take(1, BUY, 50_000_000, ANY_BUY, 0))
            .done(),
    );

    // Claim races.
    let mut v = vec("adv-claim-races", &["7", "8", "E5", "I3"], "adv-claim: three makers in one ask generation; fills in pieces with claims, double claims and a cancel between them, across blocks; claims after the generation closed. While it shares the generation nobody is paid more than floor(s * (acc - acc0) / 2^64) of what the level was paid since the order joined or was last paid (rule 8's last line: each payment is rounded down once), `fault: due` never fires and a second claim is `nothing done`. The order that is left alone at the end is paid ALL that is left of `due`, the atoms the others' payments rounded away with it (point 6, 3): nothing goes from PAID to the pot.").usual().step("alice", take(1, BUY, 624_414, p(801), 0));
    v = v
        .step("bob", post(1, SELL, 1013, p(801)))
        .step("carol", post(1, SELL, 2027, p(801)))
        .step("dave", post(1, SELL, 3041, p(801)));
    for i in 0..6u64 {
        v = v
            .step("alice", take(1, BUY, 501 + i, p(801), 0))
            .step("bob", claim(1))
            .step("bob", claim(1))
            .step("carol", claim(2));
        if i == 2 {
            v = v.step("carol", cancel(2)).step("carol", claim(2));
        }
    }
    out.push(
        v.step("alice", take(1, BUY, 100_000, p(801), 0))
            .step("dave", claim(3))
            .step("dave", claim(3))
            .step("bob", claim(1))
            .step("bob", cancel(1))
            .done(),
    );

    // Fee evasion by entering and leaving.
    out.push(
        vec("adv-fee-enter-exit", &["4", "5", "9", "N4"], "adv-fee: instead of selling 4,985,069 base in a take, mallory enters the pool with 10,000,000 base only and leaves at once with all her shares. In market 2 (the same pool, untouched) the same base is sold by a take. The round trip leaves her with no more quote for the base she gave up than the take pays: the entry's conversion paid the same fee, and both roundings were against her.")
            .people()
            .fund("mallory", 1, RICH)
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1000))
            .step("alice", create(1, 2, 1_000_000_000, 100_000_000_000, 1001))
            .step("mallory", enter(1, 10_000_000, 0, 0))
            .step("mallory", exit(1, 4_985_068, (0, 0)))
            .step("mallory", take(2, SELL, 4_985_066, ANY_SELL, 0))
            .done(),
    );

    // Every action by someone who is not the beneficiary.
    out.push(
        vec("adv-spot-not-beneficiary", &["S1", "7", "7b", "8", "1", "2"], "adv-spot: mallory names bob's orders and bob's rows in every way there is: cancel and claim of his orders (`not owner`), cancelAll (hers only: `nothing done`), her own transfers out of and into his spot row and the pool's and a level's rows (Tokens refuses). No transfer leaves bob's spot row.")
            .usual()
            .wallet("mallory", 2, 1000)
            .step("alice", take(1, BUY, 624_414, p(801), 0))
            .step("bob", post(1, SELL, 1000, p(801)))
            .step("alice", take(1, BUY, 500, p(801), 500))
            .step("mallory", cancel(1))
            .step("mallory", claim(1))
            .step("mallory", cancel_all(1))
            .step("mallory", move_tokens(2, "ex.bob.16.0", "mallory.mallory.0.0", 1))
            .step("mallory", move_tokens(2, "ex.bob.16.0", "ex.mallory.16.0", 1))
            .step("mallory", move_tokens(2, "ex.ex.18.1", "mallory.mallory.0.0", 1))
            .step("mallory", move_tokens(2, "ex.ex.22.1", "mallory.mallory.0.0", 1))
            .step("mallory", move_tokens(1, "ex.ex.19.4315743009", "mallory.mallory.0.0", 1))
            .step("mallory", move_tokens(2, "mallory.mallory.0.0", "ex.bob.16.0", 1))
            .step("mallory", move_tokens(2, "mallory.mallory.0.0", "ex.ex.22.1", 1))
            .done(),
    );
    out
}

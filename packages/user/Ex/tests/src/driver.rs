//! THE VECTOR DRIVER. Reads the shared `.vec.json` files
//! (`packages/user/Ex/vectors/`, format: `mocks/trade/build/vectors/README.md`)
//! and this package's own (`tests/vectors-b/`), boots a chain with Tokens
//! and Ex for each, plays the steps and reports the first difference:
//! refusals, results, the transfers `ex` sent in order, the events, the
//! token service's rows. After every step the audit (I1 to I6) and S1.
//!
//! Values are compared BY VALUE: a number and a string of its digits are
//! equal (every u64 of a vector is a decimal string).

use super::bench::*;
use crate::{OrderInput, Pair, Ratio};
use psibase::services::tokens::{self, Address, TokenSettings};
use psibase::*;
use serde_json::{json, Value};

/// A value as it is compared: every integer its digits.
fn norm(v: &Value) -> Value {
    match v {
        Value::Number(n) => Value::String(n.to_string()),
        Value::Array(a) => Value::Array(a.iter().map(norm).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), norm(v))).collect()),
        other => other.clone(),
    }
}

/// An object's members in key order, so that two objects with the same
/// members are equal whatever order they were written in.
fn sorted(v: &Value) -> Value {
    match v {
        Value::Array(a) => Value::Array(a.iter().map(sorted).collect()),
        Value::Object(o) => {
            let mut keys: Vec<&String> = o.keys().collect();
            keys.sort();
            Value::Object(
                keys.into_iter()
                    .map(|k| (k.clone(), sorted(&o[k])))
                    .collect(),
            )
        }
        other => other.clone(),
    }
}

pub(super) fn same(a: &Value, b: &Value) -> bool {
    sorted(&norm(a)) == sorted(&norm(b))
}

pub(super) fn num(v: &Value) -> u64 {
    match v {
        Value::Number(n) => n.as_u64().expect("a number"),
        Value::String(s) => s.parse().unwrap_or_else(|_| panic!("not a number: {s}")),
        other => panic!("not a number: {other}"),
    }
}

pub(super) fn arg(args: &Value, name: &str) -> u64 {
    num(args
        .get(name)
        .unwrap_or_else(|| panic!("the argument {name} is missing in {args}")))
}

pub(super) fn ratio_of(v: &Value) -> Ratio {
    Ratio {
        quote: arg(v, "quote"),
        base: arg(v, "base"),
    }
}

/// Block times: a step's block is at the vector's time plus this, or a
/// little later. The tester starts a new block, a second on, after every
/// push, reads included, so two steps of one vector second get blocks a
/// few seconds apart; a step's `traded.time` must be its own block's.
pub(super) const SHIFT: u32 = 1_000_000_000;

/// `ex`'s own refusals (`actions.md` section 6). Any other expected text
/// is the token service's, whose wording the model does not have: for
/// those only "refused" is compared.
/// The token service's refusals as the model names them: for these only
/// "refused" is compared.
pub(super) const TOKENS_TEXTS: &[&str] =
    &["NoDeposits", "NotOpen", "MayNotWithdraw", "HolderRejected"];

pub(super) const TEXTS: &[&str] = &[
    "no market",
    "no token",
    "no order",
    "not owner",
    "same token",
    "token not listable",
    "bad fee",
    "bad name",
    "market exists",
    "token frozen",
    "pool too small",
    "margin not open",
    "bad side",
    "bad kind",
    "bad price",
    "zero amount",
    "order too small",
    "would cross",
    "insufficient funds",
    "insufficient shares",
    "too few shares",
    "too little",
    "filled too little",
    "nothing done",
    "overflow",
    "bad number",
    "fault: paid",
    "fault: due",
    "fault: clock",
    "not this market's token",
    "too much",
];

pub(super) struct Run {
    pub(super) b: Bench,
    /// A vector's token number plus this is the chain's.
    pub(super) names: Vec<(u64, u32)>,
}

impl Run {
    /// The chain's number of a vector's token. The chain numbers tokens
    /// as they are made, a vector as its writer chose; one the vector
    /// never made is a number the chain has no token of.
    pub(super) fn token(&self, vector_id: u64) -> u32 {
        self.names
            .iter()
            .find(|n| n.0 == vector_id)
            .map_or(4_000_000_000 + vector_id as u32, |n| n.1)
    }

    /// The vector's number of a chain's token (0: the vector has none).
    pub(super) fn named(&self, chain_id: u32) -> u64 {
        self.names
            .iter()
            .find(|n| n.1 == chain_id)
            .map_or(0, |n| n.0)
    }

    pub(super) fn play(&mut self, sender: AccountNumber, action: &str, args: &Value) -> Done {
        let names = self.names.clone();
        let tk = |name: &str| {
            let id = arg(args, name);
            names
                .iter()
                .find(|n| n.0 == id)
                .map_or(4_000_000_000 + id as u32, |n| n.1)
        };
        let b = &mut self.b;
        match action {
            "open" => b.open(sender, tk("token")),
            "createMarket" => {
                let (base, quote) = (tk("base"), tk("quote"));
                let name = |which: &str| args.get(which).and_then(|n| n.as_str());
                let names = [name("baseName"), name("quoteName")];
                // A NAME TOO LONG CANNOT BE PACKED (the type bounds it at
                // 8): the step is played by showing that, and its refusal
                // is the packing's. The vector calls it `bad name`.
                if names.iter().flatten().any(|n| n.len() > crate::NAME_BYTES) {
                    return b.unpackable(names);
                }
                b.create_market_named(
                    sender,
                    base,
                    quote,
                    arg(args, "baseAmount"),
                    arg(args, "quoteAmount"),
                    arg(args, "feePpm") as u32,
                    names[0],
                    names[1],
                )
            }
            "enterPool" => b.enter_pool(
                sender,
                arg(args, "market") as u32,
                arg(args, "base"),
                arg(args, "quote"),
                arg(args, "atLeast"),
            ),
            "inProportion" => b.in_proportion(
                sender,
                arg(args, "market") as u32,
                tk("token"),
                arg(args, "amount"),
            ),
            "enterInProportion" => b.enter_in_proportion(
                sender,
                arg(args, "market") as u32,
                tk("token"),
                arg(args, "amount"),
                arg(args, "atMost"),
            ),
            "exitPool" => b.exit_pool(
                sender,
                arg(args, "market") as u32,
                arg(args, "shares"),
                Pair {
                    base: arg(&args["atLeast"], "base"),
                    quote: arg(&args["atLeast"], "quote"),
                },
            ),
            "placeLimit" => {
                let o = args.get("order").unwrap_or(args);
                let order = OrderInput {
                    market: arg(o, "market") as u32,
                    mode: arg(o, "mode") as u8,
                    side: arg(o, "side") as u8,
                    amount: arg(o, "amount"),
                    limit: ratio_of(&o["limit"]),
                    kind: arg(o, "kind") as u8,
                };
                b.place_limit(sender, order)
            }
            "cancel" => b.cancel(sender, arg(args, "order")),
            "cancelAll" => b.cancel_all(sender, arg(args, "market") as u32),
            "claim" => b.claim(sender, arg(args, "order")),
            "take" => b.take(
                sender,
                arg(args, "market") as u32,
                arg(args, "mode") as u8,
                arg(args, "side") as u8,
                arg(args, "amount"),
                ratio_of(&args["worstPrice"]),
                arg(args, "atLeast"),
            ),
            "poke" => b.poke(sender, arg(args, "market") as u32),
            "setOpen" => b.set_open(sender, arg(args, "bits") as u32),
            "setParams" => {
                let p = &args["params"];
                let field = |name: &str| arg(p, name) as u32;
                let params = crate::MarginParams {
                    speedPpm: field("speedPpm"),
                    slowWindow: field("slowWindow"),
                    exitRatePpm: field("exitRatePpm"),
                    exitDay: field("exitDay"),
                    exitGapCap: field("exitGapCap"),
                    exitGenerationsMax: field("exitGenerationsMax"),
                    surchargeCapPpm: field("surchargeCapPpm"),
                    deviationFloorPpm: field("deviationFloorPpm"),
                    openMarginPpm: field("openMarginPpm"),
                    maintMarginPpm: field("maintMarginPpm"),
                    penaltyPpm: field("penaltyPpm"),
                    debtLimitPpm: field("debtLimitPpm"),
                    stepCapPpm: field("stepCapPpm"),
                    stepsMax: field("stepsMax"),
                    minBorrow: field("minBorrow"),
                    ratePeriod: field("ratePeriod"),
                    rateGainPpm: field("rateGainPpm"),
                    rateMaxStepPpm: field("rateMaxStepPpm"),
                    rateTargetPpm: field("rateTargetPpm"),
                    rateFloorPpm: field("rateFloorPpm"),
                    rateCeilingPpm: field("rateCeilingPpm"),
                    rateInitialPpm: field("rateInitialPpm"),
                    rateCatchupMax: field("rateCatchupMax"),
                    coverMin: field("coverMin"),
                    chaseWindow: field("chaseWindow"),
                    sweep: field("sweep"),
                    roundingAtoms: field("roundingAtoms"),
                    roundingDebt: field("roundingDebt"),
                    collectMost: field("collectMost"),
                };
                b.set_params(sender, arg(args, "market") as u32, params)
            }
            "setMaxLevels" => b.set_max_levels(sender, arg(args, "n") as u32),
            "setMinTake" => b.set_min_take(sender, arg(args, "n")),
            "toMargin" | "toSpot" | "withdrawMargin" => {
                let (m, t, a) = (arg(args, "market") as u32, tk("token"), arg(args, "amount"));
                let trace = {
                    let w = b.ex(sender);
                    match action {
                        "toMargin" => w.toMargin(m, t, a).trace,
                        "toSpot" => w.toSpot(m, t, a).trace,
                        _ => w.withdrawMargin(m, t, a).trace,
                    }
                };
                b.done(trace, Value::Null)
            }
            // "reject": strangers' deposits into the sender's own balance fail.
            "tokens.setReject" => {
                let token = tk("token");
                let t = tokens::Wrapper::push_from(&b.chain, sender);
                let _ = t.accept(token).trace.error_text();
                let refused = t
                    .setState(token, if args["on"].as_bool().unwrap() { 2 } else { 1 })
                    .trace
                    .error_text();
                Done {
                    refused,
                    result: Value::Null,
                    sent: vec![],
                    events: vec![],
                    more: vec![],
                }
            }
            // A person's own deposit or withdrawal.
            "tokens.transfer" => {
                let token = tk("token");
                let (from, to) = (
                    address_of(args["from"].as_str().unwrap()),
                    address_of(args["to"].as_str().unwrap()),
                );
                let refused = b.transfer(sender, token, from, to, arg(args, "amount"));
                Done {
                    refused,
                    result: Value::Null,
                    sent: vec![],
                    events: vec![],
                    more: vec![],
                }
            }
            other => panic!("the driver does not know the action {other}"),
        }
    }

    pub(super) fn row(&self, address: &Address, token: u32) -> u64 {
        if address.kind.0 == 0 {
            self.b.wallet(address.trustee, token)
        } else {
            self.b.at(token, *address)
        }
    }
}

/// A vector's head on a fresh chain, before any step: its tokens, its
/// accounts, its configuration and its funds.
pub(super) fn setup(chain: Chain, vector: &Value) -> Result<Run, String> {
    let mut b = Bench::new(chain);
    if num(&vector["v"]) != 1 {
        return Err("not a version 1 vector".into());
    }
    let mut names: Vec<(u64, u32)> = Vec::new();
    // Tokens to prepare once the accounts are there.
    let (mut denied, mut late_unfreezable) = (Vec::new(), Vec::new());
    for t in vector["tokens"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[])
    {
        let listable = t["listable"].as_bool().unwrap_or(true);
        let mut flags = t.get("flags").map_or(if listable { 7 } else { 0 }, num) as u8;
        let mut may_proxy = t.get("mayProxy").map_or(0, num) as u8;
        let frozen = vector["funds"].as_array().is_some_and(|f| {
            f.iter()
                .any(|f| f["frozen"].as_bool() == Some(true) && f["token"] == t["id"])
        });
        if frozen {
            // A row can only be frozen before the token gives freezing up
            // (tokens-contract.md A12): made freezable, given up below.
            flags &= !TokenSettings::UNFREEZABLE.0;
        }
        if frozen {
            may_proxy = 0;
        } else if t["deniesEx"].as_bool() == Some(true) {
            // Only a token that may route `accept` to its issuer can deny a holder.
            may_proxy |= tokens::Proxies::ACCEPT.0;
        }
        if may_proxy != 0 {
            // The token service makes no token that may proxy and has given
            // up recalling, freezing and cancelling ("a proxied token keeps
            // take, freeze, cancel and issuer-sees-all"): such a token of a
            // vector is made with none of the three (and with issuer-sees-all, which
            // such a token must have). Not listable either way.
            flags = TokenSettings::ISSUER_SEES_ALL.0;
        }
        let made = b.token_with(arg(t, "precision") as u8, flags, may_proxy)?;
        if frozen {
            late_unfreezable.push(made);
        }
        if t["deniesEx"].as_bool() == Some(true) {
            denied.push(made);
        }
        names.push((arg(t, "id"), made));
    }
    for token in denied {
        if let Some(e) = b.issuer().denyHolder(token, EX).trace.error_text() {
            return Err(format!("setup: the issuer could not deny ex: {e}"));
        }
    }
    for a in vector["accounts"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[])
    {
        b.account(a.as_str().unwrap());
    }
    let mut run = Run { b, names };
    if let Some(n) = vector["config"].get("max_levels") {
        if num(n) != 32 {
            run.b.set_max_levels(EX, num(n) as u32).ok();
        }
    }
    // The least take the vector plays at; none stated: the service's own.
    if let Some(n) = vector["config"].get("min_take") {
        if num(n) != crate::math::DEFAULT_MIN_TAKE {
            run.b.set_min_take(EX, num(n)).ok();
        }
    }
    for f in vector["funds"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[])
    {
        let (account, token) = (
            acct(f["account"].as_str().unwrap()),
            run.token(arg(f, "token")),
        );
        let (spot, wallet) = (f.get("spot").map_or(0, num), f.get("wallet").map_or(0, num));
        let total = spot
            .checked_add(wallet)
            .ok_or("setup: the funds of one account are beyond a u64")?;
        run.b
            .give(account, token, total)
            .map_err(|e| format!("setup: {e}"))?;
        if f.get("spot").is_some() {
            run.b.deposit(account, token, spot);
        }
        if f["frozen"].as_bool() == Some(true) {
            if let Some(e) = run
                .b
                .issuer()
                .freeze(token, crate::rules::spot(EX, account), true)
                .trace
                .error_text()
            {
                return Err(format!(
                    "setup: the issuer could not freeze the spot row: {e}"
                ));
            }
        }
    }
    for token in late_unfreezable {
        if let Some(e) = run
            .b
            .issuer()
            .setTokenConf(token, TokenSettings::UNFREEZABLE)
            .trace
            .error_text()
        {
            return Err(format!("setup: the token could not give freezing up: {e}"));
        }
    }
    Ok(run)
}

/// Plays one vector on a fresh chain: the first difference, in words.
pub fn run(chain: Chain, vector: &Value) -> Result<(), String> {
    let mut run = setup(chain, vector)?;
    let mut clock = 0u64;
    run.b.chain.start_block();
    super::events::taken(&run.b.chain);
    for (i, step) in vector["steps"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[])
        .iter()
        .enumerate()
    {
        let action = step["action"].as_str().unwrap();
        let sender = acct(step["sender"].as_str().unwrap());
        let at = |what: &str| format!("step {i} ({action} by {sender}): {what}");
        let expect = &step["expect"];
        let time = num(&step["time"]);
        if time < clock {
            return Err(at("the vector's time goes back"));
        }
        clock = time;
        // What a refused step must leave as it was (read only where the
        // vector expects a refusal: any other refusal fails the vector).
        // Rule 4b is a read: answered or refused, it leaves everything.
        let before =
            (expect["refused"].is_string() || action == "inProportion").then(|| run.b.picture());
        let block_time = (SHIFT + time as u32).max(run.b.now() + 1);
        run.b
            .chain
            .start_block_at(BlockTime::from_ticks(block_time));
        let block = run.b.block();
        let pool_before: Vec<(u32, u64, u128)> = run
            .b
            .markets()
            .iter()
            .map(|m| (m.id, run.b.pool(m.id)))
            .map(|(id, p)| (id, p.t, p.k))
            .collect();
        let mut done = run.play(sender, action, &step["args"]);
        match (
            expect.get("refused").and_then(|r| r.as_str()),
            &done.refused,
        ) {
            (Some(want), Some(got)) => {
                // A refusal of the token service has its own text: only "refused" is compared.
                // Any other text must be one this driver knows, so that a new
                // refusal of `ex` cannot pass with its text unread.
                if !TEXTS.contains(&want) && !TOKENS_TEXTS.contains(&want) {
                    return Err(at(&format!("a refusal the driver does not know: {want}")));
                }
                if want != got && TEXTS.contains(&want) && !action.starts_with("tokens.") {
                    return Err(at(&format!("refused `{got}`, expected `{want}`")));
                }
                if Some(run.b.picture()) != before {
                    return Err(at("a refused action changed something"));
                }
                continue;
            }
            (Some(want), None) => {
                return Err(at(&format!("succeeded, expected the refusal `{want}`")))
            }
            (None, Some(got)) => return Err(at(&format!("refused `{got}`, expected to succeed"))),
            (None, None) => {}
        }
        if action == "inProportion" && Some(run.b.picture()) != before {
            return Err(at("a read changed something"));
        }
        if action == "createMarket" {
            // The market's share token: the vector's number of it is in
            // its `marketCreated`.
            let made = run.b.market(num(&done.result) as u32).share_token;
            let named = expect["events"]
                .as_array()
                .and_then(|e| e.iter().find(|e| e["name"] == "marketCreated"))
                .map(|e| num(&e["fields"][4]));
            // (Or in the transfer of the first shares; or the next number.)
            let named = named
                .or_else(|| {
                    expect["transfers"]
                        .as_array()
                        .and_then(|t| t.iter().find(|t| t["from"] == "ex.ex.0.0"))
                        .map(|t| num(&t["token"]))
                })
                .unwrap_or_else(|| run.names.iter().map(|n| n.0).max().unwrap_or(0) + 1);
            run.names.push((named, made));
        }
        if let Some(want) = expect.get("result") {
            // A stage 1 vector's take states neither `stopped` nor
            // `surcharge`: with the protections closed no take pays one.
            if want.is_object() && want.get("surcharge").is_none() {
                if let Some(o) = done.result.as_object_mut() {
                    o.remove("stopped");
                    if o.remove("surcharge").is_some_and(|s| num(&s) != 0) {
                        return Err(at("a surcharge, and the vector states none"));
                    }
                }
            }
            // A vector written before margin states neither `borrowed`
            // nor `repaid`: mode 0 borrows nothing.
            if want.is_object() && want.get("borrowed").is_none() {
                if let Some(o) = done.result.as_object_mut() {
                    for name in ["borrowed", "repaid"] {
                        if o.remove(name).is_some_and(|s| num(&s) != 0) {
                            return Err(at(&format!("`{name}`, and the vector states none")));
                        }
                    }
                }
            }
            // A vector states `covers` only where the action made some.
            if want.is_object() && want.get("covers").is_none() {
                if let Some(o) = done.result.as_object_mut() {
                    if o.remove("covers").is_some_and(|s| num(&s) != 0) {
                        return Err(at("`covers`, and the vector states none"));
                    }
                }
            }
            if !same(want, &done.result) {
                return Err(at(&format!("result {}, expected {want}", done.result)));
            }
        }
        if let Some(want) = expect.get("transfers").and_then(|t| t.as_array()) {
            let got: Vec<Value> = done
                .sent
                .iter()
                .map(|s| json!({ "token": run.named(s.token), "from": address_text(&s.from), "to": address_text(&s.to), "amount": s.amount, "data": s.data, "memo": s.memo }))
                .collect();
            if want.len() != got.len() {
                return Err(at(&format!(
                    "{} transfers, expected {}: {}",
                    got.len(),
                    want.len(),
                    Value::Array(got)
                )));
            }
            for (n, (w, g)) in want.iter().zip(&got).enumerate() {
                // The memo is compared where the vector states one.
                let mut g = g.clone();
                if w.get("memo").is_none() {
                    g.as_object_mut().unwrap().remove("memo");
                }
                // `data.t`, the trade's seq (list (17)): this step's block and the trade's number in it,
                // as `traded.seq` below. A vector writes the block as the step's number plus one.
                if let Some(t) = g["data"].get("t").map(num) {
                    if t >> 32 == block as u64 {
                        g["data"]["t"] =
                            json!(((i as u64 + 1) << 32 | (t & 0xffff_ffff)).to_string());
                    }
                }
                if !same(w, &g) {
                    return Err(at(&format!("transfer {n} is {g}, expected {w}")));
                }
            }
        }
        if let Some(want) = expect.get("events").and_then(|e| e.as_array()) {
            // The events of an action are compared as a set (TS A10).
            let key = |v: &Value| sorted(&norm(v)).to_string();
            // `traded.time` is the block's: the vector's plus the shift.
            let unshifted = |e: &Value| {
                let mut e = e.clone();
                if e["name"] == "marketCreated" {
                    for i in [1, 2, 4] {
                        let t = &mut e["fields"][i];
                        *t = json!(run.named(num(t) as u32));
                    }
                }
                if e["name"] == "traded" {
                    let t = &mut e["fields"][8];
                    if num(t) == block_time as u64 {
                        *t = json!(time);
                    }
                    // `seq`: this step's block, and the trade's number in it.
                    // A vector writes the block as the step's number plus one.
                    let q = &mut e["fields"][9];
                    let seq = num(q);
                    if seq >> 32 == block as u64 {
                        *q = json!(((i as u64 + 1) << 32 | (seq & 0xffff_ffff)).to_string());
                    }
                }
                if e["name"] == "poolChanged" {
                    // Its last field is the block's time, as `traded.time` is.
                    let t = &mut e["fields"][6];
                    if num(t) == block_time as u64 {
                        *t = json!(time);
                    }
                }
                e
            };
            let (mut w, mut g): (Vec<String>, Vec<String>) = (
                want.iter().map(key).collect(),
                done.events.iter().map(unshifted).map(|e| key(&e)).collect(),
            );
            w.sort();
            g.sort();
            if w != g {
                return Err(at(&format!("events {g:?}, expected {w:?}")));
            }
        }
        let mut faults = run.b.audit();
        faults.extend(Bench::s1(sender, &done));
        // I6: the kept product is set by an entry and an exit (the shares
        // change) and by nothing else: no trade moves it.
        for (id, shares, was) in pool_before {
            let p = run.b.pool(id);
            if p.t == shares && p.k != was {
                faults.push(format!(
                    "I6 market {id}: the kept product moved with the shares unchanged"
                ));
            }
        }
        if !faults.is_empty() {
            return Err(at(&format!("the audit: {faults:#?}")));
        }
    }
    for row in vector["final"]["rows"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[])
    {
        let address = address_of(row["address"].as_str().unwrap());
        let has = run.row(&address, run.token(arg(row, "token")));
        if has != arg(row, "amount") {
            return Err(format!(
                "final: {} holds {has} of token {}, expected {}",
                row["address"], row["token"], row["amount"]
            ));
        }
        // The terms of `ex`'s rows (an own balance has none to compare).
        if let Some(terms) = row.get("terms").filter(|_| address.kind.0 != 0) {
            let has = run.b.terms(run.token(arg(row, "token")), address);
            if has as u64 != num(terms) {
                return Err(format!(
                    "final: {} is on terms {has}, expected {terms}",
                    row["address"]
                ));
            }
        }
    }
    // The index service is read one block late (`last`): a block first.
    run.b.chain.start_block();
    for q in vector["final"]["queries"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[])
    {
        let query = q["query"].as_str().unwrap();
        let got = super::queries::ask(
            &run.b.chain,
            super::queries::user_of(query),
            &format!("{{ {query} }}"),
        )
        .map_err(|e| format!("final: the query {query}: {e}"))?;
        if !same(&q["answer"], &got) {
            return Err(format!(
                "final: the query {query} answers {got}, expected {}",
                q["answer"]
            ));
        }
    }
    Ok(())
}

/// A folder of the package (the service crate's folder is one below it).
pub(super) fn folder(name: &str) -> String {
    let package = env!("CARGO_MANIFEST_DIR").trim_end_matches("/service");
    format!("{package}/{name}")
}

pub fn fresh_chain() -> Chain {
    // As `#[psibase::test_case(packages("Tokens", "Ex"))]` makes one.
    let chain = Chain::test_chain();
    chain
        .install(
            &Chain::test_registry(),
            &[
                "TestDefault".to_string(),
                "Tokens".to_string(),
                "Ex".to_string(),
            ],
        )
        .expect("the packages install");
    chain
}

/// Plays one vector file of a folder of the package. A vector marked
/// `modelOnly` is not played (and says so).
fn play(dir: &str, name: &str) {
    let path = format!("{}/{name}", folder(dir));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let vector: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
    if let Some(why) = vector.get("modelOnly").and_then(|w| w.as_str()) {
        println!("vector {name}: NOT PLAYED, model only: {why}");
        return;
    }
    if let Err(why) = run(fresh_chain(), &vector) {
        panic!("vector {name}: {why}");
    }
}

/// A REFUSAL TEXT THIS DRIVER DOES NOT KNOW FAILS THE VECTOR: only "refused"
/// is compared for the token service's texts, and for no other. Here
/// `names-lowercase` is played with its first refusal (`bad name`, which
/// the service gives) written as a text nobody listed.
#[test]
fn a_refusal_text_the_driver_does_not_know_fails_the_vector() {
    let path = format!("{}/names-lowercase.vec.json", folder("vectors"));
    let mut vector: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(vector["steps"][0]["expect"]["refused"], "bad name");
    assert_eq!(run(fresh_chain(), &vector), Ok(()));
    vector["steps"][0]["expect"]["refused"] = json!("a text of tomorrow");
    let why = run(fresh_chain(), &vector).unwrap_err();
    assert!(
        why.contains("a refusal the driver does not know: a text of tomorrow"),
        "{why}"
    );
}

// One test per vector file: `vector_<name>` for the shared vectors of
// `packages/user/Ex/vectors`, `vector_b_<name>` for this package's own.
include!(concat!(env!("OUT_DIR"), "/vector_tests.rs"));

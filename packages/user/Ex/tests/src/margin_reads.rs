//! MARGIN, PART 2: WHAT IS READ BACK AFTER A MARGIN VECTOR, held to what
//! the vector file itself states. Nothing here is worked out by the
//! service's rules: each expected figure is a figure of the file.
//!
//! - `market.debts`: each token's row is the file's LAST `debtChanged` of
//!   that token (event 11 carries the row whole).
//! - `me.margin`: an account's row is the file's LAST `positionChanged` of
//!   that account and market (event 10), and no row where its `units` is 0.
//!   NOT HELD HERE for an account a later cover may have left behind (a
//!   cover of the token it owes stated after its last `positionChanged`,
//!   or in that step without the account's own `covered`): the read says
//!   its position brought to date, which no event of the file states.
//!   Those are held to the model's own read (`reads`), with every other
//!   position. The test says for how many it did not hold here.
//! - part 3's three shapes the plugin's reads already ask: a position's
//!   `ratio` is the one of the file's last `positionChanged`; a
//!   market's `chase` rows are the file's LAST `chaseChanged` of each token
//!   (event 7 carries the row whole); and, where the file states no
//!   forced cover, the tape has one row for each `traded` of the file,
//!   each `cover` false. (Where it states covers, a cover's own rows are
//!   on the tape, which no event states whole: the tape is then held row
//!   for row to the model's own, in `reads`.)
//!   The three reads are asked in the plugin's own words.
//! - an order's `mode` and `kind`: those of the `placeLimit` step whose
//!   answer named the order.
//! - `me.history`: a line for each step that leaves its sender one, by the
//!   plugin's list (CONTRACT-NOTES 18.4, HISTORY): `borrowed` is the sum of
//!   the step's transfers marked `borrow`, `repaid` of those marked
//!   `repay`, `loanToken` the token of the first of either, `interest` is
//!   `repaid` less what `principal` fell by between the account's
//!   `positionChanged` before the step and the step's own (the one before
//!   may be of another's action that settled the account for a cover).
//!   NOT HELD where the step itself settles its sender for a cover (its
//!   own `covered`) and pays back: the cover took his principal down
//!   before his payment, and the file does not state it between the two.
//!   That figure is held by a test of its own
//!   (`stage2::a_payment_that_settles_its_sender_says_its_own_interest`),
//!   and this test says for how many lines it did not hold it. A trade's
//!   figures are the step's `traded` event's; proceeds are the transfers
//!   out of the market's PAID row; a move is the step's own arguments.

use super::bench::acct;
use super::driver::{num, same, Run};
use super::queries::ask;
use ex_pkg::ex_index::person::LINES;
use serde_json::{json, Value};
use std::collections::BTreeMap;

type R<T> = Result<T, String>;

pub(super) const LINE: &str =
    "kind market side base quote fee order mode borrowed repaid interest loanToken to";

/// The most lines a page of `me.history` holds (`ex+1`'s `MAX_ROWS`).
const PAGE: usize = 100;

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

/// The lines the file's steps leave each account, oldest first.
fn lines_of(vector: &Value) -> BTreeMap<String, Vec<Value>> {
    let mut lines: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    // (account, market) -> the principal of its last `positionChanged`.
    let mut principal: BTreeMap<(String, u64), u64> = BTreeMap::new();
    // market -> its (base, quote), from the step that made it.
    let mut tokens: BTreeMap<u64, (u64, u64)> = BTreeMap::new();
    for step in vector["steps"].as_array().unwrap() {
        let expect = &step["expect"];
        if expect["refused"].is_string() {
            continue;
        }
        let (sender, action, args) = (text(&step["sender"]), text(&step["action"]), &step["args"]);
        let none: Vec<Value> = Vec::new();
        let transfers = expect["transfers"].as_array().unwrap_or(&none);
        let events = expect["events"].as_array().unwrap_or(&none);
        if action == "createMarket" {
            tokens.insert(
                num(&expect["result"]),
                (num(&args["base"]), num(&args["quote"])),
            );
        }
        let marked = |w: &str| {
            transfers
                .iter()
                .filter(|t| t["data"]["w"] == w)
                .map(|t| num(&t["amount"]))
                .sum::<u64>()
        };
        let (borrowed, repaid) = (marked("borrow"), marked("repay"));
        let loan_token = transfers
            .iter()
            .find(|t| t["data"]["w"] == "borrow" || t["data"]["w"] == "repay")
            .map(|t| t["token"].clone())
            .unwrap_or(Value::Null);
        let position = events
            .iter()
            .find(|e| e["name"] == "positionChanged" && e["fields"][0] == sender);
        let mut interest = 0;
        if let Some(p) = position {
            let key = (sender.to_string(), num(&p["fields"][1]));
            let before = principal.get(&key).copied().unwrap_or(0);
            let after = num(&p["fields"][6]);
            interest = repaid.saturating_sub((before + borrowed).saturating_sub(after));
        }
        // Every position the step says, the sender's and those of the
        // accounts it settled for a cover: each one's principal from here.
        for p in events.iter().filter(|e| e["name"] == "positionChanged") {
            let key = (text(&p["fields"][0]).to_string(), num(&p["fields"][1]));
            principal.insert(key, num(&p["fields"][6]));
        }
        // The step settles its sender for a cover and pays back: what his
        // principal fell by is the cover's and the payment's together.
        let settled = events
            .iter()
            .any(|e| e["name"] == "covered" && e["fields"][0] == sender);
        let mut margin = json!({ "borrowed": borrowed, "repaid": repaid, "interest": interest, "loanToken": loan_token });
        if settled && repaid > 0 {
            margin.as_object_mut().unwrap().remove("interest");
        }
        let mut line = match action {
            "take" | "placeLimit" => {
                let order = if action == "take" {
                    args
                } else {
                    &args["order"]
                };
                let mode = if num(&order["mode"]) == 1 {
                    "MARGIN"
                } else {
                    "SPOT"
                };
                let side = if num(&order["side"]) == 0 {
                    "BUY"
                } else {
                    "SELL"
                };
                let rests = expect["result"]
                    .get("order")
                    .map(num)
                    .filter(|id| *id != 0)
                    .map_or(Value::Null, |id| json!(id));
                match events.iter().find(|e| e["name"] == "traded") {
                    Some(t) => {
                        json!({ "kind": "TOOK", "market": order["market"], "side": side, "base": t["fields"][2], "quote": t["fields"][3], "fee": t["fields"][4], "order": rests, "mode": mode, "to": null })
                    }
                    None if mode == "MARGIN" && borrowed > 0 => {
                        json!({ "kind": "BORROWED", "market": order["market"], "side": side, "base": 0, "quote": 0, "fee": 0, "order": rests, "mode": mode, "to": null })
                    }
                    None => continue,
                }
            }
            "cancel" | "claim" | "cancelAll" => {
                // The market is the one whose rows the step's transfers name.
                let Some(market) = transfers.iter().find_map(|t| t["data"].get("mk").map(num))
                else {
                    continue;
                };
                let (base, quote) = tokens[&market];
                let paid_row = format!("ex.ex.22.{market}");
                let proceeds = |token: u64| {
                    transfers
                        .iter()
                        .filter(|t| t["from"] == paid_row.as_str() && num(&t["token"]) == token)
                        .map(|t| num(&t["amount"]))
                        .sum::<u64>()
                };
                let (b, q) = (proceeds(base), proceeds(quote));
                if b == 0 && q == 0 && repaid == 0 {
                    continue;
                }
                let margin_row = format!("ex.{sender}.17.{market}");
                let into = transfers.iter().any(|t| t["to"] == margin_row.as_str());
                json!({ "kind": "PAID", "market": market, "base": b, "quote": q, "order": args.get("order").map_or(Value::Null, |o| json!(num(o))), "mode": if into || repaid > 0 { "MARGIN" } else { "SPOT" }, "to": null })
            }
            "toMargin" | "toSpot" | "withdrawMargin" => {
                let market = num(&args["market"]);
                let amount = num(&args["amount"]);
                let (b, q) = if num(&args["token"]) == tokens[&market].0 {
                    (amount, 0)
                } else {
                    (0, amount)
                };
                let to = match action {
                    "toMargin" => "MARGIN",
                    "toSpot" => "SPOT",
                    _ => "WALLET",
                };
                json!({ "kind": "MOVED", "market": market, "base": b, "quote": q, "order": null, "mode": "MARGIN", "to": to })
            }
            "createMarket" | "enterPool" | "enterInProportion" => {
                json!({ "kind": "ENTERED", "mode": "SPOT", "to": null })
            }
            "exitPool" => json!({ "kind": "EXITED", "mode": "SPOT", "to": null }),
            _ => continue,
        };
        for (name, value) in margin.as_object().unwrap() {
            line[name] = value.clone();
        }
        lines.entry(sender.to_string()).or_default().push(line);
    }
    lines
}

/// The answers after the vector `run` played, held to the file.
pub(super) fn check(run: &Run, vector: &Value, day: u32) -> R<()> {
    let none: Vec<Value> = Vec::new();
    let steps = vector["steps"].as_array().unwrap();
    let events = || {
        steps
            .iter()
            .flat_map(|s| s["expect"]["events"].as_array().unwrap_or(&none).iter())
    };
    // ---- market.debts
    let mut debts: BTreeMap<(u64, u64), Value> = BTreeMap::new();
    for e in events().filter(|e| e["name"] == "debtChanged") {
        let f = &e["fields"];
        debts.insert((num(&f[0]), num(&f[1])), json!({ "token": f[1], "sd": f[2], "shares": f[3], "rate": f[4], "rateTime": f[5], "time": f[6], "earned": f[7], "residual": f[8], "steps": f[9] }));
    }
    let markets: Vec<u64> = steps
        .iter()
        .filter(|s| s["action"] == "createMarket" && !s["expect"]["refused"].is_string())
        .map(|s| num(&s["expect"]["result"]))
        .collect();
    let mut covers = 0;
    for market in &markets {
        // The market's part of the plugin's read, and its tape, in its words.
        let query = format!("{{ public {{ market(id: {market}) {{ surchargePot {{ base quote }} clock {{ slow time variance sample sum }} params {{ coverMin chaseWindow }} debts {{ token sd shares rate rateTime time earned residual steps }} chase {{ token top low since }} }} trades(market: {market}, last: 100) {{ seq side base quote px {{ m x }} time cover }} }} }}");
        let whole = ask(&run.b.chain, None, &query)
            .map_err(|e| format!("margin reads: market {market}: {e}"))?;
        // The no-chase rows: the file's last `chaseChanged` of each token.
        let mut stated: BTreeMap<u64, Value> = BTreeMap::new();
        for e in events().filter(|e| e["name"] == "chaseChanged") {
            let f = &e["fields"];
            if num(&f[0]) == *market {
                let row = json!({ "token": f[1], "top": f[2], "low": f[3], "since": f[4] });
                stated.insert(num(&f[1]), row);
            }
        }
        let mut chase: BTreeMap<u64, Value> = BTreeMap::new();
        for row in whole["public"]["market"]["chase"]
            .as_array()
            .ok_or("margin reads: no `chase`")?
        {
            let mut row = row.clone();
            let token = run.named(num(&row["token"]) as u32);
            row["token"] = json!(token);
            let at = num(&row["since"]);
            if at >= day as u64 {
                row["since"] = json!(at - day as u64);
            }
            if chase.insert(token, row).is_some() {
                return Err(format!(
                    "margin reads: market {market} has two no-chase rows of token {token}"
                ));
            }
        }
        if chase.len() != stated.len()
            || chase
                .iter()
                .zip(&stated)
                .any(|(g, w)| g.0 != w.0 || !same(w.1, g.1))
        {
            return Err(format!(
                "margin reads: market {market}'s chase is {}, the vector's last `chaseChanged` say {stated:?}",
                whole["public"]["market"]["chase"]
            ));
        }
        let traded = events()
            .filter(|e| e["name"] == "traded" && num(&e["fields"][0]) == *market)
            .count();
        let made = events()
            .filter(|e| e["name"] == "coverMade" && num(&e["fields"][0]) == *market)
            .count();
        let tape = whole["public"]["trades"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        if made > 0 {
            println!("stage 2 vector: the tape of market {market}: the file states {made} forced covers, whose rows no event states whole: held row for row to the model's own tape (the reads)");
        } else if tape.len() != traded.min(100) || tape.iter().any(|t| t["cover"] != false) {
            return Err(format!(
                "margin reads: market {market}'s tape is {}, the vector states {traded} `traded` and no cover",
                Value::Array(tape)
            ));
        }
        covers += tape.len();
        // The two figures of part 3: the file's last `paramsChanged` of the market.
        let stated = events()
            .filter(|e| e["name"] == "paramsChanged" && num(&e["fields"][0]) == *market)
            .last()
            .map(|e| json!({ "coverMin": e["fields"][1]["coverMin"], "chaseWindow": e["fields"][1]["chaseWindow"] }))
            .ok_or("margin reads: the vector states no `paramsChanged` of the market")?;
        if !same(&stated, &whole["public"]["market"]["params"]) {
            return Err(format!(
                "margin reads: market {market}'s params say {}, the vector's last `paramsChanged` {stated}",
                whole["public"]["market"]["params"]
            ));
        }
        let mut got = whole["public"]["market"]["debts"].clone();
        for row in got.as_array_mut().ok_or("margin reads: no `debts`")? {
            row["token"] = json!(run.named(num(&row["token"]) as u32));
            for name in ["rateTime", "time"] {
                let at = num(&row[name]);
                if at >= day as u64 {
                    row[name] = json!(at - day as u64);
                }
            }
        }
        let want: Vec<Value> = debts
            .iter()
            .filter(|(k, _)| k.0 == *market)
            .map(|(_, v)| v.clone())
            .collect();
        // The base token's row first.
        let mut want = want;
        let base = steps
            .iter()
            .find(|s| s["action"] == "createMarket" && s["expect"]["result"] == json!(market))
            .map(|s| num(&s["args"]["base"]));
        want.sort_by_key(|d| Some(num(&d["token"])) != base);
        if got.as_array().unwrap().len() != want.len()
            || got
                .as_array()
                .unwrap()
                .iter()
                .zip(&want)
                .any(|(g, w)| !same(w, g))
        {
            return Err(format!(
                "margin reads: market {market}'s debts are {got}, the vector's last `debtChanged` say {}",
                Value::Array(want)
            ));
        }
    }
    // ---- me.margin
    let mut positions: BTreeMap<(String, u64), Value> = BTreeMap::new();
    // (account, market) -> the step of its last `positionChanged`; and
    // (market, token) -> the last step that states a cover of it.
    let mut said_at: BTreeMap<(String, u64), usize> = BTreeMap::new();
    let mut cover_at: BTreeMap<(u64, u64), usize> = BTreeMap::new();
    for (i, step) in steps.iter().enumerate() {
        for e in step["expect"]["events"].as_array().unwrap_or(&none) {
            let f = &e["fields"];
            if e["name"] == "positionChanged" {
                let key = (text(&f[0]).to_string(), num(&f[1]));
                positions.insert(key.clone(), json!({ "market": f[1], "token": f[3], "units": f[4], "step": f[5], "principal": f[6], "cost": f[7], "ratio": f[8] }));
                said_at.insert(key, i);
            }
            if e["name"] == "coverMade" {
                cover_at.insert((num(&f[0]), num(&f[1])), i);
            }
        }
    }
    // A later cover may have left the account's position behind.
    let behind = |name: &str, row: &Value| {
        let key = (name.to_string(), num(&row["market"]));
        let (Some(said), Some(cover)) = (
            said_at.get(&key),
            cover_at.get(&(num(&row["market"]), num(&row["token"]))),
        ) else {
            return false;
        };
        let own = steps[*said]["expect"]["events"]
            .as_array()
            .unwrap_or(&none)
            .iter()
            .any(|e| e["name"] == "covered" && e["fields"][0] == name);
        cover > said || (cover == said && !own)
    };
    let lines = lines_of(vector);
    let mut modes: BTreeMap<u64, (&str, &str)> = BTreeMap::new();
    for s in steps.iter().filter(|s| s["action"] == "placeLimit") {
        if let Some(id) = s["expect"]["result"].get("order").map(num) {
            let o = &s["args"]["order"];
            modes.insert(
                id,
                (
                    if num(&o["mode"]) == 1 {
                        "MARGIN"
                    } else {
                        "SPOT"
                    },
                    if num(&o["kind"]) == 1 {
                        "POST_ONLY"
                    } else {
                        "STANDARD"
                    },
                ),
            );
        }
    }
    let (mut owing, mut said, mut orders, mut stale, mut unheld) = (0, 0, 0, 0, 0);
    for name in vector["accounts"].as_array().unwrap() {
        let name = text(name);
        let who = acct(name);
        let query = format!("{{ me(user: \"{who}\") {{ margin(first: 100) {{ edges {{ node {{ market token units step principal cost ratio }} }} pageInfo {{ hasNextPage endCursor }} }} orders {{ edges {{ node {{ id mode kind }} }} }} history(last: {PAGE}) {{ n {LINE} }} }} }}");
        let got = ask(&run.b.chain, Some(who), &query)
            .map_err(|e| format!("margin reads: {name}: {e}"))?["me"]
            .clone();
        let mut rows: Vec<Value> = got["margin"]["edges"]
            .as_array()
            .ok_or("margin reads: no `margin`")?
            .iter()
            .map(|e| e["node"].clone())
            .collect();
        for row in rows.iter_mut() {
            row["token"] = json!(run.named(num(&row["token"]) as u32));
        }
        let want: Vec<Value> = positions
            .iter()
            .filter(|(k, v)| k.0 == name && v["units"] != "0")
            .map(|(_, v)| v.clone())
            .collect();
        let differs = |(g, w): (&Value, &Value)| {
            if behind(name, w) {
                // Its row is there, of that market; the rest is not held.
                return g["market"] != w["market"];
            }
            !same(w, g)
        };
        stale += want.iter().filter(|w| behind(name, w)).count();
        if rows.len() != want.len()
            || rows.iter().zip(&want).any(differs)
            || got["margin"]["pageInfo"]["hasNextPage"] != false
        {
            return Err(format!(
                "margin reads: {name} is answered the positions {}, the vector's last `positionChanged` say {}",
                got["margin"],
                Value::Array(want)
            ));
        }
        owing += want.len();
        for edge in got["orders"]["edges"].as_array().unwrap() {
            let o = &edge["node"];
            let id = num(&o["id"]);
            let want = modes.get(&id).ok_or(format!(
                "margin reads: no step of the vector placed order {id}"
            ))?;
            if (text(&o["mode"]), text(&o["kind"])) != *want {
                return Err(format!(
                    "margin reads: order {id} is answered {o}, placed as {want:?}"
                ));
            }
            orders += 1;
        }
        // The lines, newest first, page by page: each page asks for the
        // lines before the oldest it has.
        let mut history = got["history"].as_array().cloned().unwrap_or_default();
        let mut page = history.len();
        while page == PAGE {
            let before = num(&history[history.len() - 1]["n"]);
            let query = format!("{{ me(user: \"{who}\") {{ history(last: {PAGE}, before: {before}) {{ n {LINE} }} }} }}");
            let more = ask(&run.b.chain, Some(who), &query)
                .map_err(|e| format!("margin reads: {name}: {e}"))?["me"]["history"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            page = more.len();
            history.extend(more);
        }
        history.reverse();
        // (The service keeps the newest `LINES` of an account.)
        let mut want = lines.get(name).cloned().unwrap_or_default();
        want.drain(..want.len().saturating_sub(LINES));
        if history.len() != want.len() {
            return Err(format!(
                "margin reads: {name} has {} lines, the vector's steps leave {}: {}, expected {}",
                history.len(),
                want.len(),
                Value::Array(history),
                Value::Array(want)
            ));
        }
        for (n, (g, w)) in history.iter().zip(&want).enumerate() {
            // Held to the fields the file states of this kind of line.
            let mut g = g.clone();
            if !g["loanToken"].is_null() {
                g["loanToken"] = json!(run.named(num(&g["loanToken"]) as u32));
            }
            g.as_object_mut()
                .unwrap()
                .retain(|k, _| w.get(k.as_str()).is_some());
            if &g != w && !same(w, &g) {
                return Err(format!(
                    "margin reads: {name}'s line {n} is {g}, the vector's step says {w}"
                ));
            }
            said += 1;
            unheld += w.get("interest").is_none() as u32;
        }
    }
    println!(
        "stage 2 vector: margin reads held to the file: {} debt rows, {owing} positions, {orders} orders' modes, {said} lines, {covers} tape rows",
        debts.len()
    );
    if unheld > 0 {
        println!("stage 2 vector: {unheld} of the lines are of a step that settles its sender for a cover and pays back: their `interest` is not in the file (held by a test of its own)");
    }
    if stale > 0 {
        println!("stage 2 vector: {stale} of the positions are of accounts a later cover may have left behind: the read says them brought to date, which no event of the file states: held to the model's own read (`reads`), not to the file");
    }
    Ok(())
}

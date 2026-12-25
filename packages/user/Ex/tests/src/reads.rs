//! MARGIN'S FORCED COVERS: WHAT IS READ BACK, HELD TO THE MODEL'S OWN READS.
//!
//! No event of a vector file states a position a cover has left behind,
//! a forced-cover price, or what the pool can pay: the model answers them
//! by reads of its own (`Model::position`, `Model::cover_line`,
//! `Model::payable`). So a margin vector's steps are played through THE
//! MODEL in this process beside the chain ([`Replay`]): the same steps in
//! the same blocks, by the writer's own functions
//! (`ex_model::vector::{setup, action}`, `Model::step`). Where a block
//! begins, and once more when the play is over, what the query service
//! answers is held to what the model answers of the state the last block
//! left, at the open block's time:
//!
//! - `me.margin`: a row for each position the model has of the account
//!   and no other, each the model's `position`: the row brought to date,
//!   with `keeps owes answers covers seq time repaid charge`. `ratio` is
//!   the figure of the model's step the position stands in ("0": none is
//!   written, or its group was covered whole).
//! - `me.coverLine(market)`: the model's `cover_line` at that time, for
//!   each market; none where the model answers none.
//! - `public.payable(market, token)`: the model's `payable`, both tokens.
//! - `public.trades(market, last: 100)`: the model's `trades`, row for row:
//!   a trade's rows and a forced cover's (`cover` true), newest first.
//! - when the play is over, what a cover does NOT feed (`fed`): the last
//!   price, the candles of a minute and the pool's points.
//!
//! - `me.coverLineAfter(market, action)`, asked of its sender BEFORE THE
//!   FIRST STEP OF A BLOCK that is a take, a limit order, a move or a
//!   cancel: it says the refusal the step then gets, in the same words; or
//!   the line the model's `cover_line_after` says. And where the step is
//!   the only one of its block and is done, THE LINE READ ONCE THE ACTION
//!   IS REALLY DONE: `me.coverLine` asked when the block is over. A node
//!   answers a read one second after its newest block, so that answer is
//!   one second on from the action, and a second's interest moves a line
//!   by some atoms: it is held to the model's `cover_line` of the state
//!   the step left, at that second; and the line that was said before
//!   the action is held to the same read of the same state at the
//!   action's own second. IN A PLAY NAMED `line-after-...` a second's
//!   interest moves no line (its rate is one part in a million a year),
//!   and there the chain's two answers are held to each other, with no
//!   model between: what the read said before the action is, figure for
//!   figure, what `me.coverLine` says once it is done; and the play must
//!   show that of every kind of action. THE READ KNOWS ONE KIND FOR A MOVE
//!   OUT OF THE MARGIN ROW (`FROM_MARGIN`): it is asked so before a move
//!   back to the spot row and before a withdrawal to the wallet, and the
//!   play must show it right for both. (Not asked where the model says its sender has no
//!   position before the action and no line after it; nor where an
//!   argument is a number a query's text cannot carry.)
//!
//! WHEN. An account is asked where the model's position of it in any
//! market is not what it was when it was last asked: so every state a
//! cover leaves it in is read before its hand-over, and its line with it.
//! A token's `payable` is asked where what the collection would bring the
//! pool's row is not what it was. A market's tape is asked where its newest
//! row is not what it was. Everybody, every token and every tape, when the
//! play is over.
//!
//! THE MODEL'S PEOPLE play on the chain under the names
//! `stage2::in_model_order` gave them; its tokens are the chain's by the
//! driver's list; a `seq` is the vector's by the place of its block; a
//! time is the vector's plus the day the play began at.

use super::bench::{acct, EX};
use super::driver::{num, same, Run};
use super::stage2::{seq_as_written, Places};
use ex_model::margin::Now;
use ex_model::Model;
use psibase::AccountNumber;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

type R<T> = Result<T, String>;

const ROW: &str =
    "market token units step principal cost ratio keeps owes answers covers seq time repaid charge";
const LINE: &str = "token at { base quote } inADay { base quote } dueAt";

/// The model played beside the chain, and what was last held of each read.
pub(super) struct Replay {
    m: Model,
    /// The writer's own count of blocks: one for each time of the steps.
    block: u32,
    block_time: Option<u32>,
    /// A person of the vector and the account that plays him.
    people: Vec<(String, AccountNumber)>,
    /// A person's session with `ex`, kept for the play.
    sessions: BTreeMap<u64, String>,
    /// (person, market): the model's position when the person was last asked.
    positions: BTreeMap<(String, u32), Option<Now>>,
    /// (market, token): what the collection of one action, and of
    /// everybody, would bring the pool's row, when it was last asked.
    brings: BTreeMap<(u32, u32), (i128, i128)>,
    /// What was held: positions, of them behind a cover, of them covered
    /// whole, lines, `payable` answers, of them with somebody behind.
    held: [usize; 6],
    /// The newest row of each market's tape when it was last asked; and
    /// what was held of the tape: rows, of them rows of forced covers.
    taped: BTreeMap<u32, Option<u64>>,
    tape: [usize; 2],
    /// The times of the play's blocks, as the vector counts them (one for
    /// each time of the steps); and what was held of what a cover does not
    /// feed: candles of a minute, pool points.
    blocks: BTreeSet<u32>,
    fed: [usize; 2],
    /// `coverLineAfter`, by kind of action ([`ACTIONS`]): asked; refused
    /// as the action then was; a line said, and read again after the
    /// action really done; answered "would collect only", as the action
    /// then was (collected, not done).
    after: [[usize; 4]; 5],
    /// The play is one in which a second's interest moves no line (its
    /// name begins `line-after-`): the chain's two answers are held to
    /// each other; and how often they were, by kind of action.
    direct: bool,
    shown: [usize; 5],
}

/// The kinds of action the line is asked for, as the test counts them. The
/// read knows ONE kind for a move out of the margin row (`FROM_MARGIN`),
/// and there is one such action: the move back to the spot row (from there
/// the person's own transfer takes funds to the wallet, and that moves no
/// line).
const ACTIONS: [&str; 5] = [
    "take",
    "resting order",
    "move into the margin row",
    "move back to the spot row",
    "cancel",
];

/// What `coverLineAfter` answered before a step, kept until its block is
/// over.
pub(super) struct Asked {
    who: AccountNumber,
    name: String,
    market: u32,
    kind: usize,
    /// The answer's `line`, as the query gave it; and as the vector counts
    /// tokens and time.
    raw: Value,
    line: Value,
    /// (In a play where the chain's two answers are held to each other:)
    /// what the model's read has against the answer, kept until they are.
    wrong: Option<String>,
}

/// A line the model reads, as the query writes one.
fn line_of(l: Option<ex_model::cover::CoverLine>) -> Value {
    match l {
        Some(l) => json!({
            "token": l.token,
            "at": { "base": l.at.base, "quote": l.at.quote },
            "inADay": { "base": l.in_a_day.base, "quote": l.in_a_day.quote },
            "dueAt": l.due_at,
        }),
        None => Value::Null,
    }
}

fn first_error(answer: &Value) -> Option<String> {
    let errors = answer.get("errors")?.as_array()?;
    let first = errors.first()?;
    Some(
        first["message"]
            .as_str()
            .unwrap_or("an error without a message")
            .to_string(),
    )
}

impl Replay {
    /// The model before the vector's first step. `names`: who plays as
    /// whom (`stage2::in_model_order`); nobody listed plays as himself.
    pub(super) fn new(vector: &Value, names: &[(String, String)]) -> R<Replay> {
        let m = ex_model::vector::setup(vector).map_err(|e| format!("the model's setup: {e}"))?;
        let people = vector["accounts"]
            .as_array()
            .map_or(&[][..], |a| a.as_slice())
            .iter()
            .filter_map(|a| a.as_str())
            .map(|name| {
                let chain = names.iter().find(|n| n.0 == name).map_or(name, |n| &n.1);
                (name.to_string(), acct(chain))
            })
            .collect();
        Ok(Replay {
            m,
            block: 0,
            block_time: None,
            people,
            sessions: BTreeMap::new(),
            positions: BTreeMap::new(),
            brings: BTreeMap::new(),
            held: [0; 6],
            taped: BTreeMap::new(),
            tape: [0; 2],
            blocks: BTreeSet::new(),
            fed: [0; 2],
            after: [[0; 4]; 5],
            direct: vector["name"]
                .as_str()
                .is_some_and(|name| name.starts_with("line-after-")),
            shown: [0; 5],
        })
    }

    /// One step of the vector AS IT IS WRITTEN (the model's own names),
    /// played through the model as the writer plays it. The model must
    /// refuse exactly where the file states a refusal.
    pub(super) fn step(&mut self, step: &Value) -> R<()> {
        let time = num(&step["time"]) as u32;
        if self.block_time != Some(time) {
            self.block += 1;
            self.block_time = Some(time);
            self.blocks.insert(time);
        }
        self.m.at_block(self.block);
        let sender = step["sender"].as_str().unwrap_or("");
        let action = ex_model::vector::action(step["action"].as_str().unwrap_or(""), &step["args"])
            .map_err(|e| format!("the model beside the chain: {e}"))?;
        let stated = step["expect"]["refused"].as_str();
        match (self.m.step(time, sender, &action), stated) {
            (Ok((next, _)), None) => self.m = next,
            (Err(_), Some(_)) => {}
            (Ok(_), Some(want)) => {
                return Err(format!(
                    "the model beside the chain succeeded, the file states the refusal `{want}`"
                ))
            }
            (Err(got), None) => {
                return Err(format!(
                    "the model beside the chain refused `{got}`, the file states none"
                ))
            }
        }
        Ok(())
    }

    /// A query as `who`, in the session kept for him; a session the chain
    /// no longer takes is made anew, once.
    fn asked(&mut self, run: &Run, who: AccountNumber, query: &str) -> R<Value> {
        for again in [false, true] {
            if again || !self.sessions.contains_key(&who.value) {
                let session = run
                    .b
                    .chain
                    .login(who, EX)
                    .map_err(|e| format!("login of {who}: {e}"))?;
                self.sessions.insert(who.value, session);
            }
            let answer: Result<Value, _> =
                run.b
                    .chain
                    .graphql_auth(EX, query, &self.sessions[&who.value]);
            match answer {
                Err(_) if !again => continue,
                Err(e) => return Err(e.to_string()),
                Ok(answer) => match first_error(&answer) {
                    Some(why) if !again && why.starts_with("permission denied") => continue,
                    Some(why) => return Err(why),
                    None => return Ok(answer["data"].clone()),
                },
            }
        }
        Err(format!("no session of {who}"))
    }

    /// WHAT THE LAST BLOCK LEFT, read now (`time`: the open block's, as
    /// the vector counts it) and held to the model's reads. `all`:
    /// everybody and every token; else those whose answer has changed.
    pub(super) fn check(
        &mut self,
        run: &Run,
        day: u32,
        time: u32,
        places: &Places,
        all: bool,
    ) -> R<()> {
        let markets: Vec<(u32, u32, u32)> = self
            .m
            .markets
            .iter()
            .map(|(id, m)| (*id, m.base, m.quote))
            .collect();
        if markets.is_empty() {
            return Ok(());
        }
        let back = |t: &mut Value| {
            let at = num(t);
            if at >= day as u64 {
                *t = json!(at - day as u64);
            }
        };
        // ---- me.margin and me.coverLine
        for n in 0..self.people.len() {
            let (name, who) = self.people[n].clone();
            let now: Vec<(u32, Option<Now>)> = markets
                .iter()
                .map(|(id, ..)| (*id, self.m.position(&name, *id)))
                .collect();
            let was = |id: &u32| self.positions.get(&(name.clone(), *id)).cloned().flatten();
            if !all && now.iter().all(|(id, p)| was(id) == *p) {
                continue;
            }
            let lines: String = markets
                .iter()
                .map(|(id, ..)| format!(" l{id}: coverLine(market: {id}) {{ {LINE} }}"))
                .collect();
            let query = format!(
                "{{ me(user: \"{who}\") {{ margin(first: 100) {{ edges {{ node {{ {ROW} }} }} pageInfo {{ hasNextPage }} }}{lines} }} }}"
            );
            let got = self
                .asked(run, who, &query)
                .map_err(|e| format!("the reads of {name}: {e}"))?["me"]
                .clone();
            // The positions: the model's, by market.
            let mut rows: Vec<Value> = got["margin"]["edges"]
                .as_array()
                .ok_or("the reads: no `margin`")?
                .iter()
                .map(|e| e["node"].clone())
                .collect();
            for row in rows.iter_mut() {
                row["token"] = json!(run.named(num(&row["token"]) as u32));
                row["seq"] = seq_as_written(num(&row["seq"]), places);
                back(&mut row["time"]);
            }
            let book = &self.m.s2.margin;
            let want: Vec<Value> = now
                .iter()
                .filter_map(|(id, p)| p.as_ref().map(|p| (id, p)))
                .map(|(id, p)| {
                    let stands = book.positions.get(&(name.clone(), *id));
                    let ratio = stands
                        .and_then(|row| book.group(*id, row))
                        .map_or("0".to_string(), |step| step.ratio.to_string());
                    json!({
                        "market": id, "token": p.token, "units": p.units.to_string(), "step": p.step,
                        "principal": p.principal, "cost": p.cost, "ratio": ratio,
                        "keeps": p.keeps, "owes": p.owes, "answers": p.answers.to_string(),
                        "covers": p.covers, "seq": p.seq.to_string(), "time": p.time,
                        "repaid": p.repaid, "charge": p.charge,
                    })
                })
                .collect();
            if rows.len() != want.len()
                || rows.iter().zip(&want).any(|(g, w)| !same(w, g))
                || got["margin"]["pageInfo"]["hasNextPage"] != false
            {
                return Err(format!(
                    "the reads: {name} is answered the positions {}, the model's own read says {}",
                    Value::Array(rows),
                    Value::Array(want)
                ));
            }
            self.held[0] += want.len();
            self.held[1] += now
                .iter()
                .flat_map(|(_, p)| p)
                .filter(|p| p.covers > 0)
                .count();
            self.held[2] += now
                .iter()
                .flat_map(|(_, p)| p)
                .filter(|p| p.units == 0)
                .count();
            // The forced-cover line of each market.
            for (id, ..) in &markets {
                let mut line = got[format!("l{id}")].clone();
                if !line.is_null() {
                    line["token"] = json!(run.named(num(&line["token"]) as u32));
                    back(&mut line["dueAt"]);
                }
                let want = match self.m.cover_line(&name, *id, time) {
                    Some(l) => json!({
                        "token": l.token,
                        "at": { "base": l.at.base, "quote": l.at.quote },
                        "inADay": { "base": l.in_a_day.base, "quote": l.in_a_day.quote },
                        "dueAt": l.due_at,
                    }),
                    None => Value::Null,
                };
                if !same(&want, &line) {
                    return Err(format!(
                        "the reads: {name}'s forced-cover line in market {id} is answered {line}, the model's own read says {want} (at {time})"
                    ));
                }
                self.held[3] += !want.is_null() as usize;
            }
            for (id, p) in now {
                self.positions.insert((name.clone(), id), p);
            }
        }
        // ---- public.payable
        for (id, base, quote) in &markets {
            for token in [base, quote] {
                let want = self.m.payable(*id, *token);
                let brings = (
                    want.now as i128 - want.holds as i128,
                    want.once_all as i128 - want.holds as i128,
                );
                let was = self.brings.get(&(*id, *token)).copied().unwrap_or((0, 0));
                if !all && was == brings {
                    continue;
                }
                let query = format!(
                    "{{ public {{ payable(market: {id}, token: {}) {{ holds now onceAll }} }} }}",
                    run.token(*token as u64)
                );
                let got = super::queries::ask(&run.b.chain, None, &query)
                    .map_err(|e| format!("the reads: payable: {e}"))?["public"]["payable"]
                    .clone();
                let want =
                    json!({ "holds": want.holds, "now": want.now, "onceAll": want.once_all });
                if !same(&want, &got) {
                    return Err(format!(
                        "the reads: what the pool's row of market {id} can pay of token {token} is answered {got}, the model's own read says {want}"
                    ));
                }
                self.brings.insert((*id, *token), brings);
                self.held[4] += 1;
                self.held[5] += (brings != (0, 0)) as usize;
            }
        }
        // ---- public.trades: the tape, a forced cover's rows among the trades'
        for (id, ..) in &markets {
            let want = self.m.trades(*id, Some(100), None);
            let newest = want.first().map(|r| r.seq);
            if !all && self.taped.get(id).copied().flatten() == newest {
                continue;
            }
            let query = format!(
                "{{ public {{ trades(market: {id}, last: 100) {{ seq side base quote px {{ m x }} time cover }} }} }}"
            );
            let mut got: Vec<Value> = super::queries::ask(&run.b.chain, None, &query)
                .map_err(|e| format!("the reads: the tape: {e}"))?["public"]["trades"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            for row in got.iter_mut() {
                row["seq"] = seq_as_written(num(&row["seq"]), places);
                back(&mut row["time"]);
            }
            let want: Vec<Value> = want
                .iter()
                .map(|r| {
                    json!({
                        "seq": r.seq.to_string(), "side": if r.side == 0 { "BUY" } else { "SELL" },
                        "base": r.base, "quote": r.quote, "px": { "m": r.px.m, "x": r.px.x },
                        "time": r.time, "cover": r.cover,
                    })
                })
                .collect();
            if got.len() != want.len() || got.iter().zip(&want).any(|(g, w)| !same(w, g)) {
                return Err(format!(
                    "the reads: the tape of market {id} is answered {}, the model's own read says {}",
                    Value::Array(got),
                    Value::Array(want)
                ));
            }
            self.taped.insert(*id, newest);
            self.tape[0] += want.len();
            self.tape[1] += want.iter().filter(|r| r["cover"] == true).count();
            if all {
                // Every record the exchange handed over was indexed: none
                // was lost to its limit of gas.
                let said = super::queries::ask(
                    &run.b.chain,
                    None,
                    &format!("{{ public {{ indexed(market: {id}) {{ handed done }} }} }}"),
                )
                .map_err(|e| format!("the reads: indexed: {e}"))?["public"]["indexed"]
                    .clone();
                if said["handed"].is_null() || said["handed"] != said["done"] {
                    return Err(format!(
                        "the reads: the index service has not every record the exchange handed it of market {id}: {said}"
                    ));
                }
                self.fed(run, day, *id)?;
            }
        }
        if all {
            // A market that is not there has nothing to pay from.
            let none = super::queries::ask(
                &run.b.chain,
                None,
                "{ public { payable(market: 4000000000, token: 1) { holds } } }",
            )
            .map_err(|e| format!("the reads: payable of no market: {e}"))?;
            if !none["public"]["payable"].is_null() {
                return Err(format!(
                    "the reads: a market that is not there is answered {}",
                    none["public"]["payable"]
                ));
            }
        }
        Ok(())
    }

    /// BEFORE THE FIRST STEP OF A BLOCK (`step`: as the vector writes it;
    /// `time`: the block's): what `me.coverLineAfter` answers the step's
    /// sender of the step's own action, held to the model's
    /// `cover_line_after`: the same refusal, or the same line. Answers
    /// what was said where a line was, for [`Replay::line_then`].
    pub(super) fn line_after(
        &mut self,
        run: &Run,
        day: u32,
        time: u32,
        step: &Value,
        who: AccountNumber,
    ) -> R<Option<Asked>> {
        let name = step["sender"].as_str().unwrap_or("").to_string();
        let (action, args) = (step["action"].as_str().unwrap_or(""), &step["args"]);
        // A query's text carries a whole number up to 2^63 - 1.
        let fits = |v: &Value| num(v) <= i64::MAX as u64;
        let price = |r: &Value| {
            (fits(&r["quote"]) && fits(&r["base"])).then(|| {
                format!(
                    "{{ quote: {}, base: {} }}",
                    num(&r["quote"]),
                    num(&r["base"])
                )
            })
        };
        let mode = |v: &Value| if num(v) == 1 { "MARGIN" } else { "SPOT" };
        let side = |v: &Value| if num(v) == 0 { "BUY" } else { "SELL" };
        let (kind, market, text) = match action {
            "take" => {
                // ("Any price" is written 2^64 - 1 to 1 or 1 to 2^64 - 1:
                // asked as 2^63 - 1, which no trade of a vector comes near
                // either; the quote of a take is asked so too.)
                let w = &args["worstPrice"];
                let any = match (num(&w["quote"]), num(&w["base"])) {
                    (u64::MAX, 1) => Some(format!("{{ quote: {}, base: 1 }}", i64::MAX)),
                    (1, u64::MAX) => Some(format!("{{ quote: 1, base: {} }}", i64::MAX)),
                    _ => price(w),
                };
                let Some(worst) = any else {
                    return Ok(None);
                };
                if num(&args["mode"]) > 1 || num(&args["side"]) > 1 {
                    return Ok(None);
                }
                let text = format!(
                    "take: {{ mode: {}, side: {}, amount: {}, worstPrice: {worst}, atLeast: {} }}",
                    mode(&args["mode"]),
                    side(&args["side"]),
                    num(&args["amount"]),
                    num(&args["atLeast"])
                );
                (0, num(&args["market"]) as u32, text)
            }
            "placeLimit" => {
                let o = &args["order"];
                let Some(limit) = price(&o["limit"]) else {
                    return Ok(None);
                };
                if num(&o["mode"]) > 1 || num(&o["side"]) > 1 || num(&o["kind"]) > 1 {
                    return Ok(None);
                }
                let text = format!(
                    "place: {{ mode: {}, side: {}, amount: {}, limit: {limit}, kind: {} }}",
                    mode(&o["mode"]),
                    side(&o["side"]),
                    num(&o["amount"]),
                    if num(&o["kind"]) == 1 {
                        "POST_ONLY"
                    } else {
                        "STANDARD"
                    }
                );
                (1, num(&o["market"]) as u32, text)
            }
            "toMargin" | "toSpot" => {
                // (The read knows two kinds: into the margin row, and out
                // of it.)
                let (kind, which) = match action {
                    "toMargin" => (2, "TO_MARGIN"),
                    _ => (3, "FROM_MARGIN"),
                };
                let text = format!(
                    "move: {{ kind: {which}, token: {}, amount: {} }}",
                    run.token(num(&args["token"])),
                    num(&args["amount"])
                );
                (kind, num(&args["market"]) as u32, text)
            }
            "cancel" => {
                let order = num(&args["order"]);
                // The line is asked in the order's own market.
                let Some(o) = self.m.orders.get(&order) else {
                    return Ok(None);
                };
                (4, o.market, format!("cancel: {{ order: {order} }}"))
            }
            _ => return Ok(None),
        };
        if [&args["amount"], &args["order"]["amount"], &args["atLeast"]]
            .iter()
            .any(|v| !v.is_null() && !fits(v))
        {
            return Ok(None);
        }
        let acted = ex_model::vector::action(action, args)
            .map_err(|e| format!("the model beside the chain: {e}"))?;
        use ex_model::cover::LineAfter;
        let want = self.m.cover_line_after(time, &name, market, &acted);
        if matches!(want, Ok(LineAfter::Line(None))) && self.m.position(&name, market).is_none() {
            return Ok(None);
        }
        let query = format!(
            "{{ me(user: \"{who}\") {{ coverLineAfter(market: {market}, action: {{ {text} }}) {{ refused collects line {{ {LINE} }} }} }} }}"
        );
        let got = self
            .asked(run, who, &query)
            .map_err(|e| format!("the line after the action: {e}"))?["me"]["coverLineAfter"]
            .clone();
        self.after[kind][0] += 1;
        let raw = got["line"].clone();
        let mut line = raw.clone();
        if !line.is_null() {
            line["token"] = json!(run.named(num(&line["token"]) as u32));
            let at = num(&line["dueAt"]);
            if at >= day as u64 {
                line["dueAt"] = json!(at - day as u64);
            }
        }
        match want {
            Err(refusal) => {
                if got["refused"] != json!(refusal) || !line.is_null() || !got["collects"].is_null()
                {
                    return Err(format!(
                        "the line after the action: {name} is answered {got}, the model's own read says the refusal `{refusal}`"
                    ));
                }
                self.after[kind][1] += 1;
                Ok(None)
            }
            // WOULD COLLECT ONLY: how many, no refusal, and NO LINE (none is
            // the line after what was asked).
            Ok(LineAfter::Collects(n)) => {
                if got["collects"] != json!(n) || !got["refused"].is_null() || !line.is_null() {
                    return Err(format!(
                        "the line after the action: {name} is answered {got}, the model's own read says it would collect only, for {n}"
                    ));
                }
                self.after[kind][3] += 1;
                Ok(None)
            }
            Ok(LineAfter::Line(l)) => {
                let want = line_of(l);
                let refused = !got["refused"].is_null() || !got["collects"].is_null();
                let wrong = (refused || !same(&want, &line)).then(|| {
                    format!(
                        "the line after the action: {name} is answered {got}, the model's own read says the line {want} (at {time})"
                    )
                });
                // (Where the chain's two answers are held to each other,
                // that comes first: `line_then`.)
                match wrong {
                    Some(wrong) if !self.direct => Err(wrong),
                    wrong => Ok(Some(Asked {
                        who,
                        name,
                        market,
                        kind,
                        raw,
                        line,
                        wrong,
                    })),
                }
            }
        }
    }

    /// THE ACTION IS REALLY DONE (the one step of the block of `time`, the
    /// model beside the chain stepped with it) and its block is over.
    /// - The line `coverLineAfter` said before it is the line of the state
    ///   the action left, at the action's own second: the model's
    ///   `cover_line` of that state at `time`, figure for figure.
    /// - The line its sender reads of the chain now is that state's line
    ///   too. A read is answered one second after the newest block, and a
    ///   second's interest moves a line: it is the model's `cover_line` of
    ///   the same state at `time + 1`.
    ///
    /// WHERE A SECOND MOVES NO LINE (a play named for it, [`Replay::direct`])
    /// the chain's two answers are held to each other first, with no model
    /// between: WHAT THE FORM SAID IS WHAT HE THEN HAS.
    pub(super) fn line_then(&mut self, run: &Run, day: u32, time: u32, asked: &Asked) -> R<()> {
        let query = format!(
            "{{ me(user: \"{}\") {{ coverLine(market: {}) {{ {LINE} }} }} }}",
            asked.who, asked.market
        );
        let mut now = self
            .asked(run, asked.who, &query)
            .map_err(|e| format!("the line after the action, read again: {e}"))?["me"]["coverLine"]
            .clone();
        if self.direct {
            if now.is_null() || now != asked.raw {
                return Err(format!(
                    "the line after the action: {} was told {} before the action and has {now} once it is done: in this play a second's interest moves no line, and the two are to be the same figures",
                    asked.name, asked.raw
                ));
            }
            self.shown[asked.kind] += 1;
        }
        if let Some(wrong) = &asked.wrong {
            return Err(wrong.clone());
        }
        let left = line_of(self.m.cover_line(&asked.name, asked.market, time));
        if !same(&left, &asked.line) {
            return Err(format!(
                "the line after the action: {} was told {} before the action; the state the action left has the line {left} (at {time})",
                asked.name, asked.line
            ));
        }
        if !now.is_null() {
            now["token"] = json!(run.named(num(&now["token"]) as u32));
            let at = num(&now["dueAt"]);
            if at >= day as u64 {
                now["dueAt"] = json!(at - day as u64);
            }
        }
        let next = line_of(self.m.cover_line(&asked.name, asked.market, time + 1));
        if !same(&next, &now) {
            return Err(format!(
                "the line after the action: {} was told {} before the action; a second after it is done the chain reads {now}, and the model's own read of the state it left says {next} (at {})",
                asked.name,
                asked.line,
                time + 1
            ));
        }
        self.after[asked.kind][2] += !now.is_null() as usize;
        Ok(())
    }

    /// A line that was said before a step whose block is not read again
    /// (the step was refused, or is not the only one of its block): what
    /// the model's read had against it is said now; and a play in which
    /// the chain's two answers are held to each other has no such step.
    pub(super) fn unread(&self, asked: Asked) -> R<()> {
        match asked.wrong {
            Some(wrong) => Err(wrong),
            None if self.direct => Err(format!(
                "the line after the action: {} was told a line before a step that is refused or not the only one of its block, in a play that holds what is told to what he then has",
                asked.name
            )),
            None => Ok(()),
        }
    }

    /// A play in which the chain's two answers are held to each other
    /// shows that of every kind of action.
    pub(super) fn shown(&self) -> R<()> {
        match (0..ACTIONS.len()).find(|k| self.direct && self.shown[*k] == 0) {
            Some(k) => Err(format!(
                "the line after the action: this play holds what is told before an action to what he then has, and has no {} it did so for",
                ACTIONS[k]
            )),
            None => Ok(()),
        }
    }

    /// NOTHING ELSE IS FED BY A COVER (the model's tape says so of the last
    /// price, the candles and the pool's points). Asked when the play is
    /// over, of market `id`:
    /// - the last price is the newest TRADE's of the model's tape;
    /// - where the model's ring still has every row the market ever had,
    ///   the candles of a minute are its trades, a cover's rows left out,
    ///   put together by the minute;
    /// - every pool point of a minute stands at a minute in which the play
    ///   made a block (a cover's own second lies in the quiet time before).
    fn fed(&mut self, run: &Run, day: u32, id: u32) -> R<()> {
        let mut ring = self.m.trades(id, Some(100), None);
        while let Some(oldest) = ring.last().filter(|_| ring.len() % 100 == 0) {
            let more = self.m.trades(id, Some(100), Some(oldest.seq));
            if more.is_empty() {
                break;
            }
            ring.extend(more);
        }
        let whole = ring.len() < ex_model::tape::TAPE;
        // The trades, the oldest first.
        let trades: Vec<&ex_model::tape::Row> = ring.iter().rev().filter(|r| !r.cover).collect();
        let said = super::queries::ask(
            &run.b.chain,
            None,
            &format!(
                "{{ public {{ market(id: {id}) {{ last {{ m x }} }} candles(market: {id}, interval: M1, last: 500) {{ start open {{ m x }} high {{ m x }} low {{ m x }} close {{ m x }} base quote trades }} poolPoints(market: {id}, interval: M1, last: 500) {{ start }} }} }}"
            ),
        )
        .map_err(|e| format!("the reads: the candles: {e}"))?["public"]
            .clone();
        let px = |r: &ex_model::tape::Row| json!({ "m": r.px.m, "x": r.px.x });
        let last = &said["market"]["last"];
        let right = match trades.last() {
            Some(newest) => same(&px(newest), last),
            None => !whole || last.is_null(),
        };
        if !right {
            return Err(format!(
                "the reads: the last price of market {id} is answered {last}, the newest trade of the model's tape is {:?}",
                trades.last()
            ));
        }
        if whole {
            let mut by_minute: BTreeMap<u32, Vec<&ex_model::tape::Row>> = BTreeMap::new();
            for r in &trades {
                let at = r.time + day;
                by_minute.entry(at - at % 60).or_default().push(r);
            }
            let want: Vec<Value> = by_minute
                .iter()
                .rev()
                .take(500)
                .map(|(start, rows)| {
                    let by_price = |r: &&&ex_model::tape::Row| (r.px.x, r.px.m);
                    json!({
                        "start": start,
                        "open": px(rows[0]),
                        "high": px(rows.iter().max_by_key(by_price).unwrap()),
                        "low": px(rows.iter().min_by_key(by_price).unwrap()),
                        "close": px(rows[rows.len() - 1]),
                        "base": rows.iter().map(|r| r.base).sum::<u64>(),
                        "quote": rows.iter().map(|r| r.quote).sum::<u64>(),
                        "trades": rows.len(),
                    })
                })
                .collect();
            let got = said["candles"].as_array().cloned().unwrap_or_default();
            if got.len() != want.len() || got.iter().zip(&want).any(|(g, w)| !same(w, g)) {
                return Err(format!(
                    "the reads: the candles of a minute of market {id} are answered {}, the trades of the model's tape make {}",
                    Value::Array(got),
                    Value::Array(want)
                ));
            }
            self.fed[0] += want.len();
        }
        let minutes: BTreeSet<u32> = self
            .blocks
            .iter()
            .map(|t| (day + t) - (day + t) % 60)
            .collect();
        for point in said["poolPoints"].as_array().into_iter().flatten() {
            let start = num(&point["start"]) as u32;
            if !minutes.contains(&start) {
                return Err(format!(
                    "the reads: market {id} has a pool point at {start}, a minute in which the play made no block"
                ));
            }
            self.fed[1] += 1;
        }
        Ok(())
    }

    /// What was held, for the test's own line.
    pub(super) fn said(&self) -> String {
        let (h, a) = (self.held, self.after);
        format!(
            "the reads held to the model's own: {} positions ({} behind a cover, {} covered whole), {} forced-cover lines, {} answers of what the pool can pay ({} with somebody behind), {} rows of the tape ({} of forced covers), {} candles of a minute and {} pool points with no cover in them; the line after an action (asked, refused, read again after the action, would collect only): take {:?}, place {:?}, move in {:?}, move out to spot {:?}, cancel {:?}; the chain's two answers the same figures {:?}",
            h[0], h[1], h[2], h[3], h[4], h[5], self.tape[0], self.tape[1], self.fed[0], self.fed[1], a[0], a[1], a[2], a[3], a[4], self.shown
        )
    }
}

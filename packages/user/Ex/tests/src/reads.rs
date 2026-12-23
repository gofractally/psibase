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
//!
//! WHEN. An account is asked where the model's position of it in any
//! market is not what it was when it was last asked: so every state a
//! cover leaves it in is read before its hand-over, and its line with it.
//! A token's `payable` is asked where what the collection would bring the
//! pool's row is not what it was. Everybody, and every token, when the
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
use std::collections::BTreeMap;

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

    /// What was held, for the test's own line.
    pub(super) fn said(&self) -> String {
        let h = self.held;
        format!(
            "the reads held to the model's own: {} positions ({} behind a cover, {} covered whole), {} forced-cover lines, {} answers of what the pool can pay ({} with somebody behind)",
            h[0], h[1], h[2], h[3], h[4], h[5]
        )
    }
}

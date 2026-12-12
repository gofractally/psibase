//! Actions as one line of text each, so that a failing sequence can be
//! printed, kept and replayed (`cargo run --bin replay -- <file>`).
use crate::model::{Action, BASE, QUOTE};
use std::fmt;
use std::str::FromStr;

fn t(i: usize) -> &'static str {
    if i == BASE {
        "base"
    } else {
        "quote"
    }
}
impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Action::NewBlock { dt } => write!(f, "block {dt}"),
            Action::Poke { acct } => write!(f, "poke {acct}"),
            Action::Trade { acct, sell, amount, min_out } => write!(f, "trade {acct} {} {amount} {min_out}", t(sell)),
            Action::Post { acct, hold, tick, amount } => write!(f, "post {acct} {} {tick} {amount}", t(hold)),
            Action::Cancel { acct, hold, tick } => write!(f, "cancel {acct} {} {tick}", t(hold)),
            Action::Borrow { acct, debt, amount, level } => write!(f, "borrow {acct} {} {amount} {level}", t(debt)),
            Action::Repay { acct, debt, ppm } => write!(f, "repay {acct} {} {ppm}", t(debt)),
            Action::SetLevel { acct, debt, level } => write!(f, "level {acct} {} {level}", t(debt)),
            Action::AddEquity { acct, shares } => write!(f, "equity {acct} {shares}"),
            Action::RequestRedeem { acct, shares } => write!(f, "redeem {acct} {shares}"),
            Action::CancelRedeem { acct } => write!(f, "unredeem {acct}"),
            Action::TransferShares { acct, to, shares } => write!(f, "shares {acct} {to} {shares}"),
            Action::ClaimInterest { acct, token } => write!(f, "claim {acct} {}", t(token)),
            Action::ClaimRedeemed { acct } => write!(f, "claimredeemed {acct}"),
            Action::PostLend { acct, hold, tick, amount } => write!(f, "postlend {acct} {} {tick} {amount}", t(hold)),
            Action::Move { acct, hold, from, to } => write!(f, "move {acct} {} {from} {to}", t(hold)),
        }
    }
}
impl FromStr for Action {
    type Err = String;
    fn from_str(s: &str) -> Result<Action, String> {
        let w: Vec<&str> = s.split_whitespace().collect();
        let bad = || format!("cannot read action: {s}");
        let n = |i: usize| -> Result<u64, String> { w.get(i).and_then(|x| x.parse().ok()).ok_or_else(bad) };
        let s32 = |i: usize| -> Result<i32, String> { w.get(i).and_then(|x| x.parse().ok()).ok_or_else(bad) };
        let token = |i: usize| -> Result<usize, String> {
            match w.get(i).copied() {
                Some("base") => Ok(BASE),
                Some("quote") => Ok(QUOTE),
                _ => Err(bad()),
            }
        };
        let a = |i: usize| n(i).map(|v| v as usize);
        Ok(match *w.first().ok_or_else(bad)? {
            "block" => Action::NewBlock { dt: n(1)? },
            "poke" => Action::Poke { acct: a(1)? },
            "trade" => Action::Trade { acct: a(1)?, sell: token(2)?, amount: n(3)?, min_out: n(4)? },
            "post" => Action::Post { acct: a(1)?, hold: token(2)?, tick: s32(3)?, amount: n(4)? },
            "cancel" => Action::Cancel { acct: a(1)?, hold: token(2)?, tick: s32(3)? },
            "borrow" => Action::Borrow { acct: a(1)?, debt: token(2)?, amount: n(3)?, level: s32(4)? },
            "repay" => Action::Repay { acct: a(1)?, debt: token(2)?, ppm: n(3)? as u32 },
            "level" => Action::SetLevel { acct: a(1)?, debt: token(2)?, level: s32(3)? },
            "equity" => Action::AddEquity { acct: a(1)?, shares: n(2)? },
            "redeem" => Action::RequestRedeem { acct: a(1)?, shares: n(2)? },
            "unredeem" => Action::CancelRedeem { acct: a(1)? },
            "shares" => Action::TransferShares { acct: a(1)?, to: a(2)?, shares: n(3)? },
            "claim" => Action::ClaimInterest { acct: a(1)?, token: token(2)? },
            "claimredeemed" => Action::ClaimRedeemed { acct: a(1)? },
            "postlend" => Action::PostLend { acct: a(1)?, hold: token(2)?, tick: s32(3)?, amount: n(4)? },
            "move" => Action::Move { acct: a(1)?, hold: token(2)?, from: s32(3)?, to: s32(4)? },
            _ => return Err(bad()),
        })
    }
}
/// Read a list of actions: one a line, `#` starts a comment.
pub fn parse(text: &str) -> Result<Vec<Action>, String> {
    text.lines().map(|l| l.split('#').next().unwrap().trim()).filter(|l| !l.is_empty()).map(str::parse).collect()
}
pub fn print(actions: &[Action]) -> String {
    actions.iter().map(|a| format!("{a}\n")).collect()
}

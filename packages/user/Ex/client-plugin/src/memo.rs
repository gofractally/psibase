//! THE ONE PLACE that reads a transfer between the person and `ex` as a
//! line of the history: its two addresses, and the data `ex` puts on a
//! transfer of its own (tokens-contract.md M; `service/src/chain.rs`,
//! `pack_leg`: one keyed pjson object, `v`, `w`, `mk`, and by the kind of
//! leg `s`, `m`, `x`, `o`, `b`, `q`, `f`, `t`). If `memo-format.md` (a
//! short template and a positional tuple) is agreed, only this file
//! changes.
//!
//! The transfers are the wallet's record of the person's own history
//! (`seam_transfers.rs`). THE LINES READ FROM THEM, each from ONE transfer
//! and from nothing else (nothing is put together from legs):
//!
//! | line | the transfer |
//! |---|---|
//! | DEPOSIT | no data; into the person's exchange balance from anywhere else |
//! | WITHDRAW | no data; from the person's exchange balance to their own balance |
//! | PAYOUT | `claim` or `cancel`; FROM THE MARKET'S PAID ROW to the person's exchange balance or margin account: the proceeds of ONE order (`o`) |
//! | MOVE | `move`; exchange balance to margin account (MARGIN), margin account to exchange balance (SPOT), margin account to the person's own balance (WALLET) |
//! | ENTER | `enter`; THE SHARES' LEG: from the exchange's own balance to the person's exchange balance (`b`, `q`: what was paid into the pool) |
//! | EXIT | `exit`; THE SHARES' LEG: from the person's exchange balance to the exchange's own balance (`b`, `q`: what the pool paid out) |
//!
//! WHY THE SHARES' LEG. An entry and an exit make up to three transfers of
//! the person's, and every one of them carries both amounts (`b`, `q`).
//! The legs of the two tokens are not always there (an entry that
//! converted may hand over nothing of one token, or be paid some of it);
//! the shares are handed over exactly once in every entry and every exit.
//!
//! WHAT IS WALKED PAST: every other transfer. A cancel's give-back of what
//! was not filled comes from a PRICE LEVEL'S row with the same `cancel`:
//! it is no payout. The legs of a trade (`place`, `fill`, `pay`), a loan
//! and its payment (`borrow`, `repay`), a forced cover (`cover`), rounding
//! (`dust`) and the two tokens' legs of an entry or an exit have their
//! line, where they have one, among the exchange's own (`history::entry`):
//! a trade's price and fee, what was borrowed and paid back and the
//! interest in it are the exchange's to say.

use crate::history::Walked;
use crate::seam_transfers::{same, Row, Transfer};
use ex_client_api::live::Entry;
use ex_client_api::{MARGIN_KIND, SPOT_KIND};

/// The kinds of line of the history (`Entry.what`). DEPOSIT, WITHDRAW,
/// PAYOUT (proceeds of ONE order paid to the person), MOVE (funds moved
/// into or out of a margin account), ENTER and EXIT (a pool entered and
/// left) are read here, from the person's transfers. FILL (a trade the
/// person made as the taker), BORROW (a margin order that borrowed at its
/// posting and did not trade), REPAY (a loan paid back by a payout or by
/// a move into the margin account) and FORCED_COVER are the exchange's
/// own lines of the person (`history::entry`). No kind has two sources.
pub mod what {
    pub const DEPOSIT: &str = "DEPOSIT";
    pub const WITHDRAW: &str = "WITHDRAW";
    pub const FILL: &str = "FILL";
    pub const PAYOUT: &str = "PAYOUT";
    pub const ENTER: &str = "ENTER";
    pub const EXIT: &str = "EXIT";
    pub const BORROW: &str = "BORROW";
    pub const REPAY: &str = "REPAY";
    pub const MOVE: &str = "MOVE";
    pub const FORCED_COVER: &str = "FORCED_COVER";
    /// A line of the exchange's own that the list does not show (what it
    /// says is a transfer's to say): held for its number and its time.
    pub const NONE: &str = "";
}

/// Where a move went (`Entry.to`).
pub mod to {
    pub const MARGIN: &str = "MARGIN";
    pub const SPOT: &str = "SPOT";
    pub const WALLET: &str = "WALLET";
}

/// The kinds of the exchange's rows that are no person's
/// (`service/src/rules.rs`): the exchange's own balance, and a market's
/// row of proceeds that orders are paid from.
const OWN_KIND: u8 = ex_model::ledger::kind::OWN;
const PAID_KIND: u8 = ex_model::ledger::kind::PAID;
/// `s` of an order that buys (`service/src/math.rs`, `BID`): its proceeds
/// are the market's base token; of one that sells, the quote token.
const BUYS: u64 = ex_model::math::BID as u64;

/// The data of one of `ex`'s transfers, as far as a line reads it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Leg {
    w: String,
    mk: u32,
    s: Option<u64>,
    o: Option<u64>,
    b: u64,
    q: u64,
}

/// The data read; none: it is no object of `ex`'s (walked past).
fn leg(data: &[u8]) -> Option<Leg> {
    let text = psio::pjson_json::to_json(data).ok()?;
    let object: serde_json::Value = serde_json::from_str(&text).ok()?;
    // (A number as the coder writes it: digits, or digits in a string.)
    let number = |name: &str| match object.get(name)? {
        serde_json::Value::Number(n) => n.as_u64(),
        serde_json::Value::String(s) => s.parse().ok(),
        _ => None,
    };
    Some(Leg {
        w: object.get("w")?.as_str()?.to_string(),
        mk: u32::try_from(number("mk")?).ok()?,
        s: number("s"),
        o: number("o"),
        b: number("b").unwrap_or(0),
        q: number("q").unwrap_or(0),
    })
}

/// One transfer between the person and `ex`, as the history walks it: its
/// seq and time, and THE LINE IT IS where it is one (the table above).
/// `user`: the person; `ex`: the exchange's account; both as NUMBERS: an
/// address's accounts are texts, and whether a text names an account is
/// `seam_transfers::same`'s to say. `is_final` is the reader's to say.
pub fn decode(t: &Transfer, user: u64, ex: u64) -> Walked {
    let own = |a: &Row| same(&a.trustee, user) && same(&a.beneficiary, user);
    let held = |a: &Row| same(&a.trustee, ex) && same(&a.beneficiary, user);
    let spot = |a: &Row| held(a) && a.kind == SPOT_KIND;
    let margin = |a: &Row| held(a) && a.kind == MARGIN_KIND;
    let house =
        |a: &Row, kind: u8| same(&a.trustee, ex) && same(&a.beneficiary, ex) && a.kind == kind;
    let line = |what: &str| Entry {
        seq: t.seq,
        time: t.time,
        token: t.token,
        amount: t.units,
        what: what.into(),
        ..Entry::default()
    };
    let amount = |atoms: u64| (atoms != 0).then_some(atoms);
    let entry = if t.data.is_empty() {
        // The person's own transfer (the wallet's; no action of `ex` is in it).
        if spot(&t.to) && !spot(&t.from) {
            Some(Entry {
                memo: t.memo.clone(),
                incoming: true,
                ..line(what::DEPOSIT)
            })
        } else if spot(&t.from) && own(&t.to) {
            Some(Entry {
                memo: t.memo.clone(),
                ..line(what::WITHDRAW)
            })
        } else {
            None
        }
    } else {
        leg(&t.data).and_then(|l| {
            let market = Some(l.mk);
            let of_market = |a: &Row| a.tag == l.mk as u64;
            match l.w.as_str() {
                // Proceeds of ONE order, out of the market's row of them. (What a cancel gives back of the
                // order itself comes from a price level's row: no payout.)
                "claim" | "cancel"
                    if house(&t.from, PAID_KIND)
                        && of_market(&t.from)
                        && (spot(&t.to) || margin(&t.to))
                        && l.o.is_some()
                        && l.s.is_some() =>
                {
                    let bought = l.s == Some(BUYS);
                    Some(Entry {
                        market,
                        order: l.o,
                        incoming: true,
                        base: bought.then_some(t.units),
                        quote: (!bought).then_some(t.units),
                        mode: Some(if margin(&t.to) { "MARGIN" } else { "SPOT" }.into()),
                        ..line(what::PAYOUT)
                    })
                }
                "move" => {
                    let to = if spot(&t.from) && margin(&t.to) && of_market(&t.to) {
                        Some(to::MARGIN)
                    } else if margin(&t.from) && of_market(&t.from) && spot(&t.to) {
                        Some(to::SPOT)
                    } else if margin(&t.from) && of_market(&t.from) && own(&t.to) {
                        Some(to::WALLET)
                    } else {
                        None
                    };
                    to.map(|to| Entry {
                        market,
                        incoming: to == to::MARGIN,
                        to: Some(to.into()),
                        mode: Some("MARGIN".into()),
                        ..line(what::MOVE)
                    })
                }
                // The shares' leg: handed to the person once an entry, handed back once an exit.
                "enter" if house(&t.from, OWN_KIND) && spot(&t.to) => Some(Entry {
                    market,
                    base: amount(l.b),
                    quote: amount(l.q),
                    mode: Some("SPOT".into()),
                    ..line(what::ENTER)
                }),
                "exit" if spot(&t.from) && house(&t.to, OWN_KIND) => Some(Entry {
                    market,
                    incoming: true,
                    base: amount(l.b),
                    quote: amount(l.q),
                    mode: Some("SPOT".into()),
                    ..line(what::EXIT)
                }),
                _ => None,
            }
        })
    };
    Walked {
        seq: t.seq,
        time: t.time,
        line: entry,
    }
}

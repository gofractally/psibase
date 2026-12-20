//! STAGE 2's OWN ACTIONS (`actions-2.md` section 4), as far as this build
//! goes: rule 12 (the three moves of the margin account), 14 (`cover`),
//! 15 (`payBack`), 19 (`poke`), 20 (`setOpen`), 21 (`setParams`), 22
//! (`openMargin`), 23 (`credit`). (Rule 18's own actions, `claimExit` and
//! `cancelExit`, are in [`super::queue`]; the steps of 14 and 15 are in
//! [`super::debt`].)
//!
//! What stage 2 changes of stage 1's actions (C1, 9b, 9m, 6m, rule 3) is
//! in the parent module, in stage 1's own code.

use super::*;

/// Rule 12's three moves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Move {
    /// SPOT(sender) -> MARGIN(sender, market).
    ToMargin,
    /// MARGIN(sender, market) -> SPOT(sender).
    ToSpot,
    /// MARGIN(sender, market) -> the sender's own balance in the token service.
    Withdraw,
}

/// The checks the margin account's actions share after `no market`:
/// `margin not open`; `not this market's token`. Answers the token's
/// place in the pair (0 base, 1 quote).
fn margin_token(open: u32, m: &MarketRow, token: u32) -> R<usize> {
    if open & part::MARGIN == 0 {
        return Err(MARGIN);
    }
    if token == m.base {
        Ok(0)
    } else if token == m.quote {
        Ok(1)
    } else {
        Err("not this market's token")
    }
}

/// Rule 22. Opens MARGIN(sender, market) for `token`, empty, on 0x25, if
/// it is not open; never refused for being open. No clock step (C1's own
/// list) and no event.
pub fn open_margin<W: World>(w: &mut W, market: u32, token: u32) -> R<()> {
    let m = w.market(market).ok_or(NO_MARKET)?;
    margin_token(w.config2().open, &m, token)?;
    let at = margin_row(w.ex(), w.sender(), market);
    if !w.look(token, &at).exists {
        w.open_row(token, &at, TERMS_MARGIN);
    }
    Ok(())
}

/// Rule 23. C1; M1 for the sender (and M2: what the rows hold of a token
/// owed repays). Always event 10, with zeros for an account that has no
/// row (nothing to count is no refusal).
pub fn credit<W: World>(w: &mut W, market: u32) -> R<()> {
    let mut act = Act::new(w, market)?;
    if act.open & part::MARGIN == 0 {
        return Err(MARGIN);
    }
    act.count()?;
    act.said = true;
    act.done()
}

/// Rule 12. `no market`; `margin not open`; `not this market's token`;
/// `zero amount`; C1; then the move.
///
/// `toMargin`: M1, the move, then ONE repayment (M2) for the deposit M1
/// counted and what the move brought together; it is never stopped and
/// never refused for the position, but for `too little to repay` and the
/// least position when the token moved is the token owed.
///
/// `toSpot`, `withdrawMargin`: K1 FIRST, the sender's own position covered
/// like any other; M1 and M2; after the move the position owes nothing or
/// is inside its line (M3) and of size. K1a: while somebody is still
/// outside after K1, NOTHING IS MOVED: the action is accepted, its covers
/// stand, and event 18 says so to the sender.
pub fn moves<W: World>(w: &mut W, which: Move, market: u32, token: u32, amount: u64) -> R<()> {
    let mut act = Act::new(w, market)?;
    let t = margin_token(act.open, &act.m, token)?;
    if amount == 0 {
        return Err("zero amount");
    }
    let (ex, sender) = (act.ex, act.sender);
    let leg = Leg {
        w: "move",
        mk: market,
        ..Default::default()
    };
    match which {
        Move::ToMargin => {
            let mut p = act.counted(sender);
            need(act.w, token, amount)?;
            let to = margin_row(ex, sender, market);
            debit_spot(act.w, sender, token, &to, amount, TERMS_MARGIN, &leg)?;
            p.held[t] = add(p.held[t], amount)?;
            // The sender's OWN repayment when the token moved is the one owed.
            let own = p.ds[t] > 0;
            act.m2(sender, &mut p, own)?;
            if own {
                act.sized(&p)?;
            }
            act.put_pos(sender, p);
        }
        Move::ToSpot | Move::Withdraw => {
            act.k1_steps(false)?;
            let mut p = act.count()?;
            if p.held[t] < amount {
                return Err(NO_FUNDS);
            }
            let mut after = p;
            after.held[t] -= amount;
            if !act.inside(&after) {
                return Err(debt::OVER_LIMIT);
            }
            act.sized(&after)?;
            if act.open & part::COVER != 0 && act.somebody_outside() {
                act.waits.push(Event::CoversFirst {
                    account: sender,
                    market,
                    action: if which == Move::ToSpot { 1 } else { 2 },
                    token,
                    amount,
                    order: 0,
                });
                return act.done();
            }
            let (to, terms) = if which == Move::ToSpot {
                (spot(ex, sender), TERMS_SPOT)
            } else {
                (Address::own(sender), TERMS_OWN)
            };
            // The token service may refuse a person's own balance: the
            // action then fails with its text.
            debit_margin(act.w, sender, market, token, &to, amount, terms, &leg, None)?;
            p.held[t] -= amount;
            act.put_pos(sender, p);
        }
    }
    act.done()
}

/// Rule 19. Anybody. `no market`. C1 and nothing else.
pub fn poke<W: World>(w: &mut W, market: u32) -> R<()> {
    Act::new(w, market)?.done()
}

/// Rule 24, `claimDue`. Anybody, for itself; no bit of `open` closes it
/// (a payment owed is never closed). `no market`; C1 with the clock's K1;
/// `nothing to claim`; `pool is lent out` ([`Act::claim_due`]).
pub fn claim_due<W: World>(w: &mut W, market: u32) -> R<()> {
    let mut act = Act::new(w, market)?;
    act.claim_due()?;
    act.done()
}

/// Rule 20. `bits` is the new value of `open` as a whole. `not owner`;
/// `not built` (a bit this build does not have); `missing part` (a needed
/// part absent from `bits`, and equally a never-cleared part that `bits`
/// would clear). The same value again is accepted and says 17 again.
pub fn set_open<W: World>(w: &mut W, bits: u32) -> R<()> {
    if w.sender() != w.ex() {
        return Err("not owner");
    }
    if bits & !part::BUILT != 0 {
        return Err("not built");
    }
    let mut c = w.config2();
    let has = |parts: u32| bits & parts == parts;
    let missing = (has(part::BORROW) && !has(part::BAND | part::COVER | part::QUEUE))
        || (has(part::LEND) && !has(part::BORROW))
        || (bits & (part::SUPPORT | part::CLOSE | part::REST) != 0 && !has(part::COVER))
        || c.open & part::KEPT & !bits != 0;
    if missing {
        return Err("missing part");
    }
    if has(part::BORROW) && c.open & part::BORROW == 0 {
        // C3's gate: the rate of every market starts here, each at its
        // next clock step (`setOpen` itself touches no market).
        c.borrow_since = w.now();
    }
    c.open = bits;
    w.put_config2(&c);
    w.emit(Event::OpenChanged {
        open: c.open,
        built: part::BUILT,
        borrow_since: c.borrow_since,
    });
    Ok(())
}

/// Rule 21. `not owner`; `no market`; `bad params`. Market 0: the
/// defaults new markets start with (16 and nothing else). A market: its
/// clock step first, with the old values; then the new ones (16, then 8).
pub fn set_params<W: World>(w: &mut W, market: u32, params: MarginParams) -> R<()> {
    if w.sender() != w.ex() {
        return Err("not owner");
    }
    if market == 0 {
        if !params.valid(w.config().max_levels) {
            return Err("bad params");
        }
        let mut c = w.config2();
        c.defaults = params;
        w.put_config2(&c);
        w.emit(Event::ParamsChanged(0, params));
        return Ok(());
    }
    let mut act = Act::new(w, market)?;
    // `cover_levels_max` is tested against the level limit as it stands now.
    if !params.valid(act.max_levels) {
        return Err("bad params");
    }
    if act.params.exitDay != params.exitDay {
        // The part of a share the queue carries is counted in the old `exit_day` (I12).
        act.drop_carry();
    }
    act.set_params(params);
    act.done()
}

/// Rule 15: the borrower sells collateral to pay debt. `no market`;
/// `margin not open`; `bad price`; C1; M1; `nothing owed`; then
/// [`Act::pay_back`].
pub fn pay_back<W: World>(w: &mut W, market: u32, amount: u64, worst: Ratio) -> R<TakeOut> {
    let mut act = Act::new(w, market)?;
    if act.open & part::MARGIN == 0 {
        return Err(MARGIN);
    }
    if !worst.valid() {
        return Err("bad price");
    }
    let out = act.pay_back(amount, worst)?;
    act.done()?;
    Ok(out)
}

/// Rule 14: anybody; up to `max` cover steps, each of the weakest position
/// that is not inside its line. `no market`; `not open`; `bad number`
/// (`max` is 0 or over `cover_max`); C1; `nothing to cover`. Answers the
/// steps made, the clock's among them.
pub fn cover<W: World>(w: &mut W, market: u32, max: u32) -> R<u32> {
    let mut act = Act::new(w, market)?;
    if act.open & part::COVER == 0 {
        return Err(NOT_OPEN);
    }
    if max == 0 || max > act.params.coverMax {
        return Err("bad number");
    }
    let n = act.cover(max)?;
    act.done()?;
    Ok(n)
}

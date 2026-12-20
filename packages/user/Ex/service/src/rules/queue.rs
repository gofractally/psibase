//! THE EXIT QUEUE (sub-stage 2f; `actions-2.md` rules 18, 18s, 18b, 18c,
//! 4n and C5; I1', I5', I12). A pool member leaves gradually: the shares
//! wait in QUEUE(M), a slice of them is retired by every clock step (5% of
//! all shares a day at the defaults), and what a slice retires is paid for
//! out of the pool's figures at once and claimed by each leaver later.
//!
//! WHAT IS STORED (`tables`): one `QueueRow` a market (the newest
//! generation's number, `RETIRED`, `paid_at`, `qcarry`, the number of EXIT
//! rows, `EXITDUE` of both tokens, and THE LIVE GENERATIONS' NUMBERS,
//! oldest first, so that a slice reads exactly the generations it pays and
//! never looks for them); one `QGenRow` a generation that has a row left;
//! one `ExitRow` a leaver and market.
//!
//! THE ARITHMETIC: `qacc` and `qrem` count 2^-160 of an atom per stake
//! unit in 256 bits ([`psio::pssz::Uint256`] as stored and sent). The
//! products and the divisions by `QS` are made in the model crate's wide
//! integer (`ex_model::wide`, one copy for the model and the service, as
//! the clock's kernel is); what the rules make of them is written here,
//! from the text.
//!
//! THE SLICE'S CUT (C5; 19 Dec, ruling C): a slice is cut to the largest
//! after which both reserves keep their floors, what is lent keeps
//! within the debt limit of each reserve above its floor, and the
//! weakest position of each token can still be covered in full; what it
//! reads and the test are `rules/debt.rs`'s ([`Act::slice_cut`],
//! `SliceCut::fits`).

use super::*;
use ex_model::wide::{w, W};
use psio::pssz::Uint256;
use std::collections::BTreeMap;

/// `qacc` counts atoms per stake unit in steps of 2^-160 (rule 18 (b)).
const QACC_BITS: u32 = 160;
/// Rule 18 (c): a generation takes a request only while its stake units
/// stay under 2^112.
const QS_LIMIT: u128 = 1 << 112;
/// Rule 18b's guard, as stage 1's `fault: due`.
const FAULT: &str = "fault: exit";

/// A stored 256-bit figure in the arithmetic's own width.
pub fn wide(v: &Uint256) -> W {
    let mut limbs = [0u64; 8];
    limbs[..4].copy_from_slice(&v.limb);
    W(limbs)
}

/// None: beyond 256 bits.
fn narrow(v: W) -> Option<Uint256> {
    if v.0[4..].iter().any(|l| *l != 0) {
        None
    } else {
        Some(Uint256 {
            limb: [v.0[0], v.0[1], v.0[2], v.0[3]],
        })
    }
}

/// `floor(a * b / d)` as a u64; None: `d` is 0 or it does not fit.
fn part_of(a: u128, b: u64, d: u128) -> Option<u64> {
    if d == 0 {
        return None;
    }
    w(a).mul(w(b)).div_floor(w(d)).to_u64()
}

/// What a stake has earned since `acc0`: `(floor(stake * (acc - acc0) /
/// 2^160), what that floor left, in 2^-160 of an atom)`.
fn earned(stake: u128, acc: &Uint256, acc0: &Uint256) -> R<(u64, W)> {
    let (acc, acc0) = (wide(acc), wide(acc0));
    if acc < acc0 {
        return Err(OVERFLOW);
    }
    let all = w(stake).mul(acc.sub(acc0));
    let whole = all.shr(QACC_BITS);
    Ok((
        whole.to_u64().ok_or(OVERFLOW)?,
        all.sub(whole.shl(QACC_BITS)),
    ))
}

/// One generation, with its two tokens' figures side by side (base, quote).
#[derive(Clone, PartialEq, Eq, Debug)]
struct Gen {
    g: u32,
    qr: u64,
    qs: u128,
    acc: [Uint256; 2],
    rem: [Uint256; 2],
    n: u32,
    due: [u64; 2],
}

impl Gen {
    fn new(g: u32) -> Gen {
        Gen {
            g,
            qr: 0,
            qs: 0,
            acc: [Uint256::ZERO; 2],
            rem: [Uint256::ZERO; 2],
            n: 0,
            due: [0; 2],
        }
    }
    fn of(r: &QGenRow) -> Gen {
        Gen {
            g: r.g,
            qr: r.qr,
            qs: r.qs,
            acc: [r.acc_base, r.acc_quote],
            rem: [r.rem_base, r.rem_quote],
            n: r.n,
            due: [r.due_base, r.due_quote],
        }
    }
    fn row(&self, market: u32) -> QGenRow {
        QGenRow {
            market,
            g: self.g,
            qr: self.qr,
            qs: self.qs,
            acc_base: self.acc[0],
            acc_quote: self.acc[1],
            rem_base: self.rem[0],
            rem_quote: self.rem[1],
            n: self.n,
            due_base: self.due[0],
            due_quote: self.due[1],
        }
    }
}

/// A leaver's row.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Leaver {
    g: u32,
    stake: u128,
    acc0: [Uint256; 2],
    taken: [u64; 2],
    owed: [u64; 2],
    shares_in: u64,
    burnt: u64,
}

impl Leaver {
    fn new() -> Leaver {
        Leaver {
            g: 0,
            stake: 0,
            acc0: [Uint256::ZERO; 2],
            taken: [0; 2],
            owed: [0; 2],
            shares_in: 0,
            burnt: 0,
        }
    }
    fn of(r: &ExitRow) -> Leaver {
        Leaver {
            g: r.g,
            stake: r.stake,
            acc0: [r.acc0_base, r.acc0_quote],
            taken: [r.taken_base, r.taken_quote],
            owed: [r.owed_base, r.owed_quote],
            shares_in: r.shares_in,
            burnt: r.burnt,
        }
    }
    fn row(&self, account: AccountNumber, market: u32) -> ExitRow {
        ExitRow {
            account,
            market,
            g: self.g,
            stake: self.stake,
            acc0_base: self.acc0[0],
            acc0_quote: self.acc0[1],
            taken_base: self.taken[0],
            taken_quote: self.taken[1],
            owed_base: self.owed[0],
            owed_quote: self.owed[1],
            shares_in: self.shares_in,
            burnt: self.burnt,
        }
    }
}

fn no_queue(market: u32) -> QueueRow {
    QueueRow {
        market,
        qg: 0,
        retired: 0,
        paid_at: 0,
        qcarry: 0,
        rows: 0,
        due_base: 0,
        due_quote: 0,
        live: Vec::new(),
    }
}

/// THE QUEUE AS ONE ACTION HOLDS IT: every row it read, as it was stored
/// and as the action leaves it. Written once, when the action is done
/// ([`Act::queue_done`]), with events 12 and 14.
#[derive(Default)]
pub struct Held {
    /// The market's row: (stored, now). A market without one: zeros.
    row: Option<(QueueRow, QueueRow)>,
    /// A generation by its number: (stored, now); None: no such row.
    gens: BTreeMap<u32, (Option<QGenRow>, Option<QGenRow>)>,
    /// The generations whose event 12 the action may owe.
    touched: Vec<u32>,
    /// The sender's EXIT row: (stored, now).
    exit: Option<(Option<ExitRow>, Option<ExitRow>)>,
}

impl Held {
    /// The rows as the action has them now, written into a trial's world.
    pub(super) fn copy_to(&self, w: &mut dyn World) {
        if let Some((_, now)) = &self.row {
            w.put_queue(now);
        }
        for (was, is) in self.gens.values() {
            match (was, is) {
                (_, Some(row)) => w.put_qgen(row),
                (Some(row), None) => w.del_qgen(row),
                (None, None) => {}
            }
        }
        if let Some((was, is)) = &self.exit {
            match (was, is) {
                (_, Some(row)) => w.put_exit(row),
                (Some(row), None) => w.del_exit(row),
                (None, None) => {}
            }
        }
    }
}

impl<'a, W_: World> Act<'a, W_> {
    /// The market's queue row as the action has it (a copy: [`Act::set_queue`] puts it back).
    fn queue(&mut self) -> QueueRow {
        if self.q.row.is_none() {
            let stored = self
                .w
                .queue(self.m.id)
                .unwrap_or_else(|| no_queue(self.m.id));
            self.q.row = Some((stored.clone(), stored));
        }
        self.q
            .row
            .as_ref()
            .map(|(_, now)| now.clone())
            .expect("just read")
    }

    fn set_queue(&mut self, q: QueueRow) {
        if let Some((_, now)) = &mut self.q.row {
            *now = q;
        }
    }

    /// A generation's row as the action has it; None: there is none.
    fn generation_if(&mut self, g: u32) -> Option<Gen> {
        if g == 0 {
            return None;
        }
        if !self.q.gens.contains_key(&g) {
            let stored = self.w.qgen(self.m.id, g);
            self.q.gens.insert(g, (stored.clone(), stored));
        }
        self.q.gens[&g].1.as_ref().map(Gen::of)
    }

    /// A generation that must be there (a row or the live list names it).
    fn generation(&mut self, g: u32) -> R<Gen> {
        self.generation_if(g).ok_or(FAULT)
    }

    fn set_generation(&mut self, gen: &Gen) {
        let row = gen.row(self.m.id);
        match self.q.gens.get_mut(&gen.g) {
            Some((_, now)) => *now = Some(row),
            None => {
                self.q.gens.insert(gen.g, (None, Some(row)));
            }
        }
    }

    fn drop_generation(&mut self, g: u32) {
        if let Some((_, now)) = self.q.gens.get_mut(&g) {
            *now = None;
        }
    }

    fn touch(&mut self, g: u32) {
        if !self.q.touched.contains(&g) {
            self.q.touched.push(g);
        }
    }

    /// The sender's EXIT row of this market as the action has it.
    fn leaver(&mut self) -> Option<Leaver> {
        if self.q.exit.is_none() {
            let stored = self.w.exit(self.sender, self.m.id);
            self.q.exit = Some((stored.clone(), stored));
        }
        self.q
            .exit
            .as_ref()
            .and_then(|(_, now)| now.as_ref())
            .map(Leaver::of)
    }

    fn set_leaver(&mut self, e: Option<&Leaver>) {
        let row = e.map(|e| e.row(self.sender, self.m.id));
        if let Some((_, now)) = &mut self.q.exit {
            *now = row;
        }
    }

    /// 18s, THE SLICE of a clock step (C5); or, with `net`, 4n's slice of
    /// at most that many shares, without the rate. Split over the live
    /// generations pro rata to the shares waiting in each, every one paid
    /// for at the pool's figures as they stood before the slice. Figures
    /// only: no transfer, and both reserves fall by the same part, so the
    /// pool's price does not move. Answers the shares it retired.
    pub(super) fn slice(&mut self, net: Option<u64>) -> R<u64> {
        // One read. (A market nobody ever asked to leave has no row: it
        // reads as zeros, and nothing is written for it.)
        let mut q = self.queue();
        if q.live.is_empty() {
            return Ok(0);
        }
        let mut gens = Vec::with_capacity(q.live.len());
        for g in q.live.clone() {
            gens.push(self.generation(g)?);
        }
        let waiting: u128 = gens.iter().map(|g| g.qr as u128).sum();
        let (x, y, fx, fy, t) = (self.p.x, self.p.y, self.p.fx, self.p.fy, self.p.t);
        let mut n = match net {
            Some(shares) => (shares as u128).min(waiting) as u64,
            None => {
                let gap = self
                    .now
                    .saturating_sub(q.paid_at)
                    .min(self.params.exitGapCap);
                let num =
                    self.params.exitRatePpm as u128 * t as u128 * gap as u128 + q.qcarry as u128;
                let den = self.params.exitDay as u128 * math::PPM;
                let whole = num / den;
                // What a second does not pay as a whole share is carried.
                q.qcarry = (num % den) as u64;
                q.paid_at = self.now;
                if whole > waiting {
                    // The rate allowed more than waits.
                    q.qcarry = 0;
                    waiting as u64
                } else {
                    whole as u64
                }
            }
        };
        // THE CUT (19 Dec, ruling C): the most shares `n` after which the
        // pool it leaves is `ok`: both reserves at their floors or above;
        // what is lent within the debt limit of each reserve ABOVE ITS
        // FLOOR (`SD[t] * 1,000,000 <= debt_limit_ppm * (R'[t] -
        // floor[t])`, as a borrow keeps to); the weakest position of each
        // token able to be covered in full, at the average and at the pool
        // as it stands (I16, by C4b's own test). All of `n` if `ok(n)`;
        // else the largest by halving, nothing if `ok` holds for no share:
        // at most 1 + 64 probes. What the test needs is read ONCE before
        // the search ([`Act::slice_cut`]): a probe reads nothing. What is
        // cut waits and earns; it is not lost.
        let part = |a: u64, k: u64| math::mul_div_floor64(a, k, t) as u64;
        if n > 0 {
            let cut = self.slice_cut();
            n = math::largest(n, |n| cut.fits(x - part(x, n), y - part(y, n)));
        }
        if n == 0 {
            self.set_queue(q);
            return Ok(0);
        }
        // THE SPLIT: pro rata to the shares waiting; the shares that leaves
        // over (fewer than there are live generations), one each to the
        // oldest first.
        let mut parts: Vec<u64> = gens
            .iter()
            .map(|g| (n as u128 * g.qr as u128 / waiting) as u64)
            .collect();
        let mut left = n - parts.iter().sum::<u64>();
        for (i, g) in gens.iter().enumerate() {
            if left > 0 && parts[i] < g.qr {
                parts[i] += 1;
                left -= 1;
            }
        }
        // `X`, `FX`, `Y`, `FY` that leave the pool's figures, and the shares.
        let (mut out, mut retired) = ([0u64; 4], 0u64);
        let mut due = [q.due_base, q.due_quote];
        for (i, gen) in gens.iter_mut().enumerate() {
            let k = parts[i];
            if k == 0 {
                continue;
            }
            let outs = [(part(x, k), part(fx, k)), (part(y, k), part(fy, k))];
            // What the slice states in `qacc`, and the remainder it carries.
            let mut next = [(Uint256::ZERO, Uint256::ZERO); 2];
            let (mut pays, mut fits) = ([0u64; 2], true);
            for t in 0..2 {
                let Some(pay) = outs[t].0.checked_add(outs[t].1) else {
                    fits = false;
                    continue;
                };
                pays[t] = pay;
                fits &= gen.due[t].checked_add(pay).is_some() && due[t].checked_add(pay).is_some();
                let (step, rem) = w(pay)
                    .shl(QACC_BITS)
                    .add(wide(&gen.rem[t]))
                    .divrem(w(gen.qs));
                match (narrow(wide(&gen.acc[t]).add(step)), narrow(rem)) {
                    (Some(acc), Some(rem)) => next[t] = (acc, rem),
                    _ => fits = false,
                }
            }
            if !fits {
                // A figure that would not fit: this generation waits (no pool of u64 amounts reaches it).
                continue;
            }
            for t in 0..2 {
                (gen.acc[t], gen.rem[t]) = next[t];
                gen.due[t] += pays[t];
                due[t] += pays[t];
            }
            gen.qr -= k;
            out = [
                out[0] + outs[0].0,
                out[1] + outs[0].1,
                out[2] + outs[1].0,
                out[3] + outs[1].1,
            ];
            retired += k;
            let gen = gen.clone();
            self.set_generation(&gen);
            self.touch(gen.g);
        }
        if retired != 0 {
            q.retired = add(q.retired, retired)?;
            (q.due_base, q.due_quote) = (due[0], due[1]);
            // A generation with nothing waiting is no longer live; it and its rows stay until its last row goes.
            q.live = gens.iter().filter(|g| g.qr > 0).map(|g| g.g).collect();
            self.p.x -= out[0];
            self.p.fx -= out[1];
            self.p.y -= out[2];
            self.p.fy -= out[3];
            self.p.t -= retired;
        }
        self.set_queue(q);
        Ok(retired)
    }

    /// The last row of a generation went: what rounding left of what was
    /// put aside for it goes to the fee pot (as E5). No transfer: both are
    /// in the pool's row. The guard: what is left is exactly the
    /// generation's remainder, whole atoms.
    fn sweep_gen(&mut self, q: &mut QueueRow, gen: &Gen) -> R<()> {
        for t in 0..2 {
            if wide(&gen.rem[t]) != w(gen.due[t]).shl(QACC_BITS) {
                return Err(FAULT);
            }
        }
        q.due_base = q.due_base.checked_sub(gen.due[0]).ok_or(FAULT)?;
        q.due_quote = q.due_quote.checked_sub(gen.due[1]).ok_or(FAULT)?;
        self.p.fx = add(self.p.fx, gen.due[0])?;
        self.p.fy = add(self.p.fy, gen.due[1])?;
        Ok(())
    }

    /// RULE 18, after `insufficient shares` and the clock step: the
    /// sender's shares join the queue.
    pub(super) fn exit_queued(&mut self, shares: u64) -> R<()> {
        let (ex, sender, market, now) = (self.ex, self.sender, self.m.id, self.now);
        let mut q = self.queue();
        // 1. What the sender's row has earned is written down; the part of
        // an atom the floor leaves stays with its generation.
        let mut e = match self.leaver() {
            None => {
                q.rows += 1;
                Leaver::new()
            }
            Some(mut e) => {
                let mut old = self.generation(e.g)?;
                for t in 0..2 {
                    let (whole, left) = earned(e.stake, &old.acc[t], &e.acc0[t])?;
                    e.owed[t] = add(e.owed[t], whole.checked_sub(e.taken[t]).ok_or(FAULT)?)?;
                    e.taken[t] = 0;
                    e.acc0[t] = old.acc[t];
                    old.rem[t] = narrow(wide(&old.rem[t]).add(left)).ok_or(OVERFLOW)?;
                }
                self.set_generation(&old);
                e
            }
        };
        // 2. The generation that takes joiners is the newest, while shares
        // wait in it and the request's units fit under the bound (c).
        let takes = |gen: &Gen, shares: u64| {
            part128(shares, gen.qs, gen.qr)
                .is_some_and(|u| u > 0 && gen.qs.checked_add(u).is_some_and(|s| s < QS_LIMIT))
        };
        let newest = self.generation_if(q.qg).filter(|g| g.qr > 0);
        let stays =
            e.g != 0 && e.g == q.qg && newest.as_ref().is_some_and(|gen| takes(gen, shares));
        let mut brings = shares;
        let mut swept = None;
        if e.g != 0 && !stays {
            // 3. The row LEAVES its generation (e). The shares of it that
            // still wait come along (no transfer: they are in the QUEUE
            // row), and what it is owed with that much of what was put aside.
            let mut old = self.generation(e.g)?;
            if old.qr > 0 {
                let back = part_of(e.stake, old.qr, old.qs).ok_or(FAULT)?;
                brings = add(shares, back)?;
                old.qr -= back;
            }
            old.qs = old.qs.checked_sub(e.stake).ok_or(FAULT)?;
            for t in 0..2 {
                old.due[t] = old.due[t].checked_sub(e.owed[t]).ok_or(FAULT)?;
            }
            old.n -= 1;
            if old.qr == 0 || old.n == 0 {
                q.live.retain(|g| *g != old.g);
            }
            if old.n == 0 {
                self.drop_generation(old.g);
                swept = Some(old.clone());
            } else {
                self.set_generation(&old);
            }
            self.touch(old.g);
            e.stake = 0;
            e.g = 0;
        }
        let newest = self.generation_if(q.qg).filter(|g| g.qr > 0);
        let target = match newest {
            _ if stays => e.g,
            Some(gen) if takes(&gen, brings) => q.qg,
            _ => {
                // (d) A new generation; never more than `exit_generations_max` with shares waiting.
                if q.live.len() as u32 >= self.params.exitGenerationsMax {
                    return Err("exit queue busy");
                }
                if q.live.is_empty() {
                    q.paid_at = now;
                    q.qcarry = 0;
                }
                q.qg += 1;
                self.set_generation(&Gen::new(q.qg));
                q.qg
            }
        };
        // 4. (f) Its stake units, at the generation's units per waiting share.
        let mut gen = self.generation(target)?;
        let units = if gen.qs == 0 {
            Some((brings as u128) << 32)
        } else {
            part128(brings, gen.qs, gen.qr)
        };
        let units = units
            .filter(|u| *u > 0 && gen.qs.checked_add(*u).is_some())
            .ok_or(OVERFLOW)?;
        if e.g != target {
            gen.n += 1;
            for t in 0..2 {
                gen.due[t] = add(gen.due[t], e.owed[t])?;
            }
            e.g = target;
        }
        e.stake += units;
        gen.qs += units;
        gen.qr = add(gen.qr, brings)?;
        e.acc0 = gen.acc;
        e.shares_in = add(e.shares_in, shares)?;
        if !q.live.contains(&target) {
            // (The newest: the list stays in the order of the numbers.)
            q.live.push(target);
        }
        self.set_generation(&gen);
        self.set_leaver(Some(&e));
        if let Some(old) = swept {
            self.sweep_gen(&mut q, &old)?;
        }
        self.touch(target);
        self.set_queue(q);
        // The shares go SPOT -> QUEUE.
        let leg = Leg {
            w: "exit",
            mk: market,
            ..Default::default()
        };
        debit_spot(
            self.w,
            sender,
            self.m.share_token,
            &queue_row(ex, market),
            shares,
            TERMS_QUEUE,
            &leg,
        )
    }

    /// RULES 18b (`claimExit`) AND 18c (`cancelExit`), after `no exit`
    /// and the clock step.
    pub(super) fn claim_exit(&mut self, cancel: bool) -> R<()> {
        let (ex, sender, market) = (self.ex, self.sender, self.m.id);
        let mut q = self.queue();
        let mut e = self.leaver().ok_or("no exit")?;
        let mut gen = self.generation(e.g)?;
        // What the stake has earned and not taken, and what it brought along.
        let (mut pays, mut had, mut left) = ([0u64; 2], [0u64; 2], [W::ZERO; 2]);
        for t in 0..2 {
            (had[t], left[t]) = earned(e.stake, &gen.acc[t], &e.acc0[t])?;
            pays[t] = add(had[t].checked_sub(e.taken[t]).ok_or(FAULT)?, e.owed[t])?;
        }
        // 18c: the shares still waiting go back.
        let mut returned = 0;
        if cancel && gen.qr > 0 {
            returned = part_of(e.stake, gen.qr, gen.qs).ok_or(FAULT)?;
            gen.qr -= returned;
            e.shares_in = e.shares_in.saturating_sub(returned).max(e.burnt);
        }
        // The row goes when nothing of it waits.
        let goes = cancel || gen.qr == 0;
        // The retired shares that are the sender's and not yet burnt: what
        // it put in, less what still waits (rounded up) and what it burnt.
        let waiting = if goes {
            0
        } else {
            w(e.stake)
                .mul(w(gen.qr))
                .div_ceil(w(gen.qs))
                .to_u64()
                .unwrap_or(u64::MAX)
        };
        let mut burn = (e.shares_in - e.burnt)
            .saturating_sub(waiting)
            .min(q.retired);
        if goes && q.rows == 1 {
            // The market's last EXIT row: nothing retired stays behind it.
            burn = q.retired;
        }
        if !goes && pays == [0, 0] && burn == 0 {
            return Err("nothing to claim");
        }
        let pool = self.pool_at();
        for (t, token) in [self.m.base, self.m.quote].into_iter().enumerate() {
            if self.w.look(token, &pool).amount < pays[t] {
                return Err(LENT_OUT);
            }
        }
        // The figures. Nobody is paid more than slices put aside for the generation.
        for t in 0..2 {
            gen.due[t] = gen.due[t].checked_sub(pays[t]).ok_or(FAULT)?;
            e.taken[t] = had[t];
            e.owed[t] = 0;
        }
        q.due_base = q.due_base.checked_sub(pays[0]).ok_or(FAULT)?;
        q.due_quote = q.due_quote.checked_sub(pays[1]).ok_or(FAULT)?;
        e.burnt += burn;
        q.retired -= burn;
        if gen.qr == 0 || (goes && gen.n == 1) {
            q.live.retain(|g| *g != gen.g);
        }
        self.touch(gen.g);
        if goes {
            // Its stake leaves the generation's units; the part of an atom its floor left stays there.
            gen.qs = gen.qs.checked_sub(e.stake).ok_or(FAULT)?;
            for t in 0..2 {
                gen.rem[t] = narrow(wide(&gen.rem[t]).add(left[t])).ok_or(OVERFLOW)?;
            }
            gen.n -= 1;
            q.rows -= 1;
            self.set_leaver(None);
            if gen.n == 0 {
                self.drop_generation(gen.g);
                self.sweep_gen(&mut q, &gen)?;
            } else {
                self.set_generation(&gen);
            }
        } else {
            self.set_generation(&gen);
            self.set_leaver(Some(&e));
        }
        self.set_queue(q);
        // The transfers: the payments, the shares that return, the burn.
        let leg = Leg {
            w: "exit",
            mk: market,
            bq: Some((pays[0], pays[1])),
            ..Default::default()
        };
        pay_person(self.w, self.m.base, &pool, sender, pays[0], &leg);
        pay_person(self.w, self.m.quote, &pool, sender, pays[1], &leg);
        let queue = queue_row(ex, market);
        pay_person(self.w, self.m.share_token, &queue, sender, returned, &leg);
        send(
            self.w,
            self.m.share_token,
            &queue,
            &Address::own(ex),
            burn,
            TERMS_OWN,
            &leg,
        );
        if burn > 0 {
            self.w.burn(self.m.share_token, burn);
        }
        Ok(())
    }

    /// Rule 21: the part of a share the queue carries is counted in the
    /// OLD `exit_day`; under a shorter one it would be worth many shares
    /// (I12). It is dropped when `exit_day` changes.
    pub(super) fn drop_carry(&mut self) {
        let mut q = self.queue();
        if q.qcarry != 0 {
            q.qcarry = 0;
            self.set_queue(q);
        }
    }

    /// THE ACTION IS DONE: the queue's rows are written, and event 12 is
    /// said once per generation whose pictured figures changed, the oldest
    /// first (the newest generation there is also carries a change of
    /// `retired` or `paidAt` alone; a generation whose last row went gets
    /// one last event with `QR = 0`, `QS = 0` and the `acc` it had before
    /// the action). Answers event 14 of the sender's row if it changed,
    /// for the caller to say in its place (after 10).
    pub(super) fn queue_done(&mut self) -> Option<Event> {
        let market = self.m.id;
        let held = core::mem::take(&mut self.q);
        let exit = held
            .exit
            .filter(|(stored, now)| stored != now)
            .map(|(stored, now)| {
                match (&stored, &now) {
                    (_, Some(row)) => self.w.put_exit(row),
                    (Some(row), None) => self.w.del_exit(row),
                    (None, None) => {}
                }
                // Gone: zeros, and the generation it was in.
                let gone = Leaver {
                    g: stored.as_ref().map_or(0, |s| s.g),
                    ..Leaver::new()
                }
                .row(self.sender, market);
                Event::ExitChanged(now.unwrap_or(gone))
            });
        let Some((stored, now)) = held.row else {
            return exit;
        };
        if now != stored {
            self.w.put_queue(&now);
        }
        for (was, is) in held.gens.values() {
            match (was, is) {
                _ if was == is => {}
                (_, Some(row)) => self.w.put_qgen(row),
                (Some(row), None) => self.w.del_qgen(row),
                (None, None) => {}
            }
        }
        let mut gens = held.gens;
        let mut touched = held.touched;
        if touched.is_empty() && (stored.retired, stored.paid_at) != (now.retired, now.paid_at) {
            if let Some(g) = self.w.newest_qgen(market) {
                if !gens.contains_key(&g) {
                    let row = self.w.qgen(market, g);
                    gens.insert(g, (row.clone(), row));
                }
                touched.push(g);
            }
        }
        touched.sort();
        for g in touched {
            let Some((was, is)) = gens.get(&g) else {
                continue;
            };
            let figures = |row: &Option<QGenRow>, q: &QueueRow| {
                let gen = row.as_ref().map_or(Gen::new(g), Gen::of);
                (row.is_some(), gen.qr, gen.qs, gen.acc, q.retired, q.paid_at)
            };
            let (b, a) = (figures(was, &stored), figures(is, &now));
            if b == a || (!a.0 && !b.0) {
                continue;
            }
            // (A generation that went: `QR` 0, `QS` 0 and the `acc` it had.)
            let acc = if a.0 { a.3 } else { b.3 };
            self.w.emit(Event::QueueChanged {
                market,
                g,
                qr: a.1,
                qs: a.2,
                acc,
                retired: now.retired,
                paid_at: now.paid_at,
                open: a.1 > 0,
            });
        }
        exit
    }
}

/// `floor(shares * qs / qr)`, a request's stake units; None: `qr` is 0 or it does not fit a u128.
fn part128(shares: u64, qs: u128, qr: u64) -> Option<u128> {
    if qr == 0 {
        return None;
    }
    w(shares).mul(w(qs)).div_floor(w(qr)).to_u128()
}

/// What the queries answer of an EXIT row beside what is stored
/// (`live-2.md` derivation 7): the shares of it still waiting, and what
/// `claimExit` would pay now (base, quote). None: a figure does not fit.
pub fn exit_figures(e: &ExitRow, g: &QGenRow) -> Option<(u64, [u64; 2])> {
    let waiting = if g.qr > 0 && g.qs > 0 {
        part_of(e.stake, g.qr, g.qs)?
    } else {
        0
    };
    let base = earned(e.stake, &g.acc_base, &e.acc0_base)
        .ok()?
        .0
        .checked_sub(e.taken_base)?
        .checked_add(e.owed_base)?;
    let quote = earned(e.stake, &g.acc_quote, &e.acc0_quote)
        .ok()?
        .0
        .checked_sub(e.taken_quote)?
        .checked_add(e.owed_quote)?;
    Some((waiting, [base, quote]))
}

/// Rules 18b and 18c. `no market`; `not open` (QUEUE closed; it cannot be
/// once opened); `no exit`; C1; the rest.
pub fn claim_exit<W_: World>(w: &mut W_, market: u32, cancel: bool) -> R<()> {
    w.market(market).ok_or(NO_MARKET)?;
    if w.config2().open & part::QUEUE == 0 {
        return Err(NOT_OPEN);
    }
    if w.exit(w.sender(), market).is_none() {
        return Err("no exit");
    }
    let mut act = Act::new(w, market)?;
    act.claim_exit(cancel)?;
    act.done()
}

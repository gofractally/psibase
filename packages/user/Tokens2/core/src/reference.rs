//! The rules that move funds as they were before each row was read once
//! per action (gofractally/psibase#2402): `find` read an escrow's row and
//! `take` and `put` read it again to rewrite it, and `burn` and `recall`
//! read the token a second time to count what they destroyed. Kept, for
//! tests only, as what the rules in `actions` are compared with: the same
//! actions must leave the same rows, emit the same events and be refused
//! with the same errors (`read_once`).
//!
//! Everything below the first function is the old code, unchanged. The
//! actions that neither look for an escrow nor destroy anything were not
//! changed and are run as they are.

use crate::actions::{check_addr, check_memo, emit_supply, get_token, readers, require, require_owner, Action};
use crate::events::{Audience, Event};
use crate::ledger::{claimable, is_inline, Addr, Inline, Ledger, Record, Row, Token};
use crate::{kind, setting, token_flag, Account, Amount, Error, Result, State, Tid, MAX_DATA, MAX_INLINE};

pub fn execute<L: Ledger>(l: &mut L, service: Account, sender: Account, action: &Action) -> Result<Option<Tid>> {
    match action {
        Action::Burn { token, amount, memo } => burn(l, sender, *token, *amount, memo),
        Action::Recall { token, from, amount, memo } => recall(l, sender, *token, from, *amount, memo),
        Action::Transfer { token, from, to, amount, memo, data, require_ack } => {
            transfer(l, sender, *token, from, to, *amount, memo, data, *require_ack)
        }
        other => crate::actions::execute(l, service, sender, other),
    }
}

/// The balance records one action touches, read once and written once.
/// An account can be several things in one transfer (the sender, the
/// trustee of one address and the beneficiary of the other), and each of
/// those changes the same record.
struct Work<'a, L: Ledger> {
    l: &'a mut L,
    token: Tid,
    records: Vec<(Account, Record, bool)>,
}

impl<'a, L: Ledger> Work<'a, L> {
    fn new(l: &'a mut L, token: Tid) -> Self {
        Work { l, token, records: Vec::new() }
    }
    fn slot(&mut self, account: Account) -> usize {
        if let Some(i) = self.records.iter().position(|(a, _, _)| *a == account) {
            return i;
        }
        let record = self.l.record(account, self.token).unwrap_or_default();
        self.records.push((account, record, false));
        self.records.len() - 1
    }
    fn peek(&mut self, account: Account) -> &Record {
        let i = self.slot(account);
        &self.records[i].1
    }
    fn record(&mut self, account: Account) -> &mut Record {
        let i = self.slot(account);
        self.records[i].2 = true;
        &mut self.records[i].1
    }
    /// Whether the account has anything of this token, or exists at all:
    /// funds are not sent to a name that is nobody's.
    fn known(&mut self, account: Account) -> bool {
        !self.peek(account).is_empty() || self.l.account_exists(account)
    }
    fn finish(self) {
        for (account, record, changed) in &self.records {
            if *changed {
                let stored = (!record.is_empty()).then_some(record);
                self.l.set_record(*account, self.token, stored);
            }
        }
    }
}

/// An escrow as it is stored.
#[derive(Clone, Copy)]
struct Found {
    amount: Amount,
    settings: u8,
    inline: bool,
}

fn find<L: Ledger>(w: &mut Work<L>, addr: &Addr) -> Option<Found> {
    if addr.tag == 0 {
        if let Some(e) = w.peek(addr.beneficiary).inline(addr.trustee, addr.kind) {
            return Some(Found { amount: e.amount, settings: e.settings, inline: true });
        }
    }
    let token = w.token;
    w.l.row(token, addr).map(|r| Found { amount: r.amount, settings: r.settings, inline: false })
}

/// Takes `amount` out of an escrow. It goes when it is empty, unless it
/// is kept at zero.
fn take<L: Ledger>(w: &mut Work<L>, addr: &Addr, found: Found, amount: Amount) -> Result<()> {
    let left = found.amount.checked_sub(amount).ok_or(Error::Insufficient)?;
    let gone = left == 0 && found.settings & setting::KEEP_ZERO == 0;
    let trustee = w.record(addr.trustee);
    trustee.held_for_others = trustee.held_for_others.checked_sub(amount).ok_or(Error::Insufficient)?;
    if claimable(found.settings) {
        let beneficiary = w.record(addr.beneficiary);
        beneficiary.held_for_me = beneficiary.held_for_me.checked_sub(amount).ok_or(Error::Insufficient)?;
    }
    if found.inline {
        let list = &mut w.record(addr.beneficiary).claimable;
        if gone {
            list.retain(|e| !(e.trustee == addr.trustee && e.kind == addr.kind));
        } else if let Some(e) = list.iter_mut().find(|e| e.trustee == addr.trustee && e.kind == addr.kind) {
            e.amount = left;
        }
    } else {
        let token = w.token;
        if gone {
            w.l.set_row(token, addr, None);
        } else {
            let mut row = w.l.row(token, addr).unwrap_or_default();
            row.amount = left;
            w.l.set_row(token, addr, Some(&row));
        }
    }
    Ok(())
}

/// Puts `amount` into an escrow: the one `found`, or a new one with
/// `settings`, which keeps the memo and data of the transfer opening it.
/// Says whether the escrow is kept in its beneficiary's record (`true`)
/// or has a row of its own.
fn put<L: Ledger>(
    w: &mut Work<L>,
    addr: &Addr,
    found: Option<Found>,
    settings: u8,
    amount: Amount,
    memo: &str,
    data: &[u8],
) -> Result<bool> {
    let settings = found.map_or(settings, |f| f.settings);
    let trustee = w.record(addr.trustee);
    trustee.held_for_others = trustee.held_for_others.checked_add(amount).ok_or(Error::Overflow)?;
    if claimable(settings) {
        let beneficiary = w.record(addr.beneficiary);
        beneficiary.held_for_me = beneficiary.held_for_me.checked_add(amount).ok_or(Error::Overflow)?;
    }
    // A new escrow of the kind that lives in its beneficiary's record
    // goes there while the record has room, and has a row of its own once
    // it is full. Being full refuses nobody: anyone can open escrows in an
    // account's name (a trustee, on its own offer), so a limit that
    // refused would be one account's to use up for another.
    let inline = match found {
        Some(f) => f.inline,
        None => is_inline(addr, settings) && w.peek(addr.beneficiary).claimable.len() < MAX_INLINE,
    };
    if inline {
        let list = &mut w.record(addr.beneficiary).claimable;
        match list.iter_mut().find(|e| e.trustee == addr.trustee && e.kind == addr.kind) {
            Some(e) => e.amount = e.amount.checked_add(amount).ok_or(Error::Overflow)?,
            None => list.push(Inline { trustee: addr.trustee, kind: addr.kind, amount, settings }),
        }
    } else {
        let token = w.token;
        let row = match w.l.row(token, addr) {
            Some(mut row) => {
                row.amount = row.amount.checked_add(amount).ok_or(Error::Overflow)?;
                row
            }
            // A row keeps the memo and data of the transfer that opened
            // it, where the escrow has a tag or cannot be withdrawn from.
            // One that is in a row only because the record was full keeps
            // none, as it would have kept none there.
            None if is_inline(addr, settings) => {
                Row { amount, settings, memo: String::new(), data: Vec::new() }
            }
            None => Row { amount, settings, memo: memo.into(), data: data.into() },
        };
        w.l.set_row(token, addr, Some(&row));
    }
    Ok(inline)
}

fn add_own<L: Ledger>(w: &mut Work<L>, account: Account, amount: Amount) -> Result<()> {
    let record = w.record(account);
    record.own = record.own.checked_add(amount).ok_or(Error::Overflow)?;
    Ok(())
}

fn sub_own<L: Ledger>(w: &mut Work<L>, account: Account, amount: Amount) -> Result<()> {
    let record = w.record(account);
    record.own = record.own.checked_sub(amount).ok_or(Error::Insufficient)?;
    Ok(())
}

fn destroyed<L: Ledger>(l: &mut L, token: Tid, amount: Amount) -> Result<Token> {
    let mut t = get_token(l, token)?;
    t.burned = t.burned.checked_add(amount).ok_or(Error::Overflow)?;
    l.set_token(&t);
    Ok(t)
}

fn burn<L: Ledger>(l: &mut L, sender: Account, token: Tid, amount: Amount, memo: &str) -> Result<Option<Tid>> {
    get_token(l, token)?;
    require(amount > 0, Error::ZeroAmount)?;
    check_memo(memo)?;
    let mut w = Work::new(l, token);
    sub_own(&mut w, sender, amount)?;
    w.finish();
    let t = destroyed(l, token, amount)?;
    l.emit(Audience::of(&[sender]), Event::Burned { token, account: sender, amount, memo: memo.into() });
    emit_supply(l, &t);
    Ok(None)
}

fn recall<L: Ledger>(
    l: &mut L,
    sender: Account,
    token: Tid,
    from: &Addr,
    amount: Amount,
    memo: &str,
) -> Result<Option<Tid>> {
    let t = get_token(l, token)?;
    require_owner(l, &t, sender)?;
    require(t.flags & token_flag::UNRECALLABLE == 0, Error::Unrecallable)?;
    require(amount > 0, Error::ZeroAmount)?;
    check_memo(memo)?;
    check_addr(from)?;
    let mut w = Work::new(l, token);
    let (from_settings, from_has_row) = if from.is_own() {
        sub_own(&mut w, from.trustee, amount)?;
        (0, false)
    } else {
        // The owner takes what it names: an escrow that otherwise moves
        // only in full can lose part of itself to a recall.
        let found = find(&mut w, from).ok_or(Error::Insufficient)?;
        take(&mut w, from, found, amount)?;
        (found.settings, !found.inline)
    };
    w.finish();
    let t = destroyed(l, token, amount)?;
    l.emit(
        readers(&[from], &[sender]),
        Event::Recalled { token, from: *from, from_settings, from_has_row, amount, memo: memo.into() },
    );
    emit_supply(l, &t);
    Ok(None)
}

/// What a transfer does on arriving.
enum Arrival {
    /// Into the balance of the account.
    Balance(Account),
    /// Into an escrow: the one found, or a new one with these settings.
    Escrow(Addr, Option<Found>, u8),
}

#[allow(clippy::too_many_arguments)]
fn transfer<L: Ledger>(
    l: &mut L,
    sender: Account,
    token: Tid,
    from: &Addr,
    to: &Addr,
    amount: Amount,
    memo: &str,
    data: &[u8],
    require_ack: bool,
) -> Result<Option<Tid>> {
    get_token(l, token)?;
    require(amount > 0, Error::ZeroAmount)?;
    check_memo(memo)?;
    require(data.len() <= MAX_DATA, Error::DataTooLong)?;
    require(data.is_empty() || l.data_ok(data), Error::BadData)?;
    check_addr(from)?;
    check_addr(to)?;
    require(from != to, Error::SameAddress)?;
    // A transfer that waits is made by a transfer; nobody deposits into one.
    require(!to.is_pending(), Error::ReservedType)?;

    let mut w = Work::new(l, token);

    // ---- may the funds leave `from`? ----
    let source = if from.is_own() {
        require(sender == from.trustee, Error::Unauthorized)?;
        require(w.peek(sender).own >= amount, Error::Insufficient)?;
        None
    } else {
        let found = find(&mut w, from).ok_or(Error::Insufficient)?;
        // The trustee can always move what it holds; the beneficiary only
        // where the escrow lets it.
        if sender != from.trustee {
            require(sender == from.beneficiary, Error::Unauthorized)?;
            require(claimable(found.settings), Error::MayNotWithdraw)?;
        }
        require(found.amount >= amount, Error::Insufficient)?;
        require(
            found.settings & setting::PARTIAL != 0 || amount == found.amount,
            Error::WholeOnly,
        )?;
        Some(found)
    };

    // ---- what happens when they arrive at `to`? ----
    let arrival = if to.is_own() {
        let account = to.trustee;
        require(w.known(account), Error::NoSuchAccount)?;
        if sender == account || from.trustee == account {
            // The account's own act (this is how a waiting transfer is
            // accepted), or funds going back to the account that already
            // held them (a transfer cancelled or sent back, an escrow
            // released): nothing to ask.
            Arrival::Balance(account)
        } else {
            match w.peek(account).state {
                State::Reject => return Err(Error::Rejected),
                State::Accept if !require_ack => Arrival::Balance(account),
                _ => {
                    // It waits: the sender holds it for the receiver.
                    let mut about = Vec::with_capacity(96 + memo.len() + data.len());
                    for a in [from, to] {
                        about.extend_from_slice(&a.trustee.to_le_bytes());
                        about.extend_from_slice(&a.beneficiary.to_le_bytes());
                        about.push(a.kind);
                        about.extend_from_slice(&a.tag.to_le_bytes());
                    }
                    about.extend_from_slice(&token.to_le_bytes());
                    // The amount too: two transfers in one transaction
                    // that differ only in it are two transfers, each to
                    // be taken or sent back by itself. (Without it they
                    // shared a tag and waited as one sum, which moves
                    // only whole.)
                    about.extend_from_slice(&amount.to_le_bytes());
                    about.push(memo.len() as u8);
                    about.extend_from_slice(memo.as_bytes());
                    about.extend_from_slice(data);
                    let tag = w.l.pending_tag(&about);
                    let waiting = Addr::tagged(sender, account, kind::PENDING, tag);
                    let found = find(&mut w, &waiting);
                    Arrival::Escrow(waiting, found, 0)
                }
            }
        }
    } else {
        // An escrow cannot acknowledge by hand, and nothing waits forever.
        require(!require_ack, Error::NoAckHere)?;
        match find(&mut w, to) {
            Some(found) => {
                if sender != to.trustee {
                    require(found.settings & setting::AUTO_DEPOSIT != 0, Error::NoDeposits)?;
                    if sender != to.beneficiary {
                        require(found.settings & setting::THIRD_PARTY != 0, Error::NoDeposits)?;
                        // As when one is opened: nobody is given something
                        // they could withdraw of a token they reject.
                        require(
                            !claimable(found.settings)
                                || w.peek(to.beneficiary).state != State::Reject,
                            Error::Rejected,
                        )?;
                    }
                }
                Arrival::Escrow(*to, Some(found), found.settings)
            }
            None => {
                require(w.known(to.beneficiary), Error::NoSuchAccount)?;
                match w.peek(to.trustee).offer(to.kind) {
                    // The trustee's standing offer opens it, on the
                    // trustee's terms, never the depositor's.
                    Some(settings) => {
                        if sender != to.trustee {
                            require(settings & setting::AUTO_DEPOSIT != 0, Error::NoDeposits)?;
                            if sender != to.beneficiary {
                                require(settings & setting::THIRD_PARTY != 0, Error::NoDeposits)?;
                                // Nobody is given something they could
                                // withdraw of a token they reject; what
                                // cannot be withdrawn (fuel) cannot be
                                // refused.
                                require(
                                    !claimable(settings)
                                        || w.peek(to.beneficiary).state != State::Reject,
                                    Error::Rejected,
                                )?;
                            }
                        }
                        Arrival::Escrow(*to, None, settings)
                    }
                    // No offer: only its trustee opens it, with the
                    // default settings.
                    None => {
                        require(sender == to.trustee, Error::NotOpen)?;
                        Arrival::Escrow(*to, None, 0)
                    }
                }
            }
        }
    };

    // ---- move them ----
    let (from_settings, from_has_row) = source.as_ref().map_or((0, false), |found| (found.settings, !found.inline));
    match source {
        None => sub_own(&mut w, from.trustee, amount)?,
        Some(found) => take(&mut w, from, found, amount)?,
    }
    let (now_at, to_settings, to_has_row) = match arrival {
        Arrival::Balance(account) => {
            add_own(&mut w, account, amount)?;
            (Addr::own(account), 0, false)
        }
        Arrival::Escrow(addr, found, settings) => {
            let in_record = put(&mut w, &addr, found, settings, amount, memo, data)?;
            (addr, found.map_or(settings, |f| f.settings), !in_record)
        }
    };
    w.finish();
    l.emit(
        readers(&[from, &now_at], &[]),
        Event::Transferred {
            token,
            from: *from,
            from_settings,
            from_has_row,
            to: now_at,
            amount,
            to_settings,
            to_has_row,
            memo: memo.into(),
            data: data.into(),
        },
    );
    Ok(None)
}

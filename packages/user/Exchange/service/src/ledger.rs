//! What one action owes the token ledger, kept in memory while the action
//! runs and settled once at its end; and THE RECOURSE RULE: what everybody
//! in a market gets when the token's issuer has taken from, frozen or
//! cancelled what the exchange holds (`DESIGN-TOKENS.md`, section 5).
//!
//! An action of the exchange is one account's, in one market. While it
//! runs, `take` and `give` only add up, per token, what the account's
//! trading balance owes the book and what the book owes it. `settle`, the
//! last thing every action does, then makes ONE `tokens.transfer` per
//! token, of the net amount, between the account's trading balance
//! `{exchange, user, 16}` and the book's address `{exchange, exchange, 17,
//! market}`. A market order across a hundred price levels is one transfer
//! in and one out: a maker's fill moves nothing in the ledger (its proceeds
//! stay in the book, accrued in the level's index, until the maker settles).
//!
//! So an action needs in the trading balance what it commits NET: the
//! unspent part of a market order's amount is never moved, and so need not
//! be there.
//!
//! Every transfer STATES THE TERMS of the address it pays into
//! (`custody::BOOK_TERMS`, `custody::FUNDS_TERMS`): the token ledger then
//! refuses it unless the row has exactly those terms, or opens with them.
//!
//! THE EXCHANGE ASSUMES A TOKEN'S ISSUER ACTS IN GOOD FAITH, and holds any
//! token that is not cancelled. What it guarantees is narrower and
//! unconditional: WHAT HAPPENS TO ONE TOKEN OF A MARKET NEVER TAKES OR
//! LOCKS THE OTHER. For each token of a book the exchange keeps its own
//! total of what the book owes (EscrowTable `balance`) and, once per token
//! and action, asks the ledger for the row (`look`: one `getEscrow`).
//!
//! WHOLE: the row is not frozen, the token is not cancelled, and the row
//! holds at least what the book owes. An action that COMMITS anything
//! (`take`: an order, a trade, a loan, liquidity; and liquidations) needs
//! both tokens of its book whole, or it is refused (`PAUSED`): nothing new
//! enters an impaired market, and nothing in it is liquidated. A
//! repayment is the one exception (`take_to_exit`): it closes a position.
//!
//! A PAYOUT (`give`) is settled by the token's state:
//! - TAKEN (the row holds less than the book owes): every claim is paid
//!   the same part of itself, what the row holds over what is still to be
//!   paid (`exchange_core::claims::part`: the part does not depend on the
//!   order of the claims); the rest is written down for the account
//!   (`Owed::short`), a claim against the token's issuer, and is paid by
//!   `collect` when the row holds everything again.
//! - CANCELLED: as taken with nothing left: all of it is written down.
//! - FROZEN (the book's row, or the account's trading balance): nothing is
//!   lost, so nothing is written down; the payout is kept for the account
//!   (`Owed::amount`) and `collect` pays it when it is unfrozen.
//! - A token WHOSE ISSUER'S SERVICE ANSWERS FOR ITS TRANSFERS (or may
//!   come to): the service could refuse the payment, and a refused call
//!   fails the whole action. So the payment is never made in an action
//!   that moves anything else: it is kept (`Owed::amount`) and paid by
//!   `collect`, a transaction of its own, which the client sends right
//!   after. A refusal fails that `collect` alone, and the row stays.
//! - otherwise it is paid.
//! The other token's payout is made in every one of these cases.
//!
//! WHAT IT COSTS. A healthy market: the one `getEscrow` per token and the
//! one transfer per token that it cost before the rule. Whether a token
//! is firm, proxied or cancelled is read from the exchange's own row
//! (`Escrow::state`, written at `create` and by `assess`), not asked. Only
//! an action that commits nothing and pays a token that is not firm asks
//! once more (`getEscrow` of the account's trading balance, for the
//! frozen bit). A cancellation is seen when somebody sends `assess`.
//!
//! WHAT THE CHECK CANNOT SEE. It compares the ledger's row with
//! EscrowTable, which `settle` moves by the very amounts it transfers, so
//! the two differ only when the token's issuer moved the row. It does not
//! catch an error of the exchange's own accounts: nothing in the service
//! adds up the relay's reserves, the vaults, the levels' offers and
//! proceeds, the stops' principal and batches, the loans' collateral and
//! surplus and what is owed, and holds the sum to EscrowTable. That sum is
//! made by the chain tests' `audit` (tests.rs), after every action of
//! `review1_tests.rs`'s seeded random sequence among others; in
//! production an internal error would leave the check passing.
//!
//! One action moves ONE account's funds (its sender's): what makers,
//! lenders, borrowers and stop owners are owed by it stays in the book
//! until each claims it in an action of its own. `settle` nonetheless
//! makes every transfer INTO a book before any out of one, so that no
//! payment could ever wait on funds the same action brings.
use crate::custody::{
    book_of, funds_of, BOOK_TERMS, FUNDS_TERMS, STATE_CANCELLED, STATE_FIRM, STATE_PROXIED,
};
use crate::tables::tables::*;
use exchange_core::claims::{part, written_down_is_due};
use psibase::services::tokens::{Orders, TransferFlags, Wrapper as Tokens};
use psibase::{AccountNumber, ServiceWrapper, Table};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

pub const PAUSED: &str = "market escrow changed externally; deposits and withdrawals paused";
pub const NOTHING_TO_COLLECT: &str = "nothing is owed to you in this token of this market";

/// A book's token as one action sees it: the exchange's own row and the
/// ledger's.
#[derive(Clone, Copy)]
pub struct Look {
    /// What the book owes in all, and what of it is written down.
    pub owed: u64,
    pub short: u64,
    pub state: u8,
    /// What the ledger's row holds (nothing, for a cancelled token).
    pub actual: u64,
    pub frozen: bool,
}

impl Look {
    pub fn cancelled(&self) -> bool {
        self.state & STATE_CANCELLED != 0
    }
    /// Nothing happened to it: commitments are taken.
    pub fn whole(&self) -> bool {
        !self.cancelled() && !self.frozen && self.actual >= self.owed
    }
}

#[derive(Default)]
struct Pending {
    /// (user's number, market, token) -> what the user owes the book, net; negative
    /// where the book owes the user.
    owed: BTreeMap<(u64, u64, u32), i128>,
    /// Markets whose whole book must be whole for this action.
    books: BTreeSet<u64>,
    /// Each (market, token) as it was found, asked at most once: nothing
    /// of the ledger moves before `settle`.
    seen: BTreeMap<(u64, u32), Look>,
}

thread_local! {
    static PENDING: RefCell<Pending> = RefCell::new(Pending::default());
}

fn cached(market: u64, token: u32) -> Escrow {
    EscrowTable::read()
        .get_index_pk()
        .get(&(market, token))
        .unwrap_or(Escrow {
            market,
            token,
            balance: 0,
            short: 0,
            state: 0,
        })
}

/// The book's token, from the exchange's row and ONE call of the ledger
/// (none for a token known to be cancelled).
pub fn look(market: u64, token: u32) -> Look {
    if let Some(known) = PENDING.with(|p| p.borrow().seen.get(&(market, token)).copied()) {
        return known;
    }
    let e = cached(market, token);
    let (actual, frozen) = if e.state & STATE_CANCELLED != 0 {
        (0, false)
    } else {
        let row = Tokens::call().getEscrow(token, book_of(market));
        (row.amount.value, row.orders.has(Orders::FROZEN))
    };
    let found = Look {
        owed: e.balance,
        short: e.short,
        state: e.state,
        actual,
        frozen,
    };
    PENDING.with(|p| p.borrow_mut().seen.insert((market, token), found));
    found
}

/// Whether the book's funds of this token are whole.
pub fn token_intact(market: u64, token: u32) -> bool {
    look(market, token).whole()
}

/// The action must not complete unless both of the book's tokens are whole.
pub fn require_book(market: u64) {
    PENDING.with(|p| p.borrow_mut().books.insert(market));
}

/// `user` commits `n` of its trading balance to the book.
pub fn take(user: AccountNumber, market: u64, token: u32, n: u64) {
    if n == 0 {
        return;
    }
    take_to_exit(user, market, token, n);
    // No new funds into a book either of whose tokens is not whole.
    PENDING.with(|p| p.borrow_mut().books.insert(market));
}

/// `user` pays `n` into the book TO CLOSE A POSITION (a repayment): taken
/// whatever state the book is in.
pub fn take_to_exit(user: AccountNumber, market: u64, token: u32, n: u64) {
    if n == 0 {
        return;
    }
    PENDING.with(|p| {
        *p.borrow_mut()
            .owed
            .entry((user.value, market, token))
            .or_default() += n as i128
    });
}

/// The book pays `n` into `user`'s trading balance.
pub fn give(user: AccountNumber, market: u64, token: u32, n: u64) {
    if n == 0 {
        return;
    }
    PENDING.with(|p| {
        *p.borrow_mut()
            .owed
            .entry((user.value, market, token))
            .or_default() -= n as i128
    });
}

/// What the book owes `user` in a token and did not pay when it fell due:
/// (kept to be paid, written down).
pub fn owed_to(user: AccountNumber, market: u64, token: u32) -> (u64, u64) {
    OwedTable::read()
        .get_index_pk()
        .get(&(user, market, token))
        .map_or((0, 0), |o| (o.amount, o.short))
}

/// What the action moved for each account and token, net: positive into
/// the book (taken from the trading balance), negative out of it.
pub type Moved = Vec<(AccountNumber, u32, i128)>;
/// What the action did not pay: account, market, token, kept to be paid,
/// written down.
pub type Held = Vec<(AccountNumber, u64, u32, u64, u64)>;

fn frozen_for(user: AccountNumber, token: u32) -> bool {
    Tokens::call()
        .getEscrow(token, funds_of(user))
        .orders
        .has(Orders::FROZEN)
}

fn pay(user: AccountNumber, market: u64, token: u32, amount: u64) {
    Tokens::call().transfer(
        token,
        book_of(market),
        funds_of(user),
        amount.into(),
        "exchange settlement".into(),
        vec![],
        TransferFlags::NONE,
        FUNDS_TERMS,
    );
}

fn keep(user: AccountNumber, market: u64, token: u32, kept: u64, short: u64) {
    if kept == 0 && short == 0 {
        return;
    }
    let table = OwedTable::read_write();
    let mut row = table
        .get_index_pk()
        .get(&(user, market, token))
        .unwrap_or(Owed {
            owner: user,
            market,
            token,
            amount: 0,
            short: 0,
        });
    row.amount = row.amount.checked_add(kept).expect("owed amount");
    row.short = row.short.checked_add(short).expect("owed amount");
    table.put(&row).unwrap();
}

/// Makes the checks and the transfers the action owes, and forgets them.
/// Every action ends with this; an action that fails here fails whole.
pub fn settle() -> (Moved, Held) {
    let pending = PENDING.with(|p| core::mem::take(&mut *p.borrow_mut()));
    PENDING.with(|p| p.borrow_mut().seen = pending.seen.clone());
    for market in &pending.books {
        let m = MarketTable::read()
            .get_index_pk()
            .get(market)
            .expect("unknown market");
        assert!(
            token_intact(m.id, m.base) && token_intact(m.id, m.quote),
            "{}",
            PAUSED
        );
    }
    // An action that commits nothing is an exit: it is settled token by
    // token, whatever state each is in.
    let exit = pending.books.is_empty();
    let movements = pending.owed.values().filter(|net| **net != 0).count();
    // (book total, written down) changes per (market, token).
    let mut totals: BTreeMap<(u64, u32), (i128, u64)> = BTreeMap::new();
    let mut moved = Moved::new();
    let mut held = Held::new();
    // Into the books first, then out of them (see the module's text).
    for inward in [true, false] {
        for (&(user, market, token), &net) in &pending.owed {
            if net == 0 || (net > 0) != inward {
                continue;
            }
            let account = AccountNumber::new(user);
            let amount = u64::try_from(net.unsigned_abs()).expect("ledger amount");
            let seen = look(market, token);
            let change = totals.entry((market, token)).or_default();
            if inward {
                // A repayment in a token that no longer exists: nothing
                // can be paid and nothing of it is worth being owed; the
                // position closes all the same.
                if !(exit && seen.cancelled()) {
                    Tokens::call().transfer(
                        token,
                        funds_of(account),
                        book_of(market),
                        amount.into(),
                        "exchange commitment".into(),
                        vec![],
                        TransferFlags::NONE,
                        BOOK_TERMS,
                    );
                    moved.push((account, token, net));
                }
                change.0 += net;
                continue;
            }
            // (A commitment found the book whole: the first three cannot be.)
            let (now, kept, short) = if seen.cancelled() {
                (0, 0, amount)
            } else if seen.frozen
                || (exit && seen.state & STATE_FIRM == 0 && frozen_for(account, token))
            {
                (0, amount, 0)
            } else if seen.state & STATE_PROXIED != 0 && movements > 1 {
                (0, amount, 0)
            } else {
                let (now, short) = part(amount, seen.actual, seen.owed, seen.short);
                (now, 0, short)
            };
            if now > 0 {
                pay(account, market, token, now);
                moved.push((account, token, -(now as i128)));
                change.0 -= now as i128;
            }
            if kept > 0 || short > 0 {
                keep(account, market, token, kept, short);
                held.push((account, market, token, kept, short));
                change.1 += short;
            }
        }
    }
    PENDING.with(|p| p.borrow_mut().seen.clear());
    for ((market, token), (net, short)) in totals {
        if net == 0 && short == 0 {
            continue;
        }
        let mut e = cached(market, token);
        e.balance = u64::try_from(e.balance as i128 + net).expect("market escrow range");
        e.short = e.short.checked_add(short).expect("market escrow range");
        EscrowTable::read_write().put(&e).unwrap();
    }
    (moved, held)
}

/// Pays `user` what the book owes it in a token and can pay now: what was
/// kept (its part, if the row holds less than the book owes; nothing while
/// the row or the user's trading balance is frozen), and what was written
/// down once the row holds everything again. Answers (paid, written down
/// by this payment). Fails where nothing can be paid.
pub fn collect(user: AccountNumber, market: u64, token: u32) -> (u64, u64) {
    let table = OwedTable::read_write();
    let mut row = table
        .get_index_pk()
        .get(&(user, market, token))
        .unwrap_or_else(|| psibase::abort_message(NOTHING_TO_COLLECT));
    let seen = look(market, token);
    PENDING.with(|p| p.borrow_mut().seen.clear());
    assert!(
        !seen.cancelled()
            && !seen.frozen
            && (seen.state & STATE_FIRM != 0 || !frozen_for(user, token)),
        "{}",
        PAUSED
    );
    let mut e = cached(market, token);
    // What was kept, as any claim is paid.
    let (now, short) = part(row.amount, seen.actual, seen.owed, seen.short);
    row.amount = 0;
    row.short += short;
    e.short += short;
    e.balance -= now;
    // What was written down, when everything is there again.
    let mut back = 0;
    if written_down_is_due(seen.actual, seen.owed) {
        back = row.short;
        row.short = 0;
        e.short -= back;
        e.balance -= back;
    }
    assert!(now + back > 0, "{}", PAUSED);
    pay(user, market, token, now + back);
    if row.short == 0 {
        table.erase(&(user, market, token));
    } else {
        table.put(&row).unwrap();
    }
    EscrowTable::read_write().put(&e).unwrap();
    (now + back, short)
}

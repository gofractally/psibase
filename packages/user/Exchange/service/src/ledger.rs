//! What one action owes the token ledger, kept in memory while the action
//! runs and settled once at its end.
//!
//! An action of the exchange is one account's, in one market. While it
//! runs, `take` and `give` only add up, per token, what the account's
//! trading balance owes the book and what the book owes it. `settle`, the
//! last thing every action does, then makes ONE `tokens2.transfer` per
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
//! The first payment into a book opens its row on the stated terms (the
//! exchange offers nothing for kind 17: only its own transfer opens one);
//! the first payment of a token to a user opens the trading balance under
//! the exchange's offer for kind 16.
//!
//! WHETHER A BOOK'S FUNDS ARE WHOLE is asked here too, once per token and
//! action (`token_intact`): the ledger's row is not frozen and holds what
//! the book's accounts say (EscrowTable), and, in a book that is not of
//! firm tokens, the token is not cancelled. An action that committed
//! anything needs the whole book to be whole; one that only paid out needs
//! the tokens it paid.
//!
//! A PAYOUT THE LEDGER CANNOT MAKE IS KEPT, NOT LOST WITH THE OTHER ONE. An
//! action that only pays out (a cancel, a stop's claim) may pay two tokens.
//! Where one of them cannot be paid (its book row was taken from or frozen
//! by the token's issuer, the token was cancelled, or the user's trading
//! balance of it is frozen) and the other can, the other IS paid and the
//! first is written down as owed to the user (OwedTable), who takes it
//! with `collect` when the token is whole again. So what an issuer does to
//! one token of a book never locks the other token in it. An action none of
//! whose payouts can be made fails as before (`PAUSED`).
//!
//! WHAT THE CHECK CAN AND CANNOT SEE. It compares the ledger's row of a
//! book with EscrowTable, the exchange's own running total. EscrowTable is
//! moved by `settle` with the very amounts it transfers, so the two differ
//! only when somebody else changed the row: the token's issuer, by its
//! right to take from (or pay into) any address of its token. Nobody else
//! can: the row has no third-party bit and the exchange is both its
//! parties. A FIRM token's issuer has given that right up for good, so in a
//! book of firm tokens the check can find nothing; it is kept there as the
//! cheap assertion it is. It does not catch an error of the exchange's own
//! accounts: nothing in the service adds up the relay's reserves, the
//! vaults, the levels' offers and proceeds, the stops' principal and
//! batches, the loans' collateral and surplus and what is owed, and holds
//! the sum to EscrowTable. That sum is made by the chain tests' `audit`
//! (tests.rs), after every action of `review1_tests.rs`'s seeded random
//! sequence among others; in production an internal error would leave the
//! check passing.
//!
//! One action moves ONE account's funds (its sender's): what makers,
//! lenders, borrowers and stop owners are owed by it stays in the book
//! until each claims it in an action of its own. `settle` nonetheless
//! makes every transfer INTO a book before any out of one, so that no
//! payment could ever wait on funds the same action brings.
use crate::custody::{book_of, funds_of, BOOK_TERMS, FUNDS_TERMS};
use crate::tables::tables::*;
use psibase::services::tokens2::{Wrapper as Tokens, FROZEN};
use psibase::{AccountNumber, ServiceWrapper, Table};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

pub const PAUSED: &str = "market escrow changed externally; deposits and withdrawals paused";

#[derive(Default)]
struct Pending {
    /// (user's number, market, token) -> what the user owes the book, net; negative
    /// where the book owes the user.
    owed: BTreeMap<(u64, u64, u32), i128>,
    /// Markets whose whole book must be intact for this action.
    books: BTreeSet<u64>,
    /// Whether the ledger holds what the book's accounts say, asked at
    /// most once per (market, token): nothing of the ledger moves before
    /// `settle`, so the answer holds for the whole action.
    intact: BTreeMap<(u64, u32), bool>,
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
        })
}

/// Whether the book is of firm tokens (decided when the market was made;
/// a firm token stays firm).
fn firm(market: u64) -> bool {
    MarketTable::read().get_index_pk().get(&market).is_some_and(|m| m.margin_enabled == Some(true))
}

/// Whether the book's funds of this token are whole: the ledger's row is
/// not frozen and holds what the book's accounts say (EscrowTable), and
/// the token, where it could be, is not cancelled. They differ only by an
/// act of the token's issuer.
pub fn token_intact(market: u64, token: u32) -> bool {
    if let Some(known) = PENDING.with(|p| p.borrow().intact.get(&(market, token)).copied()) {
        return known;
    }
    let held = Tokens::call().getEscrow(token, book_of(market));
    let intact = held.amount.value == cached(market, token).balance
        && held.orders & FROZEN == 0
        && (firm(market) || Tokens::call().getToken(token).is_some_and(|t| t.cancelled == 0));
    PENDING.with(|p| p.borrow_mut().intact.insert((market, token), intact));
    intact
}

/// Whether a payout of `token` from the book to `user`'s trading balance
/// can be made now: the book's funds of it are whole, and the issuer has
/// not frozen the user's trading balance (asked only where the token is
/// not firm: nobody freezes an address of a firm token).
fn payable(user: AccountNumber, market: u64, token: u32) -> bool {
    token_intact(market, token)
        && (firm(market) || Tokens::call().getEscrow(token, funds_of(user)).orders & FROZEN == 0)
}

/// The action must not complete unless both of the book's tokens are intact.
pub fn require_book(market: u64) {
    PENDING.with(|p| p.borrow_mut().books.insert(market));
}

/// `user` commits `n` of its trading balance to the book.
pub fn take(user: AccountNumber, market: u64, token: u32, n: u64) {
    if n == 0 {
        return;
    }
    PENDING.with(|p| {
        let mut p = p.borrow_mut();
        *p.owed.entry((user.value, market, token)).or_default() += n as i128;
        // No new funds into a book either of whose tokens is short.
        p.books.insert(market);
    });
}

/// The book pays `n` into `user`'s trading balance.
pub fn give(user: AccountNumber, market: u64, token: u32, n: u64) {
    if n == 0 {
        return;
    }
    PENDING.with(|p| {
        let mut p = p.borrow_mut();
        *p.owed.entry((user.value, market, token)).or_default() -= n as i128;
    });
}

/// What the book owes `user` in a token that could not be paid when it
/// fell due (see the module's text).
pub fn owed_to(user: AccountNumber, market: u64, token: u32) -> u64 {
    OwedTable::read().get_index_pk().get(&(user, market, token)).map_or(0, |o| o.amount)
}

/// What the action moved for each account and token, net: positive into
/// the book (taken from the trading balance), negative out of it.
pub type Moved = Vec<(AccountNumber, u32, i128)>;
/// What the action could not pay and wrote down as owed: account, market,
/// token, amount.
pub type Held = Vec<(AccountNumber, u64, u32, u64)>;

/// Makes the checks and the transfers the action owes, and forgets them.
/// Every action ends with this; an action that fails here fails whole.
pub fn settle() -> (Moved, Held) {
    let pending = PENDING.with(|p| core::mem::take(&mut *p.borrow_mut()));
    PENDING.with(|p| p.borrow_mut().intact = pending.intact.clone());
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
    // The payouts that cannot be made now. An action that committed funds
    // had its whole book checked above, and is not an exit: whatever it
    // cannot pay fails it in the ledger's own words.
    let mut unpaid: BTreeSet<(u64, u64, u32)> = BTreeSet::new();
    if pending.books.is_empty() {
        let mut paid = 0;
        for (&(user, market, token), &net) in &pending.owed {
            if net >= 0 {
                continue;
            }
            if payable(AccountNumber::new(user), market, token) {
                paid += 1;
            } else {
                unpaid.insert((user, market, token));
            }
        }
        assert!(unpaid.is_empty() || paid > 0, "{}", PAUSED);
    }
    PENDING.with(|p| p.borrow_mut().intact.clear());
    let mut totals: BTreeMap<(u64, u32), i128> = BTreeMap::new();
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
            if unpaid.contains(&(user, market, token)) {
                // Kept in the book, in the user's name, until the token
                // is whole again (`collect`).
                let table = OwedTable::read_write();
                let before = table.get_index_pk().get(&(account, market, token)).map_or(0, |o| o.amount);
                let total = before.checked_add(amount).expect("owed amount");
                table.put(&Owed { owner: account, market, token, amount: total }).unwrap();
                held.push((account, market, token, amount));
                continue;
            }
            let (from, to, terms, memo) = if inward {
                (funds_of(account), book_of(market), BOOK_TERMS, "exchange commitment")
            } else {
                (book_of(market), funds_of(account), FUNDS_TERMS, "exchange settlement")
            };
            Tokens::call().transfer(token, from, to, amount.into(), memo.into(), vec![], 0, terms);
            *totals.entry((market, token)).or_default() += net;
            moved.push((account, token, net));
        }
    }
    for ((market, token), net) in totals {
        if net == 0 {
            continue;
        }
        let mut e = cached(market, token);
        let balance = e.balance as i128 + net;
        e.balance = u64::try_from(balance).expect("market escrow range");
        EscrowTable::read_write().put(&e).unwrap();
    }
    (moved, held)
}

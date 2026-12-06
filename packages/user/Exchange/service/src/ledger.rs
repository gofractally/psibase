//! What one action owes the token ledger, kept in memory while the action
//! runs and settled once at its end.
//!
//! An action of the exchange is one account's, in one market. While it
//! runs, `take` and `give` only add up, per token, what the account's
//! trading balance owes the book and what the book owes it. `settle`, the
//! last thing every action does, then makes ONE `tokens2.transfer` per
//! token, of the net amount, between `exchange.<user>.16` and the book's
//! escrow. A market order across a hundred price levels is one transfer in
//! and one out: a maker's fill moves nothing in the ledger (its proceeds
//! stay in the book, accrued in the level's index, until the maker settles).
//!
//! So an action needs in the trading balance what it commits NET: the
//! unspent part of a market order's amount is never moved, and so need not
//! be there.
//!
//! The per-token check of a book's funds (see `service::require_book`) is
//! made here too, once per token and action: an action that committed
//! anything needs the whole book to be what its accounts say; one that
//! only paid out needs the tokens it paid in.
//!
//! WHAT THAT CHECK CAN AND CANNOT SEE. It compares the ledger's escrow of
//! a book with EscrowTable, the exchange's own running total. EscrowTable
//! is moved by `settle` with the very amounts it transfers, so the two
//! differ only when somebody else changed the escrow: the token's issuer,
//! by a recall (nobody else can: the escrow is one-way and takes deposits
//! from its trustee alone). The check therefore catches an EXTERNAL change
//! and nothing else. It does not catch an error of the exchange's own
//! accounts: nothing in the service adds up the relay's reserves, the
//! vaults, the levels' offers and proceeds, the stops' principal and
//! batches and the loans' collateral and surplus and holds the sum to
//! EscrowTable. That sum is made by the chain tests' `audit` (tests.rs),
//! after every action of `review1_tests.rs`'s seeded random sequence among
//! others; in production an internal error would leave the check passing.
//!
//! One action moves ONE account's funds (its sender's): what makers,
//! lenders, borrowers and stop owners are owed by it stays in the book
//! until each claims it in an action of its own. `settle` nonetheless
//! makes every transfer INTO a book before any out of one, so that no
//! payment could ever wait on funds the same action brings.
use crate::custody::{book_of, funds_of};
use crate::tables::tables::*;
use psibase::services::tokens2::Wrapper as Tokens;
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
    /// (market, token) that must be intact: something was paid in it.
    tokens: BTreeSet<(u64, u32)>,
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

/// Whether the ledger holds, in the book's escrow of this token, what the
/// book's accounts say (EscrowTable). They differ only if the token's
/// issuer recalled from the escrow.
pub fn token_intact(market: u64, token: u32) -> bool {
    if let Some(known) = PENDING.with(|p| p.borrow().intact.get(&(market, token)).copied()) {
        return known;
    }
    let held = Tokens::call().getEscrow(token, book_of(market)).value;
    let intact = held == cached(market, token).balance;
    PENDING.with(|p| p.borrow_mut().intact.insert((market, token), intact));
    intact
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
        p.tokens.insert((market, token));
    });
}

/// What the action moved for each account and token, net: positive into
/// the book (taken from the trading balance), negative out of it.
pub type Moved = Vec<(AccountNumber, u32, i128)>;

/// Makes the checks and the transfers the action owes, and forgets them.
/// Every action ends with this; an action that fails here fails whole.
pub fn settle() -> Moved {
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
    for (market, token) in &pending.tokens {
        assert!(token_intact(*market, *token), "{}", PAUSED);
    }
    PENDING.with(|p| p.borrow_mut().intact.clear());
    let mut totals: BTreeMap<(u64, u32), i128> = BTreeMap::new();
    let mut moved = Moved::new();
    // Into the books first, then out of them (see the module's text).
    for inward in [true, false] {
        for (&(user, market, token), &net) in &pending.owed {
            if net == 0 || (net > 0) != inward {
                continue;
            }
            let user = AccountNumber::new(user);
            let amount = u64::try_from(net.unsigned_abs()).expect("ledger amount");
            let (from, to, memo) = if inward {
                (funds_of(user), book_of(market), "exchange commitment")
            } else {
                (book_of(market), funds_of(user), "exchange settlement")
            };
            Tokens::call().transfer(token, from, to, amount.into(), memo.into(), vec![], false);
            *totals.entry((market, token)).or_default() += net;
            moved.push((user, token, net));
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
    moved
}

//! A small Tokens ledger: what tokens-contract.md sections A and B say `ex`
//! relies on, and no more. Amounts sit at addresses; one `transfer` moves
//! them; the caller must be a party the row's terms let withdraw.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

pub const EX: &str = "ex";
/// Tokens: a precision is at most 8.
pub const MAX_PRECISION: u8 = 8;

pub mod kind {
    pub const OWN: u8 = 0;
    pub const SPOT: u8 = 16;
    pub const MARGIN: u8 = 17;
    pub const POOL: u8 = 18;
    pub const LEVEL: u8 = 19;
    /// Stage 2 (2f): shares waiting to leave a pool, and retired ones not yet burnt.
    pub const QUEUE: u8 = 21;
    pub const PAID: u8 = 22;
}

pub mod terms {
    pub const TRUSTEE: u8 = 0x01;
    pub const BENEFICIARY: u8 = 0x02;
    /// Anyone may deposit into the row (tokens-contract.md A7).
    pub const ANYONE: u8 = 0x04;
    pub const KEEP: u8 = 0x20;
    pub const SPOT: u8 = 0x23;
    pub const POOL: u8 = 0x21;
    pub const LEVEL: u8 = 0x01;
    pub const PAID: u8 = 0x21;
    /// Stage 2 (STAGES-2.md D14): only `ex` withdraws, anyone may deposit.
    pub const MARGIN: u8 = 0x25;
    pub const QUEUE: u8 = 0x21;
    /// An account's own balance: it alone withdraws; kept at zero.
    pub const OWN: u8 = 0x23;
}

pub mod flags {
    pub const UNRECALLABLE: u8 = 1;
    pub const UNFREEZABLE: u8 = 2;
    pub const UNCANCELLABLE: u8 = 4;
    pub const LISTABLE: u8 = 7;
    pub const PROXY_TRANSFER: u8 = 1;
    pub const PROXY_ACCEPT: u8 = 2;
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub struct Address {
    pub trustee: String,
    pub beneficiary: String,
    pub kind: u8,
    pub tag: u64,
}

impl Address {
    pub fn wallet(a: &str) -> Address {
        Address {
            trustee: a.into(),
            beneficiary: a.into(),
            kind: kind::OWN,
            tag: 0,
        }
    }
    pub fn spot(a: &str) -> Address {
        Address {
            trustee: EX.into(),
            beneficiary: a.into(),
            kind: kind::SPOT,
            tag: 0,
        }
    }
    pub fn pool(market: u32) -> Address {
        Address {
            trustee: EX.into(),
            beneficiary: EX.into(),
            kind: kind::POOL,
            tag: market as u64,
        }
    }
    pub fn level(market: u32, side: u8, rank: u32) -> Address {
        Address {
            trustee: EX.into(),
            beneficiary: EX.into(),
            kind: kind::LEVEL,
            tag: (market as u64) << 32 | (side as u64) << 24 | rank as u64,
        }
    }
    pub fn paid(market: u32) -> Address {
        Address {
            trustee: EX.into(),
            beneficiary: EX.into(),
            kind: kind::PAID,
            tag: market as u64,
        }
    }
    /// Stage 2: the person's margin account of a market, a row per token of the pair.
    pub fn margin(a: &str, market: u32) -> Address {
        Address {
            trustee: EX.into(),
            beneficiary: a.into(),
            kind: kind::MARGIN,
            tag: market as u64,
        }
    }
    /// Stage 2: the exit queue of a market, in its share token.
    pub fn queue(market: u32) -> Address {
        Address {
            trustee: EX.into(),
            beneficiary: EX.into(),
            kind: kind::QUEUE,
            tag: market as u64,
        }
    }
    pub fn is_margin(&self) -> bool {
        self.trustee == EX && self.kind == kind::MARGIN
    }
    pub fn issuer() -> Address {
        Address::wallet(EX)
    }
    /// The market a pool, level or paid row belongs to.
    pub fn market(&self) -> Option<u32> {
        match self.kind {
            kind::POOL | kind::PAID if self.trustee == EX => Some(self.tag as u32),
            kind::LEVEL if self.trustee == EX => Some((self.tag >> 32) as u32),
            _ => None,
        }
    }
    pub fn is_spot(&self) -> bool {
        self.trustee == EX && self.kind == kind::SPOT
    }
    pub fn parse(s: &str) -> Option<Address> {
        let mut it = s.split('.');
        let a = Address {
            trustee: it.next()?.into(),
            beneficiary: it.next()?.into(),
            kind: it.next()?.parse().ok()?,
            tag: it.next()?.parse().ok()?,
        };
        if it.next().is_some() {
            return None;
        }
        Some(a)
    }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "{}.{}.{}.{}",
            self.trustee, self.beneficiary, self.kind, self.tag
        )
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Token {
    pub precision: u8,
    pub flags: u8,
    pub may_proxy: u8,
    pub issuer: String,
    /// Everything issued and not burnt.
    pub supply: u128,
    /// The issuer keeps holder records and denied `ex`: `accept` is refused.
    pub denies_ex: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Row {
    pub amount: u64,
    pub terms: u8,
    pub frozen: bool,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Ledger {
    pub tokens: BTreeMap<u32, Token>,
    pub rows: BTreeMap<(Address, u32), Row>,
    /// Tokens `ex` accepted (A9).
    pub accepted: BTreeSet<u32>,
    /// Accounts that set "reject" on a token: a third party cannot pay their own balance.
    pub reject: BTreeSet<(String, u32)>,
}

impl Ledger {
    pub fn balance(&self, a: &Address, token: u32) -> u64 {
        self.rows.get(&(a.clone(), token)).map_or(0, |r| r.amount)
    }
    pub fn row(&self, a: &Address, token: u32) -> Option<&Row> {
        self.rows.get(&(a.clone(), token))
    }
    pub fn next_token(&self) -> u32 {
        self.tokens.keys().next_back().map_or(1, |t| t + 1)
    }
    /// Tokens' own rules of creating a token, so that no vector is written
    /// that the real Tokens cannot play: precision at most 8; a token that
    /// may be proxied keeps take, freeze and cancel (none of the three
    /// settings).
    pub fn create(&mut self, id: u32, token: Token) -> Result<(), String> {
        if token.precision > MAX_PRECISION {
            return Err(format!(
                "token {id}: precision {} (Tokens allows at most {MAX_PRECISION})",
                token.precision
            ));
        }
        if token.may_proxy != 0 && token.flags & flags::LISTABLE != 0 {
            return Err(format!("token {id}: a proxied token keeps take, freeze and cancel (flags {} with mayProxy {})", token.flags, token.may_proxy));
        }
        self.tokens.insert(id, token);
        Ok(())
    }
    /// Test set-up: an amount appears at an address (it is issued there).
    /// A token's whole supply fits a u64, as in Tokens.
    pub fn issue(&mut self, a: &Address, token: u32, amount: u64, terms: u8) -> Result<(), String> {
        let t = self
            .tokens
            .get_mut(&token)
            .ok_or(format!("fund: no token {token}"))?;
        if t.supply + amount as u128 > u64::MAX as u128 {
            return Err(format!("token {token}: max issued supply exceeded"));
        }
        t.supply += amount as u128;
        let row = self.rows.entry((a.clone(), token)).or_insert(Row {
            amount: 0,
            terms,
            frozen: false,
        });
        row.amount += amount;
        Ok(())
    }
    /// `issue`, for tests that know it fits.
    pub fn fund(&mut self, a: &Address, token: u32, amount: u64, terms: u8) {
        self.issue(a, token, amount, terms).expect("fund");
    }
    /// `accept(token)` by `ex`.
    pub fn accept(&mut self, token: u32) -> Result<(), String> {
        if self.accepted.contains(&token) {
            return Ok(());
        }
        if self.tokens[&token].denies_ex {
            return Err("HolderRejected".into());
        }
        self.accepted.insert(token);
        Ok(())
    }
    /// The trustee opens a row empty.
    pub fn open(&mut self, a: &Address, token: u32, terms: u8) -> Result<(), String> {
        if a.trustee == EX && !self.accepted.contains(&token) {
            return Err("NotAccepted".into());
        }
        self.rows.entry((a.clone(), token)).or_insert(Row {
            amount: 0,
            terms,
            frozen: false,
        });
        Ok(())
    }
    /// One transfer, called by `caller`. `terms` are those stated for the
    /// destination (used when the transfer opens it).
    pub fn transfer(
        &mut self,
        caller: &str,
        token: u32,
        from: &Address,
        to: &Address,
        amount: u64,
        terms: u8,
    ) -> Result<(), String> {
        if !self.tokens.contains_key(&token) {
            return Err("NoToken".into());
        }
        let src = *self
            .rows
            .get(&(from.clone(), token))
            .ok_or("insufficient funds")?;
        let may = if from.kind == kind::OWN {
            caller == from.trustee
        } else {
            (caller == from.trustee && src.terms & terms::TRUSTEE != 0)
                || (caller == from.beneficiary && src.terms & terms::BENEFICIARY != 0)
        };
        if !may {
            return Err("MayNotWithdraw".into());
        }
        if src.frozen {
            return Err("Frozen".into());
        }
        if src.amount < amount {
            return Err("insufficient funds".into());
        }
        match self.rows.get(&(to.clone(), token)) {
            Some(dst) => {
                if dst.frozen {
                    return Err("Frozen".into());
                }
                if to.kind == kind::OWN {
                    if caller != to.trustee && self.reject.contains(&(to.trustee.clone(), token)) {
                        return Err("Rejected".into());
                    }
                } else {
                    if caller != to.trustee
                        && caller != to.beneficiary
                        && dst.terms & terms::ANYONE == 0
                    {
                        return Err("NoDeposits".into());
                    }
                    if caller == to.trustee && terms != dst.terms {
                        return Err("TermsDiffer".into());
                    }
                }
                if dst.amount.checked_add(amount).is_none() {
                    return Err("overflow".into());
                }
            }
            None => {
                if to.kind == kind::OWN {
                    if caller != to.trustee && self.reject.contains(&(to.trustee.clone(), token)) {
                        return Err("Rejected".into());
                    }
                } else if caller != to.trustee {
                    return Err("NotOpen".into());
                } else if to.trustee == EX && !self.accepted.contains(&token) {
                    return Err("NotAccepted".into());
                }
            }
        }
        let key = (from.clone(), token);
        let left = src.amount - amount;
        if left == 0 && src.terms & terms::KEEP == 0 {
            self.rows.remove(&key);
        } else {
            self.rows.get_mut(&key).unwrap().amount = left;
        }
        let stated = if to.kind == kind::OWN {
            terms::OWN
        } else {
            terms
        };
        self.rows
            .entry((to.clone(), token))
            .or_insert(Row {
                amount: 0,
                terms: stated,
                frozen: false,
            })
            .amount += amount;
        Ok(())
    }
    /// The issuer `ex` mints into its own balance.
    pub fn mint(&mut self, token: u32, amount: u64) {
        self.fund(&Address::issuer(), token, amount, terms::OWN);
    }
    /// The issuer `ex` burns from its own balance.
    pub fn burn(&mut self, token: u32, amount: u64) -> Result<(), String> {
        let row = self
            .rows
            .get_mut(&(Address::issuer(), token))
            .ok_or("insufficient funds")?;
        row.amount = row.amount.checked_sub(amount).ok_or("insufficient funds")?;
        self.tokens.get_mut(&token).unwrap().supply -= amount as u128;
        Ok(())
    }
    /// Everything of a token, over all rows.
    pub fn total(&self, token: u32) -> u128 {
        self.rows
            .iter()
            .filter(|((_, t), _)| *t == token)
            .map(|(_, r)| r.amount as u128)
            .sum()
    }
}

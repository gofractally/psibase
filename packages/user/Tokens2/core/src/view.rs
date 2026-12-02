//! One reader's picture of the ledger.
//!
//! A view is started by a query ([`snapshot`]) and kept current by
//! applying the events the reader is sent ([`View::apply`]). It holds what
//! this reader may see: for each token it has anything in, what it can
//! spend, the totals it holds for others and that are held for it, and its
//! state for the token; every escrow it is the beneficiary of; the
//! transfers it sent that still wait; and the public details of every
//! token those mention.
//!
//! Escrows the reader is only the trustee of (an exchange's customers) are
//! not listed: they are the reader's "held for others" total. The
//! exception is a waiting transfer the reader sent, which it can take back.
//!
//! Applying an event only adds, subtracts, replaces and removes. It never
//! decides anything the service decided: where a transfer came to rest is
//! told by the event.

use crate::events::Event;
use crate::ledger::{claimable, Addr, LedgerRead};
use crate::wire::{Reader, Writer};
use crate::{setting, Account, Amount, Hash, Nid, State, Tid};
use std::collections::{BTreeMap, BTreeSet};

/// The public details of a token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenInfo {
    pub precision: u8,
    pub flags: u8,
    pub nft: Nid,
    pub issued: Amount,
    pub burned: Amount,
    pub max_issued: Amount,
    pub icon: Option<Hash>,
    /// The symbol on the token, as an account number; 0 for none.
    pub symbol: Account,
}

/// The reader's own figures for one token.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Holding {
    pub own: Amount,
    pub held_for_others: Amount,
    pub held_for_me: Amount,
    pub state: State,
}

impl Holding {
    fn is_empty(&self) -> bool {
        *self == Holding::default()
    }
}

/// An escrow as the reader sees it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Escrow {
    pub amount: Amount,
    pub settings: u8,
    pub memo: String,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct View {
    /// Whose view this is; 0 for a reader who is not signed in, who sees
    /// only what is public.
    pub me: Account,
    /// The newest block whose events the view has taken, or, with none
    /// taken yet, the block it was read at. A block's events may come in
    /// several parts (the node sends them a transaction at a time), so
    /// the view may be part of the way through this block.
    pub block: u32,
    /// The block the view was read at, by a query. That block is in the
    /// view whole; events are taken only of the blocks after it.
    pub since: u32,
    /// How many movements that name the reader the view has taken since
    /// it was read. Each is an entry in the reader's stored history,
    /// whether or not it changed a figure here: funds moved between two
    /// holdings of one trustee change none. Whoever shows the history
    /// beside the view reads it again when this changes.
    pub moves: u32,
    /// The tokens something below mentions, and any the reader asked to
    /// watch.
    pub tokens: BTreeMap<Tid, TokenInfo>,
    /// Tokens kept in `tokens` whether or not anything mentions them: a
    /// page showing a token's details watches it.
    pub watched: BTreeSet<Tid>,
    /// The reader's figures for each token it has anything in or has
    /// said something about.
    pub holdings: BTreeMap<Tid, Holding>,
    /// The escrows the reader is the beneficiary of, and the waiting
    /// transfers it sent.
    pub escrows: BTreeMap<(Tid, Addr), Escrow>,
}

fn token_info<L: LedgerRead>(l: &L, id: Tid) -> Option<TokenInfo> {
    let t = l.token(id)?;
    Some(TokenInfo {
        precision: t.precision,
        flags: t.flags,
        nft: t.nft,
        issued: t.issued,
        burned: t.burned,
        max_issued: t.max_issued,
        icon: l.icon(id),
        symbol: t.symbol,
    })
}

/// The query: everything `me` may see, as of `block`. `watched` are
/// tokens the reader wants the details of regardless.
pub fn snapshot<L: LedgerRead>(l: &L, me: Account, block: u32, watched: &BTreeSet<Tid>) -> View {
    let mut view = View { me, block, since: block, watched: watched.clone(), ..View::default() };
    if me != 0 {
        for (token, record) in l.records_of(me) {
            let holding = Holding {
                own: record.own,
                held_for_others: record.held_for_others,
                held_for_me: record.held_for_me,
                state: record.state,
            };
            if !holding.is_empty() {
                view.holdings.insert(token, holding);
            }
            for e in &record.claimable {
                view.escrows.insert(
                    (token, Addr::escrow(e.trustee, me, e.kind)),
                    Escrow { amount: e.amount, settings: e.settings, ..Escrow::default() },
                );
            }
        }
        for (token, addr, row) in l.rows_for(me).into_iter().chain(l.pending_from(me)) {
            view.escrows.insert(
                (token, addr),
                Escrow { amount: row.amount, settings: row.settings, memo: row.memo, data: row.data },
            );
        }
    }
    for id in view.mentioned() {
        if let Some(info) = token_info(l, id) {
            view.tokens.insert(id, info);
        }
    }
    view
}

/// One token's details as of now, for [`View::supply_token`].
pub fn read_token<L: LedgerRead>(l: &L, id: Tid) -> Option<TokenInfo> {
    token_info(l, id)
}

impl View {
    /// The tokens the view must hold details of.
    pub fn mentioned(&self) -> BTreeSet<Tid> {
        let mut ids = self.watched.clone();
        ids.extend(self.holdings.keys());
        ids.extend(self.escrows.keys().map(|key| key.0));
        ids
    }

    /// Tokens the view mentions and does not hold: to be read, as of the
    /// view's block, and given to [`View::supply_token`].
    pub fn missing_tokens(&self) -> Vec<Tid> {
        self.mentioned().into_iter().filter(|id| !self.tokens.contains_key(id)).collect()
    }

    pub fn supply_token(&mut self, id: Tid, info: TokenInfo) {
        self.tokens.insert(id, info);
    }

    pub fn watch(&mut self, id: Tid) {
        self.watched.insert(id);
    }

    pub fn unwatch(&mut self, id: Tid) {
        self.watched.remove(&id);
        self.forget_unmentioned();
    }

    fn forget_unmentioned(&mut self) {
        let keep = self.mentioned();
        self.tokens.retain(|id, _| keep.contains(id));
    }

    /// Whether the view lists the escrow at `addr`: the reader is its
    /// beneficiary, or it is a waiting transfer the reader sent.
    fn lists(&self, addr: &Addr) -> bool {
        !addr.is_own()
            && (addr.beneficiary == self.me || (addr.is_pending() && addr.trustee == self.me))
    }

    fn holding(&mut self, token: Tid) -> &mut Holding {
        self.holdings.entry(token).or_default()
    }

    /// `amount` left `addr`. `false`: the view did not have that much
    /// there, so it missed something.
    fn leave(&mut self, token: Tid, addr: &Addr, amount: Amount) -> bool {
        let me = self.me;
        let mut ok = true;
        let mut sub = |have: &mut Amount| match have.checked_sub(amount) {
            Some(left) => *have = left,
            None => {
                *have = 0;
                ok = false;
            }
        };
        if addr.is_own() {
            if addr.trustee == me {
                sub(&mut self.holding(token).own);
            }
            return ok;
        }
        if addr.trustee == me {
            sub(&mut self.holding(token).held_for_others);
        }
        if self.lists(addr) {
            let settings = match self.escrows.get_mut(&(token, *addr)) {
                Some(e) => {
                    sub(&mut e.amount);
                    let settings = e.settings;
                    if e.amount == 0 && settings & setting::KEEP_ZERO == 0 {
                        self.escrows.remove(&(token, *addr));
                    }
                    Some(settings)
                }
                None => None,
            };
            match settings {
                Some(settings) => {
                    if addr.beneficiary == me && claimable(settings) {
                        sub(&mut self.holding(token).held_for_me);
                    }
                }
                None => ok = false,
            }
        }
        ok
    }

    /// `amount` arrived at `addr`, an escrow with `settings` if it is one.
    fn arrive(&mut self, token: Tid, addr: &Addr, settings: u8, amount: Amount, memo: &str, data: &[u8]) {
        let me = self.me;
        if addr.is_own() {
            if addr.trustee == me {
                self.holding(token).own += amount;
            }
            return;
        }
        if addr.trustee == me {
            self.holding(token).held_for_others += amount;
        }
        if addr.beneficiary == me && claimable(settings) {
            self.holding(token).held_for_me += amount;
        }
        if self.lists(addr) {
            let e = self.escrows.entry((token, *addr)).or_insert_with(|| Escrow {
                amount: 0,
                settings,
                memo: if addr.tag != 0 || !claimable(settings) { memo.into() } else { String::new() },
                data: if addr.tag != 0 || !claimable(settings) { data.into() } else { Vec::new() },
            });
            e.amount += amount;
        }
    }

    /// Whether events of `block` are still to be taken: it is after the
    /// block the view was read at, and not before the block the view has
    /// come to. The block the view has come to counts: its events come
    /// in parts, and the next part is not a repeat.
    pub fn takes(&self, block: u32) -> bool {
        block > self.since && block >= self.block
    }

    /// Applies events of one block, in the order they were emitted: all
    /// of the block's, or the next part of them. `false` means the view
    /// could not have been complete (an event took more than the view
    /// held): start it again from a query.
    pub fn apply_block(&mut self, block: u32, events: &[Event]) -> bool {
        let mut consistent = true;
        for event in events {
            consistent &= self.apply(event);
        }
        self.block = block;
        self.holdings.retain(|_, h| !h.is_empty());
        self.forget_unmentioned();
        consistent
    }

    /// Applies one event. Events about accounts other than `me` change
    /// nothing of mine; events about tokens the view does not hold are
    /// ignored (the token is read whole if the view comes to need it).
    pub fn apply(&mut self, event: &Event) -> bool {
        let me = self.me;
        // Whether an address is the reader's on either side: such a
        // movement is in the reader's history.
        let names = |a: &Addr| me != 0 && (a.trustee == me || a.beneficiary == me);
        let mut ok = true;
        match event {
            Event::TokenCreated { .. } | Event::OfferSet { .. } => {}
            Event::TokenFlagsSet { token, flags } => {
                if let Some(t) = self.tokens.get_mut(token) {
                    t.flags = *flags;
                }
            }
            Event::Supply { token, issued, burned } => {
                if let Some(t) = self.tokens.get_mut(token) {
                    t.issued = *issued;
                    t.burned = *burned;
                }
            }
            Event::IconSet { token, hash } => {
                if let Some(t) = self.tokens.get_mut(token) {
                    t.icon = Some(*hash);
                }
            }
            Event::IconRemoved { token } => {
                if let Some(t) = self.tokens.get_mut(token) {
                    t.icon = None;
                }
            }
            Event::SymbolSet { token, symbol } => {
                if let Some(t) = self.tokens.get_mut(token) {
                    t.symbol = *symbol;
                }
            }

            Event::Minted { token, to, amount, .. } => {
                if *to == me {
                    self.holding(*token).own += *amount;
                    self.moves = self.moves.wrapping_add(1);
                }
            }
            Event::Burned { token, account, amount, .. } => {
                if *account == me {
                    ok &= self.leave(*token, &Addr::own(me), *amount);
                    self.moves = self.moves.wrapping_add(1);
                }
            }
            Event::Recalled { token, from, amount, .. } => {
                ok &= self.leave(*token, from, *amount);
                if names(from) {
                    self.moves = self.moves.wrapping_add(1);
                }
            }
            Event::Transferred { token, from, to, amount, to_settings, memo, data } => {
                ok &= self.leave(*token, from, *amount);
                self.arrive(*token, to, *to_settings, *amount, memo, data);
                if names(from) || names(to) {
                    self.moves = self.moves.wrapping_add(1);
                }
            }
            Event::StateSet { account, token, state } => {
                if *account == me {
                    self.holding(*token).state = *state;
                }
            }
        }
        ok
    }
}

/// The view as bytes, so that whoever holds it between two calls (a page,
/// the device's storage) need not understand it.
impl View {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut w = Writer::new();
        w.u8(8).u64(self.me).u32(self.block).u32(self.since).u32(self.moves);
        w.u32(self.tokens.len() as u32);
        for (id, t) in &self.tokens {
            w.u32(*id).u8(t.precision).u8(t.flags).u32(t.nft).u64(t.issued).u64(t.burned);
            w.u64(t.max_issued);
            match &t.icon {
                Some(hash) => w.u8(1).hash(hash),
                None => w.u8(0),
            };
            w.u64(t.symbol);
        }
        w.u32(self.watched.len() as u32);
        for id in &self.watched {
            w.u32(*id);
        }
        w.u32(self.holdings.len() as u32);
        for (token, h) in &self.holdings {
            w.u32(*token).u64(h.own).u64(h.held_for_others).u64(h.held_for_me).u8(h.state as u8);
        }
        w.u32(self.escrows.len() as u32);
        for ((token, a), e) in &self.escrows {
            w.u32(*token).u64(a.trustee).u64(a.beneficiary).u8(a.kind).u128(a.tag);
            w.u64(e.amount).u8(e.settings).str(&e.memo).bytes(&e.data);
        }
        w.0
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<View> {
        let mut r = Reader(bytes);
        if r.u8()? != 8 {
            return None;
        }
        let mut v =
            View { me: r.u64()?, block: r.u32()?, since: r.u32()?, moves: r.u32()?, ..View::default() };
        for _ in 0..r.u32()? {
            let id = r.u32()?;
            let info = TokenInfo {
                precision: r.u8()?,
                flags: r.u8()?,
                nft: r.u32()?,
                issued: r.u64()?,
                burned: r.u64()?,
                max_issued: r.u64()?,
                icon: match r.u8()? {
                    0 => None,
                    1 => Some(r.hash()?),
                    _ => return None,
                },
                symbol: r.u64()?,
            };
            v.tokens.insert(id, info);
        }
        for _ in 0..r.u32()? {
            v.watched.insert(r.u32()?);
        }
        for _ in 0..r.u32()? {
            let token = r.u32()?;
            let holding = Holding {
                own: r.u64()?,
                held_for_others: r.u64()?,
                held_for_me: r.u64()?,
                state: State::from_u8(r.u8()?)?,
            };
            v.holdings.insert(token, holding);
        }
        for _ in 0..r.u32()? {
            let token = r.u32()?;
            let addr = Addr { trustee: r.u64()?, beneficiary: r.u64()?, kind: r.u8()?, tag: r.u128()? };
            let escrow = Escrow { amount: r.u64()?, settings: r.u8()?, memo: r.str()?, data: r.bytes()? };
            v.escrows.insert((token, addr), escrow);
        }
        r.end()?;
        Some(v)
    }
}

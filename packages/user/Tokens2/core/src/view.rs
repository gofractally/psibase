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
//!
//! A view does not hold all an account has, however much that is. Each of
//! its four lists (the records, the escrows with rows of their own, the
//! transfers that wait for the reader, the transfers the reader sent) is
//! read a page at a time, in the order of its key, and the view knows how
//! far each reaches ([`Reach`]). An event about a row inside that stretch
//! is applied (a row that is absent there was absent, so a new one starts
//! from nothing); an event about a row past it changes nothing here, and
//! whoever shows the list says that there is more.

use crate::events::Event;
use crate::ledger::{claimable, held_key, Addr, HeldKey, LedgerRead, Slice, WaitKey};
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

/// How many rows of each list a view is started with.
pub const PAGE: usize = 100;

/// How far each of a view's lists reaches. `None`: to the end of the
/// list, so the view holds all of it. `Some(key)`: through that key, with
/// more after it that the view does not hold.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Reach {
    /// The reader's records, by token. A record carries the reader's
    /// figures for the token and the escrows kept in it.
    pub holdings: Option<Tid>,
    /// The escrows with rows of their own that are held for the reader.
    pub held: Option<HeldKey>,
    /// The transfers that wait for the reader, by token, sender, tag.
    pub waiting_for_me: Option<WaitKey>,
    /// The transfers the reader sent that wait, by token, receiver, tag.
    pub waiting_from_me: Option<WaitKey>,
}

fn within<K: Ord>(end: &Option<K>, key: &K) -> bool {
    end.as_ref().map_or(true, |end| key <= end)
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
    /// How far `holdings` and `escrows` reach into what the reader has.
    pub reach: Reach,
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

/// The query: the first [`PAGE`] rows of each of `me`'s lists, as of
/// `block`. `watched` are tokens the reader wants the details of
/// regardless.
pub fn snapshot<L: LedgerRead>(l: &L, me: Account, block: u32, watched: &BTreeSet<Tid>) -> View {
    snapshot_first(l, me, block, watched, PAGE)
}

/// [`snapshot`] with a page of `limit` rows.
pub fn snapshot_first<L: LedgerRead>(l: &L, me: Account, block: u32, watched: &BTreeSet<Tid>, limit: usize) -> View {
    read(l, me, block, watched, &Slice::first(limit), &Slice::first(limit), &Slice::first(limit), &Slice::first(limit))
}

/// The view that reaches as far as `reach` says, read whole as of `block`:
/// what a view that was started earlier and has taken every event since
/// must be equal to. For checking a view; a list that `reach` says is
/// held whole is read whole.
pub fn snapshot_within<L: LedgerRead>(l: &L, me: Account, block: u32, watched: &BTreeSet<Tid>, reach: &Reach) -> View {
    fn through<K: Copy>(end: &Option<K>) -> Slice<K> {
        match end {
            Some(key) => Slice::through(*key, usize::MAX),
            None => Slice::first(usize::MAX),
        }
    }
    let mut view = read(
        l,
        me,
        block,
        watched,
        &through(&reach.holdings),
        &through(&reach.held),
        &through(&reach.waiting_for_me),
        &through(&reach.waiting_from_me),
    );
    view.reach = *reach;
    view
}

fn read<L: LedgerRead>(
    l: &L,
    me: Account,
    block: u32,
    watched: &BTreeSet<Tid>,
    records: &Slice<Tid>,
    held: &Slice<HeldKey>,
    waiting_for_me: &Slice<WaitKey>,
    waiting_from_me: &Slice<WaitKey>,
) -> View {
    let mut view = View { me, block, since: block, watched: watched.clone(), ..View::default() };
    if me != 0 {
        // A list that has more than was read is held through its last
        // row's key; one that was read to its end is held whole.
        fn end<K: Copy, T>(rows: &crate::ledger::Rows<K, T>) -> Option<K> {
            if rows.more {
                rows.rows.last().map(|(key, _)| *key)
            } else {
                None
            }
        }
        let rows = l.records_of(me, records);
        view.reach.holdings = end(&rows);
        for (token, record) in rows.rows {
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
        let escrow = |row: crate::ledger::Row| Escrow {
            amount: row.amount,
            settings: row.settings,
            memo: row.memo,
            data: row.data,
        };
        let rows = l.held_for(me, held);
        view.reach.held = end(&rows);
        for ((token, trustee, kind, tag), row) in rows.rows {
            view.escrows.insert((token, Addr::tagged(trustee, me, kind, tag)), escrow(row));
        }
        let rows = l.waiting_for(me, waiting_for_me);
        view.reach.waiting_for_me = end(&rows);
        for ((token, trustee, tag), row) in rows.rows {
            view.escrows.insert((token, Addr::tagged(trustee, me, crate::kind::PENDING, tag)), escrow(row));
        }
        let rows = l.waiting_from(me, waiting_from_me);
        view.reach.waiting_from_me = end(&rows);
        for ((token, beneficiary, tag), row) in rows.rows {
            view.escrows.insert((token, Addr::tagged(me, beneficiary, crate::kind::PENDING, tag)), escrow(row));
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

    /// Whether the view holds the reader's record for `token`: the
    /// reader's figures for it, and the escrows kept in it.
    fn has_record(&self, token: Tid) -> bool {
        within(&self.reach.holdings, &token)
    }

    /// Whether the list that the escrow at `addr` belongs to reaches it:
    /// if so the view holds it, or there is none. For an address the view
    /// lists. `has_row`: it has a row of its own, as the event says (one
    /// that could be kept in the record is in a row when the record was
    /// full); otherwise it is in the reader's record for the token.
    fn reaches(&self, token: Tid, addr: &Addr, has_row: bool) -> bool {
        if addr.is_pending() {
            if addr.beneficiary == self.me {
                within(&self.reach.waiting_for_me, &(token, addr.trustee, addr.tag))
            } else {
                within(&self.reach.waiting_from_me, &(token, addr.beneficiary, addr.tag))
            }
        } else if has_row {
            within(&self.reach.held, &held_key(token, addr))
        } else {
            self.has_record(token)
        }
    }

    /// `amount` left `addr`, an escrow with `settings` if it is one, in a
    /// row of its own if `has_row`. `false`: the view did not have that
    /// much there, so it missed something.
    fn leave(&mut self, token: Tid, addr: &Addr, settings: u8, has_row: bool, amount: Amount) -> bool {
        let me = self.me;
        let record = self.has_record(token);
        let mut ok = true;
        let mut sub = |have: &mut Amount| match have.checked_sub(amount) {
            Some(left) => *have = left,
            None => {
                *have = 0;
                ok = false;
            }
        };
        if addr.is_own() {
            if addr.trustee == me && record {
                sub(&mut self.holding(token).own);
            }
            return ok;
        }
        if addr.trustee == me && record {
            sub(&mut self.holding(token).held_for_others);
        }
        // The total is the record's, whether or not the view holds the
        // escrow itself: the event says what kind of escrow it was.
        if addr.beneficiary == me && claimable(settings) && record {
            sub(&mut self.holding(token).held_for_me);
        }
        if self.lists(addr) && self.reaches(token, addr, has_row) {
            match self.escrows.get_mut(&(token, *addr)) {
                Some(e) => {
                    sub(&mut e.amount);
                    if e.amount == 0 && e.settings & setting::KEEP_ZERO == 0 {
                        self.escrows.remove(&(token, *addr));
                    }
                }
                None => ok = false,
            }
        }
        ok
    }

    /// `amount` arrived at `addr`, an escrow with `settings` if it is one,
    /// in a row of its own if `has_row`.
    #[allow(clippy::too_many_arguments)]
    fn arrive(
        &mut self,
        token: Tid,
        addr: &Addr,
        settings: u8,
        has_row: bool,
        amount: Amount,
        memo: &str,
        data: &[u8],
    ) {
        let me = self.me;
        let record = self.has_record(token);
        if addr.is_own() {
            if addr.trustee == me && record {
                self.holding(token).own += amount;
            }
            return;
        }
        if addr.trustee == me && record {
            self.holding(token).held_for_others += amount;
        }
        if addr.beneficiary == me && claimable(settings) && record {
            self.holding(token).held_for_me += amount;
        }
        if self.lists(addr) && self.reaches(token, addr, has_row) {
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
    /// ignored (the token is read whole if the view comes to need it),
    /// and so are events about rows past where the view's lists reach.
    pub fn apply(&mut self, event: &Event) -> bool {
        let me = self.me;
        // Whether an address is the reader's on either side: such a
        // movement is in the reader's history.
        let names = |a: &Addr| me != 0 && (a.trustee == me || a.beneficiary == me);
        let mut ok = true;
        match event {
            // (An account's list of the tokens it controls is not part of
            // this view: whoever keeps that list reads `OwnedSet` itself.)
            Event::TokenCreated { .. } | Event::OfferSet { .. } | Event::OwnedSet { .. } => {}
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
                    if self.has_record(*token) {
                        self.holding(*token).own += *amount;
                    }
                    self.moves = self.moves.wrapping_add(1);
                }
            }
            Event::Burned { token, account, amount, .. } => {
                if *account == me {
                    ok &= self.leave(*token, &Addr::own(me), 0, false, *amount);
                    self.moves = self.moves.wrapping_add(1);
                }
            }
            Event::Recalled { token, from, from_settings, from_has_row, amount, .. } => {
                ok &= self.leave(*token, from, *from_settings, *from_has_row, *amount);
                if names(from) {
                    self.moves = self.moves.wrapping_add(1);
                }
            }
            Event::Transferred {
                token,
                from,
                from_settings,
                from_has_row,
                to,
                amount,
                to_settings,
                to_has_row,
                memo,
                data,
            } => {
                ok &= self.leave(*token, from, *from_settings, *from_has_row, *amount);
                self.arrive(*token, to, *to_settings, *to_has_row, *amount, memo, data);
                if names(from) || names(to) {
                    self.moves = self.moves.wrapping_add(1);
                }
            }
            Event::StateSet { account, token, state } => {
                if *account == me && self.has_record(*token) {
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
        w.u8(9).u64(self.me).u32(self.block).u32(self.since).u32(self.moves);
        match self.reach.holdings {
            Some(token) => w.u8(1).u32(token),
            None => w.u8(0),
        };
        match self.reach.held {
            Some((token, trustee, kind, tag)) => w.u8(1).u32(token).u64(trustee).u8(kind).u128(tag),
            None => w.u8(0),
        };
        for end in [self.reach.waiting_for_me, self.reach.waiting_from_me] {
            match end {
                Some((token, account, tag)) => w.u8(1).u32(token).u64(account).u128(tag),
                None => w.u8(0),
            };
        }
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
        if r.u8()? != 9 {
            return None;
        }
        let mut v =
            View { me: r.u64()?, block: r.u32()?, since: r.u32()?, moves: r.u32()?, ..View::default() };
        // For each list: 0, held whole; 1 and a key, held through it.
        fn ends(r: &mut Reader<'_>) -> Option<bool> {
            match r.u8()? {
                0 => Some(false),
                1 => Some(true),
                _ => None,
            }
        }
        if ends(&mut r)? {
            v.reach.holdings = Some(r.u32()?);
        }
        if ends(&mut r)? {
            v.reach.held = Some((r.u32()?, r.u64()?, r.u8()?, r.u128()?));
        }
        if ends(&mut r)? {
            v.reach.waiting_for_me = Some((r.u32()?, r.u64()?, r.u128()?));
        }
        if ends(&mut r)? {
            v.reach.waiting_from_me = Some((r.u32()?, r.u64()?, r.u128()?));
        }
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

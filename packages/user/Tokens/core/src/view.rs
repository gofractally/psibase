//! One reader's picture of the ledger.
//!
//! A view is started by a query ([`snapshot`]) and kept current by
//! applying the events the reader is sent ([`View::apply`]). It holds
//! what this reader may see: the rows of the addresses it is a party of
//! (its own balances, what is held for it, what waits for it, and what
//! it holds for others, the transfers it sent that wait among them), and
//! the public details of every token those mention.
//!
//! TOTALS ARE DERIVED HERE, NOT STORED (gofractally/psibase#2404,
//! section (e)): what the reader holds for others and what is held for
//! it are sums over the rows the view holds ([`View::holding`]). They are
//! exact where the view holds the reader's lists whole, and a lower
//! bound where a list is longer than what was read ([`Reach`]).
//!
//! Applying an event only adds, subtracts, replaces and removes. It never
//! decides anything the service decided: where a transfer came to rest is
//! told by the event. A row leaves the view by the same removal rule the
//! service stores by ([`Row::is_empty`]).
//!
//! A view does not hold all an account has, however much that is. Each of
//! its two lists (the rows the reader is the beneficiary of; the rows it
//! is the trustee of for somebody else) is read a page at a time, in the
//! order of its key, and the view knows how far each reaches. An event
//! about a row inside that stretch is applied (a row that is absent there
//! was absent, so a new one starts from nothing); an event about a row
//! past it changes nothing here, and whoever shows the list says that
//! there is more.

use crate::events::Event;
use crate::ledger::{claimable, held_key, mine_key, Addr, LedgerRead, Row, RowKey, Slice};
use crate::name::TokenName;
use crate::wire::{Reader, Writer};
use crate::{terms, Account, Amount, Handle, State, Tid};
use std::collections::{BTreeMap, BTreeSet};

/// The public details of a token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenInfo {
    pub precision: u8,
    pub flags: u8,
    /// `proxy` bits: what the token routes to its issuer's service now,
    /// and what it may still come to route.
    pub proxies: u8,
    pub may_proxy: u8,
    /// 0, or the issuance is cancelled and this is the time (seconds)
    /// from which anyone may sweep it.
    pub cancelled: u32,
    /// The token's issuer: the account that created it.
    pub issuer: Account,
    pub issued: Amount,
    pub retired: Amount,
    pub max_issued: Amount,
    /// The handle of the token's icon in the content store, if it has
    /// one.
    pub icon: Option<Handle>,
    /// The name the token's issuer gave it, if it has.
    pub name: Option<TokenName>,
}

/// The reader's own figures for one token, summed from the rows the view
/// holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Holding {
    /// What the reader can spend itself: its own balance.
    pub own: Amount,
    /// The total of the rows it is the trustee of, its own balance apart.
    pub held_for_others: Amount,
    /// The total of the rows it is the beneficiary of and may withdraw
    /// from, its own balance apart.
    pub held_for_me: Amount,
    /// What it does with deposits to its own balance.
    pub state: State,
}

/// How many rows of each list a view is started with.
pub const PAGE: usize = 100;

/// How far each of a view's lists reaches. `None`: to the end of the
/// list, so the view holds all of it. `Some(key)`: through that key, with
/// more after it that the view does not hold.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Reach {
    /// The rows the reader is the beneficiary of: token, trustee, kind,
    /// tag.
    pub mine: Option<RowKey>,
    /// The rows the reader is the trustee of for somebody else: token,
    /// beneficiary, kind, tag.
    pub held: Option<RowKey>,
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
    /// whether or not it changed a figure here. Whoever shows the history
    /// beside the view reads it again when this changes.
    pub moves: u32,
    /// The tokens something below mentions, and any the reader asked to
    /// watch.
    pub tokens: BTreeMap<Tid, TokenInfo>,
    /// Tokens kept in `tokens` whether or not anything mentions them: a
    /// page showing a token's details watches it.
    pub watched: BTreeSet<Tid>,
    /// The rows of the addresses the reader is a party of, as far as the
    /// view's lists reach.
    pub rows: BTreeMap<(Tid, Addr), Row>,
    /// How far `rows` reaches into what the reader has.
    pub reach: Reach,
}

fn token_info<L: LedgerRead>(l: &L, id: Tid) -> Option<TokenInfo> {
    let t = l.token(id)?;
    let totals = l.totals(id);
    Some(TokenInfo {
        precision: t.precision,
        flags: t.flags,
        proxies: t.proxies,
        may_proxy: t.may_proxy,
        cancelled: t.cancelled,
        issuer: t.issuer,
        issued: totals.issued,
        retired: totals.retired,
        max_issued: t.max_issued,
        icon: l.icon(id),
        name: l.name(id),
    })
}

/// The query: the first [`PAGE`] rows of each of `me`'s lists, as of
/// `block`. `watched` are tokens the reader wants the details of
/// regardless.
pub fn snapshot<L: LedgerRead>(l: &L, me: Account, block: u32, watched: &BTreeSet<Tid>) -> View {
    snapshot_first(l, me, block, watched, PAGE)
}

/// [`snapshot`] with a page of `limit` rows.
pub fn snapshot_first<L: LedgerRead>(
    l: &L,
    me: Account,
    block: u32,
    watched: &BTreeSet<Tid>,
    limit: usize,
) -> View {
    read(
        l,
        me,
        block,
        watched,
        &Slice::first(limit),
        &Slice::first(limit),
    )
}

/// The view that reaches as far as `reach` says, read whole as of `block`:
/// what a view that was started earlier and has taken every event since
/// must be equal to. For checking a view; a list that `reach` says is
/// held whole is read whole.
pub fn snapshot_within<L: LedgerRead>(
    l: &L,
    me: Account,
    block: u32,
    watched: &BTreeSet<Tid>,
    reach: &Reach,
) -> View {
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
        &through(&reach.mine),
        &through(&reach.held),
    );
    view.reach = *reach;
    view
}

fn read<L: LedgerRead>(
    l: &L,
    me: Account,
    block: u32,
    watched: &BTreeSet<Tid>,
    mine: &Slice<RowKey>,
    held: &Slice<RowKey>,
) -> View {
    let mut view = View {
        me,
        block,
        since: block,
        watched: watched.clone(),
        ..View::default()
    };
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
        let rows = l.mine(me, mine);
        view.reach.mine = end(&rows);
        for ((token, trustee, kind, tag), row) in rows.rows {
            view.rows
                .insert((token, Addr::tagged(trustee, me, kind, tag)), row);
        }
        let rows = l.held_by(me, held);
        view.reach.held = end(&rows);
        for ((token, beneficiary, kind, tag), row) in rows.rows {
            view.rows
                .insert((token, Addr::tagged(me, beneficiary, kind, tag)), row);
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
        ids.extend(self.rows.keys().map(|key| key.0));
        ids
    }

    /// Tokens the view mentions and does not hold: to be read, as of the
    /// view's block, and given to [`View::supply_token`].
    pub fn missing_tokens(&self) -> Vec<Tid> {
        self.mentioned()
            .into_iter()
            .filter(|id| !self.tokens.contains_key(id))
            .collect()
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

    /// THE DERIVED TOTALS of the reader for one token: sums over the rows
    /// the view holds.
    pub fn holding(&self, token: Tid) -> Holding {
        let me = self.me;
        let mut h = Holding::default();
        for ((_, addr), row) in self.rows.range(
            (token, Addr::tagged(0, 0, 0, 0))
                ..=(token, Addr::tagged(u64::MAX, u64::MAX, u8::MAX, u64::MAX)),
        ) {
            if addr.is_own() {
                h.own = row.amount;
                h.state = State::of(row.terms);
                continue;
            }
            if addr.trustee == me {
                h.held_for_others += row.amount;
            }
            if addr.beneficiary == me && claimable(row.terms) {
                h.held_for_me += row.amount;
            }
        }
        h
    }

    /// The reader's figures for every token it has a row of.
    pub fn holdings(&self) -> BTreeMap<Tid, Holding> {
        let tokens: BTreeSet<Tid> = self.rows.keys().map(|key| key.0).collect();
        tokens
            .into_iter()
            .map(|token| (token, self.holding(token)))
            .collect()
    }

    /// The rows that are not the reader's own balances.
    pub fn escrows(&self) -> impl Iterator<Item = (&(Tid, Addr), &Row)> {
        self.rows.iter().filter(|((_, addr), _)| !addr.is_own())
    }

    /// Whether the view lists the row at `addr`, and its list reaches it:
    /// if so the view holds it, or there is none.
    fn holds(&self, token: Tid, addr: &Addr) -> bool {
        if self.me == 0 || addr.is_of_token() {
            false
        } else if addr.beneficiary == self.me {
            within(&self.reach.mine, &mine_key(token, addr))
        } else if addr.trustee == self.me {
            within(&self.reach.held, &held_key(token, addr))
        } else {
            false
        }
    }

    /// `amount` left `addr`. `false`: the view did not have that much
    /// there, so it missed something.
    fn leave(&mut self, token: Tid, addr: &Addr, amount: Amount) -> bool {
        if !self.holds(token, addr) {
            return true;
        }
        let Some(row) = self.rows.get_mut(&(token, *addr)) else {
            return false;
        };
        let ok = row.amount >= amount;
        row.amount = row.amount.saturating_sub(amount);
        if row.is_empty(addr) {
            self.rows.remove(&(token, *addr));
        }
        ok
    }

    /// `amount` arrived at `addr`, whose row has these terms if it is an
    /// escrow. (A transfer changes no orders; a new row has none.)
    fn arrive(&mut self, token: Tid, addr: &Addr, terms: u8, amount: Amount) {
        if !self.holds(token, addr) {
            return;
        }
        let opens = if addr.is_own() {
            Row::own()
        } else {
            Row {
                amount: 0,
                terms,
                orders: 0,
            }
        };
        self.rows.entry((token, *addr)).or_insert(opens).amount += amount;
    }

    /// Changes the row at `addr` that the view holds, which starts as
    /// `absent` if there is none, and drops it if that leaves it empty.
    fn change(&mut self, token: Tid, addr: &Addr, absent: Option<Row>, f: impl FnOnce(&mut Row)) {
        if !self.holds(token, addr) {
            return;
        }
        let mut row = match self.rows.get(&(token, *addr)).copied().or(absent) {
            Some(row) => row,
            None => return,
        };
        f(&mut row);
        if row.is_empty(addr) {
            self.rows.remove(&(token, *addr));
        } else {
            self.rows.insert((token, *addr), row);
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
        self.forget_unmentioned();
        consistent
    }

    /// Applies one event. Events about accounts other than `me` change
    /// nothing of mine; events about tokens the view does not hold are
    /// ignored (the token is read whole if the view comes to need it),
    /// and so are events about rows past where the view's lists reach.
    pub fn apply(&mut self, event: &Event) -> bool {
        let me = self.me;
        let mut ok = true;
        match event {
            // (What the issuer recorded for an account is not part of
            // this view: whoever shows it reads `HolderSet` itself.)
            // (A token's totals are not part of this view: they change
            // with every transfer and no event says each change. They
            // are read when they are shown.)
            // (THE DISPLAY DATA is not part of this view either: what a
            // token's issuer says it is, an account's mark, a trustee's
            // names for its kinds and a share's halves are read by
            // whoever shows them, who takes these events as the word
            // that they changed.)
            Event::TokenCreated { .. }
            | Event::OfferSet { .. }
            | Event::HolderSet { .. }
            | Event::DayClosed { .. }
            | Event::Described { .. }
            | Event::MarkSet { .. }
            | Event::MarkRemoved { .. }
            | Event::KindNamed { .. }
            | Event::HalvesSet { .. } => {}
            Event::TokenFlagsSet { token, flags } => {
                if let Some(t) = self.tokens.get_mut(token) {
                    t.flags = *flags;
                }
            }
            Event::Supply {
                token,
                issued,
                retired,
            } => {
                if let Some(t) = self.tokens.get_mut(token) {
                    t.issued = *issued;
                    t.retired = *retired;
                }
            }
            Event::IconSet { token, handle } => {
                if let Some(t) = self.tokens.get_mut(token) {
                    t.icon = Some(*handle);
                }
            }
            Event::IconRemoved { token } => {
                if let Some(t) = self.tokens.get_mut(token) {
                    t.icon = None;
                }
            }
            Event::NameSet { token, name } => {
                if let Some(t) = self.tokens.get_mut(token) {
                    t.name = Some(*name);
                }
            }
            Event::ProxiesSet {
                token,
                proxies,
                may_proxy,
            } => {
                if let Some(t) = self.tokens.get_mut(token) {
                    t.proxies = *proxies;
                    t.may_proxy = *may_proxy;
                }
            }
            Event::Cancelled { token, deadline } => {
                if let Some(t) = self.tokens.get_mut(token) {
                    t.cancelled = *deadline;
                }
            }
            Event::Swept { token, addr } => {
                if self.holds(*token, addr) {
                    self.rows.remove(&(*token, *addr));
                }
            }
            Event::TokenRemoved { token } => {
                self.tokens.remove(token);
            }
            Event::Transferred {
                token,
                from,
                to,
                to_terms,
                amount,
                flags,
                ..
            } => {
                // (The issuer's own account of a movement in its own
                // books: an entry of history, and no row of this service.)
                if flags & crate::flag::BY_ISSUER == 0 {
                    ok &= self.leave(*token, from, *amount);
                    self.arrive(*token, to, *to_terms, *amount);
                }
                if me != 0 && (from.has(me) || to.has(me)) {
                    self.moves = self.moves.wrapping_add(1);
                }
            }
            Event::StateSet {
                account,
                token,
                state,
            } => {
                if *account == me {
                    self.change(*token, &Addr::own(me), Some(Row::own()), |row| {
                        row.terms = row.terms & !terms::ARRIVAL | state.bits()
                    });
                }
            }
            Event::Accepted { token, account, .. } => {
                // The reader's balance of the token exists from now on.
                if *account == me {
                    self.change(*token, &Addr::own(me), Some(Row::own()), |_| {});
                }
            }
            Event::OrdersSet {
                token,
                addr,
                terms,
                orders,
            } => {
                // (The row may have been opened by this act.)
                let absent = if addr.is_own() {
                    Row::own()
                } else {
                    Row {
                        amount: 0,
                        terms: *terms,
                        orders: 0,
                    }
                };
                self.change(*token, addr, Some(absent), |row| row.orders = *orders);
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
        w.u8(14)
            .u64(self.me)
            .u32(self.block)
            .u32(self.since)
            .u32(self.moves);
        for end in [self.reach.mine, self.reach.held] {
            match end {
                Some((token, account, kind, tag)) => {
                    w.u8(1).u32(token).u64(account).u8(kind).u64(tag)
                }
                None => w.u8(0),
            };
        }
        w.u32(self.tokens.len() as u32);
        for (id, t) in &self.tokens {
            w.u32(*id)
                .u8(t.precision)
                .u8(t.flags)
                .u8(t.proxies)
                .u8(t.may_proxy)
                .u32(t.cancelled);
            w.u64(t.issuer).u64(t.issued).u64(t.retired);
            w.u64(t.max_issued);
            match &t.icon {
                Some(handle) => {
                    w.u8(1);
                    crate::wire::put_handle(&mut w, handle);
                }
                None => {
                    w.u8(0);
                }
            };
            w.u64(t.name.map_or(0, |n| n.number()));
        }
        w.u32(self.watched.len() as u32);
        for id in &self.watched {
            w.u32(*id);
        }
        w.u32(self.rows.len() as u32);
        for ((token, a), row) in &self.rows {
            w.u32(*token)
                .u64(a.trustee)
                .u64(a.beneficiary)
                .u8(a.kind)
                .u64(a.tag);
            w.u64(row.amount).u8(row.terms).u8(row.orders);
        }
        w.0
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<View> {
        let mut r = Reader(bytes);
        if r.u8()? != 14 {
            return None;
        }
        let mut v = View {
            me: r.u64()?,
            block: r.u32()?,
            since: r.u32()?,
            moves: r.u32()?,
            ..View::default()
        };
        // For each list: 0, held whole; 1 and a key, held through it.
        fn end(r: &mut Reader<'_>) -> Option<Option<RowKey>> {
            match r.u8()? {
                0 => Some(None),
                1 => Some(Some((r.u32()?, r.u64()?, r.u8()?, r.u64()?))),
                _ => None,
            }
        }
        v.reach.mine = end(&mut r)?;
        v.reach.held = end(&mut r)?;
        for _ in 0..r.u32()? {
            let id = r.u32()?;
            let info = TokenInfo {
                precision: r.u8()?,
                flags: r.u8()?,
                proxies: r.u8()?,
                may_proxy: r.u8()?,
                cancelled: r.u32()?,
                issuer: r.u64()?,
                issued: r.u64()?,
                retired: r.u64()?,
                max_issued: r.u64()?,
                icon: match r.u8()? {
                    0 => None,
                    1 => Some(crate::wire::handle(&mut r)?),
                    _ => return None,
                },
                name: TokenName::from_number(r.u64()?),
            };
            v.tokens.insert(id, info);
        }
        for _ in 0..r.u32()? {
            v.watched.insert(r.u32()?);
        }
        for _ in 0..r.u32()? {
            let token = r.u32()?;
            let addr = Addr {
                trustee: r.u64()?,
                beneficiary: r.u64()?,
                kind: r.u8()?,
                tag: r.u64()?,
            };
            let row = Row {
                amount: r.u64()?,
                terms: r.u8()?,
                orders: r.u8()?,
            };
            v.rows.insert((token, addr), row);
        }
        r.end()?;
        Some(v)
    }
}

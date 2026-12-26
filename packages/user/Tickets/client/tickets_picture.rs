//! One Tickets stream supplies every view. Only confirmed facts enter a
//! page. In particular, pending admission never means "admit".
use crate::{api::live as view, node};
use psibase::{AccountNumber, UiEvents};
use psibase_client_plugin::{self as pcp, host, live::Live, names::kept, Error, Result, Signal};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    rc::{Rc, Weak},
};
use tickets_core::{
    self as core,
    query::{Query, Read, PAGE},
    Desk, Receipt, Scan, TicketsUi,
};

// Each cached projection owns its validity token. Readers keep only weak
// references, so cancellation, removal and eviction need no observer list.
struct Cached<T> {
    row: T,
    valid: Rc<()>,
}
impl<T> Cached<T> {
    fn new(row: T) -> Self {
        Self {
            row,
            valid: Rc::default(),
        }
    }
    fn observe(&self) {
        NEEDS.with(|n| n.borrow_mut().reads.push(Rc::downgrade(&self.valid)));
    }
    fn keep(&mut self, edit: Edit) -> bool {
        match edit {
            Edit::Same => true,
            Edit::Changed => {
                if Rc::weak_count(&self.valid) != 0 {
                    self.valid = Rc::default();
                }
                true
            }
            Edit::Refill => false,
        }
    }
}

#[derive(Default)]
struct State {
    source: Rc<()>,
    user: u64,
    pages: BTreeMap<u64, Cached<Desk>>,
    rosters: BTreeMap<(u64, u64), Cached<Vec<core::Usher>>>,
    bodies: BTreeMap<(u64, u64), Cached<Option<String>>>,
    money: BTreeMap<u32, Option<view::Token>>,
    scans: BTreeMap<(u64, u32), Scan>,
    receipts: BTreeMap<(u64, u32), Receipt>,
    block: u32,
    from: u32,
    generation: u64,
    readers: usize,
    following: bool,
    running: bool,
    service_reader: bool,
    starting: bool,
    pending: usize,
    // Ticket ownership and key changes only. An older desk must not
    // retire or save a pass between confirmation and its stream update.
    ticket_block: u32,
}
thread_local! {
    static STATE:RefCell<State>=RefCell::new(State::default());
    static CHANGED: Signal=Signal::new();
}
fn with<T>(op: impl FnOnce(&mut State) -> T) -> T {
    STATE.with(|s| op(&mut s.borrow_mut()))
}
fn notify() {
    CHANGED.with(Signal::notify_all)
}
fn signal() -> Signal {
    CHANGED.with(Signal::clone)
}

enum Edit {
    Same,
    Changed,
    Refill,
}
/// A removal from a full page may expose a successor never selected.
fn edit<T: PartialEq, K: Ord>(
    rows: &mut Vec<T>,
    key: impl Fn(&T) -> K,
    id: K,
    value: Option<T>,
) -> Edit {
    let full = rows.len() == PAGE as usize;
    match (rows.binary_search_by_key(&id, key), value) {
        (Ok(i), Some(row)) if rows[i] == row => return Edit::Same,
        (Ok(i), Some(row)) => rows[i] = row,
        (Ok(i), None) => {
            rows.remove(i);
            if full {
                return Edit::Refill;
            }
        }
        (Err(i), Some(row)) if i < PAGE as usize => {
            rows.insert(i, row);
            rows.truncate(PAGE as usize);
        }
        _ => return Edit::Same,
    }
    Edit::Changed
}
impl State {
    fn pending(&self) -> bool {
        self.pending != 0 || self.block < self.ticket_block
    }
    fn break_stream(&mut self) {
        self.following = false;
        self.source = Rc::default();
        self.pages.clear();
        self.rosters.clear();
        self.bodies.clear();
        self.scans.clear();
        self.receipts.clear();
        self.block = 0;
        self.ticket_block = 0;
        self.money.clear();
        self.from = 0;
        self.generation += 1;
    }
    fn fold(&mut self, block: u32, change: TicketsUi) {
        if block < self.from {
            return;
        }
        self.from = block;
        self.generation += 1;
        self.block = block;
        use TicketsUi::*;
        match &change {
            Changed { id } => self.scans.retain(|(_, n), _| n != id),
            Assigned {
                usher,
                active: false,
            } if usher.account.value == self.user => {
                self.scans.retain(|(e, _), _| *e != usher.event);
                self.receipts.retain(|(e, _), _| *e != usher.event);
            }
            Admitted { receipt } => {
                self.scans.remove(&(receipt.event, receipt.id));
                limited(
                    &mut self.receipts,
                    (receipt.event, receipt.id),
                    receipt.clone(),
                );
            }
            Event { event } => {
                self.bodies
                    .retain(|(id, _), v| *id != event.id || v.row.is_some());
            }
            _ => {}
        }

        if let Assigned { usher, active } = &change {
            // Both the organizer and the assigned account see this
            // event. The organizer alone sees a roster, even when the
            // assigned account has already selected an empty roster.
            let may_insert = usher.account.value != self.user
                || self
                    .pages
                    .values()
                    .any(|d| d.row.stats.iter().any(|row| row.event == usher.event));
            self.rosters.retain(|&(event, after), cached| {
                event != usher.event
                    || usher.account.value <= after
                    || ((!*active || may_insert) && {
                        let change = edit(
                            &mut cached.row,
                            |r| r.account.value,
                            usher.account.value,
                            active.then(|| usher.clone()),
                        );
                        cached.keep(change)
                    })
            });
        }
        self.pages.retain(|&after, page| {
            let d = &mut page.row;
            let edit = match &change {
                Event { event } if event.id > after => {
                    edit(&mut d.events, |r| r.id, event.id, Some(event.clone()))
                }
                Issued {
                    event,
                    revision,
                    issued,
                } if *event > after => match d.events.binary_search_by_key(event, |r| r.id) {
                    Ok(i) if d.events[i].revision != *revision => Edit::Refill,
                    Ok(i) if d.events[i].issued == *issued => Edit::Same,
                    Ok(i) => {
                        d.events[i].issued = *issued;
                        Edit::Changed
                    }
                    Err(i) if i < PAGE as usize => Edit::Refill,
                    Err(_) => Edit::Same,
                },
                Ticket { ticket } if u64::from(ticket.id) > after => {
                    edit(&mut d.tickets, |r| r.id, ticket.id, Some(ticket.clone()))
                }
                Lost { id } => edit(&mut d.tickets, |r| r.id, *id, None),
                Listing { listing } if u64::from(listing.id) > after => {
                    edit(&mut d.listings, |r| r.id, listing.id, Some(listing.clone()))
                }
                Unlisted { id } => edit(&mut d.listings, |r| r.id, *id, None),
                Assigned { usher, active }
                    if usher.event > after && usher.account.value == self.user =>
                {
                    edit(
                        &mut d.ushers,
                        |r| (r.event, r.account.value),
                        (usher.event, usher.account.value),
                        active.then(|| usher.clone()),
                    )
                }
                Stats { stats } if stats.event > after => {
                    edit(&mut d.stats, |r| r.event, stats.event, Some(stats.clone()))
                }
                _ => Edit::Same,
            };
            page.keep(edit)
        });
    }
}
fn limited<K: Ord, V>(map: &mut BTreeMap<K, V>, key: K, value: V) {
    if map.len() >= 128 && !map.contains_key(&key) {
        map.pop_first();
    }
    map.insert(key, value);
}

/// The public chain schema over the known fields, never a service row.
struct Confirmed;
impl Read for Confirmed {
    fn roster(&self, event: u64, after: u64, first: u32) -> Vec<core::Usher> {
        let Some(mut rows) = with(|s| {
            s.rosters
                .get(&(event, after))
                .map(|cached| cached.row.clone())
        }) else {
            client_picture::miss();
            return vec![];
        };
        rows.truncate(first as usize);
        rows
    }
    fn desk(&self, after: u64, first: u32) -> Desk {
        let Some(mut d) = with(|s| s.pages.get(&after).map(|cached| cached.row.clone())) else {
            client_picture::miss();
            return Desk::default();
        };
        d.events.truncate(first as usize);
        d.listings.truncate(first as usize);
        d.tickets.truncate(first as usize);
        d.ushers.truncate(first as usize);
        d.stats.truncate(first as usize);
        d
    }
    fn brochure(&self, id: u64, revision: u64) -> Option<String> {
        with(|s| {
            s.bodies
                .get(&(id, revision))
                .map(|cached| cached.row.clone())
        })
        .unwrap_or_else(|| {
            client_picture::miss();
            None
        })
    }
    fn scan(&self, event: u64, id: u32) -> Option<Scan> {
        with(|s| s.scans.get(&(event, id)).cloned()).or_else(|| {
            client_picture::miss();
            None
        })
    }
    fn receipt(&self, event: u64, id: u32) -> Option<Receipt> {
        with(|s| s.receipts.get(&(event, id)).cloned()).or_else(|| {
            client_picture::miss();
            None
        })
    }
}
pub fn local(query: &[u8]) -> Option<Vec<u8>> {
    client_picture::answer_from_picture(&Query(Box::new(Confirmed)), query, with(|s| s.block))
}

#[derive(Default)]
struct Needs {
    reads: Vec<Weak<()>>,
    desk: bool,
    pages: BTreeSet<u64>,
    bodies: BTreeSet<(u64, u64)>,
    rosters: BTreeSet<(u64, u64)>,
    ids: BTreeSet<u32>,
}
thread_local! { static NEEDS:RefCell<Needs>=RefCell::new(Needs::default()); }
struct Projection;
fn name(n: AccountNumber) -> String {
    kept::written(n.value)
}
fn usher(u: core::Usher) -> view::Usher {
    view::Usher {
        event: u.event,
        account: name(u.account),
        number: u.account.value,
    }
}
impl Projection {
    fn quotes(&self, prices: Vec<core::Price>) -> Vec<view::Quote> {
        prices
            .into_iter()
            .map(|p| {
                let money = view::Picture::token(self, p.token).unwrap_or_else(|| view::Token {
                    id: p.token,
                    label: format!("Token #{} base units", p.token),
                    precision: 0,
                });
                view::Quote {
                    token: p.token,
                    amount: p.amount,
                    label: money.label,
                    precision: money.precision,
                }
            })
            .collect()
    }
}
impl view::Picture for Projection {
    fn desk(&self, after: u64, first: u32) -> view::Desk {
        NEEDS.with(|n| n.borrow_mut().desk = true);
        if with(|s| s.pages.get(&after).map(Cached::observe)).is_none() {
            NEEDS.with(|n| n.borrow_mut().pages.insert(after));
            return view::Desk::default();
        }
        let d = Confirmed.desk(after, first);
        view::Desk {
            me: host::user(),
            events: d
                .events
                .into_iter()
                .map(|e| view::Event {
                    id: e.id,
                    organizer: name(e.organizer),
                    title: e.title,
                    venue: e.venue,
                    zone: e.zone,
                    starts: e.starts,
                    ends: e.ends,
                    sale: e.sale,
                    capacity: e.capacity,
                    issued: e.issued,
                    revision: e.revision,
                    prices: self.quotes(e.prices),
                })
                .collect(),
            tickets: d
                .tickets
                .into_iter()
                .map(|t| view::Ticket {
                    id: t.id,
                    event: t.event,
                    serial: t.serial,
                    owner: name(t.owner),
                    offered: t.offered.map(name).unwrap_or_default(),
                    revision: t.revision,
                    key: t.key,
                    context: t.context,
                    used: t.used,
                })
                .collect(),
            listings: d
                .listings
                .into_iter()
                .map(|l| view::Listing {
                    id: l.id,
                    event: l.event,
                    seller: name(l.seller),
                    revision: l.revision,
                    prices: self.quotes(l.prices),
                })
                .collect(),
            ushers: d.ushers.into_iter().map(usher).collect(),
            stats: d
                .stats
                .into_iter()
                .map(|s| view::Stats {
                    event: s.event,
                    admitted: s.admitted,
                })
                .collect(),
        }
    }
    fn roster(&self, event: u64, after: u64) -> Vec<view::Usher> {
        if with(|s| s.rosters.get(&(event, after)).map(Cached::observe)).is_none() {
            NEEDS.with(|n| n.borrow_mut().rosters.insert((event, after)));
            return vec![];
        }
        Confirmed
            .roster(event, after, PAGE)
            .into_iter()
            .map(usher)
            .collect()
    }
    fn brochure(&self, id: u64, revision: u64) -> Option<String> {
        with(|s| {
            s.bodies.get(&(id, revision)).map(|cached| {
                cached.observe();
                cached.row.clone()
            })
        })
        .unwrap_or_else(|| {
            NEEDS.with(|n| n.borrow_mut().bodies.insert((id, revision)));
            None
        })
    }
    fn token(&self, id: u32) -> Option<view::Token> {
        with(|s| s.money.get(&id).cloned()).unwrap_or_else(|| {
            NEEDS.with(|n| n.borrow_mut().ids.insert(id));
            None
        })
    }
}

pub fn login() {
    let user = kept::me();
    with(|s| {
        if user != s.user {
            *s = State {
                user,
                generation: s.generation + 1,
                ..Default::default()
            };
        }
    });
    notify();
}

pub struct Pending(u64);
impl Pending {
    pub fn start() -> Self {
        let login = with(|s| {
            s.pending += 1;
            s.user
        });
        notify();
        Self(login)
    }
    pub fn included(&self, ticket_block: Option<u32>) {
        with(|s| {
            if s.user != self.0 {
                return;
            }
            if !s.following {
                s.pages.clear();
                s.rosters.clear();
                s.scans.clear();
            } else if let Some(block) = ticket_block {
                s.ticket_block = s.ticket_block.max(block);
            }
        });
    }
}
impl Drop for Pending {
    fn drop(&mut self) {
        with(|s| {
            if s.user == self.0 {
                s.pending = s.pending.saturating_sub(1)
            }
        });
        notify();
    }
}

struct Reader(u64);
impl Drop for Reader {
    fn drop(&mut self) {
        let _ = STATE.try_with(|cell| {
            let mut s = cell.borrow_mut();
            if s.user == self.0 {
                s.readers = s.readers.saturating_sub(1)
            }
        });
    }
}
/// A fresh module, when a tester chain runs several plugin instances
/// in one process.
#[doc(hidden)]
pub fn as_new() {
    client_picture::as_new();
    kept::as_new();
    with(|s| *s = State::default());
    NEEDS.with(|n| n.take());
}

pub async fn pql(query: Vec<u8>) -> Result<Vec<u8>> {
    let who = kept::me();
    let start = with(|s| {
        s.service_reader = true;
        if s.running {
            return false;
        }
        s.starting = true;
        s.running = true;
        true
    });
    if start {
        pcp::spawn(follow(who));
    }
    while with(|s| s.starting && s.user == who) {
        signal().wait().await
    }
    if with(|s| s.user) != who {
        return Err(Error::new("Account changed"));
    }
    if let Some(answer) = local(&query) {
        return Ok(answer);
    }
    host::query_as(host::PQL, query).await
}
pub async fn live(query: Vec<u8>) -> Result<Live> {
    let who = kept::me();
    let (start, snapshot) = with(|s| {
        s.readers += 1;
        let start = !s.running;
        let snapshot = !s.following && !s.starting && !start;
        if start {
            s.running = true;
            s.starting = true;
        }
        (start, snapshot)
    });
    let _reader = Reader(who);
    if start {
        pcp::spawn(follow(who));
    }
    let mut initial = snapshot;
    let mut previous: Option<(Live, Needs)> = None;
    loop {
        // Listen before evaluating so a change during an async read cannot be lost.
        let changed = signal().wait();
        let current = previous.as_ref().is_some_and(|(last, deps)| {
            with(|s| {
                s.user == who
                    && !s.starting
                    && s.following == last.followed
                    && last.pending == (deps.desk && s.pending())
                    && deps.reads.iter().all(|token| token.strong_count() != 0)
            })
        });
        if !current {
            let (next, deps) = evaluate(&query, who, initial).await?;
            initial = false;
            // A different block alone doesn't change the selected data. Keep the
            // actual confirmation block on every data or status transition.
            if previous.as_ref().is_none_or(|(last, _)| {
                last.answer != next.answer
                    || last.pending != next.pending
                    || last.followed != next.followed
            }) {
                pcp::rt::next(psio::to_pssz(&next))?;
            }
            previous = Some((next, deps));
        }
        changed.await;
    }
}

async fn evaluate(query: &[u8], who: u64, snapshot: bool) -> Result<(Live, Needs)> {
    while with(|s| s.starting && s.user == who) {
        signal().wait().await
    }
    if snapshot {
        with(|s| {
            if !s.following {
                s.pages.clear();
                s.rosters.clear()
            }
        })
    }
    for _ in 0..8 {
        let generation = with(|s| s.generation);
        if with(|s| s.user) != who {
            return Err(Error::new("Account changed"));
        }
        let root = view::Root(Box::new(Projection));
        let (answer, mut needs) = kept::worded_now(|| {
            NEEDS.with(|n| n.take());
            let answer = psio::graphql::service::answer(&root, query, &Default::default());
            (answer, NEEDS.with(|n| n.take()))
        })
        .await?;
        if !with(|s| s.generation == generation) {
            continue;
        }
        if needs.pages.is_empty()
            && needs.bodies.is_empty()
            && needs.ids.is_empty()
            && needs.rosters.is_empty()
        {
            let live = with(|s| {
                needs.reads.push(Rc::downgrade(&s.source));
                Live {
                    answer,
                    block: s.block,
                    pending: needs.desk && s.pending(),
                    followed: s.following,
                }
            });
            return Ok((live, needs));
        }
        for after in needs.pages {
            let q = node::request(after);
            let data = match local(&q) {
                Some(reply) => reply,
                None => host::query_as(host::PQL, q).await?,
            };
            let page = node::unpack(&data)?;
            with(|s| {
                if s.generation == generation {
                    limited(&mut s.pages, after, Cached::new(page));
                }
            });
        }
        for (event, after) in needs.rosters {
            let rows = node::roster(event, after).await?;
            with(|s| {
                if s.generation == generation {
                    limited(&mut s.rosters, (event, after), Cached::new(rows))
                }
            });
        }
        let mut revisions = BTreeMap::<u64, Vec<u64>>::new();
        for (id, revision) in needs.bodies {
            revisions.entry(revision).or_default().push(id);
        }
        for (revision, events) in revisions {
            for ids in events.chunks(core::query::BATCH) {
                let texts = node::brochures(ids, revision).await?;
                with(|s| {
                    if s.generation == generation {
                        for (&id, text) in ids.iter().zip(texts) {
                            limited(&mut s.bodies, (id, revision), Cached::new(text))
                        }
                    }
                });
            }
        }
        for ids in needs.ids.into_iter().collect::<Vec<_>>().chunks(100) {
            // Token decimal places are immutable. If Wallet cannot give a
            // name, show explicit base units instead of guessing a scale.
            let tokens = if who == 0 {
                vec![]
            } else {
                node::tokens(ids.to_vec()).await.unwrap_or_default()
            };
            with(|s| {
                if s.generation == generation {
                    for &id in ids {
                        s.money
                            .insert(id, tokens.iter().find(|t| t.id == id).cloned());
                    }
                }
            });
        }
    }
    Err(Error::new(
        "The ticket desk changed during this request. Open it again.",
    ))
}

async fn follow(who: u64) -> Result<()> {
    loop {
        let mut stream = host::subscribe_pql(node::request(0));
        let mut received = false;
        loop {
            let next = stream.next().await;
            if with(|s| {
                if s.user != who {
                    return true;
                }
                if s.readers != 0 || s.service_reader {
                    return false;
                }
                s.break_stream();
                s.running = false;
                s.starting = false;
                true
            }) {
                return Ok(());
            }
            let Some(Ok(update)) = next else { break };
            if let Some(bytes) = update.answer {
                let Ok(page) = node::unpack(&bytes) else {
                    break;
                };
                with(|s| {
                    s.break_stream();
                    s.pages.insert(0, Cached::new(page));
                    s.block = update.block;
                    s.from = update.block.saturating_add(1);
                    s.starting = false;
                });
                received = true;
                notify();
                continue;
            }
            if !received {
                break;
            }
            let mut changed = with(|s| {
                // Wake even on an empty block once our applied transaction
                // is covered. A disconnect clears the floor as well.
                let caught_up = s.block < s.ticket_block && update.block >= s.ticket_block;
                s.block = s.block.max(update.block);
                !std::mem::replace(&mut s.following, true) || caught_up
            });
            for body in update.events {
                let Some((service, index, data)) = event_wire::unpack_body(&body) else {
                    continue;
                };
                if service != core::TICKETS.value || index >= 64 {
                    continue;
                }
                let Some(change) = TicketsUi::decode(1u64 << index, data) else {
                    continue;
                };
                with(|s| s.fold(update.block, change));
                changed = true;
            }
            if changed {
                notify()
            }
        }
        // A node with no subscriber slot leaves a snapshot. No cached
        // mutable fields are carried over to a new branch.
        with(|s| {
            if s.following || !received {
                s.break_stream();
            }
            s.starting = false;
            s.following = false;
        });
        notify();
    }
}

pub async fn context(event: u64, id: u32) -> Result<Scan> {
    if let Some(scan) = with(|s| s.scans.get(&(event, id)).cloned()) {
        return Ok(scan);
    }
    let start = with(|s| (s.generation, s.block));
    let scan = node::scan(event, id)
        .await?
        .ok_or_else(|| Error::new("Wrong event or no check-in permission"))?;
    with(|s| {
        if s.following && (s.generation, s.block) == start {
            limited(&mut s.scans, (event, id), scan.clone())
        }
    });
    Ok(scan)
}
pub async fn receipt(event: u64, id: u32) -> Result<Option<Receipt>> {
    if let Some(r) = with(|s| s.receipts.get(&(event, id)).cloned()) {
        return Ok(Some(r));
    }
    node::receipt(event, id).await
}

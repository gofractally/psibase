//! A COMPILED QUERY (pql) ANSWERED FROM THE PICTURE.
//!
//! The picture is what this plugin holds in its own memory of the token
//! service's state as the signed-in account sees it: the rows of the
//! account's two lists and the details of the tokens it has come to need,
//! read once and kept current by the service's events (`state`).
//!
//! A query is answered here by THE SAME DISPATCHER the query service
//! answers it with (`psio::graphql::service::answer`: compiled pql in, the
//! PSSZ of exactly what it selects out), over a root of this plugin's own
//! whose resolvers read the picture where the service's read its tables.
//! Nothing of a query is parsed or walked here: the dispatcher walks the
//! selection, so a query that selects one member of a row, another, or
//! both is answered from the same held row.
//!
//! THE CONTRACT IS THE SCHEMA. The fields below have the names, arguments
//! and types the query service's have, in the same places (a compiled
//! query names a field by its place, and carries a signature of the
//! definitions it was compiled for, which the dispatcher checks against
//! these). No crate is shared with the service for it; that the two answer
//! alike is proven by the chain test (`service/src/picture_tests.rs`).
//!
//! A MISS. A resolver asked for what the picture does not hold says so
//! ([`miss`]) and the answer made so far is thrown away: the WHOLE query
//! then goes to the query service (`state::pql`), and what it showed to be
//! missing is added to the picture. What is held, exactly:
//!
//! - `mine` and `heldByMe` for the signed-in account, where the picture
//!   holds that list WHOLE (a list longer than the picture's first page is
//!   not answered from here: rows past the page are not held);
//! - `token(tokenId)`, and the `token` of a row, where the token's
//!   details are held;
//! - nothing else. A query that uses any other field, or one of these for
//!   another account, is not answered here.
//!
//! NOTHING OF STORAGE IS SHARED with the query service. Its root reads its
//! tables; this one reads [`Held`], which is laid out for the picture (one
//! account's two lists, each held whole or not at all, and the tokens whose
//! details are held). What the two have in common is the schema, and the
//! dispatcher.
//!
//! WHAT THE DISPATCHER DOES NOT GIVE, and how it is done here:
//! - a root with fewer fields than the schema: a query names a field by its
//!   place, so the fields here are in the service's places, and a place
//!   whose field is not held has a stand-in (`address`, `addresses`,
//!   `offer`). A query
//!   that uses a field after the last one here, or a stand-in, is refused
//!   by the dispatcher before any resolver runs: a miss.
//! - a resolver that says "not held" and ends the run: there is none (an
//!   `Err` is a field's error, and the run goes on). A resolver here notes
//!   the miss (`client_picture::miss`) and answers with nothing; the run
//!   goes to its end and its answer is thrown away.
//! - reading an answer back into rows: there is none, so what a forwarded
//!   answer brought is not taken from its bytes (see `state::pql`).

// (The types are spelled as the query service spells them: a field's
// signature is made of the text of its type.)
use psibase::services::token_types::Precision;
use psibase::services::tokens::{Amount, TokenId};
use psibase::{AccountNumber, TimePointSec};
use psio::graphql::Connection;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ops::Bound;
use tokens::{Kind, KindName, Orders, Proxies, Tag, Terms, TokenSettings};
use tokens_core::ledger::{held_key, mine_key, take_rows, Addr, Row, RowKey, Rows, Slice};
use tokens_core::view::{TokenInfo, View};
use tokens_core::Tid;

/// The query service's paging (the slice a page's arguments ask for, a
/// connection, a row's cursor), included by path: one copy of it.
#[path = "../../query-service/src/pages.rs"]
#[allow(dead_code)]
mod pages;

/// What a run found the picture not to hold.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Missed {
    /// Tokens whose details were asked for and are not held.
    pub tokens: Vec<Tid>,
}

/// WHAT IS HELD, as the resolvers read it: the rows of one account's two
/// lists, each where it is held whole, and the token details that are held.
/// `None` from a read: what was asked is not held, which is a miss (never
/// "there is none": a list that is held answers with its rows, or with none).
pub struct Held {
    me: u64,
    mine: Option<BTreeMap<RowKey, Row>>,
    held: Option<BTreeMap<RowKey, Row>>,
    tokens: BTreeMap<Tid, TokenInfo>,
}

impl Held {
    /// From the view the events are folded into, and the details of the
    /// tokens it does not mention (`more`).
    pub fn of(view: &View, more: &BTreeMap<Tid, TokenInfo>) -> Held {
        let me = view.me;
        let (mut mine, mut held) = (BTreeMap::new(), BTreeMap::new());
        for ((token, addr), row) in &view.rows {
            if addr.beneficiary == me {
                mine.insert(mine_key(*token, addr), *row);
            } else if addr.trustee == me {
                held.insert(held_key(*token, addr), *row);
            }
        }
        let mut tokens = more.clone();
        tokens.extend(view.tokens.iter().map(|(id, info)| (*id, info.clone())));
        Held {
            me,
            // A list longer than the view's first page is not held whole:
            // rows past the page are not in the view.
            mine: (me != 0 && view.reach.mine.is_none()).then_some(mine),
            held: (me != 0 && view.reach.held.is_none()).then_some(held),
            tokens,
        }
    }
}

impl Held {
    /// A slice of the rows `account` is the beneficiary of, by token,
    /// trustee, kind, tag.
    fn mine(&self, account: u64, slice: &Slice<RowKey>) -> Option<Rows<RowKey, Row>> {
        let list = self.mine.as_ref().filter(|_| account == self.me)?;
        Some(in_slice(list, slice))
    }
    /// A slice of the rows `account` is the trustee of for somebody else,
    /// by token, beneficiary, kind, tag.
    fn held_by(&self, account: u64, slice: &Slice<RowKey>) -> Option<Rows<RowKey, Row>> {
        let list = self.held.as_ref().filter(|_| account == self.me)?;
        Some(in_slice(list, slice))
    }
    fn token(&self, id: Tid) -> Option<TokenInfo> {
        self.tokens.get(&id).cloned()
    }
}

thread_local! {
    /// What the run reads.
    static HELD: RefCell<Option<Held>> = const { RefCell::new(None) };
    /// What the run asked for that is not held, beyond the miss itself.
    static MISSED: RefCell<Missed> = RefCell::new(Missed::default());
}

/// A resolver's word that what it was asked is not held.
fn miss() {
    client_picture::miss();
}

fn miss_token(id: Tid) {
    miss();
    MISSED.with(|m| {
        let mut missed = m.borrow_mut();
        if !missed.tokens.contains(&id) {
            missed.tokens.push(id);
        }
    });
}

/// A token's public details: the query service's `Token`, member for member.
#[derive(psio::GraphqlObject)]
pub struct Token {
    pub id: TokenId,
    pub precision: Precision,
    pub flags: TokenSettings,
    pub proxies: Proxies,
    pub may_proxy: Proxies,
    pub cancelled: Option<TimePointSec>,
    pub issuer: AccountNumber,
    pub issued: Amount,
    pub retired: Amount,
    pub max_issued: Amount,
    pub icon: Option<psibase::services::token_types::ContentId>,
    pub name: Option<psibase::services::token_types::TokenName>,
    pub label: String,
}

impl Token {
    fn new(id: u32, info: &TokenInfo) -> Token {
        let issuer = AccountNumber::new(info.issuer);
        Token {
            id: TokenId(id),
            precision: Precision::new(info.precision)
                .unwrap_or_else(|_| Precision::new(0).unwrap()),
            flags: TokenSettings(info.flags),
            proxies: Proxies(info.proxies),
            may_proxy: Proxies(info.may_proxy),
            cancelled: (info.cancelled != 0)
                .then(|| TimePointSec::from_ticks(i64::from(info.cancelled))),
            issuer,
            issued: Amount::new(info.issued),
            retired: Amount::new(info.retired),
            max_issued: Amount::new(info.max_issued),
            icon: info
                .icon
                .map(psibase::services::token_types::ContentId::new),
            name: info
                .name
                .filter(|n| n.text().is_some())
                .map(|n| psibase::services::token_types::TokenName::new(n.number())),
            label: tokens_core::name::label(&issuer.to_string(), info.name.as_ref(), id),
        }
    }

    /// The details of a token if they are held; a miss if they are not.
    fn held(id: Tid) -> Option<Token> {
        let token = HELD.with(|b| b.borrow().as_ref().and_then(|b| b.token(id)));
        let token = token.map(|info| Token::new(id, &info));
        #[cfg(feature = "audit-faults")]
        if token.is_none() && crate::faults::is(crate::faults::Fault::DefaultsWhatItDoesNotHold) {
            return Some(Token::new(
                id,
                &TokenInfo {
                    precision: 0,
                    flags: 0,
                    proxies: 0,
                    may_proxy: 0,
                    cancelled: 0,
                    issuer: 0,
                    issued: 0,
                    retired: 0,
                    max_issued: 0,
                    icon: None,
                    name: None,
                },
            ));
        }
        if token.is_none() {
            miss_token(id);
        }
        token
    }
}

/// The row of an address: the query service's `AddressRow`.
#[derive(psio::GraphqlObject)]
#[graphql(complex)]
pub struct AddressRow {
    pub token_id: TokenId,
    pub trustee: AccountNumber,
    pub beneficiary: AccountNumber,
    pub kind: Kind,
    pub kind_name: Option<KindName>,
    pub tag: Tag,
    pub amount: Amount,
    pub terms: Terms,
    pub orders: Orders,
}

impl AddressRow {
    fn new(token_id: u32, addr: &Addr, row: &Row) -> AddressRow {
        AddressRow {
            token_id: TokenId(token_id),
            trustee: AccountNumber::new(addr.trustee),
            beneficiary: AccountNumber::new(addr.beneficiary),
            kind: Kind(addr.kind),
            kind_name: Kind(addr.kind).name(),
            tag: Tag(addr.tag),
            amount: Amount::new(row.amount),
            terms: Terms(row.terms),
            orders: Orders(row.orders),
        }
    }
}

#[psio::graphql_object(complex)]
impl AddressRow {
    fn token(&self) -> Option<Token> {
        Token::held(self.token_id.0)
    }
}

/// What a field that can refuse answers, as the query service's.
type Answer<T> = Result<T, String>;

/// The root. Its fields read what the run holds ([`Held`]).
pub struct Query;

/// Which of an account's two lists.
#[derive(Clone, Copy)]
enum List {
    Mine,
    HeldByMe,
}

/// The rows of `list` a slice asks for. (A stretch that ends before it
/// starts has none: a `BTreeMap` will not be asked for one.)
fn in_slice(list: &BTreeMap<RowKey, Row>, slice: &Slice<RowKey>) -> Rows<RowKey, Row> {
    let empty = match (&slice.from, &slice.to) {
        (Bound::Included(a), Bound::Included(b)) => a > b,
        (Bound::Included(a) | Bound::Excluded(a), Bound::Excluded(b))
        | (Bound::Excluded(a), Bound::Included(b)) => a >= b,
        _ => false,
    };
    if empty {
        return Rows {
            rows: Vec::new(),
            more: false,
        };
    }
    take_rows(
        list.range((slice.from, slice.to))
            .map(|(key, row)| (*key, *row)),
        slice.limit,
        slice.from_end,
    )
}

/// A list's page, or a miss: any argument the service would refuse (a
/// cursor that is none, `first` with `last`) is the service's to refuse in
/// its own words.
#[allow(clippy::too_many_arguments)]
fn page(
    list: List,
    user: u64,
    within: Option<(Bound<RowKey>, Bound<RowKey>)>,
    first: Option<i32>,
    last: Option<i32>,
    before: &Option<String>,
    after: &Option<String>,
    addr: impl Fn(&RowKey) -> Addr,
) -> Answer<Connection<AddressRow>> {
    let read = || -> Option<Connection<AddressRow>> {
        let after = pages::cursor(after, pages::row_from_cursor).ok()?;
        let before = pages::cursor(before, pages::row_from_cursor).ok()?;
        let slice = pages::slice(first, last, after, before, within?).ok()?;
        let rows = HELD.with(|b| {
            let b = b.borrow();
            let b = b.as_ref()?;
            match list {
                List::Mine => b.mine(user, &slice),
                List::HeldByMe => b.held_by(user, &slice),
            }
        })?;
        Some(pages::connection(
            rows,
            slice.from_end,
            after.is_some(),
            before.is_some(),
            pages::row_cursor,
            |key, row| AddressRow::new(key.0, &addr(&key), &row),
        ))
    };
    read().ok_or_else(|| {
        miss();
        String::new()
    })
}

// The fields, in the query service's order: a query names a field by its
// place. A place whose field the picture does not hold has a stand-in that
// is a miss (its definition is not the service's, so the dispatcher
// refuses a query that uses it before the stand-in is run: a miss too).
#[psio::graphql_object]
#[allow(non_snake_case)]
impl Query {
    #[allow(clippy::too_many_arguments)]
    fn mine(
        &self,
        user: AccountNumber,
        tokenId: Option<TokenId>,
        trustee: Option<AccountNumber>,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> Answer<Connection<AddressRow>> {
        let within = match (tokenId.map(|id| id.0), trustee.map(|trustee| trustee.value)) {
            (Some(token), Some(trustee)) => Some((
                Bound::Excluded((token, trustee.saturating_sub(1), u8::MAX, u64::MAX)),
                Bound::Included((token, trustee, u8::MAX, u64::MAX)),
            )),
            (Some(token), None) => Some((
                Bound::Included((token, 0, 0, 0)),
                Bound::Included((token, u64::MAX, u8::MAX, u64::MAX)),
            )),
            (None, Some(_)) => None,
            (None, None) => Some((Bound::Unbounded, Bound::Unbounded)),
        };
        let me = user.value;
        page(
            List::Mine,
            me,
            within,
            first,
            last,
            &before,
            &after,
            |key| Addr::tagged(key.1, me, key.2, key.3),
        )
    }

    fn heldByMe(
        &self,
        user: AccountNumber,
        tokenId: Option<TokenId>,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> Answer<Connection<AddressRow>> {
        let within = match tokenId.map(|id| id.0) {
            Some(token) => (
                Bound::Included((token, 0, 0, 0)),
                Bound::Included((token, u64::MAX, u8::MAX, u64::MAX)),
            ),
            None => (Bound::Unbounded, Bound::Unbounded),
        };
        let me = user.value;
        page(
            List::HeldByMe,
            me,
            Some(within),
            first,
            last,
            &before,
            &after,
            |key| Addr::tagged(me, key.1, key.2, key.3),
        )
    }

    /// (The service's `address`: not held.)
    fn address(&self) -> Option<u8> {
        miss();
        None
    }

    /// (The service's `addresses`: not held.)
    fn addresses(&self) -> Option<u8> {
        miss();
        None
    }

    /// (The service's `offer`: not held.)
    fn offer(&self) -> Option<Terms> {
        miss();
        None
    }

    fn token(&self, tokenId: TokenId) -> Option<Token> {
        Token::held(tokenId.0)
    }
}

/// The answer to a compiled query (`body`: a pql request, as it would be
/// posted to the service's `/pql`) from what `data` holds, which is as of
/// `block`: the bytes the service would answer, or what is not held of it.
/// (Through `client_picture`: the dispatcher, the miss, and, where the
/// host asked for it, the word to the host of what was answered.)
pub fn answer(data: Held, body: &[u8], block: u32) -> Result<Vec<u8>, Missed> {
    HELD.with(|b| *b.borrow_mut() = Some(data));
    MISSED.with(|m| *m.borrow_mut() = Missed::default());
    let out = client_picture::answer_from_picture(&Query, body, block);
    HELD.with(|b| *b.borrow_mut() = None);
    out.ok_or_else(|| MISSED.with(|m| std::mem::take(&mut *m.borrow_mut())))
}

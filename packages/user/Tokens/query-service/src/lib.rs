//! The token ledger's queries.
//!
//! An account's wallet is two lists, each a root field and each a
//! connection read a page at a time in the order of its key: `mine` (the
//! rows the account is the beneficiary of: its own balances, what is held
//! for it, what waits for it) and `heldByMe` (the rows it is the trustee
//! of for somebody else: what it holds for others, what it sent that
//! waits). A page's plugin asks for the first page of each in one query,
//! builds a `tokens_core::view::View` from the answer and keeps it
//! current by applying the service's events. No list has a count and no
//! row a total: those would be reads of all of a list (the view sums what
//! it holds); `pageInfo.hasNextPage` says there is more.
//!
//! Amounts are the stored integers, written as decimal digits in a
//! string because a JSON number cannot hold a u64; the plugin formats
//! them with the token's precision.
//!
//! One GraphQL schema, served as pql and nothing else (`psibase::serve_pql`):
//! a client's host compiles the query text against the schema published at
//! `/pql-schema` and posts the compiled query to `/pql`; the answer is
//! pssz. No query text is parsed here: there is no `/graphql` of this
//! service's own (a tool that posts text is answered by the node's virtual
//! door, which compiles it and asks `/pql`).

pub mod pages;
mod types;

/// The most ids one query takes, and the most rows one list returns.
pub const MAX_IDS: usize = 100;
/// The page of history returned when neither `first` nor `last` is given.
pub const DEFAULT_PAGE: i32 = 50;

/// The header the node puts on a request it hands on from another app's
/// host (`https://<app>/proxy/<this service>/<path>`), naming that app.
/// The node strips it from every request that did not come that way.
pub const VIA_HEADER: &str = "X-Psibase-Via";

/// The folder of the app's files that holds its pages.
pub const SITE_FOLDER: &str = "site";

/// A token's icon (`/icon/<token>`) is a file an issuer put in `sites`
/// under this account (the service's `setIcon`), not a file of the site.
pub fn is_icon(request: &psibase::HttpRequest) -> bool {
    request.path().starts_with("/icon/")
}

/// A file of the site, for a request this service does not answer itself.
/// None: `sites` is asked next (the shared library under `/common/`, a
/// token's icon).
pub fn site_file(request: &psibase::HttpRequest) -> Option<psibase::HttpReply> {
    if is_icon(request) {
        return None;
    }
    psibase::serve_site(request, SITE_FOLDER)
}

/// Whether the request was made by another app's page, through the node.
pub fn came_through_another_app(request: &psibase::HttpRequest) -> bool {
    request
        .headers
        .iter()
        .any(|header| header.matches(VIA_HEADER))
}

/// Added to the history's condition to leave out what one trustee's
/// service did, by itself, with what it holds for the account under one
/// of its kinds (a billing service taking the price of each transaction
/// out of what the account prepaid, and giving part back). That is a
/// movement out of `{trustee, account, kind}`, unless it went to the
/// account's own balance (the account taking it out); and a movement
/// into it out of the trustee's own balance. Which trustee and kind is
/// the asker's to say: this service knows none.
///
/// The kind is written into the text as a number (it is a `u8`; a number
/// given as a parameter is text to the events reader and equals no
/// number: with the kind as a parameter this left nothing out). Six
/// parameters follow: trustee, account, account, account, trustee,
/// account.
pub fn not_held_use(kind: u8) -> String {
    format!(
        concat!(
            " AND NOT (from_kind = {kind} AND a = ? AND b = ? AND NOT (c = ? AND d = ? AND to_kind = 0))",
            " AND NOT (to_kind = {kind} AND c = ? AND d = ? AND from_kind = 0 AND a = c AND b = c)",
        ),
        kind = kind
    )
}

/// The condition for the activity of ONE address (trustee, beneficiary,
/// type, tag) in one token. `any_address` is a column group the token
/// service's package declares with the events service at install: the rows
/// that have these four values on the side funds left OR on the side they
/// are at now, read from an index of each side, merged in row order. The
/// token is written into the text by the caller (a number).
pub const ONE_ADDRESS: &str =
    "any_address_0 = ? AND any_address_1 = ? AND any_address_2 = ? AND any_address_3 = ?";

/// The one address whose activity is asked for, if one is: (trustee,
/// beneficiary, type, tag). `user`, whose session asks, is one of the
/// address's two accounts: the one that is not named. Nothing named is no
/// address (the whole history of the account).
///
/// An address's activity is its trustee's and its beneficiary's to read,
/// as its amount is: both are party to every movement of it.
pub fn one_address(
    user: psibase::AccountNumber,
    trustee: Option<psibase::AccountNumber>,
    beneficiary: Option<psibase::AccountNumber>,
    kind: Option<u8>,
    tag: Option<&str>,
) -> Result<Option<(psibase::AccountNumber, psibase::AccountNumber, u8, String)>, &'static str> {
    if trustee.is_none() && beneficiary.is_none() && kind.is_none() && tag.is_none() {
        return Ok(None);
    }
    let trustee = trustee.unwrap_or(user);
    let beneficiary = beneficiary.unwrap_or(user);
    if trustee != user && beneficiary != user {
        return Err("permission denied: an account's activity is told to its trustee and to its beneficiary; `user` has to be one of the two");
    }
    let tag = tag.unwrap_or("");
    if !(tag.is_empty() || (tag.len() == 32 && tag.bytes().all(|b| b.is_ascii_hexdigit()))) {
        return Err("a tag is empty or 32 hex digits");
    }
    Ok(Some((
        trustee,
        beneficiary,
        kind.unwrap_or(tokens_core::kind::NONE),
        tag.to_ascii_lowercase(),
    )))
}

/// The refusal of an issuer's question about what is not its own.
pub const NOT_SEEN: &str = "permission denied: a token's holders and its whole history are read by its issuer, and only where the token was created to let its issuer see all";

/// A page size as asked for, held to what one query may return.
pub fn page_size(asked: Option<i32>) -> Option<i32> {
    asked.map(|n| n.clamp(0, MAX_IDS as i32))
}

/// One row a trustee holds for somebody else, as `heldBy` answers it.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct HeldRow {
    pub token_id: u32,
    pub beneficiary: psibase::AccountNumber,
    pub kind: u8,
    /// Empty, or the 32 hex digits of the tag.
    pub tag: String,
    pub amount: u64,
    pub terms: u8,
    pub orders: u8,
}

/// Where a page of `heldBy` starts: after this row of the trustee's list.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct HeldKey {
    pub token_id: u32,
    pub beneficiary: psibase::AccountNumber,
    pub kind: u8,
    pub tag: String,
}

/// A page of `heldBy`: rows in the list's order (token, beneficiary, kind,
/// tag), and whether there are more after them.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct HeldPage {
    pub rows: Vec<HeldRow>,
    pub more: bool,
}

/// The refusal of `heldBy` and `eventsOf` to anybody but the trustee and
/// its own sub-accounts.
pub const NOT_THE_TRUSTEE: &str =
    "permission denied: what a trustee holds, and its transfers, are read by the trustee and its own sub-accounts";

/// The condition and parameters of `eventsOf`: the stored transfers in
/// which `trustee` is the trustee of the address the funds left (column
/// `a`) or of the address they are at now (column `c`), optionally of one
/// token, one kind and one tag on that same side. `any_account` is read
/// from the account columns' indexes; the rest filters those rows.
///
/// ONE TICKET: with a token, a kind AND a tag the answer is read from the
/// `trustee_tag` index (declared at install: the trustee, kind and tag of
/// either side, with the token) and costs what it returns, however much
/// else the trustee has done.
pub fn events_of(
    trustee: &str,
    token: Option<u32>,
    kind: Option<u8>,
    tag: Option<&str>,
) -> (String, Vec<String>) {
    if let (Some(token), Some(kind), Some(tag)) = (token, kind, tag) {
        return (
            format!("trustee_tag_0 = ? AND trustee_tag_1 = ? AND trustee_tag_2 = ? AND token_id = {token}"),
            vec![trustee.to_string(), kind.to_string(), tag.to_ascii_lowercase()],
        );
    }
    let mut params = vec![trustee.to_string()];
    let mut side = |account: &str, kind_column: &str, tag_column: &str| {
        let mut text = format!("({account} = ?");
        params.push(trustee.to_string());
        if let Some(kind) = kind {
            // (A number is written into the text: as a parameter it is
            // text to the events reader and equals no number.)
            text.push_str(&format!(" AND {kind_column} = {kind}"));
        }
        if let Some(tag) = tag {
            text.push_str(&format!(" AND {tag_column} = ?"));
            params.push(tag.to_ascii_lowercase());
        }
        text.push(')');
        text
    };
    let from = side("a", "from_kind", "from_tag");
    let to = side("c", "to_kind", "to_tag");
    let mut condition = format!("any_account = ? AND ({from} OR {to})");
    if let Some(token) = token {
        condition.push_str(&format!(" AND token_id = {token}"));
    }
    (condition, params)
}

#[psibase::service(name = "tokens+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use crate::pages::{self, connection, cursor};
    use crate::types::{Activity, AddressRow, Token};
    use crate::{page_size, DEFAULT_PAGE, MAX_IDS};
    use core::ops::Bound;
    use psibase::pql::EventConnection;
    use psibase::services::http_server;
    use psibase::*;
    use psio::graphql::Connection;
    use tokens::chain::Chain;
    use tokens::tables::tables::TokenTable;
    use tokens_core::ledger::{Addr, Ledger, LedgerRead};
    use tokens_core::view;

    fn ledger() -> Chain {
        Chain::reader(tokens::SERVICE)
    }

    /// The head block's number, as of this request: what every read made
    /// while answering it sees.
    /// Whether `asker` is the issuer of a token that was created letting
    /// its issuer read every balance and transfer of it.
    fn sees_all(chain: &Chain, token: u32, asker: u64) -> bool {
        chain.token(token).is_some_and(|t| {
            t.issuer == asker && t.flags & tokens_core::token_flag::ISSUER_SEES_ALL != 0
        })
    }

    fn head_block() -> u32 {
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        kv_get::<StatusRow, _>(&native, &status_key())
            .ok()
            .flatten()
            .and_then(|status| status.head)
            .map_or(0, |head| head.header.blockNum)
    }

    fn read_token(chain: &Chain, id: u32) -> Option<Token> {
        view::read_token(chain, id).map(|info| Token::new(id, &info))
    }

    struct Query {
        user: Option<AccountNumber>,
    }

    /// What a field that can refuse answers: the refusal is the field's
    /// error, in these words, and the field is null.
    type Answer<T> = Result<T, String>;

    impl Query {
        fn check_user_auth(&self, user: AccountNumber) -> Answer<()> {
            if self.user != Some(user) {
                return Err(format!(
                    "permission denied: '{}' must authorize your app to make this query. Send it through `tokens:plugin/authorized::graphql`.",
                    user
                ));
            }
            Ok(())
        }
    }

    // The query root, on psio's engine alone: each method is a field, its
    // parameters the field's arguments, an `Err` the field's error.
    #[psio::graphql_object]
    impl Query {
        /// The rows `user` is the beneficiary of: its own balances, what
        /// is held for it, and the transfers that wait for it; by token,
        /// trustee, kind, tag. With `tokenId`, that token's only; with
        /// `trustee` as well, only those that trustee holds (with `user`
        /// itself as the trustee: its own balance and its own pockets).
        /// `trustee` needs `tokenId`. The user only.
        ///
        /// This and `heldByMe` are the start of a live view: asked
        /// together in one query they are read at one block, which
        /// whoever runs the query knows (the node's event socket says,
        /// with the answer, and sends the events of the blocks after
        /// it). Each is in the order of its key and can be asked for in
        /// no other; a cursor is a row's key.
        fn mine(
            &self,
            user: AccountNumber,
            tokenId: Option<u32>,
            trustee: Option<AccountNumber>,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Answer<Connection<AddressRow>> {
            self.check_user_auth(user)?;
            let (after, before) = (
                cursor(&after, pages::row_from_cursor)?,
                cursor(&before, pages::row_from_cursor)?,
            );
            let within = match (tokenId, trustee.map(|trustee| trustee.value)) {
                // From after the last key a lower account could have (an
                // account's number is never 0) to this trustee's last.
                (Some(token), Some(trustee)) => (
                    Bound::Excluded((token, trustee.saturating_sub(1), u8::MAX, u128::MAX)),
                    Bound::Included((token, trustee, u8::MAX, u128::MAX)),
                ),
                (Some(token), None) => (
                    Bound::Included((token, 0, 0, 0)),
                    Bound::Included((token, u64::MAX, u8::MAX, u128::MAX)),
                ),
                (None, Some(_)) => return Err("`trustee` needs `tokenId`".into()),
                (None, None) => (Bound::Unbounded, Bound::Unbounded),
            };
            let slice = pages::slice(first, last, after, before, within)?;
            let rows = ledger().mine(user.value, &slice);
            Ok(connection(
                rows,
                slice.from_end,
                after.is_some(),
                before.is_some(),
                pages::row_cursor,
                |(token, trustee, kind, tag), row| {
                    AddressRow::new(token, &Addr::tagged(trustee, user.value, kind, tag), &row)
                },
            ))
        }

        /// The rows `user` is the trustee of for somebody else: what it
        /// holds for others, and the transfers it sent that still wait;
        /// by token, beneficiary, kind, tag. With `tokenId`, that token's
        /// only. Read from a display index outside the chain's objective
        /// state. The user only.
        fn heldByMe(
            &self,
            user: AccountNumber,
            tokenId: Option<u32>,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Answer<Connection<AddressRow>> {
            self.check_user_auth(user)?;
            let (after, before) = (
                cursor(&after, pages::row_from_cursor)?,
                cursor(&before, pages::row_from_cursor)?,
            );
            let within = match tokenId {
                Some(token) => (
                    Bound::Included((token, 0, 0, 0)),
                    Bound::Included((token, u64::MAX, u8::MAX, u128::MAX)),
                ),
                None => (Bound::Unbounded, Bound::Unbounded),
            };
            let slice = pages::slice(first, last, after, before, within)?;
            let rows = ledger().held_by(user.value, &slice);
            Ok(connection(
                rows,
                slice.from_end,
                after.is_some(),
                before.is_some(),
                pages::row_cursor,
                |(token, beneficiary, kind, tag), row| {
                    AddressRow::new(
                        token,
                        &Addr::tagged(user.value, beneficiary, kind, tag),
                        &row,
                    )
                },
            ))
        }

        /// What is at one address of a token: what `trustee` holds for
        /// `beneficiary` under a kind and a tag (the tag empty, or 32 hex
        /// digits); an account's own balance is the address with the
        /// account as both, kind 0 and no tag. Nothing if there is no
        /// row. For its trustee and its beneficiary; and for the issuer
        /// of a token that was created letting its issuer see all, and
        /// of no other. As the service's own `getEscrow`; anybody else
        /// is refused. One read by key.
        fn address(
            &self,
            tokenId: u32,
            trustee: AccountNumber,
            beneficiary: AccountNumber,
            kind: u8,
            tag: String,
        ) -> Answer<Option<AddressRow>> {
            let tag = tokens::tag_value(&tag).ok_or("a tag is empty or 32 hex digits")?;
            let addr = Addr::tagged(trustee.value, beneficiary.value, kind, tag);
            if tag != 0 && kind == tokens_core::kind::NONE {
                return Err("not an address".into());
            }
            let chain = ledger();
            let asker = self.user.map(|user| user.value);
            // A TOKEN WHOSE READS ARE PROXIED keeps its balances where its
            // issuer says: the answer is the token service's own read,
            // made for the asker (`readAs`), which asks the issuer. Such a
            // row has no terms or orders here: only an amount.
            if let (Some(asker), true) = (
                asker,
                chain
                    .token(tokenId)
                    .is_some_and(|t| t.proxies & tokens_core::proxy::READ != 0),
            ) {
                let address = tokens::Address::of(&addr);
                let held =
                    tokens::Wrapper::call().readAs(tokenId, AccountNumber::new(asker), address);
                let row = tokens_core::ledger::Row {
                    amount: held.amount.value,
                    terms: held.terms,
                    orders: held.orders,
                };
                return Ok(held.exists.then(|| AddressRow::new(tokenId, &addr, &row)));
            }
            if !asker.is_some_and(|asker| addr.has(asker) || sees_all(&chain, tokenId, asker)) {
                return Err(
                    "permission denied: an address is read by its trustee and its beneficiary, and by the issuer of a token created to let its issuer see all".into(),
                );
            }
            Ok(chain
                .at(tokenId, &addr)
                .map(|row| AddressRow::new(tokenId, &addr, &row)))
        }

        /// What `account` offers, as a trustee, for a kind of escrow in
        /// a token: the terms (`tokens_core::terms` bits) an escrow of
        /// that kind opens with when somebody deposits with it, or
        /// nothing if it takes none of that kind. Public, as the
        /// service's own `getOffer`: an offer is made to everybody. One
        /// read by key.
        fn offer(&self, tokenId: u32, account: AccountNumber, kind: u8) -> Option<u8> {
            ledger().offer(account.value, tokenId, kind)
        }

        /// A token's public details.
        fn token(&self, tokenId: u32) -> Option<Token> {
            read_token(&ledger(), tokenId)
        }

        /// The token a symbol is on, if it is on one. Public.
        fn tokenBySymbol(&self, symbol: AccountNumber) -> Option<Token> {
            // No symbol is the account number 0, which every token
            // without one has: it finds nothing.
            if symbol.value == 0 {
                return None;
            }
            let row = TokenTable::with_service(tokens::SERVICE)
                .get_index_by_symbol()
                .range((symbol, 0)..=(symbol, u32::MAX))
                .next()?;
            read_token(&ledger(), row.id)
        }

        /// A TOKEN'S PUBLIC TOTALS, as of now: transfers and their
        /// volume, custody moves and theirs, the accounts holding some,
        /// what was issued and retired. Public. One read of the
        /// token's record and one of its totals.
        fn tokenStats(&self, tokenId: u32) -> Option<crate::types::TokenStats> {
            let chain = ledger();
            let t = chain.token(tokenId)?;
            let totals = chain.totals(tokenId);
            Some(crate::types::TokenStats {
                transfers: t.stats.transfers.to_string(),
                volume: t.stats.volume.to_string(),
                custody_moves: t.stats.moves.to_string(),
                custody_volume: t.stats.moved.to_string(),
                holders: t.stats.holders,
                issued: totals.issued.to_string(),
                retired: totals.retired.to_string(),
                day: u32::from(t.stats.day),
            })
        }

        /// A TOKEN'S LAST DAYS: its totals at the close of each of the
        /// last days on which it moved (the stored `dayclosed` events),
        /// oldest first, at most 100. Cumulative: a day's own figures
        /// are the difference between two consecutive points; the
        /// totals of the day that is not closed yet are `tokenStats`.
        /// Public.
        // (A series by week or month, kept for good, is a later step with
        // an indexer of its own: gofractally/psibase#2470.)
        fn tokenDays(&self, tokenId: u32, last: Option<i32>) -> Vec<crate::types::TokenDay> {
            let limit = last.unwrap_or(MAX_IDS as i32).clamp(1, MAX_IDS as i32);
            // (Numbers only are written into the text: nothing a caller typed.)
            let query = format!("SELECT * FROM \"history.tokens.dayclosed\" WHERE token_id = {tokenId} ORDER BY day DESC LIMIT {limit}");
            let json = psibase::services::r_events::Wrapper::call().sqlQuery(query, Vec::new());
            crate::types::days_from_rows(&String::from_utf8(json).unwrap_or_default())
        }

        /// The token an issuer gave this name to (`setName`), if there
        /// is one; `group` empty for a name with none. Public. One read
        /// by key.
        fn tokenByName(&self, issuer: AccountNumber, group: String, name: String) -> Option<Token> {
            let named = tokens_core::name::TokenName::parse(&group, &name)?;
            let id = ledger().named(issuer.value, &named)?;
            read_token(&ledger(), id)
        }

        /// The public details of up to 100 tokens, in the order asked;
        /// null where there is no such token.
        fn tokens(&self, ids: Vec<u32>) -> Answer<Vec<Option<Token>>> {
            if ids.len() > MAX_IDS {
                return Err("at most 100 tokens per query".into());
            }
            let chain = ledger();
            Ok(ids.into_iter().map(|id| read_token(&chain, id)).collect())
        }

        /// The tokens `user` issues: those it created (a token's issuer
        /// never changes). A connection, by the token's number; a cursor
        /// is that number. The user only. Read from a list by issuer
        /// that is written when a token is created: nothing is searched.
        fn issuedTokens(
            &self,
            user: AccountNumber,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Answer<Connection<Token>> {
            self.check_user_auth(user)?;
            let (after, before) = (
                cursor(&after, pages::token_from_cursor)?,
                cursor(&before, pages::token_from_cursor)?,
            );
            let slice = pages::slice(
                first,
                last,
                after,
                before,
                (Bound::Unbounded, Bound::Unbounded),
            )?;
            let chain = ledger();
            let rows = chain.issued_by(user.value, &slice);
            let (previous, next) = if slice.from_end {
                (rows.more, before.is_some())
            } else {
                (after.is_some(), rows.more)
            };
            Ok(Connection::new(
                rows.rows.into_iter().filter_map(|(id, ())| {
                    Some((pages::token_cursor(&id), read_token(&chain, id)?))
                }),
                previous,
                next,
            ))
        }

        /// What the issuer of a token has recorded for `account` in
        /// advance of its accepting the token: 0 nothing, 1 approved, 2
        /// rejected. For the account itself and the token's issuer (who
        /// recorded it); anybody else is refused.
        fn holder(&self, tokenId: u32, account: AccountNumber) -> Answer<u8> {
            let chain = ledger();
            let asker = self.user.map(|user| user.value);
            let issues = |asker: u64| chain.token(tokenId).is_some_and(|t| t.issuer == asker);
            if !asker.is_some_and(|asker| asker == account.value || issues(asker)) {
                return Err(
                    "permission denied: what an issuer recorded for an account is told to that account and to the issuer".into(),
                );
            }
            Ok(tokens_core::Holder::to_u8(
                chain.holder(tokenId, account.value),
            ))
        }

        /// THE HOLDERS OF A TOKEN, FOR ITS ISSUER, where the token was
        /// created letting its issuer see all: the own balances of the
        /// accounts that accepted it, by account; a cursor is an account.
        /// `user` is the issuer. For any other token, and for anybody
        /// else, it is refused: a token's holders are nobody's to list
        /// unless the token said so when it was created.
        fn holders(
            &self,
            user: AccountNumber,
            tokenId: u32,
            first: Option<i32>,
            after: Option<String>,
        ) -> Answer<Connection<AddressRow>> {
            self.check_user_auth(user)?;
            let chain = ledger();
            if !sees_all(&chain, tokenId, user.value) {
                return Err(crate::NOT_SEEN.into());
            }
            let after = cursor(&after, |text| {
                AccountNumber::from_exact(text).ok().map(|a| a.value)
            })?;
            let slice = pages::slice(
                first,
                None,
                after,
                None,
                (Bound::Unbounded, Bound::Unbounded),
            )?;
            let rows = chain.holders_of(tokenId, &slice);
            Ok(Connection::new(
                rows.rows.into_iter().filter_map(|(account, ())| {
                    let addr = Addr::own(account);
                    let row = chain.at(tokenId, &addr)?;
                    Some((
                        AccountNumber::new(account).to_string(),
                        AddressRow::new(tokenId, &addr, &row),
                    ))
                }),
                after.is_some(),
                rows.more,
            ))
        }

        /// THE WHOLE HISTORY OF A TOKEN, FOR ITS ISSUER, where the token
        /// was created letting its issuer see all: every movement of it,
        /// whoever's. `user` is the issuer. For any other token it is
        /// refused, though the stored events exist: what is stored is
        /// not thereby anybody's to read. (An issuer that wants to follow
        /// its token's transfers as they happen asks this again.)
        fn tokenHistory(
            &self,
            user: AccountNumber,
            tokenId: u32,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Answer<EventConnection<Activity>> {
            self.check_user_auth(user)?;
            if !sees_all(&ledger(), tokenId, user.value) {
                return Err(crate::NOT_SEEN.into());
            }
            if first.is_some() && last.is_some() {
                return Err("give `first` or `last`, not both".into());
            }
            let first = page_size(first);
            let last = match (first, page_size(last)) {
                (None, None) => Some(DEFAULT_PAGE),
                (_, last) => last,
            };
            EventQuery::new("history.tokens.transferred")
                .condition(format!("token_id = {tokenId}"))
                .first(first)
                .last(last)
                .before(before)
                .after(after)
                .pql()
        }

        /// THE STORED ACCEPTANCES OF A TOKEN (the history event
        /// `accepted`): for the issuer of a token created to let its
        /// issuer see all, every account that accepted it, in the order
        /// they did; for anybody else, `user`'s own acceptance of it and
        /// no other. Read from the index over the token.
        fn accepted(
            &self,
            user: AccountNumber,
            tokenId: u32,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Answer<EventConnection<crate::types::Acceptance>> {
            self.check_user_auth(user)?;
            if first.is_some() && last.is_some() {
                return Err("give `first` or `last`, not both".into());
            }
            let first = page_size(first);
            let last = match (first, page_size(last)) {
                (None, None) => Some(DEFAULT_PAGE),
                (_, last) => last,
            };
            let query = EventQuery::new("history.tokens.accepted");
            let query = if sees_all(&ledger(), tokenId, user.value) {
                query.condition(format!("token_id = {tokenId}"))
            } else {
                query.condition_with_params(
                    format!("token_id = {tokenId} AND account = ?"),
                    vec![user.to_string()],
                )
            };
            query
                .first(first)
                .last(last)
                .before(before)
                .after(after)
                .pql()
        }

        /// The block this answer was read at: the head block. `history`
        /// is complete up to it and no further. A block's history can be
        /// read once the block is the head, and the event that tells a
        /// page of a movement is sent before that, while its block is
        /// still being built. So a page that was told of a movement in
        /// block N asks for this beside `history`, and asks again while
        /// it is below N.
        fn headBlock(&self) -> u32 {
            head_block()
        }

        /// The name `account` was registered with, or nothing for an
        /// account nobody registered. An account whose number is a hash
        /// of its name is told apart from any other name with the same
        /// hash only by this: the wallet asks before it sends to one.
        fn registeredName(&self, account: AccountNumber) -> Option<String> {
            psibase::services::accounts::Wrapper::call()
                .getAccount(account)
                .map(|row| row.display_name())
        }

        /// The stored history of `user`'s holdings: the events that name
        /// the account, optionally of one token. Edges are in the order
        /// the events happened; `last` and `before` page back from the
        /// newest, and with neither `first` nor `last` the newest 50 are
        /// returned. At most 100 a page. The user only.
        ///
        /// With `withoutTrustee` and `withoutKind`, what that trustee
        /// did by itself with what it holds for `user` under that kind
        /// is left out: on a network that bills, every transaction an
        /// account sends takes its price out of what the account prepaid
        /// with the billing service, one more movement for each thing
        /// the account does. (What the account pays in and takes out
        /// itself is always there.)
        ///
        /// ONE ACCOUNT'S ACTIVITY. With any of `trustee`, `beneficiary`,
        /// `kind`, `tag`, the answer is the movements in and out of that
        /// one address of the token `tokenId` (which is then required):
        /// what `trustee` holds for `beneficiary` under the type `kind`
        /// and the tag `tag` (empty, or 32 hex digits). `user` is one of
        /// the two accounts and need not be named again: for what an app
        /// holds for the user, `trustee` and `kind`; for the user's own
        /// balance, `kind: 0`; for an account the user named, `kind` and
        /// `tag`; and a trustee asks with itself as `user` and the
        /// `beneficiary`. It is read from an index of addresses, never by
        /// going through the account's other movements; while that index
        /// is being built the answer is a refusal that says so.
        fn history(
            &self,
            user: AccountNumber,
            tokenId: Option<u32>,
            withoutTrustee: Option<AccountNumber>,
            withoutKind: Option<u8>,
            trustee: Option<AccountNumber>,
            beneficiary: Option<AccountNumber>,
            kind: Option<u8>,
            tag: Option<String>,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Answer<EventConnection<Activity>> {
            self.check_user_auth(user)?;
            if first.is_some() && last.is_some() {
                return Err("give `first` or `last`, not both".into());
            }
            let first = page_size(first);
            let last = match (first, page_size(last)) {
                (None, None) => Some(DEFAULT_PAGE),
                (_, last) => last,
            };

            if let Some((trustee, beneficiary, kind, tag)) =
                crate::one_address(user, trustee, beneficiary, kind, tag.as_deref())?
            {
                let Some(token) = tokenId else {
                    return Err("an account's activity is of one token: give `tokenId`".into());
                };
                return EventQuery::new("history.tokens.transferred")
                    .condition_with_params(
                        format!("{} AND token_id = {token}", crate::ONE_ADDRESS),
                        vec![
                            trustee.to_string(),
                            beneficiary.to_string(),
                            kind.to_string(),
                            tag,
                        ],
                    )
                    .first(first)
                    .last(last)
                    .before(before)
                    .after(after)
                    .pql();
            }

            // `any_account`: every row that names the user in one of its
            // account columns (a, b, c, d), which the events reader takes
            // from those columns' indexes, merged in row order. An OR of
            // the four is not planned over the indexes at all and reads
            // the whole table. What follows it only filters those rows.
            let mut condition = String::from("any_account = ?");
            let mut params = vec![user.to_string()];
            if let Some(token) = tokenId {
                condition.push_str(&format!(" AND token_id = {token}"));
            }
            if let (Some(trustee), Some(kind)) = (withoutTrustee, withoutKind) {
                condition.push_str(&crate::not_held_use(kind));
                let (t, u) = (trustee.to_string(), user.to_string());
                params.extend([t.clone(), u.clone(), u.clone(), u.clone(), t, u]);
            }
            EventQuery::new("history.tokens.transferred")
                .condition_with_params(condition, params)
                .first(first)
                .last(last)
                .before(before)
                .after(after)
                .pql()
        }
    }

    /// Whether the sender asks as `trustee`: it is the trustee, or one of
    /// the trustee's own sub-accounts (its query service, `trustee+1`).
    /// Only an account creates its sub-accounts (the accounts service
    /// refuses anybody else), which is also what lets a service's own
    /// sub-accounts read its stored events.
    fn asks_as(trustee: AccountNumber) {
        if get_sender().base() != trustee || trustee.is_subaccount() {
            abort_message(crate::NOT_THE_TRUSTEE);
        }
    }

    /// WHAT A TRUSTEE HOLDS FOR OTHERS, FOR THE TRUSTEE'S OWN SERVICES:
    /// the rows of the addresses `trustee` is the trustee of for somebody
    /// else (what `heldByMe` answers the trustee's session), in the
    /// order token, beneficiary, kind, tag; at most `limit` rows (100 at
    /// most) after `after`. For a sender that is `trustee` or one of its
    /// sub-accounts, and nobody else. (A token whose reads are proxied
    /// keeps its balances with its issuer: it has no rows here; ask
    /// `tokens.getEscrow` for one address of it.)
    #[action]
    fn heldBy(
        trustee: AccountNumber,
        after: Option<crate::HeldKey>,
        limit: u32,
    ) -> crate::HeldPage {
        asks_as(trustee);
        let limit = (limit as usize).min(MAX_IDS);
        let slice = match after {
            Some(key) => {
                let Some(tag) = tokens::tag_value(&key.tag) else {
                    abort_message("a tag is empty or 32 hex digits");
                };
                tokens_core::ledger::Slice::after(
                    (key.token_id, key.beneficiary.value, key.kind, tag),
                    limit,
                )
            }
            None => tokens_core::ledger::Slice::first(limit),
        };
        let page = ledger().held_by(trustee.value, &slice);
        crate::HeldPage {
            rows: page
                .rows
                .into_iter()
                .map(|((token_id, beneficiary, kind, tag), row)| crate::HeldRow {
                    token_id,
                    beneficiary: AccountNumber::new(beneficiary),
                    kind,
                    tag: tokens::tag_text(tag),
                    amount: row.amount,
                    terms: row.terms,
                    orders: row.orders,
                })
                .collect(),
            more: page.more,
        }
    }

    /// THE STORED TRANSFERS OF WHAT A TRUSTEE HOLDS, FOR THE TRUSTEE'S OWN
    /// SERVICES: every stored `transferred` event (with its memo and its
    /// data) in which `trustee` is the trustee of the address the funds
    /// left or of the address they are at now; optionally of one token,
    /// and of one kind and one tag on that side (with all three, token,
    /// kind and tag, it is read from an index of exactly that and costs
    /// only the rows it returns; with fewer, the trustee's transfers are
    /// read from the account index and filtered). Oldest first, at most
    /// `limit` (100 at most) after the row number `after` (0 for the
    /// start). The answer is the JSON text of the rows as the events
    /// service gives them: `ROWID` (give the last one as the next
    /// `after`), then the event's columns (`token_id`, `a`, `b`, `c`,
    /// `d`, `from_kind`, `to_kind`, `from_tag`, `to_tag`, `amount`,
    /// `flags`, `memo`, `data`, `by`). For a sender that is `trustee` or
    /// one of its sub-accounts, and nobody else.
    #[action]
    fn eventsOf(
        trustee: AccountNumber,
        token_id: Option<u32>,
        kind: Option<u8>,
        tag: Option<String>,
        after: u64,
        limit: u32,
    ) -> String {
        asks_as(trustee);
        if let Some(tag) = &tag {
            if tokens::tag_value(tag).is_none() {
                abort_message("a tag is empty or 32 hex digits");
            }
        }
        let limit = (limit as usize).min(MAX_IDS);
        let (condition, params) =
            crate::events_of(&trustee.to_string(), token_id, kind, tag.as_deref());
        let query = format!(
            "SELECT ROWID, * FROM \"history.tokens.transferred\" WHERE {condition} AND ROWID > {after} ORDER BY ROWID ASC LIMIT {limit}"
        );
        let json = psibase::services::r_events::Wrapper::call()
            .sqlQuery(query, params.into_iter().map(Into::into).collect());
        String::from_utf8(json).unwrap_or_default()
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        assert_eq!(
            get_sender(),
            http_server::SERVICE,
            "permission denied: only 'http-server' may call serveSys",
        );

        // A registered server may be reused by another account. A session
        // for that account's host must not open the private queries here.
        let root = http_server::Wrapper::call().rootHost(request.host.clone());
        let root = root.to_string_lossy();
        // Nor may a request that came through another app's host (the
        // node's `/proxy/tokens/...`, gofractally/psibase#2328). It is
        // given to this service as a request to its own host with the
        // session of the app's host, so `user` is the visitor of that app,
        // and it is the app's page that asks. An app reads a user's wallet
        // through this service's plugin, which asks the user first; here
        // it is told what anybody is told.
        let user = (!crate::came_through_another_app(&request)
            && request.host.eq_ignore_ascii_case(&format!("tokens.{root}")))
        .then_some(user)
        .flatten();

        // Who is asking is decided once, above.
        let root = Query { user };
        // `POST /pql` and `GET /pql-schema` are the whole of what is
        // answered as a query: no query text is parsed here.
        None.or_else(|| serve_pql(&request, &root))
            // Everything else is a file of the site: the folder `site` of
            // this app's files in Files (`ipfs`), which a package install
            // switches in the transaction that sets this service's code
            // (gofractally/psibase#2443).
            .or_else(|| crate::site_file(&request))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_through_another_apps_host_is_known_by_its_header() {
        let request = |headers: Vec<psibase::HttpHeader>| psibase::HttpRequest {
            host: "tokens.psibase.io".into(),
            method: "POST".into(),
            target: "/graphql".into(),
            contentType: "application/json".into(),
            headers,
            body: Vec::new().into(),
        };
        assert!(!came_through_another_app(&request(vec![])));
        assert!(!came_through_another_app(&request(vec![
            psibase::HttpHeader::new("Accept", "*/*")
        ])));
        assert!(came_through_another_app(&request(vec![
            psibase::HttpHeader::new("X-Psibase-Via", "storeapp")
        ])));
        // A header's name is matched whatever its case.
        assert!(came_through_another_app(&request(vec![
            psibase::HttpHeader::new("x-psibase-via", "storeapp")
        ])));
    }

    #[test]
    fn the_condition_that_leaves_a_trustees_own_use_out_names_the_kind_as_a_number() {
        let condition = not_held_use(31);
        assert_eq!(condition.matches('?').count(), 6);
        assert!(
            condition.contains("from_kind = 31 ") && condition.contains("to_kind = 31 "),
            "{condition}"
        );
        assert_eq!(tokens_core::kind::NONE, 0);
    }

    #[test]
    fn one_address_is_the_users_own_or_one_it_is_party_to() {
        let (alice, bob, exchange) = (
            psibase::account!("alice"),
            psibase::account!("bob"),
            psibase::account!("exchange"),
        );
        let tag = "736176696e6773000000000000000000";
        // Nothing named: the whole history, no address.
        assert_eq!(one_address(alice, None, None, None, None), Ok(None));
        // Her own balance, an account she named, and what an app holds for her.
        assert_eq!(
            one_address(alice, None, None, Some(0), None),
            Ok(Some((alice, alice, 0, String::new())))
        );
        assert_eq!(
            one_address(alice, None, None, Some(16), Some(tag)),
            Ok(Some((alice, alice, 16, tag.to_string())))
        );
        assert_eq!(
            one_address(alice, Some(exchange), None, Some(16), None),
            Ok(Some((exchange, alice, 16, String::new())))
        );
        // A trustee asks about what it holds for one beneficiary.
        assert_eq!(
            one_address(exchange, None, Some(alice), Some(16), None),
            Ok(Some((exchange, alice, 16, String::new())))
        );
        // Not about an address the asker is no party to.
        assert!(
            one_address(bob, Some(exchange), Some(alice), Some(16), None)
                .unwrap_err()
                .starts_with("permission denied")
        );
        // A tag is written one way, whatever case it was asked in.
        assert_eq!(
            one_address(alice, None, None, Some(16), Some(&tag.to_uppercase()))
                .unwrap()
                .unwrap()
                .3,
            tag
        );
        assert!(one_address(alice, None, None, Some(16), Some("savings")).is_err());
        assert_eq!(ONE_ADDRESS.matches('?').count(), 4);
    }

    #[test]
    fn page_sizes_are_bounded() {
        assert_eq!(page_size(None), None);
        assert_eq!(page_size(Some(10)), Some(10));
        assert_eq!(page_size(Some(100_000)), Some(100));
        assert_eq!(page_size(Some(-1)), Some(0));
    }
}

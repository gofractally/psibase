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
//! EVERY VALUE WITH A MEANING HAS A NAMED TYPE in the schema, the same in
//! an answer and in an argument: a token's number (`TokenId`), an amount
//! (`Amount`: the stored integer; the plugin formats it with the token's
//! precision), an account (`AccountNumber`), a token's name
//! (`TokenName`), an address's type and tag (`Kind`, `Tag`), a row's bits
//! (`Terms`, `Orders`), a token's (`TokenSettings`, `Proxies`,
//! `Precision`), a time (`DateTime`), a day (`Day`). Each has a
//! text form, which a query written as text is answered in, and a binary
//! form, which a query sent as pql is answered in; both are said where
//! the type is declared (`psibase::services::tokens`,
//! `psibase::services::token_types`).
//!
//! EVERY FIELD THAT READS ONE THING BY ITS KEY HAS A LIST FORM that reads
//! up to 100 by their keys, in the order asked, null where there is
//! none: `tokens`, `addresses`, `tokensStats`, `tokensByName`,
//! `holderStates`. What the single form refuses, the list form refuses
//! whole: an entry is never answered null because it may not be read.
//!
//! One GraphQL schema, served as pql and nothing else (`psibase::serve_pql`):
//! a client's host compiles the query text against the schema published at
//! `/pql-schema` and posts the compiled query to `/pql`; the answer is
//! pssz. No query text is parsed here: there is no `/graphql` of this
//! service's own (a tool that posts text is answered by the node's virtual
//! door, which compiles it and asks `/pql`).

pub mod pages;
mod types;

/// The most ids (or keys) one query takes, and the most rows one list returns.
pub const MAX_IDS: usize = 100;
/// The page of history returned when neither `first` nor `last` is given.
pub const DEFAULT_PAGE: i32 = 50;

/// The header the node puts on a request it hands on from another app's
/// host (`https://<app>/proxy/<this service>/<path>`), naming that app.
/// The node strips it from every request that did not come that way.
pub const VIA_HEADER: &str = "X-Psibase-Via";

/// The folder of the app's files that holds its pages.
pub const SITE_FOLDER: &str = "site";

/// A file of the site, for a request this service does not answer itself.
/// None: `sites` is asked next (the shared library under `/common/`).
/// (A token's icon is no file of this host: it is read from the content
/// store by its handle, `Token.icon`.)
pub fn site_file(request: &psibase::HttpRequest) -> Option<psibase::HttpReply> {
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

/// A tag as the stored `transferred` event's columns `from_tag` and
/// `to_tag` have it: its 64 bits as a signed number (the stored history
/// is read through SQLite, which has no unsigned 64-bit number; see the
/// event's own description in the token service). A tag is written into
/// a condition, or given as a parameter of an index, as the digits of
/// this number.
pub const fn stored_tag(tag: u64) -> i64 {
    tag as i64
}

/// The tag a stored column's number is (`stored_tag` back).
pub const fn tag_of_stored(stored: i64) -> u64 {
    stored as u64
}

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
    tag: Option<u64>,
) -> Result<Option<(psibase::AccountNumber, psibase::AccountNumber, u8, u64)>, &'static str> {
    if trustee.is_none() && beneficiary.is_none() && kind.is_none() && tag.is_none() {
        return Ok(None);
    }
    let trustee = trustee.unwrap_or(user);
    let beneficiary = beneficiary.unwrap_or(user);
    if trustee != user && beneficiary != user {
        return Err("permission denied: an account's activity is told to its trustee and to its beneficiary; `user` has to be one of the two");
    }
    Ok(Some((
        trustee,
        beneficiary,
        kind.unwrap_or(tokens_core::kind::NONE),
        // No tag named is the address with no tag (0).
        tag.unwrap_or(0),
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
    /// The token's number.
    pub token_id: u32,
    /// The account the trustee holds the funds for. Never the trustee
    /// itself: its own balances are not in this list.
    pub beneficiary: psibase::AccountNumber,
    /// The address's kind: 0 none, 1 a transfer the trustee sent that
    /// still waits for its receiver; from 16 up, what the trustee means
    /// by it.
    pub kind: psibase::services::tokens::Kind,
    /// The address's tag; 0 for none.
    pub tag: psibase::services::tokens::Tag,
    /// What is at the address, in the token's smallest unit (a whole
    /// number; the token's `precision` says where the decimal point is
    /// shown). 0 for a row kept while it is empty.
    pub amount: u64,
    /// The row's terms (`Terms` bits): 1 the trustee may
    /// withdraw, 2 the beneficiary may withdraw, 4 somebody other than
    /// the two may deposit, 32 the row stays when it is empty, 64 funds
    /// leave only as the whole amount.
    pub terms: psibase::services::tokens::Terms,
    /// The row's orders (`Orders` bits): 1 the trustee's
    /// standing order for a merkle event of every transfer out, 2 the
    /// beneficiary's, 4 frozen by the token's issuer.
    pub orders: psibase::services::tokens::Orders,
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
    /// The four parts of the list's key, in its order: the token's
    /// number, the beneficiary, the kind, the tag. Those of the last row
    /// of the page before.
    pub token_id: u32,
    /// The account the funds of that row are held for.
    pub beneficiary: psibase::AccountNumber,
    /// The address type of that row.
    pub kind: psibase::services::tokens::Kind,
    /// The tag; 0 for none.
    pub tag: psibase::services::tokens::Tag,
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
    /// At most `limit` rows (100 at most), in the list's order.
    pub rows: Vec<HeldRow>,
    /// Whether the list has rows after these: ask again with the last
    /// row's key as `after`.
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
    tag: Option<u64>,
) -> (String, Vec<String>) {
    if let (Some(token), Some(kind), Some(tag)) = (token, kind, tag) {
        // (An index's component takes a number as its digits.)
        return (
            format!("trustee_tag_0 = ? AND trustee_tag_1 = ? AND trustee_tag_2 = ? AND token_id = {token}"),
            vec![trustee.to_string(), kind.to_string(), stored_tag(tag).to_string()],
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
            // (Written into the text, as the kind is and for the same
            // reason; as the stored column has it, a signed number.)
            text.push_str(&format!(" AND {tag_column} = {}", stored_tag(tag)));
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
    use crate::types::{Activity, AddressRow, Token, TokenStats};
    use crate::{page_size, DEFAULT_PAGE, MAX_IDS};
    use core::ops::Bound;
    use psibase::pql::EventConnection;
    use psibase::services::http_server;
    use psibase::services::token_types::TokenName;
    use psibase::services::tokens::{
        Address, HolderState, IssuerName, Kind, Orders, Tag, Terms, TokenId,
    };
    use psibase::*;
    use psio::graphql::Connection;
    use tokens::chain::Chain;
    use tokens_core::ledger::{Addr, Ledger, LedgerRead};
    use tokens_core::view;

    /// The token service's tables, opened to read. This service has no
    /// tables of its own: every row it answers is a row of `tokens`.
    fn ledger() -> Chain {
        Chain::reader(tokens::SERVICE)
    }

    /// Whether `asker` is the issuer of a token that was created letting
    /// its issuer read every balance and transfer of it (the setting
    /// `tokens_core::token_flag::ISSUER_SEES_ALL`, 16, which is given when
    /// the token is created or never). False for a token that does not
    /// exist.
    fn sees_all(chain: &Chain, token: u32, asker: u64) -> bool {
        chain.token(token).is_some_and(|t| {
            t.issuer == asker && t.flags & tokens_core::token_flag::ISSUER_SEES_ALL != 0
        })
    }

    /// The head block's number, as of this request: what every read made
    /// while answering it sees. 0 where the chain's status row has no
    /// head block.
    fn head_block() -> u32 {
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        kv_get::<StatusRow, _>(&native, &status_key())
            .ok()
            .flatten()
            .and_then(|status| status.head)
            .map_or(0, |head| head.header.blockNum)
    }

    /// A token's public details by its number, as of this request: its
    /// record, its totals row, its icon's handle and its issuer's name of
    /// it. `None`: there is no token of that number (never created, or
    /// cancelled and its record swept).
    fn read_token(chain: &Chain, id: u32) -> Option<Token> {
        view::read_token(chain, id).map(|info| Token::new(id, &info))
    }

    /// A token's totals as of this request (`tokenStats`, `tokensStats`).
    fn read_stats(chain: &Chain, id: u32) -> Option<TokenStats> {
        let t = chain.token(id)?;
        Some(TokenStats::now(&t.stats, &chain.totals(id)))
    }

    /// The refusal of a list form that names more keys than one query takes.
    fn at_most(count: usize, what: &str) -> Answer<()> {
        if count > MAX_IDS {
            return Err(format!("at most 100 {what} per query"));
        }
        Ok(())
    }

    /// The refusal of `address` and `addresses` to an asker that is no
    /// party of the address.
    const NOT_A_PARTY: &str = "permission denied: an address is read by its trustee and its beneficiary, and by the issuer of a token created to let its issuer see all";
    /// The refusal of `holder` and `holderStates`.
    const NOT_THE_HOLDER: &str = "permission denied: what an issuer recorded for an account is told to that account and to the issuer";

    /// The root of the query schema, made once for each request.
    struct Query {
        /// WHO IS ASKING: the account of the session the request came
        /// with, taken only where the request was made to this service's
        /// own host (`tokens.<network>`) and did not come through another
        /// app's host (`serveSys` decides, once). `None` for everybody
        /// else: such a request is answered what anybody is answered (the
        /// public fields), and every field that names a `user` refuses
        /// it.
        user: Option<AccountNumber>,
    }

    /// What a field that can refuse answers: the refusal is the field's
    /// error, in these words, and the field is null.
    type Answer<T> = Result<T, String>;

    impl Query {
        /// "The user only": the field's `user` argument has to be the
        /// account that is asking (`Query::user`). Anybody else, and a
        /// request with no session, is refused with "permission denied:
        /// '<user>' must authorize your app to make this query. Send it
        /// through `tokens:plugin/authorized::graphql`."
        fn check_user_auth(&self, user: AccountNumber) -> Answer<()> {
            if self.user != Some(user) {
                return Err(format!(
                    "permission denied: '{}' must authorize your app to make this query. Send it through `tokens:plugin/authorized::graphql`.",
                    user
                ));
            }
            Ok(())
        }

        /// What is at one address of a token, for the account that is
        /// asking: the one rule of `address` and `addresses`.
        fn read_address(
            &self,
            chain: &Chain,
            token: u32,
            addr: &Addr,
        ) -> Answer<Option<AddressRow>> {
            if addr.tag != 0 && addr.kind == tokens_core::kind::NONE {
                return Err("not an address".into());
            }
            let asker = self.user.map(|user| user.value);
            // A TOKEN WHOSE READS ARE PROXIED keeps its balances where its
            // issuer says: the answer is the token service's own read,
            // made for the asker (`readAs`), which asks the issuer. The
            // row is the row as the issuer's books have it: its amount,
            // terms and orders, and whether there is one (`exists`).
            if let (Some(asker), true) = (
                asker,
                chain
                    .token(token)
                    .is_some_and(|t| t.proxies & tokens_core::proxy::READ != 0),
            ) {
                let address = tokens::Address::of(addr);
                let held =
                    tokens::Wrapper::call().readAs(token, AccountNumber::new(asker), address);
                let row = tokens_core::ledger::Row {
                    amount: held.amount.value,
                    terms: held.terms.0,
                    orders: held.orders.0,
                };
                return Ok(held.exists.then(|| AddressRow::new(token, addr, &row)));
            }
            if !asker.is_some_and(|asker| addr.has(asker) || sees_all(chain, token, asker)) {
                return Err(NOT_A_PARTY.into());
            }
            Ok(chain
                .at(token, addr)
                .map(|row| AddressRow::new(token, addr, &row)))
        }

        /// What a token's issuer recorded for an account, for the account
        /// that is asking: the one rule of `holder` and `holderStates`.
        fn read_holder(
            &self,
            chain: &Chain,
            token: u32,
            account: AccountNumber,
        ) -> Answer<HolderState> {
            let asker = self.user.map(|user| user.value);
            let issues = |asker: u64| chain.token(token).is_some_and(|t| t.issuer == asker);
            if !asker.is_some_and(|asker| asker == account.value || issues(asker)) {
                return Err(NOT_THE_HOLDER.into());
            }
            let recorded = tokens_core::Holder::to_u8(chain.holder(token, account.value));
            // (The three numbers a record has are the three states.)
            Ok(HolderState::of(recorded).unwrap_or(HolderState::None))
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
        /// - `first`: how many rows to return from the start of the list,
        ///   or from after `after`; at most 100. With neither `first` nor
        ///   `last`, the first 100.
        /// - `last`: how many rows to return from the end of the list, or
        ///   from before `before`; at most 100. Refused together with
        ///   `first`.
        /// - `before`: a cursor of this list: the page asked with `last`
        ///   ends before that row.
        /// - `after`: a cursor of this list: the page asked with `first`
        ///   starts after that row.
        ///
        /// This and `heldByMe` are the start of a live view: asked
        /// together in one query they are read at one block, which
        /// whoever runs the query knows (the node's event socket says,
        /// with the answer, and sends the events of the blocks after
        /// it). Each is in the order of its key and can be asked for in
        /// no other; a cursor is a row's key.
        ///
        /// Arguments. `user`: the account whose rows these are; it has to
        /// be the account that is asking. `tokenId`: absent, the rows of
        /// every token. `trustee`: absent, every trustee's rows; given
        /// without `tokenId` it is refused ("`trustee` needs `tokenId`").
        /// `first` with `after`, or `last` with `before`: the page (see
        /// `pages`); with neither `first` nor `last`, the first 100 rows.
        /// A cursor here is `token/trustee/kind/tag` (`7/alice/16/0`: the
        /// tag in decimal digits, 0 for none).
        ///
        /// Refusals: anybody but `user` ("permission denied: '<user>' must
        /// authorize your app to make this query. ..."); "give `first` or
        /// `last`, not both"; "not a cursor of this list".
        ///
        /// An account with no rows gets an empty page, not a refusal. A
        /// token whose reads are routed to its issuer keeps its balances
        /// in its issuer's books: this list has only the rows the token
        /// service itself stores.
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
            self.check_user_auth(user)?;
            let (after, before) = (
                cursor(&after, pages::row_from_cursor)?,
                cursor(&before, pages::row_from_cursor)?,
            );
            let within = match (tokenId.map(|id| id.0), trustee.map(|trustee| trustee.value)) {
                // From after the last key a lower account could have (an
                // account's number is never 0) to this trustee's last.
                (Some(token), Some(trustee)) => (
                    Bound::Excluded((token, trustee.saturating_sub(1), u8::MAX, u64::MAX)),
                    Bound::Included((token, trustee, u8::MAX, u64::MAX)),
                ),
                (Some(token), None) => (
                    Bound::Included((token, 0, 0, 0)),
                    Bound::Included((token, u64::MAX, u8::MAX, u64::MAX)),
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
        ///
        /// - `first`: how many rows to return from the start of the list,
        ///   or from after `after`; at most 100. With neither `first` nor
        ///   `last`, the first 100.
        /// - `last`: how many rows to return from the end of the list, or
        ///   from before `before`; at most 100. Refused together with
        ///   `first`.
        /// - `before`: a cursor of this list: the page asked with `last`
        ///   ends before that row.
        /// - `after`: a cursor of this list: the page asked with `first`
        ///   starts after that row.
        ///
        /// The account's own balances are not in it (their trustee and
        /// beneficiary are the same account): they are in `mine`.
        ///
        /// Arguments. `user`: the trustee; it has to be the account that
        /// is asking. `tokenId`: absent, the rows of every token. `first`
        /// with `after`, or `last` with `before`: the page; with neither
        /// `first` nor `last`, the first 100 rows. A cursor here is
        /// `token/beneficiary/kind/tag`.
        ///
        /// Refusals: as `mine` (anybody but `user`; both `first` and
        /// `last`; a cursor that is not a key of the list).
        fn heldByMe(
            &self,
            user: AccountNumber,
            tokenId: Option<TokenId>,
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
            let within = match tokenId.map(|id| id.0) {
                Some(token) => (
                    Bound::Included((token, 0, 0, 0)),
                    Bound::Included((token, u64::MAX, u8::MAX, u64::MAX)),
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
        /// `beneficiary` under a kind and a tag (0 for none); an account's
        /// own balance is the address with the account as both, kind 0
        /// and tag 0. Nothing if there is no
        /// row. For its trustee and its beneficiary; and for the issuer
        /// of a token that was created letting its issuer see all, and
        /// of no other. As the service's own `getEscrow`; anybody else
        /// is refused. One read by key.
        ///
        /// - `tokenId`: the number of the token the address is read in.
        /// - `trustee`: the account that holds the funds.
        /// - `beneficiary`: the account the funds are held for; the same
        ///   account as `trustee` for an own balance.
        /// - `kind`: the address type: 0 none, 1 a transfer that waits, 2
        ///   unissued, 3 retired; from 16 up, the trustee's own.
        /// - `tag`: the tag of the address, a 64-bit number (`Tag`); 0 for
        ///   none.
        ///
        /// Arguments, all required: `tokenId`; `trustee` and
        /// `beneficiary`, the two accounts of the address; `kind` (0
        /// none, 1 a transfer that waits, 2 unissued, 3 retired, from 16
        /// up the trustee's own); `tag`, 0 for none. The unissued and
        /// the retired address (the issuer as both accounts, no tag) are
        /// answered with the token's own numbers: what may still be
        /// issued, and what was destroyed.
        ///
        /// The answer is null where nothing is stored at the address;
        /// that is not a refusal, and not the same as a row kept at
        /// amount 0.
        ///
        /// Refusals: "not an address" (a tag with kind 0); and, for
        /// anybody who is not the trustee,
        /// the beneficiary or the issuer that sees all (a request with
        /// no session among them), "permission denied: an address is
        /// read by its trustee and its beneficiary, and by the issuer of
        /// a token created to let its issuer see all".
        ///
        /// A token that routes reads to its issuer's service (`proxies`
        /// bit 8) is answered by the token service's `readAs`, made for
        /// the account that is asking: the issuer's service answers, or
        /// lets the built-in rule answer. A refusal there is in the words
        /// of the service that refused (the built-in rule's are "not
        /// authorized"), not in the words above.
        fn address(
            &self,
            tokenId: TokenId,
            trustee: AccountNumber,
            beneficiary: AccountNumber,
            kind: Kind,
            tag: Tag,
        ) -> Answer<Option<AddressRow>> {
            let addr = Addr::tagged(trustee.value, beneficiary.value, kind.0, tag.0);
            self.read_address(&ledger(), tokenId.0, &addr)
        }

        /// WHAT IS AT UP TO 100 ADDRESSES OF ONE TOKEN, in the order
        /// asked: `address` for each of `keys`, null where nothing is
        /// stored at it. One read by key for each. (Addresses of several
        /// tokens: this field once for each token, under aliases.)
        ///
        /// Arguments. `tokenId`: the token. `keys`: the addresses, each
        /// an `Address` (`{trustee, beneficiary, kind, tag}`: in a query
        /// written as text that object, `{trustee: "exchange",
        /// beneficiary: "alice", kind: 16, tag: 0}`; in one sent as pql
        /// its 25 bytes). An address given twice is answered twice; an
        /// empty list with an empty list.
        ///
        /// THE SAME RULE AS `address`, FOR EVERY ENTRY: each is read for
        /// the account that is asking, and one entry that account may
        /// not read (it is neither party of it, nor the issuer that sees
        /// all), or that is no address (a tag with kind 0), REFUSES THE
        /// WHOLE FIELD, in `address`'s words. An entry is never answered
        /// null because it may not be read: null says only that nothing
        /// is stored there.
        ///
        /// Refusals: "at most 100 addresses per query"; "not an address";
        /// "permission denied: an address is read by its trustee and its
        /// beneficiary, and by the issuer of a token created to let its
        /// issuer see all". (For a token that routes reads to its issuer
        /// each entry is one call to the token service's `readAs`, and a
        /// refusal is in the words of the service that refused.)
        fn addresses(
            &self,
            tokenId: TokenId,
            keys: Vec<Address>,
        ) -> Answer<Vec<Option<AddressRow>>> {
            at_most(keys.len(), "addresses")?;
            let chain = ledger();
            keys.iter()
                .map(|key| {
                    let addr = Addr::tagged(
                        key.trustee.value,
                        key.beneficiary.value,
                        key.kind.0,
                        key.tag.0,
                    );
                    self.read_address(&chain, tokenId.0, &addr)
                })
                .collect()
        }

        /// What `account` offers, as a trustee, for a kind of escrow in
        /// a token: the terms (`Terms`) an escrow of
        /// that kind opens with when somebody deposits with it, or
        /// nothing if it takes none of that kind. Public, as the
        /// service's own `getOffer`: an offer is made to everybody. One
        /// read by key.
        ///
        /// - `tokenId`: the number of the token the offer is in.
        /// - `account`: the trustee that offers.
        /// - `kind`: the kind of escrow asked about (0, or 16 to 255).
        ///
        /// Arguments: `tokenId`; `account`, the trustee that offers;
        /// `kind`, the kind of escrow asked about. The answer is the
        /// offer's terms as a number (bits: 1 the trustee may withdraw, 2
        /// the beneficiary may withdraw, 4 somebody other than the two
        /// may deposit, 32 the row stays when it is empty, 64 funds
        /// leave only as the whole amount); null where the account
        /// offers nothing for that kind in that token. Never refused.
        fn offer(&self, tokenId: TokenId, account: AccountNumber, kind: Kind) -> Option<Terms> {
            ledger().offer(account.value, tokenId.0, kind.0).map(Terms)
        }

        /// A token's public details, by its number: what kind of token it
        /// is, who issues it, how much of it there is and how it is
        /// called (the members of `Token`). Public: answered to anybody,
        /// signed in or not. Null where there is no token of that number
        /// (never created, or cancelled and its record swept); a token
        /// that is cancelled and not yet swept is still answered, with
        /// `cancelled` not null (a time: from when anyone may sweep it).
        ///
        /// - `tokenId`: the number of the token asked about.
        fn token(&self, tokenId: TokenId) -> Option<Token> {
            read_token(&ledger(), tokenId.0)
        }

        /// The public details of up to 100 tokens, in the order asked;
        /// null where there is no such token.
        ///
        /// - `ids`: the numbers of the tokens asked about, at most 100; the
        ///   answer has one entry for each, in this order.
        ///
        /// Public. The answer has one entry for each number in `ids`, in
        /// the same order (a number given twice is answered twice). More
        /// than 100 numbers is refused: "at most 100 tokens per query".
        /// An empty list is answered with an empty list.
        fn tokens(&self, ids: Vec<TokenId>) -> Answer<Vec<Option<Token>>> {
            at_most(ids.len(), "tokens")?;
            let chain = ledger();
            Ok(ids.into_iter().map(|id| read_token(&chain, id.0)).collect())
        }

        /// A TOKEN'S PUBLIC TOTALS, as of now: transfers and their
        /// volume, custody moves and theirs, the accounts holding some,
        /// what was issued and retired. Public. One read of the
        /// token's record and one of its totals.
        ///
        /// - `tokenId`: the number of the token whose totals are asked.
        ///
        /// These are totals since the token was created, not of a day;
        /// `day` is the day of the last movement that was counted (0
        /// before the first). Amounts are in the token's smallest unit.
        /// Null where there is no token of that
        /// number.
        // (What counts as a transfer and what as a custody move is
        // decided in `tokens_core::stats::counted`.)
        fn tokenStats(&self, tokenId: TokenId) -> Option<TokenStats> {
            read_stats(&ledger(), tokenId.0)
        }

        /// The public totals of up to 100 tokens (`tokenStats` for each),
        /// in the order asked; null where there is no such token.
        /// Public. More than 100 numbers is refused: "at most 100 tokens
        /// per query". An empty list is answered with an empty list.
        ///
        /// - `ids`: the numbers of the tokens whose totals are asked, at
        ///   most 100; the answer has one entry for each, in this order.
        fn tokensStats(&self, ids: Vec<TokenId>) -> Answer<Vec<Option<TokenStats>>> {
            at_most(ids.len(), "tokens")?;
            let chain = ledger();
            Ok(ids.into_iter().map(|id| read_stats(&chain, id.0)).collect())
        }

        /// A TOKEN'S LAST DAYS: its totals at the close of each of the
        /// last days on which it moved (the stored `dayclosed` events),
        /// oldest first, at most 100. Cumulative: a day's own figures
        /// are the difference between two consecutive points; the
        /// totals of the day that is not closed yet are `tokenStats`.
        /// Public.
        ///
        /// - `tokenId`: the number of the token whose days are asked.
        ///
        /// `last`: how many of the newest closed days to return; absent,
        /// 100; a number below 1 is taken as 1 and one above 100 as 100.
        /// There is no cursor: the list cannot be read further back than
        /// its newest 100 points. A day on which the token did not move
        /// has no point. The list is empty (not null) for a token none
        /// of whose days is closed yet, and for a token that does not
        /// exist. Each point's `day` is the day it is the close of.
        // (A series by week or month, kept for good, is a later step with
        // an indexer of its own: gofractally/psibase#2470.)
        fn tokenDays(&self, tokenId: TokenId, last: Option<i32>) -> Vec<crate::types::TokenDay> {
            let tokenId = tokenId.0;
            let limit = last.unwrap_or(MAX_IDS as i32).clamp(1, MAX_IDS as i32);
            // (Numbers only are written into the text: nothing a caller typed.)
            let query = format!("SELECT * FROM \"history.tokens.dayclosed\" WHERE token_id = {tokenId} ORDER BY day DESC LIMIT {limit}");
            let json = psibase::services::r_events::Wrapper::call().sqlQuery(query, Vec::new());
            crate::types::days_from_rows(&String::from_utf8(json).unwrap_or_default())
        }

        /// The token an issuer gave this name to (`setName`), if there
        /// is one. Public. One read by key.
        ///
        /// - `issuer`: the account that issues the token.
        /// - `name`: the name the issuer gave the token ("usd-savings").
        ///
        /// `name` is the name alone ("usd-savings"), not the token's
        /// label: a text of at most 18 characters `a`-`z`, `0`-`9` and
        /// `-`, a letter first; any other text is not a `TokenName` and
        /// the query is refused. Null where the issuer has no token of
        /// that name.
        fn tokenByName(&self, issuer: AccountNumber, name: TokenName) -> Option<Token> {
            let chain = ledger();
            let named = tokens_core::name::TokenName::from_number(name.value)?;
            let id = chain.named(issuer.value, &named)?;
            read_token(&chain, id)
        }

        /// The tokens up to 100 issuers gave these names to
        /// (`tokenByName` for each), in the order asked; null where the
        /// issuer has no token of that name. Public. One read by key for
        /// each, and one of the token it names.
        ///
        /// `names`: each an `IssuerName` (`{issuer, name}`: in a query
        /// written as text that object, `{issuer: "mybank", name:
        /// "usd-savings"}`; in one sent as pql its 16 bytes). More than
        /// 100 is refused: "at most 100 names per query". An empty list
        /// is answered with an empty list.
        fn tokensByName(&self, names: Vec<IssuerName>) -> Answer<Vec<Option<Token>>> {
            at_most(names.len(), "names")?;
            let chain = ledger();
            Ok(names
                .into_iter()
                .map(|key| {
                    let named = tokens_core::name::TokenName::from_number(key.name.value)?;
                    read_token(&chain, chain.named(key.issuer.value, &named)?)
                })
                .collect())
        }

        /// The tokens `user` issues: those it created (a token's issuer
        /// never changes). A connection, by the token's number; a cursor
        /// is that number. The user only. Read from a list by issuer
        /// that is written when a token is created: nothing is searched.
        ///
        /// - `first`: how many rows to return from the start of the list,
        ///   or from after `after`; at most 100. With neither `first` nor
        ///   `last`, the first 100.
        /// - `last`: how many rows to return from the end of the list, or
        ///   from before `before`; at most 100. Refused together with
        ///   `first`.
        /// - `before`: a cursor of this list: the page asked with `last`
        ///   ends before that row.
        /// - `after`: a cursor of this list: the page asked with `first`
        ///   starts after that row.
        ///
        /// Arguments. `user`: the issuer; it has to be the account that
        /// is asking. `first` with `after`, or `last` with `before`: the
        /// page; with neither `first` nor `last`, the first 100. A
        /// cursor is the token's number in decimal digits ("7").
        ///
        /// Each node is the token's public details as of now. A token
        /// whose record is gone (cancelled and swept) is left out of the
        /// page. An account that issues nothing gets an empty page.
        ///
        /// Refusals: anybody but `user` ("permission denied: '<user>' must
        /// authorize your app to make this query. ..."); "give `first` or
        /// `last`, not both"; "not a cursor of this list".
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
        /// advance of its accepting the token (`HolderState`: `none`,
        /// `approved`, `rejected`). For the account itself and the
        /// token's issuer (who recorded it); anybody else is refused.
        ///
        /// - `tokenId`: the number of the token the record is for.
        /// - `account`: the account the issuer's record is about.
        ///
        /// This is the issuer's record made with `allowHolder`
        /// (`approved`) and `denyHolder` (`rejected`) and removed with
        /// `forgetHolder`. Of the service's rules only `accept` is
        /// decided by it (those three and `sweep` read it to know what
        /// to change).
        /// It does not say whether the account holds the token, nor
        /// whether it has accepted it (that is its balance row: `mine`,
        /// `address`): `none` is also the answer for a token
        /// that takes no such record, and for one that does not exist
        /// when the account itself asks.
        ///
        /// Refused, for anybody but `account` and the token's issuer (a
        /// request with no session among them): "permission denied: what
        /// an issuer recorded for an account is told to that account and
        /// to the issuer".
        fn holder(&self, tokenId: TokenId, account: AccountNumber) -> Answer<HolderState> {
            self.read_holder(&ledger(), tokenId.0, account)
        }

        /// What the issuer of a token has recorded for up to 100
        /// accounts (`holder` for each), in the order asked. Every entry
        /// has an answer (`none` where nothing is recorded): there is no
        /// null here.
        ///
        /// THE SAME RULE AS `holder`, FOR EVERY ENTRY: the token's issuer
        /// may ask about any account; anybody else only about itself, so
        /// a list that names another account refuses the whole field
        /// ("permission denied: what an issuer recorded for an account is
        /// told to that account and to the issuer"). More than 100
        /// accounts: "at most 100 accounts per query".
        ///
        /// - `tokenId`: the number of the token the records are for.
        /// - `accounts`: the accounts asked about, at most 100; the answer
        ///   has one entry for each, in this order.
        fn holderStates(
            &self,
            tokenId: TokenId,
            accounts: Vec<AccountNumber>,
        ) -> Answer<Vec<HolderState>> {
            at_most(accounts.len(), "accounts")?;
            let chain = ledger();
            accounts
                .into_iter()
                .map(|account| self.read_holder(&chain, tokenId.0, account))
                .collect()
        }

        /// THE HOLDERS OF A TOKEN, FOR ITS ISSUER, where the token was
        /// created letting its issuer see all: the own balances of the
        /// accounts that accepted it, by account; a cursor is an account.
        /// `user` is the issuer. For any other token, and for anybody
        /// else, it is refused: a token's holders are nobody's to list
        /// unless the token said so when it was created.
        ///
        /// - `tokenId`: the number of the token whose holders are listed;
        ///   `user` must be its issuer.
        /// - `first`: how many rows to return, from the start of the list
        ///   or from after `after`; at most 100, and 100 where absent.
        /// - `after`: a cursor, an account's name: the page starts after
        ///   that account.
        ///
        /// Each node is the row of one account's own balance (trustee
        /// and beneficiary that account, kind 0, no tag), with its
        /// amount, which may be 0: an account that accepted the token
        /// stays in the list when its balance is empty. What others hold
        /// for an account is not in this list. The list is read from a
        /// display index (`AcceptedTable`) written when an account
        /// accepts a token whose issuer sees all.
        ///
        /// Arguments. `user`: the token's issuer; it has to be the
        /// account that is asking. `first` and `after` only: the list is
        /// read forward, 100 a page at most (and with no `first`).
        /// `after` is an account's name.
        ///
        /// Refusals: anybody but `user` ("permission denied: '<user>' must
        /// authorize your app to make this query. ..."); a `user` that is
        /// not the issuer, or a token not created to let its issuer see
        /// all, or no such token ("permission denied: a token's holders
        /// and its whole history are read by its issuer, and only where
        /// the token was created to let its issuer see all"); "not a
        /// cursor of this list".
        fn holders(
            &self,
            user: AccountNumber,
            tokenId: TokenId,
            first: Option<i32>,
            after: Option<String>,
        ) -> Answer<Connection<AddressRow>> {
            self.check_user_auth(user)?;
            let tokenId = tokenId.0;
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
        ///
        /// - `user`: the token's issuer; it has to be the account that is
        ///   asking.
        /// - `tokenId`: the number of the token whose history is asked.
        /// - `first`: how many events to return, oldest first, from after
        ///   `after`; at most 100. Refused together with `last`.
        /// - `last`: how many of the newest events to return, from before
        ///   `before`; at most 100. With neither `first` nor `last`, the
        ///   newest 50.
        /// - `before`: a cursor (an event's row number in the stored
        ///   history, in decimal digits): the page asked with `last` ends
        ///   before that event.
        /// - `after`: a cursor (an event's row number in the stored
        ///   history, in decimal digits): the page asked with `first`
        ///   starts after that event.
        ///
        /// Each node is one stored `transferred` event with the block it
        /// was in (`Activity`), in the order the events happened. Paging
        /// is that of `history`: `first` (oldest first) with `after`, or
        /// `last` (newest) with `before`; with neither, the newest 50; at
        /// most 100 a page; a cursor is the event's row number in the
        /// stored history, in decimal digits.
        ///
        /// Refusals: anybody but `user` ("permission denied: '<user>' must
        /// authorize your app to make this query. ..."); a `user` that is
        /// not the issuer, a token not created to let its issuer see all,
        /// or no such token ("permission denied: a token's holders and
        /// its whole history are read by its issuer, and only where the
        /// token was created to let its issuer see all"); "give `first`
        /// or `last`, not both".
        fn tokenHistory(
            &self,
            user: AccountNumber,
            tokenId: TokenId,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Answer<EventConnection<Activity>> {
            self.check_user_auth(user)?;
            let tokenId = tokenId.0;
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

        /// The block this answer was read at: the head block. `history`
        /// is complete up to it and no further. A block's history can be
        /// read once the block is the head, and the event that tells a
        /// page of a movement is sent before that, while its block is
        /// still being built. So a page that was told of a movement in
        /// block N asks for this beside `history`, and asks again while
        /// it is below N.
        ///
        /// Public; no arguments. 0 where the chain has no head block yet.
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
        /// - `user`: the account whose history this is; it has to be the
        ///   account that is asking.
        /// - `tokenId`: absent, the events of every token. Required where
        ///   an address is named.
        /// - `withoutTrustee`: with `withoutKind`, leaves out what this
        ///   trustee did by itself with what it holds for `user` under that
        ///   kind. Not looked at where an address is named.
        /// - `withoutKind`: the kind of the address `withoutTrustee` holds
        ///   for `user`. It does something only together with
        ///   `withoutTrustee`.
        /// - `trustee`: names one address: the account that holds the
        ///   funds. Absent where an address is named, `user`.
        /// - `beneficiary`: names one address: the account the funds are
        ///   held for. Absent where an address is named, `user`.
        /// - `kind`: names one address: its type. Absent where an address
        ///   is named, 0.
        /// - `tag`: names one address: its tag, a 64-bit number (`Tag`).
        ///   Absent where an address is named, 0 (no tag).
        /// - `first`: how many events to return, oldest first, from after
        ///   `after`; at most 100. Refused together with `last`.
        /// - `last`: how many of the newest events to return, from before
        ///   `before`; at most 100. With neither `first` nor `last`, the
        ///   newest 50.
        /// - `before`: a cursor (an event's row number in the stored
        ///   history, in decimal digits): the page asked with `last` ends
        ///   before that event.
        /// - `after`: a cursor (an event's row number in the stored
        ///   history, in decimal digits): the page asked with `first`
        ///   starts after that event.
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
        /// and the tag `tag` (absent or 0: no tag). `user` is one of
        /// the two accounts and need not be named again: for what an app
        /// holds for the user, `trustee` and `kind`; for the user's own
        /// balance, `kind: 0`; for an account the user named, `kind` and
        /// `tag`; and a trustee asks with itself as `user` and the
        /// `beneficiary`. It is read from an index of addresses, never by
        /// going through the account's other movements; while that index
        /// is being built the answer is a refusal that says so.
        ///
        /// WHAT AN EDGE IS. One stored `transferred` event (`Activity`:
        /// the two addresses, the amount in the token's smallest unit,
        /// the transfer's flags, its memo and data, the account whose
        /// act it was) with the block it was in. An event "names the
        /// account" when the account is the trustee or the beneficiary
        /// of the address the funds left or of the address they are at.
        ///
        /// PAGING. `first` gives the oldest events first, after the
        /// cursor `after`; `last` gives the newest, before the cursor
        /// `before`; either way the edges of a page are oldest first. A
        /// cursor is the event's row number in the stored history, in
        /// decimal digits; one that is not a number is not refused: it
        /// is left out, as if it had not been given. A page size above
        /// 100 is taken as 100 and one below 0 as 0. `hasPreviousPage` is
        /// told only for a page asked with `last` (or with neither), and
        /// `hasNextPage` only for one asked with `first`; the other is
        /// false whatever the list holds.
        ///
        /// `withoutTrustee` and `withoutKind` do something only when
        /// both are given, and only for the whole history: with an
        /// address named they are not looked at.
        ///
        /// Refusals: anybody but `user` ("permission denied: '<user>' must
        /// authorize your app to make this query. ..."); "give `first` or
        /// `last`, not both"; an address `user` is no party of
        /// ("permission denied: an account's activity is told to its
        /// trustee and to its beneficiary; `user` has to be one of the
        /// two"); an address with no
        /// token ("an account's activity is of one token: give
        /// `tokenId`"). The reader of the stored history stops a query
        /// that would go through more than 5,000 stored rows: the query
        /// is then refused in that reader's words, not in these.
        fn history(
            &self,
            user: AccountNumber,
            tokenId: Option<TokenId>,
            withoutTrustee: Option<AccountNumber>,
            withoutKind: Option<Kind>,
            trustee: Option<AccountNumber>,
            beneficiary: Option<AccountNumber>,
            kind: Option<Kind>,
            tag: Option<Tag>,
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

            if let Some((trustee, beneficiary, kind, tag)) = crate::one_address(
                user,
                trustee,
                beneficiary,
                kind.map(|v| v.0),
                tag.map(|v| v.0),
            )? {
                let Some(TokenId(token)) = tokenId else {
                    return Err("an account's activity is of one token: give `tokenId`".into());
                };
                return EventQuery::new("history.tokens.transferred")
                    .condition_with_params(
                        format!("{} AND token_id = {token}", crate::ONE_ADDRESS),
                        vec![
                            trustee.to_string(),
                            beneficiary.to_string(),
                            kind.to_string(),
                            crate::stored_tag(tag).to_string(),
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
            if let Some(TokenId(token)) = tokenId {
                condition.push_str(&format!(" AND token_id = {token}"));
            }
            if let (Some(trustee), Some(kind)) = (withoutTrustee, withoutKind) {
                condition.push_str(&crate::not_held_use(kind.0));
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
    ///
    /// A `trustee` that is itself a sub-account is refused whoever asks.
    /// The refusal aborts the action with `NOT_THE_TRUSTEE`.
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
    ///
    /// Arguments. `trustee`: the account whose list is read. `after`:
    /// nothing for the start of the list, or the key of the last row of
    /// the page before (its token, beneficiary, kind and tag); the page
    /// starts with the row after it, and the key need not be a row that
    /// still exists. `limit`: the most rows wanted; above 100 it is 100,
    /// and 0 gives no rows.
    ///
    /// The answer: `rows`, in the list's order, each with its amount in
    /// the token's smallest unit, its terms and its orders; and `more`,
    /// true where the list has rows after these.
    ///
    /// It reads a display index that only a query may read, so it is
    /// called while a query is served (a trustee's query service
    /// answering a request), not from a transaction. Refusals abort the
    /// action: `NOT_THE_TRUSTEE`.
    #[action]
    fn heldBy(
        trustee: AccountNumber,
        after: Option<crate::HeldKey>,
        limit: u32,
    ) -> crate::HeldPage {
        asks_as(trustee);
        let limit = (limit as usize).min(MAX_IDS);
        let slice = match after {
            Some(key) => tokens_core::ledger::Slice::after(
                (key.token_id, key.beneficiary.value, key.kind.0, key.tag.0),
                limit,
            ),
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
                    kind: Kind(kind),
                    tag: Tag(tag),
                    amount: row.amount,
                    terms: Terms(row.terms),
                    orders: Orders(row.orders),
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
    ///
    /// IN THOSE ROWS `from_tag` AND `to_tag` ARE SIGNED: the tag's 64
    /// bits as an `i64` (a bare number, or its digits in quotes beyond
    /// 2^53), as the stored event has them. A reader takes the tag back
    /// with `as u64` (`r_tokens::tag_of_stored`).
    ///
    /// The columns: `a` and `b` are the trustee and the beneficiary of
    /// the address the funds left, `c` and `d` of the address they are
    /// at now; the kinds and tags are those two addresses'; `amount` is
    /// in the token's smallest unit; `by` is the account whose act it
    /// was. (`psibase::EventQuery` reads the row number of such a row
    /// under the key `rowid`.)
    ///
    /// Arguments. `trustee`: the account whose events are asked: those
    /// in which it is the trustee of the address the funds left or of
    /// the address they went to. `token_id`, `kind`, `tag`: each absent for "any"; a
    /// kind and a tag are of the side on which `trustee` is the
    /// trustee. A `tag` of 0 matches a side with no tag. `after`: a
    /// row number; the page
    /// has only rows with a greater one. `limit`: above 100 it is 100.
    /// There is no "more" in the answer: a page shorter than `limit` is
    /// the last.
    ///
    /// Like `heldBy` it is called while a query is served, not from a
    /// transaction. Refusals abort the action: `NOT_THE_TRUSTEE`.
    #[action]
    fn eventsOf(
        trustee: AccountNumber,
        token_id: Option<u32>,
        kind: Option<psibase::services::tokens::Kind>,
        tag: Option<psibase::services::tokens::Tag>,
        after: u64,
        limit: u32,
    ) -> String {
        let kind = kind.map(|kind| kind.0);
        asks_as(trustee);
        let limit = (limit as usize).min(MAX_IDS);
        let (condition, params) =
            crate::events_of(&trustee.to_string(), token_id, kind, tag.map(|tag| tag.0));
        let query = format!(
            "SELECT ROWID, * FROM \"history.tokens.transferred\" WHERE {condition} AND ROWID > {after} ORDER BY ROWID ASC LIMIT {limit}"
        );
        let json = psibase::services::r_events::Wrapper::call()
            .sqlQuery(query, params.into_iter().map(Into::into).collect());
        String::from_utf8(json).unwrap_or_default()
    }

    /// THE HTTP REQUESTS THIS SERVICE ANSWERS, for the host
    /// `tokens.<network>`. Called by `http-server` and by nobody else
    /// ("permission denied: only 'http-server' may call serveSys").
    ///
    /// - `POST /pql`: a compiled query (pql: a GraphQL query in binary
    ///   form, which a client compiles from query text against the
    ///   published schema); the answer is PSSZ bytes (`psibase::serve_pql`).
    /// - `GET /pql-schema`: the schema those queries are compiled
    ///   against, as bytes.
    /// - Any other path: a file of the folder `site` of this app's files
    ///   (the wallet's pages), or no answer.
    ///
    /// There is no `/graphql` here: no query text is parsed by this
    /// service.
    ///
    /// `user` is the account of the request's session, as `http-server`
    /// gives it. It is kept as the asker only where the request's host
    /// is `tokens.<root host>` and the request did not come through
    /// another app's host (`VIA_HEADER`); otherwise the request is
    /// answered as one with no session. `socket` is not used.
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
        let tag = 0xf000_0000_0000_0007_u64;
        // Nothing named: the whole history, no address.
        assert_eq!(one_address(alice, None, None, None, None), Ok(None));
        // Her own balance, an account she named, and what an app holds for her.
        assert_eq!(
            one_address(alice, None, None, Some(0), None),
            Ok(Some((alice, alice, 0, 0)))
        );
        assert_eq!(
            one_address(alice, None, None, Some(16), Some(tag)),
            Ok(Some((alice, alice, 16, tag)))
        );
        assert_eq!(
            one_address(alice, Some(exchange), None, Some(16), None),
            Ok(Some((exchange, alice, 16, 0)))
        );
        // A trustee asks about what it holds for one beneficiary.
        assert_eq!(
            one_address(exchange, None, Some(alice), Some(16), None),
            Ok(Some((exchange, alice, 16, 0)))
        );
        // Not about an address the asker is no party to.
        assert!(
            one_address(bob, Some(exchange), Some(alice), Some(16), None)
                .unwrap_err()
                .starts_with("permission denied")
        );
        // A tag of 0 is no tag, as none named is.
        assert_eq!(
            one_address(alice, None, None, Some(16), Some(0)),
            one_address(alice, None, None, Some(16), None)
        );
        assert_eq!(ONE_ADDRESS.matches('?').count(), 4);
    }

    #[test]
    fn a_tag_is_sought_in_the_stored_history_as_the_signed_number_of_its_bits() {
        // Half of all tags are above what a signed number holds.
        let tag = 0xf000_0000_0000_0007_u64;
        assert_eq!(stored_tag(tag), -1152921504606846969);
        assert_eq!(tag_of_stored(stored_tag(tag)), tag);
        assert_eq!(tag_of_stored(stored_tag(u64::MAX)), u64::MAX);
        assert_eq!(stored_tag(7), 7);
        // One ticket: from the index, the tag a parameter, its digits.
        let (condition, params) = events_of("escrow", Some(3), Some(16), Some(tag));
        assert!(condition.starts_with("trustee_tag_0 = ?"), "{condition}");
        assert_eq!(params, ["escrow", "16", "-1152921504606846969"]);
        // Without a token: filtered, the tag written into the text as a
        // number on each side (a parameter would be text, equal to none).
        let (condition, params) = events_of("escrow", None, Some(16), Some(tag));
        assert_eq!(params, ["escrow", "escrow", "escrow"]);
        assert!(
            condition.contains("from_tag = -1152921504606846969")
                && condition.contains("to_tag = -1152921504606846969"),
            "{condition}"
        );
        // A tag of 0 is asked for like any other: the side with no tag.
        let (condition, _) = events_of("escrow", None, None, Some(0));
        assert!(condition.contains("from_tag = 0") && condition.contains("to_tag = 0"));
    }

    #[test]
    fn page_sizes_are_bounded() {
        assert_eq!(page_size(None), None);
        assert_eq!(page_size(Some(10)), Some(10));
        assert_eq!(page_size(Some(100_000)), Some(100));
        assert_eq!(page_size(Some(-1)), Some(0));
    }
}

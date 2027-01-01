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
/// The most tokens, issuers or trustees one query of the display data
/// takes (`tokensDisplay`, `marks`, `kindNames`).
pub const MAX_DISPLAY: usize = 64;
/// The page of history returned when neither `first` nor `last` is given.
pub const DEFAULT_PAGE: i32 = 50;
/// THE MOST INDEX ENTRIES ONE CALL OF `transfersIn` READS while it leaves
/// out a party's entries that are no transfers: a page may then be
/// short, with more to follow from its `last`. A page of `history` or
/// `tokenHistory` costs exactly its rows: they take no filter.
pub const SCAN_BUDGET: usize = 512;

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

/// The refusal of `transfer` and `transfers` to an asker that is no party
/// of the transfer.
pub const NOT_ITS_TRANSFER: &str = "permission denied: a transfer is read by the accounts of its two addresses, and by the issuer of a token created to let its issuer see all";

/// The refusal of `tokenHistory` for a token whose issuer has not turned
/// its history on.
pub const NO_HISTORY: &str = tokens_core::log::NO_HISTORY;

/// The refusal of an issuer's question about what is not its own.
pub const NOT_SEEN: &str = "permission denied: a token's holders and its whole history are read by its issuer, and only where the token was created to let its issuer see all";

/// A page size as asked for, held to what one query may return.
pub fn page_size(asked: Option<i32>) -> Option<i32> {
    asked.map(|n| n.clamp(0, MAX_IDS as i32))
}

/// The account `transact` answered when it was asked which service bills
/// (`getBillingService`), as the field `billingService` says it: the null
/// account is `transact`'s one way of saying that none is named, and is
/// answered as nothing; any other account is answered as it is.
pub fn named(told: psibase::AccountNumber) -> Option<psibase::AccountNumber> {
    (told.value != 0).then_some(told)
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
    /// the two may deposit, 8 the trustee links the row's transfers by
    /// counterparty, 32 the row stays when it is empty, 64 funds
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

/// The refusal of `heldBy` to anybody but the trustee and its own
/// sub-accounts.
pub const NOT_THE_TRUSTEE: &str =
    "permission denied: what a trustee holds, and its transfers, are read by the trustee and its own sub-accounts";

/// The refusal of `transfersOf` and `transfersIn` to anybody but the
/// party and its own sub-accounts.
pub const NOT_THE_PARTY: &str =
    "permission denied: a party's transfers are read by the party and its own sub-accounts";

/// ONE TRANSFER, as `transfersOf` and `transfersIn` answer it to a
/// party's own services: its log entry, with its number.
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
pub struct TransferRecord {
    /// The transfer's number: its id and its place in history. Its high
    /// 32 bits are the time of its block in seconds (`Seq::seconds`).
    pub seq: psibase::services::tokens::Seq,
    /// The token that moved.
    pub token_id: u32,
    /// The address the funds left.
    pub from: psibase::services::tokens::Address,
    /// The address the funds are at after the movement (the temporary
    /// escrow, where the transfer waits).
    pub to: psibase::services::tokens::Address,
    /// What moved, in the token's smallest unit.
    pub amount: u64,
    /// The transfer's flags (128: the issuer's own account of a movement
    /// in books it keeps).
    pub flags: psibase::services::tokens::TransferFlags,
    /// The account whose act it was.
    pub by: psibase::AccountNumber,
    /// The transfer's memo; at most 80 bytes.
    pub memo: String,
    /// The pjson the transfer carried; at most 256 bytes.
    pub data: Vec<u8>,
}

impl TransferRecord {
    /// The record of a log entry that is a transfer.
    pub fn of(seq: u64, entry: &tokens_core::log::Entry) -> Option<TransferRecord> {
        let tokens_core::log::Entry::Transfer {
            token,
            from,
            to,
            amount,
            flags,
            by,
            memo,
            data,
            ..
        } = entry
        else {
            return None;
        };
        Some(TransferRecord {
            seq: psibase::services::tokens::Seq(seq),
            token_id: *token,
            from: tokens::Address::of(from).into(),
            to: tokens::Address::of(to).into(),
            amount: *amount,
            flags: psibase::services::tokens::TransferFlags(*flags),
            by: psibase::AccountNumber::new(*by),
            memo: memo.clone(),
            data: data.clone(),
        })
    }
}

/// THE CHAIN OF TWO ACCOUNTS, WALKED NEWEST FIRST from its head: the
/// transfers on it whose numbers are below `before` (and of `token`,
/// where one is given), at most `limit`. One point read for each record
/// walked, at most [`SCAN_BUDGET`] of them; the walk ends at the first of
/// the chain (`prev` 0) and at the first record that is no longer there
/// (entries expire oldest first: what is older is gone too).
pub fn walk(
    reader: &tokens::history::Reader,
    party: u64,
    counterparty: u64,
    token: Option<u32>,
    before: Option<u64>,
    limit: usize,
) -> TransferPage {
    let pair = tokens_core::log::pair(party, counterparty);
    let mut page = TransferPage {
        transfers: Vec::new(),
        last: psibase::services::tokens::Seq::NONE,
        more: false,
    };
    let mut next = reader.head(party, counterparty).unwrap_or(0);
    let mut walked = 0;
    while next != 0 {
        if page.transfers.len() >= limit || walked >= SCAN_BUDGET {
            // (There is a record before the last one walked.)
            page.more = true;
            break;
        }
        let seq = next;
        let Some(entry) = reader.entry(seq) else {
            break;
        };
        walked += 1;
        page.last = psibase::services::tokens::Seq(seq);
        next = tokens_core::log::links(&entry)
            .iter()
            .find(|link| (link.a, link.b) == pair)
            .map_or(0, |link| link.prev);
        let wanted = before.is_none_or(|before| seq < before)
            && token.is_none_or(|token| entry.token() == token);
        if let Some(record) = TransferRecord::of(seq, &entry).filter(|_| wanted) {
            page.transfers.push(record);
        }
    }
    page
}

/// A page of `transfersIn`.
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
pub struct TransferPage {
    /// The party's transfers before `before`, newest first, at most
    /// `limit`.
    pub transfers: Vec<TransferRecord>,
    /// The number of the last entry READ (answered or left out): the
    /// `before` of the next call. `Seq::NONE` (0) where nothing was read.
    pub last: psibase::services::tokens::Seq,
    /// Whether the party has more entries before `last`.
    pub more: bool,
}

#[psibase::service(name = "tokens+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use crate::pages::{self, connection, cursor};
    use crate::types::{
        Activity, AddressRow, Halves, NamedKind, Token, TokenDisplay, TokenStats, Transfer,
    };
    use crate::{page_size, DEFAULT_PAGE, MAX_DISPLAY, MAX_IDS, SCAN_BUDGET};
    use core::ops::Bound;
    use psibase::services::http_server;
    use psibase::services::token_types::TokenName;
    use psibase::services::tokens::{
        Address, HolderState, IssuerName, Kind, Orders, Seq, Tag, Terms, TokenId,
    };
    use psibase::*;
    use psio::graphql::{Connection, PageInfo};
    use tokens::chain::Chain;
    use tokens::history::Reader;
    use tokens_core::ledger::{Addr, Ledger, LedgerRead};
    use tokens_core::log::Entry;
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

    /// The token service's history log, opened to read.
    fn log() -> Reader {
        Reader::of(tokens::SERVICE)
    }

    /// A PAGE OF A HISTORY, read from one index of the log: `read(after,
    /// before, n)` gives up to `n` numbers between the bounds in the
    /// order asked. Entries that do not pass `keep` are read and left
    /// out; no more than `SCAN_BUDGET` index entries are read. Gives the
    /// entries kept (with their numbers), the number of the last entry
    /// read, and whether the index has more beyond it.
    pub(crate) fn page_of(
        reader: &Reader,
        read: impl Fn(Option<u64>, Option<u64>, usize) -> Vec<u64>,
        keep: impl Fn(&Entry) -> bool,
        (mut after, mut before): (Option<u64>, Option<u64>),
        newest_first: bool,
        limit: usize,
    ) -> (Vec<(u64, Entry)>, Option<u64>, bool) {
        let (mut kept, mut last_read, mut done, mut more) = (Vec::new(), None, 0usize, false);
        while kept.len() < limit && done < SCAN_BUDGET {
            let want = (limit - kept.len()).min(SCAN_BUDGET - done);
            // (One more than is used: whether the index goes on.)
            let numbers = read(after, before, want + 1);
            more = numbers.len() > want;
            for seq in numbers.into_iter().take(want) {
                done += 1;
                last_read = Some(seq);
                // (An index entry whose log row is gone is left out.)
                if let Some(entry) = reader.entry(seq).filter(|entry| keep(entry)) {
                    kept.push((seq, entry));
                }
            }
            if !more {
                break;
            }
            if newest_first {
                before = last_read;
            } else {
                after = last_read;
            }
        }
        (kept, last_read, more)
    }

    /// The connection of a page read by `page_of`: edges in the order
    /// read; `endCursor` the number of the last entry READ (kept or not),
    /// so that the next request goes on from there; "more" told for the
    /// direction read.
    fn activity_connection(
        (kept, last_read, more): (Vec<(u64, Entry)>, Option<u64>, bool),
        newest_first: bool,
    ) -> Connection<Activity, Seq> {
        let edges: Vec<psio::graphql::Edge<Activity, Seq>> = kept
            .iter()
            .map(|(seq, entry)| psio::graphql::Edge {
                node: Activity::of(*seq, entry),
                cursor: Seq(*seq),
            })
            .collect();
        let page_info = PageInfo {
            has_previous_page: newest_first && more,
            has_next_page: !newest_first && more,
            start_cursor: edges.first().map(|edge| edge.cursor),
            end_cursor: last_read.map(Seq),
        };
        Connection { edges, page_info }
    }

    /// `first`/`last` as a direction and a size: newest first unless
    /// `first` is given; the default page where neither is.
    fn direction(first: Option<i32>, last: Option<i32>) -> Answer<(bool, usize)> {
        if first.is_some() && last.is_some() {
            return Err("give `first` or `last`, not both".into());
        }
        Ok(match (page_size(first), page_size(last)) {
            (Some(first), _) => (false, first as usize),
            (None, Some(last)) => (true, last as usize),
            (None, None) => (true, DEFAULT_PAGE as usize),
        })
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

    /// The refusal of a list form of the display data that names more
    /// keys than one query takes.
    fn at_most_display(count: usize, what: &str) -> Answer<()> {
        if count > MAX_DISPLAY {
            return Err(format!("at most 64 {what} per query"));
        }
        Ok(())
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

        /// One transfer by its number, for `user`: the one rule of
        /// `transfer` and `transfers`. Null: no entry has the number (or
        /// it expired), or the entry is no transfer. Refused: `user` is
        /// no party of it and not the issuer that sees all.
        fn read_transfer(&self, reader: &Reader, user: u64, seq: u64) -> Answer<Option<Transfer>> {
            let Some(entry) = reader.entry(seq) else {
                return Ok(None);
            };
            let Some(transfer) = Transfer::of(seq, &entry) else {
                return Ok(None);
            };
            if !tokens_core::log::is_party(&entry, user)
                && !sees_all(&ledger(), entry.token(), user)
            {
                return Err(crate::NOT_ITS_TRANSFER.into());
            }
            Ok(Some(transfer))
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
        /// may deposit, 8 the trustee links the rows' transfers by
        /// counterparty, 32 the row stays when it is empty, 64 funds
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
        /// last days on which it moved (the rows of the token service's
        /// `DayTable`), oldest first, at most 100. Cumulative: a day's
        /// own figures are the difference between two consecutive
        /// points; the totals of the day that is not closed yet are
        /// `tokenStats`. Public.
        ///
        /// - `tokenId`: the number of the token whose days are asked.
        /// - `last`: how many of the newest closed days to return; absent,
        ///   100; a number below 1 is taken as 1 and one above 100 as 100.
        ///
        /// There is no cursor: the list cannot be read further back than
        /// its newest 100 points. A day on which the token did not move
        /// has no point, and a day older than 18 months may be gone (the
        /// rows are kept as long as the history log). The list is empty
        /// (not null) for a token none of whose days is closed yet, and
        /// for a token that does not exist. Each point's `day` is the day
        /// it is the close of.
        // (A series by week or month, kept for good, is a later step with
        // an indexer of its own: gofractally/psibase#2470.)
        fn tokenDays(&self, tokenId: TokenId, last: Option<i32>) -> Vec<crate::types::TokenDay> {
            let limit = last.unwrap_or(MAX_IDS as i32).clamp(1, MAX_IDS as i32) as usize;
            ledger()
                .days(tokenId.0, limit)
                .iter()
                .map(|(day, totals)| TokenStats::at_close(*day, totals))
                .collect()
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

        /// THE WHOLE HISTORY OF A TOKEN, FOR ITS ISSUER: every transfer,
        /// sweep and change of it, whoever's, from the moment its issuer
        /// turned its history on (`setHistory`). `user` is the issuer.
        /// Answered only for a token created to let its issuer see all,
        /// and only WHILE its history is on (entries listed earlier stay
        /// until they expire and are read again when it is turned back
        /// on). Newest first.
        ///
        /// - `user`: the token's issuer; it has to be the account that is
        ///   asking.
        /// - `tokenId`: the number of the token whose history is asked.
        /// - `last`: how many of the newest entries to return, from before
        ///   `before`; at most 100; absent, 50.
        /// - `before`: a cursor (`Seq`, an entry's number): the page ends
        ///   before that entry.
        ///
        /// Each node is one entry of the log (`Activity`). Edges are
        /// newest first; `pageInfo.hasPreviousPage` says older entries
        /// exist, and `endCursor` is the `before` of the next page. The
        /// log keeps an entry 18 months.
        ///
        /// Refusals: anybody but `user` ("permission denied: '<user>' must
        /// authorize your app to make this query. ..."); a `user` that is
        /// not the issuer, a token not created to let its issuer see all,
        /// or no such token ("permission denied: a token's holders and
        /// its whole history are read by its issuer, and only where the
        /// token was created to let its issuer see all"); a token whose
        /// history is off ("this token keeps no history for its issuer:
        /// its issuer turns that on with setHistory").
        fn tokenHistory(
            &self,
            user: AccountNumber,
            tokenId: TokenId,
            last: Option<i32>,
            before: Option<Seq>,
        ) -> Answer<Connection<Activity, Seq>> {
            self.check_user_auth(user)?;
            let token = tokenId.0;
            let chain = ledger();
            if !sees_all(&chain, token, user.value) {
                return Err(crate::NOT_SEEN.into());
            }
            if !chain
                .token(token)
                .is_some_and(|t| t.flags & tokens_core::token_flag::KEEPS_HISTORY != 0)
            {
                return Err(crate::NO_HISTORY.into());
            }
            let (newest_first, limit) = direction(None, last)?;
            let reader = log();
            let page = page_of(
                &reader,
                |after, before, n| reader.of_token(token, after, before, newest_first, n),
                |_| true,
                (None, before.map(|seq| seq.0)),
                newest_first,
                limit,
            );
            Ok(activity_connection(page, newest_first))
        }

        /// The block this answer was read at: the head block. Every
        /// field of one answer is read at it, the history too (the log
        /// is a table of the token service, complete as of that block).
        ///
        /// Public; no arguments. 0 where the chain has no head block yet.
        fn headBlock(&self) -> u32 {
            head_block()
        }

        /// The name `account` was registered with, or nothing for an
        /// account nobody registered: for a sub-account its primary's
        /// name and `+N`, whatever label it has. An account whose number
        /// is a hash of its name is told apart from any other name with
        /// the same hash only by this: the wallet asks before it sends to
        /// one.
        fn registeredName(&self, account: AccountNumber) -> Option<String> {
            psibase::services::accounts::numbered_name(account)
        }

        /// ONE TRANSFER BY ITS NUMBER, with its memo and data: for a party
        /// of it (an account of one of its two addresses) and for the
        /// issuer of a token created to let its issuer see all.
        ///
        /// - `user`: the account that asks; it has to be the session's.
        /// - `seq`: the transfer's number (`Seq`).
        ///
        /// Null: no entry has that number, the entry has expired (the log
        /// keeps one 18 months), or the number is a token change's or a
        /// sweep's. A NUMBER IS GUESSABLE, so a transfer `user` is no
        /// party of is REFUSED, not answered null: "permission denied: a
        /// transfer is read by the accounts of its two addresses, and by
        /// the issuer of a token created to let its issuer see all".
        /// Anybody but `user`: the session refusal.
        fn transfer(&self, user: AccountNumber, seq: Seq) -> Answer<Option<Transfer>> {
            self.check_user_auth(user)?;
            self.read_transfer(&log(), user.value, seq.0)
        }

        /// UP TO 100 TRANSFERS BY THEIR NUMBERS (`transfer` for each), in
        /// the order asked; null in place for a number that is no
        /// transfer's or has expired.
        ///
        /// - `user`: the account that asks; it has to be the session's.
        /// - `seqs`: the numbers, at most 100.
        ///
        /// THE SAME RULE AS `transfer`, FOR EVERY ENTRY: one number of a
        /// transfer `user` is no party of refuses the whole field (no
        /// partial answer hides a refusal). More than 100: "at most 100
        /// transfers per query".
        fn transfers(&self, user: AccountNumber, seqs: Vec<Seq>) -> Answer<Vec<Option<Transfer>>> {
            self.check_user_auth(user)?;
            at_most(seqs.len(), "transfers")?;
            let reader = log();
            seqs.into_iter()
                .map(|seq| self.read_transfer(&reader, user.value, seq.0))
                .collect()
        }

        /// THE HISTORY OF `user`: the entries of the log that name the
        /// account (every transfer it is a party of, the sweep of a row
        /// of its, and the changes of the tokens it issues), optionally
        /// of one token. Newest first by default. The user only. The log
        /// keeps an entry 18 months.
        ///
        /// - `user`: the account whose history this is; it has to be the
        ///   account that is asking.
        /// - `tokenId`: absent, the entries of every token; else the
        ///   entries of that token only.
        /// - `last`: how many of the newest entries to return, from before
        ///   `before`; at most 100. With neither `first` nor `last`, the
        ///   newest 50.
        /// - `before`: a cursor (`Seq`): the page asked with `last` ends
        ///   before that entry.
        /// - `first`: how many entries to return, OLDEST first, from after
        ///   `after`; at most 100. Refused together with `last`.
        /// - `after`: a cursor (`Seq`): the page asked with `first` starts
        ///   after that entry.
        ///
        /// PAGING. A cursor is an entry's number, typed (`Seq`, 8 bytes
        /// in a compiled query): text that is no number does not compile
        /// into a query. Edges are in the order read: newest first for
        /// `last`, oldest first for `first`. `hasPreviousPage`: older
        /// entries exist beyond the page (told for `last`);
        /// `hasNextPage`: newer ones do (told for `first`). `endCursor`
        /// is the number of the last entry READ: give it as the next
        /// `before` (or `after`).
        ///
        /// NO FILTER. A page costs exactly its rows: it is one range of the
        /// account's list (or of its list of one token). A view that
        /// shows less (one address's movements, the Activity without what
        /// a billing service did with the account's fuel) leaves the
        /// rest out of the pages it reads, and may show fewer rows than a
        /// page has.
        ///
        /// Refusals: anybody but `user` ("permission denied: '<user>' must
        /// authorize your app to make this query. ..."); "give `first` or
        /// `last`, not both".
        fn history(
            &self,
            user: AccountNumber,
            tokenId: Option<TokenId>,
            last: Option<i32>,
            before: Option<Seq>,
            first: Option<i32>,
            after: Option<Seq>,
        ) -> Answer<Connection<Activity, Seq>> {
            self.check_user_auth(user)?;
            let (newest_first, limit) = direction(first, last)?;
            let token = tokenId.map(|id| id.0);
            let reader = log();
            let page = page_of(
                &reader,
                |after, before, n| {
                    reader.of_account(user.value, token, after, before, newest_first, n)
                },
                |_| true,
                (after.map(|seq| seq.0), before.map(|seq| seq.0)),
                newest_first,
                limit,
            );
            Ok(activity_connection(page, newest_first))
        }

        /// WHAT THE ISSUERS OF UP TO 64 TOKENS SAY OF THEM, for a wallet
        /// to show beside each token's unique name: the three texts of
        /// `describe` and the two halves of `setHalves`. Public. Two
        /// reads by key for each number asked.
        ///
        /// - `ids`: the numbers of the tokens asked about, at most 64;
        ///   the answer has one entry for each, in this order (a number
        ///   given twice is answered twice).
        ///
        /// Null at a number: its issuer said nothing of it (no words and
        /// no halves), or there is no such token. NOTHING IN THE ANSWER
        /// IS UNIQUE OR IS A TOKEN'S IDENTITY: a reader shows it as text
        /// beside `Token.label`, never in its place. More than 64
        /// numbers is refused: "at most 64 tokens per query". An empty
        /// list is answered with an empty list.
        ///
        /// A reader that holds this is told when a token's words change
        /// by the public event `Described` (the token's number alone:
        /// it asks again) and its halves by `HalvesSet` (the two
        /// numbers with it).
        // (These are not members of `Token`: a reader that keeps a
        // token's details current by folding the service's events can
        // do so for every member of `Token`, and `Described` does not
        // carry the words.)
        fn tokensDisplay(&self, ids: Vec<TokenId>) -> Answer<Vec<Option<TokenDisplay>>> {
            at_most_display(ids.len(), "tokens")?;
            let chain = ledger();
            Ok(ids
                .into_iter()
                .map(|id| {
                    let words = chain.words(id.0);
                    let halves = chain.halves(id.0);
                    if words.is_none() && halves.is_none() {
                        return None;
                    }
                    let words = words.unwrap_or_default();
                    Some(TokenDisplay {
                        token_id: id,
                        display_name: words.display_name,
                        description: words.description,
                        rim: words.rim,
                        halves: halves.map(|(a, b)| Halves {
                            a: TokenId(a),
                            b: TokenId(b),
                        }),
                    })
                })
                .collect())
        }

        /// THE MARKS OF UP TO 64 ACCOUNTS (`setMark`): for each, the
        /// handle of its image in the content store, which a wallet
        /// shows as the back of the coins of the tokens the account
        /// issues. Public. One read by key for each account asked.
        ///
        /// - `issuers`: the accounts asked about, at most 64; the answer
        ///   has one entry for each, in this order.
        ///
        /// Null at an account: it has no mark. The scalar `ContentId`,
        /// as `Token.icon` (the content id's text in a query sent as
        /// text, its 36 bytes in one sent as pql); what kind of image
        /// the file is, and whether the store still has it, is not
        /// known here. More than 64 accounts is refused: "at most 64
        /// issuers per query". A reader that holds this is kept current
        /// by the public events `MarkSet` and `MarkRemoved`.
        fn marks(
            &self,
            issuers: Vec<AccountNumber>,
        ) -> Answer<Vec<Option<psibase::services::token_types::ContentId>>> {
            at_most_display(issuers.len(), "issuers")?;
            let chain = ledger();
            Ok(issuers
                .into_iter()
                .map(|issuer| {
                    chain
                        .mark(issuer.value)
                        .map(psibase::services::token_types::ContentId::new)
                })
                .collect())
        }

        /// WHAT UP TO 64 TRUSTEES CALL THE KINDS OF ACCOUNT THEY KEEP
        /// (`nameKind`): "Trading balance" for an exchange's kind 16.
        /// Public. One walk of each trustee's names, which are at most
        /// 240 (the kinds 16 to 255): so one answer holds at most 64
        /// times 240 names, 15,360, of at most 24 bytes each (368,640
        /// bytes of names).
        ///
        /// - `trustees`: the accounts asked about, at most 64.
        ///
        /// The names of the first trustee asked, by kind, then the
        /// second's, and so on; each entry says whose it is. A trustee
        /// that named none has no entry (and one given twice is
        /// answered twice). A NAME IS ITS TRUSTEE'S WORD: a reader shows
        /// it as text beside the trustee's account name, never as an
        /// account. More than 64 accounts is refused: "at most 64
        /// trustees per query". A reader that holds this is kept current
        /// by the public event `KindNamed` (the name with it; empty: it
        /// was taken away).
        fn kindNames(&self, trustees: Vec<AccountNumber>) -> Answer<Vec<NamedKind>> {
            at_most_display(trustees.len(), "trustees")?;
            let chain = ledger();
            Ok(trustees
                .into_iter()
                .flat_map(|trustee| {
                    chain
                        .kind_names(trustee.value)
                        .into_iter()
                        .map(move |(kind, name)| NamedKind {
                            trustee,
                            kind: Kind(kind),
                            name,
                        })
                })
                .collect())
        }

        /// WHICH SERVICE BILLS ON THIS CHAIN: the account `transact` names
        /// as its billing service, or nothing where it names none (a chain
        /// that does not bill). Public; no arguments.
        ///
        /// ASKED OF `transact`, WHEN THE FIELD IS ASKED (its action
        /// `getBillingService`): this service reads no table of
        /// `transact`'s and keeps no copy of the setting, so there is one
        /// place that decides it. The setting is changed by the account
        /// `transact` alone (`setBillingService`).
        ///
        /// What the wallet takes from it: which escrow is an account's
        /// FUEL (the one this account holds for it under its fuel kind),
        /// to word it and to tell its movements apart; and which app is
        /// told an account's first fuel. No event says that the setting
        /// changed: a reader that holds the answer holds it as of the
        /// block it was read at (`headBlock`, asked beside it).
        ///
        /// (The last field of the root: a compiled query names a field by
        /// its place, and the wallet's own picture of the first fields
        /// keeps their places.)
        fn billingService(&self) -> Option<AccountNumber> {
            crate::named(psibase::services::transact::Wrapper::call().getBillingService())
        }
    }

    /// Whether the sender asks as `trustee`: it is the trustee, or one of
    /// the trustee's own sub-accounts (its query service, `trustee+1`).
    /// Only an account creates its sub-accounts (the accounts service
    /// refuses anybody else).
    ///
    /// A `trustee` that is itself a sub-account is refused whoever asks.
    /// The refusal aborts the action with `NOT_THE_TRUSTEE`.
    fn asks_as(trustee: AccountNumber) {
        if get_sender().base() != trustee || trustee.is_subaccount() {
            abort_message(crate::NOT_THE_TRUSTEE);
        }
    }

    /// `asks_as`, for a party's transfers: the refusal is
    /// `NOT_THE_PARTY`.
    fn asks_as_party(party: AccountNumber) {
        if get_sender().base() != party || party.is_subaccount() {
            abort_message(crate::NOT_THE_PARTY);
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

    /// A PARTY'S TRANSFERS BY THEIR NUMBERS, FOR THE PARTY'S OWN SERVICES:
    /// the transfers with these numbers that `party` is a party of (an
    /// account of one of the two addresses), each with its memo and its
    /// data, in the order asked. `None` in place for a number that is no
    /// transfer's, has expired (the log keeps an entry 18 months), or is
    /// a transfer `party` is no party of. A service that moves funds
    /// keeps the numbers its transfers answered (`tokens.transfer`
    /// returns one) and reads them back here.
    ///
    /// - `party`: the account whose transfers are asked.
    /// - `seqs`: the numbers, at most 100 (more aborts: "at most 100
    ///   transfers per query").
    ///
    /// For a sender that is `party` or one of its sub-accounts, and
    /// nobody else: the refusal aborts with `NOT_THE_PARTY`. It reads the
    /// token service's rows, while a query is served or in a transaction.
    #[action]
    fn transfersOf(party: AccountNumber, seqs: Vec<Seq>) -> Vec<Option<crate::TransferRecord>> {
        asks_as_party(party);
        if seqs.len() > MAX_IDS {
            abort_message("at most 100 transfers per query");
        }
        let reader = log();
        seqs.into_iter()
            .map(|seq| {
                let entry = reader.entry(seq.0)?;
                tokens_core::log::is_party(&entry, party.value)
                    .then(|| crate::TransferRecord::of(seq.0, &entry))
                    .flatten()
            })
            .collect()
    }

    /// A RANGE OF A PARTY'S OWN TRANSFERS, FOR THE PARTY'S OWN SERVICES:
    /// the transfers `party` is a party of (an account of one of the two
    /// addresses) whose numbers are before `before`, DESCENDING by number
    /// (newest first), at most `limit` (100 at most), of every token or
    /// of one. Read backwards from the party's own list in the history
    /// log, which reaches back 18 months: a service keeps no list of its
    /// transfers' numbers. A number's high half is its block's time in
    /// seconds, so "before a time" is `before = seconds << 32`.
    ///
    /// - `party`: the account whose transfers are read.
    /// - `token_id`: absent, of every token; else of that token only
    ///   (read from the index of that token: no scan).
    /// - `counterparty`: only the transfers on the CHAIN of `party` and
    ///   this account, newest first: read from the pair's head row and
    ///   then record by record, each naming the one before it (one point
    ///   read a record; nothing is scanned). ONLY TRANSFERS THAT TOUCHED A
    ///   LINKED ROW ARE ON A CHAIN: a row whose terms have the bit 8
    ///   (`Terms::LINKS`), whose trustee is one of the two accounts, the
    ///   other being any other account of that transfer. A transfer
    ///   between own balances is on none, nor one of a row opened without
    ///   the bit. One chain serves both accounts of the pair. A pair with
    ///   no chain is answered an empty page (nothing is refused: there is
    ///   no switch to be off). With `token_id` too, the chain's records of
    ///   other tokens are walked and left out, at most 512 records a
    ///   call, so a page may be short with `more` true. A chain ends
    ///   where its older records have expired.
    /// - `before`: the page has only transfers with a smaller number;
    ///   `Seq::NONE` (0) for the newest.
    /// - `limit`: the most transfers wanted; above 100 it is 100.
    ///
    /// The answer: `transfers`, newest first, each with BOTH full
    /// addresses (`from` and `to`, with kind and tag), its memo and its
    /// data; `last`, the number of the last entry READ (give it as the
    /// next `before`); `more`, whether the party has entries before
    /// `last` (on a chain: whether the last record walked names one
    /// before it). The party's list also holds entries that are no transfers
    /// (changes of tokens it issues, sweeps): they are read and left out
    /// (at most 512 entries a call), so a page may be short with `more`
    /// true.
    ///
    /// For a sender that is `party` or one of its sub-accounts, and
    /// nobody else: the refusal aborts with `NOT_THE_PARTY`.
    #[action]
    fn transfersIn(
        party: AccountNumber,
        token_id: Option<u32>,
        counterparty: Option<AccountNumber>,
        before: Seq,
        limit: u32,
    ) -> crate::TransferPage {
        asks_as_party(party);
        let limit = (limit as usize).min(MAX_IDS);
        let reader = log();
        if let Some(counterparty) = counterparty {
            return crate::walk(
                &reader,
                party.value,
                counterparty.value,
                token_id,
                (!before.is_none()).then_some(before.0),
                limit,
            );
        }
        let (kept, last, more) = page_of(
            &reader,
            |after, before, n| reader.of_account(party.value, token_id, after, before, true, n),
            |entry| matches!(entry, Entry::Transfer { .. }),
            (None, (!before.is_none()).then_some(before.0)),
            true,
            limit,
        );
        crate::TransferPage {
            transfers: kept
                .iter()
                .filter_map(|(seq, entry)| crate::TransferRecord::of(*seq, entry))
                .collect(),
            last: Seq(last.unwrap_or(0)),
            more,
        }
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

    /// The fault this catches: the null account answered as an account
    /// (a wallet would then word fuel as held by an account with no name,
    /// and tell "nobody bills" apart from nothing), or a named account
    /// answered as nothing.
    #[test]
    fn the_null_account_is_nobody_and_any_other_account_is_the_service_that_bills() {
        assert_eq!(named(psibase::AccountNumber::new(0)), None);
        for name in ["fuel", "vserver"] {
            let account = psibase::AccountNumber::from_exact(name).unwrap();
            assert_eq!(named(account), Some(account), "{name}");
        }
    }

    #[test]
    fn page_sizes_are_bounded() {
        assert_eq!(page_size(None), None);
        assert_eq!(page_size(Some(10)), Some(10));
        assert_eq!(page_size(Some(100_000)), Some(100));
        assert_eq!(page_size(Some(-1)), Some(0));
    }
}

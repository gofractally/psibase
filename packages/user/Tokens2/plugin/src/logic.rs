//! Everything the plugin does that needs no host: the text of its
//! queries, reading their answers into a `View`, applying events to it,
//! and turning it into what the wallet shows. Tested natively.

use crate::errors::ErrorType;
use psibase::AccountNumber;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use std::collections::BTreeMap;
use tokens2_core::events::{self, Event};
use tokens2_core::ledger::{claimable, held_key, Addr};
use tokens2_core::view::{Escrow, Holding, TokenInfo, View, PAGE};
use tokens2_core::{decimal, kind, setting, token_flag, Hash, State};

/// The token service's account name, and its site.
pub const SERVICE: &str = "tokens2";
/// The most tokens one query names, and the largest page of history.
pub const MAX_IDS: usize = 100;
pub const DEFAULT_PAGE: u32 = 50;

type Result<T> = core::result::Result<T, ErrorType>;

fn query_error(message: impl ToString) -> ErrorType {
    ErrorType::Query(message.to_string())
}

// ---------------------------------------------------------------------
// Names, amounts, hashes

/// The number of an account name; the empty name is no account (0).
pub fn account_value(name: &str) -> Result<u64> {
    if name.is_empty() {
        return Ok(0);
    }
    AccountNumber::from_exact(name)
        .map(|account| account.value)
        .map_err(|_| ErrorType::InvalidAccount(name.to_string()))
}

/// An account a person typed: it must be a name, and not empty.
pub fn account(name: &str) -> Result<AccountNumber> {
    match account_value(name.trim())? {
        0 => Err(ErrorType::InvalidAccount(name.to_string())),
        value => Ok(AccountNumber::new(value)),
    }
}

pub fn account_name(value: u64) -> String {
    if value == 0 {
        String::new()
    } else {
        AccountNumber::new(value).to_string()
    }
}

/// An amount a person typed, in the token's smallest unit.
pub fn parse_amount(text: &str, precision: u8) -> Result<u64> {
    decimal::parse(text, precision).ok_or_else(|| ErrorType::InvalidAmount(text.to_string()))
}

/// The same, for the actions that refuse zero.
pub fn parse_nonzero(text: &str, precision: u8) -> Result<u64> {
    match parse_amount(text, precision)? {
        0 => Err(ErrorType::AmountIsZero),
        amount => Ok(amount),
    }
}

pub fn check_memo(memo: &str) -> Result<()> {
    if memo.len() > tokens2_core::MAX_MEMO {
        return Err(ErrorType::MemoTooLong);
    }
    Ok(())
}

pub fn check_precision(precision: u8) -> Result<()> {
    if precision > tokens2_core::MAX_PRECISION {
        return Err(ErrorType::BadPrecision);
    }
    Ok(())
}

pub fn to_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(DIGITS[(byte >> 4) as usize] as char);
        text.push(DIGITS[(byte & 15) as usize] as char);
    }
    text
}

fn hash_from_hex(text: &str) -> Option<Hash> {
    let bytes = text.as_bytes();
    if bytes.len() != 64 {
        return None;
    }
    let digit = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let mut hash = [0u8; 32];
    for (i, pair) in bytes.chunks(2).enumerate() {
        hash[i] = digit(pair[0])? << 4 | digit(pair[1])?;
    }
    Some(hash)
}

// ---------------------------------------------------------------------
// Icons

/// The service's number for an image type: 0 PNG, 1 JPEG, 2 WebP.
pub fn icon_kind(mime: &str) -> Result<u8> {
    match mime.trim().to_ascii_lowercase().as_str() {
        "image/png" => Ok(0),
        "image/jpeg" => Ok(1),
        "image/webp" => Ok(2),
        _ => Err(ErrorType::IconType(mime.to_string())),
    }
}

pub fn check_icon(image: &[u8], mime: &str) -> Result<u8> {
    if image.is_empty() {
        return Err(ErrorType::IconEmpty);
    }
    if image.len() > tokens2_core::MAX_ICON_SIZE as usize {
        return Err(ErrorType::IconTooLarge);
    }
    icon_kind(mime)
}

/// Where the image is put on the user's own site for the length of the
/// transaction that makes it an icon.
pub fn temp_icon_path(hash: &Hash) -> String {
    format!("/tmp-icon/{}", to_hex(hash))
}

// ---------------------------------------------------------------------
// The text of the queries

const TOKEN_FIELDS: &str = "id precision flags nft issued burned maxIssued iconHash symbol";

const ESCROW_FIELDS: &str = "tokenId trustee beneficiary kind tag amount settings memo data";

const HOLDING_FIELDS: &str = "tokenId own heldForOthers heldForMe state claimable { trustee kind amount settings }";

/// One of the four lists of an account that a view is started from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
    /// The account's records, by token: its figures for each token, and
    /// the escrows kept in the record.
    Holdings,
    /// The escrows with rows of their own that are held for the account.
    HeldForMe,
    /// The transfers that wait for the account.
    WaitingForMe,
    /// The transfers the account sent that wait.
    WaitingFromMe,
}

impl List {
    pub const ALL: [List; 4] = [List::Holdings, List::HeldForMe, List::WaitingForMe, List::WaitingFromMe];

    /// The service's root field for the list.
    pub fn field(self) -> &'static str {
        match self {
            List::Holdings => "holdings",
            List::HeldForMe => "heldForMe",
            List::WaitingForMe => "waitingForMe",
            List::WaitingFromMe => "waitingFromMe",
        }
    }

    fn fields(self) -> &'static str {
        match self {
            List::Holdings => HOLDING_FIELDS,
            _ => ESCROW_FIELDS,
        }
    }
}

/// A page of one list: `first` rows from its start, or after a cursor,
/// each with its token's details, and whether there are more.
fn list(list: List, user: &AccountNumber, first: u32, after: Option<&str>) -> String {
    let after = after.map(|cursor| format!(", after: \"{cursor}\"")).unwrap_or_default();
    format!(
        "{}(user: \"{user}\", first: {first}{after}) {{ edges {{ node {{ {} token {{ {TOKEN_FIELDS} }} }} }} \
         pageInfo {{ hasNextPage }} }}",
        list.field(),
        list.fields()
    )
}

fn id_list(ids: &[u32]) -> String {
    let ids: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
    format!("[{}]", ids.join(","))
}

/// The watched tokens as the view holds them: each once, without 0.
pub fn watch_list(watch: &[u32]) -> Result<Vec<u32>> {
    if watch.len() > MAX_IDS {
        return Err(ErrorType::TooManyWatched);
    }
    let mut ids: Vec<u32> = watch.iter().copied().filter(|id| *id != 0).collect();
    ids.sort_unstable();
    ids.dedup();
    Ok(ids)
}

/// The query a view starts from: the first page of each of the user's
/// four lists and the watched tokens, read at one block. `user` is a
/// signed-in account's name; `None` asks for what is public, which is the
/// watched tokens.
pub fn snapshot_query(user: Option<&str>, watch: &[u32]) -> Result<String> {
    let watched = format!("tokens(ids: {}) {{ {TOKEN_FIELDS} }}", id_list(watch));
    Ok(match user {
        Some(user) => {
            let user = account(user)?;
            let lists: Vec<String> = List::ALL.iter().map(|which| list(*which, &user, PAGE as u32, None)).collect();
            format!("query {{ {} {watched} }}", lists.join(" "))
        }
        None => format!("query {{ {watched} }}"),
    })
}

/// Where a list goes on past what `view` holds of it: the cursor of the
/// last key the view holds, as the service writes cursors (a row's key),
/// to ask for the rows after. `None`: the view holds the list whole.
///
/// This is where to continue from, and not where the service's first page
/// ends when asked again: a view holds the page it was started with and
/// every row since that is not past that page's last key, so rows that
/// have come or gone inside it move the end of the service's first page
/// and not the end of what the view holds.
pub fn held_through(view: &View, which: List) -> Option<String> {
    let name = |account: u64| AccountNumber::new(account).to_string();
    match which {
        List::Holdings => view.reach.holdings.map(|token| token.to_string()),
        List::HeldForMe => view
            .reach
            .held
            .map(|(token, trustee, kind, tag)| format!("{token}/{}/{kind}/{}", name(trustee), tag_text(tag))),
        List::WaitingForMe => {
            view.reach.waiting_for_me.map(|(token, sender, tag)| format!("{token}/{}/{}", name(sender), tag_text(tag)))
        }
        List::WaitingFromMe => view
            .reach
            .waiting_from_me
            .map(|(token, receiver, tag)| format!("{token}/{}/{}", name(receiver), tag_text(tag))),
    }
}

/// A page of one of the user's lists past what a view holds: `first` rows
/// after `after`, a cursor [`held_through`] gave (of the view, or of the
/// page before). With it, the block the page is read at. Read the answer
/// with [`list_page_from_json`].
pub fn list_page_query(user: &str, which: List, first: u32, after: &str) -> Result<String> {
    let user = account(user)?;
    // A cursor is a row's key as the service writes it: digits, the
    // letters of account names and of hex, '-' and '/'. Anything else is
    // not put in a query.
    let plain = |b: u8| b.is_ascii_digit() || b.is_ascii_lowercase() || b == b'-' || b == b'/';
    if after.is_empty() || after.len() > 80 || !after.bytes().all(plain) {
        return Err(ErrorType::BadCursor(after.to_string()));
    }
    Ok(format!("query {{ {} headBlock }}", list(which, &user, page_size(first), Some(after))))
}

/// A page of what `trustee` holds for `user` within ONE token: `first`
/// rows after `after` (a cursor [`held_through`] gave, or the last row's
/// key of the page before; empty: from the start). These are the escrows
/// with rows of their own; an account's own pockets are the ones it holds
/// for itself (`trustee` = `user`). With it, the block the page is read
/// at. The same shape as [`list_page_query`] gives for
/// [`List::HeldForMe`]: read the answer with [`list_page_from_json`].
pub fn held_for_me_within_query(user: &str, token: u32, trustee: &str, first: u32, after: &str) -> Result<String> {
    let user = account(user)?;
    let trustee = account(trustee)?;
    let plain = |b: u8| b.is_ascii_digit() || b.is_ascii_lowercase() || b == b'-' || b == b'/';
    if after.len() > 80 || !after.bytes().all(plain) {
        return Err(ErrorType::BadCursor(after.to_string()));
    }
    let after = if after.is_empty() { String::new() } else { format!(", after: \"{after}\"") };
    Ok(format!(
        "query {{ heldForMe(user: \"{user}\", tokenId: {token}, trustee: \"{trustee}\", first: {}{after}) \
         {{ edges {{ node {{ {} token {{ {TOKEN_FIELDS} }} }} }} pageInfo {{ hasNextPage }} }} headBlock }}",
        page_size(first),
        List::HeldForMe.fields()
    ))
}

/// What the wallet says before the user deposits with a custodian, or
/// takes back from it: of the escrow without a tag that `custodian` holds,
/// or would hold, for the user under one of its types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Custody {
    /// A deposit by the user would be taken there.
    pub takes_deposits: bool,
    /// The user may take back what is held there themselves.
    pub withdrawable: bool,
    /// What is held there leaves only all at once.
    pub whole_only: bool,
    /// There is an escrow there already (it may hold nothing).
    pub opened: bool,
    /// What is held for the user there now, as the token writes amounts.
    pub held: String,
}

/// One query for [`Custody`]: what `custodian` offers for the type, the
/// escrow without a tag it holds for `user`, and the token's precision.
/// Only a type a trustee gives its own meaning (16 and up): the others
/// are the service's (a transfer that waits, fuel) and nobody deposits
/// into them by hand. Read the answer with [`custody_from_json`].
pub fn custody_query(user: &str, token: u32, custodian: &str, kind: u8) -> Result<String> {
    let user = account(user)?;
    let custodian = account(custodian)?;
    if kind < kind::FIRST_FREE {
        return Err(query_error(format!("{kind} is not a type a custodian holds deposits under")));
    }
    if user == custodian {
        return Err(query_error("an account is not its own custodian"));
    }
    Ok(format!(
        "query {{ offer(tokenId: {token}, account: \"{custodian}\", kind: {kind}) \
         escrow(tokenId: {token}, trustee: \"{custodian}\", beneficiary: \"{user}\", kind: {kind}, tag: \"\") {{ amount settings }} \
         token(tokenId: {token}) {{ precision }} }}"
    ))
}

#[derive(Deserialize)]
struct CustodyEscrowJson {
    amount: String,
    settings: u8,
}

#[derive(Deserialize)]
struct CustodyTokenJson {
    precision: u8,
}

#[derive(Deserialize)]
struct CustodyData {
    offer: Option<u8>,
    escrow: Option<CustodyEscrowJson>,
    token: Option<CustodyTokenJson>,
}

/// The terms are the escrow's own where there is one, and the offer's
/// where there is none: that is the service's rule. An escrow that exists
/// takes its beneficiary's deposit by ITS settings, whatever its trustee
/// offers now; with none, the offer opens one on the offer's terms; with
/// neither, nothing can be deposited and nothing is held.
pub fn custody_from_json(json: &str) -> Result<Custody> {
    let data: CustodyData = data(json)?;
    let precision = data.token.ok_or_else(|| query_error("no such token"))?.precision;
    let held = match &data.escrow {
        Some(escrow) => raw_amount(&escrow.amount)?,
        None => 0,
    };
    let terms = data.escrow.as_ref().map(|escrow| escrow.settings).or(data.offer);
    Ok(Custody {
        takes_deposits: terms.is_some_and(|settings| settings & setting::AUTO_DEPOSIT != 0),
        withdrawable: terms.is_some_and(claimable),
        whole_only: terms.is_some_and(|settings| settings & setting::PARTIAL == 0),
        opened: data.escrow.is_some(),
        held: decimal::format(held, precision),
    })
}

/// The user's record for one token, by its key, with the token.
pub fn holding_query(user: &str, token: u32) -> Result<String> {
    let user = account(user)?;
    Ok(format!("query {{ holding(user: \"{user}\", tokenId: {token}) {{ own token {{ {TOKEN_FIELDS} }} }} }}"))
}

pub fn token_query(id: u32) -> String {
    format!("query {{ token(tokenId: {id}) {{ {TOKEN_FIELDS} }} }}")
}

pub fn tokens_query(ids: &[u32]) -> String {
    format!("query {{ tokens(ids: {}) {{ {TOKEN_FIELDS} }} }}", id_list(ids))
}

/// The first page of the tokens `user` owns.
pub fn owned_tokens_query(user: &str) -> Result<String> {
    owned_tokens_page_query(user, PAGE as u32, "")
}

/// A page of the tokens `user` owns: `first` of them after `after`, the
/// number of the last token of the page before (empty: from the start).
pub fn owned_tokens_page_query(user: &str, first: u32, after: &str) -> Result<String> {
    let user = account(user)?;
    let mut args = format!("user: \"{user}\", first: {}", page_size(first));
    if !after.is_empty() {
        // A cursor is a token's number. Anything else is not put in a query.
        if after.len() > 10 || !after.bytes().all(|b| b.is_ascii_digit()) {
            return Err(ErrorType::BadCursor(after.to_string()));
        }
        args.push_str(&format!(", after: \"{after}\""));
    }
    Ok(format!(
        "query {{ ownedTokens({args}) {{ edges {{ node {{ token {{ {TOKEN_FIELDS} }} ownershipPending }} }} \
         pageInfo {{ hasNextPage }} }} }}"
    ))
}

/// What a person typed to name a token: its number ("3", "#3"), or its
/// symbol ("cfe"). A symbol is never all digits, so the two never clash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenName {
    Number(u32),
    Symbol(String),
}

pub fn token_name(text: &str) -> Result<TokenName> {
    let text = text.trim();
    let digits = text.strip_prefix('#').unwrap_or(text);
    if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
        return match digits.parse::<u32>() {
            Ok(id) if id != 0 => Ok(TokenName::Number(id)),
            _ => Err(ErrorType::TokenNotFound(0)),
        };
    }
    let symbol = text.to_ascii_lowercase();
    match account_value(&symbol) {
        Ok(value) if value != 0 => Ok(TokenName::Symbol(symbol)),
        _ => Err(ErrorType::InvalidAccount(text.to_string())),
    }
}

pub fn token_by_symbol_query(symbol: &str) -> String {
    format!("query {{ tokenBySymbol(symbol: \"{symbol}\") {{ {TOKEN_FIELDS} }} }}")
}

/// A page size as asked for: 0 is the usual page, and none is over 100.
pub fn page_size(first: u32) -> u32 {
    match first {
        0 => DEFAULT_PAGE,
        n => n.min(MAX_IDS as u32),
    }
}

/// The user's history, newest first: the service pages back from the
/// newest with `last` and `before`. `token` 0 is every token; `after` is
/// a cursor an earlier page gave, or empty.
pub fn history_query(user: &str, token: u32, first: u32, after: &str) -> Result<String> {
    let user = account(user)?;
    let mut args = format!("user: \"{user}\", last: {}", page_size(first));
    if token != 0 {
        args.push_str(&format!(", tokenId: {token}"));
    }
    if !after.is_empty() {
        // A cursor is a row number. Anything else is not put in a query.
        if after.len() > 20 || !after.bytes().all(|b| b.is_ascii_digit()) {
            return Err(ErrorType::BadCursor(after.to_string()));
        }
        args.push_str(&format!(", before: \"{after}\""));
    }
    // `headBlock` beside it: the block both were read at.
    Ok(format!(
        "query {{ history({args}) {{ edges {{ cursor node {{ block {{ blockTime }} \
         tokenId kind a b c d fromKind toKind fromTag toTag amount memo }} }} pageInfo {{ hasPreviousPage }} }} headBlock }}"
    ))
}

// ---------------------------------------------------------------------
// Reading the answers

#[derive(Deserialize)]
struct GraphQlError {
    message: String,
}

#[derive(Deserialize)]
struct Response<T> {
    data: Option<T>,
    errors: Option<Vec<GraphQlError>>,
}

fn data<T: DeserializeOwned>(json: &str) -> Result<T> {
    let response: Response<T> = serde_json::from_str(json).map_err(query_error)?;
    if let Some(error) = response.errors.as_ref().and_then(|errors| errors.first()) {
        return Err(query_error(&error.message));
    }
    response.data.ok_or_else(|| query_error("no data"))
}

fn raw_amount(digits: &str) -> Result<u64> {
    digits.parse().map_err(|_| query_error(format!("not an amount: {digits}")))
}

fn bytes_from_hex(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    if bytes.len() % 2 != 0 {
        return None;
    }
    let digit = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    bytes.chunks(2).map(|pair| Some(digit(pair[0])? << 4 | digit(pair[1])?)).collect()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenJson {
    id: u32,
    precision: u8,
    flags: u8,
    nft: u32,
    issued: String,
    burned: String,
    max_issued: String,
    icon_hash: Option<String>,
    symbol: String,
}

impl TokenJson {
    fn info(&self) -> Result<(u32, TokenInfo)> {
        let icon = match &self.icon_hash {
            None => None,
            Some(hex) => Some(hash_from_hex(hex).ok_or_else(|| query_error("bad icon hash"))?),
        };
        Ok((
            self.id,
            TokenInfo {
                precision: self.precision,
                flags: self.flags,
                nft: self.nft,
                issued: raw_amount(&self.issued)?,
                burned: raw_amount(&self.burned)?,
                max_issued: raw_amount(&self.max_issued)?,
                icon,
                symbol: account_value(&self.symbol).map_err(|_| query_error("bad symbol"))?,
            },
        ))
    }
}

#[derive(Deserialize)]
struct InlineJson {
    trustee: String,
    kind: u8,
    amount: String,
    settings: u8,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HoldingJson {
    token_id: u32,
    own: String,
    held_for_others: String,
    held_for_me: String,
    state: u8,
    claimable: Vec<InlineJson>,
    token: Option<TokenJson>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EscrowJson {
    token_id: u32,
    trustee: String,
    beneficiary: String,
    kind: u8,
    tag: String,
    amount: String,
    settings: u8,
    memo: String,
    data: String,
    token: Option<TokenJson>,
}

impl EscrowJson {
    fn addr(&self) -> Result<Addr> {
        Ok(Addr {
            trustee: account_value(&self.trustee)?,
            beneficiary: account_value(&self.beneficiary)?,
            kind: self.kind,
            tag: tag_value(&self.tag).ok_or_else(|| query_error("bad tag"))?,
        })
    }
}

#[derive(Deserialize)]
struct RowJson<T> {
    node: T,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MoreJson {
    has_next_page: bool,
}

/// A page of a list, in the list's order.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListJson<T> {
    edges: Vec<RowJson<T>>,
    page_info: MoreJson,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SnapshotData {
    holdings: Option<ListJson<HoldingJson>>,
    held_for_me: Option<ListJson<EscrowJson>>,
    waiting_for_me: Option<ListJson<EscrowJson>>,
    waiting_from_me: Option<ListJson<EscrowJson>>,
    /// The watched tokens; a page of one list asks for none.
    #[serde(default)]
    tokens: Vec<Option<TokenJson>>,
    /// The block the answer was read at, where the query asked for it.
    head_block: Option<u32>,
}

/// The view an answer to [`snapshot_query`] describes. `me` is the
/// account asked about (0 for the public view), `block` the block the
/// answer was read at, as whoever ran the query says (the node's socket
/// does, in its result message), and `watch` the tokens asked for: the
/// answer repeats none of them.
///
/// Each list is held as far as its page went: through its last row if
/// the answer says there are more, whole otherwise (`View::reach`).
pub fn view_from_snapshot(json: &str, me: u64, block: u32, watch: &[u32]) -> Result<View> {
    view_of(data(json)?, me, block, watch)
}

/// The answer to [`list_page_query`]: the page as a view that holds that
/// one list's rows and nothing else, and the block it was read at. The
/// view's `reach` for the list says whether there are more rows after the
/// page, and [`held_through`] of this view is the cursor to ask for them
/// with. (Of the lists that were not asked for it holds nothing; their
/// `reach` means nothing here.)
///
/// Such a page is read at a block and is not kept current: an event is
/// not applied to it. Whoever shows it reads it again when the wallet's
/// `moves` changes.
pub fn list_page_from_json(json: &str, me: u64) -> Result<(View, u32)> {
    let snapshot: SnapshotData = data(json)?;
    let block = snapshot.head_block.ok_or_else(|| query_error("the answer names no block"))?;
    Ok((view_of(snapshot, me, block, &[])?, block))
}

fn view_of(snapshot: SnapshotData, me: u64, block: u32, watch: &[u32]) -> Result<View> {
    let mut view = View {
        me,
        block,
        since: block,
        watched: watch.iter().copied().filter(|id| *id != 0).collect(),
        ..View::default()
    };
    fn token(view: &mut View, token: &Option<TokenJson>) -> Result<()> {
        if let Some(token) = token {
            let (id, info) = token.info()?;
            view.tokens.insert(id, info);
        }
        Ok(())
    }
    for watched in &snapshot.tokens {
        token(&mut view, watched)?;
    }
    // How far a list is held: through its last row when there are more.
    fn end<T, K>(list: &ListJson<T>, key: impl Fn(&T) -> Result<K>) -> Result<Option<K>> {
        match list.edges.last() {
            Some(edge) if list.page_info.has_next_page => key(&edge.node).map(Some),
            _ => Ok(None),
        }
    }
    if let Some(list) = &snapshot.holdings {
        for row in list.edges.iter().map(|edge| &edge.node) {
            token(&mut view, &row.token)?;
            let holding = Holding {
                own: raw_amount(&row.own)?,
                held_for_others: raw_amount(&row.held_for_others)?,
                held_for_me: raw_amount(&row.held_for_me)?,
                state: State::from_u8(row.state).ok_or_else(|| query_error("bad state"))?,
            };
            // A record with nothing in it but offers, or escrows kept at
            // zero, is no holding.
            if holding != Holding::default() {
                view.holdings.insert(row.token_id, holding);
            }
            for e in &row.claimable {
                view.escrows.insert(
                    (row.token_id, Addr::escrow(account_value(&e.trustee)?, me, e.kind)),
                    Escrow { amount: raw_amount(&e.amount)?, settings: e.settings, ..Escrow::default() },
                );
            }
        }
        view.reach.holdings = end(list, |row| Ok(row.token_id))?;
    }
    fn escrows(view: &mut View, list: &Option<ListJson<EscrowJson>>) -> Result<()> {
        for row in list.iter().flat_map(|list| &list.edges).map(|edge| &edge.node) {
            token(view, &row.token)?;
            view.escrows.insert(
                (row.token_id, row.addr()?),
                Escrow {
                    amount: raw_amount(&row.amount)?,
                    settings: row.settings,
                    memo: row.memo.clone(),
                    data: bytes_from_hex(&row.data).ok_or_else(|| query_error("bad data"))?,
                },
            );
        }
        Ok(())
    }
    escrows(&mut view, &snapshot.held_for_me)?;
    escrows(&mut view, &snapshot.waiting_for_me)?;
    escrows(&mut view, &snapshot.waiting_from_me)?;
    if let Some(list) = &snapshot.held_for_me {
        view.reach.held = end(list, |row| Ok(held_key(row.token_id, &row.addr()?)))?;
    }
    if let Some(list) = &snapshot.waiting_for_me {
        view.reach.waiting_for_me = end(list, |row| {
            let addr = row.addr()?;
            Ok((row.token_id, addr.trustee, addr.tag))
        })?;
    }
    if let Some(list) = &snapshot.waiting_from_me {
        view.reach.waiting_from_me = end(list, |row| {
            let addr = row.addr()?;
            Ok((row.token_id, addr.beneficiary, addr.tag))
        })?;
    }
    Ok(view)
}

/// A tag as text: empty for none, else 32 hex digits.
pub fn tag_text(tag: u128) -> String {
    if tag == 0 {
        String::new()
    } else {
        format!("{tag:032x}")
    }
}

pub fn tag_value(text: &str) -> Option<u128> {
    if text.is_empty() {
        return Some(0);
    }
    if text.len() != 32 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u128::from_str_radix(text, 16).ok().filter(|tag| *tag != 0)
}

/// The tag of a waiting transfer, as a page hands it back.
pub fn pending_tag(text: &str) -> Result<String> {
    match tag_value(text) {
        Some(tag) if tag != 0 => Ok(tag_text(tag)),
        _ => Err(query_error("not a waiting transfer")),
    }
}

#[derive(Deserialize)]
struct TokenData {
    token: Option<TokenJson>,
}

pub fn token_from_json(json: &str) -> Result<Option<(u32, TokenInfo)>> {
    let data: TokenData = data(json)?;
    data.token.map(|token| token.info()).transpose()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TokenBySymbolData {
    token_by_symbol: Option<TokenJson>,
}

pub fn token_by_symbol_from_json(json: &str) -> Result<Option<(u32, TokenInfo)>> {
    let data: TokenBySymbolData = data(json)?;
    data.token_by_symbol.map(|token| token.info()).transpose()
}

#[derive(Deserialize)]
struct TokensData {
    tokens: Vec<Option<TokenJson>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OwnedJson {
    token: TokenJson,
    ownership_pending: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OwnedData {
    owned_tokens: ListJson<OwnedJson>,
}

/// A token on its owner's page.
pub struct OwnedToken {
    pub id: u32,
    pub info: TokenInfo,
    pub ownership_pending: bool,
}

/// A page of the tokens an account owns, by number, and whether the
/// account owns more after it. The cursor for the next page is the
/// number of the last token here.
pub struct OwnedPage {
    pub tokens: Vec<OwnedToken>,
    pub more: bool,
}

pub fn owned_page_from_json(json: &str) -> Result<OwnedPage> {
    let data: OwnedData = data(json)?;
    let tokens = data
        .owned_tokens
        .edges
        .iter()
        .map(|edge| {
            let (id, info) = edge.node.token.info()?;
            Ok(OwnedToken { id, info, ownership_pending: edge.node.ownership_pending })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(OwnedPage { tokens, more: data.owned_tokens.page_info.has_next_page })
}

/// The tokens of a page, for a caller that shows one page and no more.
pub fn owned_from_json(json: &str) -> Result<Vec<OwnedToken>> {
    Ok(owned_page_from_json(json)?.tokens)
}

/// The tokens of the answer that exist, with their details.
pub fn tokens_from_json(json: &str) -> Result<Vec<(u32, TokenInfo)>> {
    let data: TokensData = data(json)?;
    data.tokens.iter().flatten().map(|token| token.info()).collect()
}

// ---------------------------------------------------------------------
// Keeping the view current

/// The events of this service among the bodies of one message of a
/// block's events, in order. Bodies of other services, and bodies that
/// are not an event of this one, are passed over. `None`: the view
/// already covers `block` (it was read at that block or a later one, or
/// has moved on to a later block).
///
/// A block's events come in one message or in several, a transaction at
/// a time: a later part of the block the view has come to is taken like
/// the first.
pub fn block_events(view: &View, block: u32, bodies: &[Vec<u8>]) -> Option<Vec<Event>> {
    if !view.takes(block) {
        return None;
    }
    let service = tokens2::SERVICE.value;
    Some(
        bodies
            .iter()
            .filter_map(|body| events::unpack_body(body))
            .filter(|(emitter, _)| *emitter == service)
            .map(|(_, event)| event)
            .collect(),
    )
}

/// Applies one block's event bodies to the view. `false`: the view could
/// not have been complete; start again. A block the view already covers
/// changes nothing.
pub fn apply_bodies(view: &mut View, block: u32, bodies: &[Vec<u8>]) -> bool {
    match block_events(view, block, bodies) {
        Some(events) => view.apply_block(block, &events),
        None => true,
    }
}

// ---------------------------------------------------------------------
// For a home page (`host:home/view`): what happened, and a card

/// The app whose page may read the user's wallet through this plugin
/// without being asked about: the network's home page, the app `www`.
/// This is the one place the name is written.
pub const HOME_PAGE_APP: &str = "www";

/// The app of the network's resource service, which sells the fuel a
/// transaction runs on. Its plugin deposits for the user without the user
/// being asked each time (it refills fuel as it runs low, and buys fuel
/// for another account when the user says so in its own pages), as it
/// could with the service this one replaces. An app of the network's is
/// named here when it is moved over to this service.
pub const RESOURCE_APP: &str = "vserver";

/// Where a notice or the card leads: the wallet.
const WALLET_PATH: &str = "/";

/// Something to tell the user. Mirrors the WIT `notice` of `host:home`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub title: String,
    pub text: String,
    pub link: String,
}

/// How a token is called: its symbol if it has one (an account number,
/// 0 for none), otherwise its number.
pub fn token_label(id: u32, symbol: u64) -> String {
    if symbol == 0 {
        format!("Token #{id}")
    } else {
        account_name(symbol).to_ascii_uppercase()
    }
}

/// The decimal places and the label of every token the view holds. A
/// view forgets a token nothing of the user's mentions any more, so a
/// notice about the event that ended the mention needs them from before.
pub fn precisions(view: &View) -> BTreeMap<u32, (u8, String)> {
    view.tokens
        .iter()
        .map(|(id, info)| (*id, (info.precision, token_label(*id, info.symbol))))
        .collect()
}

/// What to tell `me` about one block's events: only what somebody else
/// did that concerns them. An event that echoes what `me` did themselves
/// tells them nothing new and gives no notice. The events do not say who
/// acted, so that is decided by `me`'s part in the event: where it is
/// certain somebody else acted, there is a notice.
pub fn notices(me: u64, precisions: &BTreeMap<u32, (u8, String)>, events: &[Event]) -> Vec<Notice> {
    let amount = |token: u32, raw: u64| match precisions.get(&token) {
        Some((places, label)) => format!("{} {label}", decimal::format(raw, *places)),
        None => format!("{} of token #{token}", decimal::format(raw, 0)),
    };
    let notice = |title: String, memo: &str| Notice {
        title,
        text: memo.to_string(),
        link: WALLET_PATH.to_string(),
    };
    let mut told = Vec::new();
    if me == 0 {
        return told;
    }
    for event in events {
        match event {
            Event::Transferred { token, from, to, amount: raw, memo, .. } => {
                let what = amount(*token, *raw);
                // Sent to me, and waiting for me to accept.
                if to.is_pending() && to.beneficiary == me && to.trustee != me {
                    let by = account_name(to.trustee);
                    told.push(notice(format!("{by} sent you {what}"), memo));
                }
                // Sent to me, and in my balance. (What I move there
                // myself comes from an address I am a party of.)
                else if to.is_own() && to.trustee == me && from.trustee != me && from.beneficiary != me {
                    let by = account_name(from.trustee);
                    told.push(notice(format!("You received {what} from {by}"), memo));
                }
                // What I sent and was waiting: accepted by its receiver.
                else if from.is_pending() && from.trustee == me && to.is_own() && to.trustee == from.beneficiary {
                    let by = account_name(from.beneficiary);
                    told.push(notice(format!("{by} accepted {what}"), ""));
                }
                // What was waiting for me went back to its sender. (If
                // I sent it back, I know; the event does not say who did.)
                // Not told: it would be told to the one who did it too.
                //
                // A custodian put something into, or took something out
                // of, what it holds for me.
                else if !to.is_own() && !to.is_pending() && to.beneficiary == me && to.trustee != me
                    && from.trustee != me && from.beneficiary != me
                {
                    let by = account_name(to.trustee);
                    told.push(notice(format!("{by} now holds {what} more for you"), memo));
                } else if !from.is_own() && !from.is_pending() && from.beneficiary == me && from.trustee != me
                    && !(to.is_own() && to.trustee == me)
                {
                    let by = account_name(from.trustee);
                    told.push(notice(format!("{by} took {what} from what it held for you"), memo));
                }
            }
            // Recalled by the token's issuer from somewhere I am part of.
            Event::Recalled { token, from, amount: raw, memo, .. } => {
                let what = amount(*token, *raw);
                let title = if from.is_own() && from.trustee == me {
                    format!("The issuer recalled {what} from you")
                } else if !from.is_own() && from.beneficiary == me {
                    format!("The issuer recalled {what} that {} held for you", account_name(from.trustee))
                } else if !from.is_own() && from.trustee == me {
                    format!("The issuer recalled {what} that you held for {}", account_name(from.beneficiary))
                } else {
                    continue;
                };
                told.push(notice(title, memo));
            }
            _ => {}
        }
    }
    told
}

/// The app's card on a home page. Mirrors the WIT `card` of `host:home`;
/// a line is (label, value).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub title: String,
    pub lines: Vec<(String, String)>,
    pub link: String,
}

/// The most balances a card lists.
pub const CARD_BALANCES: usize = 5;

/// A decimal amount with its whole part in groups of three: "1,204.5000".
pub fn grouped(amount: &str) -> String {
    let (whole, rest) = match amount.find('.') {
        Some(dot) => amount.split_at(dot),
        None => (amount, ""),
    };
    let mut text = String::with_capacity(amount.len() + whole.len() / 3);
    for (i, digit) in whole.chars().enumerate() {
        if i != 0 && (whole.len() - i) % 3 == 0 {
            text.push(',');
        }
        text.push(digit);
    }
    text + rest
}

/// The card: the first few balances that are not empty, by token number,
/// and how many transfers wait for the user to accept.
pub fn card(view: &View) -> Card {
    let mut lines: Vec<(String, String)> = view
        .holdings
        .iter()
        .filter(|(_, h)| h.own != 0)
        .take(CARD_BALANCES)
        .map(|(token, h)| {
            let (places, label) = match view.tokens.get(token) {
                Some(info) => (info.precision, token_label(*token, info.symbol)),
                None => (0, token_label(*token, 0)),
            };
            (label, grouped(&decimal::format(h.own, places)))
        })
        .collect();
    let waiting = view
        .escrows
        .keys()
        .filter(|(_, addr)| addr.is_pending() && addr.beneficiary == view.me)
        .count();
    if waiting != 0 {
        lines.push(("Waiting for you".to_string(), waiting.to_string()));
    }
    Card { title: "Tokens".to_string(), lines, link: WALLET_PATH.to_string() }
}

// ---------------------------------------------------------------------
// What the wallet shows. These mirror the records of the WIT `types`
// interface, which exist only in the component's bindings.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenDetails {
    pub id: u32,
    pub precision: u8,
    pub symbol: String,
    pub unrecallable: bool,
    pub issued: String,
    pub burned: String,
    pub max_issued: String,
    pub icon_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BalanceLine {
    pub token_id: u32,
    pub amount: String,
    pub held_for_me: String,
    pub held_for_others: String,
    pub state: State,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingLine {
    pub token_id: u32,
    pub creditor: String,
    pub debitor: String,
    pub amount: String,
    pub memo: String,
    pub tag: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldLine {
    pub custodian: String,
    pub account: String,
    pub token_id: u32,
    pub amount: String,
    pub kind: u8,
    /// Which of several escrows between the same two accounts; empty for
    /// the one without a tag.
    pub tag: String,
    pub withdrawable: bool,
    pub whole_only: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WalletData {
    pub user: String,
    pub block: u32,
    /// The block the view was read at, and how many movements that name
    /// the user it has taken since (`View::since`, `View::moves`).
    pub since: u32,
    pub moves: u32,
    pub tokens: Vec<TokenDetails>,
    pub balances: Vec<BalanceLine>,
    /// Transfers that wait, either way.
    pub pending: Vec<PendingLine>,
    /// What others hold for the user, other than waiting transfers.
    pub held_for_me: Vec<HeldLine>,
    /// Whether the user has more of each list than is here. A wallet is
    /// started with the first rows of each (`tokens2_core::view::PAGE`),
    /// and what is past them is neither shown nor counted.
    pub more_balances: bool,
    pub more_pending: bool,
    pub more_held: bool,
}

/// A line of what the user holds, for another app to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserBalanceLine {
    pub token_id: u32,
    pub balance: String,
    pub symbol: String,
    pub precision: u8,
    pub icon_hash: String,
}

/// What the user can spend, a line per token they hold some of. A token
/// they hold none of (one they only chose to accept, or of which
/// something only waits or is held for them) is not a balance to show.
pub fn user_balances(wallet: &WalletData) -> Vec<UserBalanceLine> {
    wallet
        .balances
        .iter()
        .filter(|b| b.amount.bytes().any(|c| c.is_ascii_digit() && c != b'0'))
        .filter_map(|b| {
            let token = wallet.tokens.iter().find(|t| t.id == b.token_id)?;
            Some(UserBalanceLine {
                token_id: b.token_id,
                balance: b.amount.clone(),
                symbol: token.symbol.clone(),
                precision: token.precision,
                icon_hash: token.icon_hash.clone(),
            })
        })
        .collect()
}

#[derive(Deserialize)]
struct OneHoldingJson {
    own: String,
    token: Option<TokenJson>,
}

#[derive(Deserialize)]
struct HoldingData {
    holding: Option<OneHoldingJson>,
}

/// What the user can spend of the token an answer to [`holding_query`]
/// is about: the line [`user_balances`] has for that token. `None`: the
/// user holds none of it.
pub fn user_balance_from_json(json: &str) -> Result<Option<UserBalanceLine>> {
    let data: HoldingData = data(json)?;
    let Some((holding, token)) = data.holding.and_then(|holding| holding.token.map(|token| (holding.own, token)))
    else {
        return Ok(None);
    };
    let own = raw_amount(&holding)?;
    if own == 0 {
        return Ok(None);
    }
    let (id, info) = token.info()?;
    let details = token_details(id, &info);
    Ok(Some(UserBalanceLine {
        token_id: id,
        balance: decimal::format(own, info.precision),
        symbol: details.symbol,
        precision: details.precision,
        icon_hash: details.icon_hash,
    }))
}

pub fn token_details(id: u32, info: &TokenInfo) -> TokenDetails {
    let amount = |raw| decimal::format(raw, info.precision);
    TokenDetails {
        id,
        precision: info.precision,
        symbol: account_name(info.symbol),
        unrecallable: info.flags & token_flag::UNRECALLABLE != 0,
        issued: amount(info.issued),
        burned: amount(info.burned),
        max_issued: amount(info.max_issued),
        icon_hash: info.icon.as_ref().map(|hash| to_hex(hash)).unwrap_or_default(),
    }
}

/// The wallet a view shows. An amount is written with its token's
/// decimal places; the view holds the details of every token it
/// mentions once the missing ones have been supplied.
pub fn wallet(view: &View) -> WalletData {
    let amount = |token: u32, raw: u64| {
        decimal::format(raw, view.tokens.get(&token).map_or(0, |info| info.precision))
    };
    WalletData {
        user: account_name(view.me),
        block: view.block,
        since: view.since,
        moves: view.moves,
        tokens: view.tokens.iter().map(|(id, info)| token_details(*id, info)).collect(),
        balances: view
            .holdings
            .iter()
            .map(|(token, h)| BalanceLine {
                token_id: *token,
                amount: amount(*token, h.own),
                held_for_me: amount(*token, h.held_for_me),
                held_for_others: amount(*token, h.held_for_others),
                state: h.state,
            })
            .collect(),
        pending: view
            .escrows
            .iter()
            .filter(|((_, addr), _)| addr.is_pending())
            .map(|((token, addr), e)| PendingLine {
                token_id: *token,
                creditor: account_name(addr.trustee),
                debitor: account_name(addr.beneficiary),
                amount: amount(*token, e.amount),
                memo: e.memo.clone(),
                tag: tag_text(addr.tag),
            })
            .collect(),
        held_for_me: view
            .escrows
            .iter()
            .filter(|((_, addr), _)| !addr.is_pending() && addr.beneficiary == view.me)
            .map(|((token, addr), e)| HeldLine {
                custodian: account_name(addr.trustee),
                account: account_name(addr.beneficiary),
                token_id: *token,
                amount: amount(*token, e.amount),
                kind: addr.kind,
                tag: tag_text(addr.tag),
                withdrawable: claimable(e.settings),
                whole_only: e.settings & setting::PARTIAL == 0,
            })
            .collect(),
        more_balances: view.reach.holdings.is_some(),
        more_pending: view.reach.waiting_for_me.is_some() || view.reach.waiting_from_me.is_some(),
        // Held for the user are the escrows with rows of their own and
        // those kept in the records.
        more_held: view.reach.held.is_some() || view.reach.holdings.is_some(),
    }
}

// ---------------------------------------------------------------------
// History

/// What a stored movement was, from the two addresses it moved between.
/// `kind` is `tokens2_core::events::Event::index`.
///
/// The ledger records where funds went, not who moved them, and the
/// names say no more than that:
/// - `transferred`: balance to balance.
/// - `credited`: into a transfer that waits (its sender holds it for its
///   receiver); `debited`: out of one, to its receiver; `returned`: out
///   of one, back to its sender.
/// - `fueled`: into the fuel a resource service holds for an account.
///   `fuel-used`: out of it, to anywhere but that account's own balance.
///   `fuel-returned`: into it from the service's own balance (the service
///   gave back part of a price it took).
/// - `held`: a balance to an escrow. `released`: an escrow to a balance
///   (a waiting transfer passed on to a third account is one of these).
/// - `moved`: escrow to escrow.
/// A page words an entry from this and the two addresses.
pub fn describe(kind: u8, from: (&str, &str, u8), to: (&str, &str, u8)) -> Option<&'static str> {
    let own = |a: (&str, &str, u8)| a.0 == a.1 && a.2 == kind::NONE;
    let pending = |a: (&str, &str, u8)| a.2 == kind::PENDING;
    let fuel = |a: (&str, &str, u8)| a.2 == kind::FUEL;
    Some(match kind {
        2 => "minted",
        3 => "burned",
        4 => "recalled",
        5 => {
            // Fuel is what a network's resource service holds for an
            // account to pay for that account's transactions with. Into
            // it, from anywhere else: fuel was bought or given. Out of it,
            // other than back to the balance of the account it was held
            // for: it was used (the service took its price). Into it out
            // of the service's own balance: the service gave some back.
            if fuel(to) && own(from) && from.0 == to.0 {
                "fuel-returned"
            } else if fuel(to) && !fuel(from) {
                "fueled"
            } else if fuel(from) && !(own(to) && to.0 == from.1) {
                "fuel-used"
            } else if pending(to) {
                "credited"
            } else if pending(from) && own(to) && to.0 == from.1 {
                "debited"
            } else if pending(from) && own(to) && to.0 == from.0 {
                "returned"
            } else if own(from) && own(to) {
                "transferred"
            } else if own(from) {
                "held"
            } else if own(to) {
                "released"
            } else {
                "moved"
            }
        }
        _ => return None,
    })
}

/// What a movement did to `me`'s own balance, the one figure a person
/// spends from: "incoming" if it arrived there, "outgoing" if it left
/// there, "neither" if it was between other places (an escrow filled
/// from somebody else's balance, a waiting transfer accepted by its
/// receiver as its sender sees it).
pub fn effect_on(me: &str, from: (&str, &str, u8), to: (&str, &str, u8)) -> &'static str {
    let own = |a: (&str, &str, u8)| a.0 == me && a.1 == me && a.2 == kind::NONE;
    if own(to) {
        "incoming"
    } else if own(from) {
        "outgoing"
    } else {
        "neither"
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BlockJson {
    block_time: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ActivityJson {
    block: Option<BlockJson>,
    token_id: u32,
    kind: u8,
    a: String,
    b: String,
    c: String,
    d: String,
    from_kind: u8,
    to_kind: u8,
    amount: String,
    memo: String,
}

#[derive(Deserialize)]
struct EdgeJson {
    cursor: serde_json::Value,
    node: ActivityJson,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageInfoJson {
    has_previous_page: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HistoryJson {
    edges: Vec<EdgeJson>,
    page_info: PageInfoJson,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HistoryData {
    history: HistoryJson,
    head_block: u32,
}

/// A page of history as the service answered: oldest first, and the
/// block it was read at.
pub struct RawHistory(HistoryJson, u32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityLine {
    pub cursor: String,
    pub kind: String,
    pub token_id: u32,
    /// Where the funds were: `from_holder` held them for `from_owner`
    /// (the same account twice: its own balance). Empty for minted.
    pub from_holder: String,
    pub from_owner: String,
    /// Where they went, likewise. Empty for burned and recalled.
    pub to_holder: String,
    pub to_owner: String,
    /// "incoming", "outgoing" or "neither": see `effect_on`.
    pub effect: &'static str,
    pub amount: String,
    pub memo: String,
    pub time: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityPageData {
    pub items: Vec<ActivityLine>,
    pub next: String,
    /// The block the page was read at: the history is complete up to it.
    pub block: u32,
}

pub fn history_from_json(json: &str) -> Result<RawHistory> {
    let data: HistoryData = data(json)?;
    Ok(RawHistory(data.history, data.head_block))
}

impl RawHistory {
    /// The tokens the page mentions, each once: their decimal places
    /// are needed to write the amounts.
    pub fn token_ids(&self) -> Vec<u32> {
        let mut ids: Vec<u32> = self.0.edges.iter().map(|edge| edge.node.token_id).collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// The page, newest first, as `me` reads it. `precisions` gives each
    /// token's decimal places; an amount of a token not listed is
    /// written whole.
    pub fn page(self, me: &str, precisions: &BTreeMap<u32, u8>) -> Result<ActivityPageData> {
        let mut items = Vec::with_capacity(self.0.edges.len());
        for edge in self.0.edges.into_iter().rev() {
            let node = edge.node;
            let precision = precisions.get(&node.token_id).copied().unwrap_or(0);
            let cursor = match edge.cursor {
                serde_json::Value::String(text) => text,
                other => other.to_string(),
            };
            let from = (node.a.as_str(), node.b.as_str(), node.from_kind);
            let to = (node.c.as_str(), node.d.as_str(), node.to_kind);
            let kind = describe(node.kind, from, to).unwrap_or("unknown");
            let effect = effect_on(me, from, to);
            items.push(ActivityLine {
                cursor,
                kind: kind.to_string(),
                token_id: node.token_id,
                from_holder: node.a.clone(),
                from_owner: node.b.clone(),
                to_holder: node.c.clone(),
                to_owner: node.d.clone(),
                effect,
                amount: decimal::format(raw_amount(&node.amount)?, precision),
                memo: node.memo,
                time: node.block.and_then(|block| block.block_time).unwrap_or_default(),
            });
        }
        // Older entries remain exactly when the service says a page
        // comes before this one; it continues from the oldest shown.
        let next = match items.last() {
            Some(oldest) if self.0.page_info.has_previous_page => oldest.cursor.clone(),
            _ => String::new(),
        };
        Ok(ActivityPageData { items, next, block: self.1 })
    }
}

#[cfg(test)]
mod tests;

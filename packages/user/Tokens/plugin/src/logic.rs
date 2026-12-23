//! Everything the plugin does that needs no host: the text of its
//! queries, reading their answers into a `View`, applying events to it,
//! and turning it into what the wallet shows. Tested natively.

use crate::errors::ErrorType;
use psibase::AccountNumber;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use std::collections::BTreeMap;
use tokens_core::events::{self, Event};
use tokens_core::ledger::{claimable, held_key, mine_key, Addr, Row, RowKey};
use tokens_core::view::{TokenInfo, View, PAGE};
use tokens_core::{decimal, kind, orders, proxy, terms, token_flag, State};

/// The token service's account name, and its site.
pub const SERVICE: &str = "tokens";
/// The most tokens one query names, and the largest page of history.
pub const MAX_IDS: usize = 100;
pub const DEFAULT_PAGE: u32 = 50;

/// The account of the network's billing service, which holds each
/// account's prepaid fuel as an escrow of a kind of its own. The token
/// service knows nothing of fuel; the wallet tells that one escrow apart
/// by (this trustee, [`FUEL_KIND`]) to word it and to leave its use out
/// of the history.
pub const BILLING_SERVICE: &str = "vserver";
/// The kind the billing service holds an account's fuel under: its own
/// declaration's, and no kind of the token service.
pub const FUEL_KIND: u8 = psibase::services::virtual_server::KIND_FUEL.value();

/// Whether an address is the fuel the billing service holds for an
/// account.
pub fn is_fuel(trustee: &str, kind: u8) -> bool {
    kind == FUEL_KIND && trustee == BILLING_SERVICE
}

type Result<T> = core::result::Result<T, ErrorType>;

pub(crate) fn query_error(message: impl ToString) -> ErrorType {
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

/// Whether two texts name the same account: by NUMBER (a record holds an
/// account as the text of its number, `#...` for a hashed one; a person
/// is signed in under, and types, a spelling). A text that is no
/// account's is the same as nothing but another empty text.
pub fn same_account(a: &str, b: &str) -> bool {
    let number = |text: &str| text.parse::<AccountNumber>().map_or(0, |n| n.value);
    let (x, y) = (number(a), number(b));
    x == y && (x != 0 || (a.is_empty() && b.is_empty()))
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
    if memo.len() > tokens_core::MAX_MEMO {
        return Err(ErrorType::MemoTooLong);
    }
    Ok(())
}

pub fn check_precision(precision: u8) -> Result<()> {
    if precision > tokens_core::MAX_PRECISION {
        return Err(ErrorType::BadPrecision);
    }
    Ok(())
}

// ---------------------------------------------------------------------
// Icons

/// The largest image the wallet takes as an icon, in bytes: the token
/// service's own limit (`tokens_core::MAX_ICON_BYTES`, held on chain by
/// what the content store says the file's size is), said here before
/// anything is stored. The type rule below is the plugin's alone.
pub const MAX_ICON_SIZE: usize = tokens_core::MAX_ICON_BYTES as usize;

/// The kinds of image the wallet takes as an icon.
pub fn check_icon_type(mime: &str) -> Result<()> {
    match mime.trim().to_ascii_lowercase().as_str() {
        "image/png" | "image/jpeg" | "image/webp" => Ok(()),
        _ => Err(ErrorType::IconType(mime.to_string())),
    }
}

/// What a person may upload as an icon: png, jpeg or webp, not empty, at
/// most [`MAX_ICON_SIZE`] bytes.
pub fn check_icon(image: &[u8], mime: &str) -> Result<()> {
    if image.is_empty() {
        return Err(ErrorType::IconEmpty);
    }
    if image.len() > MAX_ICON_SIZE {
        return Err(ErrorType::IconTooLarge);
    }
    check_icon_type(mime)
}

/// The handle the content store gives a file of these bytes (the Files
/// app's rule, `psibase::files_format`): what `setIcon` is sent after the
/// image is stored.
pub fn icon_handle(image: &[u8]) -> tokens_core::Handle {
    psibase::package_handle(image).to_bytes()
}

/// A handle from the text a query answers it as (`Token.icon`).
pub fn handle_from_text(text: &str) -> Option<tokens_core::Handle> {
    psibase::package_handle_from_text(text)
}

// ---------------------------------------------------------------------
// The text of the queries

const TOKEN_FIELDS: &str =
    "id precision flags proxies mayProxy cancelled issuer issued retired maxIssued icon name";

const ROW_FIELDS: &str = "tokenId trustee beneficiary kind tag amount terms orders";

/// One of the two lists of an account that a view is started from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
    /// The rows the account is the beneficiary of: its own balances, what
    /// is held for it, the transfers that wait for it.
    Mine,
    /// The rows the account is the trustee of for somebody else: what it
    /// holds for others, the transfers it sent that wait.
    HeldByMe,
}

impl List {
    pub const ALL: [List; 2] = [List::Mine, List::HeldByMe];

    /// The service's root field for the list.
    pub fn field(self) -> &'static str {
        match self {
            List::Mine => "mine",
            List::HeldByMe => "heldByMe",
        }
    }
}

/// A page of one list: `first` rows from its start, or after a cursor,
/// each with its token's details, and whether there are more.
fn list(list: List, user: &AccountNumber, first: u32, after: Option<&str>) -> String {
    let after = after
        .map(|cursor| format!(", after: \"{cursor}\""))
        .unwrap_or_default();
    format!(
        "{}(user: \"{user}\", first: {first}{after}) {{ edges {{ node {{ {ROW_FIELDS} token {{ {TOKEN_FIELDS} }} }} }} \
         pageInfo {{ hasNextPage }} }}",
        list.field(),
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
/// two lists and the watched tokens, read at one block. `user` is a
/// signed-in account's name; `None` asks for what is public, which is the
/// watched tokens.
pub fn snapshot_query(user: Option<&str>, watch: &[u32]) -> Result<String> {
    let watched = format!("tokens(ids: {}) {{ {TOKEN_FIELDS} }}", id_list(watch));
    Ok(match user {
        Some(user) => {
            let user = account(user)?;
            let lists: Vec<String> = List::ALL
                .iter()
                .map(|which| list(*which, &user, PAGE as u32, None))
                .collect();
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
    let end = match which {
        List::Mine => view.reach.mine,
        List::HeldByMe => view.reach.held,
    };
    end.map(|key| row_cursor(&key))
}

/// A row's key in one of its two accounts' lists as the service writes a
/// cursor: `token/account/kind/tag`, the account being the OTHER one of
/// the address (the trustee in `mine`, the beneficiary in `heldByMe`); the tag in decimal digits, 0 for none.
pub fn row_cursor((token, other, kind, tag): &RowKey) -> String {
    format!("{token}/{}/{kind}/{tag}", AccountNumber::new(*other))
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
    Ok(format!(
        "query {{ {} headBlock }}",
        list(which, &user, page_size(first), Some(after))
    ))
}

/// A page of what `trustee` holds for `user` within ONE token: `first`
/// rows after `after` (a cursor [`held_through`] gave, or the last row's
/// key of the page before; empty: from the start). An account's own
/// balance and its own pockets are the ones it holds for itself (`trustee`
/// = `user`). With it, the block the page is read at. The same shape as
/// [`list_page_query`] gives for [`List::Mine`]: read the answer with
/// [`list_page_from_json`].
pub fn mine_within_query(
    user: &str,
    token: u32,
    trustee: &str,
    first: u32,
    after: &str,
) -> Result<String> {
    let user = account(user)?;
    let trustee = account(trustee)?;
    let plain = |b: u8| b.is_ascii_digit() || b.is_ascii_lowercase() || b == b'-' || b == b'/';
    if after.len() > 80 || !after.bytes().all(plain) {
        return Err(ErrorType::BadCursor(after.to_string()));
    }
    let after = if after.is_empty() {
        String::new()
    } else {
        format!(", after: \"{after}\"")
    };
    Ok(format!(
        "query {{ mine(user: \"{user}\", tokenId: {token}, trustee: \"{trustee}\", first: {}{after}) \
         {{ edges {{ node {{ {ROW_FIELDS} token {{ {TOKEN_FIELDS} }} }} }} pageInfo {{ hasNextPage }} }} headBlock }}",
        page_size(first),
    ))
}

/// What the wallet says before the user deposits with a custodian, or
/// takes back from it: of the escrow without a tag that `custodian` holds,
/// or would hold, for the user under one of its kinds.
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
    /// The token's issuer has frozen the escrow: nothing goes in and
    /// nothing comes out until it is unfrozen.
    pub frozen: bool,
    /// What is held for the user there now, as the token writes amounts.
    pub held: String,
    /// The escrow's terms as the service keeps them (`tokens_core::terms`):
    /// the row's if there is one, else the custodian's offer; none if
    /// neither. What a deposit states that it expects.
    pub terms: Option<u8>,
}

/// One query for [`Custody`]: what `custodian` offers for the kind, the
/// escrow without a tag it holds for `user`, and the token's precision.
/// Only a kind a trustee gives its own meaning (16 and up): the others
/// are the token rule's own (a transfer that waits, unissued, retired) and
/// nobody deposits into them by hand. Read the answer with
/// [`custody_from_json`].
pub fn custody_query(user: &str, token: u32, custodian: &str, kind: u8) -> Result<String> {
    let user = account(user)?;
    let custodian = account(custodian)?;
    if kind < kind::FIRST_FREE {
        return Err(query_error(format!(
            "{kind} is not a kind a custodian holds deposits under"
        )));
    }
    if user == custodian {
        return Err(query_error("an account is not its own custodian"));
    }
    Ok(format!(
        "query {{ offer(tokenId: {token}, account: \"{custodian}\", kind: {kind}) \
         address(tokenId: {token}, trustee: \"{custodian}\", beneficiary: \"{user}\", kind: {kind}, tag: \"0\") {{ amount terms orders }} \
         token(tokenId: {token}) {{ precision }} }}"
    ))
}

#[derive(Deserialize)]
struct CustodyRowJson {
    #[serde(deserialize_with = "digits")]
    amount: String,
    terms: u8,
    orders: u8,
}

#[derive(Deserialize)]
struct CustodyTokenJson {
    precision: u8,
}

#[derive(Deserialize)]
struct CustodyData {
    offer: Option<u8>,
    address: Option<CustodyRowJson>,
    token: Option<CustodyTokenJson>,
}

/// The terms are the escrow's own where there is one, and the offer's
/// where there is none: that is the service's rule. An escrow that exists
/// takes its beneficiary's deposit whatever its trustee offers now; with
/// none, the offer opens one on the offer's terms; with neither, nothing
/// can be deposited and nothing is held. A frozen escrow takes nothing and
/// gives nothing up.
pub fn custody_from_json(json: &str) -> Result<Custody> {
    let data: CustodyData = data(json)?;
    let precision = data
        .token
        .ok_or_else(|| query_error("no such token"))?
        .precision;
    let held = match &data.address {
        Some(row) => raw_amount(&row.amount)?,
        None => 0,
    };
    let frozen = data
        .address
        .as_ref()
        .is_some_and(|row| row.orders & orders::FROZEN != 0);
    let terms = data.address.as_ref().map(|row| row.terms).or(data.offer);
    Ok(Custody {
        takes_deposits: terms.is_some() && !frozen,
        withdrawable: terms.is_some_and(claimable),
        whole_only: terms.is_some_and(|terms| terms & terms::ALL_OR_NOTHING != 0),
        opened: data.address.is_some(),
        frozen,
        held: decimal::format(held, precision),
        terms,
    })
}

/// The user's own balance of one token, by its key, with the token.
pub fn balance_query(user: &str, token: u32) -> Result<String> {
    let user = account(user)?;
    Ok(format!(
        "query {{ address(tokenId: {token}, trustee: \"{user}\", beneficiary: \"{user}\", kind: 0, tag: \"0\") \
         {{ amount token {{ {TOKEN_FIELDS} }} }} }}"
    ))
}

/// One address of a token, as its trustee, its beneficiary and the token's
/// issuer may read it: for the issuer's page, before it takes from an
/// address or freezes it. Read the answer with [`address_from_json`].
pub fn address_query(token: u32, addr: &Addr) -> String {
    format!(
        "query {{ address(tokenId: {token}, trustee: \"{}\", beneficiary: \"{}\", kind: {}, tag: \"{}\") \
         {{ amount terms orders }} token(tokenId: {token}) {{ precision }} }}",
        AccountNumber::new(addr.trustee),
        AccountNumber::new(addr.beneficiary),
        addr.kind,
        addr.tag
    )
}

/// What is at an address: the amount as the token writes it, and its row's
/// bits. An address with no row holds nothing and is not frozen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AddressData {
    pub amount: String,
    /// There is a row there.
    pub exists: bool,
    pub frozen: bool,
    pub terms: u8,
    pub orders: u8,
}

pub fn address_from_json(json: &str) -> Result<AddressData> {
    let data: CustodyData = data(json)?;
    let precision = data
        .token
        .ok_or_else(|| query_error("no such token"))?
        .precision;
    Ok(match data.address {
        Some(row) => AddressData {
            amount: decimal::format(raw_amount(&row.amount)?, precision),
            exists: true,
            frozen: row.orders & orders::FROZEN != 0,
            terms: row.terms,
            orders: row.orders,
        },
        None => AddressData {
            amount: decimal::format(0, precision),
            ..AddressData::default()
        },
    })
}

/// An address as a page names it: two account names, a kind and a tag
/// (0 for none). Unissued and retired are the token's own and are not
/// named here.
pub fn address(trustee: &str, beneficiary: &str, kind: u8, tag: u64) -> Result<Addr> {
    let addr = Addr {
        trustee: account(trustee)?.value,
        beneficiary: account(beneficiary)?.value,
        kind,
        tag,
    };
    if addr.is_of_token() || (addr.tag != 0 && addr.kind == kind::NONE) {
        return Err(query_error("not an address"));
    }
    Ok(addr)
}

pub fn token_query(id: u32) -> String {
    format!("query {{ token(tokenId: {id}) {{ {TOKEN_FIELDS} }} }}")
}

/// A token's public totals (gofractally/psibase#2470), with its decimal
/// places to write the amounts by.
pub fn token_stats_query(id: u32) -> String {
    format!(
        "query {{ tokenStats(tokenId: {id}) {{ transfers volume custodyMoves custodyVolume holders issued retired day }} \
         token(tokenId: {id}) {{ precision }} }}"
    )
}

/// A token's totals as a view shows them: counts as digits, amounts as
/// decimals with the token's places (a volume outgrows 64 bits: it is
/// written from its digits).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TokenStatsData {
    pub transfers: String,
    pub volume: String,
    pub custody_moves: String,
    pub custody_volume: String,
    pub holders: u32,
    pub issued: String,
    pub retired: String,
    pub day: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StatsJson {
    #[serde(deserialize_with = "digits")]
    transfers: String,
    #[serde(deserialize_with = "digits")]
    volume: String,
    #[serde(deserialize_with = "digits")]
    custody_moves: String,
    #[serde(deserialize_with = "digits")]
    custody_volume: String,
    holders: u32,
    #[serde(deserialize_with = "digits")]
    issued: String,
    #[serde(deserialize_with = "digits")]
    retired: String,
    day: u32,
}

#[derive(Deserialize)]
struct PrecisionJson {
    precision: u8,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StatsData {
    token_stats: Option<StatsJson>,
    token: Option<PrecisionJson>,
}

/// A whole number of a token's smallest unit, as digits of any length,
/// written as a decimal with `places` decimal places. `None`: not digits.
pub fn units_text(digits: &str, places: u8) -> Option<String> {
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let places = places as usize;
    let digits = digits.trim_start_matches('0');
    let padded = format!("{digits:0>width$}", width = places + 1);
    let (whole, part) = padded.split_at(padded.len() - places);
    Some(if places == 0 {
        whole.to_string()
    } else {
        format!("{whole}.{part}")
    })
}

/// `None`: there is no such token.
pub fn token_stats_from_json(json: &str) -> Result<Option<TokenStatsData>> {
    let data: StatsData = data(json)?;
    let (Some(s), Some(token)) = (data.token_stats, data.token) else {
        return Ok(None);
    };
    let amount = |digits: &str| {
        units_text(digits, token.precision).ok_or_else(|| query_error("not an amount"))
    };
    let count = |digits: &str| units_text(digits, 0).ok_or_else(|| query_error("not a count"));
    Ok(Some(TokenStatsData {
        transfers: count(&s.transfers)?,
        volume: amount(&s.volume)?,
        custody_moves: count(&s.custody_moves)?,
        custody_volume: amount(&s.custody_volume)?,
        holders: s.holders,
        issued: amount(&s.issued)?,
        retired: amount(&s.retired)?,
        day: s.day,
    }))
}

pub fn tokens_query(ids: &[u32]) -> String {
    format!(
        "query {{ tokens(ids: {}) {{ {TOKEN_FIELDS} }} }}",
        id_list(ids)
    )
}

/// The first page of the tokens `user` issues: those it created.
pub fn issued_tokens_query(user: &str) -> Result<String> {
    issued_tokens_page_query(user, PAGE as u32, "")
}

/// A token's number as a cursor: digits only. Anything else is not put in
/// a query.
fn token_cursor(after: &str) -> Result<()> {
    if after.len() > 10 || !after.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ErrorType::BadCursor(after.to_string()));
    }
    Ok(())
}

/// A page of the tokens `user` issues: `first` of them after `after`, the
/// number of the last token of the page before (empty: from the start).
/// The list changes only by the user's own `create` (a token's issuer
/// never changes): nobody needs an event to keep it current.
pub fn issued_tokens_page_query(user: &str, first: u32, after: &str) -> Result<String> {
    let user = account(user)?;
    let mut args = format!("user: \"{user}\", first: {}", page_size(first));
    if !after.is_empty() {
        token_cursor(after)?;
        args.push_str(&format!(", after: \"{after}\""));
    }
    Ok(format!(
        "query {{ issuedTokens({args}) {{ edges {{ node {{ {TOKEN_FIELDS} }} }} \
         pageInfo {{ hasNextPage }} }} }}"
    ))
}

// ---------------------------------------------------------------------
// Accepting a token, and the issuer's say over who holds it

/// What a token's issuer has recorded for an account, in advance of its
/// accepting the token (`allowHolder`, `denyHolder`; `forgetHolder` takes
/// the record away).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Standing {
    /// Nothing recorded.
    #[default]
    None,
    Approved,
    Rejected,
}

/// Where `user` stands with one token: whether it has accepted it (its own
/// balance row exists, whatever it holds), what the issuer recorded for it
/// in advance, and the token itself (for its issuer and what the issuer
/// may do). One query; read the answer with [`acceptance_from_json`].
pub fn acceptance_query(user: &str, token: u32) -> Result<String> {
    let user = account(user)?;
    Ok(format!(
        "query {{ address(tokenId: {token}, trustee: \"{user}\", beneficiary: \"{user}\", kind: 0, tag: \"0\") {{ amount terms }} \
         holder(tokenId: {token}, account: \"{user}\") token(tokenId: {token}) {{ {TOKEN_FIELDS} }} }}"
    ))
}

/// An account and one token: see [`acceptance_query`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Acceptance {
    pub token_id: u32,
    pub info: TokenInfo,
    /// The account has accepted the token: it has a balance of it, which
    /// may be empty.
    pub accepted: bool,
    /// What the issuer recorded for the account in advance. It binds only
    /// an account that has not accepted yet.
    pub standing: Standing,
    /// What the account does with others' deposits into its balance
    /// (`setState`); ask, for an account that has not accepted.
    pub state: State,
}

/// The one fact another app is told of the signed-in user and a token it
/// names (`helpers.acceptance`; the client plugin's `acceptance`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accepted {
    /// The account has not accepted the token: it holds no balance of it.
    None,
    /// It has accepted the token (agreed to its issuer's terms).
    Accepted,
    /// It accepted the token and now refuses it: nobody can send it.
    Rejected,
}

impl Accepted {
    /// The answer as text: "none", "accepted", "rejected".
    pub fn name(self) -> &'static str {
        match self {
            Accepted::None => "none",
            Accepted::Accepted => "accepted",
            Accepted::Rejected => "rejected",
        }
    }
}

impl Acceptance {
    /// An acceptance now would be refused for what the issuer recorded: a
    /// rejection binds until the token is open to all.
    pub fn refused(&self) -> bool {
        !self.accepted
            && self.standing == Standing::Rejected
            && self.info.may_proxy & proxy::ACCEPT != 0
    }

    /// The one fact another app is told. What the issuer recorded for the
    /// account is not part of it: an account the issuer rejected has not
    /// accepted, and that is what is said.
    pub fn answer(&self) -> Accepted {
        match (self.accepted, self.state) {
            (false, _) => Accepted::None,
            (true, State::Reject) => Accepted::Rejected,
            (true, _) => Accepted::Accepted,
        }
    }
}

#[derive(Deserialize)]
struct AmountJson {
    #[allow(dead_code)]
    #[serde(deserialize_with = "digits")]
    amount: String,
    /// The row's terms; a row read through its issuer's contract may say
    /// none.
    #[serde(default)]
    terms: u8,
}

#[derive(Deserialize)]
struct AcceptanceData {
    address: Option<AmountJson>,
    #[serde(deserialize_with = "standing")]
    holder: Standing,
    token: Option<TokenJson>,
}

pub fn acceptance_from_json(json: &str) -> Result<Acceptance> {
    let data: AcceptanceData = data(json)?;
    let (token_id, info) = data
        .token
        .ok_or_else(|| query_error("no such token"))?
        .info()?;
    Ok(Acceptance {
        token_id,
        info,
        accepted: data.address.is_some(),
        standing: data.holder,
        state: data
            .address
            .as_ref()
            .map_or(State::Ask, |row| State::of(row.terms)),
    })
}

/// What the issuer of a token has recorded for `account`. The node tells
/// the account itself and the token's issuer, and refuses anybody else.
pub fn holder_query(token: u32, account_name: &str) -> Result<String> {
    let account = account(account_name)?;
    Ok(format!(
        "query {{ holder(tokenId: {token}, account: \"{account}\") }}"
    ))
}

#[derive(Deserialize)]
struct HolderData {
    #[serde(deserialize_with = "standing")]
    holder: Standing,
}

pub fn holder_from_json(json: &str) -> Result<Standing> {
    Ok(data::<HolderData>(json)?.holder)
}

/// A page of the holders of a token, for its issuer, where the token was
/// created letting its issuer see all: `first` own balances of the
/// accounts that accepted it, by account, after `after` (an account's
/// name, the last of the page before; empty: from the start). The node
/// refuses it for any other token and to anybody else.
pub fn holders_query(user: &str, token: u32, first: u32, after: &str) -> Result<String> {
    let user = account(user)?;
    let mut args = format!(
        "user: \"{user}\", tokenId: {token}, first: {}",
        page_size(first)
    );
    if !after.is_empty() {
        // A cursor is an account's name. Anything else is not put in a query.
        let after = account(after).map_err(|_| ErrorType::BadCursor(after.to_string()))?;
        args.push_str(&format!(", after: \"{after}\""));
    }
    Ok(format!(
        "query {{ holders({args}) {{ edges {{ node {{ trustee amount orders }} }} pageInfo {{ hasNextPage }} }} \
         token(tokenId: {token}) {{ precision }} }}"
    ))
}

/// One holder of a token as its issuer reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HolderLine {
    pub account: String,
    /// Its own balance, as the token writes amounts.
    pub amount: String,
    /// The issuer has frozen that balance.
    pub frozen: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoldersPage {
    pub holders: Vec<HolderLine>,
    /// Pass as `after` for the next page; empty at the end.
    pub next: String,
}

#[derive(Deserialize)]
struct HolderRowJson {
    trustee: String,
    #[serde(deserialize_with = "digits")]
    amount: String,
    orders: u8,
}

#[derive(Deserialize)]
struct HoldersData {
    holders: ListJson<HolderRowJson>,
    token: Option<CustodyTokenJson>,
}

pub fn holders_from_json(json: &str) -> Result<HoldersPage> {
    let data: HoldersData = data(json)?;
    let precision = data
        .token
        .ok_or_else(|| query_error("no such token"))?
        .precision;
    let holders = data
        .holders
        .edges
        .iter()
        .map(|edge| {
            Ok(HolderLine {
                account: edge.node.trustee.clone(),
                amount: decimal::format(raw_amount(&edge.node.amount)?, precision),
                frozen: edge.node.orders & orders::FROZEN != 0,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let next = match holders.last() {
        Some(last) if data.holders.page_info.has_next_page => last.account.clone(),
        _ => String::new(),
    };
    Ok(HoldersPage { holders, next })
}

/// The whole history of a token, for its issuer, where the token was
/// created letting its issuer see all: every movement of it, newest
/// first, paged as [`history_query`] pages. The node refuses it for any
/// other token and to anybody else. Read the answer with
/// [`history_from_json`].
pub fn token_history_query(user: &str, token: u32, first: u32, after: &str) -> Result<String> {
    let user = account(user)?;
    if token == 0 {
        return Err(query_error("a token's history is of one token"));
    }
    let mut args = format!(
        "user: \"{user}\", tokenId: {token}, last: {}",
        page_size(first)
    );
    if !after.is_empty() {
        if after.len() > 20 || !after.bytes().all(|b| b.is_ascii_digit()) {
            return Err(ErrorType::BadCursor(after.to_string()));
        }
        args.push_str(&format!(", before: \"{after}\""));
    }
    Ok(format!(
        "query {{ tokenHistory({args}) {{ edges {{ cursor node {{ {HISTORY_FIELDS} }} }} \
         pageInfo {{ hasPreviousPage endCursor }} }} headBlock }}"
    ))
}

/// What a plugin says of a setting that is asked to be turned off: the
/// service has no way to do it (`setTokenConf` only turns settings on),
/// so nothing is sent.
pub const CANNOT_TURN_OFF: &str = "this setting cannot be turned off";

/// What the service's `setTokenConf` is sent to turn a setting on: the
/// setting's own bit (`tokens_core::token_flag`), the value `createWith`
/// takes for it. `Err`: the setting is fixed when the token is created
/// (in the service's own words), or it is asked to be turned off
/// ([`CANNOT_TURN_OFF`]): the three settings an issuer turns on are
/// rights it gives up for good.
pub fn setting_to_turn_on(bit: u8, enabled: bool) -> Result<u8> {
    if bit & token_flag::AT_CREATION != 0 {
        return Err(query_error(tokens_core::Error::FixedAtCreation.message()));
    }
    if !enabled {
        return Err(query_error(CANNOT_TURN_OFF));
    }
    Ok(bit)
}

/// What a person typed to name a token (`tokens_core::name::typed`): its
/// number ("3", "#3"; "alice.#3" is token 3 only where it is alice's:
/// [`number_is_of`]), its issuer's name of it
/// ("mybank.usd-savings"), or one word ("psi": the token of that name
/// issued by the account of that name). The issuer has to be an
/// account's name. Letters are read in either case: names have small
/// letters only. Text of none of these forms is refused as
/// `ErrorType::NotAToken` ("That is not a token. ..."); the number 0 as
/// `There is no token 0`.
pub use tokens_core::name::Typed as TokenName;

pub fn token_name(text: &str) -> Result<TokenName> {
    let text = &text.trim().to_ascii_lowercase();
    match tokens_core::name::typed(text) {
        Some(TokenName::Named { issuer, name }) if account_value(&issuer).is_ok_and(|v| v != 0) => {
            Ok(TokenName::Named { issuer, name })
        }
        // (A number's issuer, where one is written, is an account's name
        // too; that it is THE TOKEN'S is checked once the token is read.)
        Some(TokenName::Number { id, issuer })
            if issuer
                .as_deref()
                .is_none_or(|issuer| account_value(issuer).is_ok_and(|v| v != 0)) =>
        {
            Ok(TokenName::Number { id, issuer })
        }
        // (The number 0 names no token; anything else is not a name.)
        _ if text.trim_start_matches('#').bytes().all(|b| b == b'0') && text.contains('0') => {
            Err(ErrorType::TokenNotFound(0))
        }
        _ => Err(ErrorType::NotAToken),
    }
}

/// THE CHECK OF A TYPED NUMBER'S ISSUER, for every reader of
/// [`token_name`]: `written` is the issuer the number was written with
/// (`TokenName::Number::issuer`), and `issuer` and `called` are the
/// issuer and the label of the token of that number as it was read.
/// `Err`: the number was written with an account that is not the token's
/// issuer ("bob.#3 is not a token: token 3 is alice.gold.").
///
/// THE TWO ACCOUNTS ARE COMPARED BY NUMBER: `written` is a spelling (or
/// the `#` text of a number) and `issuer` is the text a record holds the
/// account as, which for a hashed account is another text of the same
/// number. (Whether an account is STORED under the spelling is not asked
/// here: the client plugin asks its host before it comes here.)
pub fn number_is_of(written: Option<&str>, id: u32, issuer: &str, called: &str) -> Result<()> {
    let number = |text: &str| account_value(text).unwrap_or(0);
    match written {
        Some(written) if !tokens_core::name::is_issuers(Some(number(written)), number(issuer)) => {
            Err(ErrorType::NotIssuersToken(tokens_core::name::not_issuers(
                written, id, called,
            )))
        }
        _ => Ok(()),
    }
}

/// The token `issuer` named `name`. `issuer`: a text of the account's
/// number (the service reads it as an account: a spelling's number is the
/// same account's as its `#` text).
pub fn token_by_name_query(issuer: &str, name: &tokens_core::name::TokenName) -> String {
    // (A name made by `typed` is a text's exact code.)
    let name = name.text().unwrap_or_default();
    format!("query {{ tokenByName(issuer: \"{issuer}\", name: \"{name}\") {{ {TOKEN_FIELDS} }} }}")
}

/// A page size as asked for: 0 is the usual page, and none is over 100.
pub fn page_size(first: u32) -> u32 {
    match first {
        0 => DEFAULT_PAGE,
        n => n.min(MAX_IDS as u32),
    }
}

/// What is asked of each entry of a history: its number, and where it is
/// a movement of funds the transfer, with (where it ended a transfer that
/// waited) what the sender of that transfer said.
const HISTORY_FIELDS: &str =
    "seq transfer { time tokenId from to amount flags memo by waited { memo } }";

/// The user's history, newest first: the service pages back from the
/// newest with `last` and `before`. `token` 0 is every token; `after` is
/// a cursor an earlier page gave, or empty. THE SERVICE TAKES NO FILTER:
/// a view that shows less leaves the rest out of the page it read
/// ([`RawHistory::without_fuel_use`], [`RawHistory::of_address`]), and
/// may then show fewer rows than the page has.
pub fn history_query(user: &str, token: u32, first: u32, after: &str) -> Result<String> {
    history_query_of(HISTORY_FIELDS, user, token, first, after)
}

/// What is asked of each entry where the page is read FOR AN APP'S OWN
/// READ ([`app_history_query`]): as [`HISTORY_FIELDS`], and the bytes the
/// transfer carried.
const APP_HISTORY_FIELDS: &str =
    "seq transfer { time tokenId from to amount flags memo by data waited { memo } }";

/// The page an app's own read keeps its transfers from
/// ([`RawHistory::with_app`]): the user's history exactly as
/// [`history_query`] asks it (the same list, the same cursors), with the
/// data each transfer carried. The service takes no filter here either:
/// the app's transfers are kept from the page read.
pub fn app_history_query(user: &str, token: u32, first: u32, after: &str) -> Result<String> {
    history_query_of(APP_HISTORY_FIELDS, user, token, first, after)
}

fn history_query_of(
    fields: &str,
    user: &str,
    token: u32,
    first: u32,
    after: &str,
) -> Result<String> {
    let user = account(user)?;
    let mut args = format!("user: \"{user}\", last: {}", page_size(first));
    if token != 0 {
        args.push_str(&format!(", tokenId: {token}"));
    }
    if !after.is_empty() {
        // A cursor is an entry's number. Anything else is not put in a query.
        if after.len() > 20 || !after.bytes().all(|b| b.is_ascii_digit()) {
            return Err(ErrorType::BadCursor(after.to_string()));
        }
        args.push_str(&format!(", before: \"{after}\""));
    }
    // `headBlock` beside it: the block both were read at.
    Ok(format!(
        "query {{ history({args}) {{ edges {{ cursor node {{ {fields} }} }} \
         pageInfo {{ hasPreviousPage endCursor }} }} headBlock }}"
    ))
}

/// The page a view of ONE address of one token reads (`token` is then
/// required): the user's history of that token, of which the view keeps
/// the movements in and out of the address ([`RawHistory::of_address`]).
/// `user` is one of the address's two accounts. A page may show fewer
/// rows than it was asked, or none, with more to follow.
pub fn address_history_query(user: &str, token: u32, first: u32, after: &str) -> Result<String> {
    if token == 0 {
        return Err(query_error("an address's history is of one token"));
    }
    history_query(user, token, first, after)
}

/// How many of an account's oldest entries of the billing token are read
/// to find its first fuel ([`first_fuel_query`]): one page.
pub const FIRST_FUEL_PAGE: u32 = 100;

/// THE FIRST FUEL AN ACCOUNT WAS GIVEN: the oldest movement INTO the one
/// address `holder` holds the user's fuel at (`<holder>/<user>`, the fuel
/// kind), of the billing token `token`. `holder` is the app that asks,
/// which is the billing service ([`BILLING_SERVICE`]). It is what the
/// account was created with: an invite's fuel, a sign-up's standard
/// buffer, whatever its creator moved there. The chain keeps it as the
/// transfer's log entry, for 18 months, and nothing else records it.
///
/// THE READ: the account's history of that token, OLDEST first, one page
/// of [`FIRST_FUEL_PAGE`] entries, of which [`first_fuel_from_json`]
/// takes the first that is into the fuel address. An account whose first
/// fuel is not among its first 100 entries of the token is answered
/// "none": nothing more is read.
pub fn first_fuel_query(user: &str, token: u32) -> Result<String> {
    if token == 0 {
        return Err(query_error("an account's fuel is of one token"));
    }
    let user = account(user)?;
    Ok(format!(
        "query {{ history(user: \"{user}\", tokenId: {token}, first: {FIRST_FUEL_PAGE}) \
         {{ edges {{ cursor node {{ {HISTORY_FIELDS} }} }} pageInfo {{ hasPreviousPage endCursor }} }} headBlock }}"
    ))
}

/// The amount of that first movement, in the token's smallest unit: of
/// the page's entries, oldest first, the FIRST that is INTO the user's
/// fuel (to `holder`, for `user`, of the fuel kind, no tag) and of
/// `token`. None: the page has no such entry. Nothing is guessed in its
/// place, and a row of an address `holder` is not the trustee of is
/// never told.
pub fn first_fuel_from_json(
    json: &str,
    holder: &str,
    user: &str,
    token: u32,
) -> Result<Option<u64>> {
    let data: HistoryData = data(json)?;
    for edge in data.history.edges {
        let Some(node) = edge.node.transfer else {
            continue;
        };
        if node.token_id == token
            && same_account(&node.to.trustee, holder)
            && same_account(&node.to.beneficiary, user)
            && node.to.kind == FUEL_KIND
            && node.to.tag == 0
        {
            return Ok(Some(raw_amount(&node.amount)?));
        }
    }
    Ok(None)
}

// ---------------------------------------------------------------------
// One token's addresses: every row the user is a party of

/// An address's terms, each bit as a plain yes or no. (On an account's
/// own balance `strangers_deposit` is "accept": what others send lands.)
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TermsData {
    pub trustee_withdraws: bool,
    pub beneficiary_withdraws: bool,
    pub strangers_deposit: bool,
    pub kept_at_zero: bool,
    pub all_or_nothing: bool,
}

pub fn terms_of(bits: u8) -> TermsData {
    TermsData {
        trustee_withdraws: bits & terms::TRUSTEE_WITHDRAWS != 0,
        beneficiary_withdraws: bits & terms::BENEFICIARY_WITHDRAWS != 0,
        strangers_deposit: bits & terms::ANYONE_DEPOSITS != 0,
        kept_at_zero: bits & terms::KEEP_ZERO != 0,
        all_or_nothing: bits & terms::ALL_OR_NOTHING != 0,
    }
}

/// The terms an escrow is set up with, as the service takes them. Funds
/// nobody could take out are refused here as the service refuses them.
pub fn terms_bits(t: &TermsData) -> Result<u8> {
    if !t.trustee_withdraws && !t.beneficiary_withdraws {
        return Err(query_error(
            "somebody has to be able to take the funds out: the trustee, the beneficiary, or both",
        ));
    }
    let bit = |on: bool, bit: u8| if on { bit } else { 0 };
    Ok(bit(t.trustee_withdraws, terms::TRUSTEE_WITHDRAWS)
        | bit(t.beneficiary_withdraws, terms::BENEFICIARY_WITHDRAWS)
        | bit(t.strangers_deposit, terms::ANYONE_DEPOSITS)
        | bit(t.kept_at_zero, terms::KEEP_ZERO)
        | bit(t.all_or_nothing, terms::ALL_OR_NOTHING))
}

/// The escrow a trustee sets up before it is funded: its address
/// `{me, beneficiary, kind, tag}` and its terms as the service takes them.
/// Refused in words where the service would refuse it, and where it would
/// leave nothing: an escrow of a kind below a trustee's own, one for
/// oneself with no kind, and one that is neither kept at zero nor has a
/// standing order (an empty row with neither is not stored).
pub fn escrow_to_set_up(
    me: &str,
    beneficiary: &str,
    kind: u8,
    tag: u64,
    terms: &TermsData,
    order: bool,
) -> Result<(Addr, u8)> {
    if kind < kind::FIRST_FREE {
        return Err(query_error(format!(
            "{kind} is not a kind of your own: those are {} and up",
            kind::FIRST_FREE
        )));
    }
    let addr = address(me, beneficiary, kind, tag)?;
    let bits = terms_bits(terms)?;
    if !order && !terms.kept_at_zero {
        return Err(query_error("an empty escrow stays only if it is kept at zero or has your standing order: choose one"));
    }
    Ok((addr, bits))
}

/// The escrow of the user's own that funds are set aside in: its address
/// `{me, beneficiary, kind, tag}` and the `terms` byte of the transfer
/// (0: nothing stated). Refused in words where the service would refuse
/// it: a kind that is not the user's to use, terms
/// under which nobody could take the funds out.
pub fn escrow_to_set_aside(
    me: &str,
    beneficiary: &str,
    kind: u8,
    tag: u64,
    terms: Option<&TermsData>,
) -> Result<(Addr, u8)> {
    if kind < kind::FIRST_FREE {
        return Err(query_error(format!(
            "{kind} is not a kind of your own: those are {} and up",
            kind::FIRST_FREE
        )));
    }
    let addr = address(me, beneficiary, kind, tag)?;
    let bits = match terms {
        Some(terms) => terms_bits(terms)?,
        None => 0,
    };
    Ok((addr, bits))
}

/// One row of a token as its trustee and its beneficiary read it: an own
/// balance, an escrow, or a transfer that waits (kind 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddressLine {
    pub token_id: u32,
    pub trustee: String,
    pub beneficiary: String,
    pub kind: u8,
    /// The address's tag; 0 for none.
    pub tag: u64,
    pub amount: String,
    pub terms: TermsData,
    /// The token's issuer has frozen it.
    pub frozen: bool,
    /// The standing orders for proofs of what leaves it.
    pub trustee_proves: bool,
    pub beneficiary_proves: bool,
    /// For a transfer that waits: what its sender said; empty otherwise,
    /// and where the history could not be read.
    pub memo: String,
}

/// A page of the rows of ONE token that the user is a party of, from both
/// of the service's lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddressPage {
    pub rows: Vec<AddressLine>,
    /// Where each list goes on (the cursor to ask the next page with);
    /// `None`: the list was read to its end, or was not asked for.
    pub next_mine: Option<String>,
    pub next_held: Option<String>,
    /// The block the page was read at.
    pub block: u32,
}

/// ONE query for a page of each of the user's two lists within one
/// token: `first` rows of the rows it is the beneficiary of (`mine`) and
/// of those it is the trustee of for somebody else (`heldByMe`), each
/// after its own cursor (empty: from the start; `None`: that list is not
/// asked for), and the block they are read at. Read the answer with
/// [`address_page_from_json`].
pub fn addresses_query(
    user: &str,
    token: u32,
    first: u32,
    after_mine: Option<&str>,
    after_held: Option<&str>,
) -> Result<String> {
    let user = account(user)?;
    let plain = |b: u8| b.is_ascii_digit() || b.is_ascii_lowercase() || b == b'-' || b == b'/';
    let part = |list: List, after: Option<&str>| -> Result<String> {
        let Some(after) = after else {
            return Ok(String::new());
        };
        if after.len() > 80 || !after.bytes().all(plain) {
            return Err(ErrorType::BadCursor(after.to_string()));
        }
        let after = if after.is_empty() {
            String::new()
        } else {
            format!(", after: \"{after}\"")
        };
        Ok(format!(
            "{}(user: \"{user}\", tokenId: {token}, first: {}{after}) {{ edges {{ node {{ {ROW_FIELDS} }} }} pageInfo {{ hasNextPage }} }} ",
            list.field(),
            page_size(first)
        ))
    };
    if after_mine.is_none() && after_held.is_none() {
        return Err(query_error("neither list is asked for"));
    }
    Ok(format!(
        "query {{ {}{}headBlock }}",
        part(List::Mine, after_mine)?,
        part(List::HeldByMe, after_held)?
    ))
}

/// The answer to [`addresses_query`], as the view of that page (for the
/// waiting transfers whose memos are then asked for: [`waiting_in`]) and
/// the block it was read at. [`address_page`] makes the page of it.
pub fn address_view_from_json(json: &str, me: u64) -> Result<(View, u32)> {
    list_page_from_json(json, me)
}

/// The page a view of [`address_view_from_json`] shows. `precision`: the
/// token's decimal places; `memos`: what the senders of its waiting
/// transfers said.
pub fn address_page(view: &View, block: u32, precision: u8, memos: &Memos) -> AddressPage {
    let rows = view
        .rows
        .iter()
        .map(|((token, addr), row)| AddressLine {
            token_id: *token,
            trustee: account_name(addr.trustee),
            beneficiary: account_name(addr.beneficiary),
            kind: addr.kind,
            tag: addr.tag,
            amount: decimal::format(row.amount, precision),
            terms: terms_of(row.terms),
            frozen: row.orders & orders::FROZEN != 0,
            trustee_proves: row.orders & orders::TRUSTEE_PROVES != 0,
            beneficiary_proves: row.orders & orders::BENEFICIARY_PROVES != 0,
            memo: memos.get(&(*token, *addr)).cloned().unwrap_or_default(),
        })
        .collect();
    AddressPage {
        rows,
        next_mine: held_through(view, List::Mine),
        next_held: held_through(view, List::HeldByMe),
        block,
    }
}

// ---------------------------------------------------------------------
// The memo of a transfer that waits
//
// Memo and data are in no row of an address: a waiting transfer's row is
// an amount. What its sender said it is for is in the transfer's entry in
// the history log, whose number is the tag of the temporary escrow.

/// A transfer that waits, or waited: the token and its temporary escrow.
pub type Waiting = (u32, Addr);

/// The most waiting transfers one query asks the sending memo of.
pub const MAX_MEMOS: usize = 100;

/// ONE query for the transfers that made up to [`MAX_MEMOS`] waiting
/// transfers wait, by their numbers (each waiting transfer's tag is its
/// transfer's number): the service's `transfers`, the list form of a read
/// by key. `None`: none were asked for. Read the answer with
/// [`sent_memos_from_json`], given the same list.
pub fn sent_memos_query(user: &str, waiting: &[Waiting]) -> Result<Option<String>> {
    let user = account(user)?;
    if waiting.is_empty() {
        return Ok(None);
    }
    let seqs: Vec<String> = waiting
        .iter()
        .take(MAX_MEMOS)
        .map(|(_, addr)| format!("\"{}\"", addr.tag))
        .collect();
    Ok(Some(format!(
        "query {{ transfers(user: \"{user}\", seqs: [{}]) {{ seq tokenId to memo }} }}",
        seqs.join(", ")
    )))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SentJson {
    #[serde(deserialize_with = "number_64")]
    seq: u64,
    token_id: u32,
    to: PlaceJson,
    memo: String,
}

#[derive(Deserialize)]
struct SentListJson {
    transfers: Vec<Option<SentJson>>,
}

/// What each sender said, by waiting transfer. A transfer whose entry the
/// answer does not have (the log keeps an entry 18 months) is not in the
/// map.
pub fn sent_memos_from_json(json: &str, waiting: &[Waiting]) -> Result<Memos> {
    let answer: SentListJson = data(json)?;
    let mut memos = Memos::new();
    for (key, sent) in waiting.iter().take(MAX_MEMOS).zip(answer.transfers) {
        // (The entry of that number is the transfer that made THIS row.)
        if let Some(sent) = sent.filter(|sent| {
            sent.seq == key.1.tag
                && sent.token_id == key.0
                && sent.to.kind == kind::WAITING
                && sent.to.tag == key.1.tag
        }) {
            memos.insert(*key, sent.memo);
        }
    }
    Ok(memos)
}

/// What the sender of each waiting transfer said it is for.
pub type Memos = BTreeMap<Waiting, String>;

/// The waiting transfers a view holds.
pub fn waiting_in(view: &View) -> Vec<Waiting> {
    view.rows
        .keys()
        .filter(|(_, addr)| addr.is_pending())
        .copied()
        .collect()
}

/// Keeps `memos` to the waiting transfers `view` holds after `events`
/// were applied to it: the memo of one that was just sent is in its
/// event, and one that ended is forgotten.
pub fn keep_memos(memos: &mut Memos, view: &View, events: &[Event]) {
    for event in events {
        if let Event::Transferred {
            token, to, memo, ..
        } = event
        {
            if to.is_pending() {
                memos.insert((*token, *to), memo.clone());
            }
        }
    }
    memos.retain(|key, _| view.rows.contains_key(key));
}

/// A live wallet between two calls: the view, and what the senders of its
/// waiting transfers said. Opaque to whoever holds it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Live {
    pub view: View,
    pub memos: Memos,
}

impl Live {
    pub fn to_bytes(&self) -> Vec<u8> {
        let view = self.view.to_bytes();
        let mut bytes = Vec::with_capacity(view.len() + 8);
        bytes.extend_from_slice(&(view.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&view);
        bytes.extend_from_slice(&(self.memos.len() as u32).to_le_bytes());
        for ((token, addr), memo) in &self.memos {
            bytes.extend_from_slice(&token.to_le_bytes());
            bytes.extend_from_slice(&addr.trustee.to_le_bytes());
            bytes.extend_from_slice(&addr.beneficiary.to_le_bytes());
            bytes.extend_from_slice(&addr.tag.to_le_bytes());
            bytes.extend_from_slice(&(memo.len() as u32).to_le_bytes());
            bytes.extend_from_slice(memo.as_bytes());
        }
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Live> {
        fn take<'a>(bytes: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
            if bytes.len() < n {
                return None;
            }
            let (head, rest) = bytes.split_at(n);
            *bytes = rest;
            Some(head)
        }
        fn u32_of(bytes: &mut &[u8]) -> Option<u32> {
            Some(u32::from_le_bytes(take(bytes, 4)?.try_into().ok()?))
        }
        fn u64_of(bytes: &mut &[u8]) -> Option<u64> {
            Some(u64::from_le_bytes(take(bytes, 8)?.try_into().ok()?))
        }
        let mut rest = bytes;
        let length = u32_of(&mut rest)? as usize;
        let view = View::from_bytes(take(&mut rest, length)?)?;
        let mut memos = Memos::new();
        for _ in 0..u32_of(&mut rest)? {
            let token = u32_of(&mut rest)?;
            let (trustee, beneficiary) = (u64_of(&mut rest)?, u64_of(&mut rest)?);
            let tag = u64_of(&mut rest)?;
            let length = u32_of(&mut rest)? as usize;
            let memo = String::from_utf8(take(&mut rest, length)?.to_vec()).ok()?;
            memos.insert(
                (
                    token,
                    Addr::tagged(trustee, beneficiary, kind::WAITING, tag),
                ),
                memo,
            );
        }
        rest.is_empty().then_some(Live { view, memos })
    }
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
}

/// What the service refused, if it refused anything: the first refusal's
/// words. READ BEFORE THE DATA: a refused field is null in the data, and
/// an answer is not held to its shape before it is known to be one.
fn refusal(json: &str) -> Result<Option<String>> {
    #[derive(Deserialize)]
    struct Refusals {
        errors: Option<Vec<GraphQlError>>,
    }
    let said: Refusals = serde_json::from_str(json).map_err(query_error)?;
    Ok(said
        .errors
        .and_then(|errors| errors.into_iter().next())
        .map(|error| error.message))
}

fn data<T: DeserializeOwned>(json: &str) -> Result<T> {
    if let Some(words) = refusal(json)? {
        return Err(query_error(words));
    }
    let response: Response<T> = serde_json::from_str(json).map_err(query_error)?;
    response.data.ok_or_else(|| query_error("no data"))
}

fn raw_amount(digits: &str) -> Result<u64> {
    digits
        .parse()
        .map_err(|_| query_error(format!("not an amount: {digits}")))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenJson {
    id: u32,
    precision: u8,
    flags: u8,
    #[serde(default)]
    proxies: u8,
    #[serde(default)]
    may_proxy: u8,
    #[serde(default, deserialize_with = "seconds")]
    cancelled: u32,
    issuer: String,
    #[serde(deserialize_with = "digits")]
    issued: String,
    #[serde(deserialize_with = "digits")]
    retired: String,
    #[serde(deserialize_with = "digits")]
    max_issued: String,
    /// The icon's handle as the content id's text; null for none.
    #[serde(default)]
    icon: Option<String>,
    /// The name its issuer gave it; null for none.
    #[serde(default)]
    name: Option<String>,
}

impl TokenJson {
    fn info(&self) -> Result<(u32, TokenInfo)> {
        let icon = match &self.icon {
            None => None,
            Some(text) => Some(handle_from_text(text).ok_or_else(|| query_error("bad icon"))?),
        };
        Ok((
            self.id,
            TokenInfo {
                precision: self.precision,
                flags: self.flags,
                proxies: self.proxies,
                may_proxy: self.may_proxy,
                cancelled: self.cancelled,
                issuer: account_value(&self.issuer).map_err(|_| query_error("bad issuer"))?,
                issued: raw_amount(&self.issued)?,
                retired: raw_amount(&self.retired)?,
                max_issued: raw_amount(&self.max_issued)?,
                icon,
                name: match &self.name {
                    None => None,
                    Some(text) => Some(
                        tokens_core::name::TokenName::parse(text)
                            .ok_or_else(|| query_error("bad token name"))?,
                    ),
                },
            },
        ))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AddressJson {
    token_id: u32,
    trustee: String,
    beneficiary: String,
    kind: u8,
    #[serde(deserialize_with = "number_64")]
    tag: u64,
    #[serde(deserialize_with = "digits")]
    amount: String,
    terms: u8,
    orders: u8,
    token: Option<TokenJson>,
}

impl AddressJson {
    fn addr(&self) -> Result<Addr> {
        Ok(Addr {
            trustee: account_value(&self.trustee)?,
            beneficiary: account_value(&self.beneficiary)?,
            kind: self.kind,
            tag: self.tag,
        })
    }
    fn row(&self) -> Result<Row> {
        Ok(Row {
            amount: raw_amount(&self.amount)?,
            terms: self.terms,
            orders: self.orders,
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
    mine: Option<ListJson<AddressJson>>,
    held_by_me: Option<ListJson<AddressJson>>,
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
/// with. (Of the list that was not asked for it holds nothing; its `reach`
/// means nothing here.)
///
/// Such a page is read at a block and is not kept current: an event is
/// not applied to it. Whoever shows it reads it again when the wallet's
/// `moves` changes.
pub fn list_page_from_json(json: &str, me: u64) -> Result<(View, u32)> {
    let snapshot: SnapshotData = data(json)?;
    let block = snapshot
        .head_block
        .ok_or_else(|| query_error("the answer names no block"))?;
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
    // The rows of a list, and how far it is held: through its last row
    // when there are more.
    fn rows(
        view: &mut View,
        list: &Option<ListJson<AddressJson>>,
        key: fn(u32, &Addr) -> RowKey,
    ) -> Result<Option<RowKey>> {
        let Some(list) = list else {
            return Ok(None);
        };
        for row in list.edges.iter().map(|edge| &edge.node) {
            token(view, &row.token)?;
            view.rows.insert((row.token_id, row.addr()?), row.row()?);
        }
        match list.edges.last() {
            Some(edge) if list.page_info.has_next_page => {
                Ok(Some(key(edge.node.token_id, &edge.node.addr()?)))
            }
            _ => Ok(None),
        }
    }
    view.reach.mine = rows(&mut view, &snapshot.mine, |token, addr| {
        mine_key(token, addr)
    })?;
    view.reach.held = rows(&mut view, &snapshot.held_by_me, |token, addr| {
        held_key(token, addr)
    })?;
    Ok(view)
}

/// A 64-bit number as the query service's answer has it in JSON (a tag):
/// bare where a JSON number holds it exactly (up to 2^53 - 1), else its
/// decimal digits in quotes. Either is read.
fn number_64<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<u64, D::Error> {
    use serde::de::Error;
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Written {
        Bare(u64),
        Digits(String),
    }
    match Written::deserialize(deserializer)? {
        Written::Bare(number) => Ok(number),
        Written::Digits(digits) => digits
            .parse()
            .map_err(|_| D::Error::custom(format!("not a 64-bit number: {digits}"))),
    }
}

/// A WHOLE NUMBER AS AN ANSWER WRITTEN AS TEXT HAS IT (an `Amount`, a
/// `Volume`, a count), as its digits: the digits in a string, which is
/// an amount's and a volume's text form, or a bare number, which is a
/// count's (and what a node that does not know the `Amount` scalar's own
/// text form writes an amount as). Digits of any length: a volume
/// outgrows 64 bits.
fn digits<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<String, D::Error> {
    use serde::de::Error;
    match serde_json::Value::deserialize(deserializer)? {
        serde_json::Value::String(text) => Ok(text),
        serde_json::Value::Number(number) if number.is_u64() => Ok(number.to_string()),
        other => Err(D::Error::custom(format!("not a whole number: {other}"))),
    }
}

/// A time as an answer written as text has it (`DateTime`: RFC
/// 3339, "2027-01-31T12:00:00Z", whole seconds within the 32 bits the
/// token record keeps; null for none), as seconds since 1970; 0 for none.
fn seconds<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<u32, D::Error> {
    use serde::de::Error;
    let Some(text) = Option::<String>::deserialize(deserializer)? else {
        return Ok(0);
    };
    let time: psibase::BlockTime = text
        .parse()
        .map_err(|_| D::Error::custom(format!("not a time: {text}")))?;
    Ok(time.ticks())
}

/// What an issuer recorded for an account, as an answer written as text
/// has it (`HolderState`: "none", "approved", "rejected").
fn standing<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Standing, D::Error> {
    use serde::de::Error;
    match String::deserialize(deserializer)?.as_str() {
        "none" => Ok(Standing::None),
        "approved" => Ok(Standing::Approved),
        "rejected" => Ok(Standing::Rejected),
        other => Err(D::Error::custom(format!(
            "not what an issuer records for an account: {other}"
        ))),
    }
}

/// The same, of a value of an answer read member by member. 0 where the
/// value is neither.
pub fn number_64_of(value: &serde_json::Value) -> u64 {
    match value {
        serde_json::Value::String(digits) => digits.parse().unwrap_or(0),
        other => other.as_u64().unwrap_or(0),
    }
}

/// The tag of a waiting transfer, as a page hands it back: never 0.
pub fn pending_tag(tag: u64) -> Result<u64> {
    match tag {
        0 => Err(query_error("not a waiting transfer")),
        tag => Ok(tag),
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
struct TokenByNameData {
    token_by_name: Option<TokenJson>,
}

pub fn token_by_name_from_json(json: &str) -> Result<Option<(u32, TokenInfo)>> {
    let data: TokenByNameData = data(json)?;
    data.token_by_name.map(|token| token.info()).transpose()
}

#[derive(Deserialize)]
struct TokensData {
    tokens: Vec<Option<TokenJson>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IssuedData {
    issued_tokens: ListJson<TokenJson>,
}

/// A page of the tokens an account issues, by number, and whether the
/// account issues more after it. The cursor for the next page is the
/// number of the last token here.
pub struct IssuedPage {
    pub tokens: Vec<(u32, TokenInfo)>,
    pub more: bool,
}

pub fn issued_page_from_json(json: &str) -> Result<IssuedPage> {
    let data: IssuedData = data(json)?;
    let tokens = data
        .issued_tokens
        .edges
        .iter()
        .map(|edge| edge.node.info())
        .collect::<Result<Vec<_>>>()?;
    Ok(IssuedPage {
        tokens,
        more: data.issued_tokens.page_info.has_next_page,
    })
}

/// The tokens of the answer that exist, with their details.
pub fn tokens_from_json(json: &str) -> Result<Vec<(u32, TokenInfo)>> {
    let data: TokensData = data(json)?;
    data.tokens
        .iter()
        .flatten()
        .map(|token| token.info())
        .collect()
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
    let service = tokens::SERVICE.value;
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

/// HOW A TOKEN IS CALLED, everywhere the wallet says it
/// (`tokens_core::name::label`: "psi", "mybank.usd-savings", "alice.#7").
/// THE ISSUER HERE IS THE TEXT OF ITS NUMBER, which is all this file has:
/// a hashed issuer's token is `#lahl5g6q6hxia.gold`. What a person is
/// SHOWN is worded with the issuer's spelling by whoever can ask for it
/// (the client plugin's `names::called`).
pub fn token_label(id: u32, info: &TokenInfo) -> String {
    tokens_core::name::label(&account_name(info.issuer), info.name.as_ref(), id)
}

/// A token the wallet holds no details of (it is gone, or not read
/// yet): its number.
pub fn unknown_token_label(id: u32) -> String {
    format!("#{id}")
}

/// The decimal places and the label of every token the view holds. A
/// view forgets a token nothing of the user's mentions any more, so a
/// notice about the event that ended the mention needs them from before.
pub fn precisions(view: &View) -> BTreeMap<u32, (u8, String)> {
    view.tokens
        .iter()
        .map(|(id, info)| (*id, (info.precision, token_label(*id, info))))
        .collect()
}

/// What to tell `me` about one block's events: only what somebody else
/// did that concerns them. An event that echoes what `me` did themselves
/// tells them nothing new and gives no notice. The events do not say who
/// acted, so that is decided by `me`'s part in the event: where it is
/// certain somebody else acted, there is a notice. A transfer says whose
/// act it was (`by`): one out of an address by an account that is no
/// party of it is the token's issuer using its right to take.
///
/// `name`: what an account is WRITTEN as, from its number (the caller's:
/// the number's own text is not the name of a hashed account).
pub fn notices(
    me: u64,
    precisions: &BTreeMap<u32, (u8, String)>,
    events: &[Event],
    name: &dyn Fn(u64) -> String,
) -> Vec<Notice> {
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
            Event::Transferred {
                token,
                from,
                to,
                amount: raw,
                memo,
                by,
                ..
            } => {
                let what = amount(*token, *raw);
                // Taken by the token's issuer, by its right, from
                // somewhere I am a party of (and I am not the issuer).
                if !from.has(*by) && !from.is_of_token() && *by != me && from.has(me) {
                    let title = if from.is_own() {
                        format!("The issuer took {what} from you")
                    } else if from.beneficiary == me {
                        format!(
                            "The issuer took {what} that {} held for you",
                            name(from.trustee)
                        )
                    } else {
                        format!(
                            "The issuer took {what} that you held for {}",
                            name(from.beneficiary)
                        )
                    };
                    told.push(notice(title, memo));
                    continue;
                }
                // Sent to me, and waiting for me to accept.
                if to.is_pending() && to.beneficiary == me && to.trustee != me {
                    let by = name(to.trustee);
                    told.push(notice(format!("{by} sent you {what}"), memo));
                }
                // Sent to me, and in my balance. (What I move there
                // myself comes from an address I am a party of; a mint is
                // from my own unissued address.)
                else if to.is_own()
                    && to.trustee == me
                    && from.trustee != me
                    && from.beneficiary != me
                {
                    let by = name(from.trustee);
                    told.push(notice(format!("You received {what} from {by}"), memo));
                }
                // What I sent and was waiting: accepted by its receiver.
                else if from.is_pending()
                    && from.trustee == me
                    && to.is_own()
                    && to.trustee == from.beneficiary
                {
                    let by = name(from.beneficiary);
                    told.push(notice(format!("{by} accepted {what}"), ""));
                }
                // What was waiting for me went back to its sender. (If
                // I sent it back, I know; the event does not say who did.)
                // Not told: it would be told to the one who did it too.
                //
                // A custodian put something into, or took something out
                // of, what it holds for me.
                else if !to.is_own()
                    && !to.is_pending()
                    && to.beneficiary == me
                    && to.trustee != me
                    && from.trustee != me
                    && from.beneficiary != me
                {
                    let by = name(to.trustee);
                    told.push(notice(format!("{by} now holds {what} more for you"), memo));
                } else if !from.is_own()
                    && !from.is_pending()
                    && from.beneficiary == me
                    && from.trustee != me
                    && !(to.is_own() && to.trustee == me)
                {
                    let by = name(from.trustee);
                    told.push(notice(
                        format!("{by} took {what} from what it held for you"),
                        memo,
                    ));
                }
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
        .rows
        .iter()
        .filter(|((_, addr), row)| addr.is_own() && row.amount != 0)
        .take(CARD_BALANCES)
        .map(|((token, _), row)| {
            let (places, label) = match view.tokens.get(token) {
                Some(info) => (info.precision, token_label(*token, info)),
                None => (0, unknown_token_label(*token)),
            };
            (label, grouped(&decimal::format(row.amount, places)))
        })
        .collect();
    let waiting = view
        .rows
        .keys()
        .filter(|(_, addr)| addr.is_pending() && addr.beneficiary == view.me)
        .count();
    if waiting != 0 {
        lines.push(("Waiting for you".to_string(), waiting.to_string()));
    }
    Card {
        title: "Tokens".to_string(),
        lines,
        link: WALLET_PATH.to_string(),
    }
}

// ---------------------------------------------------------------------
// What the wallet shows. These mirror the records of the WIT `types`
// interface, which exist only in the component's bindings.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenDetails {
    pub id: u32,
    pub precision: u8,
    /// The name its issuer gave it, empty for none; and what the token
    /// is called (`tokens_core::name::label`: "psi",
    /// "mybank.usd-savings", "alice.#7").
    pub name: String,
    pub label: String,
    /// The token's issuer: the account that created it, for good.
    pub issuer: String,
    pub unrecallable: bool,
    pub unfreezable: bool,
    /// The issuer gave up cancelling the issuance.
    pub uncancellable: bool,
    /// The issuer chooses who may accept the token: `accept` is routed to
    /// its service now (`proxy::ACCEPT` in `proxies`).
    pub approves_holders: bool,
    /// The issuer has no say over who holds the token, for good
    /// (`proxy::ACCEPT` is not in `may_proxy`): anyone may accept it.
    pub open_to_all: bool,
    /// ISSUER OVERRIDES (`tokens_core::proxy` bits: 1 transfer, 2 who
    /// may hold it, 4 set-up, 8 balances): the groups of actions routed
    /// to the issuer's service now, and those it may still come to
    /// route. A token with any bit in `may_proxy` is run by its issuer's
    /// contract: the network guarantees only its interface.
    pub proxies: u8,
    pub may_proxy: u8,
    /// 0, or the issuance is cancelled and this is the time (seconds
    /// since 1970) from which anyone may remove what is left of it.
    pub cancelled: u32,
    /// The issuer may read every balance and transfer of the token:
    /// fixed when the token was created.
    pub issuer_sees_all: bool,
    /// The issuer keeps a record of every transfer of the token (the
    /// service's setting 8, `setHistory`): only then is there a list of
    /// its transfers for its issuer to read.
    pub keeps_history: bool,
    pub issued: String,
    pub retired: String,
    pub max_issued: String,
    /// The handle of the token's icon in the content store: its 36
    /// bytes; empty for none.
    pub icon: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BalanceLine {
    pub token_id: u32,
    pub amount: String,
    pub held_for_me: String,
    pub held_for_others: String,
    pub state: State,
    /// The token's issuer has frozen the user's own balance.
    pub frozen: bool,
    /// The user has accepted the token: its own balance row exists
    /// (holding nothing or something). Without it nothing lands in the
    /// balance and nothing that waits can be claimed. (Where the wallet
    /// has more balances than it holds, `more_balances`, a row past what
    /// it holds reads as not accepted here: ask [`acceptance_query`].)
    pub accepted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingLine {
    pub token_id: u32,
    pub creditor: String,
    pub debitor: String,
    pub amount: String,
    /// What the sender said it is for; empty where that is not known
    /// (see [`Memos`]).
    pub memo: String,
    /// The temporary escrow's tag: never 0.
    pub tag: u64,
    pub frozen: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldLine {
    pub custodian: String,
    pub account: String,
    pub token_id: u32,
    pub amount: String,
    pub kind: u8,
    /// Which of several escrows between the same two accounts; 0 for
    /// the one without a tag.
    pub tag: u64,
    pub withdrawable: bool,
    pub whole_only: bool,
    pub frozen: bool,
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
    /// started with the first rows of each (`tokens_core::view::PAGE`),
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
    /// What the token is called.
    pub label: String,
    pub precision: u8,
    /// The handle of the token's icon: 36 bytes; empty for none.
    pub icon: Vec<u8>,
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
                label: token.label.clone(),
                precision: token.precision,
                icon: token.icon.clone(),
            })
        })
        .collect()
}

#[derive(Deserialize)]
struct OwnBalanceJson {
    #[serde(deserialize_with = "digits")]
    amount: String,
    token: Option<TokenJson>,
}

#[derive(Deserialize)]
struct OwnBalanceData {
    address: Option<OwnBalanceJson>,
}

/// What the user can spend of the token an answer to [`balance_query`]
/// is about: the line [`user_balances`] has for that token. `None`: the
/// user holds none of it.
pub fn user_balance_from_json(json: &str) -> Result<Option<UserBalanceLine>> {
    let data: OwnBalanceData = data(json)?;
    let Some((amount, token)) = data
        .address
        .and_then(|row| row.token.map(|token| (row.amount, token)))
    else {
        return Ok(None);
    };
    let own = raw_amount(&amount)?;
    if own == 0 {
        return Ok(None);
    }
    let (id, info) = token.info()?;
    let details = token_details(id, &info);
    Ok(Some(UserBalanceLine {
        token_id: id,
        balance: decimal::format(own, info.precision),
        label: details.label,
        precision: details.precision,
        icon: details.icon,
    }))
}

pub fn token_details(id: u32, info: &TokenInfo) -> TokenDetails {
    let amount = |raw| decimal::format(raw, info.precision);
    TokenDetails {
        id,
        precision: info.precision,
        name: info.name.and_then(|n| n.text()).unwrap_or_default(),
        label: token_label(id, info),
        issuer: account_name(info.issuer),
        unrecallable: info.flags & token_flag::UNRECALLABLE != 0,
        unfreezable: info.flags & token_flag::UNFREEZABLE != 0,
        uncancellable: info.flags & token_flag::UNCANCELLABLE != 0,
        approves_holders: info.proxies & proxy::ACCEPT != 0,
        open_to_all: info.may_proxy & proxy::ACCEPT == 0,
        proxies: info.proxies,
        may_proxy: info.may_proxy,
        cancelled: info.cancelled,
        issuer_sees_all: info.flags & token_flag::ISSUER_SEES_ALL != 0,
        keeps_history: info.flags & token_flag::KEEPS_HISTORY != 0,
        issued: amount(info.issued),
        retired: amount(info.retired),
        max_issued: amount(info.max_issued),
        icon: info.icon.map(|handle| handle.to_vec()).unwrap_or_default(),
    }
}

/// The wallet a view shows. An amount is written with its token's
/// decimal places; the view holds the details of every token it
/// mentions once the missing ones have been supplied. The figures of a
/// balance are sums over the rows the view holds (`View::holding`).
/// `memos`: what the senders of the waiting transfers said.
pub fn wallet(view: &View, memos: &Memos) -> WalletData {
    let amount = |token: u32, raw: u64| {
        decimal::format(
            raw,
            view.tokens.get(&token).map_or(0, |info| info.precision),
        )
    };
    let frozen = |row: &Row| row.orders & orders::FROZEN != 0;
    let me = Addr::own(view.me);
    WalletData {
        user: account_name(view.me),
        block: view.block,
        since: view.since,
        moves: view.moves,
        tokens: view
            .tokens
            .iter()
            .map(|(id, info)| token_details(*id, info))
            .collect(),
        balances: view
            .holdings()
            .iter()
            .map(|(token, h)| BalanceLine {
                token_id: *token,
                amount: amount(*token, h.own),
                held_for_me: amount(*token, h.held_for_me),
                held_for_others: amount(*token, h.held_for_others),
                state: h.state,
                frozen: view.rows.get(&(*token, me)).is_some_and(frozen),
                accepted: view.rows.contains_key(&(*token, me)),
            })
            .collect(),
        pending: view
            .escrows()
            .filter(|((_, addr), _)| addr.is_pending())
            .map(|(key, row)| PendingLine {
                token_id: key.0,
                creditor: account_name(key.1.trustee),
                debitor: account_name(key.1.beneficiary),
                amount: amount(key.0, row.amount),
                memo: memos.get(key).cloned().unwrap_or_default(),
                tag: key.1.tag,
                frozen: frozen(row),
            })
            .collect(),
        held_for_me: view
            .escrows()
            .filter(|((_, addr), _)| !addr.is_pending() && addr.beneficiary == view.me)
            .map(|((token, addr), row)| HeldLine {
                custodian: account_name(addr.trustee),
                account: account_name(addr.beneficiary),
                token_id: *token,
                amount: amount(*token, row.amount),
                kind: addr.kind,
                tag: addr.tag,
                withdrawable: claimable(row.terms),
                whole_only: row.terms & terms::ALL_OR_NOTHING != 0,
                frozen: frozen(row),
            })
            .collect(),
        // The balances, what is held for the user and what waits for it
        // are one list (the rows it is the beneficiary of); what it sent
        // that waits is in the other.
        more_balances: view.reach.mine.is_some(),
        more_pending: view.reach.mine.is_some() || view.reach.held.is_some(),
        more_held: view.reach.mine.is_some(),
    }
}

// ---------------------------------------------------------------------
// History

/// What a stored movement was, from the two addresses it moved between,
/// each as (trustee, beneficiary, kind).
///
/// The ledger records where funds went, not who moved them, and the
/// names say no more than that:
/// - `minted`: out of the issuer's unissued address. `burned`: into the
///   issuer's retired address, by a party of the address it left.
/// - `taken`: out of an address by an account that is no party of it,
///   which only the token's issuer can be, using its right (what was
///   "recall"): to the retired address, or to anywhere else.
/// - `transferred`: balance to balance.
/// - `credited`: into a transfer that waits (its sender holds it for its
///   receiver); `debited`: out of one, to its receiver; `returned`: out
///   of one, back to its sender.
/// - `fueled`: into the fuel the billing service holds for an account
///   ([`is_fuel`]). `fuel-used`: out of it, to anywhere but that account's
///   own balance. `fuel-returned`: into it from the service's own balance
///   (the service gave back part of a price it took).
/// - `held`: a balance to an escrow. `released`: an escrow to a balance
///   (a waiting transfer passed on to a third account is one of these).
/// - `moved`: escrow to escrow.
/// A page words an entry from this and the two addresses.
pub fn describe(from: (&str, &str, u8), to: (&str, &str, u8), by: &str) -> &'static str {
    let own = |a: (&str, &str, u8)| a.0 == a.1 && a.2 == kind::NONE;
    let pending = |a: (&str, &str, u8)| a.2 == kind::WAITING;
    let fuel = |a: (&str, &str, u8)| is_fuel(a.0, a.2);
    if from.2 == kind::UNISSUED {
        "minted"
    } else if by != from.0 && by != from.1 {
        "taken"
    } else if to.2 == kind::RETIRED {
        "burned"
    }
    // Fuel is what a network's billing service holds for an account to
    // pay for that account's transactions with. Into it, from anywhere
    // else: fuel was bought or given. Out of it, other than back to the
    // balance of the account it was held for: it was used (the service
    // took its price). Into it out of the service's own balance: the
    // service gave some back.
    else if fuel(to) && own(from) && from.0 == to.0 {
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

/// What a movement did to `me`'s own balance, the one figure a person
/// spends from: "incoming" if it arrived there, "outgoing" if it left
/// there, "neither" if it was between other places (an escrow filled
/// from somebody else's balance, a waiting transfer accepted by its
/// receiver as its sender sees it).
pub fn effect_on(me: &str, from: (&str, &str, u8), to: (&str, &str, u8)) -> &'static str {
    let own =
        |a: (&str, &str, u8)| same_account(a.0, me) && same_account(a.1, me) && a.2 == kind::NONE;
    if own(to) {
        "incoming"
    } else if own(from) {
        "outgoing"
    } else {
        "neither"
    }
}

/// An address as an answer written as text has it (the scalar `Address`).
#[derive(Deserialize)]
struct PlaceJson {
    trustee: String,
    beneficiary: String,
    kind: u8,
    #[serde(deserialize_with = "number_64")]
    tag: u64,
}

/// The transfer that made a transfer wait: what its sender said.
#[derive(Deserialize)]
struct WaitedJson {
    memo: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TransferJson {
    /// The time of the transfer's block (RFC 3339).
    time: String,
    token_id: u32,
    from: PlaceJson,
    to: PlaceJson,
    #[serde(deserialize_with = "digits")]
    amount: String,
    /// The transfer's flags: 128 marks the issuer's own account of a
    /// movement (`issuerEvent`).
    #[serde(default)]
    flags: u8,
    memo: String,
    by: String,
    /// The bytes the transfer carried, as an answer written as text has
    /// them (the scalar `TransferData`: hex digits); empty for none, and
    /// where the query did not ask for them.
    #[serde(default)]
    data: String,
    waited: Option<WaitedJson>,
}

/// One entry of a history: a movement of funds where `transfer` is there
/// (a token's change and a sweep are entries too, and no lines of a
/// wallet's activity).
#[derive(Deserialize)]
struct ActivityJson {
    transfer: Option<TransferJson>,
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
    /// The number of the last entry the service read: where the page
    /// before this one ends.
    #[serde(default)]
    end_cursor: Option<serde_json::Value>,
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
    /// (`tokenHistory`: a token's whole history, for its issuer.)
    #[serde(alias = "tokenHistory")]
    history: HistoryJson,
    head_block: u32,
}

/// A page of history as the service answered: newest first, and the
/// block it was read at.
pub struct RawHistory(HistoryJson, u32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityLine {
    pub cursor: String,
    pub kind: String,
    pub token_id: u32,
    /// Where the funds were: `from_holder` held them for `from_owner`
    /// (the same account twice: its own balance), under `from_kind`. For
    /// minted both are the issuer (its unissued address).
    pub from_holder: String,
    pub from_owner: String,
    pub from_kind: u8,
    /// Where they went, likewise. For burned both are the issuer (its
    /// retired address).
    pub to_holder: String,
    pub to_owner: String,
    pub to_kind: u8,
    /// The tag of the waiting transfer this entry sent (credited) or
    /// ended (debited, returned, and whatever else left one): the number
    /// of the transfer that sent it. 0 for an entry of neither.
    pub waiting_tag: u64,
    /// For an entry that ended a waiting transfer: what its SENDER said
    /// when it was sent, where that is known. `memo` is then what whoever
    /// ended it said (the receiver accepting, the refuser, the sender
    /// taking it back). Empty otherwise.
    pub sent_memo: String,
    /// Whose act the movement was: a party of the address it left, or the
    /// token's issuer taking by its right.
    pub by: String,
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

/// What a token's issuer is answered when it asks for every transfer of
/// its token ([`token_history_query`]).
pub enum TokenHistory {
    /// A page of the record.
    Kept(RawHistory),
    /// THE TOKEN KEEPS NO RECORD OF ITS TRANSFERS (yet): its issuer has
    /// not turned it on (`setHistory`). A state of the token, which a
    /// view says in a plain sentence; not a failure.
    NotKept,
}

/// The answer to [`token_history_query`]: a page, or that the token keeps
/// no record (the service's refusal `tokens_core::log::NO_HISTORY`, by
/// that one constant). Any other refusal is an error in the service's
/// words.
pub fn token_history_from_json(json: &str) -> Result<TokenHistory> {
    if refusal(json)?.as_deref() == Some(tokens_core::log::NO_HISTORY) {
        return Ok(TokenHistory::NotKept);
    }
    history_from_json(json).map(TokenHistory::Kept)
}

impl PlaceJson {
    fn is(&self, at: &Addr) -> bool {
        self.kind == at.kind
            && self.tag == at.tag
            && account_value(&self.trustee).is_ok_and(|v| v == at.trustee)
            && account_value(&self.beneficiary).is_ok_and(|v| v == at.beneficiary)
    }
}

impl RawHistory {
    /// THE PAGE, OF ONE ADDRESS: only the movements in and out of `at`
    /// are kept. (The service answered the user's history of the token;
    /// what is of another address is left out here, so the page may show
    /// fewer rows than it has, or none.)
    pub fn of_address(mut self, at: &Addr) -> RawHistory {
        self.0.edges.retain(|edge| {
            edge.node
                .transfer
                .as_ref()
                .is_some_and(|t| t.from.is(at) || t.to.is(at))
        });
        self
    }

    /// THE PAGE, WITHOUT WHAT THE BILLING SERVICE DID BY ITSELF WITH THE
    /// USER'S FUEL: a movement out of `{BILLING_SERVICE, user, FUEL_KIND}`
    /// is left out unless it went to the user's own balance (the user
    /// taking it out), and so is a movement into it out of the billing
    /// service's own balance (part of a price given back). What the user
    /// pays in and takes out itself stays. (On a network that bills,
    /// every transaction an account sends is one such movement.)
    pub fn without_fuel_use(mut self, user: &str) -> RawHistory {
        // (Accounts by number: the service answers one as the text of its
        // number, the user is known by its spelling.)
        let fuel = |place: &PlaceJson| {
            place.kind == FUEL_KIND
                && same_account(&place.trustee, BILLING_SERVICE)
                && same_account(&place.beneficiary, user)
        };
        let own = |place: &PlaceJson, account: &str| {
            place.kind == kind::NONE
                && place.tag == 0
                && same_account(&place.trustee, account)
                && same_account(&place.beneficiary, account)
        };
        self.0.edges.retain(|edge| {
            edge.node.transfer.as_ref().is_none_or(|t| {
                !((fuel(&t.from) && !own(&t.to, user))
                    || (fuel(&t.to) && own(&t.from, BILLING_SERVICE)))
            })
        });
        self
    }

    /// The tokens the page mentions, each once: their decimal places
    /// are needed to write the amounts.
    pub fn token_ids(&self) -> Vec<u32> {
        let mut ids: Vec<u32> = self
            .0
            .edges
            .iter()
            .filter_map(|edge| Some(edge.node.transfer.as_ref()?.token_id))
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// The page, newest first, as `me` reads it. `precisions` gives each
    /// token's decimal places; an amount of a token not listed is
    /// written whole.
    pub fn page(self, me: &str, precisions: &BTreeMap<u32, u8>) -> Result<ActivityPageData> {
        let mut items = Vec::with_capacity(self.0.edges.len());
        // (The service answers newest first.)
        for edge in self.0.edges {
            let Some(node) = edge.node.transfer else {
                continue;
            };
            let precision = precisions.get(&node.token_id).copied().unwrap_or(0);
            let cursor = match edge.cursor {
                serde_json::Value::String(text) => text,
                other => other.to_string(),
            };
            let from = (
                node.from.trustee.as_str(),
                node.from.beneficiary.as_str(),
                node.from.kind,
            );
            let to = (
                node.to.trustee.as_str(),
                node.to.beneficiary.as_str(),
                node.to.kind,
            );
            // What the issuer's contract reported of a movement in its own
            // books is not a movement this service made: it is said so.
            let kind = if node.flags & tokens_core::flag::BY_ISSUER != 0 {
                "reported"
            } else {
                describe(from, to, &node.by)
            };
            let effect = effect_on(me, from, to);
            let waiting_tag = if node.to.kind == kind::WAITING {
                node.to.tag
            } else if node.from.kind == kind::WAITING {
                node.from.tag
            } else {
                0
            };
            items.push(ActivityLine {
                cursor,
                kind: kind.to_string(),
                token_id: node.token_id,
                from_holder: node.from.trustee.clone(),
                from_owner: node.from.beneficiary.clone(),
                from_kind: node.from.kind,
                to_holder: node.to.trustee.clone(),
                to_owner: node.to.beneficiary.clone(),
                to_kind: node.to.kind,
                waiting_tag,
                // (What the sender of the transfer that waited said: the
                // service gives it with the entry that ended it.)
                sent_memo: node.waited.map(|sent| sent.memo).unwrap_or_default(),
                by: node.by.clone(),
                effect,
                amount: decimal::format(raw_amount(&node.amount)?, precision),
                memo: node.memo,
                time: node.time,
            });
        }
        // Older entries remain exactly when the service says a page
        // comes before this one; it continues from the last entry the
        // service READ (a page may leave entries out).
        let next = match self.0.page_info.end_cursor {
            Some(serde_json::Value::String(text)) if self.0.page_info.has_previous_page => text,
            Some(serde_json::Value::Number(n)) if self.0.page_info.has_previous_page => {
                n.to_string()
            }
            _ => String::new(),
        };
        Ok(ActivityPageData {
            items,
            next,
            block: self.1,
        })
    }
}

/// ONE TRANSFER AN APP TOOK PART IN, as that app's own read is answered
/// it ([`RawHistory::with_app`]): the entry as the log holds it, nothing
/// worked out from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppTransferLine {
    /// The entry's number: its cursor and its place in the user's list.
    pub seq: u64,
    pub token_id: u32,
    /// The address the funds left: trustee, beneficiary, kind, tag.
    pub from: (String, String, u8, u64),
    /// The address the funds are at after the movement, likewise.
    pub to: (String, String, u8, u64),
    /// What moved, in the token's smallest unit.
    pub units: u64,
    /// The same as decimal text with the token's places.
    pub amount: String,
    pub flags: u8,
    pub by: String,
    pub memo: String,
    /// The bytes the transfer carried.
    pub data: Vec<u8>,
    /// For an entry that ended a transfer that waited: what its sender
    /// said, WHERE THE APP IS A PARTY OF THE ADDRESS IT WAITED AT (so of
    /// the transfer that sent it there). Empty otherwise.
    pub sent_memo: String,
}

/// A page of an app's transfers: what was kept of a page of the user's
/// history, where that history goes on from, and the block it was read at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppTransferPage {
    pub items: Vec<AppTransferLine>,
    /// The number of the last entry the service READ where older entries
    /// remain (it can be past the last item: a page leaves entries out);
    /// empty where the history ends with this page.
    pub next: String,
    pub block: u32,
}

/// The bytes of hex digits, as an answer written as text has a transfer's
/// data.
fn bytes_of_hex(text: &str) -> Result<Vec<u8>> {
    let digit = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let digits = text.as_bytes();
    if digits.len() % 2 != 0 {
        return Err(query_error("a transfer's data is not whole bytes"));
    }
    digits
        .chunks(2)
        .map(|pair| Some(digit(pair[0])? << 4 | digit(pair[1])?))
        .collect::<Option<Vec<u8>>>()
        .ok_or_else(|| query_error("a transfer's data is not hex digits"))
}

impl PlaceJson {
    /// Whether `account` (by its number) is one of the address's two
    /// accounts: its trustee or its beneficiary.
    fn has(&self, account: u64) -> bool {
        account_value(&self.trustee).is_ok_and(|v| v == account)
            || account_value(&self.beneficiary).is_ok_and(|v| v == account)
    }

    fn parts(&self) -> (String, String, u8, u64) {
        (
            self.trustee.clone(),
            self.beneficiary.clone(),
            self.kind,
            self.tag,
        )
    }
}

impl TransferJson {
    /// Whether `app` (by its number) is a party of the transfer: one of
    /// the two accounts of the address the funds left or of the one they
    /// went to. No account (0) is a party of nothing.
    fn is_with(&self, app: u64) -> bool {
        app != 0 && (self.from.has(app) || self.to.has(app))
    }
}

impl RawHistory {
    /// The tokens of the transfers [`RawHistory::with_app`] keeps for
    /// `app`, each once: their decimal places are needed to write the
    /// amounts. (Not the page's other tokens: nothing is read because of
    /// a transfer the app is no party of.)
    pub fn token_ids_with(&self, app: &str) -> Result<Vec<u32>> {
        let app = account_value(app)?;
        let mut ids: Vec<u32> = self
            .0
            .edges
            .iter()
            .filter_map(|edge| edge.node.transfer.as_ref())
            .filter(|transfer| transfer.is_with(app))
            .map(|transfer| transfer.token_id)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        Ok(ids)
    }

    /// THE PAGE, OF ONE APP: the transfers in which `app` is a party (the
    /// trustee or the beneficiary of the address the funds left, or of
    /// the one they went to), newest first, each as the log holds it.
    /// Everything else of the page is left out: the user's transfers
    /// with anybody else, and the entries that are no transfer (a
    /// token's change, a sweep). So the page may hold fewer entries than
    /// were read, or none, with more to follow.
    ///
    /// WHAT THE SENDER OF A TRANSFER THAT WAITED SAID is another
    /// transfer's memo: it is told with the entry that ended the wait
    /// only where `app` is a party of the address the funds waited at
    /// (that address is the `to` of the transfer that sent them, so the
    /// app is a party of that transfer too). An app that only received
    /// what had waited between two others is not told their words.
    ///
    /// `app` is no account (the empty name): nothing is kept.
    pub fn with_app(self, app: &str, precisions: &BTreeMap<u32, u8>) -> Result<AppTransferPage> {
        let app = account_value(app)?;
        let mut items = Vec::new();
        for edge in self.0.edges {
            let Some(node) = edge.node.transfer else {
                continue;
            };
            if !node.is_with(app) {
                continue;
            }
            let seq = match &edge.cursor {
                serde_json::Value::String(text) => text.parse::<u64>().ok(),
                other => other.as_u64(),
            }
            .ok_or_else(|| query_error("a history entry has no number"))?;
            let units = raw_amount(&node.amount)?;
            let precision = precisions.get(&node.token_id).copied().unwrap_or(0);
            let sent_memo = match node.waited {
                Some(sent) if node.from.kind == kind::WAITING && node.from.has(app) => sent.memo,
                _ => String::new(),
            };
            items.push(AppTransferLine {
                seq,
                token_id: node.token_id,
                from: node.from.parts(),
                to: node.to.parts(),
                units,
                amount: decimal::format(units, precision),
                flags: node.flags,
                by: node.by,
                memo: node.memo,
                data: bytes_of_hex(&node.data)?,
                sent_memo,
            });
        }
        // (As `page`: older entries remain exactly when the service says
        // a page comes before this one, and the list goes on from the
        // last entry it READ.)
        let next = match self.0.page_info.end_cursor {
            Some(serde_json::Value::String(text)) if self.0.page_info.has_previous_page => text,
            Some(serde_json::Value::Number(n)) if self.0.page_info.has_previous_page => {
                n.to_string()
            }
            _ => String::new(),
        };
        Ok(AppTransferPage {
            items,
            next,
            block: self.1,
        })
    }
}

impl ActivityLine {
    /// The waiting transfer this entry ended, if it ended one: the token
    /// and the temporary escrow it left.
    pub fn ended(&self) -> Option<Waiting> {
        if self.from_kind != kind::WAITING {
            return None;
        }
        Some((
            self.token_id,
            Addr::tagged(
                account_value(&self.from_holder).ok()?,
                account_value(&self.from_owner).ok()?,
                kind::WAITING,
                self.waiting_tag,
            ),
        ))
    }
}

// (Its tests are `logic/tests.rs`, a module of the legacy plugin's crate
// (`lib.rs`: `logic_tests`), not of this file: this file is also included
// by path from the client plugin's crate, which has not the test model
// they run on and must not compile them.)

//! Everything the plugin does that needs no host: the text of its
//! queries, reading their answers into a `View`, applying events to it,
//! and turning it into what the wallet shows. Tested natively.

use crate::errors::ErrorType;
use psibase::AccountNumber;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use std::collections::BTreeMap;
use tokens2_core::events::{self, Event, Source};
use tokens2_core::view::{TokenInfo, View};
use tokens2_core::{decimal, hook, token_flag, user_flag, Hash};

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

const TOKEN_FIELDS: &str = "id precision flags nft issued burned maxIssued policy hooks iconHash";

fn snapshot_fields() -> String {
    format!(
        "sysToken userFlags tokens {{ {TOKEN_FIELDS} }} balances {{ tokenId amount }} \
         pending {{ creditor debitor tokenId amount }} balFlags {{ tokenId flags }} \
         agreed held {{ custodian account tokenId amount }}"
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

/// `user` is a signed-in account's name; `None` asks for what is public.
pub fn snapshot_query(user: Option<&str>, watch: &[u32]) -> Result<String> {
    let watch = id_list(watch);
    let fields = snapshot_fields();
    Ok(match user {
        Some(user) => {
            let user = account(user)?;
            format!("query {{ wallet(user: \"{user}\", watch: {watch}) {{ {fields} }} }}")
        }
        None => format!("query {{ publicView(watch: {watch}) {{ {fields} }} }}"),
    })
}

pub fn token_query(id: u32) -> String {
    format!("query {{ token(tokenId: {id}) {{ {TOKEN_FIELDS} }} }}")
}

pub fn tokens_query(ids: &[u32]) -> String {
    format!("query {{ tokens(ids: {}) {{ {TOKEN_FIELDS} }} }}", id_list(ids))
}

pub fn owned_tokens_query(user: &str) -> Result<String> {
    let user = account(user)?;
    Ok(format!("query {{ ownedTokens(user: \"{user}\") {{ {TOKEN_FIELDS} ownershipPending }} }}"))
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
    Ok(format!(
        "query {{ history({args}) {{ edges {{ cursor node {{ block {{ blockTime }} tokenId kind a b \
         amount memo }} }} pageInfo {{ hasPreviousPage }} }} }}"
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

/// The `data` of a GraphQL answer, or its first error.
fn data<T: DeserializeOwned>(json: &str) -> Result<T> {
    let response: Response<T> = serde_json::from_str(json).map_err(query_error)?;
    if let Some(error) = response.errors.and_then(|errors| errors.into_iter().next()) {
        return Err(query_error(error.message));
    }
    response.data.ok_or_else(|| query_error("no data"))
}

fn raw_amount(digits: &str) -> Result<u64> {
    digits.parse().map_err(|_| query_error(format!("not an amount: {digits}")))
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
    policy: String,
    hooks: u32,
    icon_hash: Option<String>,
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
                policy: account_value(&self.policy)?,
                hooks: self.hooks,
                icon,
            },
        ))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AmountJson {
    token_id: u32,
    amount: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PendingJson {
    creditor: String,
    debitor: String,
    token_id: u32,
    amount: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FlagsJson {
    token_id: u32,
    flags: u8,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HeldJson {
    custodian: String,
    account: String,
    token_id: u32,
    amount: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SnapshotJson {
    sys_token: u32,
    user_flags: u8,
    tokens: Vec<TokenJson>,
    balances: Vec<AmountJson>,
    pending: Vec<PendingJson>,
    bal_flags: Vec<FlagsJson>,
    agreed: Vec<u32>,
    held: Vec<HeldJson>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SnapshotData {
    wallet: Option<SnapshotJson>,
    public_view: Option<SnapshotJson>,
}

/// The view a `wallet` or `publicView` answer describes. `me` is the
/// account asked about (0 for the public view), `block` the block the
/// answer was read at, as whoever ran the query says (the node's socket
/// does, in its result message), and `watch` the tokens asked for: the
/// answer repeats none of them.
pub fn view_from_snapshot(json: &str, me: u64, block: u32, watch: &[u32]) -> Result<View> {
    let data: SnapshotData = data(json)?;
    let snapshot = data.wallet.or(data.public_view).ok_or_else(|| query_error("no view"))?;
    let mut view = View {
        me,
        block,
        sys_token: snapshot.sys_token,
        user_flags: snapshot.user_flags,
        watched: watch.iter().copied().filter(|id| *id != 0).collect(),
        ..View::default()
    };
    for token in &snapshot.tokens {
        let (id, info) = token.info()?;
        view.tokens.insert(id, info);
    }
    for row in &snapshot.balances {
        view.balances.insert(row.token_id, raw_amount(&row.amount)?);
    }
    for row in &snapshot.pending {
        let key = (account_value(&row.creditor)?, account_value(&row.debitor)?, row.token_id);
        view.pending.insert(key, raw_amount(&row.amount)?);
    }
    for row in &snapshot.bal_flags {
        view.bal_flags.insert(row.token_id, row.flags);
    }
    view.agreed = snapshot.agreed.iter().copied().collect();
    for row in &snapshot.held {
        let key = (account_value(&row.custodian)?, account_value(&row.account)?, row.token_id);
        view.held.insert(key, raw_amount(&row.amount)?);
    }
    Ok(view)
}

#[derive(Deserialize)]
struct TokenData {
    token: Option<TokenJson>,
}

/// The answer to `token_query`.
pub fn token_from_json(json: &str) -> Result<Option<(u32, TokenInfo)>> {
    let data: TokenData = data(json)?;
    data.token.map(|token| token.info()).transpose()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TokensData {
    tokens: Option<Vec<Option<TokenJson>>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OwnedJson {
    #[serde(flatten)]
    token: TokenJson,
    ownership_pending: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OwnedData {
    owned_tokens: Vec<OwnedJson>,
}

/// A token of the issuer's page: one the user owns, or one whose
/// ownership was sent to the user and waits to be accepted.
pub struct OwnedToken {
    pub id: u32,
    pub info: TokenInfo,
    pub ownership_pending: bool,
}

/// The answer to `owned_tokens_query`.
pub fn owned_from_json(json: &str) -> Result<Vec<OwnedToken>> {
    let data: OwnedData = data(json)?;
    data.owned_tokens
        .iter()
        .map(|owned| {
            let (id, info) = owned.token.info()?;
            Ok(OwnedToken { id, info, ownership_pending: owned.ownership_pending })
        })
        .collect()
}

/// The answer to `tokens_query`: the tokens that exist.
pub fn tokens_from_json(json: &str) -> Result<Vec<(u32, TokenInfo)>> {
    let data: TokensData = data(json)?;
    let list = data.tokens.ok_or_else(|| query_error("no tokens"))?;
    list.iter().flatten().map(|token| token.info()).collect()
}

// ---------------------------------------------------------------------
// Keeping the view current

/// The events of this service among one block's bodies, in order. Bodies
/// of other services, and bodies that are not an event of this one, are
/// passed over. `None`: the view already covers `block`.
pub fn block_events(view: &View, block: u32, bodies: &[Vec<u8>]) -> Option<Vec<Event>> {
    if block <= view.block {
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

/// Where a notice or the card leads: the wallet.
const WALLET_PATH: &str = "/";

/// Something to tell the user. Mirrors the WIT `notice` of `host:home`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub title: String,
    pub text: String,
    pub link: String,
}

/// The decimal places of every token the view holds. A view forgets a
/// token nothing of the user's mentions any more, so a notice about the
/// event that ended the mention needs the places from before it.
pub fn precisions(view: &View) -> BTreeMap<u32, u8> {
    view.tokens.iter().map(|(id, info)| (*id, info.precision)).collect()
}

/// What to tell `me` about one block's events: only what somebody else
/// did that concerns them. An event that echoes `me`'s own action (they
/// sent, accepted, declined, took back; they, as a custodian, held or
/// released) tells them nothing new and gives no notice. The events do
/// not say who acted, so "own action" is decided by `me`'s part in the
/// event. Amounts are written with the token's decimal places from
/// `precisions`; a token not listed is written whole.
pub fn notices(me: u64, precisions: &BTreeMap<u32, u8>, events: &[Event]) -> Vec<Notice> {
    let amount = |token: u32, raw: u64| {
        let places = precisions.get(&token).copied().unwrap_or(0);
        format!("{} of token #{token}", decimal::format(raw, places))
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
            // Sent to me and waiting for me to accept.
            Event::Credited { token, creditor, debitor, amount: raw, memo }
                if *debitor == me && *creditor != me =>
            {
                let from = account_name(*creditor);
                told.push(notice(format!("{from} sent you {}", amount(*token, *raw)), memo));
            }
            // Sent to me and already in my balance.
            Event::Transferred { token, from, to, amount: raw, memo }
                if *to == me && *from != me =>
            {
                let from = account_name(*from);
                told.push(notice(format!("You received {} from {from}", amount(*token, *raw)), memo));
            }
            // What I sent: accepted, declined.
            Event::Debited { token, creditor, debitor, amount: raw, memo }
                if *creditor == me && *debitor != me =>
            {
                let by = account_name(*debitor);
                told.push(notice(format!("{by} accepted {}", amount(*token, *raw)), memo));
            }
            Event::Rejected { token, creditor, debitor, amount: raw, memo }
                if *creditor == me && *debitor != me =>
            {
                let by = account_name(*debitor);
                told.push(notice(format!("{by} declined {}", amount(*token, *raw)), memo));
            }
            // What was sent to me and waiting: taken back by its sender.
            Event::Uncredited { token, creditor, debitor, amount: raw, memo }
                if *debitor == me && *creditor != me =>
            {
                let by = account_name(*creditor);
                told.push(notice(format!("{by} took back {}", amount(*token, *raw)), memo));
            }
            // Recalled by the token's issuer: from my balance, from what
            // I sent and was waiting, from what was waiting for me, or
            // from what a custodian and I had between us.
            Event::Recalled { token, from, source, amount: raw, memo } => {
                let what = amount(*token, *raw);
                let title = match source {
                    Source::Balance if *from == me => {
                        format!("The issuer recalled {what} from you")
                    }
                    Source::Pending(debitor) if *from == me => {
                        format!("The issuer recalled {what} that you sent to {}", account_name(*debitor))
                    }
                    Source::Pending(debitor) if *debitor == me => {
                        format!("The issuer recalled {what} that {} sent you", account_name(*from))
                    }
                    Source::Held(account) if *account == me => {
                        format!("The issuer recalled {what} that {} held for you", account_name(*from))
                    }
                    Source::Held(account) if *from == me => {
                        format!("The issuer recalled {what} that you held for {}", account_name(*account))
                    }
                    _ => continue,
                };
                told.push(notice(title, memo));
            }
            // A custodian and my tokens.
            Event::Held { token, custodian, account, amount: raw }
                if *account == me && *custodian != me =>
            {
                let by = account_name(*custodian);
                told.push(notice(format!("{by} now holds {} for you", amount(*token, *raw)), ""));
            }
            Event::Released { token, custodian, account, amount: raw }
                if *account == me && *custodian != me =>
            {
                let by = account_name(*custodian);
                told.push(notice(
                    format!("{by} released {} it held for you", amount(*token, *raw)),
                    "",
                ));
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
        .balances
        .iter()
        .filter(|(_, raw)| **raw != 0)
        .take(CARD_BALANCES)
        .map(|(token, raw)| {
            let places = view.tokens.get(token).map_or(0, |info| info.precision);
            (format!("Token #{token}"), grouped(&decimal::format(*raw, places)))
        })
        .collect();
    let waiting = view.pending.keys().filter(|(_, debitor, _)| *debitor == view.me).count();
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
    pub untransferable: bool,
    pub unrecallable: bool,
    pub policy_locked: bool,
    pub issued: String,
    pub burned: String,
    pub max_issued: String,
    pub policy: String,
    pub policy_overrides: bool,
    pub icon_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BalanceLine {
    pub token_id: u32,
    pub amount: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingLine {
    pub token_id: u32,
    pub creditor: String,
    pub debitor: String,
    pub amount: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldLine {
    pub custodian: String,
    pub account: String,
    pub token_id: u32,
    pub amount: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenSettingLine {
    pub token_id: u32,
    pub auto_accept: bool,
    pub keep_zero: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WalletData {
    pub user: String,
    pub block: u32,
    pub sys_token: u32,
    pub tokens: Vec<TokenDetails>,
    pub balances: Vec<BalanceLine>,
    pub pending: Vec<PendingLine>,
    pub keep_zero: bool,
    pub token_settings: Vec<TokenSettingLine>,
    /// The tokens whose terms the user has agreed to.
    pub agreed: Vec<u32>,
    /// What others hold for the user.
    pub held_for_me: Vec<HeldLine>,
    /// What the user, as a custodian, holds for others.
    pub holding: Vec<HeldLine>,
}

pub fn token_details(id: u32, info: &TokenInfo) -> TokenDetails {
    let amount = |raw| decimal::format(raw, info.precision);
    TokenDetails {
        id,
        precision: info.precision,
        untransferable: info.flags & token_flag::UNTRANSFERABLE != 0,
        unrecallable: info.flags & token_flag::UNRECALLABLE != 0,
        policy_locked: info.flags & token_flag::POLICY_LOCKED != 0,
        issued: amount(info.issued),
        burned: amount(info.burned),
        max_issued: amount(info.max_issued),
        policy: account_name(info.policy),
        policy_overrides: info.hooks & hook::OVERRIDE != 0,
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
    let held = |mine: bool| -> Vec<HeldLine> {
        view.held
            .iter()
            .filter(|((custodian, _, _), _)| (*custodian == view.me) == mine)
            .map(|((custodian, account, token), raw)| HeldLine {
                custodian: account_name(*custodian),
                account: account_name(*account),
                token_id: *token,
                amount: amount(*token, *raw),
            })
            .collect()
    };
    WalletData {
        user: account_name(view.me),
        block: view.block,
        sys_token: view.sys_token,
        tokens: view.tokens.iter().map(|(id, info)| token_details(*id, info)).collect(),
        balances: view
            .balances
            .iter()
            .map(|(token, raw)| BalanceLine { token_id: *token, amount: amount(*token, *raw) })
            .collect(),
        pending: view
            .pending
            .iter()
            .map(|((creditor, debitor, token), raw)| PendingLine {
                token_id: *token,
                creditor: account_name(*creditor),
                debitor: account_name(*debitor),
                amount: amount(*token, *raw),
            })
            .collect(),
        // Accepting automatically is said token by token: there is no
        // general setting to show.
        keep_zero: view.user_flags & user_flag::KEEP_ZERO != 0,
        token_settings: view
            .bal_flags
            .iter()
            .map(|(token, flags)| TokenSettingLine {
                token_id: *token,
                auto_accept: flags & user_flag::AUTO_DEBIT != 0,
                keep_zero: flags & user_flag::KEEP_ZERO != 0,
            })
            .collect(),
        agreed: view.agreed.iter().copied().collect(),
        held_for_me: held(false),
        holding: held(true),
    }
}

// ---------------------------------------------------------------------
// History

/// The name of a stored event, by `tokens2_core::events::Event::index`.
pub fn kind_name(kind: u8) -> Option<&'static str> {
    Some(match kind {
        3 => "minted",
        4 => "burned",
        5 => "recalled",
        6 => "transferred",
        7 => "credited",
        8 => "debited",
        9 => "uncredited",
        10 => "rejected",
        11 => "held",
        12 => "released",
        _ => return None,
    })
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
struct HistoryData {
    history: HistoryJson,
}

/// A page of history as the service answered: oldest first.
pub struct RawHistory(HistoryJson);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityLine {
    pub cursor: String,
    pub kind: String,
    pub token_id: u32,
    pub account: String,
    pub counterparty: String,
    pub amount: String,
    pub memo: String,
    pub time: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityPageData {
    pub items: Vec<ActivityLine>,
    pub next: String,
}

pub fn history_from_json(json: &str) -> Result<RawHistory> {
    let data: HistoryData = data(json)?;
    Ok(RawHistory(data.history))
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

    /// The page, newest first. `precisions` gives each token's decimal
    /// places; an amount of a token not listed is written whole.
    pub fn page(self, precisions: &BTreeMap<u32, u8>) -> Result<ActivityPageData> {
        let mut items = Vec::with_capacity(self.0.edges.len());
        for edge in self.0.edges.into_iter().rev() {
            let node = edge.node;
            let precision = precisions.get(&node.token_id).copied().unwrap_or(0);
            let cursor = match edge.cursor {
                serde_json::Value::String(text) => text,
                other => other.to_string(),
            };
            items.push(ActivityLine {
                cursor,
                kind: kind_name(node.kind).unwrap_or("unknown").to_string(),
                token_id: node.token_id,
                account: node.a,
                counterparty: node.b,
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
        Ok(ActivityPageData { items, next })
    }
}

#[cfg(test)]
mod tests;

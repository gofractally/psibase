//! The methods of the interface: reads answered from the tables (or, for
//! what is not kept, from the node), and commands, each one transaction.

use crate::api::{self, ApiHandler, Receipt};
use crate::callers::{self, Caller};
use crate::logic;
use crate::logic::List;
use crate::pages::At;
use crate::show::{self, Said};
use crate::standing::{Permission, Refusal};
use crate::state::{
    self, Approved, Asked, Balance, HeldRow, Issued, PaymentAsked, PaymentOf, Place, Reader,
    RequestRow, StandingRow, StandingTo, SubName, Token, Waiting,
};
use crate::ticket;
use psibase::services::token_types::Quantity;
use psibase::{AccountNumber, Memo, ServiceWrapper};
use psibase_client_plugin::names::kept;
use psibase_client_plugin::page::page_of;
use psibase_client_plugin::Remote;
use psibase_client_plugin::{host, Batch, Connection, Error, Page, Result, Row, Table};
use std::collections::BTreeMap;
use tokens::{Address, Wrapper as Service};
use tokens::{Kind, Proxies, Tag, Terms, TokenSettings, TransferFlags};
use tokens_core::kind;

pub struct Tokens;

/// Continues a list after what the tables hold: up to `size` rows from the
/// service's connections `lists`, one after the other, from `at`. Returns
/// the rows (as the lines of a wallet that holds nothing else), whether
/// there are more, the cursor to go on from, and the block the page was
/// read at. A read at a block: not kept, not folded with events.
///
/// A list goes on after the last key the plugin's own view holds of it
/// (`logic::held_through`: no query to learn where), and a list the view
/// holds whole is passed over without one. One call is ONE query,
/// whatever it holds: a page may come back short or EMPTY with more to
/// follow (a page of the user's rows none of which is of the kind asked for),
/// and whoever shows it asks again. Never a loop of queries here: that
/// would be a read of a whole list in one call.
async fn beyond(
    lists: &[List],
    mut at: At,
    size: usize,
) -> Result<(logic::WalletData, bool, String, u32)> {
    let (user, me) = (host::user(), state::me()?);
    let nothing = || {
        Ok((
            logic::WalletData::default(),
            false,
            String::new(),
            state::block(),
        ))
    };
    let list = loop {
        let Some(&list) = lists.get(at.list) else {
            return nothing();
        };
        if !at.cursor.is_empty() {
            break list;
        }
        match state::held_through(list) {
            Some(cursor) => {
                at.cursor = cursor;
                break list;
            }
            // Held whole: the next list, and nothing is asked.
            None => {
                at = At {
                    list: at.list + 1,
                    cursor: String::new(),
                }
            }
        }
    };
    // Read with the block the answer is of: the reply's own stamp (not the
    // field the service writes into its answer, which is used only where
    // the client gives no stamp).
    let query = logic::list_page_query(&user, list, size as u32, &at.cursor)?;
    let (answer, stamp) = read_stamped(query).await?;
    let (page, written) = logic::list_page_from_json(&answer, me)?;
    let block = stamp.map_or(written, |stamp| stamp.number);
    let (more, next) = match logic::held_through(&page, list) {
        Some(cursor) => (
            true,
            At {
                list: at.list,
                cursor,
            },
        ),
        // This list is at its end: more only if a later one goes on.
        None => (
            lists[at.list + 1..]
                .iter()
                .any(|later| state::held_through(*later).is_some()),
            At {
                list: at.list + 1,
                cursor: String::new(),
            },
        ),
    };
    // (What the senders of a page's waiting transfers said, in one query.)
    let memos = state::sent_memos(&user, &logic::waiting_in(&page)).await;
    Ok((logic::wallet(&page, &memos), more, next.text(), block))
}

/// A page read from the node as a connection. Every row's cursor is the
/// page's end: after any of them comes the page after this one.
fn node_page<T>(
    nodes: impl Iterator<Item = T>,
    more: bool,
    end: String,
    block: u32,
) -> Connection<T> {
    Connection {
        edges: nodes
            .map(|node| psibase_client_plugin::page::Edge {
                node,
                cursor: end.clone(),
            })
            .collect(),
        page_info: psibase_client_plugin::page::PageInfo {
            has_next_page: more,
            has_previous_page: true,
            start_cursor: end.clone(),
            end_cursor: end,
        },
        block,
    }
}

/// The node's cursor a page names, if it continues past the tables. Such a
/// list is read forward only.
fn at_node(page: &Page) -> Result<Option<(At, usize)>> {
    if page.before.as_deref().and_then(At::parse).is_some() {
        return Err(Error::new(
            "past the first rows a list is read forward: `first` and `after`",
        ));
    }
    let Some(at) = page.after.as_deref().and_then(At::parse) else {
        return Ok(None);
    };
    let (size, forward) = page.size()?;
    if !forward {
        return Err(Error::new(
            "past the first rows a list is read forward: `first` and `after`",
        ));
    }
    Ok(Some((at, size.max(1))))
}

/// A page of a table that reached the table's end, where the service said
/// the user has more rows: it goes on at the node.
fn goes_on<T>(mut rows: Connection<T>, page: &Page, more: bool, at: String) -> Connection<T> {
    if more && page.first.is_some() && !rows.page_info.has_next_page {
        rows.page_info.has_next_page = true;
        rows.page_info.end_cursor = at;
    }
    rows
}

fn infos(wallet: &logic::WalletData) -> BTreeMap<u32, api::TokenInfo> {
    wallet
        .tokens
        .iter()
        .map(|t| (t.id, crate::names::called(state::token_info(t))))
        .collect()
}

/// WHAT WAITS, IN THE ORDER A PERSON READS IT: by token, then by the
/// SPELLINGS of the sender and of the receiver (`kept::learn_of_held`),
/// then by tag. The rows come in the order of the accounts' numbers (the
/// table's key, the node's list). A page is put in order within itself:
/// which rows a page holds, and its two ends' cursors, stay the key's.
async fn waiting_in_order<T>(
    rows: &mut [T],
    of: impl Fn(&T) -> (u32, &str, &str, u64),
) -> Result<()> {
    kept::learn_of_held(rows.iter().flat_map(|row| {
        let (_, creditor, debitor, _) = of(row);
        [creditor, debitor]
    }))
    .await?;
    rows.sort_by_cached_key(|row| {
        let (token, creditor, debitor, tag) = of(row);
        (
            token,
            kept::written_held(creditor),
            kept::written_held(debitor),
            tag,
        )
    });
    Ok(())
}

/// What a row of `waiting` is ordered by (`waiting_in_order`).
fn in_waiting_order(
    edge: &psibase_client_plugin::page::Edge<api::PendingTransfer>,
) -> (u32, &str, &str, u64) {
    let w = &edge.node;
    (w.token_id, &w.creditor, &w.debitor, w.tag)
}

fn pending_transfer(
    w: Waiting,
    tokens: &BTreeMap<u32, api::TokenInfo>,
    user: &str,
) -> api::PendingTransfer {
    api::PendingTransfer {
        settling: state::is_settling(&w).then_some(true),
        token: label(tokens, w.token_id),
        token_id: w.token_id,
        incoming: api::same_account(&w.debitor, &user),
        creditor: w.creditor,
        debitor: w.debitor,
        amount: w.amount,
        memo: w.memo,
        tag: w.tag,
        frozen: w.frozen,
    }
}

/// WHAT IS HELD FOR THE USER, IN THE ORDER A PERSON READS IT: by token,
/// then by the keeper's SPELLING, then by type and tag (as
/// `waiting_in_order`, and a page within itself as there).
async fn held_in_order<T>(rows: &mut [T], of: impl Fn(&T) -> (u32, &str, u8, u64)) -> Result<()> {
    kept::learn_of_held(rows.iter().map(|row| of(row).1)).await?;
    rows.sort_by_cached_key(|row| {
        let (token, custodian, kind, tag) = of(row);
        (token, kept::written_held(custodian), kind, tag)
    });
    Ok(())
}

/// What a row of `held_for_me` is ordered by (`held_in_order`).
fn in_held_order(edge: &psibase_client_plugin::page::Edge<api::Held>) -> (u32, &str, u8, u64) {
    let h = &edge.node;
    (h.token_id, &h.custodian, h.kind, h.tag)
}

fn held(h: HeldRow, tokens: &BTreeMap<u32, api::TokenInfo>) -> api::Held {
    api::Held {
        token: label(tokens, h.token_id),
        token_id: h.token_id,
        custodian: h.custodian,
        amount: h.amount,
        kind: h.kind,
        tag: h.tag,
        withdrawable: h.withdrawable,
        whole_only: h.whole_only,
        frozen: h.frozen,
    }
}

/// A read of the node that names no block and whose answer says the
/// block it was read at (`host::read`): its text and that stamp (`None`:
/// the node said none). For what is shown or kept WITH its block. A read
/// that fails is the caller's failure, in the host's words: nothing is
/// asked in another form instead (every host has `read`).
async fn read_stamped(
    query: String,
) -> Result<(String, Option<psibase_client_plugin::stamp::Stamp>)> {
    let read = host::read(query).await?;
    Ok((
        String::from_utf8(read.body).map_err(|_| Error::new("the wallet's answer is not text"))?,
        read.block,
    ))
}

/// What a read of the node made for a block came to.
pub(crate) enum AsOf<T> {
    /// Its answer: of that block or later (or of a node that says no
    /// block: there is nothing to hold it to).
    Taken(T),
    /// THE NODE ANSWERED FROM BEFORE THAT BLOCK. What it says is not what
    /// is so as of the change the read was made because of: it is
    /// nobody's answer, and is not looked at.
    Behind,
}

impl<T> AsOf<T> {
    /// The answer, for a caller that has nothing to answer from
    /// meanwhile (a call, not an open query): a read the node answered
    /// from before its block is that call's failure, in words. (A read
    /// that names no block, 0, is never that.)
    pub(crate) fn whole(self) -> Result<T> {
        match self {
            AsOf::Taken(value) => Ok(value),
            AsOf::Behind => Err(Error::new(
                "the node answered from before the block the wallet is at: ask again",
            )),
        }
    }

    pub(crate) fn map<U>(self, with: impl FnOnce(T) -> U) -> AsOf<U> {
        match self {
            AsOf::Taken(value) => AsOf::Taken(with(value)),
            AsOf::Behind => AsOf::Behind,
        }
    }
}

/// THE READ OF THE NODE MADE FOR A BLOCK: a read that is made because of
/// something of a block (an event; the user's own applied command; the
/// block the tables are at) is made with this.
///
/// `at_least`: the block the answer must be of, or later
/// (`state::read_floor` when the read was first made after the change).
/// The node is asked for that block (`host::read_at`), and the answer
/// says the block it was read at: its text, and that block's number
/// (`None`: the node said none, and there is nothing to hold the answer
/// to). An answer stamped BELOW `at_least` is [`AsOf::Behind`].
///
/// 0 MEANS "NO FLOOR", and is not a second way of asking for a block: a
/// call is made because of nothing (and a query can be opened before the
/// tables are at any block), so there is no block to ask the node for and
/// none to hold its answer to; it is the plain query, and whatever the
/// node answers is taken.
///
/// EVERY HOST HAS `read_at` (the Supervisor's, the terminal client's, the
/// chain tests'). One that refuses it is at fault, and the read fails
/// with the host's words: nothing is asked in another form instead.
///
/// WHAT IS NOT READ SO, and why:
/// - `state::supply_missing` (the details of tokens the view has come to
///   mention): asked again with every update while any is missing, so a
///   node that does not know a token yet is asked again by itself; the
///   subscription waits on it;
/// - `state::sent_memos` (what the senders of the waiting transfers said,
///   read once when the wallet's query is answered): a memo beside a row,
///   left out where the history cannot say it, with nothing that would
///   make the read again;
/// - `state::issued_page` and every other page read by a cursor in a
///   CALL: a call names no block (above). (Those whose answer is shown
///   with its block ask `host::read`: [`read_stamped`].)
pub(crate) async fn read_as_of(
    query: String,
    at_least: u32,
) -> Result<AsOf<(String, Option<u32>)>> {
    if at_least == 0 {
        return Ok(AsOf::Taken((host::query(query).await?, None)));
    }
    let read = host::read_at(query, at_least).await?;
    if read
        .block
        .as_ref()
        .is_some_and(|stamp| stamp.number != 0 && stamp.number < at_least)
    {
        return Ok(AsOf::Behind);
    }
    Ok(AsOf::Taken((
        String::from_utf8(read.body).map_err(|_| Error::new("the wallet's answer is not text"))?,
        read.block.map(|stamp| stamp.number),
    )))
}

/// A token's details: from the tables if the wallet mentions it, otherwise
/// asked of the node (and not kept).
async fn token(id: u32) -> Result<Option<api::TokenInfo>> {
    token_as_of(id, 0).await?.whole()
}

/// The same, where the node is asked, for the block `floor`
/// ([`read_as_of`]). (What the tables hold is of the block they are at.)
pub(crate) async fn token_as_of(id: u32, floor: u32) -> Result<AsOf<Option<api::TokenInfo>>> {
    // (Called by its issuer's spelling: `names::calling`. The row keeps
    // the label made of the text of the issuer's number.)
    if let Some(row) = Table::<Token>::new().get(&id).await? {
        return Ok(AsOf::Taken(Some(crate::names::calling(row.info).await?)));
    }
    let AsOf::Taken((answer, _)) = read_as_of(logic::token_query(id), floor).await? else {
        return Ok(AsOf::Behind);
    };
    match logic::token_from_json(&answer)? {
        Some((id, info)) => Ok(AsOf::Taken(Some(
            crate::names::calling(state::token_info(&logic::token_details(id, &info))).await?,
        ))),
        None => Ok(AsOf::Taken(None)),
    }
}

/// THE TOKEN A TYPED TEXT NAMES (`logic::token_name`), for `find_token`
/// and for every form's token field: `Ok(None)` where there is no such
/// token. The inner `Err`, which names no token: a number written with an
/// account that is not the issuer of the token of that number
/// (`logic::number_is_of`), or an issuer no account is stored under
/// (`names::no_account`).
///
/// THE ISSUER A LABEL IS WRITTEN WITH IS A SPELLING: its account is the
/// one the host has stored under exactly it (`names::issuer`), and the
/// node is asked for the token of that account's NUMBER. One word ("psi")
/// names a token, not an account: where no account is spelled so there is
/// no such token.
///
/// `floor`: the block what is asked of the node is read for ([`read_as_of`]).
async fn typed_token(
    name: &str,
    floor: u32,
) -> Result<AsOf<std::result::Result<Option<api::TokenInfo>, String>>> {
    match logic::token_name(name)? {
        logic::TokenName::Number { id, issuer } => {
            if let Some(written) = &issuer {
                if crate::names::issuer(written).await?.is_none() {
                    return Ok(AsOf::Taken(Err(crate::names::no_account(written))));
                }
            }
            let AsOf::Taken(found) = token_as_of(id, floor).await? else {
                return Ok(AsOf::Behind);
            };
            if let Some(token) = &found {
                if let Err(not_issuers) =
                    logic::number_is_of(issuer.as_deref(), id, &token.issuer, &token.label)
                {
                    return Ok(AsOf::Taken(Err(not_issuers.to_string())));
                }
            }
            Ok(AsOf::Taken(Ok(found)))
        }
        logic::TokenName::Named { issuer, name } => {
            let Some(account) = crate::names::issuer(&issuer).await? else {
                return Ok(AsOf::Taken(match name.text() {
                    Some(word) if word == issuer => Ok(None),
                    _ => Err(crate::names::no_account(&issuer)),
                }));
            };
            let AsOf::Taken((answer, _)) = read_as_of(
                logic::token_by_name_query(&account.to_string(), &name),
                floor,
            )
            .await?
            else {
                return Ok(AsOf::Behind);
            };
            match logic::token_by_name_from_json(&answer)? {
                Some((id, info)) => Ok(AsOf::Taken(Ok(Some(
                    crate::names::calling(state::token_info(&logic::token_details(id, &info)))
                        .await?,
                )))),
                None => Ok(AsOf::Taken(Ok(None))),
            }
        }
    }
}

/// `find_token`, for the block `floor`.
pub(crate) async fn find_token_as_of(
    name: &str,
    floor: u32,
) -> Result<AsOf<Option<api::TokenInfo>>> {
    Ok(match typed_token(name, floor).await? {
        AsOf::Taken(found) => AsOf::Taken(found.map_err(Error::new)?),
        AsOf::Behind => AsOf::Behind,
    })
}

/// The signed-in user's OWN balance of one token, for the wallet's own
/// view's keyed list (`live`: `balancesOf`): from the wallet's tables
/// where the token is there, otherwise the user's one record for it, by
/// its key ("0" where there is none). `None`: there is no such token.
pub async fn own_balance(token_id: u32) -> Result<Option<api::OneBalance>> {
    let Some(info) = token(token_id).await? else {
        return Ok(None);
    };
    state::ready().await?;
    let text = match Table::<Balance>::new().get(&token_id).await? {
        Some(balance) => balance.amount,
        None => match logic::user_balance_from_json(
            &host::query(logic::balance_query(&host::user(), token_id)?).await?,
        )? {
            Some(line) => line.balance,
            None => "0".to_string(),
        },
    };
    let waiting = waits_for_user(token_id, info.precision).await?;
    Ok(Some(api::OneBalance {
        units: logic::parse_amount(&text, info.precision)?,
        text,
        waiting_text: waiting.map(|units| tokens_core::decimal::format(units, info.precision)),
        waiting,
    }))
}

/// The most rows one read of the table of waiting transfers takes when
/// what waits of a token is summed ([`waits_for_user`]): a token's own
/// rows are few, and a page reaches into the next token's.
const WAITING_PAGE: u32 = 16;

thread_local! {
    /// How many pages of the table of waiting transfers were read to sum
    /// what waits ([`waiting_reads`]).
    static WAITING_READS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// How many pages of the table of waiting transfers this instance has
/// read to sum what waits of a token: the cost of `OneBalance.waiting`,
/// which an app with the read grant can ask of many tokens as often as it
/// likes. The table is in the plugin's own memory, so no host sees these
/// reads: a test counts them here.
pub fn waiting_reads() -> u64 {
    WAITING_READS.with(std::cell::Cell::get)
}

/// WHAT WAITS FOR THE USER TO ACCEPT, OF ONE TOKEN (`OneBalance.waiting`):
/// the sum of the transfers sent to the user that are theirs to take
/// now, from the wallet's tables alone. Not summed: a transfer the issuer
/// froze, one this plugin has already sent a transaction for, and what
/// the user sent. `None`: the user has more rows of what is held for
/// them than the tables hold, so a sum of these would say too little.
///
/// ONLY THE TOKEN'S OWN ROWS ARE READ. A row's key begins with its
/// token's number (a key is its members' keys one after the other), so
/// the key of the number ALONE sorts before every row of that token: the
/// table is read from there, a page at a time, until a row of another
/// token comes or the table ends. No other token's rows are walked to
/// answer for this one.
async fn waits_for_user(token: u32, precision: u8) -> Result<Option<u64>> {
    if state::more_of(logic::List::Mine) {
        return Ok(None);
    }
    let user = host::user();
    let mut sum = 0u64;
    let mut after = psibase_client_plugin::page::cursor_of(&psio::to_key(&token));
    loop {
        WAITING_READS.with(|reads| reads.set(reads.get() + 1));
        let rows = Table::<Waiting>::new()
            .range(Page::after(WAITING_PAGE, after))
            .await?;
        for row in rows.nodes() {
            if row.token_id != token {
                return Ok(Some(sum));
            }
            if api::same_account(&row.debitor, &user) && !row.frozen && !state::is_settling(row) {
                // (The rows are what the node said: their sum is held to
                // what a number holds, in words, and never wraps.)
                sum = sum
                    .checked_add(logic::parse_amount(&row.amount, precision)?)
                    .ok_or_else(|| {
                        Error::new(format!(
                            "more of token {token} waits for you than can be counted"
                        ))
                    })?;
            }
        }
        if !rows.page_info.has_next_page {
            return Ok(Some(sum));
        }
        after = rows.page_info.end_cursor.clone();
    }
}

/// THE SETTINGS OF A TOKEN CREATED TO LET ITS ISSUER SEE ALL: that (16),
/// and the record of its transfers kept from the start (8): what the
/// issuer was promised to see is every transfer, and only a kept record
/// has them.
const SEES_AND_KEEPS: u8 =
    tokens_core::token_flag::ISSUER_SEES_ALL | tokens_core::token_flag::KEEPS_HISTORY;

async fn known_token(id: u32) -> Result<api::TokenInfo> {
    token(id)
        .await?
        .ok_or_else(|| Error::from(crate::errors::ErrorType::TokenNotFound(id)))
}

fn label(tokens: &BTreeMap<u32, api::TokenInfo>, id: u32) -> String {
    tokens
        .get(&id)
        .map(|t| t.label.clone())
        .unwrap_or_else(|| show::unknown_token(id))
}

/// The details of the tokens a page mentions.
async fn tokens_of(ids: impl Iterator<Item = u32>) -> Result<BTreeMap<u32, api::TokenInfo>> {
    let mut tokens = BTreeMap::new();
    for id in ids {
        if !tokens.contains_key(&id) {
            if let Some(info) = token(id).await? {
                tokens.insert(id, info);
            }
        }
    }
    Ok(tokens)
}

fn signed_in() -> Result<AccountNumber> {
    let user = host::user();
    if user.is_empty() {
        return Err(crate::errors::ErrorType::NotSignedIn.into());
    }
    Ok(logic::account(&user)?)
}

/// What the wallet's own view alone asks (`Caller::OwnView`): every
/// command, every setting and every read of what the account holds. The
/// dispatcher held the message to its method's class already; this holds
/// where a method of another class is given the work of one of these.
fn own_view_only() -> Result<()> {
    callers::held_to(Caller::OwnView, "command")
}

fn memo(text: &str) -> Result<Memo> {
    logic::check_memo(text)?;
    Memo::new(text.to_string()).map_err(|_| crate::errors::ErrorType::MemoTooLong.into())
}

/// The issuer's record for an account, by the service's verb for it:
/// `allowHolder` (approved), `denyHolder` (rejected), `forgetHolder`
/// (nothing recorded any more).
async fn record_holder(token: u32, account: String, recorded: logic::Standing) -> Result<Receipt> {
    own_view_only()?;
    signed_in()?;
    let holder = crate::names::named(&account).await?;
    let info = known_token(token).await?;
    let name = show::name_of(&info);
    let (action, said) = match recorded {
        logic::Standing::Approved => (
            Service::pack().allowHolder(token, holder),
            format!("Approved: @{holder} may accept {name}"),
        ),
        logic::Standing::Rejected => (
            Service::pack().denyHolder(token, holder),
            format!("Rejected: @{holder} may not accept {name}"),
        ),
        logic::Standing::None => (
            Service::pack().forgetHolder(token, holder),
            format!("Nothing is recorded for @{holder} and {name} any more"),
        ),
    };
    let did = done(said, &[&holder.to_string()]);
    command(
        did,
        format!(
            "record {} for {holder} on {}",
            standing_name(recorded),
            info.label.clone()
        ),
        action,
    )
    .await
}

/// The room the wallet asks for in a person's files, in bytes: for the
/// icons of the tokens they issue (each at most
/// `logic::MAX_ICON_SIZE`). The person may give another number.
const ICON_ROOM: u64 = 1_048_576;

/// Where a token's icon is kept in the wallet's folder of its issuer's
/// files (`apps/tokens/` + this): one file per token.
fn icon_path(token: u32) -> String {
    format!("icons/{token}")
}

/// The Files app's plugin, for the wallet's folder of the user's files.
fn files() -> ipfs_client_api::apps::api::Proxy<Remote> {
    ipfs_client_api::apps::api::Proxy(Remote::new(ipfs_client_api::SERVICE))
}

/// Why an icon is not set by somebody who is not the token's issuer.
fn icon_not_issuers(name: &str, issuer: &str) -> String {
    format!("Only a token's issuer sets its icon: {name} is issued by @{issuer}.")
}

/// Why a cancelled token is given no icon.
fn icon_of_cancelled(name: &str) -> String {
    format!("{name} is cancelled: its icon cannot be changed.")
}

/// One command: recorded as a request, submitted as one transaction of one
/// action, and answered when that was applied or has failed. `did`: what
/// it will have done, in words (`done`), HANDED IN by the method that
/// gives the command and carried through every await to the receipt: the
/// words are never put down anywhere two commands in flight could reach.
async fn command(did: Said, what: String, action: psibase::Action) -> Result<Receipt> {
    commands(did, what, vec![action]).await
}

/// One command of several actions of this service, in order, in ONE
/// transaction: all are applied or none.
async fn commands(did: Said, what: String, actions: Vec<psibase::Action>) -> Result<Receipt> {
    let request = state::request_asked(what).await?;
    let mut transaction = host::transaction();
    for action in actions {
        transaction.add(action.method.to_string(), action.rawData.to_vec());
    }
    let outcome = transaction.submit().await;
    finished(request, outcome, Some(did)).await
}

/// What a command will have done, in words, with the accounts it names.
fn done(text: String, names: &[&str]) -> Said {
    Said {
        text,
        names: names
            .iter()
            .filter(|n| !n.is_empty())
            .map(|n| n.to_string())
            .collect(),
        send: false,
    }
}

/// What became of a submitted command: recorded in its request, and the
/// ONE place a receipt is made. `host::submit` comes back in these ways
/// (clpsi: driver.rs `outcome_of`; the browser: host.ts `submit`,
/// supervisor.ts `hostSubmit`):
/// - `Ok(Applied { block: Some })`: applied, the node named the block;
/// - `Ok(Applied { block: None })`: applied, the node's reply named none;
/// - `Err` of the kind `unknown-outcome`: sent, and the host gave up
///   hearing of it (the push's connection failed; the signing page
///   closed): it may be applied;
/// - any other `Err` (`chain`, `declined`, `host` for held and not tried,
///   `key-replaced`, `out-of-fuel`, ...): not applied.
/// Only the first two are an `Applied`, and only an `Applied` reaches
/// `receipt`: an `Err` leaves by `?` before it. The unknown outcome is
/// said in the command's own words (`show::not_known_text`), as a failure
/// of that kind; the host's reason goes to the log.
async fn finished(
    request: api::Request,
    outcome: Result<host::Applied>,
    did: Option<Said>,
) -> Result<Receipt> {
    let outcome = match (outcome, &did) {
        (Err(error), Some(said))
            if error.kind() == psibase_client_plugin::kind::UNKNOWN_OUTCOME =>
        {
            psibase_client_plugin::log(&format!(
                "request {}: no word of its outcome: {}",
                request.id,
                error.text()
            ));
            Err(Error::of(
                psibase_client_plugin::kind::UNKNOWN_OUTCOME,
                show::not_known_text(&said.text, said.send),
            ))
        }
        (outcome, _) => outcome,
    };
    state::request_done(request.clone(), &outcome).await?;
    let applied = outcome?;
    // The tables are behind the user's own command until its block's
    // events have come: nothing is refused on them before (`state::basis`).
    state::applied(applied.block.as_ref().map(|b| b.number));
    Ok(receipt(request.id, applied, did))
}

/// A receipt with its words: "<what was done>: applied in block N". Made
/// from an `Applied` only (`finished`): there is no other way in.
fn receipt(request: u64, applied: host::Applied, done: Option<Said>) -> Receipt {
    let block = applied.block.as_ref().map(|b| b.number);
    Receipt {
        request,
        block,
        transaction: applied.id,
        text: done
            .as_ref()
            .map(|said| show::receipt_text(&said.text, block)),
        names: done.map(|said| said.names),
    }
}

/// A receipt of what needs no transaction: its words alone.
fn said(text: String, names: &[&str]) -> Receipt {
    Receipt {
        text: Some(text),
        names: Some(names.iter().map(|n| n.to_string()).collect()),
        ..Receipt::default()
    }
}

/// An amount as typed, more than zero, in the smallest unit; or THE
/// refusal (`show::not_an_amount`), the same wherever one is typed.
fn units_of(text: &str, precision: u8) -> Result<u64> {
    show::amount_units(text, precision).map_err(Error::new)
}

/// The same where zero is an amount (a limit, a conversion).
fn typed_units(text: &str, precision: u8) -> Result<u64> {
    show::to_units(text, precision)
        .ok_or_else(|| Error::new(show::not_an_amount(text, Some(precision))))
}

/// An amount with its token, as it is shown: "1,204.5000 psi".
fn amt(units: u64, token: &api::TokenInfo) -> String {
    show::amount_text(
        &show::from_units(units, token.precision),
        &show::name_of(token),
    )
}

/// As [`add`], with the wallet's word that the user allowed the action: see
/// `SharedTransaction::add_allowed`. Called only where an approval was just
/// used up or a standing permission was just counted.
async fn add_allowed(
    tx: &host::SharedTransaction,
    action: psibase::Action,
    how: host::Allowed,
) -> Result<()> {
    tx.add_allowed(action.method.to_string(), action.rawData.to_vec(), how)
        .await
}

async fn add(tx: &host::SharedTransaction, action: psibase::Action) -> Result<()> {
    tx.add(action.method.to_string(), action.rawData.to_vec())
        .await
}

/// The other app whose plugin is calling, for its own page
/// (`Caller::OtherApp`): its name, by the broker's stamp. Not a view, not
/// the host, not this app's plugin, and not a plugin that a third app's
/// page had called on the way.
fn calling_app() -> Result<String> {
    callers::held_to(Caller::OtherApp, "request")?;
    Ok(host::sender())
}

/// The app whose plugin asks about ITS OWN DATA (`Caller::OwnData`), on
/// whatever page's chain of calls: its name, the broker's stamp. The
/// method that calls this reads only addresses with THAT account as
/// their trustee or their beneficiary, keyed on it.
fn own_data_app() -> Result<String> {
    callers::held_to(Caller::OwnData, "read")?;
    Ok(host::sender())
}

thread_local! {
    /// (app, token): the user declined that app a standing permission for
    /// that token; until this instance ends it is not asked about again.
    static REFUSED: std::cell::RefCell<std::collections::BTreeSet<(String, u32)>> = Default::default();
}

/// Whether a row of what is held for the user is one of the user's own
/// sub-accounts: held by the user for the user, of the wallet's two types,
/// with a tag.
fn is_sub(row: &HeldRow, me: &str) -> bool {
    api::same_account(&row.custodian, &me)
        && row.tag != 0
        && matches!(row.kind, api::sub_account::KEPT | api::sub_account::PASSING)
}

/// A sub-account's name as a person typed it, and its tag: THE NAME'S
/// 64-BIT CODE (`api::tag_of_name`: the coder of a token's name). No
/// hash and nothing kept beside it: the name is read back from the tag
/// on any device. What is typed is trimmed and LOWER-CASED first (a name
/// has no capitals); what is then no name (a space inside, another
/// script, a digit first, more than 18 characters, a code that does not
/// fit 64 bits) is refused in words: `a sub-account's name: <why>`.
pub fn sub_tag(name: &str) -> Result<(String, u64)> {
    api::typed_name(name).map_err(|why| Error::new(format!("a sub-account's name: {why}")))
}

/// A tag as a person typed it in a form, or as a row put it there
/// (`api::typed_tag`), at an address of type `kind` that is the user's
/// own (`own_pocket`) or not: nothing, or a number's decimal digits; a
/// word only at one of the user's own sub-accounts, where it is the
/// sub-account's name. Anywhere else a word is refused.
fn typed_tag(text: &str, kind: u8, own_pocket: bool) -> Result<u64> {
    api::typed_tag(text, kind, own_pocket).map_err(Error::new)
}

/// The tag of a transfer that waits, as its row put it in the draft: its
/// number, never a word.
fn waiting_tag(text: &str) -> Result<u64> {
    typed_tag(text, tokens_core::kind::WAITING, false)
}

/// How a pocket of the user's own, of type `kind`, is called
/// (`api::tag_name`, the one rule): the name its tag is the code of where
/// it is a sub-account with one; else the tag's number in decimal digits,
/// and `false`.
fn sub_name(tag: u64, kind: u8) -> (String, bool) {
    match api::tag_name(tag, kind, true) {
        Some(name) => (name, true),
        None => (tag.to_string(), false),
    }
}

/// The type of the user's sub-account of `token` with this tag, if it is
/// there: from the tables, else asked of the node BY ITS ADDRESS (the
/// service's `address(tokenId, trustee, beneficiary, kind, tag)`: one
/// read by key). The address follows from the name
/// (user.user.<type>.<tag>).
async fn sub_kind(me: AccountNumber, token: u32, tag: u64) -> Result<Option<u8>> {
    state::ready().await?;
    let owner = me.to_string();
    for kind in [api::sub_account::KEPT, api::sub_account::PASSING] {
        let key = (token, me.value, kind, tag);
        if Table::<HeldRow>::new().get(&key).await?.is_some() {
            return Ok(Some(kind));
        }
    }
    if !state::more_of(List::Mine) {
        // The tables hold all that is held for the user: it is not there.
        return Ok(None);
    }
    // Asked of the service by its address: one read by key for each type.
    for kind in [api::sub_account::KEPT, api::sub_account::PASSING] {
        let query = format!(
            r#"query {{ address(tokenId: {token}, trustee: "{owner}", beneficiary: "{owner}", kind: {kind}, tag: "{tag}") {{ amount }} }}"#
        );
        let answer: serde_json::Value = serde_json::from_str(&host::query(query).await?)
            .map_err(|e| Error::new(format!("the wallet's service: {e}")))?;
        if let Some(error) = answer["errors"].get(0) {
            return Err(Error::new(format!(
                "the wallet's service refused the query: {}",
                error["message"].as_str().unwrap_or("?")
            )));
        }
        if !answer["data"]["address"].is_null() {
            return Ok(Some(kind));
        }
    }
    Ok(None)
}

/// The address of the user's sub-account `name` of `token`: its type is
/// what the chain says (it exists), else what this device recorded when
/// it was made (emptied, and gone from the chain), else it is not known.
async fn sub_address(me: AccountNumber, token: u32, name: &str) -> Result<(String, Address)> {
    let (name, tag) = sub_tag(name)?;
    // On the chain under the name; else what this device recorded when
    // it made it (emptied, and gone from the chain).
    let kind = match sub_kind(me, token, tag).await? {
        Some(kind) => Some(kind),
        None => Table::<SubName>::new()
            .get(&tag)
            .await?
            .map(|made| made.kind),
    };
    let Some(kind) = kind else {
        return Err(Error::new(format!(
            "you have no sub-account called {name}: make it first"
        )));
    };
    Ok((
        name,
        Address {
            trustee: me,
            beneficiary: me,
            kind: Kind(kind),
            tag: Tag(tag),
        },
    ))
}

fn same_request(row: &Asked, request: &Asked) -> bool {
    row.app == request.app
        && row.what == request.what
        && (
            row.token_id,
            row.each.as_str(),
            row.total.as_str(),
            row.days,
        ) == (
            request.token_id,
            request.each.as_str(),
            request.total.as_str(),
            request.days,
        )
}

/// 16 bytes of the host's randomness. A module built for WASI has it from
/// `random_get`, which every host of client plugins gives (the terminal
/// client's is the system's generator, a browser's `crypto.getRandomValues`).
#[cfg(target_os = "wasi")]
fn random_bytes() -> Result<[u8; 16]> {
    #[link(wasm_import_module = "wasi_snapshot_preview1")]
    extern "C" {
        fn random_get(buffer: *mut u8, length: usize) -> i32;
    }
    let mut bytes = [0u8; 16];
    if unsafe { random_get(bytes.as_mut_ptr(), bytes.len()) } != 0 {
        return Err(Error::new("the host gave no randomness"));
    }
    Ok(bytes)
}

/// (Not as a module: the native tests.)
#[cfg(not(target_os = "wasi"))]
fn random_bytes() -> Result<[u8; 16]> {
    use std::io::Read;
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|_| Error::new("no randomness"))?;
    Ok(bytes)
}

/// A new request's id: 128 random bits as 32 hex digits. It grants
/// nothing: it names a record on this device; but it is carried in an
/// address, so it cannot be guessed and says nothing of who asked or when.
fn new_id() -> Result<String> {
    let bytes = random_bytes()?;
    // A host whose generator is a stub must not hand out one id for all.
    if bytes == [0u8; 16] {
        return Err(Error::new("the host gave no randomness"));
    }
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Another app's request that only the user can decide: it is written
/// down (one for an app and a kind; asked again with other limits, the
/// newer takes its place), the client is asked to bring THE WALLET'S OWN
/// VIEW forward, which explains it and takes the decision, and the caller
/// is answered `needs-user` at once: this is that answer. Nothing waits
/// here. When the decision is made the broker delivers the caller's
/// request once more.
async fn to_the_user(mut request: Asked, about: &str) -> Error {
    let table = Table::<Asked>::new();
    let recorded = async {
        let rows = table
            .range(Page::first(psibase_client_plugin::page::MAX_PAGE))
            .await?;
        let mut id = None;
        let (user, now) = (host::user(), now_seconds());
        for row in rows.nodes().filter(|row| {
            row.app == request.app && row.what == request.what && asked_of_me(row, &user)
        }) {
            if same_request(row, &request)
                && row.status == api::decision::WAITING
                && !past(row, now)
            {
                id = Some(row.id.clone());
            } else {
                table.erase(&row.id).await?;
            }
        }
        if let Some(id) = id {
            return Ok::<String, Error>(id);
        }
        // A new id for every request, also for one that takes the place
        // of another: a screen that shows the older one cannot decide the
        // newer under its id.
        request.id = new_id()?;
        request.origin = host::origin();
        request.status = api::decision::WAITING.to_string();
        request.asked_at = now;
        request.user = Some(user);
        request.decide_by = Some(now + api::DECIDE_WITHIN);
        table.put(&request).await?;
        state::decisions_changed();
        Ok(request.id.clone())
    }
    .await;
    match recorded {
        Ok(id) => shown_to_the_user(&id, &request.app, about).await,
        Err(error) => error,
    }
}

/// The answer to a caller whose request is on record under `id`: the
/// wallet's own view is asked for (shown now, or not: nobody is there, or
/// the client is one where that means leaving the page; the request is on
/// record either way), and the failure is `needs-user` with the id, in
/// the form the broker holds the caller's request for.
async fn shown_to_the_user(id: &str, app: &str, about: &str) -> Error {
    let _ = host::present("request", id.to_string()).await;
    let service = host::service();
    // (Read by a person ON THE ASKING APP'S PAGE, above one button that
    // takes them to the wallet: who needs their word, who wants what.)
    Error::needs_user(
        &service,
        id,
        format!("Wallet needs your OK: @{app} wants {about}."),
    )
}

fn asking(row: Asked, tokens: &BTreeMap<u32, api::TokenInfo>) -> api::Asking {
    // Once a permission was given, the limits are the ones the user set.
    let limits = match (row.given.clone(), row.what.as_str()) {
        (Some(given), api::what::PERMISSION) => given,
        _ => api::Limits {
            each: row.each.clone(),
            total: row.total.clone(),
            days: row.days,
        },
    };
    api::Asking {
        token: if !row.of_no_token() {
            label(tokens, row.token_id)
        } else {
            String::new()
        },
        amount: row.payment.as_ref().map(|payment| payment.amount.clone()),
        id: row.id,
        app: row.app,
        origin: row.origin,
        what: row.what,
        status: row.status,
        token_id: row.token_id,
        each: limits.each,
        total: limits.total,
        days: limits.days,
        asked_at: row.asked_at,
        asked_of: row.user,
        decide_by: row.decide_by,
    }
}

/// Whether a request is of the account the wallet is entered as. (A row
/// written before the account was recorded is of whoever's storage it is
/// in.)
fn asked_of_me(row: &Asked, user: &str) -> bool {
    row.user
        .as_deref()
        .map_or(true, |asked| api::same_account(&asked, &user))
}

fn past(row: &Asked, now: u64) -> bool {
    row.decide_by.map_or(false, |by| now > by)
}

/// A request as it stands now: one that waited past its time is expired,
/// and is written down so (once; whoever shows requests is told).
async fn current(mut row: Asked) -> Result<Asked> {
    if row.status == api::decision::WAITING && past(&row, now_seconds()) {
        row.status = api::decision::EXPIRED.to_string();
        Table::<Asked>::new().put(&row).await?;
        state::decisions_changed();
    }
    Ok(row)
}

/// What everybody but the wallet's own view is told by the methods that
/// are its alone, whatever they asked about.
fn own_view() -> Result<()> {
    if !callers::own_view() {
        return Err(Error::new("a decision is given in the wallet's own view"));
    }
    Ok(())
}

/// The ONE refusal for an id nothing is shown or decided under: never
/// asked, used, expired, withdrawn, another account's, or nobody signed in.
fn no_request() -> Error {
    Error::of(api::NO_REQUEST, "there is no such request to decide here")
}

/// The request `id` for the wallet's own view: of this account, and
/// waiting or decided and not yet used. A payment's time holds for its
/// approval too: an approval nobody came back for ends with it.
async fn found(id: &str) -> Result<Asked> {
    own_view()?;
    let user = host::user();
    if user.is_empty() {
        return Err(no_request());
    }
    let Some(row) = Table::<Asked>::new().get(&id.to_string()).await? else {
        return Err(no_request());
    };
    if row.user.as_deref() != Some(user.as_str()) && !(row.user.is_none() && row.payment.is_none())
    {
        return Err(no_request());
    }
    if row.pays() && past(&row, now_seconds()) {
        Table::<Asked>::new().erase(&row.id).await?;
        state::decisions_changed();
        return Err(no_request());
    }
    let row = current(row).await?;
    match row.status.as_str() {
        api::decision::WAITING | api::decision::ALLOWED | api::decision::DECLINED => Ok(row),
        _ => Err(no_request()),
    }
}

/// The request `id`, for the wallet's own view to decide: as `found`, and
/// still waiting.
async fn to_decide(id: &str) -> Result<Asked> {
    let row = found(id).await?;
    if row.status != api::decision::WAITING {
        return Err(Error::of(
            api::decide_failure::DECIDED,
            "that request was decided already",
        ));
    }
    Ok(row)
}

/// What a request's first approval is noted as: the user, the asker,
/// the sender and the destination (`Place::key`; empty for a request
/// without one). A SET has a note for each of its destinations.
fn approved_of(row: &Asked) -> Vec<Approved> {
    let places: Vec<String> = match &row.payments {
        Some(set) => set.iter().map(|one| one.payment.to.key()).collect(),
        None => vec![row
            .payment
            .as_ref()
            .map(|payment| payment.to.key())
            .unwrap_or_default()],
    };
    places
        .into_iter()
        .map(|to| Approved {
            user: row.user.clone().unwrap_or_default(),
            asker: row.origin.clone(),
            sender: row.app.clone(),
            to,
            first: 0,
        })
        .collect()
}

/// Adds to `batch` the note that the user approved something for this
/// request's (asker, sender, destination), for each destination that has
/// none yet.
async fn with_first_approval(mut batch: Batch, row: &Asked) -> Result<Batch> {
    for approved in approved_of(row) {
        if Table::<Approved>::new()
            .get(&approved.key())
            .await?
            .is_none()
        {
            batch = batch.put(&Approved {
                first: now_seconds(),
                ..approved
            });
        }
    }
    Ok(batch)
}

/// Writes a request's decision down (kept until the app that asked has
/// heard it) and, with an approval and in the same write, that this user
/// approved something for this asker and destination. Then has the client
/// go back to where the user was (a client that returns by itself; where
/// there is none the view goes to what this answers).
async fn decided(mut row: Asked, allow: bool) -> Result<api::Back> {
    row.status = if allow {
        api::decision::ALLOWED
    } else {
        api::decision::DECLINED
    }
    .to_string();
    let mut batch = Batch::new().put(&row);
    if allow {
        batch = with_first_approval(batch, &row).await?;
    }
    batch.commit().await?;
    state::decisions_changed();
    let _ = host::dismiss(row.id.clone()).await;
    // WHERE THE PERSON GOES BACK TO is said to the host, from this record:
    // the app whose view started the request (as the broker stamped it)
    // and the path that app gave. On a page of its own the host sends the
    // page there; in the dock and in a terminal nobody navigates. The view
    // is then given no address: it does nothing after a decision. (A host
    // that does not take it: the view is given the path, as before.)
    let back = row
        .payment
        .map(|payment| payment.back)
        .or(row.back)
        .unwrap_or_default();
    if !back.is_empty() {
        let asker = if row.origin.is_empty() {
            row.app.clone()
        } else {
            row.origin.clone()
        };
        if host::dismiss_to(row.id.clone(), asker, back.clone())
            .await
            .is_ok()
        {
            return Ok(api::Back::default());
        }
    }
    Ok(api::Back { back })
}

/// ONE TRANSFER ANOTHER APP ASKS FOR (`request_payment`, and each of
/// `request_payments`), held to what an app may ask: the user's own
/// tokens, and out of an app's escrow only by that app and only home.
/// Answers what is recorded of it (with no standing permission and no
/// return path: the caller's), its memo as the chain takes it, and the
/// token's details. `standing`: one is asked for with it.
#[allow(clippy::too_many_arguments)]
async fn payment_asked(
    sender: &str,
    user: &str,
    token: u32,
    amount: &str,
    from: &api::Address,
    to: &api::Address,
    memo_text: &str,
    standing: bool,
) -> Result<(PaymentAsked, Memo, api::TokenInfo)> {
    let info = known_token(token).await?;
    let units = units_of(amount, info.precision)?;
    // The user's own balance where the app names no source; otherwise
    // an address whose beneficiary is the user: only the user's tokens.
    let from = if *from == api::Address::default() {
        Place {
            trustee: user.to_string(),
            beneficiary: user.to_string(),
            kind: 0,
            tag: 0,
        }
    } else {
        place_of(from)?
    };
    if !api::same_account(&from.beneficiary, user) {
        return Err(Error::new("a payment is of the user's own tokens: its source is the user's balance, or what somebody holds for the user"));
    }
    let to = place_of(to)?;
    if from == to {
        return Err(Error::new("from an address to itself is no payment"));
    }
    // OUT OF WHAT AN APP HOLDS FOR THE USER (an app's escrow: a type
    // of 16 or more, held by another account than the user): an app
    // may ask to bring the user's tokens HOME, out of what IT holds,
    // and nothing else. Not out of what another app holds, and not
    // to anywhere but the user's own balance. (`../../APP-REQUESTS.md`, 2.)
    if !api::same_account(&from.trustee, user) && from.kind >= tokens_core::kind::FIRST_FREE {
        if !api::same_account(&from.trustee, sender) {
            return Err(Error::new(format!("{sender} may ask to take your tokens out of what it holds for you, not out of what {} holds for you", from.trustee)));
        }
        if !is_own(&to, user) {
            return Err(Error::new(format!("out of what {sender} holds for you, it may ask only to bring your tokens into your own balance")));
        }
        if standing {
            return Err(Error::new("a standing permission to bring your tokens home is not given yet: each time is asked"));
        }
    }
    let memo = memo(memo_text)?;
    Ok((
        PaymentAsked {
            amount: tokens_core::decimal::format(units, info.precision),
            units,
            from,
            to,
            memo: memo_text.to_string(),
            standing: None,
            back: String::new(),
        },
        memo,
        info,
    ))
}

/// The wallet's own action for a transfer an app asked for: no data, no
/// flags, no terms.
fn transfer_asked(token: u32, asked: &PaymentAsked, memo: Memo) -> Result<psibase::Action> {
    Ok(Service::pack().transfer(
        token,
        chain_address(&asked.from)?,
        chain_address(&asked.to)?,
        Quantity::new(asked.units),
        memo,
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    ))
}

/// Where to return is a path on the asker's own origin, whatever origin
/// that is: it cannot name another.
fn back_on_the_askers_origin(back: &str, asker: &str) -> Result<()> {
    let on_it = back.is_empty()
        || (back.starts_with('/')
            && !back.starts_with("//")
            && back.len() <= api::MAX_BACK
            && !back.chars().any(|c| c.is_control() || c == '\\'));
    match on_it {
        true => Ok(()),
        false => Err(Error::new(format!("where to return is a path on {asker}'s own pages (it begins with one /), at most {} characters", api::MAX_BACK))),
    }
}

/// A place as `user` is shown it: its tag's name written only where it is
/// a sub-account of that user's own (`api::tag_name`).
fn place_address(place: &Place, user: &str) -> api::Address {
    api::Address {
        trustee: place.trustee.clone(),
        beneficiary: place.beneficiary.clone(),
        kind: place.kind,
        tag: place.tag,
        name: String::new(),
    }
    .named_for(user)
}

fn chain_address(place: &Place) -> Result<Address> {
    Ok(Address {
        trustee: logic::account(&place.trustee)?,
        beneficiary: logic::account(&place.beneficiary)?,
        kind: Kind(place.kind),
        tag: Tag(place.tag),
    })
}

/// Preserve validated names in approval records. A hash literal is not a
/// spelling a user can approve, and the host keys permissions by spelling.
fn place_name(name: &str) -> Result<String> {
    let name = name.trim();
    logic::account(name)?;
    if name.starts_with('#') {
        return Err(Error::new("Use the account's full name."));
    }
    Ok(name.to_owned())
}

/// An address an app gave, as the chain writes it: both accounts are
/// account names, and it is an address a transfer can name
/// (`logic::address`, whose refusal this is: a tag needs a type, so type 0
/// with a tag is `not an address`, as are the token's own unissued and
/// retired). Refused here, before anything is kept or the user is asked.
fn place_of(address: &api::Address) -> Result<Place> {
    logic::address(
        &address.trustee,
        &address.beneficiary,
        address.kind,
        address.tag,
    )?;
    Ok(Place {
        trustee: place_name(&address.trustee)?,
        beneficiary: place_name(&address.beneficiary)?,
        kind: address.kind,
        tag: address.tag,
    })
}

/// The limits a permission was just given with, as the permission holds
/// them and as the Permissions list shows them (the token's places).
async fn given_limits(token: u32, each: &str, total: &str, days: u32) -> Result<api::Limits> {
    let info = known_token(token).await?;
    let text = |amount: &str| {
        Ok::<_, Error>(tokens_core::decimal::format(
            logic::parse_amount(amount, info.precision)?,
            info.precision,
        ))
    };
    Ok(api::Limits {
        each: text(each)?,
        total: text(total)?,
        days,
    })
}

/// A request as the wallet's own view is given it.
async fn requested(row: Asked) -> Result<api::Requested> {
    // Since when the user has approved something for EVERY destination of
    // the request (one, but for a set): nothing while any is new.
    let mut first = Some(0);
    for approved in approved_of(&row) {
        let noted = Table::<Approved>::new().get(&approved.key()).await?;
        first = first
            .zip(noted)
            .map(|(latest, note)| latest.max(note.first));
    }
    let state = match row.status.as_str() {
        api::decision::ALLOWED => api::request_state::APPROVED,
        api::decision::DECLINED => api::request_state::DECLINED,
        _ => api::request_state::PENDING,
    };
    let limits = (row.what == api::what::PERMISSION).then(|| api::Limits {
        each: row.each.clone(),
        total: row.total.clone(),
        days: row.days,
    });
    let payment = row.payment.clone().unwrap_or_default();
    // While it waits: what the asker proposed. Once decided: what the
    // user GAVE, which is nothing for an approval of one payment and for
    // a decline, and the user's own limits whatever was proposed.
    let standing = match state {
        api::request_state::PENDING => payment.standing.clone().or(limits),
        _ => row.given.clone(),
    };
    let user = row.user.unwrap_or_else(host::user);
    let payments = row
        .payments
        .iter()
        .flatten()
        .map(|one| api::RequestedPayment {
            token: one.token_id,
            amount: one.payment.amount.clone(),
            units: one.payment.units.to_string(),
            from: place_address(&one.payment.from, &user),
            to: place_address(&one.payment.to, &user),
            memo: one.payment.memo.clone(),
        })
        .collect();
    Ok(api::Requested {
        id: row.id,
        asker: row.origin,
        sender: row.app,
        from: place_address(&payment.from, &user),
        to: place_address(&payment.to, &user),
        user,
        what: row.what,
        token: row.token_id,
        units: if row.payment.is_some() {
            payment.units.to_string()
        } else {
            String::new()
        },
        amount: payment.amount,
        memo: payment.memo,
        standing,
        made: row.asked_at,
        expires: row.decide_by.unwrap_or(0),
        state: state.to_string(),
        first_time: first.is_none(),
        first_approved: first,
        // Only once decided: before, the view has no address at all.
        back: (state != api::request_state::PENDING).then_some(if row.payment.is_some() {
            payment.back
        } else {
            row.back.unwrap_or_default()
        }),
        payments,
    })
}

/// A standing permission that may cover a payment to `to`, and where it
/// is kept: the app's own balance as the destination is today's
/// permission (`pay` takes under the same one); any other destination has
/// a permission of its own.
enum Kept {
    Own(StandingRow),
    To(StandingTo),
}

async fn kept_permission(app: &str, token: u32, to: &Place) -> Result<Option<(Permission, Kept)>> {
    let own = Place {
        trustee: app.to_string(),
        beneficiary: app.to_string(),
        kind: 0,
        tag: 0,
    };
    if *to == own {
        let Some(row) = Table::<StandingRow>::new()
            .get(&(app.to_string(), token))
            .await?
        else {
            return Ok(None);
        };
        return Ok(psio::from_pssz::<Permission>(&row.permission)
            .ok()
            .map(|permission| (permission, Kept::Own(row))));
    }
    let Some(row) = Table::<StandingTo>::new()
        .get(&(app.to_string(), token, to.key()))
        .await?
    else {
        return Ok(None);
    };
    Ok(psio::from_pssz::<Permission>(&row.permission)
        .ok()
        .map(|permission| (permission, Kept::To(row))))
}

/// Gives (or changes) the permission for payments of `token` by `app` to
/// `to`. As `give_permission`, which it is for the app's own balance.
async fn give_payment_permission(
    app: &str,
    token: u32,
    to: &Place,
    each: &str,
    total: &str,
    days: u32,
) -> Result<()> {
    use crate::errors::ErrorType;
    let app = place_name(app)?;
    if app == host::service() {
        return Err(ErrorType::StandingForSelf.into());
    }
    if (
        to.trustee.as_str(),
        to.beneficiary.as_str(),
        to.kind,
        to.tag,
    ) == (app.as_str(), app.as_str(), 0, 0)
    {
        return give_permission(&app, token, each, total, days).await;
    }
    let info = known_token(token).await?;
    let each = typed_units(each, info.precision)?;
    let total = typed_units(total, info.precision)?;
    let now = now_seconds();
    let table = Table::<StandingTo>::new();
    let key = (app.clone(), token, to.key());
    let permission = match table
        .get(&key)
        .await?
        .and_then(|row| psio::from_pssz::<Permission>(&row.permission).ok())
    {
        Some(had) => had.with_limits(each, total, days, now),
        None => {
            if table.range(Page::first(100)).await?.edges.len() >= crate::standing::MAX_PERMISSIONS
            {
                return Err(ErrorType::TooManyStanding.into());
            }
            Permission::new(&app, token, each, total, days, now)
        }
    }
    .map_err(|why| refusal(why, info.precision))?;
    // The row is the permission, all of it (`give_permission`).
    table
        .put(&StandingTo {
            app: app.clone(),
            token_id: token,
            to: to.key(),
            place: to.clone(),
            permission: psio::to_pssz(&permission),
        })
        .await?;
    state::permission_changed(&app, token);
    Ok(())
}

/// Where the signed-in user stands with a token, as the node says now.
async fn acceptance_of(token: u32) -> Result<logic::Acceptance> {
    acceptance_as_of(token, 0).await?.whole()
}

/// The same, read for the block `floor` ([`read_as_of`]).
async fn acceptance_as_of(token: u32, floor: u32) -> Result<AsOf<logic::Acceptance>> {
    let query = logic::acceptance_query(&host::user(), token)?;
    let AsOf::Taken((answer, _)) = read_as_of(query, floor).await? else {
        return Ok(AsOf::Behind);
    };
    Ok(AsOf::Taken(logic::acceptance_from_json(&answer)?))
}

/// `acceptance_state`, for the block `floor`.
pub(crate) async fn acceptance_state_as_of(
    token: u32,
    floor: u32,
) -> Result<AsOf<api::Acceptance>> {
    own_view_only()?;
    signed_in()?;
    let AsOf::Taken(found) = acceptance_as_of(token, floor).await? else {
        return Ok(AsOf::Behind);
    };
    Ok(AsOf::Taken(api::Acceptance {
        token: crate::names::calling(state::token_info(&logic::token_details(
            found.token_id,
            &found.info,
        )))
        .await?,
        accepted: found.accepted,
        standing: standing_name(found.standing).to_string(),
        refused: found.refused(),
    }))
}

fn standing_name(standing: logic::Standing) -> &'static str {
    match standing {
        logic::Standing::None => api::standing::NONE,
        logic::Standing::Approved => api::standing::APPROVED,
        logic::Standing::Rejected => api::standing::REJECTED,
    }
}

fn now_seconds() -> u64 {
    psibase_client_plugin::now_ms() / 1000
}

fn refusal(why: Refusal, precision: u8) -> Error {
    use crate::errors::ErrorType;
    let text = |amount| tokens_core::decimal::format(amount, precision);
    match why {
        Refusal::Limits | Refusal::Days => ErrorType::BadLimits,
        Refusal::Zero => ErrorType::AmountIsZero,
        Refusal::OverEach(each) => ErrorType::OverEach(text(each)),
        Refusal::OverTotal(left) => ErrorType::OverTotal(text(left)),
    }
    .into()
}

async fn permission_of(app: &str, token: u32) -> Result<Option<Permission>> {
    // None also for one that cannot be read: then nothing is allowed.
    Ok(Table::<StandingRow>::new()
        .get(&(app.to_string(), token))
        .await?
        .and_then(|row| psio::from_pssz::<Permission>(&row.permission).ok()))
}

fn standing_row(permission: &Permission) -> StandingRow {
    StandingRow {
        app: permission.app.clone(),
        token_id: permission.token_id,
        permission: psio::to_pssz(permission),
    }
}

fn standing_permission(
    permission: &Permission,
    info: &api::TokenInfo,
    now: u64,
) -> api::StandingPermission {
    let text = |amount| tokens_core::decimal::format(amount, info.precision);
    api::StandingPermission {
        app: permission.app.clone(),
        token_id: permission.token_id,
        token: info.label.clone(),
        each: text(permission.each),
        total: text(permission.total),
        days: permission.days,
        taken: text(permission.taken(now)),
        left: text(permission.left(now)),
        since: permission.since,
        payments: permission
            .recent
            .iter()
            .rev()
            .map(|paid| api::StandingPayment {
                at: paid.at,
                amount: text(paid.amount),
                memo: paid.memo.clone(),
            })
            .collect(),
        to: None,
    }
}

/// Gives (or changes) a permission. What the app has taken stays counted.
async fn give_permission(app: &str, token: u32, each: &str, total: &str, days: u32) -> Result<()> {
    use crate::errors::ErrorType;
    // The name as the chain writes it, which is how the app is known when
    // its plugin calls.
    let app = place_name(app)?;
    if app == host::service() {
        return Err(ErrorType::StandingForSelf.into());
    }
    let info = known_token(token).await?;
    let each = typed_units(each, info.precision)?;
    let total = typed_units(total, info.precision)?;
    let now = now_seconds();
    let permission = match permission_of(&app, token).await? {
        Some(had) => had.with_limits(each, total, days, now),
        None => {
            if Table::<StandingRow>::new()
                .range(Page::first(100))
                .await?
                .edges
                .len()
                >= crate::standing::MAX_PERMISSIONS
            {
                return Err(ErrorType::TooManyStanding.into());
            }
            Permission::new(&app, token, each, total, days, now)
        }
    }
    .map_err(|why| refusal(why, info.precision))?;
    // THE ROW IS THE PERMISSION, ALL OF IT. Whether a payment is covered is
    // decided here, by this plugin, from this row each time it is asked;
    // the row is read and written through the host's tables, and the host
    // keeps no record of its own that one was given.
    Table::<StandingRow>::new()
        .put(&standing_row(&permission))
        .await?;
    state::permission_changed(&app, token);
    Ok(())
}

fn is_own(place: &Place, account: &str) -> bool {
    api::same_account(&place.trustee, account)
        && api::same_account(&place.beneficiary, account)
        && (place.kind, place.tag) == (0, 0)
}

/// The transfer `tag` that `creditor` sent to `debitor` and that waits.
async fn waiting_transfer(
    token: u32,
    creditor: &str,
    debitor: &str,
    tag: u64,
) -> Result<(Address, Waiting)> {
    let tag = logic::pending_tag(tag)?;
    let (creditor, debitor) = (logic::account(creditor)?, logic::account(debitor)?);
    let key = (token, creditor.value, debitor.value, tag);
    let row = Table::<Waiting>::new().get(&key).await?.ok_or_else(|| {
        Error::new("no such transfer is waiting (it may have been accepted or taken back)")
    })?;
    Ok((
        Address {
            trustee: creditor,
            beneficiary: debitor,
            kind: Kind(kind::WAITING),
            tag: Tag(tag),
        },
        row,
    ))
}

/// Moves all of a waiting transfer to `to`'s balance: a transfer of its
/// own, with the memo of whoever makes it.
async fn settle(
    what: &str,
    token: u32,
    creditor: &str,
    debitor: &str,
    tag: u64,
    to: AccountNumber,
    memo_text: &str,
) -> Result<Receipt> {
    own_view_only()?;
    signed_in()?;
    state::ready().await?;
    let info = known_token(token).await?;
    let (from, row) = waiting_transfer(token, creditor, debitor, tag).await?;
    let amount = units_of(&row.amount, info.precision)?;
    let mut actions = Vec::new();
    // THE FIRST PAYMENT OF A TOKEN: a claim does not accept the token by
    // itself, and an account that has not accepted it claims nothing. The
    // acceptance goes first in the same transaction; where the issuer
    // refuses it the whole transaction fails with the service's reason.
    if what == "accept" && !acceptance_of(token).await?.accepted {
        actions.push(Service::pack().accept(token));
    }
    actions.push(Service::pack().transfer(
        token,
        from,
        Address::own(to),
        Quantity::new(amount),
        memo(memo_text)?,
        vec![],
        TransferFlags::NONE,
        Terms::NONE,
    ));
    let did = match what {
        "accept" => done(
            format!("Accepted {} from @{creditor}", amt(amount, &info)),
            &[creditor],
        ),
        "decline" => done(
            format!(
                "Declined; {} was sent back to @{creditor}",
                amt(amount, &info)
            ),
            &[creditor],
        ),
        _ => done(
            format!("Cancelled; {} is back in your balance", amt(amount, &info)),
            &[],
        ),
    };
    commands(
        did,
        format!("{what} {} {}", row.amount, info.label.clone()),
        actions,
    )
    .await
}

/// WHAT `accept_all` WOULD TAKE NOW, from the tables alone: the waiting
/// transfers the plugin holds, in the order `waiting` lists them, and of
/// each token only whether the user's own balance row of it is held as
/// accepted. NOTHING IS ASKED OF THE NODE: a token whose row or details
/// the tables do not hold counts as not accepted, and its transfers stay
/// rows of their own.
async fn claimable_now(token: u32) -> Result<ticket::Claimable> {
    let user = host::user();
    let mut rows = Table::<Waiting>::new()
        .range(Page::first(crate::MAX_IDS as u32))
        .await?;
    waiting_in_order(&mut rows.edges, |e| {
        let w = &e.node;
        (w.token_id, &w.creditor, &w.debitor, w.tag)
    })
    .await?;
    let mut accepted: BTreeMap<u32, Option<api::TokenInfo>> = BTreeMap::new();
    for id in rows.nodes().map(|w| w.token_id) {
        if accepted.contains_key(&id) {
            continue;
        }
        let holds = Table::<Balance>::new()
            .get(&id)
            .await?
            .is_some_and(|b| b.accepted);
        let info = match holds {
            true => Table::<Token>::new()
                .get(&id)
                .await?
                .map(|row| crate::names::called(row.info)),
            false => None,
        };
        accepted.insert(id, info);
    }
    Ok(ticket::claimable(
        rows.nodes().map(|w| ticket::Waits {
            token: w.token_id,
            creditor: &w.creditor,
            debitor: &w.debitor,
            tag: w.tag,
            amount: &w.amount,
            frozen: w.frozen,
        }),
        &user,
        token,
        |id| accepted.get(&id).cloned().flatten(),
    ))
}

/// The key of the signed-in user's `Reader` row for `app`: the two
/// accounts' numbers, whichever text names the app.
fn reader_key(app: &str) -> (u64, u64) {
    (kept::me(), state::key_account(app))
}

/// The app whose plugin is calling, where the signed-in user has let it
/// read their balances and accepted tokens (the read grant: a `Reader`
/// row of this user and that app, allowed). Without it: the failure
/// `not-granted`, whether the user was never asked or said no. Nobody is
/// asked here: the app asks with `request_read`.
/// WHAT THE ASKING APP HOLDS FOR THE SIGNED-IN USER in one token: the rows
/// whose TRUSTEE is the app that asks, and whether there are more than
/// were read. The same rows `held_by_app` answers (its rule: an app is
/// told what its own account is a party of, without a grant), each as the
/// row it is: one that holds nothing is there while the service keeps it,
/// and is gone once it is removed.
///
/// WHOSE rows: the sender's, by the broker's stamp. There is no argument
/// for it.
///
/// `at_least`: the block the answer must be of, or later: the block of
/// the event (or of the user's own command) the read is made because of
/// ([`read_as_of`]).
pub(crate) async fn held_by(
    token: u32,
    at_least: u32,
) -> Result<AsOf<(Vec<api::HeldByRow>, bool)>> {
    let app = own_data_app()?;
    signed_in()?;
    let (user, me) = (host::user(), state::me()?);
    // The service's list of what is held for the user, within one token
    // and ONE TRUSTEE, the asking app: read by that key, it has no row of
    // anybody else's.
    let query = logic::mine_within_query(
        &user,
        token,
        &app,
        psibase_client_plugin::page::MAX_PAGE,
        "",
    )?;
    let AsOf::Taken((answer, _)) = read_as_of(query, at_least).await? else {
        return Ok(AsOf::Behind);
    };
    let (view, _) = logic::list_page_from_json(&answer, me)?;
    let trustee = logic::account_value(&app)?;
    let precision = view.tokens.get(&token).map_or(0, |info| info.precision);
    let rows = view
        .rows
        .iter()
        // Held to the rule whatever the answer holds: the asking app is
        // the trustee, the user the beneficiary, of the token it named.
        // (A transfer that waits is no holding: as in `held_by_app`.)
        .filter(|((id, addr), _)| {
            *id == token
                && addr.trustee == trustee
                && addr.beneficiary == me
                && !addr.is_own()
                && !addr.is_pending()
        })
        .map(|((_, addr), row)| api::HeldByRow {
            token_id: token,
            kind: addr.kind,
            tag: addr.tag,
            amount: tokens_core::decimal::format(row.amount, precision),
            terms: row.terms,
            frozen: row.orders & tokens_core::orders::FROZEN != 0,
            changed: crate::live::last_change(token, addr),
        })
        .collect();
    Ok(AsOf::Taken((
        rows,
        logic::held_through(&view, List::Mine).is_some(),
    )))
}

/// THE SIGNED-IN USER'S TRANSFERS THE ASKING APP TOOK PART IN: a page of
/// the user's history as [`history_page_of`] reads it (the same list and
/// cursors), of which only the transfers with the ASKING APP as a party
/// are kept (`logic::RawHistory::with_app`), each as the log holds it.
///
/// WHICH app: the sender's, by the broker's stamp. There is no argument
/// for it.
///
/// `at_least`: the block the page is read for ([`read_as_of`]): the block
/// of the event an open query reads it again because of; 0, a call:
/// whatever the node answers.
pub(crate) async fn transfers_with(
    token: u32,
    page: Page,
    at_least: u32,
) -> Result<AsOf<Connection<api::AppTransfer>>> {
    let app = own_data_app()?;
    let user = host::user();
    if user.is_empty() {
        // (By its kind, which an app's plugin can tell apart; the
        // sentence after it is the wallet's own.)
        return Err(Error::of(
            psibase_client_plugin::kind::NOT_SIGNED_IN,
            crate::errors::ErrorType::NotSignedIn,
        ));
    }
    let (size, forward) = page.size()?;
    if !forward {
        return Err(Error::new(
            "an app's transfers are read from the newest back: `first` and `after`",
        ));
    }
    let after = page.after.clone().unwrap_or_default();
    let query = logic::app_history_query(&user, token, size as u32, &after)?;
    let AsOf::Taken((answer, stamp)) = read_as_of(query, at_least).await? else {
        return Ok(AsOf::Behind);
    };
    let raw = logic::history_from_json(&answer)?;
    // (The decimal places of the tokens of the app's transfers alone.)
    let tokens = tokens_of(raw.token_ids_with(&app)?.into_iter()).await?;
    let precisions: BTreeMap<u32, u8> = tokens.iter().map(|(id, t)| (*id, t.precision)).collect();
    let data = raw.with_app(&app, &precisions)?;
    let place = |(trustee, beneficiary, kind, tag): (String, String, u8, u64)| api::Address {
        trustee,
        beneficiary,
        kind,
        tag,
        name: String::new(),
    };
    let edges: Vec<psibase_client_plugin::Edge<api::AppTransfer>> = data
        .items
        .into_iter()
        .map(|line| psibase_client_plugin::Edge {
            cursor: line.seq.to_string(),
            node: api::AppTransfer {
                seq: line.seq,
                // (A transfer's number has the time of its block as its
                // high half.)
                time: (line.seq >> 32) as u32,
                token_id: line.token_id,
                from: place(line.from),
                to: place(line.to),
                units: line.units,
                amount: line.amount,
                flags: line.flags,
                by: line.by,
                memo: line.memo,
                data: line.data,
                sent_memo: line.sent_memo,
            },
        })
        .collect();
    Ok(AsOf::Taken(Connection {
        page_info: psibase_client_plugin::PageInfo {
            has_next_page: !data.next.is_empty(),
            has_previous_page: !after.is_empty(),
            start_cursor: edges.first().map(|e| e.cursor.clone()).unwrap_or_default(),
            // (Where older entries remain, the page goes on from the last
            // entry the service READ, which may be one this page left out.)
            end_cursor: match data.next.is_empty() {
                true => edges.last().map(|e| e.cursor.clone()).unwrap_or_default(),
                false => data.next.clone(),
            },
        },
        edges,
        block: stamp.unwrap_or(data.block),
    }))
}

async fn readers_app() -> Result<String> {
    let app = calling_app()?;
    signed_in()?;
    match Table::<Reader>::new().get(&reader_key(&app)).await? {
        Some(reader) if reader.allowed => Ok(app),
        _ => Err(Error::of(
            api::read::NOT_GRANTED,
            format!("you have not let {app} read your balances and accepted tokens: it asks with request_read"),
        )),
    }
}

/// A page of the user's history, newest first, with the tokens it
/// mentions. NOTHING OF IT IS LEFT OUT: a movement of the user's fuel is
/// a movement as any other. `of`: only the movements in and out of this
/// one address (kept from the page read: the page may show fewer rows
/// than it has).
async fn history_page(
    token: u32,
    page: Page,
    of: Option<&api::Address>,
) -> Result<(Connection<api::Activity>, BTreeMap<u32, api::TokenInfo>)> {
    // (Only a token's whole history can be "not kept".)
    history_page_of(token, page, of, false, None)
        .await?
        .whole()?
        .ok_or_else(|| Error::new("the history could not be read"))
}

/// A page of the user's history for an open query: read for the block
/// `floor` ([`read_as_of`]). `of`: one address's movements (the rule of
/// `address_history`: the wallet's own view, and of one token).
pub(crate) async fn history_as_of(
    token: u32,
    page: Page,
    of: Option<&api::Address>,
    floor: u32,
) -> Result<AsOf<Connection<api::Activity>>> {
    if of.is_some() {
        own_view_only()?;
        if token == 0 {
            return Err(Error::new("an address's history is of one token"));
        }
    }
    let AsOf::Taken(read) = history_page_of(token, page, of, false, Some(floor)).await? else {
        return Ok(AsOf::Behind);
    };
    Ok(AsOf::Taken(
        read.ok_or_else(|| Error::new("the history could not be read"))?
            .0,
    ))
}

/// `whole_token`: the token's WHOLE history, for its issuer where the
/// token lets its issuer see all (the service refuses anybody else).
///
/// `floor`: the block the page is read for ([`read_as_of`]); `None`, a
/// call: the block the tables are at when it is made. [`AsOf::Behind`]:
/// the node answered from before that block.
#[allow(clippy::type_complexity)]
async fn history_page_of(
    token: u32,
    page: Page,
    of: Option<&api::Address>,
    whole_token: bool,
    floor: Option<u32>,
) -> Result<AsOf<Option<(Connection<api::Activity>, BTreeMap<u32, api::TokenInfo>)>>> {
    {
        let (size, forward) = page.size()?;
        if !forward {
            return Err(Error::new(
                "history is read from the newest back: `first` and `after`",
            ));
        }
        let user = host::user();
        if user.is_empty() {
            return Ok(AsOf::Taken(Some(Default::default())));
        }
        state::ready().await?;
        let after = page.after.clone().unwrap_or_default();
        // THE SERVICE TAKES NO FILTER: the page is the user's history (of
        // the token, where one is named). A view of ONE ADDRESS keeps the
        // rows of that address from the page read, below: such a page may
        // show fewer rows than it has; its cursor is the last entry the
        // service read, so the next page goes on from there. Nothing else
        // is left out of a page: what the billing service did with the
        // user's fuel is shown as any other movement.
        let only = match of {
            // Each part is what it should be before it is compared.
            Some(address) => Some(logic::address(
                &address.trustee,
                &address.beneficiary,
                address.kind,
                address.tag,
            )?),
            None => None,
        };
        let query = match whole_token {
            true => logic::token_history_query(&user, token, size as u32, &after)?,
            false => logic::history_query(&user, token, size as u32, &after)?,
        };
        // The history is the node's index, read by a query of its own
        // (HTTP), which may be answered from a head a moment behind the
        // one the event socket has already brought the tables to. A page
        // older than the tables would show a wallet whose balance has moved
        // beside a history that has not. So it is read FOR the block the
        // tables are at ([`read_as_of`]: an answer of before it is not the
        // page), and the block the page is of is the reply's own stamp,
        // not a field the service writes into its answer by hand.
        let wanted = floor.unwrap_or_else(state::block);
        let AsOf::Taken((answer, stamp)) = read_as_of(query, wanted).await? else {
            return Ok(AsOf::Behind);
        };
        // (A token's whole history, where the service says the token
        // keeps none: `None`, a state of the token. Nothing else is.)
        let raw = match whole_token {
            true => match logic::token_history_from_json(&answer)? {
                logic::TokenHistory::Kept(raw) => raw,
                logic::TokenHistory::NotKept => return Ok(AsOf::Taken(None)),
            },
            false => logic::history_from_json(&answer)?,
        };
        // WHAT THIS VIEW SHOWS OF THE PAGE: one address's movements, or
        // all of it.
        let raw = match &only {
            Some(at) => raw.of_address(at),
            None => raw,
        };
        let tokens = tokens_of(raw.token_ids().into_iter()).await?;
        let precisions: BTreeMap<u32, u8> =
            tokens.iter().map(|(id, t)| (*id, t.precision)).collect();
        // (What the sender of a waiting transfer that ended on this page
        // said comes with the entry that ended it: `waited`.)
        let mut data = raw.page(&user, &precisions)?;
        if let Some(stamp) = stamp {
            data.block = stamp;
        }
        let edges: Vec<psibase_client_plugin::Edge<api::Activity>> = data
            .items
            .into_iter()
            .map(|line| psibase_client_plugin::Edge {
                cursor: line.cursor.clone(),
                node: api::Activity {
                    kind: line.kind,
                    token: label(&tokens, line.token_id),
                    token_id: line.token_id,
                    from_holder: line.from_holder,
                    from_owner: line.from_owner,
                    to_holder: line.to_holder,
                    to_owner: line.to_owner,
                    effect: line.effect.to_string(),
                    amount: line.amount,
                    memo: line.memo,
                    time: line.time,
                    from_kind: line.from_kind,
                    to_kind: line.to_kind,
                    waiting_tag: line.waiting_tag,
                    sent_memo: line.sent_memo,
                    by: line.by,
                    // (A history's cursor is the entry's number.)
                    seq: line.cursor.parse().unwrap_or(0),
                },
            })
            .collect();
        let rows = Connection {
            page_info: psibase_client_plugin::PageInfo {
                has_next_page: !data.next.is_empty(),
                has_previous_page: !after.is_empty(),
                start_cursor: edges.first().map(|e| e.cursor.clone()).unwrap_or_default(),
                // (Where older entries remain, the page goes on from the
                // last entry the service READ, which a view that left
                // rows out of the page did not show.)
                end_cursor: match data.next.is_empty() {
                    true => edges.last().map(|e| e.cursor.clone()).unwrap_or_default(),
                    false => data.next.clone(),
                },
            },
            edges,
            block: data.block,
        };
        Ok(AsOf::Taken(Some((rows, tokens))))
    }
}

/// What a form is said from: gathered from the tables and, where the
/// draft names something the plugin does not hold (a token by its name,
/// a keeper's terms), read.
async fn context(draft: &api::Draft) -> Result<ticket::Context> {
    use api::draft as kind;
    let user = host::user();
    let mut ctx = ticket::Context {
        user: user.clone(),
        state: api::state::ASK.to_string(),
        ..Default::default()
    };
    if user.is_empty() {
        return Ok(ctx);
    }
    let _ = state::ready().await;
    if draft.kind == kind::ACCEPT_ALL {
        ctx.claimable = Some(claimable_now(draft.token).await?);
    }
    let shown = state::shown().unwrap_or_default();
    for balance in &shown.balances {
        if !show::is_zero(&balance.amount) {
            if let Some(details) = shown.tokens.iter().find(|t| t.id == balance.token_id) {
                ctx.spendable.push((
                    crate::names::called(state::token_info(details)),
                    balance.amount.clone(),
                ));
            }
        }
    }
    // The token the draft names; a send that names none is of the one
    // token the user holds, if it is exactly one (and the tables hold
    // every balance: otherwise "one" is only one that was heard of).
    let asked = if shown.more_balances {
        ticket::token_asked(draft)
    } else {
        ticket::token_chosen(draft, &ctx.spendable)
    };
    if show::is_token_name(&asked) {
        match typed_token(&asked, 0).await?.whole()? {
            Ok(token) => ctx.token = token,
            // (A number written with an account that is not its issuer:
            // the field's problem, in the refusal's words.)
            Err(names_none) => ctx.token_problem = Some(names_none),
        }
    }
    // What the tables say refuses nothing unless it has its basis.
    ctx.basis = state::basis();
    let Some(token) = ctx.token.clone() else {
        return Ok(ctx);
    };
    if let Some(balance) = shown.balances.iter().find(|b| b.token_id == token.id) {
        ctx.balance = Some(balance.amount.clone());
        ctx.state = state::state_name(balance.state).to_string();
    } else if !shown.more_balances {
        // No record of it, and the tables hold every record: none.
        ctx.balance = Some(show::from_units(0, token.precision));
    }
    let keeper = draft.account.trim();
    let own_account = |tag: u64| {
        shown
            .held_for_me
            .iter()
            .find(|h| {
                h.token_id == token.id && api::same_account(&h.custodian, &user) && h.tag == tag
            })
            .map(|h| h.amount.clone())
    };
    match draft.kind.as_str() {
        // What can still be minted, where the tables follow the token (so
        // that the figure is as of their block, which is the basis).
        kind::MINT => {
            ctx.mintable = shown
                .tokens
                .iter()
                .find(|t| t.id == token.id)
                .map(state::token_info)
                .and_then(|t| {
                    let (most, issued) = (
                        show::to_units(&t.max_issued, t.precision)?,
                        show::to_units(&t.issued, t.precision)?,
                    );
                    Some(show::from_units(most.saturating_sub(issued), t.precision))
                });
        }
        kind::DEPOSIT | kind::WITHDRAW
            if draft.tag.is_empty()
                && show::is_account(keeper)
                && !api::same_account(&keeper, &user) =>
        {
            if let Some(kind) = ticket::keeper_type(&draft.type_text) {
                ctx.custody = Some(
                    Tokens
                        .custody(token.id, keeper.to_string(), kind)
                        .await
                        .map_err(|e| e.text().to_string()),
                );
            }
        }
        kind::MOVE if !draft.from.trustee.is_empty() && !draft.from.is_own() => {
            ctx.from_amount = shown
                .held_for_me
                .iter()
                .find(|h| {
                    h.token_id == token.id
                        && h.custodian == draft.from.trustee
                        && h.kind == draft.from.kind
                        && h.tag == draft.from.tag
                })
                .map(|h| h.amount.clone());
        }
        kind::MOVE | kind::TAKE_OUT if !draft.name.is_empty() && draft.name != "-" => {
            ctx.from_amount = sub_tag(&draft.name)
                .ok()
                .and_then(|(_, tag)| own_account(tag));
        }
        _ => {}
    }
    Ok(ctx)
}

/// How many rows of each of a token's two lists one read asks for, and
/// the most `groups` reads of each.
const GROUP_PAGE: u32 = 100;
const MAX_GROUP_ROWS: u32 = 1000;

/// One of the user's own places as a `move` says it.
fn own_place(address: &api::Address, me: &str) -> String {
    if address.is_own() {
        "your balance".to_string()
    } else {
        address
            .tag_name(me)
            .unwrap_or_else(|| format!("the account with the tag {}", address.tag))
    }
}

/// The key the accounts are listed by: the user's own first (by token:
/// the balance, then its sub-accounts by tag), then keeper by keeper.
fn account_key(me: &str, token: u32, address: &api::Address) -> Vec<u8> {
    let mut key = Vec::new();
    if api::same_account(&address.trustee, &me) {
        key.push(0);
        key.extend_from_slice(&token.to_be_bytes());
        key.push(if address.is_own() { 0 } else { 1 });
    } else {
        key.push(1);
        key.extend_from_slice(address.trustee.as_bytes());
        key.push(0);
        key.extend_from_slice(&token.to_be_bytes());
    }
    key.push(address.kind);
    // (As it is shown: a sub-account's name where it has one, so that
    // named ones are in the order of their names.)
    key.extend_from_slice(address.tag_text(me).as_bytes());
    key
}

/// The tokens listed as the user's: those they have some of or chose to
/// accept, and any other of which something waits for them or is held
/// for them, so that nothing of theirs is anywhere but on the list. (A
/// record that exists only to refuse a token is not one of them.)
fn listed(shown: &logic::WalletData, me: &str) -> std::collections::BTreeSet<u32> {
    let mut ids: std::collections::BTreeSet<u32> = shown
        .balances
        .iter()
        .filter(|b| !show::is_zero(&b.amount) || b.state == tokens_core::State::Accept)
        .map(|b| b.token_id)
        .collect();
    ids.extend(
        shown
            .pending
            .iter()
            .filter(|p| api::same_account(&p.debitor, &me))
            .map(|p| p.token_id),
    );
    ids.extend(
        shown
            .held_for_me
            .iter()
            .filter(|h| !show::is_zero(&h.amount) || api::same_account(&h.custodian, &me))
            .map(|h| h.token_id),
    );
    // And what the user holds for others (what they sent that waits,
    // what they keep in trust): it is in the token's third figure.
    ids.extend(
        shown
            .balances
            .iter()
            .filter(|b| !show::is_zero(&b.held_for_others))
            .map(|b| b.token_id),
    );
    ids
}

impl Tokens {
    /// The user's accounts as rows, keyed in the order they are listed.
    async fn account_rows(&self, only: u32) -> Result<BTreeMap<Vec<u8>, api::AccountRow>> {
        let me = host::user();
        let mut rows = BTreeMap::new();
        if me.is_empty() {
            return Ok(rows);
        }
        state::ready().await?;
        let shown = state::shown().unwrap_or_default();
        let mut tokens: BTreeMap<u32, api::TokenInfo> = shown
            .tokens
            .iter()
            .map(|t| (t.id, crate::names::called(state::token_info(t))))
            .collect();
        let mut ids = listed(&shown, &me);
        if only != 0 {
            ids = [only].into_iter().collect();
        }
        for id in ids {
            let info = match tokens.get(&id) {
                Some(info) => info.clone(),
                None => match token(id).await? {
                    Some(info) => {
                        tokens.insert(id, info.clone());
                        info
                    }
                    None => continue,
                },
            };
            let balance = shown.balances.iter().find(|b| b.token_id == id);
            let zero = show::from_units(0, info.precision);
            let waits = show::sum(
                shown
                    .pending
                    .iter()
                    .filter(|p| p.token_id == id && api::same_account(&p.debitor, &me))
                    .map(|p| p.amount.as_str()),
                info.precision,
            );
            let own = api::Address::own(me.clone());
            let row = show::account_row(show::AccountFacts {
                me: &me,
                token: &info,
                address: own.clone(),
                amount: balance.map_or(&zero, |b| &b.amount),
                state: balance.map_or(api::state::ASK, |b| state::state_name(b.state)),
                waiting: &waits,
                held_for_others: balance.map_or("", |b| &b.held_for_others),
                name: "",
                withdrawable: false,
                whole_only: false,
                frozen: balance.is_some_and(|b| b.frozen),
            });
            rows.insert(account_key(&me, id, &own), row);
            for h in shown.held_for_me.iter().filter(|h| h.token_id == id) {
                let mine = api::same_account(&h.custodian, &me);
                if !mine && show::is_zero(&h.amount) {
                    continue;
                }
                let address = api::Address {
                    trustee: h.custodian.clone(),
                    beneficiary: me.clone(),
                    kind: h.kind,
                    tag: h.tag,
                    name: String::new(),
                }
                .named_for(&me);
                let name = match mine && h.tag != 0 {
                    true => sub_name(h.tag, h.kind).0,
                    false => format!("account type {}", h.kind),
                };
                let row = show::account_row(show::AccountFacts {
                    me: &me,
                    token: &info,
                    address: address.clone(),
                    amount: &h.amount,
                    state: "",
                    waiting: "",
                    held_for_others: "",
                    name: &name,
                    withdrawable: h.withdrawable,
                    whole_only: h.whole_only,
                    frozen: h.frozen,
                });
                rows.insert(account_key(&me, id, &address), row);
            }
        }
        Ok(rows)
    }

    /// Between two of the user's own accounts, each given as an address.
    async fn move_between(
        &self,
        token: u32,
        from: api::Address,
        to: api::Address,
        amount: String,
    ) -> Result<Receipt> {
        let me = signed_in()?;
        let user = me.to_string();
        if !api::same_account(&from.beneficiary, &user)
            || !api::same_account(&to.beneficiary, &user)
        {
            return Err(Error::new(
                "Both accounts must be yours: to pay somebody, send.",
            ));
        }
        // What a keeper holds: that keeper's deposit, or withdrawal.
        if !api::same_account(&to.trustee, &user) {
            if !from.is_own() || to.tag != 0 {
                return Err(Error::new(
                    "Into a keeper's account you deposit from your balance.",
                ));
            }
            return self
                .deposit(token, to.trustee, to.kind, amount, String::new())
                .await;
        }
        if !api::same_account(&from.trustee, &user) {
            if !to.is_own() {
                return Err(Error::new(
                    "What a keeper holds for you comes back into your balance.",
                ));
            }
            return self
                .withdraw(token, from.trustee, from.kind, from.tag, amount)
                .await;
        }
        if from == to {
            return Err(Error::new("From an account to itself is no movement."));
        }
        let info = known_token(token).await?;
        let units = units_of(&amount, info.precision)?;
        let (source, target) = (
            chain_address(&place_of(&from)?)?,
            chain_address(&place_of(&to)?)?,
        );
        let action = Service::pack().transfer(
            token,
            source,
            target,
            Quantity::new(units),
            Memo::empty(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        );
        let did = done(
            format!(
                "Moved {} from {} to {}",
                amt(units, &info),
                own_place(&from, &user),
                own_place(&to, &user)
            ),
            &[],
        );
        command(
            did,
            format!(
                "{} to {}: {} {}",
                own_place(&from, &user),
                own_place(&to, &user),
                amount.trim(),
                info.label.clone()
            ),
            action,
        )
        .await
    }
}

/// `token_stats`, read for the block `floor` ([`read_as_of`]).
pub(crate) async fn token_stats_as_of(
    id: u32,
    floor: u32,
) -> Result<AsOf<Option<api::TokenStats>>> {
    let AsOf::Taken((answer, _)) = read_as_of(logic::token_stats_query(id), floor).await? else {
        return Ok(AsOf::Behind);
    };
    Ok(AsOf::Taken(logic::token_stats_from_json(&answer)?.map(
        |s| api::TokenStats {
            transfers: s.transfers,
            volume: s.volume,
            custody_moves: s.custody_moves,
            custody_volume: s.custody_volume,
            holders: s.holders,
            issued: s.issued,
            retired: s.retired,
            day: s.day,
        },
    )))
}

/// `address_at`, read for the block `floor` ([`read_as_of`]).
pub(crate) async fn address_at_as_of(
    token: u32,
    address: api::Address,
    floor: u32,
) -> Result<AsOf<api::AddressState>> {
    own_view_only()?;
    let addr = logic::address(
        &address.trustee,
        &address.beneficiary,
        address.kind,
        address.tag,
    )?;
    let AsOf::Taken((answer, _)) = read_as_of(logic::address_query(token, &addr), floor).await?
    else {
        return Ok(AsOf::Behind);
    };
    let found = logic::address_from_json(&answer)?;
    Ok(AsOf::Taken(api::AddressState {
        amount: found.amount,
        exists: found.exists,
        frozen: found.frozen,
    }))
}

/// What a custodian holds for the user and on what terms, from the
/// node's answer. `block`: the block the answer is of (0: it said none).
fn custody_terms(answer: &str, block: u32) -> Result<api::CustodyTerms> {
    let found = logic::custody_from_json(answer)?;
    Ok(api::CustodyTerms {
        takes_deposits: found.takes_deposits,
        withdrawable: found.withdrawable,
        whole_only: found.whole_only,
        opened: found.opened,
        held: found.held,
        block,
        frozen: found.frozen,
    })
}

/// `custody` for an open query: read for the block `floor`
/// ([`read_as_of`]). The same rule as the call's: the wallet's own view
/// only, for a signed-in user.
pub(crate) async fn custody_as_of(
    token: u32,
    custodian: String,
    kind: u8,
    floor: u32,
) -> Result<AsOf<api::CustodyTerms>> {
    own_view_only()?;
    signed_in()?;
    let query = logic::custody_query(&host::user(), token, &custodian, kind)?;
    let AsOf::Taken((answer, stamp)) = read_as_of(query, floor).await? else {
        return Ok(AsOf::Behind);
    };
    Ok(AsOf::Taken(custody_terms(&answer, stamp.unwrap_or(0))?))
}

/// `balance_of_user`, where the node is asked, for the block `floor`
/// ([`read_as_of`]).
pub(crate) async fn balance_of_user_as_of(token: u32, floor: u32) -> Result<AsOf<api::OneBalance>> {
    readers_app().await?;
    let AsOf::Taken(info) = token_as_of(token, floor).await? else {
        return Ok(AsOf::Behind);
    };
    let info = info.ok_or_else(|| Error::from(crate::errors::ErrorType::TokenNotFound(token)))?;
    state::ready().await?;
    // From the tables if the token is there, otherwise the user's one
    // record for it, by its key.
    let text = match Table::<Balance>::new().get(&token).await? {
        Some(balance) => balance.amount,
        None => {
            let query = logic::balance_query(&host::user(), token)?;
            let AsOf::Taken((answer, _)) = read_as_of(query, floor).await? else {
                return Ok(AsOf::Behind);
            };
            match logic::user_balance_from_json(&answer)? {
                Some(line) => line.balance,
                None => "0".to_string(),
            }
        }
    };
    let waiting = waits_for_user(token, info.precision).await?;
    Ok(AsOf::Taken(api::OneBalance {
        units: logic::parse_amount(&text, info.precision)?,
        text,
        waiting_text: waiting.map(|units| tokens_core::decimal::format(units, info.precision)),
        waiting,
    }))
}

/// A page of the tokens the user issues (those it created), as the
/// wallet's tables and then the node have them. [`AsOf::Behind`]: the list
/// was not read yet, and the node answered its first read from before the
/// block the tables are at (`state::refresh_issued`).
async fn issued_list(page: Page) -> Result<AsOf<Connection<api::TokenInfo>>> {
    {
        state::ready().await?;
        let AsOf::Taken(()) = state::issued_ready().await? else {
            return Ok(AsOf::Behind);
        };
        // (What the user issues is called by the user's own spelling.)
        kept::learn_of([kept::me()]).await?;
        let token = |issued: Issued| crate::names::called(issued.info);
        // Past the table (the first page): from the node, after a token's
        // number, which is this connection's cursor.
        if let Some((at, size)) = at_node(&page)? {
            let (rows, more) = state::issued_page(size, &at.cursor).await?;
            let end = At {
                list: 0,
                cursor: rows
                    .last()
                    .map(|o| o.token_id.to_string())
                    .unwrap_or(at.cursor),
            }
            .text();
            return Ok(AsOf::Taken(node_page(
                rows.into_iter().map(token),
                more,
                end,
                state::block(),
            )));
        }
        let rows = Table::<Issued>::new().range(page.clone()).await?;
        let last = rows.nodes().last().map(|o| o.token_id.to_string());
        let rows = rows.map(token).at_block(state::block());
        Ok(AsOf::Taken(match last {
            Some(last) => goes_on(
                rows,
                &page,
                state::issued_more(),
                At {
                    list: 0,
                    cursor: last,
                }
                .text(),
            ),
            None => rows,
        }))
    }
}

/// `issued_tokens`: what an account issues is that account's to list, for
/// the wallet's own views; another app's plugin asks under the read grant
/// (`issued_by_user`).
pub(crate) async fn issued_tokens_as_of(page: Page) -> Result<AsOf<Connection<api::TokenInfo>>> {
    own_view_only()?;
    issued_list(page).await
}

impl ApiHandler for Tokens {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        // Who, as what and where are the runtime's to remember
        // (`host::user()` ...). What this plugin does on it: start keeping
        // its tables current.
        if host::sender() != psibase_client_plugin::envelope::HOST {
            return Err(Error::new("only the broker signs a plugin in"));
        }
        state::start();
        Ok(())
    }

    // ---- reads ----

    async fn summary(&self) -> Result<api::Summary> {
        // Answered once there is something to say: the first answer, or
        // that the node refused the query (the summary then says so).
        let _ = state::ready().await;
        Ok(state::summary())
    }

    async fn card(&self) -> Result<psibase_client_plugin::card::Card> {
        use psibase_client_plugin::card::{self, Card};
        // The user's own summary, on the user's own home: for the landing
        // page's plugin acting for the landing page, without a question;
        // nobody else.
        if calling_app()? != card::LANDING {
            return Err(Error::of(api::NOT_THE_CALLER, "a card is for the landing page; another app asks for balances with balances_of_user"));
        }
        let mut card = Card {
            title: "Wallet".to_string(),
            ..Card::default()
        };
        if host::user().is_empty() {
            card.lines.push("Sign in to see what you hold".to_string());
            return Ok(card);
        }
        state::ready().await?;
        let rows = Table::<Balance>::new().range(Page::first(2)).await?;
        let tokens = tokens_of(rows.nodes().map(|b| b.token_id)).await?;
        for balance in rows.nodes() {
            card.lines.push(format!(
                "{} {}",
                balance.amount,
                label(&tokens, balance.token_id)
            ));
        }
        if card.lines.is_empty() {
            card.lines.push("You hold no tokens yet".to_string());
        } else if rows.page_info.has_next_page {
            card.lines.push("and more".to_string());
        }
        let summary = state::summary();
        let plus = if summary.more_waiting { "+" } else { "" };
        if summary.waiting_for_me > 0 {
            card.notice = format!("{}{plus} waiting for you to accept", summary.waiting_for_me);
        }
        Ok(card)
    }

    async fn balances(&self, page: Page) -> Result<Connection<api::BalanceLine>> {
        state::ready().await?;
        let block = state::block();
        let line = |balance: &Balance, tokens: &BTreeMap<u32, api::TokenInfo>| {
            let info = tokens
                .get(&balance.token_id)
                .cloned()
                .unwrap_or_else(|| api::TokenInfo {
                    id: balance.token_id,
                    ..api::TokenInfo::default()
                });
            state::balance_line(balance, info)
        };
        if let Some((at, size)) = at_node(&page)? {
            let (wallet, more, end, block) = beyond(&[List::Mine], at, size).await?;
            let tokens = infos(&wallet);
            // A page of the rows the user is the beneficiary of has a
            // line for every token it mentions; a balance is one whose own
            // row is there (it holds something, or its arrival is set, or
            // it is frozen).
            let has_row = |l: &&logic::BalanceLine| {
                !show::is_zero(&l.amount) || l.state != tokens_core::State::Ask || l.frozen
            };
            return Ok(node_page(
                wallet
                    .balances
                    .iter()
                    .filter(has_row)
                    .map(|l| line(&state::balance_of(l), &tokens)),
                more,
                end,
                block,
            ));
        }
        let rows = Table::<Balance>::new().range(page.clone()).await?;
        let tokens = tokens_of(rows.nodes().map(|b| b.token_id)).await?;
        let rows = rows.map(|balance| line(&balance, &tokens)).at_block(block);
        Ok(goes_on(
            rows,
            &page,
            state::more_of(List::Mine),
            At {
                list: 0,
                cursor: String::new(),
            }
            .text(),
        ))
    }

    async fn waiting(&self, page: Page) -> Result<Connection<api::PendingTransfer>> {
        state::ready().await?;
        let (block, user) = (state::block(), host::user());
        // What waits for the user is among the rows it is the beneficiary
        // of; what it sent that waits, among those it is the trustee of.
        const LISTS: [List; 2] = [List::Mine, List::HeldByMe];
        if let Some((at, size)) = at_node(&page)? {
            let (wallet, more, end, block) = beyond(&LISTS, at, size).await?;
            let tokens = infos(&wallet);
            let mut rows = node_page(
                wallet
                    .pending
                    .iter()
                    .map(|l| pending_transfer(state::waiting_of(l), &tokens, &user)),
                more,
                end,
                block,
            );
            waiting_in_order(&mut rows.edges, in_waiting_order).await?;
            return Ok(rows);
        }
        let rows = Table::<Waiting>::new().range(page.clone()).await?;
        let tokens = tokens_of(rows.nodes().map(|w| w.token_id)).await?;
        let mut rows = rows
            .map(|w| pending_transfer(w, &tokens, &user))
            .at_block(block);
        waiting_in_order(&mut rows.edges, in_waiting_order).await?;
        Ok(goes_on(
            rows,
            &page,
            LISTS.iter().any(|list| state::more_of(*list)),
            At {
                list: 0,
                cursor: String::new(),
            }
            .text(),
        ))
    }

    async fn held_for_me(&self, page: Page) -> Result<Connection<api::Held>> {
        state::ready().await?;
        let block = state::block();
        const LISTS: [List; 1] = [List::Mine];
        if let Some((at, size)) = at_node(&page)? {
            let (wallet, more, end, block) = beyond(&LISTS, at, size).await?;
            let tokens = infos(&wallet);
            let mut rows = node_page(
                wallet
                    .held_for_me
                    .iter()
                    .map(|l| held(state::held_of(l), &tokens)),
                more,
                end,
                block,
            );
            held_in_order(&mut rows.edges, in_held_order).await?;
            return Ok(rows);
        }
        let rows = Table::<HeldRow>::new().range(page.clone()).await?;
        let tokens = tokens_of(rows.nodes().map(|h| h.token_id)).await?;
        let mut rows = rows.map(|h| held(h, &tokens)).at_block(block);
        held_in_order(&mut rows.edges, in_held_order).await?;
        Ok(goes_on(
            rows,
            &page,
            state::more_of(List::Mine),
            At {
                list: 0,
                cursor: String::new(),
            }
            .text(),
        ))
    }

    async fn token(&self, id: u32) -> Result<Option<api::TokenInfo>> {
        token(id).await
    }

    async fn pql(&self, query: Vec<u8>) -> Result<Vec<u8>> {
        own_view_only()?;
        state::pql(query).await
    }

    async fn live(&self, query: Vec<u8>) -> Result<psibase_client_plugin::live::Live> {
        // (Held to its class by the dispatcher already: the wallet's own
        // view, or another app's plugin. Each field has its own rule.)
        callers::held_to(Caller::Live, "live")?;
        crate::live::serve(query).await
    }

    async fn token_stats(&self, id: u32) -> Result<Option<api::TokenStats>> {
        token_stats_as_of(id, 0).await?.whole()
    }

    async fn find_token(&self, name: String) -> Result<Option<api::TokenInfo>> {
        find_token_as_of(&name, 0).await?.whole()
    }

    async fn issued_tokens(&self, page: Page) -> Result<Connection<api::TokenInfo>> {
        issued_tokens_as_of(page).await?.whole()
    }

    async fn issued_by_user(&self, page: Page) -> Result<Connection<api::TokenInfo>> {
        page.size()?;
        readers_app().await?;
        issued_list(page).await?.whole()
    }
    async fn acceptance_state(&self, token: u32) -> Result<api::Acceptance> {
        acceptance_state_as_of(token, 0).await?.whole()
    }

    // ---- display-ready: the same words in every view (`show`, `ticket`) ----

    async fn history(&self, token: u32, page: Page) -> Result<Connection<api::Activity>> {
        Ok(history_page(token, page, None).await?.0)
    }

    async fn token_history(&self, token: u32, page: Page) -> Result<api::TokenHistory> {
        own_view_only()?;
        // A TOKEN THAT KEEPS NO RECORD OF ITS TRANSFERS has no list to
        // read: said as that, from its settings, without asking the node
        // (which would refuse).
        if !known_token(token).await?.keeps_history {
            return Ok(api::TokenHistory::default());
        }
        Ok(
            match history_page_of(token, page, None, true, None)
                .await?
                .whole()?
            {
                Some((rows, _)) => api::TokenHistory { kept: true, rows },
                // (The setting was turned off since the plugin read it.)
                None => api::TokenHistory::default(),
            },
        )
    }

    async fn address_history(
        &self,
        token: u32,
        address: api::Address,
        page: Page,
    ) -> Result<Connection<api::Activity>> {
        own_view_only()?;
        if token == 0 {
            return Err(Error::new("an address's history is of one token"));
        }
        Ok(history_page(token, page, Some(&address)).await?.0)
    }

    async fn address_at(&self, token: u32, address: api::Address) -> Result<api::AddressState> {
        address_at_as_of(token, address, 0).await?.whole()
    }

    async fn holders(&self, token: u32, first: u32, after: String) -> Result<api::HolderPage> {
        own_view_only()?;
        let me = signed_in()?;
        let query = logic::holders_query(&me.to_string(), token, first, &after)?;
        let page = logic::holders_from_json(&host::query(query).await?)?;
        Ok(api::HolderPage {
            holders: page
                .holders
                .into_iter()
                .map(|line| api::HolderRow {
                    account: line.account,
                    amount: line.amount,
                    frozen: line.frozen,
                })
                .collect(),
            next: page.next,
        })
    }

    async fn holder(&self, token: u32, account: String) -> Result<String> {
        own_view_only()?;
        let json = host::query(logic::holder_query(token, &account)?).await?;
        Ok(standing_name(logic::holder_from_json(&json)?).to_string())
    }

    async fn activity(
        &self,
        token: u32,
        address: Option<api::Address>,
        page: Page,
    ) -> Result<Connection<api::ActivityRow>> {
        // (Its accounts by their spellings: `kept::worded`.)
        kept::worded(|| async {
            let page = page.clone();
            own_view_only()?;
            let user = host::user();
            // The user's history (of the token, where one is named), of which
            // one account's view keeps the movements in and out of that
            // address: a page may show fewer rows than it has, or none, with
            // more to follow.
            let (rows, tokens) = history_page(token, page, address.as_ref()).await?;
            let mut out = Connection {
                edges: Vec::new(),
                page_info: rows.page_info,
                block: rows.block,
            };
            for edge in rows.edges {
                let info =
                    tokens
                        .get(&edge.node.token_id)
                        .cloned()
                        .unwrap_or_else(|| api::TokenInfo {
                            id: edge.node.token_id,
                            ..Default::default()
                        });
                out.edges.push(psibase_client_plugin::Edge {
                    cursor: edge.cursor,
                    node: show::activity_row(edge.node, &info, &user),
                });
            }
            Ok(out)
        })
        .await
    }

    async fn home(&self) -> Result<api::Home> {
        // (Its accounts by their spellings: `kept::worded`.)
        kept::worded(|| async {
            own_view_only()?;
            let user = host::user();
            if user.is_empty() {
                return Ok(show::home("", 0, false, 0, false, None, state::liveness()));
            }
            // Answered once there is something to say (as `summary`).
            let _ = state::ready().await;
            let Some(shown) = state::shown() else {
                return Ok(api::Home {
                    user,
                    liveness: state::liveness(),
                    ..Default::default()
                });
            };
            let tokens = listed(&shown, &user);
            let incoming: Vec<&logic::PendingLine> = shown
                .pending
                .iter()
                .filter(|p| api::same_account(&p.debitor, &user))
                .collect();
            // The newest transfer that needs a decision.
            let name = incoming.last().map(|newest| {
                shown
                    .tokens
                    .iter()
                    .find(|t| t.id == newest.token_id)
                    .map_or_else(
                        || show::unknown_token(newest.token_id),
                        |t| show::name_of(&crate::names::called(state::token_info(t))),
                    )
            });
            let newest = incoming
                .last()
                .zip(name.as_ref())
                .map(|(newest, name)| show::Newest {
                    creditor: &newest.creditor,
                    amount: &newest.amount,
                    token: newest.token_id,
                    token_name: name,
                    memo: &newest.memo,
                });
            Ok(show::home(
                &user,
                tokens.len(),
                shown.more_balances,
                incoming.len(),
                shown.more_pending,
                newest,
                state::liveness(),
            ))
        })
        .await
    }

    async fn accounts(&self, token: u32, page: Page) -> Result<Connection<api::AccountRow>> {
        // (Its accounts by their spellings: `kept::worded`.)
        kept::worded(|| async {
            own_view_only()?;
            let rows = self.account_rows(token).await?;
            Ok(page_of(&rows, &page, |_, row| row.clone())?.at_block(state::block()))
        })
        .await
    }

    async fn groups(
        &self,
        token: u32,
        fuel: Option<api::FuelSaid>,
        rows: u32,
    ) -> Result<api::Groups> {
        // READ ONCE, WORDED AGAIN. What is read of the node (the token's
        // two lists, what the senders of waiting payments wrote, whether
        // the token is accepted) is read here, once; the rows are then
        // worded from it (`kept::worded_now`: where they name a hashed
        // account the host was not asked about, the host is asked for all
        // of them together and THE SAME ROWS are worded again). The node
        // is not read a second time to word what it already answered.
        {
            own_view_only()?;
            signed_in()?;
            let (user, me) = (host::user(), state::me()?);
            let info = known_token(token).await?;
            // Both of the service's lists within the token, a page of each at
            // a time, until each is at its end or `rows` of it were read.
            let want = match rows {
                0 => GROUP_PAGE,
                n => n.min(MAX_GROUP_ROWS),
            };
            let (mut after_mine, mut after_held) = (Some(String::new()), Some(String::new()));
            let (mut lines, mut block, mut read) = (Vec::new(), 0, 0);
            while (after_mine.is_some() || after_held.is_some()) && read < want {
                let query = logic::addresses_query(
                    &user,
                    token,
                    GROUP_PAGE,
                    after_mine.as_deref(),
                    after_held.as_deref(),
                )?;
                let (view, at) = logic::address_view_from_json(&host::query(query).await?, me)?;
                let memos = state::sent_memos(&user, &logic::waiting_in(&view)).await;
                let page = logic::address_page(&view, at, info.precision, &memos);
                // (A list that was not asked for has no cursor: it stays ended.)
                after_mine = after_mine.and(page.next_mine);
                after_held = after_held.and(page.next_held);
                lines.extend(page.rows);
                block = at;
                read += GROUP_PAGE;
            }
            let mut group_lines = Vec::with_capacity(lines.len());
            for line in lines {
                let address = api::Address {
                    trustee: line.trustee,
                    beneficiary: line.beneficiary,
                    kind: line.kind,
                    tag: line.tag,
                    name: String::new(),
                };
                // THE PLUGIN'S PENDING STATE of a payment that waits for the user.
                let settling = address.kind == kind::WAITING
                    && state::is_settling(&Waiting {
                        token_id: token,
                        creditor: address.trustee.clone(),
                        debitor: address.beneficiary.clone(),
                        tag: address.tag,
                        ..Default::default()
                    });
                group_lines.push(show::GroupLine {
                    settling,
                    address,
                    amount: line.amount,
                    terms: api::EscrowTerms {
                        trustee_withdraws: line.terms.trustee_withdraws,
                        beneficiary_withdraws: line.terms.beneficiary_withdraws,
                        strangers_deposit: line.terms.strangers_deposit,
                        kept_at_zero: line.terms.kept_at_zero,
                        all_or_nothing: line.terms.all_or_nothing,
                    },
                    frozen: line.frozen,
                    trustee_proves: line.trustee_proves,
                    beneficiary_proves: line.beneficiary_proves,
                    memo: line.memo,
                });
            }
            // Accepted: the user's own balance has a row. Where it has none
            // (or the token's issuer keeps its balances, so that the ledger
            // has no row of it), the node says, with what the issuer recorded.
            let own = api::Address::own(user.clone());
            let has_row = group_lines.iter().any(|line| line.address == own);
            let kept_by_issuer = info.proxies & api::proxy::READ != 0;
            let (mut accepted, mut refused) = (has_row, false);
            if !has_row {
                if let Ok(found) = acceptance_of(token).await {
                    (accepted, refused) = (found.accepted, found.refused());
                }
            }
            let kept = match kept_by_issuer {
                true => {
                    let at = logic::address(&user, &user, kind::NONE, 0)?;
                    Some(match host::query(logic::address_query(token, &at)).await {
                        Ok(answer) => logic::address_from_json(&answer)
                            .map(|found| found.amount)
                            .map_err(|e| e.to_string()),
                        Err(error) => Err(error.text().to_string()),
                    })
                }
                false => None,
            };
            // (Its accounts by their spellings.)
            let mut groups = kept::worded_now(|| {
                show::groups(show::GroupFacts {
                    me: &user,
                    token: &info,
                    lines: &group_lines,
                    accepted,
                    refused,
                    fuel: fuel.as_ref(),
                    kept: kept.clone(),
                    more_mine: after_mine.is_some(),
                    more_held: after_held.is_some(),
                })
            })
            .await?;
            groups.block = block;
            Ok(groups)
        }
    }

    async fn figures(
        &self,
        fuel: Option<api::FuelSaid>,
        page: Page,
    ) -> Result<Connection<api::TokenFigures>> {
        // (Its accounts by their spellings: `kept::worded`.)
        kept::worded(|| async {
            own_view_only()?;
            let me = host::user();
            // (Keyed by the token's number, in its order.)
            let mut rows: BTreeMap<Vec<u8>, api::TokenFigures> = BTreeMap::new();
            if me.is_empty() {
                return Ok(page_of(&rows, &page, |_, row| row.clone())?);
            }
            state::ready().await?;
            let shown = state::shown().unwrap_or_default();
            let mut tokens: BTreeMap<u32, api::TokenInfo> = shown
                .tokens
                .iter()
                .map(|t| (t.id, crate::names::called(state::token_info(t))))
                .collect();
            let by_token = state::rows_by_token();
            for id in listed(&shown, &me) {
                let info = match tokens.get(&id) {
                    Some(info) => info.clone(),
                    None => match token(id).await? {
                        Some(info) => {
                            tokens.insert(id, info.clone());
                            info
                        }
                        None => continue,
                    },
                };
                let held: &[(api::Address, String)] = by_token.get(&id).map_or(&[], Vec::as_slice);
                let accepted = shown
                    .balances
                    .iter()
                    .any(|b| b.token_id == id && b.accepted);
                rows.insert(
                    id.to_be_bytes().to_vec(),
                    show::token_figures(
                        &me,
                        &info,
                        held.iter()
                            .map(|(address, amount)| (address, amount.as_str())),
                        accepted,
                        fuel.as_ref(),
                    ),
                );
            }
            Ok(page_of(&rows, &page, |_, row| row.clone())?.at_block(state::block()))
        })
        .await
    }

    async fn waiting_rows(
        &self,
        page: Page,
        from_now_on: bool,
    ) -> Result<Connection<api::WaitingRow>> {
        // (Its accounts by their spellings: `kept::worded`.)
        kept::worded(|| async {
            let page = page.clone();
            own_view_only()?;
            let rows = self.waiting(page).await?;
            let shown = state::shown().unwrap_or_default();
            let tokens = tokens_of(rows.nodes().map(|t| t.token_id)).await?;
            Ok(rows.map(|transfer| {
                let name = tokens
                    .get(&transfer.token_id)
                    .map_or_else(|| show::unknown_token(transfer.token_id), show::name_of);
                // Accepting a token for the first time is agreeing to its
                // terms. The ledger keeps no record of a first time: said for
                // a token the user holds none of and has said nothing about.
                let first = match shown
                    .balances
                    .iter()
                    .find(|b| b.token_id == transfer.token_id)
                {
                    Some(balance) => {
                        balance.state == tokens_core::State::Ask && show::is_zero(&balance.amount)
                    }
                    None => true,
                };
                api::WaitingRow {
                    shown: show::waiting_shown(&transfer, &name, first, from_now_on),
                    transfer,
                }
            }))
        })
        .await
    }

    async fn form(&self, draft: api::Draft) -> Result<api::Form> {
        // (Its accounts by their spellings: `kept::worded`.)
        kept::worded(|| async {
            own_view_only()?;
            let ctx = context(&draft).await?;
            Ok(ticket::form(&draft, &ctx))
        })
        .await
    }

    async fn accept_all_form(&self, token: u32) -> Result<api::Form> {
        self.form(api::Draft {
            token,
            ..api::Draft::of(api::draft::ACCEPT_ALL)
        })
        .await
    }

    async fn place(&self, draft: api::Draft) -> Result<Receipt> {
        use api::draft as kind;
        own_view_only()?;
        let form = self.form(draft).await?;
        if let Some(why) = ticket::refusal(&form) {
            return Err(Error::new(why));
        }
        // The draft as the form completed it: the token's number, amounts
        // with the token's places.
        let d = form.draft;
        let account = d.account.trim().to_string();
        let keeper_type =
            || ticket::keeper_type(&d.type_text).ok_or_else(|| Error::new(ticket::NOT_A_TYPE));
        let token_name = match d.token {
            0 => String::new(),
            id => token(id)
                .await?
                .map_or_else(|| show::unknown_token(id), |t| show::name_of(&t)),
        };
        match d.kind.as_str() {
            kind::SEND => self.send(d.token, account, d.amount, d.memo, d.require_ack).await,
            kind::BURN => self.burn(d.token, d.amount, d.memo).await,
            kind::DEPOSIT => self.deposit(d.token, account, keeper_type()?, d.amount, d.memo).await,
            kind::DEPOSIT_FOR => self.deposit_for(d.token, account, d.beneficiary.trim().to_string(), keeper_type()?, d.amount, d.memo).await,
            kind::WITHDRAW => {
                // A word is the tag only of the user's own sub-account
                // (the keeper is the user, the type a sub-account's).
                let (kind, own) = (keeper_type()?, account == signed_in()?.to_string());
                self.withdraw(d.token, account, kind, typed_tag(&d.tag, kind, own)?, d.amount).await
            }
            kind::ACCEPT => self.accept(d.token, account, waiting_tag(&d.tag)?, d.memo).await,
            kind::ACCEPT_ALL => self.accept_all(d.token).await,
            kind::DECLINE => self.decline(d.token, account, waiting_tag(&d.tag)?, d.memo).await,
            kind::CANCEL => self.cancel(d.token, account, waiting_tag(&d.tag)?, d.memo).await,
            kind::TOKEN_STATE => self.set_token_state(d.token, d.option).await,
            kind::WATCH => {
                let on = d.option == "on";
                self.watch(d.token, on).await?;
                Ok(said(format!("{} {token_name}", if on { "Watching" } else { "No longer watching" }), &[]))
            }
            kind::CREATE => {
                let precision = d.option.trim().parse().map_err(|_| Error::new("Decimals: a number from 0 to 8."))?;
                self.create_named(d.name, precision, d.second, false, 0).await
            }
            kind::MINT => self.mint(d.token, d.amount, d.memo).await,
            kind::TAKE => self.take(d.token, ticket::issuers_address(&d), d.amount, d.memo, d.option.trim() != "keep").await,
            kind::FREEZE => self.freeze(d.token, ticket::issuers_address(&d), d.option.trim() == "on").await,
            kind::FLAG => self.set_flag(d.token, d.option, d.second == "on").await,
            kind::ICON => Err(Error::new("An icon's file is the view's to read: it calls set_icon with the form's token and type.")),
            kind::REMOVE_ICON => self.remove_icon(d.token).await,
            kind::ACCEPT_TOKEN => self.accept_token(d.token).await,
            kind::NEW_ACCOUNT => self.create_sub_account(d.token, d.name, d.amount, ticket::keep_typed(&d.option)).await,
            kind::PUT_IN => self.sub_deposit(d.token, d.name, d.amount).await,
            kind::TAKE_OUT => self.sub_withdraw(d.token, d.name, d.amount).await,
            kind::MOVE if !d.from.trustee.is_empty() || !d.to.trustee.is_empty() => self.move_between(d.token, d.from, d.to, d.amount).await,
            kind::MOVE => {
                let balance = |name: &str| name.is_empty() || name == "-";
                match (balance(&d.name), balance(&d.other)) {
                    (true, true) => Err(Error::new("From an account to itself is no movement.")),
                    (true, false) => self.sub_deposit(d.token, d.other, d.amount).await,
                    (false, true) => self.sub_withdraw(d.token, d.name, d.amount).await,
                    (false, false) => self.sub_move(d.token, d.name, d.other, d.amount).await,
                }
            }
            kind::OFFER => {
                let terms = match d.option.trim() {
                    "none" | "-" | "" => None,
                    bits => Some(bits.parse::<u8>().map_err(|_| Error::new("Terms: a number, or none."))?),
                };
                self.set_offer(d.token, keeper_type()?, terms).await
            }
            kind::ALLOW => {
                let days = ticket::days_typed(&d.days).ok_or_else(|| Error::new(ticket::NOT_DAYS))?;
                self.allow(account.clone(), d.token, d.each.clone(), d.total.clone(), days).await?;
                let (each, total) = (show::grouped(&d.each), show::grouped(&d.total));
                Ok(said(
                    format!("@{account} may take up to {each} {token_name} a payment, {total} in any {}", show::days_text(days)),
                    &[&account],
                ))
            }
            kind::REVOKE => {
                self.revoke(account.clone(), d.token).await?;
                Ok(said(format!("@{account} may no longer take {token_name}"), &[&account]))
            }
            // A row of a token's groups: between one of its addresses
            // and the user's balance. Into what somebody holds for the
            // user under a type of its own it is that keeper's deposit,
            // which states the terms it expects (and opens the escrow
            // where it is gone, as fuel's is once it was taken).
            kind::BETWEEN => {
                let deposit = matches!(d.option.as_str(), api::between::DEPOSIT | api::between::FUEL);
                let user = host::user();
                if deposit && !api::same_account(&d.to.trustee, &user) && d.to.tag == 0 && d.to.kind >= api::link::FIRST_KEEPER_KIND {
                    self.deposit(d.token, d.to.trustee, d.to.kind, d.amount, d.memo).await
                } else {
                    self.transfer(d.token, d.from, d.to, d.amount, d.memo).await
                }
            }
            kind::ORDER => self.set_order(d.token, d.from, d.option.trim() == "on").await,
            kind::REVOKE_PAYMENT => {
                let to = d.to.clone().named_for(&host::user());
                self.revoke_payment(account.clone(), d.token, d.to).await?;
                Ok(said(format!("@{account} may no longer pay {token_name} to {} without asking", to.words()), &[&account]))
            }
            other => Err(Error::new(format!("There is no form called {other:?}."))),
        }
    }

    async fn amount_typed(&self, text: String, token: u32) -> Result<api::Typed> {
        let precision = match token {
            0 => None,
            id => Some(known_token(id).await?.precision),
        };
        Ok(show::typed(&text, precision))
    }

    async fn link(&self, route: String, query: String, root: String) -> Result<api::Linked> {
        // (Its accounts by their spellings: `kept::worded`.)
        kept::worded(|| async {
            Ok(show::asked_as(
                show::link(&route, &query, &root),
                &host::user(),
            ))
        })
        .await
    }

    async fn link_to(&self, draft: api::Draft) -> Result<String> {
        show::link_to(&draft).map_err(Error::new)
    }

    async fn link_back(&self, back: String, status: String) -> Result<String> {
        Ok(show::link_back(&back, &status))
    }

    async fn liveness(&self) -> Result<api::Liveness> {
        Ok(state::liveness())
    }

    async fn permissions(&self, page: Page) -> Result<Connection<api::StandingPermission>> {
        // What the user allowed is theirs to see, in their own wallet.
        own_view_only()?;
        let rows = Table::<StandingRow>::new().range(page).await?;
        let tokens = tokens_of(rows.nodes().map(|row| row.token_id)).await?;
        let now = now_seconds();
        Ok(rows.map(|row| {
            let info = tokens
                .get(&row.token_id)
                .cloned()
                .unwrap_or_else(|| api::TokenInfo {
                    id: row.token_id,
                    ..api::TokenInfo::default()
                });
            match psio::from_pssz::<Permission>(&row.permission) {
                Ok(permission) => standing_permission(&permission, &info, now),
                // One that cannot be read allows nothing; it is listed so
                // that it can be taken back.
                Err(_) => api::StandingPermission {
                    app: row.app,
                    token_id: row.token_id,
                    token: info.label.clone(),
                    ..Default::default()
                },
            }
        }))
    }

    async fn profile_of(&self, account: String) -> Result<Option<api::Person>> {
        own_view_only()?;
        // Profiles owns this; its plugin decides whether the wallet may
        // read it (and asks the user, once). The failure, if it says no,
        // is the view's to take: it keeps its kind.
        let profile = profiles_client_api::api::Proxy(Remote::new(profiles_client_api::SERVICE))
            .profile(account)
            .await?;
        Ok(profile.map(|p| api::Person {
            account: p.account,
            display_name: p.display_name,
            avatar: p.avatar,
        }))
    }

    async fn requests(&self, page: Page) -> Result<Connection<api::Request>> {
        Ok(Table::<RequestRow>::new()
            .range(page)
            .await?
            .map(|row| row.request))
    }

    // ---- commands ----

    async fn send(
        &self,
        token: u32,
        to: String,
        amount: String,
        memo_text: String,
        require_ack: bool,
    ) -> Result<Receipt> {
        own_view_only()?;
        let me = signed_in()?;
        // WHAT WAS TYPED IS THE ACCOUNT STORED UNDER EXACTLY THAT SPELLING:
        // the host is asked before anything is signed, so that what is
        // sent goes to the account that was typed (a number is not its
        // name: another spelling may hash to it) and the receipt names
        // who was paid. A spelling no account is stored under is refused.
        let memo = memo(&memo_text)?;
        let recipient = crate::names::typed(&to).await?;
        let to = to.trim();
        let info = known_token(token).await?;
        let units = units_of(&amount, info.precision)?;
        let action = Service::pack().transfer(
            token,
            Address::own(me),
            Address::own(recipient),
            Quantity::new(units),
            memo,
            vec![],
            if require_ack {
                TransferFlags(tokens_core::flag::WAIT)
            } else {
                TransferFlags::NONE
            },
            Terms::NONE,
        );
        let did = done(format!("Sent {} to @{to}", amt(units, &info)), &[to]).of_a_send();
        command(
            did,
            format!("send {} {} to {to}", amount.trim(), info.label.clone()),
            action,
        )
        .await
    }

    // Accepting is the receiver moving the waiting transfer into its own
    // balance; declining is the receiver sending it back; cancelling is
    // the sender taking it back. Each moves all of it.
    async fn accept(
        &self,
        token: u32,
        creditor: String,
        tag: u64,
        memo_text: String,
    ) -> Result<Receipt> {
        let me = signed_in()?;
        settle(
            "accept",
            token,
            &creditor,
            &me.to_string(),
            tag,
            me,
            &memo_text,
        )
        .await
    }

    // EVERY TRANSFER THAT WAITS FOR THE USER AND CAN BE ACCEPTED AS IT IS,
    // IN ONE TRANSACTION (gofractally/psibase#2549). The rows are the
    // tables' own at this moment (`claimable_now`): one that left the
    // picture since a view drew it (its sender took it back) is not among
    // them, so it cannot fail the others. One the chain refuses all the
    // same (taken back in the blocks the picture has not heard yet) fails
    // the whole transaction: nothing is accepted, the marks are taken off,
    // the list is as it was, and the refusal is the chain's own words.
    async fn accept_all(&self, token: u32) -> Result<Receipt> {
        own_view_only()?;
        let me = signed_in()?;
        state::ready().await?;
        let taken = claimable_now(token).await?;
        if taken.rows.is_empty() {
            return Err(Error::new(
                "Nothing that waits for you can be accepted here now.",
            ));
        }
        let mut actions = Vec::with_capacity(taken.rows.len());
        let mut marks = Vec::with_capacity(taken.rows.len());
        let mut senders: Vec<&str> = Vec::new();
        for (id, creditor, tag, amount) in &taken.rows {
            // (Accepted tokens only: their details are in the tables.)
            let info = crate::names::calling(
                Table::<Token>::new()
                    .get(id)
                    .await?
                    .ok_or_else(|| Error::new(ticket::NO_SUCH_TOKEN))?
                    .info,
            )
            .await?;
            actions.push(Service::pack().transfer(
                *id,
                Address {
                    trustee: logic::account(creditor)?,
                    beneficiary: me,
                    kind: Kind(kind::WAITING),
                    tag: Tag(logic::pending_tag(*tag)?),
                },
                Address::own(me),
                Quantity::new(units_of(amount, info.precision)?),
                memo("")?,
                vec![],
                TransferFlags::NONE,
                Terms::NONE,
            ));
            marks.push((*id, creditor.clone(), me.to_string(), *tag));
            if !senders.contains(&creditor.as_str()) {
                senders.push(creditor);
            }
        }
        let words = ticket::claimable_words(&taken);
        state::settling_begins(&marks);
        let outcome = commands(
            done(format!("Accepted {words}"), &senders),
            format!("accept {words}"),
            actions,
        )
        .await;
        // Applied: the marks stay until the events take the rows away.
        if outcome.is_err() {
            state::settling_over(&marks);
        }
        outcome
    }

    async fn decline(
        &self,
        token: u32,
        creditor: String,
        tag: u64,
        memo_text: String,
    ) -> Result<Receipt> {
        let me = signed_in()?;
        let back = logic::account(&creditor)?;
        settle(
            "decline",
            token,
            &creditor,
            &me.to_string(),
            tag,
            back,
            &memo_text,
        )
        .await
    }

    async fn cancel(
        &self,
        token: u32,
        debitor: String,
        tag: u64,
        memo_text: String,
    ) -> Result<Receipt> {
        let me = signed_in()?;
        settle(
            "take back",
            token,
            &me.to_string(),
            &debitor,
            tag,
            me,
            &memo_text,
        )
        .await
    }

    async fn withdraw(
        &self,
        token: u32,
        custodian: String,
        kind: u8,
        tag: u64,
        amount: String,
    ) -> Result<Receipt> {
        own_view_only()?;
        let me = signed_in()?;
        // The escrow as the wallet listed it: its tag is part of which
        // escrow it is, and 0 names the one without.
        let info = known_token(token).await?;
        let units = units_of(&amount, info.precision)?;
        let from = Address {
            trustee: crate::names::named(&custodian).await?,
            beneficiary: me,
            kind: Kind(kind),
            tag: Tag(tag),
        };
        let action = Service::pack().transfer(
            token,
            from,
            Address::own(me),
            Quantity::new(units),
            Memo::empty(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        );
        let did = done(
            format!(
                "It is in your balance, {} from @{custodian}",
                amt(units, &info)
            ),
            &[&custodian],
        );
        command(
            did,
            format!(
                "withdraw {} {} from {custodian}",
                amount.trim(),
                info.label.clone()
            ),
            action,
        )
        .await
    }

    async fn deposit(
        &self,
        token: u32,
        custodian: String,
        kind: u8,
        amount: String,
        memo_text: String,
    ) -> Result<Receipt> {
        own_view_only()?;
        let me = signed_in()?;
        let memo = memo(&memo_text)?;
        let info = known_token(token).await?;
        let units = units_of(&amount, info.precision)?;
        let to = Address {
            trustee: crate::names::named(&custodian).await?,
            beneficiary: me,
            kind: Kind(kind),
            tag: Tag::NONE,
        };
        // THE DEPOSIT STATES THE TERMS IT EXPECTS: the escrow's terms as
        // read now (the row's, else the custodian's offer), which are
        // what the view shows before a deposit. The service refuses the
        // transfer if the row's terms are not those when it arrives.
        // Into an escrow the user is the trustee of, or where the terms
        // cannot be read, nothing is stated (0).
        let mut terms = 0;
        if me != to.trustee {
            let query = logic::custody_query(&host::user(), token, &custodian, kind)?;
            if let Ok(answer) = host::query(query).await {
                terms = logic::custody_from_json(&answer)
                    .ok()
                    .and_then(|found| found.terms)
                    .unwrap_or(0);
            }
        }
        let action = Service::pack().transfer(
            token,
            Address::own(me),
            to,
            Quantity::new(units),
            memo,
            vec![],
            TransferFlags::NONE,
            Terms(terms),
        );
        let did = done(
            format!("Deposited {} with @{custodian}", amt(units, &info)),
            &[&custodian],
        );
        command(
            did,
            format!(
                "deposit {} {} with {custodian}",
                amount.trim(),
                info.label.clone()
            ),
            action,
        )
        .await
    }

    // ---- sub-accounts ----

    async fn sub_accounts(&self, page: Page) -> Result<Connection<api::SubAccount>> {
        own_view_only()?;
        let me = signed_in()?.to_string();
        state::ready().await?;
        // The user's own escrows are among what is held for the user: the
        // rows whose trustee is the user, of the two types, with a tag.
        // The service has no list of those alone, so this is the list of
        // what is held for the user, a page at a time (the tables, then
        // the node, as `held_for_me`), with the others left out: a page
        // may be shorter than asked, or empty, with more to follow, and
        // says so truthfully. Nothing is scanned.
        let (edges, page_info, block, tokens): (
            Vec<(String, HeldRow)>,
            _,
            u32,
            BTreeMap<u32, api::TokenInfo>,
        ) = match at_node(&page)? {
            Some((at, size)) => {
                let (wallet, more, end, block) = beyond(&[List::Mine], at, size).await?;
                let tokens = infos(&wallet);
                let rows: Vec<(String, HeldRow)> = wallet
                    .held_for_me
                    .iter()
                    .map(|l| (end.clone(), state::held_of(l)))
                    .collect();
                let info = psibase_client_plugin::page::PageInfo {
                    has_next_page: more,
                    has_previous_page: true,
                    start_cursor: end.clone(),
                    end_cursor: end,
                };
                (rows, info, block, tokens)
            }
            None => {
                let rows = Table::<HeldRow>::new().range(page.clone()).await?;
                let tokens = tokens_of(rows.nodes().map(|h| h.token_id)).await?;
                let rows = goes_on(
                    rows,
                    &page,
                    state::more_of(List::Mine),
                    At {
                        list: 0,
                        cursor: String::new(),
                    }
                    .text(),
                );
                let info = rows.page_info.clone();
                (
                    rows.edges.into_iter().map(|e| (e.cursor, e.node)).collect(),
                    info,
                    state::block(),
                    tokens,
                )
            }
        };
        let mut out = Connection {
            edges: Vec::new(),
            page_info,
            block,
        };
        for (cursor, h) in edges {
            if !is_sub(&h, &me) {
                continue;
            }
            let (name, named) = sub_name(h.tag, h.kind);
            out.edges.push(psibase_client_plugin::page::Edge {
                cursor,
                node: api::SubAccount {
                    token: label(&tokens, h.token_id),
                    token_id: h.token_id,
                    named,
                    name,
                    tag: h.tag,
                    amount: h.amount,
                    keep_when_empty: h.kind == api::sub_account::KEPT,
                },
            });
        }
        Ok(out)
    }

    async fn sub_accounts_of(&self, token: u32, page: Page) -> Result<Connection<api::SubAccount>> {
        own_view_only()?;
        let (user, me) = (host::user(), state::me()?);
        let (size, forward) = page.size()?;
        if !forward || page.before.is_some() {
            return Err(Error::new(
                "a token's sub-accounts are read forward: `first` and `after`",
            ));
        }
        // The service's list of what is held for the user, within one
        // token and one trustee (the user): its rows are the user's own
        // escrows of that token and no others.
        let after = page.after.clone().unwrap_or_default();
        let query = logic::mine_within_query(&user, token, &user, size.max(1) as u32, &after)?;
        let (answer, stamp) = read_stamped(query).await?;
        let (view, written) = logic::list_page_from_json(&answer, me)?;
        let block = stamp.map_or(written, |stamp| stamp.number);
        let end = logic::held_through(&view, List::Mine);
        let wallet = logic::wallet(&view, &logic::Memos::new());
        let tokens = infos(&wallet);
        let mut edges = Vec::new();
        for line in &wallet.held_for_me {
            let h = state::held_of(line);
            // (An escrow of one of the two types without a tag is not a
            // sub-account; the service lists it here all the same.)
            if !is_sub(&h, &user) {
                continue;
            }
            let (name, named) = sub_name(h.tag, h.kind);
            edges.push(api::SubAccount {
                token: label(&tokens, h.token_id),
                token_id: h.token_id,
                named,
                name,
                tag: h.tag,
                amount: h.amount,
                keep_when_empty: h.kind == api::sub_account::KEPT,
            });
        }
        Ok(node_page(
            edges.into_iter(),
            end.is_some(),
            end.unwrap_or_default(),
            block,
        ))
    }

    async fn create_sub_account(
        &self,
        token: u32,
        name: String,
        amount: String,
        keep_when_empty: bool,
    ) -> Result<Receipt> {
        own_view_only()?;
        let me = signed_in()?;
        let (name, tag) = sub_tag(&name)?;
        let info = known_token(token).await?;
        let units = units_of(&amount, info.precision)?;
        let (kind, terms) = match keep_when_empty {
            true => (api::sub_account::KEPT, api::sub_account::KEPT_TERMS),
            false => (api::sub_account::PASSING, api::sub_account::PASSING_TERMS),
        };
        // One transaction: what the user offers for this type of escrow
        // (so that a part can be taken out, and whether it stays when
        // empty; set again each time: it is the same offer), then the
        // first deposit, which opens it with those terms.
        let offer = Service::pack().setOffer(token, Kind(kind), Some(Terms(terms)));
        let to = Address {
            trustee: me,
            beneficiary: me,
            kind: Kind(kind),
            tag: Tag(tag),
        };
        let transfer = Service::pack().transfer(
            token,
            Address::own(me),
            to,
            Quantity::new(units),
            Memo::empty(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        );
        let request = state::request_asked(format!(
            "sub-account {name}: {} {}",
            amount.trim(),
            info.label.clone()
        ))
        .await?;
        let mut transaction = host::transaction();
        transaction.add(offer.method.to_string(), offer.rawData.to_vec());
        transaction.add(transfer.method.to_string(), transfer.rawData.to_vec());
        let outcome = transaction.submit().await;
        let did = Said::plain(format!(
            "The sub-account {name} holds {}{}",
            amt(units, &info),
            if keep_when_empty {
                " (kept when empty)"
            } else {
                ""
            }
        ));
        let receipt = finished(request, outcome, Some(did)).await?;
        Table::<SubName>::new().put(&SubName { tag, kind }).await?;
        Ok(receipt)
    }

    async fn sub_deposit(&self, token: u32, name: String, amount: String) -> Result<Receipt> {
        own_view_only()?;
        let me = signed_in()?;
        let info = known_token(token).await?;
        let units = units_of(&amount, info.precision)?;
        let (name, to) = sub_address(me, token, &name).await?;
        let action = Service::pack().transfer(
            token,
            Address::own(me),
            to,
            Quantity::new(units),
            Memo::empty(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        );
        let did = done(format!("Put {} into {name}", amt(units, &info)), &[]);
        command(
            did,
            format!("into {name}: {} {}", amount.trim(), info.label.clone()),
            action,
        )
        .await
    }

    async fn sub_withdraw(&self, token: u32, name: String, amount: String) -> Result<Receipt> {
        own_view_only()?;
        let me = signed_in()?;
        let info = known_token(token).await?;
        let units = units_of(&amount, info.precision)?;
        let (name, from) = sub_address(me, token, &name).await?;
        let action = Service::pack().transfer(
            token,
            from,
            Address::own(me),
            Quantity::new(units),
            Memo::empty(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        );
        let did = done(format!("Took {} out of {name}", amt(units, &info)), &[]);
        command(
            did,
            format!("out of {name}: {} {}", amount.trim(), info.label.clone()),
            action,
        )
        .await
    }

    async fn sub_move(
        &self,
        token: u32,
        from: String,
        to: String,
        amount: String,
    ) -> Result<Receipt> {
        own_view_only()?;
        let me = signed_in()?;
        let info = known_token(token).await?;
        let units = units_of(&amount, info.precision)?;
        let (from_name, from) = sub_address(me, token, &from).await?;
        let (to_name, to) = sub_address(me, token, &to).await?;
        if from == to {
            return Err(Error::new("from a sub-account to itself is no movement"));
        }
        let action = Service::pack().transfer(
            token,
            from,
            to,
            Quantity::new(units),
            Memo::empty(),
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        );
        let did = done(
            format!("Moved {} from {from_name} to {to_name}", amt(units, &info)),
            &[],
        );
        command(
            did,
            format!(
                "{from_name} to {to_name}: {} {}",
                amount.trim(),
                info.label.clone()
            ),
            action,
        )
        .await
    }

    async fn set_offer(&self, token: u32, kind: u8, terms: Option<u8>) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        if kind < tokens_core::kind::FIRST_FREE {
            return Err(Error::new(
                "a type of your own is 16 or more: the types below are the service's",
            ));
        }
        let info = known_token(token).await?;
        let action = Service::pack().setOffer(token, Kind(kind), terms.map(Terms));
        let did = done(
            format!(
                "What you offer for type {kind} of {} is set",
                show::name_of(&info)
            ),
            &[],
        );
        command(
            did,
            format!("offer for type {kind} of {}", info.label.clone()),
            action,
        )
        .await
    }

    async fn transfer(
        &self,
        token: u32,
        from: api::Address,
        to: api::Address,
        amount: String,
        memo_text: String,
    ) -> Result<Receipt> {
        own_view_only()?;
        let me = signed_in()?.to_string();
        // (Their tags' names as this user is shown them, whatever the
        // view wrote in `name`.)
        let (from, to) = (from.named_for(&me), to.named_for(&me));
        let memo = memo(&memo_text)?;
        let (source, target) = (
            logic::address(&from.trustee, &from.beneficiary, from.kind, from.tag)?,
            logic::address(&to.trustee, &to.beneficiary, to.kind, to.tag)?,
        );
        let info = known_token(token).await?;
        let units = units_of(&amount, info.precision)?;
        let action = Service::pack().transfer(
            token,
            Address::of(&source),
            Address::of(&target),
            Quantity::new(units),
            memo,
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        );
        let did = done(
            format!(
                "Moved {} from {} to {}",
                amt(units, &info),
                from.words(),
                to.words()
            ),
            &[],
        );
        command(
            did,
            format!(
                "{} to {}: {} {}",
                from.words(),
                to.words(),
                amount.trim(),
                info.label.clone()
            ),
            action,
        )
        .await
    }

    async fn set_order(&self, token: u32, address: api::Address, on: bool) -> Result<Receipt> {
        own_view_only()?;
        let address = address.named_for(&signed_in()?.to_string());
        let at = logic::address(
            &address.trustee,
            &address.beneficiary,
            address.kind,
            address.tag,
        )?;
        let info = known_token(token).await?;
        let action = Service::pack().setOrder(token, Address::of(&at), on, None);
        let did = done(
            match on {
                true => format!("Your standing order is placed on {}", address.words()),
                false => format!("Your standing order is withdrawn from {}", address.words()),
            },
            &[],
        );
        command(
            did,
            format!(
                "{} a standing order: {} of {}",
                if on { "place" } else { "withdraw" },
                address.words(),
                info.label.clone()
            ),
            action,
        )
        .await
    }

    async fn set_up_escrow(
        &self,
        token: u32,
        beneficiary: String,
        kind: u8,
        tag: u64,
        terms: api::EscrowTerms,
        order: bool,
    ) -> Result<Receipt> {
        own_view_only()?;
        let me = signed_in()?.to_string();
        let terms = logic::TermsData {
            trustee_withdraws: terms.trustee_withdraws,
            beneficiary_withdraws: terms.beneficiary_withdraws,
            strangers_deposit: terms.strangers_deposit,
            kept_at_zero: terms.kept_at_zero,
            all_or_nothing: terms.all_or_nothing,
        };
        let (addr, bits) = logic::escrow_to_set_up(&me, &beneficiary, kind, tag, &terms, order)?;
        let info = known_token(token).await?;
        // One transaction: the trustee's own act opens the row, with its
        // standing order; where no order is wanted it is withdrawn again.
        let open = Service::pack().setOrder(token, Address::of(&addr), true, Some(Terms(bits)));
        let request = state::request_asked(format!(
            "set up an escrow for {beneficiary}: kind {kind} of {}",
            info.label.clone()
        ))
        .await?;
        let mut transaction = host::transaction();
        transaction.add(open.method.to_string(), open.rawData.to_vec());
        if !order {
            let withdraw = Service::pack().setOrder(token, Address::of(&addr), false, None);
            transaction.add(withdraw.method.to_string(), withdraw.rawData.to_vec());
        }
        let outcome = transaction.submit().await;
        let did = done(
            format!(
                "The escrow for @{beneficiary} is set up{}",
                if order {
                    ", with your standing order"
                } else {
                    ""
                }
            ),
            &[&beneficiary],
        );
        finished(request, outcome, Some(did)).await
    }

    // What a custodian holds for the user is the user's own to know: the
    // wallet's own view only (the legacy plugin's `queries.custody`, with
    // the same query and the same reading of its answer: `logic`).
    async fn custody(&self, token: u32, custodian: String, kind: u8) -> Result<api::CustodyTerms> {
        own_view_only()?;
        signed_in()?;
        let query = logic::custody_query(&host::user(), token, &custodian, kind)?;
        // Read with the block the answer is of (the reply's own stamp): the
        // session's floor holds for it, so it has the user's last deposit.
        let (answer, stamp) = read_stamped(query).await?;
        custody_terms(&answer, stamp.map_or(0, |stamp| stamp.number))
    }

    async fn burn(&self, token: u32, amount: String, memo_text: String) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        let memo = memo(&memo_text)?;
        let info = known_token(token).await?;
        let units = units_of(&amount, info.precision)?;
        let action = Service::pack().burn(token, Quantity::new(units), memo);
        let did = done(format!("Burned {}", amt(units, &info)), &[]);
        command(
            did,
            format!("burn {} {}", amount.trim(), info.label.clone()),
            action,
        )
        .await
    }

    async fn accept_token(&self, token: u32) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        let info = known_token(token).await?;
        let action = Service::pack().accept(token);
        let did = done(
            format!(
                "You accepted {}: you hold a balance of it from now on",
                show::name_of(&info)
            ),
            &[],
        );
        command(did, format!("accept {}", info.label.clone()), action).await
    }

    async fn set_token_state(&self, token: u32, state: String) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        let value = match state.as_str() {
            api::state::ASK => tokens_core::State::Ask,
            api::state::ACCEPT => tokens_core::State::Accept,
            api::state::REJECT => tokens_core::State::Reject,
            _ => return Err(Error::new("a token's state is ask, accept or reject")),
        };
        let info = known_token(token).await?;
        let action = Service::pack().setState(token, value as u8);
        let did = done(
            match state.as_str() {
                api::state::ACCEPT => format!(
                    "Saved, what people send you of {} goes straight into your balance",
                    show::name_of(&info)
                ),
                api::state::REJECT => {
                    format!("Saved, nobody can send you {}", show::name_of(&info))
                }
                _ => format!(
                    "Saved, what people send you of {} waits until you accept or decline it",
                    show::name_of(&info)
                ),
            },
            &[],
        );
        command(
            did,
            format!("{state} deposits of {}", info.label.clone()),
            action,
        )
        .await
    }

    async fn deposit_for(
        &self,
        token: u32,
        custodian: String,
        beneficiary: String,
        kind: u8,
        amount: String,
        memo_text: String,
    ) -> Result<Receipt> {
        own_view_only()?;
        let me = signed_in()?;
        let memo = memo(&memo_text)?;
        let info = known_token(token).await?;
        let units = units_of(&amount, info.precision)?;
        let to = Address {
            trustee: crate::names::named(&custodian).await?,
            beneficiary: crate::names::named(&beneficiary).await?,
            kind: Kind(kind),
            tag: Tag::NONE,
        };
        let action = Service::pack().transfer(
            token,
            Address::own(me),
            to,
            Quantity::new(units),
            memo,
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        );
        let did = done(
            format!(
                "Deposited {} with @{custodian} for @{beneficiary}",
                amt(units, &info)
            ),
            &[&custodian, &beneficiary],
        );
        command(
            did,
            format!(
                "deposit {} {} with {custodian} for {beneficiary}",
                amount.trim(),
                info.label.clone()
            ),
            action,
        )
        .await
    }

    // ---- the issuer's ----

    async fn create(&self, precision: u8, max_issued: String) -> Result<Receipt> {
        self.create_with(precision, max_issued, false).await
    }

    async fn create_with(
        &self,
        precision: u8,
        max_issued: String,
        issuer_sees_all: bool,
    ) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        logic::check_precision(precision)?;
        let units = units_of(&max_issued, precision)?;
        let places = psibase::services::token_types::Precision::new(precision)
            .map_err(|_| Error::from(crate::errors::ErrorType::BadPrecision))?;
        // Whether the issuer may read every balance and transfer of the
        // token is given when it is created, or never.
        let action = match issuer_sees_all {
            true => Service::pack().createWith(
                places,
                Quantity::new(units),
                // (WITH ITS RECORD OF TRANSFERS KEPT FROM THE START: to see
                // every transfer there has to be a list of them.)
                TokenSettings(SEES_AND_KEEPS),
                Proxies::NONE,
            ),
            false => Service::pack().create(places, Quantity::new(units)),
        };
        let sees = if issuer_sees_all {
            "; you can see every balance and transfer of it"
        } else {
            ""
        };
        let did = done(
            format!(
                "Token created with {precision} decimals, at most {}{sees}",
                show::grouped(&show::from_units(units, precision))
            ),
            &[],
        );
        let receipt = command(
            did,
            format!(
                "create a token: {precision} decimals, at most {}",
                max_issued.trim()
            ),
            action,
        )
        .await;
        receipt
    }

    async fn create_named(
        &self,
        name: String,
        precision: u8,
        max_issued: String,
        issuer_sees_all: bool,
        may_proxy: u8,
    ) -> Result<Receipt> {
        own_view_only()?;
        let me = signed_in()?;
        let name = show::issuer_token_name(&name).map_err(Error::new)?;
        logic::check_precision(precision)?;
        if may_proxy & !15 != 0 {
            return Err(Error::new("what a token may route to its issuer is some of: transfers, who may hold it, set-up, balances"));
        }
        let units = units_of(&max_issued, precision)?;
        let places = psibase::services::token_types::Precision::new(precision)
            .map_err(|_| Error::from(crate::errors::ErrorType::BadPrecision))?;
        // (A token that may be proxied lets its issuer see all: the
        // service takes no other combination.)
        let settings = if issuer_sees_all || may_proxy != 0 {
            SEES_AND_KEEPS
        } else {
            0
        };
        let action = Service::pack().createNamed(
            places,
            Quantity::new(units),
            TokenSettings(settings),
            Proxies(may_proxy),
            psibase::services::token_types::TokenName::new(name.number()),
        );
        // (Called by the issuer's spelling, which is the user's own.)
        kept::learn_of([me.value]).await?;
        let called = tokens_core::name::label(&kept::written_held(&me.to_string()), Some(&name), 0);
        let sees = if settings != 0 {
            "; you can see every balance and transfer of it"
        } else {
            ""
        };
        let did = done(
            format!(
                "{called} created with {precision} decimals, at most {}{sees}",
                show::grouped(&show::from_units(units, precision))
            ),
            &[],
        );
        command(
            did,
            format!(
                "create the token {called}: {precision} decimals, at most {}",
                max_issued.trim()
            ),
            action,
        )
        .await
    }

    async fn set_issuer_name(&self, token: u32, name: String) -> Result<Receipt> {
        own_view_only()?;
        let me = signed_in()?;
        let info = known_token(token).await?;
        let name = show::issuer_token_name(&name).map_err(Error::new)?;
        kept::learn_of([me.value]).await?;
        let called =
            tokens_core::name::label(&kept::written_held(&me.to_string()), Some(&name), token);
        let did = done(format!("{} is now called {called}", info.label), &[]);
        command(
            did,
            format!("name {} {called}, for good", info.label.clone()),
            Service::pack().setName(
                token,
                psibase::services::token_types::TokenName::new(name.number()),
            ),
        )
        .await
    }

    async fn create_proxied(
        &self,
        precision: u8,
        max_issued: String,
        may_proxy: u8,
    ) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        logic::check_precision(precision)?;
        if may_proxy == 0 || may_proxy & !15 != 0 {
            return Err(Error::new("what a token may route to its issuer is some of: transfers, who may hold it, set-up, balances"));
        }
        let units = units_of(&max_issued, precision)?;
        let places = psibase::services::token_types::Precision::new(precision)
            .map_err(|_| Error::from(crate::errors::ErrorType::BadPrecision))?;
        // A token that may be proxied lets its issuer see all, and keeps
        // the issuer's rights to take, to freeze and to cancel: the
        // service takes no other combination.
        let action = Service::pack().createWith(
            places,
            Quantity::new(units),
            TokenSettings(SEES_AND_KEEPS),
            Proxies(may_proxy),
        );
        let did = done(
            format!(
                "Token created with {precision} decimals, at most {}; its issuer's contract may come to run: {}",
                show::grouped(&show::from_units(units, precision)),
                api::proxy::words(may_proxy)
            ),
            &[],
        );
        command(
            did,
            format!(
                "create a token run by its issuer's contract: {precision} decimals, at most {}",
                max_issued.trim()
            ),
            action,
        )
        .await
    }

    async fn sweep(
        &self,
        token: u32,
        rows: Vec<api::Address>,
        holders: Vec<String>,
        record: bool,
    ) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        let count = rows.len() + holders.len() + usize::from(record);
        if count == 0 || count > 32 {
            return Err(Error::new("one removal takes 1 to 32 things"));
        }
        let mut at = Vec::with_capacity(rows.len());
        for row in &rows {
            at.push(Address::of(&logic::address(
                &row.trustee,
                &row.beneficiary,
                row.kind,
                row.tag,
            )?));
        }
        let mut accounts = Vec::with_capacity(holders.len());
        for holder in &holders {
            accounts.push(logic::account(holder)?);
        }
        let action = Service::pack().sweep(token, at, vec![], accounts, record);
        let what = if record {
            "and the token itself"
        } else {
            "of a cancelled token"
        };
        let did = done(
            format!("Removed {} things {what}", count - usize::from(record)),
            &[],
        );
        command(
            did,
            format!("remove {count} things of cancelled token #{token}"),
            action,
        )
        .await
    }

    async fn set_proxies(&self, token: u32, proxies: u8) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        let info = known_token(token).await?;
        let action = Service::pack().setProxies(token, Proxies(proxies));
        let did = done(
            format!(
                "Saved, {} asks its issuer's contract about: {}",
                show::name_of(&info),
                api::proxy::words(proxies)
            ),
            &[],
        );
        command(
            did,
            format!(
                "route {} of {} to its issuer",
                api::proxy::words(proxies),
                info.label.clone()
            ),
            action,
        )
        .await
    }

    async fn give_up_proxy(&self, token: u32, groups: u8) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        let info = known_token(token).await?;
        let action = Service::pack().giveUpProxy(token, Proxies(groups));
        let did = done(
            format!(
                "Given up for good: {} can never ask its issuer's contract about {}",
                show::name_of(&info),
                api::proxy::words(groups)
            ),
            &[],
        );
        command(
            did,
            format!(
                "give up routing {} of {}",
                api::proxy::words(groups),
                info.label.clone()
            ),
            action,
        )
        .await
    }

    async fn cancel_token(&self, token: u32, days: u8) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        if days > 30 {
            return Err(Error::new("the deadline is 0 to 30 days"));
        }
        let info = known_token(token).await?;
        let action = Service::pack().cancel(token, days);
        let did = done(
            format!(
                "Cancelled, for good: nothing of {} moves again, holders lose what they held, and anyone may remove what is left after {days} days",
                show::name_of(&info)
            ),
            &[],
        );
        command(
            did,
            format!(
                "cancel {} for good; its holders lose their balances",
                info.label.clone()
            ),
            action,
        )
        .await
    }

    async fn allow_holder(&self, token: u32, account: String) -> Result<Receipt> {
        record_holder(token, account, logic::Standing::Approved).await
    }

    async fn deny_holder(&self, token: u32, account: String) -> Result<Receipt> {
        record_holder(token, account, logic::Standing::Rejected).await
    }

    async fn forget_holder(&self, token: u32, account: String) -> Result<Receipt> {
        record_holder(token, account, logic::Standing::None).await
    }

    async fn mint(&self, token: u32, amount: String, memo_text: String) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        let memo = memo(&memo_text)?;
        let info = known_token(token).await?;
        let units = units_of(&amount, info.precision)?;
        let action = Service::pack().mint(token, Quantity::new(units), memo);
        let did = done(
            format!("Minted {} into your balance", amt(units, &info)),
            &[],
        );
        let receipt = command(
            did,
            format!("mint {} {}", amount.trim(), info.label.clone()),
            action,
        )
        .await;
        receipt
    }

    // What was "recall": an ordinary transfer out of the address, which
    // the service lets the token's issuer make by its right. To the
    // retired address (the issuer's) it is destroyed, as recall did.
    async fn take(
        &self,
        token: u32,
        from: api::Address,
        amount: String,
        memo_text: String,
        destroy: bool,
    ) -> Result<Receipt> {
        own_view_only()?;
        let me = signed_in()?;
        let from = from.named_for(&me.to_string());
        let memo = memo(&memo_text)?;
        let source = logic::address(&from.trustee, &from.beneficiary, from.kind, from.tag)?;
        let info = known_token(token).await?;
        let units = units_of(&amount, info.precision)?;
        let to = if destroy {
            tokens_core::ledger::Addr::retired(me.value)
        } else {
            tokens_core::ledger::Addr::own(me.value)
        };
        let action = Service::pack().transfer(
            token,
            Address::of(&source),
            Address::of(&to),
            Quantity::new(units),
            memo,
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        );
        let place = show::issuers_place(&from);
        let names: Vec<&str> = if api::same_account(&from.trustee, &from.beneficiary) {
            vec![&from.trustee]
        } else {
            vec![&from.trustee, &from.beneficiary]
        };
        let did = done(
            match destroy {
                true => format!("Took and destroyed {} from {place}", amt(units, &info)),
                false => format!("Took {} from {place} into your balance", amt(units, &info)),
            },
            &names,
        );
        command(
            did,
            format!(
                "take {} {} from {}",
                amount.trim(),
                info.label.clone(),
                from.words()
            ),
            action,
        )
        .await
    }

    async fn freeze(&self, token: u32, address: api::Address, frozen: bool) -> Result<Receipt> {
        own_view_only()?;
        let address = address.named_for(&signed_in()?.to_string());
        let at = logic::address(
            &address.trustee,
            &address.beneficiary,
            address.kind,
            address.tag,
        )?;
        let info = known_token(token).await?;
        let action = Service::pack().freeze(token, Address::of(&at), frozen);
        let place = show::issuers_place(&address);
        let names: Vec<&str> = if api::same_account(&address.trustee, &address.beneficiary) {
            vec![&address.trustee]
        } else {
            vec![&address.trustee, &address.beneficiary]
        };
        let did = done(
            match frozen {
                true => format!(
                    "Frozen: nothing of {} goes into or out of {place}",
                    show::name_of(&info)
                ),
                false => format!(
                    "Unfrozen: {place} takes and gives {} again",
                    show::name_of(&info)
                ),
            },
            &names,
        );
        command(
            did,
            format!(
                "{} {} of {}",
                if frozen { "freeze" } else { "unfreeze" },
                address.words(),
                info.label.clone()
            ),
            action,
        )
        .await
    }

    async fn set_history(&self, token: u32, on: bool) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        let info = known_token(token).await?;
        command(
            done(
                if on {
                    format!(
                        "{} keeps a record of every transfer of it from now on",
                        info.label
                    )
                } else {
                    format!("{} keeps no record of its transfers any more", info.label)
                },
                &[],
            ),
            format!(
                "{} the record of {}'s transfers",
                if on { "keep" } else { "stop keeping" },
                info.label
            ),
            Service::pack().setHistory(token, on),
        )
        .await
    }

    async fn set_flag(&self, token: u32, flag: String, enabled: bool) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        // What the flag is on the chain: one of the token's settings (a
        // right its issuer gives up: `setTokenConf` turns it on, by its
        // bit, and nothing turns it off), or the `accept` group of what
        // the token proxies (who may hold it).
        enum Flag {
            Setting(TokenSettings),
            ApprovesHolders,
            OpenToAll,
        }
        let which = match flag.as_str() {
            api::flag::UNRECALLABLE => Flag::Setting(TokenSettings::UNRECALLABLE),
            api::flag::UNFREEZABLE => Flag::Setting(TokenSettings::UNFREEZABLE),
            api::flag::UNCANCELLABLE => Flag::Setting(TokenSettings::UNCANCELLABLE),
            api::flag::APPROVES_HOLDERS => Flag::ApprovesHolders,
            api::flag::OPEN_TO_ALL => Flag::OpenToAll,
            _ => {
                return Err(Error::new(
                    "a token's flag is: unrecallable, unfreezable, uncancellable, approves-holders, open-to-all",
                ))
            }
        };
        // ONLY `approves-holders` CAN BE TURNED OFF. The others are given
        // up for good: nothing is sent for them.
        if !enabled && !matches!(which, Flag::ApprovesHolders) {
            return Err(Error::new(format!("{flag} cannot be turned off again")));
        }
        let info = known_token(token).await?;
        let (action, said) = match which {
            Flag::Setting(setting) => (
                Service::pack().setTokenConf(token, setting),
                if setting == TokenSettings::UNRECALLABLE {
                    "can never be taken from its holders by its issuer"
                } else if setting == TokenSettings::UNFREEZABLE {
                    "can never have an address frozen by its issuer"
                } else {
                    "can never be cancelled by its issuer"
                },
            ),
            Flag::ApprovesHolders if enabled => (
                Service::pack().setProxies(token, Proxies(info.proxies | api::proxy::ACCEPT)),
                "can be accepted only by accounts its issuer approves, or its issuer's contract lets in",
            ),
            Flag::ApprovesHolders => (
                Service::pack().setProxies(token, Proxies(info.proxies & !api::proxy::ACCEPT)),
                "can be accepted by anyone its issuer has not rejected",
            ),
            Flag::OpenToAll => (
                Service::pack().giveUpProxy(token, Proxies(api::proxy::ACCEPT)),
                "is open to all: anyone may accept it, and its issuer can never choose its holders",
            ),
        };
        let did = done(format!("Saved, {} {said}", show::name_of(&info)), &[]);
        let receipt = command(
            did,
            format!(
                "{} {flag} on {}",
                if enabled { "set" } else { "clear" },
                info.label.clone()
            ),
            action,
        )
        .await;
        receipt
    }

    async fn set_icon(&self, token: u32, image: Vec<u8>, mime: String) -> Result<Receipt> {
        own_view_only()?;
        let user = signed_in()?;
        let info = known_token(token).await?;
        // The wallet's own rule for what a person uploads (the token
        // service holds the file's size too, by what the store says of it;
        // what kind of image it is only the wallet knows).
        logic::check_icon(&image, &mime)?;
        // WHAT THE CHAIN WOULD REFUSE AND THE WALLET CAN KNOW IS REFUSED
        // HERE, BEFORE ANYTHING IS STORED: the Files app's plugin stores a
        // file in a transaction of its own (`app_write`; it has no way to
        // add its write to another plugin's transaction), so the image is
        // in the user's files before `setIcon` is sent.
        let name = show::name_of(&info);
        if !api::same_account(&info.issuer, user.to_string()) {
            return Err(Error::new(icon_not_issuers(
                &name,
                &kept::written_held(&info.issuer),
            )));
        }
        if info.cancelled != 0 {
            return Err(Error::new(icon_of_cancelled(&name)));
        }
        // The handle the content store gives these bytes.
        let handle = logic::icon_handle(&image);
        let size = image.len();
        // THE IMAGE GOES INTO THE CONTENT STORE: the wallet's folder of
        // the user's own files (the Files app lets an app store there and
        // nowhere else), one file per token, in place of the one before.
        // Room for it is asked of the user once, in the Files app's own
        // page; until they answer this call ends `needs-user`.
        let tier = ipfs_client_api::apps::tier::FILES;
        if !files().app_usage(tier).await?.granted {
            files().app_request(tier, ICON_ROOM).await?;
        }
        // (What is there now, the icon before this one: put back if the
        // token is not given the new one.)
        let path = icon_path(token);
        let before = files().app_read(path.clone()).await?;
        files().app_write(path.clone(), image).await?;
        // Then the token is given the handle: the one action of this
        // service.
        let did = done(format!("Icon set for {name} ({size} bytes)"), &[]);
        let receipt = command(
            did,
            format!("set the icon of {}", info.label.clone()),
            Service::pack().setIcon(token, handle),
        )
        .await;
        // NOT APPLIED: THE USER'S FILES ARE AS THEY WERE. The image just
        // stored is taken out again, or the file before it put back. (An
        // outcome that is not known leaves the image: the token may have
        // been given it.) What the Files app says of that is logged; the
        // command's own failure is what the person is told.
        if let Err(failure) = &receipt {
            if failure.kind() != psibase_client_plugin::kind::UNKNOWN_OUTCOME {
                let undone = match before {
                    Some(bytes) => files().app_write(path, bytes).await,
                    None => files().app_remove(path).await,
                };
                if let Err(error) = undone {
                    psibase_client_plugin::log(&format!(
                        "the icon file of token {token} could not be put back as it was: {}",
                        error.text()
                    ));
                }
            }
        }
        receipt
    }

    async fn remove_icon(&self, token: u32) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        let info = known_token(token).await?;
        let did = done(format!("Icon removed from {}", show::name_of(&info)), &[]);
        let receipt = command(
            did,
            format!("remove the icon of {}", info.label.clone()),
            Service::pack().removeIcon(token),
        )
        .await?;
        // APPLIED: THE IMAGE LEAVES THE USER'S FILES TOO, where the file
        // the wallet keeps for this token (`icons/<token>`) is still the
        // image that was the token's icon. Another file there, or none, is
        // left alone. The icon is removed whatever the Files app says: a
        // file that could not be taken out is logged.
        let path = icon_path(token);
        let kept = match files().app_read(path.clone()).await {
            Ok(Some(bytes)) if logic::icon_handle(&bytes).as_slice() == info.icon.as_slice() => {
                files().app_remove(path).await
            }
            Ok(_) => Ok(()),
            Err(error) => Err(error),
        };
        if let Err(error) = kept {
            psibase_client_plugin::log(&format!(
                "the icon file of token {token} was not taken out of the user's files: {}",
                error.text()
            ));
        }
        Ok(receipt)
    }

    async fn watch(&self, token: u32, on: bool) -> Result<()> {
        own_view_only()?;
        if on {
            known_token(token).await?;
        }
        state::watch(token, on).await
    }

    async fn allow(
        &self,
        app: String,
        token: u32,
        each: String,
        total: String,
        days: u32,
    ) -> Result<()> {
        own_view_only()?;
        signed_in()?;
        give_permission(&app, token, &each, &total, days).await
    }

    async fn revoke(&self, app: String, token: u32) -> Result<()> {
        own_view_only()?;
        // Taken back on purpose: the app may ask again, also in this session.
        REFUSED.with(|r| r.borrow_mut().remove(&(app.clone(), token)));
        Table::<StandingRow>::new()
            .erase(&(app.clone(), token))
            .await?;
        state::permission_changed(&app, token);
        Ok(())
    }

    // ---- for other apps' plugins ----

    // THE READ GRANT. `request_read` asks; the three reads answer under it
    // and otherwise fail `not-granted` (see the interface).

    async fn request_read(&self) -> Result<String> {
        // Only the app the user is in asks: not a plugin it called.
        let app = calling_app()?;
        signed_in()?;
        // Decided: the answer stands until the user has the wallet forget
        // it. An app that was refused is not put before the user again.
        if let Some(reader) = Table::<Reader>::new().get(&reader_key(&app)).await? {
            return Ok(if reader.allowed {
                api::read::GRANTED
            } else {
                api::read::REFUSED
            }
            .to_string());
        }
        let request = Asked {
            app: app.clone(),
            what: api::what::BALANCES.to_string(),
            ..Asked::default()
        };
        Err(to_the_user(
            request,
            "to read, on this device: your balances; what waits for you to accept; which tokens you have accepted or rejected",
        )
        .await)
    }

    async fn acceptance(&self, token: u32) -> Result<String> {
        readers_app().await?;
        Ok(acceptance_of(token).await?.answer().name().to_string())
    }

    async fn acceptances(&self, page: Page) -> Result<Connection<api::AcceptanceOf>> {
        page.size()?;
        readers_app().await?;
        state::ready().await?;
        let block = state::block();
        let mut rows = Table::<Balance>::new().range(page).await?;
        // A line of the wallet for a token of which something only waits
        // is no balance: the user has not accepted that token.
        rows.edges.retain(|edge| edge.node.accepted);
        Ok(rows
            .map(|balance| api::AcceptanceOf {
                token_id: balance.token_id,
                state: if balance.state == api::state::REJECT {
                    api::accepted::REJECTED
                } else {
                    api::accepted::ACCEPTED
                }
                .to_string(),
            })
            .at_block(block))
    }

    async fn balance_of_user(&self, token: u32) -> Result<api::OneBalance> {
        balance_of_user_as_of(token, 0).await?.whole()
    }

    async fn sources_of_user(&self, token: u32) -> Result<Vec<api::Source>> {
        let app = readers_app().await?;
        let info = known_token(token).await?;
        state::ready().await?;
        let user = host::user();
        let own = match Table::<Balance>::new().get(&token).await? {
            Some(balance) => balance.amount,
            None => match logic::user_balance_from_json(
                &host::query(logic::balance_query(&user, token)?).await?,
            )? {
                Some(line) => line.balance,
                None => "0".to_string(),
            },
        };
        let mut sources = vec![api::Source {
            what: api::source::BALANCE.to_string(),
            units: logic::parse_amount(&own, info.precision)?,
            amount: own,
            ..Default::default()
        }];
        // What is held for the user of this token, as the wallet's tables
        // have it: the user's own sub-accounts first, then others'.
        let mut held: Vec<HeldRow> = Table::<HeldRow>::new()
            .range(Page::first(psibase_client_plugin::page::MAX_PAGE))
            .await?
            .nodes()
            .filter(|row| row.token_id == token && row.withdrawable && !row.frozen)
            .cloned()
            .collect();
        // NOT what ANOTHER app holds for the user (an app's escrow, type
        // 16 or more): `request_payment` refuses the calling app that
        // source, so it is not offered as one.
        held.retain(|row| {
            api::same_account(&row.custodian, &user)
                || api::same_account(&row.custodian, &app)
                || row.kind < tokens_core::kind::FIRST_FREE
        });
        // (Each of the two by the keepers' spellings: `held_in_order`.)
        held_in_order(&mut held, |row| {
            (row.token_id, &row.custodian, row.kind, row.tag)
        })
        .await?;
        held.sort_by_key(|row| !is_sub(row, &user));
        for row in held {
            let units = logic::parse_amount(&row.amount, info.precision)?;
            if units == 0 {
                continue;
            }
            let sub = is_sub(&row, &user);
            let name = if sub {
                sub_name(row.tag, row.kind).0
            } else {
                String::new()
            };
            sources.push(api::Source {
                what: if sub {
                    api::source::SUB_ACCOUNT
                } else {
                    api::source::HOLDING
                }
                .to_string(),
                from: api::Address {
                    trustee: row.custodian,
                    beneficiary: user.clone(),
                    kind: row.kind,
                    tag: row.tag,
                    name: name.clone(),
                },
                name,
                amount: row.amount,
                units,
                whole_only: row.whole_only,
            });
        }
        Ok(sources)
    }

    async fn balances_of_user(&self, page: Page) -> Result<Connection<api::UserBalance>> {
        page.size()?;
        readers_app().await?;
        state::ready().await?;
        let block = state::block();
        let rows = Table::<Balance>::new().range(page).await?;
        let tokens = tokens_of(rows.nodes().map(|b| b.token_id)).await?;
        Ok(rows
            .map(|balance| {
                let info = tokens.get(&balance.token_id).cloned().unwrap_or_default();
                api::UserBalance {
                    token_id: balance.token_id,
                    label: info.label,
                    precision: info.precision,
                    balance: balance.amount,
                }
            })
            .at_block(block))
    }

    async fn pay(
        &self,
        token: u32,
        amount: String,
        memo_text: String,
        expected_user: String,
    ) -> Result<Receipt> {
        use crate::errors::ErrorType;
        let app = calling_app()?;
        let me = signed_in()?;
        // The payment is taken by the app the user is in (the app whose
        // view started this, not a plugin that app called on the way),
        // from the account its view showed.
        if !crate::standing::may_ask(&host::origin(), &app, &host::user(), &expected_user) {
            return Err(ErrorType::NotAsShown.into());
        }
        let Some(mut permission) = permission_of(&app, token).await? else {
            return Err(ErrorType::NoStanding(app).into());
        };
        let memo = memo(&memo_text)?;
        let info = known_token(token).await?;
        let units = units_of(&amount, info.precision)?;
        let now = now_seconds();
        permission
            .check(units, now)
            .map_err(|why| refusal(why, info.precision))?;
        // Counted before it is sent, and for good: a count that came back
        // when a transaction failed could be kept low by an app that ends
        // at the right moment. Conditional on what was read: two payments
        // at once cannot both count from the same total.
        let before = standing_row(&permission);
        permission.record(units, &memo_text, now);
        if !Table::<StandingRow>::new()
            .put_if(&standing_row(&permission), Some(&before))
            .await?
        {
            return Err(Error::new("another payment was being counted: ask again"));
        }
        state::permission_changed(&app, token);
        let action = Service::pack().transfer(
            token,
            Address::own(me),
            Address::own(logic::account(&app)?),
            Quantity::new(units),
            memo,
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        );
        let what = format!(
            "pay {} {} to {app} (standing permission)",
            amount.trim(),
            info.label.clone()
        );
        let request = state::request_asked(what.clone()).await?;
        let mut transaction = host::transaction();
        transaction.add(action.method.to_string(), action.rawData.to_vec());
        // Nobody is asked: what the user allowed this app is the check.
        let outcome = transaction.submit_under(what).await;
        finished(request, outcome, None).await
    }

    async fn my_permission(&self, token: u32) -> Result<Option<api::StandingPermission>> {
        // What the calling app is told is its own permission, nobody else's.
        let app = calling_app()?;
        let Some(permission) = permission_of(&app, token).await? else {
            return Ok(None);
        };
        Ok(Some(standing_permission(
            &permission,
            &known_token(token).await?,
            now_seconds(),
        )))
    }

    async fn give_up(&self, token: u32) -> Result<()> {
        let app = calling_app()?;
        Table::<StandingRow>::new()
            .erase(&(app.clone(), token))
            .await?;
        // And those it has for a destination, of this token: its rows
        // follow the key of the app alone (a key is its members' keys one
        // after the other, and a text's key ends where no longer text's
        // goes on: the key of the app ALONE sorts before every row of it).
        let after = psibase_client_plugin::page::cursor_of(&psio::to_key(&app));
        let rows = Table::<StandingTo>::new()
            .range(Page::after(psibase_client_plugin::page::MAX_PAGE, after))
            .await?;
        for row in rows
            .nodes()
            .take_while(|row| row.app == app)
            .filter(|row| row.token_id == token)
        {
            Table::<StandingTo>::new()
                .erase(&(row.app.clone(), row.token_id, row.to.clone()))
                .await?;
        }
        state::permission_changed(&app, token);
        Ok(())
    }

    async fn request_permission(
        &self,
        token: u32,
        each: String,
        total: String,
        days: u32,
    ) -> Result<bool> {
        // Only the app the user is in asks: not a plugin it called.
        let app = calling_app()?;
        signed_in()?;
        let info = known_token(token).await?;
        // Checked before the user is asked: a question is never put for
        // limits that could not be given.
        let (each_units, total_units) = (
            typed_units(&each, info.precision)?,
            typed_units(&total, info.precision)?,
        );
        Permission::new(&app, token, each_units, total_units, days, now_seconds())
            .map_err(|why| refusal(why, info.precision))?;
        // In this session the user said no to this app for this token:
        // it is not brought up again until the wallet is started anew.
        if REFUSED.with(|r| r.borrow().contains(&(app.clone(), token))) {
            return Ok(false);
        }
        let request = Asked {
            app: app.clone(),
            what: api::what::PERMISSION.to_string(),
            token_id: token,
            each: each.trim().to_string(),
            total: total.trim().to_string(),
            days,
            ..Asked::default()
        };
        // Decided since it was asked (in the view that was presented, or
        // in another run of the program): the app hears it, once. An
        // allowed permission was given when the user decided.
        let waiting = Table::<Asked>::new()
            .range(Page::first(psibase_client_plugin::page::MAX_PAGE))
            .await?;
        let user = host::user();
        let heard = |row: &&Asked| {
            same_request(row, &request)
                && asked_of_me(row, &user)
                && matches!(
                    row.status.as_str(),
                    api::decision::ALLOWED | api::decision::DECLINED
                )
        };
        if let Some(row) = waiting.nodes().find(heard) {
            Table::<Asked>::new().erase(&row.id).await?;
            state::decisions_changed();
            let allowed = row.status == api::decision::ALLOWED;
            if !allowed {
                REFUSED.with(|r| r.borrow_mut().insert((app.clone(), token)));
            }
            return Ok(allowed);
        }
        Err(to_the_user(request, "whether it may take payments").await)
    }

    async fn decisions(&self, page: Page) -> Result<Connection<api::Asking>> {
        own_view_only()?;
        let user = host::user();
        let mut rows = Table::<Asked>::new().range(page).await?;
        // Nothing of a request that was asked of another account.
        rows.edges.retain(|edge| asked_of_me(&edge.node, &user));
        for edge in rows.edges.iter_mut() {
            edge.node = current(edge.node.clone()).await?;
        }
        let tokens = tokens_of(
            rows.nodes()
                .filter(|row| !row.of_no_token())
                .map(|row| row.token_id),
        )
        .await?;
        Ok(rows.map(|row| asking(row, &tokens)))
    }

    async fn request(&self, id: String) -> Result<api::Requested> {
        requested(found(&id).await?).await
    }

    async fn decide(&self, id: String, allow: bool) -> Result<api::Back> {
        let row = to_decide(&id).await?;
        if row.what == api::what::BALANCES {
            // The answer is kept as the app's reader row; the request is
            // done with (and, allowed, noted as a first approval) in the
            // same write.
            let user = row.user.clone().unwrap_or_else(host::user);
            let mut batch = Batch::new()
                .put(&Reader {
                    user,
                    app: row.app.clone(),
                    allowed: allow,
                })
                .erase::<Asked>(&id);
            if allow {
                batch = with_first_approval(batch, &row).await?;
            }
            batch.commit().await?;
            state::decisions_changed();
            // Done: the client goes back to where the user was, and the
            // call that needed this is delivered once more.
            let _ = host::dismiss(id).await;
            return Ok(api::Back::default());
        }
        let mut row = row;
        if allow && row.what == api::what::PERMISSION {
            give_permission(&row.app, row.token_id, &row.each, &row.total, row.days).await?;
            row.given = Some(given_limits(row.token_id, &row.each, &row.total, row.days).await?);
        }
        // (A payment: approved or declined as asked, and nothing else is
        // written. Its approval is the row, used up by the asker's retry.)
        decided(row, allow).await
    }

    async fn decide_standing(
        &self,
        id: String,
        each: String,
        total: String,
        days: u32,
    ) -> Result<api::Back> {
        let row = to_decide(&id).await?;
        if let Some(payment) = row
            .payment
            .clone()
            .filter(|_| row.what == api::what::PAYMENT)
        {
            // A standing permission is given to the app the user is in,
            // not to a plugin that app called on the way.
            if row.origin != row.app {
                return Err(Error::new(format!(
                    "{} sent this request for {}: a standing permission is given to the app you are in, so this one is approved once or declined",
                    row.app, row.origin
                )));
            }
            if !is_own(&payment.from, row.user.as_deref().unwrap_or_default()) {
                return Err(Error::new("a standing permission is for payments from your balance: this one is approved once or declined"));
            }
            // The limits are the user's, whatever was asked (within the
            // wallet's own for any permission). Refused limits decide nothing.
            give_payment_permission(&row.app, row.token_id, &payment.to, &each, &total, days)
                .await?;
            let given = given_limits(row.token_id, &each, &total, days).await?;
            return decided(
                Asked {
                    given: Some(given),
                    ..row
                },
                true,
            )
            .await;
        }
        if row.what != api::what::PERMISSION {
            return Err(Error::new("that request is not for a standing permission"));
        }
        // The limits are the USER's, whatever was asked: what the app named
        // is a proposal the view shows, and the user may give less or more
        // (the owner's flow: "the user's choice on the wallet's screen
        // whatever the asker asked for"). Nothing but the id is believed.
        // (The wallet's own limits for any permission are checked here.)
        give_permission(&row.app, row.token_id, &each, &total, days).await?;
        let given = given_limits(row.token_id, &each, &total, days).await?;
        decided(
            Asked {
                given: Some(given),
                ..row
            },
            true,
        )
        .await
    }

    async fn payment_permissions(&self, page: Page) -> Result<Connection<api::StandingPermission>> {
        own_view_only()?;
        let rows = Table::<StandingTo>::new().range(page).await?;
        let user = host::user();
        let tokens = tokens_of(rows.nodes().map(|row| row.token_id)).await?;
        let now = now_seconds();
        Ok(rows.map(|row| {
            let info = tokens
                .get(&row.token_id)
                .cloned()
                .unwrap_or_else(|| api::TokenInfo {
                    id: row.token_id,
                    ..api::TokenInfo::default()
                });
            let mut shown = match psio::from_pssz::<Permission>(&row.permission) {
                Ok(permission) => standing_permission(&permission, &info, now),
                // One that cannot be read allows nothing; it is listed so
                // that it can be taken back.
                Err(_) => api::StandingPermission {
                    app: row.app,
                    token_id: row.token_id,
                    token: info.label.clone(),
                    ..Default::default()
                },
            };
            shown.to = Some(place_address(&row.place, &user));
            shown
        }))
    }

    async fn revoke_payment(&self, app: String, token: u32, to: api::Address) -> Result<()> {
        own_view_only()?;
        Table::<StandingTo>::new()
            .erase(&(app.clone(), token, place_of(&to)?.key()))
            .await?;
        state::permission_changed(&app, token);
        Ok(())
    }

    async fn request_payment(
        &self,
        tx: u64,
        token: u32,
        amount: String,
        from: api::Address,
        to: api::Address,
        memo_text: String,
        standing: Option<api::Limits>,
        back: String,
    ) -> Result<bool> {
        // Who asks: the plugin that sent this, for its own app's page
        // (the app whose view started the chain is that same app), by the
        // broker's stamps. Nothing of it is an argument.
        let sender = calling_app()?;
        signed_in()?;
        let (asker, user, now) = (host::origin(), host::user(), now_seconds());
        let (mut asked, memo, info) = payment_asked(
            &sender,
            &user,
            token,
            &amount,
            &from,
            &to,
            &memo_text,
            standing.is_some(),
        )
        .await?;
        let (units, from, to) = (asked.units, asked.from.clone(), asked.to.clone());
        back_on_the_askers_origin(&back, &asker)?;
        if let Some(limits) = &standing {
            // Only the app the user is in asks for one, and never for
            // limits that could not be given.
            if asker != sender {
                return Err(crate::errors::ErrorType::NotAsShown.into());
            }
            let (each, total) = (
                typed_units(&limits.each, info.precision)?,
                typed_units(&limits.total, info.precision)?,
            );
            Permission::new(&sender, token, each, total, limits.days, now)
                .map_err(|why| refusal(why, info.precision))?;
        }
        asked.standing = standing;
        asked.back = back;
        let pay = transfer_asked(token, &asked, memo)?;

        // 1. This very request, decided since it was asked: an approval
        //    covers exactly what was recorded, once.
        let table = Table::<Asked>::new();
        let rows = table
            .range(Page::first(psibase_client_plugin::page::MAX_PAGE))
            .await?;
        let (mut waiting_id, mut waiting) = (None, 0);
        for row in rows
            .nodes()
            .filter(|row| row.app == sender && row.user.as_deref() == Some(user.as_str()))
        {
            let Some(recorded) = row
                .payment
                .as_ref()
                .filter(|_| row.what == api::what::PAYMENT)
            else {
                // (A set of this app's that waits is one of its waiting
                // requests: `request_payments`.)
                if row.what == api::what::PAYMENTS
                    && row.status == api::decision::WAITING
                    && !past(row, now)
                {
                    waiting += 1;
                }
                continue;
            };
            let live = !past(row, now)
                && matches!(
                    row.status.as_str(),
                    api::decision::WAITING | api::decision::ALLOWED | api::decision::DECLINED
                );
            if !live {
                // Run out, or withdrawn: it leaves the table.
                table.erase(&row.id).await?;
                state::decisions_changed();
                continue;
            }
            // (Where to return is not part of what is paid.)
            let same = row.origin == asker
                && row.token_id == token
                && PaymentAsked {
                    back: String::new(),
                    ..recorded.clone()
                } == PaymentAsked {
                    back: String::new(),
                    ..asked.clone()
                };
            match (same, row.status.as_str()) {
                (true, api::decision::ALLOWED) => {
                    // Used up BEFORE the action is added, and only by the
                    // one retry that finds it as it was.
                    if table.erase_if(&row.id, row).await? {
                        state::decisions_changed();
                        // THE WALLET'S WORD (gofractally/psibase#2463): the user approved exactly this, on the
                        // wallet's own page, and that approval is now used up. The host signs on it, unasked.
                        add_allowed(&host::join_transaction(tx), pay, host::Allowed::Once).await?;
                        return Ok(true);
                    }
                }
                (true, api::decision::DECLINED) => {
                    // No, for this request only: heard once.
                    table.erase(&row.id).await?;
                    state::decisions_changed();
                    return Ok(false);
                }
                (true, _) => waiting_id = Some(row.id.clone()),
                (false, api::decision::WAITING) => waiting += 1,
                _ => {}
            }
        }

        // 2. A standing permission for this app, token and destination,
        //    from the user's balance, while the user is in that app.
        if asker == sender && is_own(&from, &user) {
            if let Some((mut permission, kept)) = kept_permission(&sender, token, &to).await? {
                if permission.check(units, now).is_ok() {
                    // Counted before it is added, and for good (`pay`).
                    permission.record(units, &memo_text, now);
                    let counted = match &kept {
                        Kept::Own(before) => {
                            Table::<StandingRow>::new()
                                .put_if(&standing_row(&permission), Some(before))
                                .await?
                        }
                        Kept::To(before) => {
                            let next = StandingTo {
                                permission: psio::to_pssz(&permission),
                                ..before.clone()
                            };
                            Table::<StandingTo>::new()
                                .put_if(&next, Some(before))
                                .await?
                        }
                    };
                    if !counted {
                        return Err(Error::new("another payment was being counted: ask again"));
                    }
                    state::permission_changed(&sender, token);
                    if let Some(id) = waiting_id {
                        table.erase(&id).await?;
                        state::decisions_changed();
                    }
                    // THE WALLET'S WORD: a standing permission of the user's covers this, and it is counted.
                    // (A host that keeps a record of standing permissions signs only while its record stands.)
                    add_allowed(&host::join_transaction(tx), pay, host::Allowed::Standing).await?;
                    return Ok(true);
                }
            }
        }

        // 3. The user decides, in the wallet's own view.
        let about = format!("to move {} {}", asked.amount, info.label.clone());
        if let Some(id) = waiting_id {
            return Err(shown_to_the_user(&id, &sender, &about).await);
        }
        if waiting >= api::MAX_WAITING {
            return Err(Error::new(format!(
                "{sender} has {} requests waiting for {user} in the wallet already: no more are taken until those are decided or run out",
                api::MAX_WAITING
            )));
        }
        let request = Asked {
            id: new_id()?,
            app: sender.clone(),
            origin: asker,
            what: api::what::PAYMENT.to_string(),
            status: api::decision::WAITING.to_string(),
            token_id: token,
            asked_at: now,
            user: Some(user),
            decide_by: Some(now + api::PAYMENT_WITHIN),
            payment: Some(asked),
            ..Asked::default()
        };
        table.put(&request).await?;
        state::decisions_changed();
        Err(shown_to_the_user(&request.id, &sender, &about).await)
    }

    async fn request_payments(
        &self,
        tx: u64,
        payments: Vec<api::Payment>,
        back: String,
    ) -> Result<bool> {
        // Who asks: as `request_payment`, by the broker's stamps.
        let sender = calling_app()?;
        signed_in()?;
        let (asker, user, now) = (host::origin(), host::user(), now_seconds());
        if !(2..=api::MAX_TOGETHER).contains(&payments.len()) {
            return Err(Error::new(format!(
                "one question carries 2 to {} transfers (one transfer is asked with request_payment): {} were given",
                api::MAX_TOGETHER,
                payments.len()
            )));
        }
        // Each transfer under the rules of one payment; what is recorded,
        // the wallet's own action for it, and its words.
        let (mut asked, mut actions, mut words) = (Vec::new(), Vec::new(), Vec::new());
        for one in &payments {
            let (payment, memo, info) = payment_asked(
                &sender,
                &user,
                one.token,
                &one.amount,
                &one.from,
                &one.to,
                &one.memo,
                false,
            )
            .await?;
            words.push(format!("{} {}", payment.amount, info.label));
            actions.push(transfer_asked(one.token, &payment, memo)?);
            asked.push(PaymentOf {
                token_id: one.token,
                payment,
            });
        }
        back_on_the_askers_origin(&back, &asker)?;

        // 1. This very set, decided since it was asked: an approval covers
        //    exactly the transfers recorded, in their order, once.
        let table = Table::<Asked>::new();
        let rows = table
            .range(Page::first(psibase_client_plugin::page::MAX_PAGE))
            .await?;
        let (mut waiting_id, mut waiting) = (None, 0);
        for row in rows
            .nodes()
            .filter(|row| row.app == sender && row.user.as_deref() == Some(user.as_str()))
        {
            let Some(recorded) = &row.payments else {
                // (Any other request of this app's that waits counts
                // toward the most that wait.)
                if row.status == api::decision::WAITING && !past(row, now) {
                    waiting += 1;
                }
                continue;
            };
            let live = !past(row, now)
                && matches!(
                    row.status.as_str(),
                    api::decision::WAITING | api::decision::ALLOWED | api::decision::DECLINED
                );
            if !live {
                // Run out, or withdrawn: it leaves the table.
                table.erase(&row.id).await?;
                state::decisions_changed();
                continue;
            }
            // (The asker is the sender, for every caller of this class.)
            let same = *recorded == asked;
            match (same, row.status.as_str()) {
                (true, api::decision::ALLOWED) => {
                    // Used up BEFORE any action is added, and only by the
                    // one retry that finds it as it was.
                    if table.erase_if(&row.id, row).await? {
                        state::decisions_changed();
                        // THE WALLET'S WORD (gofractally/psibase#2463), for each transfer: the user approved
                        // exactly this set, on the wallet's own page, and that approval is now used up.
                        let tx = host::join_transaction(tx);
                        for pay in actions {
                            add_allowed(&tx, pay, host::Allowed::Once).await?;
                        }
                        return Ok(true);
                    }
                }
                (true, api::decision::DECLINED) => {
                    // No, for this request only: heard once.
                    table.erase(&row.id).await?;
                    state::decisions_changed();
                    return Ok(false);
                }
                (true, _) => waiting_id = Some(row.id.clone()),
                (false, api::decision::WAITING) => waiting += 1,
                _ => {}
            }
        }

        // 2. The user decides, in the wallet's own view: one question.
        let about = format!("to move {}", api::listed(&words));
        if let Some(id) = waiting_id {
            return Err(shown_to_the_user(&id, &sender, &about).await);
        }
        if waiting >= api::MAX_WAITING {
            return Err(Error::new(format!(
                "{sender} has {} requests waiting for {user} in the wallet already: no more are taken until those are decided or run out",
                api::MAX_WAITING
            )));
        }
        let request = Asked {
            id: new_id()?,
            app: sender.clone(),
            origin: asker,
            what: api::what::PAYMENTS.to_string(),
            status: api::decision::WAITING.to_string(),
            asked_at: now,
            user: Some(user),
            decide_by: Some(now + api::PAYMENT_WITHIN),
            back: Some(back),
            payments: Some(asked),
            ..Asked::default()
        };
        table.put(&request).await?;
        state::decisions_changed();
        Err(shown_to_the_user(&request.id, &sender, &about).await)
    }

    async fn cancel_request(&self, id: String) -> Result<()> {
        use api::decide_failure as kind;
        let app = calling_app()?;
        signed_in()?;
        let row = match Table::<Asked>::new().get(&id).await? {
            Some(row) if row.app == app && asked_of_me(&row, &host::user()) => current(row).await?,
            // Another app's, another account's, or nothing: one answer,
            // which says nothing of what is there.
            _ => {
                return Err(Error::of(
                    kind::NOT_THE_ASKER,
                    "only the app that asked withdraws a request, and this is not one of yours",
                ))
            }
        };
        match row.status.as_str() {
            api::decision::WAITING => {}
            api::decision::EXPIRED => {
                return Err(Error::of(
                    kind::EXPIRED,
                    "that request was not decided in time",
                ))
            }
            _ => {
                return Err(Error::of(
                    kind::DECIDED,
                    "that request is not waiting any more",
                ))
            }
        }
        let mut row = row;
        row.status = api::decision::OVERTAKEN.to_string();
        Table::<Asked>::new().put(&row).await?;
        state::decisions_changed();
        Ok(())
    }

    async fn readers(&self, page: Page) -> Result<Connection<api::BalanceReader>> {
        own_view_only()?;
        // This user's only: the device may keep other accounts' rows.
        let user = host::user();
        let mut rows = Table::<Reader>::new().range(page).await?;
        rows.edges
            .retain(|edge| api::same_account(&edge.node.user, &user));
        // In the order a person reads them: by the apps' SPELLINGS, not
        // by their numbers (the table's key). A page within itself, as
        // `waiting_in_order`.
        kept::learn_of_held(rows.nodes().map(|row| row.app.as_str())).await?;
        rows.edges
            .sort_by_cached_key(|edge| kept::written_held(&edge.node.app));
        Ok(rows.map(|row| api::BalanceReader {
            app: row.app,
            allowed: row.allowed,
        }))
    }

    async fn forget_reader(&self, app: String) -> Result<()> {
        own_view_only()?;
        Table::<Reader>::new().erase(&reader_key(&app)).await?;
        state::decisions_changed();
        Ok(())
    }

    async fn to_units(&self, token: u32, amount: String) -> Result<u64> {
        typed_units(&amount, known_token(token).await?.precision)
    }

    async fn to_decimal(&self, token: u32, units: u64) -> Result<String> {
        Ok(tokens_core::decimal::format(
            units,
            known_token(token).await?.precision,
        ))
    }

    async fn refuel(
        &self,
        tx: u64,
        token: u32,
        at_most_units: String,
        memo_text: String,
    ) -> Result<String> {
        let app = calling_app()?;
        if app != logic::RESOURCE_APP {
            return Err(Error::new(
                "fuel is refilled by the network's resource app only",
            ));
        }
        let me = signed_in()?;
        let at_most: u64 = at_most_units
            .trim()
            .parse()
            .map_err(|_| Error::new("an amount in the smallest unit is digits"))?;
        let info = known_token(token).await?;
        // What the user has of it: from the tables if the token is there,
        // otherwise its one record, by its key.
        state::ready().await?;
        let have = match Table::<Balance>::new().get(&token).await? {
            Some(balance) => logic::parse_amount(&balance.amount, info.precision)?,
            None => match logic::user_balance_from_json(
                &host::query(logic::balance_query(&host::user(), token)?).await?,
            )? {
                Some(line) => logic::parse_amount(&line.balance, info.precision)?,
                None => 0,
            },
        };
        let units = at_most.min(have);
        if units == 0 {
            return Ok("0".to_string());
        }
        // The billing service's escrow for the user, of its own fuel kind.
        let to = Address {
            trustee: logic::account(&app)?,
            beneficiary: me,
            kind: Kind(logic::FUEL_KIND),
            tag: Tag::NONE,
        };
        let action = Service::pack().transfer(
            token,
            Address::own(me),
            to,
            Quantity::new(units),
            memo(&memo_text)?,
            vec![],
            TransferFlags::NONE,
            Terms::NONE,
        );
        add(&host::join_transaction(tx), action).await?;
        Ok(units.to_string())
    }

    async fn first_fuel(&self, token: u32) -> Result<String> {
        // The asking app's own data: the address read is the one THE
        // SENDER holds for the signed-in account (the query names the
        // sender as its trustee, and a row of any other address is not
        // told), so whichever page began the chain of calls does not
        // matter. Fuel is one app's: the resource app's.
        let app = own_data_app()?;
        if app != logic::RESOURCE_APP {
            return Err(Error::new(
                "an account's first fuel is told to the network's resource app only",
            ));
        }
        signed_in()?;
        let user = host::user();
        let answer = host::query(logic::first_fuel_query(&user, token)?).await?;
        Ok(logic::first_fuel_from_json(&answer, &app, &user, token)?
            .map_or(String::new(), |units| units.to_string()))
    }

    async fn held_by_app(&self, token: u32, page: Page) -> Result<Connection<api::Held>> {
        // WHOSE rows: the sender's, by the broker's stamp. There is no
        // argument for it.
        let app = own_data_app()?;
        signed_in()?;
        let (user, me) = (host::user(), state::me()?);
        let (size, forward) = page.size()?;
        if !forward || page.before.is_some() {
            return Err(Error::new(
                "what an app holds is read forward: `first` and `after`",
            ));
        }
        // The service's list of what is held for the user, within one
        // token and ONE TRUSTEE, the asking app: read by that key, it has
        // no row of anybody else's.
        let after = page.after.clone().unwrap_or_default();
        let query = logic::mine_within_query(&user, token, &app, size.max(1) as u32, &after)?;
        let (answer, stamp) = read_stamped(query).await?;
        let (view, written) = logic::list_page_from_json(&answer, me)?;
        let block = stamp.map_or(written, |stamp| stamp.number);
        let end = logic::held_through(&view, List::Mine);
        let wallet = logic::wallet(&view, &logic::Memos::new());
        let tokens = infos(&wallet);
        Ok(node_page(
            wallet
                .held_for_me
                .iter()
                .map(state::held_of)
                // Held to the rule whatever the answer holds: the asking
                // app is the trustee, of the token it named.
                .filter(|h| api::same_account(&h.custodian, &app) && h.token_id == token)
                .map(|h| held(h, &tokens)),
            end.is_some(),
            end.unwrap_or_default(),
            block,
        ))
    }

    async fn transfers_with_app(
        &self,
        token: u32,
        page: Page,
    ) -> Result<Connection<api::AppTransfer>> {
        transfers_with(token, page, 0).await?.whole()
    }

    async fn accept_into(&self, tx: u64, token: u32, back: String) -> Result<String> {
        // Who asks is the broker's word, as for a payment. The acceptance
        // is the signed-in account's own: there is no argument for whose.
        let sender = calling_app()?;
        signed_in()?;
        let (asker, user, now) = (host::origin(), host::user(), now_seconds());
        let info = known_token(token).await?;
        back_on_the_askers_origin(&back, &asker)?;
        // WHAT THE CHAIN SAYS, read by the wallet itself: held already,
        // nothing is added and nobody is asked; rejected, it is the
        // user's to undo in the wallet and no app's to ask about.
        match acceptance_of(token).await?.answer() {
            logic::Accepted::Accepted => return Ok(api::accepting::HELD.to_string()),
            logic::Accepted::Rejected => {
                return Err(Error::new(format!("you have rejected {}: nothing asks you to hold it again. You can accept it yourself in your wallet.", info.label.clone())))
            }
            logic::Accepted::None => {}
        }
        // This very request, decided since it was asked: used once.
        let table = Table::<Asked>::new();
        let rows = table
            .range(Page::first(psibase_client_plugin::page::MAX_PAGE))
            .await?;
        let (mut waiting_id, mut waiting) = (None, 0);
        for row in rows
            .nodes()
            .filter(|row| row.app == sender && row.user.as_deref() == Some(user.as_str()))
        {
            if row.what != api::what::ACCEPT {
                if row.status == api::decision::WAITING && !past(row, now) {
                    waiting += 1;
                }
                continue;
            }
            let live = !past(row, now)
                && matches!(
                    row.status.as_str(),
                    api::decision::WAITING | api::decision::ALLOWED | api::decision::DECLINED
                );
            if !live {
                table.erase(&row.id).await?;
                state::decisions_changed();
                continue;
            }
            let same = row.origin == asker && row.token_id == token;
            match (same, row.status.as_str()) {
                (true, api::decision::ALLOWED) => {
                    if table.erase_if(&row.id, row).await? {
                        state::decisions_changed();
                        // THE WALLET'S WORD: the user approved exactly this on the wallet's own page.
                        add_allowed(
                            &host::join_transaction(tx),
                            Service::pack().accept(token),
                            host::Allowed::Once,
                        )
                        .await?;
                        return Ok(api::accepting::ADDED.to_string());
                    }
                }
                (true, api::decision::DECLINED) => {
                    table.erase(&row.id).await?;
                    state::decisions_changed();
                    return Ok(api::accepting::DECLINED.to_string());
                }
                (true, _) => waiting_id = Some(row.id.clone()),
                (false, api::decision::WAITING) => waiting += 1,
                _ => {}
            }
        }
        let about = format!("to have you hold {}", info.label.clone());
        if let Some(id) = waiting_id {
            return Err(shown_to_the_user(&id, &sender, &about).await);
        }
        if waiting >= api::MAX_WAITING {
            return Err(Error::new(format!(
                "{sender} has {} requests waiting for {user} in the wallet already: no more are taken until those are decided or run out",
                api::MAX_WAITING
            )));
        }
        let request = Asked {
            id: new_id()?,
            app: sender.clone(),
            origin: asker,
            what: api::what::ACCEPT.to_string(),
            status: api::decision::WAITING.to_string(),
            token_id: token,
            asked_at: now,
            user: Some(user),
            decide_by: Some(now + api::PAYMENT_WITHIN),
            back: Some(back),
            ..Asked::default()
        };
        table.put(&request).await?;
        state::decisions_changed();
        Err(shown_to_the_user(&request.id, &sender, &about).await)
    }

    // ---- the person's own list: on this device (`own_list`) ----

    async fn name_token(&self, token: u32, name: String) -> Result<()> {
        own_view_only()?;
        signed_in()?;
        // (A name is given to a token there is; one is taken away from
        // any number, so that a name of a token that is gone can go.)
        if !name.trim().is_empty() {
            known_token(token).await?;
        }
        crate::own_list::name_token(token, name).await
    }

    async fn move_token(&self, token: u32, beside: u32, after: bool) -> Result<()> {
        own_view_only()?;
        signed_in()?;
        crate::own_list::move_token(token, beside, after).await
    }

    async fn move_issuer(&self, issuer: String, down: bool) -> Result<()> {
        own_view_only()?;
        signed_in()?;
        crate::own_list::move_issuer(issuer, down).await
    }

    async fn group_by_issuer(&self, on: bool) -> Result<()> {
        own_view_only()?;
        signed_in()?;
        crate::own_list::group_by_issuer(on).await
    }

    async fn fold_issuer(&self, issuer: String, folded: bool) -> Result<()> {
        own_view_only()?;
        signed_in()?;
        crate::own_list::fold_issuer(issuer, folded).await
    }
}

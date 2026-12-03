//! The methods of the interface: reads answered from the tables (or, for
//! what is not kept, from the node), and commands, each one transaction.

use crate::api::{self, ApiHandler, Receipt};
use crate::logic;
use crate::logic::List;
use crate::pages::At;
use crate::standing::{Permission, Refusal};
use crate::state::{self, Asked, Balance, HeldRow, Owned, Reader, RequestRow, StandingRow, SubName, Token, Waiting};
use psibase_client_plugin::{envelope, Remote};
use std::future::Future;
use psibase::services::token_types::Quantity;
use psibase::{AccountNumber, Memo, ServiceWrapper};
use psibase_client_plugin::page::page_of;
use psibase_client_plugin::{host, Connection, Error, Page, Result, Table};
use std::collections::BTreeMap;
use tokens2::{Address, Wrapper as Service};
use tokens2_core::kind;

pub struct Tokens2;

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
/// follow (a page of the user's records none of which keeps an escrow),
/// and whoever shows it asks again. Never a loop of queries here: that
/// would be a read of a whole list in one call.
async fn beyond(lists: &[List], mut at: At, size: usize) -> Result<(logic::WalletData, bool, String, u32)> {
    let (user, me) = (host::user(), state::me()?);
    let nothing = || Ok((logic::WalletData::default(), false, String::new(), state::block()));
    let list = loop {
        let Some(&list) = lists.get(at.list) else { return nothing() };
        if !at.cursor.is_empty() {
            break list;
        }
        match state::held_through(list) {
            Some(cursor) => {
                at.cursor = cursor;
                break list;
            }
            // Held whole: the next list, and nothing is asked.
            None => at = At { list: at.list + 1, cursor: String::new() },
        }
    };
    // Read with the block the answer is of: the reply's own stamp (not the
    // field the service writes into its answer, which is used only where
    // the client gives no stamp).
    let query = logic::list_page_query(&user, list, size as u32, &at.cursor)?;
    let (answer, stamp) = match host::read(query.clone()).await {
        Ok(read) => (String::from_utf8(read.body).map_err(|_| Error::new("the wallet's answer is not text"))?, read.block),
        Err(_) => (host::query(query).await?, None),
    };
    let (page, written) = logic::list_page_from_json(&answer, me)?;
    let block = stamp.map_or(written, |stamp| stamp.number);
    let (more, next) = match logic::held_through(&page, list) {
        Some(cursor) => (true, At { list: at.list, cursor }),
        // This list is at its end: more only if a later one goes on.
        None => (
            lists[at.list + 1..].iter().any(|later| state::held_through(*later).is_some()),
            At { list: at.list + 1, cursor: String::new() },
        ),
    };
    Ok((logic::wallet(&page), more, next.text(), block))
}

/// A page read from the node as a connection. Every row's cursor is the
/// page's end: after any of them comes the page after this one.
fn node_page<T>(nodes: impl Iterator<Item = T>, more: bool, end: String, block: u32) -> Connection<T> {
    Connection {
        edges: nodes.map(|node| psibase_client_plugin::page::Edge { node, cursor: end.clone() }).collect(),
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
        return Err(Error::new("past the first rows a list is read forward: `first` and `after`"));
    }
    let Some(at) = page.after.as_deref().and_then(At::parse) else { return Ok(None) };
    let (size, forward) = page.size()?;
    if !forward {
        return Err(Error::new("past the first rows a list is read forward: `first` and `after`"));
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
    wallet.tokens.iter().map(|t| (t.id, state::token_info(t))).collect()
}

fn pending_transfer(w: Waiting, tokens: &BTreeMap<u32, api::TokenInfo>, user: &str) -> api::PendingTransfer {
    api::PendingTransfer {
        token: label(tokens, w.token_id),
        token_id: w.token_id,
        incoming: w.debitor == user,
        creditor: w.creditor,
        debitor: w.debitor,
        amount: w.amount,
        memo: w.memo,
        tag: w.tag,
    }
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
    }
}

/// A token's details: from the tables if the wallet mentions it, otherwise
/// asked of the node (and not kept).
async fn token(id: u32) -> Result<Option<api::TokenInfo>> {
    if let Some(row) = Table::<Token>::new().get(&id).await? {
        return Ok(Some(row.info));
    }
    let answer = host::query(logic::token_query(id)).await?;
    Ok(logic::token_from_json(&answer)?.map(|(id, info)| state::token_info(&logic::token_details(id, &info))))
}

async fn known_token(id: u32) -> Result<api::TokenInfo> {
    token(id).await?.ok_or_else(|| Error::from(crate::errors::ErrorType::TokenNotFound(id)))
}

fn label(tokens: &BTreeMap<u32, api::TokenInfo>, id: u32) -> String {
    tokens.get(&id).map(|t| t.label()).unwrap_or_else(|| format!("#{id}"))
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

/// A command is its own views' to give: the app whose view started the
/// request must be this one. (Another app's plugin asks through the methods
/// meant for it, which ask the user; none is built yet.)
fn own_view_only() -> Result<()> {
    let (origin, service) = (host::origin(), host::service());
    if origin != service {
        return Err(Error::new(format!("{origin} may not give the wallet's commands")));
    }
    Ok(())
}

fn memo(text: &str) -> Result<Memo> {
    logic::check_memo(text)?;
    Memo::new(text.to_string()).map_err(|_| crate::errors::ErrorType::MemoTooLong.into())
}

/// One command: recorded as a request, submitted as one transaction of one
/// action, and answered when that was applied or has failed.
async fn command(what: String, action: psibase::Action) -> Result<Receipt> {
    let request = state::request_asked(what).await?;
    let mut transaction = host::transaction();
    transaction.add(action.method.to_string(), action.rawData.to_vec());
    let outcome = transaction.submit().await;
    state::request_done(request.clone(), &outcome).await?;
    let applied = outcome?;
    Ok(Receipt { request: request.id, block: applied.block.as_ref().map(|b| b.number), transaction: applied.id })
}

/// One command that other apps' plugins add to: recorded as a request; one
/// transaction that this plugin opens, `build` fills (handing it to the
/// plugins of the other services for their steps) and this plugin submits.
async fn command_across<F, Fut>(what: String, build: F) -> Result<Receipt>
where
    F: FnOnce(host::SharedTransaction) -> Fut,
    Fut: Future<Output = Result<host::SharedTransaction>>,
{
    let request = state::request_asked(what).await?;
    let outcome = async {
        let tx = host::open_transaction().await?;
        build(tx).await?.submit().await
    }
    .await;
    state::request_done(request.clone(), &outcome).await?;
    let applied = outcome?;
    Ok(Receipt { request: request.id, block: applied.block.as_ref().map(|b| b.number), transaction: applied.id })
}

async fn add(tx: &host::SharedTransaction, action: psibase::Action) -> Result<()> {
    tx.add(action.method.to_string(), action.rawData.to_vec()).await
}

fn symbol() -> symbol_client_api::api::Proxy<Remote> {
    symbol_client_api::api::Proxy(Remote::new(symbol_client_api::SERVICE))
}

/// The plugin of another app that is calling, by its app's name. A view
/// (this app's own) and the host are not one.
fn calling_app() -> Result<String> {
    let sender = host::sender();
    if envelope::is_view(&sender) || sender == envelope::HOST || sender == host::service() {
        return Err(Error::new("this is for another app's plugin to ask"));
    }
    Ok(sender)
}

thread_local! {
    /// The number in the id of the last request this instance recorded.
    static LAST_ID: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// (app, token): the user declined that app a standing permission for
    /// that token; until this instance ends it is not asked about again.
    static REFUSED: std::cell::RefCell<std::collections::BTreeSet<(String, u32)>> = Default::default();
}

/// Whether a row of what is held for the user is one of the user's own
/// sub-accounts: held by the user for the user, of the wallet's two types,
/// with a tag.
fn is_sub(row: &HeldRow, me: &str) -> bool {
    row.custodian == me && !row.tag.is_empty() && matches!(row.kind, api::sub_account::KEPT | api::sub_account::PASSING)
}

/// A sub-account's name as it is kept (trimmed, at most 32 characters),
/// and its tag: the first 16 bytes of SHA-256("psibase sub-account" ||
/// the name), as 32 hex digits. Derived, so that the same name is the
/// same sub-account on every device.
pub fn sub_tag(name: &str) -> Result<(String, String)> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 32 || name.chars().any(char::is_control) {
        return Err(Error::new("a sub-account's name is 1 to 32 characters"));
    }
    let mut bytes = b"psibase sub-account".to_vec();
    bytes.extend_from_slice(name.as_bytes());
    let hash = psibase::sha256(&bytes);
    let mut tag = [0u8; 16];
    tag.copy_from_slice(&hash[..16]);
    if tag == [0u8; 16] {
        tag[15] = 1;
    }
    Ok((name.to_string(), tag.iter().map(|b| format!("{b:02x}")).collect()))
}

/// The type of the user's sub-account of `token` with this tag, if it is
/// there: from the tables, else asked of the node BY ITS ADDRESS (the
/// service's `escrow(tokenId, trustee, beneficiary, kind, tag)`: one
/// read by key). The address follows from the name
/// (user.user.<type>.<tag>).
async fn sub_kind(me: AccountNumber, token: u32, tag: &str) -> Result<Option<u8>> {
    state::ready().await?;
    let owner = me.to_string();
    for kind in [api::sub_account::KEPT, api::sub_account::PASSING] {
        let key = (token, owner.clone(), kind, tag.to_string());
        if Table::<HeldRow>::new().get(&key).await?.is_some() {
            return Ok(Some(kind));
        }
    }
    if !state::more_of(List::HeldForMe) {
        // The tables hold all that is held for the user: it is not there.
        return Ok(None);
    }
    // Asked of the service by its address: one read by key for each type.
    logic::tag_value(tag).ok_or_else(|| Error::new("not a tag"))?;
    for kind in [api::sub_account::KEPT, api::sub_account::PASSING] {
        let query = format!(
            r#"query {{ escrow(tokenId: {token}, trustee: "{owner}", beneficiary: "{owner}", kind: {kind}, tag: "{tag}") {{ amount }} }}"#
        );
        let answer: serde_json::Value =
            serde_json::from_str(&host::query(query).await?).map_err(|e| Error::new(format!("the wallet's service: {e}")))?;
        if let Some(error) = answer["errors"].get(0) {
            return Err(Error::new(format!("the wallet's service refused the query: {}", error["message"].as_str().unwrap_or("?"))));
        }
        if !answer["data"]["escrow"].is_null() {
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
    let kind = match sub_kind(me, token, &tag).await? {
        Some(kind) => kind,
        None => match Table::<SubName>::new().get(&tag).await? {
            Some(named) => named.kind,
            None => return Err(Error::new(format!("you have no sub-account called {name}: make it first"))),
        },
    };
    Ok((name, Address { trustee: me, beneficiary: me, kind, tag }))
}

fn same_request(row: &Asked, request: &Asked) -> bool {
    row.app == request.app
        && row.what == request.what
        && (row.token_id, row.each.as_str(), row.total.as_str(), row.days)
            == (request.token_id, request.each.as_str(), request.total.as_str(), request.days)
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
        let rows = table.range(Page::first(psibase_client_plugin::page::MAX_PAGE)).await?;
        let mut id = None;
        let (user, now) = (host::user(), now_seconds());
        for row in rows.nodes().filter(|row| row.app == request.app && row.what == request.what && asked_of_me(row, &user)) {
            if same_request(row, &request) && row.status == api::decision::WAITING && !past(row, now) {
                id = Some(row.id.clone());
            } else {
                table.erase(&row.id).await?;
            }
        }
        if let Some(id) = id {
            return Ok::<String, Error>(id);
        }
        // An id is never given twice, also not to a request that takes
        // the place of one within the same millisecond: a screen that
        // shows the older one must not decide the newer under its id.
        let mut stamp = psibase_client_plugin::now_ms();
        while table.get(&format!("{}-{stamp}", request.app)).await?.is_some() || LAST_ID.with(|last| last.get() >= stamp) {
            stamp += 1;
        }
        LAST_ID.with(|last| last.set(stamp));
        request.id = format!("{}-{stamp}", request.app);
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
    let id = match recorded {
        Ok(id) => id,
        Err(error) => return error,
    };
    // Shown now, or not (nobody is there; a client that cannot switch
    // views now): the request is on record either way.
    let _ = host::present("request", id.clone()).await;
    let service = host::service();
    Error::needs_user(&service, &id, format!("{} asks {about}: that is yours to decide, in {service}", request.app))
}

fn asking(row: Asked, tokens: &BTreeMap<u32, api::TokenInfo>) -> api::Asking {
    api::Asking {
        token: if row.what == api::what::PERMISSION { label(tokens, row.token_id) } else { String::new() },
        id: row.id,
        app: row.app,
        origin: row.origin,
        what: row.what,
        status: row.status,
        token_id: row.token_id,
        each: row.each,
        total: row.total,
        days: row.days,
        asked_at: row.asked_at,
        asked_of: row.user,
        decide_by: row.decide_by,
        amount: None,
    }
}

/// Whether a request is of the account the wallet is entered as. (A row
/// written before the account was recorded is of whoever's storage it is
/// in.)
fn asked_of_me(row: &Asked, user: &str) -> bool {
    row.user.as_deref().map_or(true, |asked| asked == user)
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

/// The request `id`, for the wallet's own view to decide: of this account,
/// and still waiting. Anything else is a failure of its own kind.
async fn to_decide(id: &str) -> Result<Asked> {
    use api::decide_failure as kind;
    // The decision is the user's, made in the wallet's own view: no other
    // app's plugin, and no other app's view, can give it.
    if host::origin() != host::service() || !envelope::is_view(&host::sender()) {
        return Err(Error::new("a decision is given in the wallet's own view"));
    }
    signed_in()?;
    let Some(row) = Table::<Asked>::new().get(&id.to_string()).await? else {
        return Err(Error::of(kind::DECIDED, "nothing is waiting under this id: it was decided already, or never asked"));
    };
    if !asked_of_me(&row, &host::user()) {
        return Err(Error::of(kind::ANOTHER_ACCOUNT, format!("that was asked of {}", row.user.clone().unwrap_or_default())));
    }
    let row = current(row).await?;
    match row.status.as_str() {
        api::decision::WAITING => Ok(row),
        api::decision::EXPIRED => Err(Error::of(kind::EXPIRED, "that request was not decided in time: the app may ask again")),
        api::decision::OVERTAKEN => Err(Error::of(kind::DECIDED, format!("{} withdrew that request", row.app))),
        _ => Err(Error::of(kind::DECIDED, "that request was decided already")),
    }
}

/// Writes a permission request's decision down (kept until the app that
/// asked has heard it), and has the client go back to where the user was.
async fn decided(mut row: Asked, allow: bool) -> Result<()> {
    row.status = if allow { api::decision::ALLOWED } else { api::decision::DECLINED }.to_string();
    Table::<Asked>::new().put(&row).await?;
    state::decisions_changed();
    host::dismiss(row.id).await
}

/// A token as the service has it (with the NFT that carries its ownership).
async fn raw_token(id: u32) -> Result<tokens2_core::view::TokenInfo> {
    let answer = host::query(logic::token_query(id)).await?;
    Ok(logic::token_from_json(&answer)?.ok_or(crate::errors::ErrorType::TokenNotFound(id))?.1)
}

fn now_seconds() -> u64 {
    psibase_client_plugin::now_ms() / 1000
}

fn refusal(why: Refusal, precision: u8) -> Error {
    use crate::errors::ErrorType;
    let text = |amount| tokens2_core::decimal::format(amount, precision);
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
    StandingRow { app: permission.app.clone(), token_id: permission.token_id, permission: psio::to_pssz(permission) }
}

fn standing_permission(permission: &Permission, info: &api::TokenInfo, now: u64) -> api::StandingPermission {
    let text = |amount| tokens2_core::decimal::format(amount, info.precision);
    api::StandingPermission {
        app: permission.app.clone(),
        token_id: permission.token_id,
        token: info.label(),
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
            .map(|paid| api::StandingPayment { at: paid.at, amount: text(paid.amount), memo: paid.memo.clone() })
            .collect(),
    }
}

/// Gives (or changes) a permission. What the app has taken stays counted.
async fn give_permission(app: &str, token: u32, each: &str, total: &str, days: u32) -> Result<()> {
    use crate::errors::ErrorType;
    // The name as the chain writes it, which is how the app is known when
    // its plugin calls.
    let app = logic::account(app)?.to_string();
    if app == host::service() {
        return Err(ErrorType::StandingForSelf.into());
    }
    let info = known_token(token).await?;
    let each = logic::parse_amount(each, info.precision)?;
    let total = logic::parse_amount(total, info.precision)?;
    let now = now_seconds();
    let permission = match permission_of(&app, token).await? {
        Some(had) => had.with_limits(each, total, days, now),
        None => {
            if Table::<StandingRow>::new().range(Page::first(100)).await?.edges.len() >= crate::standing::MAX_PERMISSIONS {
                return Err(ErrorType::TooManyStanding.into());
            }
            Permission::new(&app, token, each, total, days, now)
        }
    }
    .map_err(|why| refusal(why, info.precision))?;
    let table = Table::<StandingRow>::new();
    let key = (app.clone(), token);
    // What is there now, as it is: put back if the host refuses.
    let before = table.get(&key).await?;
    let written = standing_row(&permission);
    table.put(&written).await?;
    state::permission_changed(&app, token);
    // The host is told that the user gave `app` a standing permission
    // here, in the wallet's own view: a host that signs under one without
    // asking does so only while it has that on record. Only when this is
    // on a request the wallet's own view started; a host that keeps no
    // such record answers ok.
    // (A name no app can have is not told: no plugin could ever use it.)
    if host::origin() == host::service() && envelope::valid_app(&app) {
        if let Err(refused) = host::vouch(app.clone()).await {
            // The host does not have it: the table goes back to what it
            // was (the row as before, or none), so that what the wallet
            // lists is always what can pay. Only if the row is still what
            // was just written: a payment counted meanwhile is not undone.
            match &before {
                Some(row) => table.put_if(row, Some(&written)).await?,
                None => table.erase_if(&key, &written).await?,
            };
            state::permission_changed(&app, token);
            return Err(refused);
        }
    }
    Ok(())
}

/// After a permission of `app` was removed: if none remains for that app,
/// of any token, the host forgets its record of having seen one given
/// ([`host::unvouch`]). Said again when nothing was there to remove: it
/// changes nothing, and mends a record that an earlier failure left.
async fn unvouch_if_none_remains(app: &str) -> Result<()> {
    // What could never have been vouched for is not unvouched: the
    // wallet's own name, and a name no app can have.
    if app == host::service() || !envelope::valid_app(app) {
        return Ok(());
    }
    // One keyed read, no walk: the table's key is (app, token), a key is
    // its members' keys one after the other, and a text's key ends where
    // no longer text's goes on (psio's `00 00`). So the key of the app
    // ALONE sorts after every smaller app's rows and before every row of
    // this app: the first row after it is this app's, if it has one.
    let after = psibase_client_plugin::page::cursor_of(&psio::to_key(&app.to_string()));
    let next = Table::<StandingRow>::new().range(Page::after(1, after)).await?;
    if next.nodes().any(|row| row.app == app) {
        return Ok(());
    }
    // The row is gone and the views were told; only the host's note is
    // left. A failure here has a kind of its own: the removal stands, and
    // the same command again tells the host again.
    host::unvouch(app).await.map_err(|error| {
        Error::of(
            psibase_client_plugin::kind::UNVOUCH_FAILED,
            format!("{app}'s permission is taken back here, but the host could not be told to forget it ({}): take it back again", error.text()),
        )
    })
}

/// The transfer `tag` that `creditor` sent to `debitor` and that waits.
async fn waiting_transfer(token: u32, creditor: &str, debitor: &str, tag: &str) -> Result<(Address, Waiting)> {
    let tag = logic::pending_tag(tag)?;
    let (creditor, debitor) = (logic::account(creditor)?, logic::account(debitor)?);
    let key = (token, creditor.to_string(), debitor.to_string(), tag.clone());
    let row = Table::<Waiting>::new()
        .get(&key)
        .await?
        .ok_or_else(|| Error::new("no such transfer is waiting (it may have been accepted or taken back)"))?;
    Ok((Address { trustee: creditor, beneficiary: debitor, kind: kind::PENDING, tag }, row))
}

/// Moves all of a waiting transfer to `to`'s balance.
async fn settle(what: &str, token: u32, creditor: &str, debitor: &str, tag: &str, to: AccountNumber) -> Result<Receipt> {
    own_view_only()?;
    signed_in()?;
    state::ready().await?;
    let info = known_token(token).await?;
    let (from, row) = waiting_transfer(token, creditor, debitor, tag).await?;
    let amount = logic::parse_nonzero(&row.amount, info.precision)?;
    let action = Service::pack().transfer(token, from, Address::own(to), Quantity::new(amount), Memo::empty(), vec![], false);
    command(format!("{what} {} {}", row.amount, info.label()), action).await
}

/// The app that asks to read the user's balances, if the user let it.
/// The user decides once per app, in the wallet's own view; the answer is
/// kept on this device, a refusal too, so that an app cannot ask until it
/// wears the user down. (The wallet's own Permissions screen forgets it.)
/// Until the decision: the failure `needs-user`, and the request shown.
async fn readers_app() -> Result<String> {
    let app = calling_app()?;
    signed_in()?;
    let allowed = match Table::<Reader>::new().get(&app).await? {
        Some(reader) => reader.allowed,
        None => {
            let request = Asked { app: app.clone(), what: api::what::BALANCES.to_string(), ..Asked::default() };
            return Err(to_the_user(request, "whether it may see your balances").await);
        }
    };
    if !allowed {
        return Err(Error::of(psibase_client_plugin::kind::DECLINED, format!("you did not let {app} see your balances")));
    }
    Ok(app)
}

impl ApiHandler for Tokens2 {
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
        // page and this app's view, without a question; nobody else.
        if !card::for_this_caller() {
            return Err(Error::new("a card is for the landing page; another app asks for balances with balances_of_user"));
        }
        let mut card = Card { title: "Wallet".to_string(), ..Card::default() };
        if host::user().is_empty() {
            card.lines.push("Sign in to see what you hold".to_string());
            return Ok(card);
        }
        state::ready().await?;
        let rows = Table::<Balance>::new().range(Page::first(2)).await?;
        let tokens = tokens_of(rows.nodes().map(|b| b.token_id)).await?;
        for balance in rows.nodes() {
            card.lines.push(format!("{} {}", balance.amount, label(&tokens, balance.token_id)));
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
                .unwrap_or_else(|| api::TokenInfo { id: balance.token_id, ..api::TokenInfo::default() });
            state::balance_line(balance, info)
        };
        if let Some((at, size)) = at_node(&page)? {
            let (wallet, more, end, block) = beyond(&[List::Holdings], at, size).await?;
            let tokens = infos(&wallet);
            return Ok(node_page(wallet.balances.iter().map(|l| line(&state::balance_of(l), &tokens)), more, end, block));
        }
        let rows = Table::<Balance>::new().range(page.clone()).await?;
        let tokens = tokens_of(rows.nodes().map(|b| b.token_id)).await?;
        let rows = rows.map(|balance| line(&balance, &tokens)).at_block(block);
        Ok(goes_on(rows, &page, state::more_of(List::Holdings), At { list: 0, cursor: String::new() }.text()))
    }

    async fn waiting(&self, page: Page) -> Result<Connection<api::PendingTransfer>> {
        state::ready().await?;
        let (block, user) = (state::block(), host::user());
        const LISTS: [List; 2] = [List::WaitingForMe, List::WaitingFromMe];
        if let Some((at, size)) = at_node(&page)? {
            let (wallet, more, end, block) = beyond(&LISTS, at, size).await?;
            let tokens = infos(&wallet);
            return Ok(node_page(wallet.pending.iter().map(|l| pending_transfer(state::waiting_of(l), &tokens, &user)), more, end, block));
        }
        let rows = Table::<Waiting>::new().range(page.clone()).await?;
        let tokens = tokens_of(rows.nodes().map(|w| w.token_id)).await?;
        let rows = rows.map(|w| pending_transfer(w, &tokens, &user)).at_block(block);
        Ok(goes_on(rows, &page, state::more_of(List::WaitingForMe), At { list: 0, cursor: String::new() }.text()))
    }

    async fn held_for_me(&self, page: Page) -> Result<Connection<api::Held>> {
        state::ready().await?;
        let block = state::block();
        // Held for the user are the escrows with rows of their own and
        // those kept in the records of what the user holds.
        const LISTS: [List; 2] = [List::HeldForMe, List::Holdings];
        if let Some((at, size)) = at_node(&page)? {
            let (wallet, more, end, block) = beyond(&LISTS, at, size).await?;
            let tokens = infos(&wallet);
            return Ok(node_page(wallet.held_for_me.iter().map(|l| held(state::held_of(l), &tokens)), more, end, block));
        }
        let rows = Table::<HeldRow>::new().range(page.clone()).await?;
        let tokens = tokens_of(rows.nodes().map(|h| h.token_id)).await?;
        let rows = rows.map(|h| held(h, &tokens)).at_block(block);
        Ok(goes_on(rows, &page, state::more_of(List::HeldForMe), At { list: 0, cursor: String::new() }.text()))
    }

    async fn token(&self, id: u32) -> Result<Option<api::TokenInfo>> {
        token(id).await
    }

    async fn find_token(&self, name: String) -> Result<Option<api::TokenInfo>> {
        match logic::token_name(&name)? {
            logic::TokenName::Number(id) => token(id).await,
            logic::TokenName::Symbol(symbol) => {
                let answer = host::query(logic::token_by_symbol_query(&symbol)).await?;
                Ok(logic::token_by_symbol_from_json(&answer)?
                    .map(|(id, info)| state::token_info(&logic::token_details(id, &info))))
            }
        }
    }

    async fn owned_tokens(&self, page: Page) -> Result<Connection<api::OwnedToken>> {
        // What an account owns is that account's to see: for the wallet's
        // own views, never for another app's plugin.
        own_view_only()?;
        state::ready().await?;
        state::owned_ready().await?;
        let token = |owned: Owned| api::OwnedToken { token: owned.info, ownership_pending: owned.ownership_pending, nft: owned.nft };
        // Past the table (the first page): from the node, after a token's
        // number, which is this connection's cursor.
        if let Some((at, size)) = at_node(&page)? {
            let (rows, more) = state::owned_page(size, &at.cursor).await?;
            let end = At { list: 0, cursor: rows.last().map(|o| o.token_id.to_string()).unwrap_or(at.cursor) }.text();
            return Ok(node_page(rows.into_iter().map(token), more, end, state::block()));
        }
        let rows = Table::<Owned>::new().range(page.clone()).await?;
        let last = rows.nodes().last().map(|o| o.token_id.to_string());
        let rows = rows.map(token).at_block(state::block());
        Ok(match last {
            Some(last) => goes_on(rows, &page, state::owned_more(), At { list: 0, cursor: last }.text()),
            None => rows,
        })
    }

    async fn history(&self, token: u32, page: Page) -> Result<Connection<api::Activity>> {
        let (size, forward) = page.size()?;
        if !forward {
            return Err(Error::new("history is read from the newest back: `first` and `after`"));
        }
        let user = host::user();
        if user.is_empty() {
            return Ok(Connection::default());
        }
        state::ready().await?;
        let after = page.after.clone().unwrap_or_default();
        let query = logic::history_query(&user, token, size as u32, &after)?;
        // The history is the node's index, read by a query of its own
        // (HTTP), which may be answered from a head a moment behind the
        // one the event socket has already brought the tables to. A page
        // older than the tables would show a wallet whose balance has moved
        // beside a history that has not. So it is read FOR the block the
        // tables are at (`host::read_at`: the client asks again while the
        // node answers below it; no timer here), and the block the page is
        // of is the reply's own stamp, not a field the service writes into
        // its answer by hand.
        let wanted = state::block();
        let (answer, stamp) = match host::read_at(query.clone(), wanted).await {
            Ok(read) => (String::from_utf8(read.body).map_err(|_| Error::new("the wallet's answer is not text"))?, read.block),
            // (A client without that service: the plain read.)
            Err(_) => (host::query(query).await?, None),
        };
        let raw = logic::history_from_json(&answer)?;
        let tokens = tokens_of(raw.token_ids().into_iter()).await?;
        let precisions: BTreeMap<u32, u8> = tokens.iter().map(|(id, t)| (*id, t.precision)).collect();
        let mut data = raw.page(&user, &precisions)?;
        if let Some(stamp) = stamp {
            data.block = stamp.number;
        }
        let edges: Vec<psibase_client_plugin::Edge<api::Activity>> = data
            .items
            .into_iter()
            .map(|line| psibase_client_plugin::Edge {
                cursor: line.cursor,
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
                },
            })
            .collect();
        Ok(Connection {
            page_info: psibase_client_plugin::PageInfo {
                has_next_page: !data.next.is_empty(),
                has_previous_page: !after.is_empty(),
                start_cursor: edges.first().map(|e| e.cursor.clone()).unwrap_or_default(),
                end_cursor: edges.last().map(|e| e.cursor.clone()).unwrap_or_default(),
            },
            edges,
            block: data.block,
        })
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
                .unwrap_or_else(|| api::TokenInfo { id: row.token_id, ..api::TokenInfo::default() });
            match psio::from_pssz::<Permission>(&row.permission) {
                Ok(permission) => standing_permission(&permission, &info, now),
                // One that cannot be read allows nothing; it is listed so
                // that it can be taken back.
                Err(_) => api::StandingPermission { app: row.app, token_id: row.token_id, token: info.label(), ..Default::default() },
            }
        }))
    }

    async fn profile_of(&self, account: String) -> Result<Option<api::Person>> {
        own_view_only()?;
        // Profiles owns this; its plugin decides whether the wallet may
        // read it (and asks the user, once). The failure, if it says no,
        // is the view's to take: it keeps its kind.
        let profile = profiles_client_api::api::Proxy(Remote::new(profiles_client_api::SERVICE)).profile(account).await?;
        Ok(profile.map(|p| api::Person { account: p.account, display_name: p.display_name, avatar: p.avatar }))
    }

    async fn symbols(&self, page: Page) -> Result<Connection<api::HeldSymbol>> {
        own_view_only()?;
        Ok(symbol().free_symbols(page).await?.map(|held| api::HeldSymbol { symbol: held.symbol, offered: held.offered }))
    }

    async fn symbol_price(&self, name: String) -> Result<api::Price> {
        let quote = symbol().quote(name).await?;
        let units: u64 = quote.price.parse().map_err(|_| Error::new("the symbol service gave a price that is not a number"))?;
        let (token, price) = if quote.token_id == 0 {
            (String::new(), String::new())
        } else {
            let info = known_token(quote.token_id).await?;
            (info.label(), tokens2_core::decimal::format(units, info.precision))
        };
        Ok(api::Price {
            symbol: quote.symbol,
            taken: quote.taken,
            for_sale: !quote.taken && quote.on_sale && quote.open,
            token_id: quote.token_id,
            token,
            price,
        })
    }

    async fn requests(&self, page: Page) -> Result<Connection<api::Request>> {
        Ok(Table::<RequestRow>::new().range(page).await?.map(|row| row.request))
    }

    // ---- commands ----

    async fn send(&self, token: u32, to: String, amount: String, memo_text: String, require_ack: bool) -> Result<Receipt> {
        own_view_only()?;
        let me = signed_in()?;
        let (to, memo) = (logic::account(&to)?, memo(&memo_text)?);
        let info = known_token(token).await?;
        let units = logic::parse_nonzero(&amount, info.precision)?;
        let action = Service::pack().transfer(
            token,
            Address::own(me),
            Address::own(to),
            Quantity::new(units),
            memo,
            vec![],
            require_ack,
        );
        command(format!("send {} {} to {to}", amount.trim(), info.label()), action).await
    }

    // Accepting is the receiver moving the waiting transfer into its own
    // balance; declining is the receiver sending it back; cancelling is
    // the sender taking it back. Each moves all of it.
    async fn accept(&self, token: u32, creditor: String, tag: String) -> Result<Receipt> {
        let me = signed_in()?;
        settle("accept", token, &creditor, &me.to_string(), &tag, me).await
    }

    async fn decline(&self, token: u32, creditor: String, tag: String) -> Result<Receipt> {
        let me = signed_in()?;
        let back = logic::account(&creditor)?;
        settle("decline", token, &creditor, &me.to_string(), &tag, back).await
    }

    async fn cancel(&self, token: u32, debitor: String, tag: String) -> Result<Receipt> {
        let me = signed_in()?;
        settle("take back", token, &me.to_string(), &debitor, &tag, me).await
    }

    async fn withdraw(&self, token: u32, custodian: String, kind: u8, tag: String, amount: String) -> Result<Receipt> {
        own_view_only()?;
        let me = signed_in()?;
        // The escrow as the wallet listed it: its tag is part of which
        // escrow it is, and empty names the one without.
        let tag = logic::tag_value(&tag).map(logic::tag_text).ok_or_else(|| Error::new("not an escrow's tag"))?;
        let info = known_token(token).await?;
        let units = logic::parse_nonzero(&amount, info.precision)?;
        let from = Address { trustee: logic::account(&custodian)?, beneficiary: me, kind, tag };
        let action =
            Service::pack().transfer(token, from, Address::own(me), Quantity::new(units), Memo::empty(), vec![], false);
        command(format!("withdraw {} {} from {custodian}", amount.trim(), info.label()), action).await
    }

    async fn deposit(&self, token: u32, custodian: String, kind: u8, amount: String, memo_text: String) -> Result<Receipt> {
        own_view_only()?;
        let me = signed_in()?;
        let memo = memo(&memo_text)?;
        let info = known_token(token).await?;
        let units = logic::parse_nonzero(&amount, info.precision)?;
        let to = Address { trustee: logic::account(&custodian)?, beneficiary: me, kind, tag: String::new() };
        let action = Service::pack().transfer(token, Address::own(me), to, Quantity::new(units), memo, vec![], false);
        command(format!("deposit {} {} with {custodian}", amount.trim(), info.label()), action).await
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
        let (edges, page_info, block, tokens): (Vec<(String, HeldRow)>, _, u32, BTreeMap<u32, api::TokenInfo>) = match at_node(&page)? {
            Some((at, size)) => {
                let (wallet, more, end, block) = beyond(&[List::HeldForMe], at, size).await?;
                let tokens = infos(&wallet);
                let rows: Vec<(String, HeldRow)> = wallet.held_for_me.iter().map(|l| (end.clone(), state::held_of(l))).collect();
                let info = psibase_client_plugin::page::PageInfo { has_next_page: more, has_previous_page: true, start_cursor: end.clone(), end_cursor: end };
                (rows, info, block, tokens)
            }
            None => {
                let rows = Table::<HeldRow>::new().range(page.clone()).await?;
                let tokens = tokens_of(rows.nodes().map(|h| h.token_id)).await?;
                let rows = goes_on(rows, &page, state::more_of(List::HeldForMe), At { list: 0, cursor: String::new() }.text());
                let info = rows.page_info.clone();
                (rows.edges.into_iter().map(|e| (e.cursor, e.node)).collect(), info, state::block(), tokens)
            }
        };
        let mut out = Connection { edges: Vec::new(), page_info, block };
        for (cursor, h) in edges {
            if !is_sub(&h, &me) {
                continue;
            }
            let name = Table::<SubName>::new().get(&h.tag).await?.map(|named| named.name);
            out.edges.push(psibase_client_plugin::page::Edge {
                cursor,
                node: api::SubAccount {
                    token: label(&tokens, h.token_id),
                    token_id: h.token_id,
                    named: name.is_some(),
                    name: name.unwrap_or_else(|| format!("{}…", &h.tag[..8.min(h.tag.len())])),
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
            return Err(Error::new("a token's sub-accounts are read forward: `first` and `after`"));
        }
        // The service's list of what is held for the user, within one
        // token and one trustee (the user): its rows are the user's own
        // escrows of that token and no others.
        let after = page.after.clone().unwrap_or_default();
        let query = logic::held_for_me_within_query(&user, token, &user, size.max(1) as u32, &after)?;
        let (answer, stamp) = match host::read(query.clone()).await {
            Ok(read) => (String::from_utf8(read.body).map_err(|_| Error::new("the wallet's answer is not text"))?, read.block),
            Err(_) => (host::query(query).await?, None),
        };
        let (view, written) = logic::list_page_from_json(&answer, me)?;
        let block = stamp.map_or(written, |stamp| stamp.number);
        let end = logic::held_through(&view, List::HeldForMe);
        let wallet = logic::wallet(&view);
        let tokens = infos(&wallet);
        let mut edges = Vec::new();
        for line in &wallet.held_for_me {
            let h = state::held_of(line);
            // (An escrow of one of the two types without a tag is not a
            // sub-account; the service lists it here all the same.)
            if !is_sub(&h, &user) {
                continue;
            }
            let name = Table::<SubName>::new().get(&h.tag).await?.map(|named| named.name);
            edges.push(api::SubAccount {
                token: label(&tokens, h.token_id),
                token_id: h.token_id,
                named: name.is_some(),
                name: name.unwrap_or_else(|| format!("{}…", &h.tag[..8.min(h.tag.len())])),
                tag: h.tag,
                amount: h.amount,
                keep_when_empty: h.kind == api::sub_account::KEPT,
            });
        }
        Ok(node_page(edges.into_iter(), end.is_some(), end.unwrap_or_default(), block))
    }

    async fn create_sub_account(&self, token: u32, name: String, amount: String, keep_when_empty: bool) -> Result<Receipt> {
        own_view_only()?;
        let me = signed_in()?;
        let (name, tag) = sub_tag(&name)?;
        let info = known_token(token).await?;
        let units = logic::parse_nonzero(&amount, info.precision)?;
        let (kind, settings) = match keep_when_empty {
            true => (api::sub_account::KEPT, api::sub_account::KEPT_SETTINGS),
            false => (api::sub_account::PASSING, api::sub_account::PASSING_SETTINGS),
        };
        // One transaction: what the user offers for this type of escrow
        // (so that a part can be taken out, and whether it stays when
        // empty; set again each time: it is the same offer), then the
        // first deposit, which opens it with those settings.
        let offer = Service::pack().setOffer(token, kind, Some(settings));
        let to = Address { trustee: me, beneficiary: me, kind, tag: tag.clone() };
        let transfer = Service::pack().transfer(token, Address::own(me), to, Quantity::new(units), Memo::empty(), vec![], false);
        let request = state::request_asked(format!("sub-account {name}: {} {}", amount.trim(), info.label())).await?;
        let mut transaction = host::transaction();
        transaction.add(offer.method.to_string(), offer.rawData.to_vec());
        transaction.add(transfer.method.to_string(), transfer.rawData.to_vec());
        let outcome = transaction.submit().await;
        state::request_done(request.clone(), &outcome).await?;
        let applied = outcome?;
        Table::<SubName>::new().put(&SubName { tag, name, kind }).await?;
        Ok(Receipt { request: request.id, block: applied.block.as_ref().map(|b| b.number), transaction: applied.id })
    }

    async fn sub_deposit(&self, token: u32, name: String, amount: String) -> Result<Receipt> {
        own_view_only()?;
        let me = signed_in()?;
        let info = known_token(token).await?;
        let units = logic::parse_nonzero(&amount, info.precision)?;
        let (name, to) = sub_address(me, token, &name).await?;
        let action = Service::pack().transfer(token, Address::own(me), to, Quantity::new(units), Memo::empty(), vec![], false);
        command(format!("into {name}: {} {}", amount.trim(), info.label()), action).await
    }

    async fn sub_withdraw(&self, token: u32, name: String, amount: String) -> Result<Receipt> {
        own_view_only()?;
        let me = signed_in()?;
        let info = known_token(token).await?;
        let units = logic::parse_nonzero(&amount, info.precision)?;
        let (name, from) = sub_address(me, token, &name).await?;
        let action = Service::pack().transfer(token, from, Address::own(me), Quantity::new(units), Memo::empty(), vec![], false);
        command(format!("out of {name}: {} {}", amount.trim(), info.label()), action).await
    }

    async fn sub_move(&self, token: u32, from: String, to: String, amount: String) -> Result<Receipt> {
        own_view_only()?;
        let me = signed_in()?;
        let info = known_token(token).await?;
        let units = logic::parse_nonzero(&amount, info.precision)?;
        let (from_name, from) = sub_address(me, token, &from).await?;
        let (to_name, to) = sub_address(me, token, &to).await?;
        if from == to {
            return Err(Error::new("from a sub-account to itself is no movement"));
        }
        let action = Service::pack().transfer(token, from, to, Quantity::new(units), Memo::empty(), vec![], false);
        command(format!("{from_name} to {to_name}: {} {}", amount.trim(), info.label()), action).await
    }

    async fn name_sub_account(&self, token: u32, name: String) -> Result<bool> {
        own_view_only()?;
        let me = signed_in()?;
        let (name, tag) = sub_tag(&name)?;
        // Its address follows from the name: asked for by that address.
        let Some(kind) = sub_kind(me, token, &tag).await? else { return Ok(false) };
        Table::<SubName>::new().put(&SubName { tag, name, kind }).await?;
        Ok(true)
    }

    async fn set_offer(&self, token: u32, kind: u8, settings: Option<u8>) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        if kind < tokens2_core::kind::FIRST_FREE {
            return Err(Error::new("a type of your own is 16 or more: the types below are the service's"));
        }
        let info = known_token(token).await?;
        let action = Service::pack().setOffer(token, kind, settings);
        command(format!("offer for type {kind} of {}", info.label()), action).await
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
        let (answer, stamp) = match host::read(query.clone()).await {
            Ok(read) => (String::from_utf8(read.body).map_err(|_| Error::new("the wallet's answer is not text"))?, read.block),
            Err(_) => (host::query(query).await?, None),
        };
        let found = logic::custody_from_json(&answer)?;
        Ok(api::CustodyTerms {
            takes_deposits: found.takes_deposits,
            withdrawable: found.withdrawable,
            whole_only: found.whole_only,
            opened: found.opened,
            held: found.held,
            block: stamp.map_or(0, |stamp| stamp.number),
        })
    }

    async fn burn(&self, token: u32, amount: String, memo_text: String) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        let memo = memo(&memo_text)?;
        let info = known_token(token).await?;
        let units = logic::parse_nonzero(&amount, info.precision)?;
        let action = Service::pack().burn(token, Quantity::new(units), memo);
        command(format!("burn {} {}", amount.trim(), info.label()), action).await
    }

    async fn set_token_state(&self, token: u32, state: String) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        let value = match state.as_str() {
            api::state::ASK => tokens2_core::State::Ask,
            api::state::ACCEPT => tokens2_core::State::Accept,
            api::state::REJECT => tokens2_core::State::Reject,
            _ => return Err(Error::new("a token's state is ask, accept or reject")),
        };
        let info = known_token(token).await?;
        let action = Service::pack().setState(token, value as u8);
        command(format!("{state} deposits of {}", info.label()), action).await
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
        let units = logic::parse_nonzero(&amount, info.precision)?;
        let to = Address {
            trustee: logic::account(&custodian)?,
            beneficiary: logic::account(&beneficiary)?,
            kind,
            tag: String::new(),
        };
        let action = Service::pack().transfer(token, Address::own(me), to, Quantity::new(units), memo, vec![], false);
        command(format!("deposit {} {} with {custodian} for {beneficiary}", amount.trim(), info.label()), action).await
    }

    // ---- the issuer's ----

    async fn create(&self, precision: u8, max_issued: String) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        logic::check_precision(precision)?;
        let units = logic::parse_amount(&max_issued, precision)?;
        let places = psibase::services::token_types::Precision::new(precision)
            .map_err(|_| Error::from(crate::errors::ErrorType::BadPrecision))?;
        let action = Service::pack().create(places, Quantity::new(units));
        let receipt = command(format!("create a token: {precision} decimals, at most {}", max_issued.trim()), action).await;
        receipt
    }

    async fn accept_ownership(&self, token: u32) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        let info = known_token(token).await?;
        let nft = raw_token(token).await?.nft;
        // Whoever holds the token's NFT owns the token; accepting it is an
        // action of the nft service, added by its plugin.
        let receipt = command_across(format!("accept the ownership of {}", info.label()), |tx| async move {
            nft_client_api::api::Proxy(Remote::new(nft_client_api::SERVICE))
                .accept(tx.handle(), nft, "token ownership".to_string())
                .await?;
            Ok(tx)
        })
        .await;
        receipt
    }

    async fn mint(&self, token: u32, amount: String, memo_text: String) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        let memo = memo(&memo_text)?;
        let info = known_token(token).await?;
        let units = logic::parse_nonzero(&amount, info.precision)?;
        let action = Service::pack().mint(token, Quantity::new(units), memo);
        let receipt = command(format!("mint {} {}", amount.trim(), info.label()), action).await;
        receipt
    }

    async fn recall(&self, token: u32, from: String, amount: String, memo_text: String) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        let (from_account, memo) = (logic::account(&from)?, memo(&memo_text)?);
        let info = known_token(token).await?;
        let units = logic::parse_nonzero(&amount, info.precision)?;
        let action = Service::pack().recall(token, Address::own(from_account), Quantity::new(units), memo);
        command(format!("recall {} {} from {from}", amount.trim(), info.label()), action).await
    }

    async fn set_flag(&self, token: u32, flag: String, enabled: bool) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        let index = match flag.as_str() {
            api::flag::UNRECALLABLE => 0,
            _ => return Err(Error::new("a token's flag is: unrecallable")),
        };
        let info = known_token(token).await?;
        let action = Service::pack().setTokenConf(token, index, enabled);
        let receipt = command(format!("{} {flag} on {}", if enabled { "set" } else { "clear" }, info.label()), action).await;
        receipt
    }

    async fn set_icon(&self, token: u32, image: Vec<u8>, mime: String) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        let info = known_token(token).await?;
        let kind = logic::check_icon(&image, &mime)?;
        let hash = psibase::sha256(&image);
        let content_type = tokens2_core::ledger::IconType::from_u8(kind).unwrap().mime().to_string();
        // The wallet's own corner of the user's site (the sites plugin
        // lets an app store there and nowhere else).
        let path = format!("/.{}/icon-{}", host::service(), logic::to_hex(&hash));
        // One transaction: the image is stored on the user's own site, the
        // token service takes the stored file as the icon by its hash (and
        // from then on keeps it stored itself), and the user's copy is
        // removed. The first and the last are the sites service's.
        let sites = || sites_client_api::api::Proxy(Remote::new(sites_client_api::SERVICE));
        let receipt = command_across(format!("set the icon of {}", info.label()), |tx| async move {
            sites().store(tx.handle(), path.clone(), content_type, image).await?;
            add(&tx, Service::pack().setIcon(token, hash, kind)).await?;
            sites().remove(tx.handle(), path).await?;
            Ok(tx)
        })
        .await;
        receipt
    }

    async fn remove_icon(&self, token: u32) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        let info = known_token(token).await?;
        let receipt = command(format!("remove the icon of {}", info.label()), Service::pack().removeIcon(token)).await;
        receipt
    }

    async fn buy_symbol(&self, token: u32, name: String, max_price: String) -> Result<Receipt> {
        own_view_only()?;
        let me = signed_in()?;
        let info = known_token(token).await?;
        let quote = symbol().quote(name.clone()).await?;
        if quote.taken {
            return Err(Error::new(format!("{} is taken", quote.symbol)));
        }
        if !quote.on_sale || !quote.open || quote.token_id == 0 {
            return Err(Error::new(format!("symbols of {} letters are not for sale now", quote.symbol.len())));
        }
        let sold_for = known_token(quote.token_id).await?;
        let max = logic::parse_nonzero(&max_price, sold_for.precision)?;
        let price: u64 = quote.price.parse().map_err(|_| Error::new("the symbol service gave a price that is not a number"))?;
        if price > max {
            return Err(Error::new(format!(
                "{} costs {} {} now, more than the {} you allowed",
                quote.symbol,
                tokens2_core::decimal::format(price, sold_for.precision),
                sold_for.label(),
                max_price.trim()
            )));
        }
        // ONE transaction: the payment into what the symbol service holds
        // for the user (this service's action), then the purchase (the
        // symbol service's, added by its plugin). Both or neither.
        let custodian = logic::account(symbol_client_api::SERVICE)?;
        let escrow = Address { trustee: custodian, beneficiary: me, kind: symbol_client_api::PAYMENT, tag: String::new() };
        let pay = Service::pack().transfer(
            quote.token_id,
            Address::own(me),
            escrow,
            Quantity::new(max),
            memo(&format!("symbol {}", quote.symbol))?,
            vec![],
            false,
        );
        let what = format!("buy the symbol {} for {}, for at most {} {}", quote.symbol, info.label(), max_price.trim(), sold_for.label());
        let symbol_name = quote.symbol.clone();
        let receipt = command_across(what, |tx| async move {
            add(&tx, pay).await?;
            symbol().buy_for(tx.handle(), token, symbol_name, max.to_string()).await?;
            Ok(tx)
        })
        .await;
        receipt
    }

    async fn name_token(&self, token: u32, symbol_name: String) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        let info = known_token(token).await?;
        let receipt = command_across(format!("put the symbol {} on {}", symbol_name.trim(), info.label()), |tx| async move {
            symbol().assign(tx.handle(), token, symbol_name).await?;
            Ok(tx)
        })
        .await;
        receipt
    }

    async fn unname_token(&self, token: u32) -> Result<Receipt> {
        own_view_only()?;
        signed_in()?;
        let info = known_token(token).await?;
        let receipt = command_across(format!("take the symbol off {}", info.label()), |tx| async move {
            symbol().unassign(tx.handle(), token).await?;
            Ok(tx)
        })
        .await;
        receipt
    }

    async fn watch(&self, token: u32, on: bool) -> Result<()> {
        own_view_only()?;
        if on {
            known_token(token).await?;
        }
        state::watch(token, on).await
    }

    async fn allow(&self, app: String, token: u32, each: String, total: String, days: u32) -> Result<()> {
        own_view_only()?;
        signed_in()?;
        give_permission(&app, token, &each, &total, days).await
    }

    async fn revoke(&self, app: String, token: u32) -> Result<()> {
        own_view_only()?;
        // Taken back on purpose: the app may ask again, also in this session.
        REFUSED.with(|r| r.borrow_mut().remove(&(app.clone(), token)));
        Table::<StandingRow>::new().erase(&(app.clone(), token)).await?;
        state::permission_changed(&app, token);
        unvouch_if_none_remains(&app).await
    }

    // ---- for other apps' plugins ----

    async fn balance_of_user(&self, token: u32) -> Result<api::OneBalance> {
        readers_app().await?;
        let info = known_token(token).await?;
        state::ready().await?;
        // From the tables if the token is there, otherwise the user's one
        // record for it, by its key.
        let text = match Table::<Balance>::new().get(&token).await? {
            Some(balance) => balance.amount,
            None => match logic::user_balance_from_json(&host::query(logic::holding_query(&host::user(), token)?).await?)? {
                Some(line) => line.balance,
                None => "0".to_string(),
            },
        };
        Ok(api::OneBalance { units: logic::parse_amount(&text, info.precision)?, text })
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
                api::UserBalance { token_id: balance.token_id, symbol: info.symbol, precision: info.precision, balance: balance.amount }
            })
            .at_block(block))
    }

    async fn pay(&self, token: u32, amount: String, memo_text: String, expected_user: String) -> Result<Receipt> {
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
        let units = logic::parse_nonzero(&amount, info.precision)?;
        let now = now_seconds();
        permission.check(units, now).map_err(|why| refusal(why, info.precision))?;
        // Counted before it is sent, and for good: a count that came back
        // when a transaction failed could be kept low by an app that ends
        // at the right moment. Conditional on what was read: two payments
        // at once cannot both count from the same total.
        let before = standing_row(&permission);
        permission.record(units, &memo_text, now);
        if !Table::<StandingRow>::new().put_if(&standing_row(&permission), Some(&before)).await? {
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
            false,
        );
        let what = format!("pay {} {} to {app} (standing permission)", amount.trim(), info.label());
        let request = state::request_asked(what.clone()).await?;
        let mut transaction = host::transaction();
        transaction.add(action.method.to_string(), action.rawData.to_vec());
        // Nobody is asked: what the user allowed this app is the check.
        let outcome = transaction.submit_under(what).await;
        state::request_done(request.clone(), &outcome).await?;
        let applied = outcome?;
        Ok(Receipt { request: request.id, block: applied.block.as_ref().map(|b| b.number), transaction: applied.id })
    }

    async fn my_permission(&self, token: u32) -> Result<Option<api::StandingPermission>> {
        // What the calling app is told is its own permission, nobody else's.
        let app = calling_app()?;
        let Some(permission) = permission_of(&app, token).await? else { return Ok(None) };
        Ok(Some(standing_permission(&permission, &known_token(token).await?, now_seconds())))
    }

    async fn give_up(&self, token: u32) -> Result<()> {
        let app = calling_app()?;
        Table::<StandingRow>::new().erase(&(app.clone(), token)).await?;
        state::permission_changed(&app, token);
        unvouch_if_none_remains(&app).await
    }

    async fn request_permission(&self, token: u32, each: String, total: String, days: u32) -> Result<bool> {
        let app = calling_app()?;
        signed_in()?;
        // Only the app the user is in asks: not a plugin it called.
        if host::origin() != app {
            return Err(crate::errors::ErrorType::NotAsShown.into());
        }
        let info = known_token(token).await?;
        // Checked before the user is asked: a question is never put for
        // limits that could not be given.
        let (each_units, total_units) = (logic::parse_amount(&each, info.precision)?, logic::parse_amount(&total, info.precision)?);
        Permission::new(&app, token, each_units, total_units, days, now_seconds()).map_err(|why| refusal(why, info.precision))?;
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
        let waiting = Table::<Asked>::new().range(Page::first(psibase_client_plugin::page::MAX_PAGE)).await?;
        let user = host::user();
        let heard = |row: &&Asked| {
            same_request(row, &request)
                && asked_of_me(row, &user)
                && matches!(row.status.as_str(), api::decision::ALLOWED | api::decision::DECLINED)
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
        let tokens = tokens_of(rows.nodes().filter(|row| row.what == api::what::PERMISSION).map(|row| row.token_id)).await?;
        Ok(rows.map(|row| asking(row, &tokens)))
    }

    async fn decision(&self, id: String) -> Result<Option<api::Asking>> {
        own_view_only()?;
        // An id nothing is under: said as a value.
        let Some(row) = Table::<Asked>::new().get(&id).await? else { return Ok(None) };
        if !asked_of_me(&row, &host::user()) {
            // Whom it was asked of, and none of the request.
            return Ok(Some(api::Asking {
                id: row.id,
                status: api::decision::ASKED_OF_ANOTHER.to_string(),
                asked_of: row.user,
                ..api::Asking::default()
            }));
        }
        let row = current(row).await?;
        let tokens = tokens_of(Some(row.token_id).into_iter().filter(|_| row.what == api::what::PERMISSION)).await?;
        Ok(Some(asking(row, &tokens)))
    }

    async fn decide(&self, id: String, allow: bool) -> Result<()> {
        let row = to_decide(&id).await?;
        if row.what == api::what::BALANCES {
            Table::<Reader>::new().put(&Reader { app: row.app.clone(), allowed: allow }).await?;
            Table::<Asked>::new().erase(&id).await?;
            state::decisions_changed();
            // Done: the client goes back to where the user was, and the
            // call that needed this is delivered once more.
            return host::dismiss(id).await;
        }
        if allow {
            give_permission(&row.app, row.token_id, &row.each, &row.total, row.days).await?;
        }
        decided(row, allow).await
    }

    async fn decide_standing(&self, id: String, each: String, total: String, days: u32) -> Result<()> {
        let row = to_decide(&id).await?;
        if row.what != api::what::PERMISSION {
            return Err(Error::new("that request is not for a standing permission"));
        }
        // Nothing but the id is believed: what was asked is the row's.
        let info = known_token(row.token_id).await?;
        let units = |text: &str| logic::parse_amount(text, info.precision);
        let wider = units(&each)? > units(&row.each)? || units(&total)? > units(&row.total)? || days < row.days;
        if wider {
            return Err(Error::of(
                api::decide_failure::WIDER,
                format!(
                    "{} asked for at most {} a payment and {} in any {} days: you may give less (a smaller amount, or the total over more days), not more",
                    row.app, row.each, row.total, row.days
                ),
            ));
        }
        // (The wallet's own limits for any permission are checked here.)
        give_permission(&row.app, row.token_id, &each, &total, days).await?;
        decided(row, true).await
    }

    async fn cancel_request(&self, id: String) -> Result<()> {
        use api::decide_failure as kind;
        let app = calling_app()?;
        signed_in()?;
        let row = match Table::<Asked>::new().get(&id).await? {
            Some(row) if row.app == app && asked_of_me(&row, &host::user()) => current(row).await?,
            // Another app's, another account's, or nothing: one answer,
            // which says nothing of what is there.
            _ => return Err(Error::of(kind::NOT_THE_ASKER, "only the app that asked withdraws a request, and this is not one of yours")),
        };
        match row.status.as_str() {
            api::decision::WAITING => {}
            api::decision::EXPIRED => return Err(Error::of(kind::EXPIRED, "that request was not decided in time")),
            _ => return Err(Error::of(kind::DECIDED, "that request is not waiting any more")),
        }
        let mut row = row;
        row.status = api::decision::OVERTAKEN.to_string();
        Table::<Asked>::new().put(&row).await?;
        state::decisions_changed();
        Ok(())
    }

    async fn readers(&self, page: Page) -> Result<Connection<api::BalanceReader>> {
        own_view_only()?;
        Ok(Table::<Reader>::new().range(page).await?.map(|row| api::BalanceReader { app: row.app, allowed: row.allowed }))
    }

    async fn forget_reader(&self, app: String) -> Result<()> {
        own_view_only()?;
        Table::<Reader>::new().erase(&app).await?;
        state::decisions_changed();
        Ok(())
    }

    async fn to_units(&self, token: u32, amount: String) -> Result<u64> {
        Ok(logic::parse_amount(&amount, known_token(token).await?.precision)?)
    }

    async fn to_decimal(&self, token: u32, units: u64) -> Result<String> {
        Ok(tokens2_core::decimal::format(units, known_token(token).await?.precision))
    }

    async fn refuel(&self, tx: u64, token: u32, at_most_units: String, memo_text: String) -> Result<String> {
        let app = calling_app()?;
        if app != logic::RESOURCE_APP {
            return Err(Error::new("fuel is refilled by the network's resource app only"));
        }
        let me = signed_in()?;
        let at_most: u64 = at_most_units.trim().parse().map_err(|_| Error::new("an amount in the smallest unit is digits"))?;
        let info = known_token(token).await?;
        // What the user has of it: from the tables if the token is there,
        // otherwise its one record, by its key.
        state::ready().await?;
        let have = match Table::<Balance>::new().get(&token).await? {
            Some(balance) => logic::parse_amount(&balance.amount, info.precision)?,
            None => match logic::user_balance_from_json(&host::query(logic::holding_query(&host::user(), token)?).await?)? {
                Some(line) => logic::parse_amount(&line.balance, info.precision)?,
                None => 0,
            },
        };
        let units = at_most.min(have);
        if units == 0 {
            return Ok("0".to_string());
        }
        let to = Address { trustee: logic::account(&app)?, beneficiary: me, kind: kind::FUEL, tag: String::new() };
        let action = Service::pack().transfer(token, Address::own(me), to, Quantity::new(units), memo(&memo_text)?, vec![], false);
        add(&host::join_transaction(tx), action).await?;
        Ok(units.to_string())
    }

    async fn deposit_into(&self, tx: u64, token: u32, kind: u8, amount_units: String, memo_text: String) -> Result<()> {
        // An app asks for a deposit into what IT holds for the user and
        // nowhere else: the custodian is the caller, by the broker's word.
        let app = calling_app()?;
        let me = signed_in()?;
        let units: u64 = amount_units.trim().parse().map_err(|_| Error::new("an amount in the smallest unit is digits"))?;
        if units == 0 {
            return Err(crate::errors::ErrorType::AmountIsZero.into());
        }
        if kind < tokens2_core::kind::FIRST_FREE {
            return Err(Error::new("an app's escrow has a type of its own (16 or more)"));
        }
        known_token(token).await?;
        let to = Address { trustee: logic::account(&app)?, beneficiary: me, kind, tag: String::new() };
        let action = Service::pack().transfer(token, Address::own(me), to, Quantity::new(units), memo(&memo_text)?, vec![], false);
        add(&host::join_transaction(tx), action).await
    }

    async fn withdraw_from(&self, tx: u64, token: u32, kind: u8, amount_units: String, memo_text: String) -> Result<()> {
        // The mirror of `deposit_into`: out of what the CALLER holds for
        // the user and nobody else's, to the user's own balance. Nothing
        // of the caller's choosing says where from or where to.
        let app = calling_app()?;
        let me = signed_in()?;
        let units: u64 = amount_units.trim().parse().map_err(|_| Error::new("an amount in the smallest unit is digits"))?;
        if units == 0 {
            return Err(crate::errors::ErrorType::AmountIsZero.into());
        }
        if kind < tokens2_core::kind::FIRST_FREE {
            return Err(Error::new("an app's escrow has a type of its own (16 or more)"));
        }
        known_token(token).await?;
        let from = Address { trustee: logic::account(&app)?, beneficiary: me, kind, tag: String::new() };
        let action = Service::pack().transfer(token, from, Address::own(me), Quantity::new(units), memo(&memo_text)?, vec![], false);
        add(&host::join_transaction(tx), action).await
    }
}

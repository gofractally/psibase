//! Favor's client plugin: `favor`'s `/client/client-plugin.wasm`.
//!
//! A favor is a non-binding accounting of good will or favors done; favors
//! should balance out. This plugin is how Favor's own views (the page and
//! the terminal view) see what is on record for the signed-in account and
//! record more. No other app's plugin or page is answered.
//!
//! WHAT IS SHOWN IS READ LIVE ([`ApiHandler::live`], the schema of
//! [`query`]): the plugin holds the account's picture of Favor
//! ([`picture`]), read from its own service's queries once (as GraphQL
//! text, which the host compiles; no compiler is linked here) and kept
//! current by what the service says as it happens (its UI events,
//! `favor_core::ui::FavorUi`). A live query is answered from what is held
//! and answered again when what it selects changes: nothing is read again
//! because time passed, after an event, or to be sure.
//!
//! WHAT THE PERSON DOES is an intent (`extend`, `record_return`,
//! `set_receiving`, `create_request`, `revoke_request`, `record_favor`):
//! one transaction of actions of this plugin's own service. Where its
//! effect is known it shows at once, marked pending, and is replaced by
//! the chain's word or taken back if the chain refuses. Recording a favor
//! is not shown before the chain says it: the way is sealed, and whom its
//! first step is with is not the plugin's to know.
//!
//! WHAT IS ASKED WHEN IT IS WANTED, and never held: a quote (a search the
//! service makes), and the chain's time when a request is made.
//!
//! The methods `people`, `tie`, `settings`, `history` and `requests` read
//! the node each time they are called. They are what the PAGE still
//! calls, and they go when the page reads live; the terminal view does not
//! call them.
//!
//! A unit is its code and an amount a whole number of the unit's smallest
//! steps, in every call and every record ([`api`]): nothing here reads
//! either from words. The built-in units are the one table of
//! `favor_core`, which this plugin is built with and offers its views
//! ([`ApiHandler::units`]).
//!
//! It keeps one thing on the device: the secret of each request made here,
//! so that it can be shown again while the request can be used ([`Kept`]:
//! when it is kept, and the two things that erase it).

pub use favor_client_api as api;

pub mod answers;
pub mod held;
pub mod picture;
pub mod query;

use api::{events, ApiHandler, Done, Entry, Made, Person, Quote, Request, Settings, Tie};
use favor::Wrapper as Service;
use favor_core::{self as units, UnitRow};
use picture::Change;
use psibase::{AccountNumber, ServiceWrapper};
use psibase_client_plugin::{
    self as pcp, envelope, host, kind, live::Live, table, Connection, Error, Notify, Page, Remote,
    Result, Table,
};
use psio::pssz::{BoundedList, BoundedString};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use serde_json::Value;
use std::collections::BTreeMap;

struct Plugin;

/// The secret of a request made on this device. Kept by the host for this
/// device and this user; no other app's plugin can read it, and the chain
/// has only its hash.
///
/// It is kept BEFORE the request's transaction is sent (a request whose
/// secret was lost could be used by nobody), and the person may take their
/// time signing. So a kept secret whose request the chain does not list
/// may be on its way, and one that is gone from the list was used or
/// withdrawn, which the list does not tell apart from that. A KEPT SECRET
/// IS THEREFORE ERASED BY TWO THINGS ONLY:
///
/// - this account's own withdrawal of the request, when it is applied
///   (`revoke_request`);
/// - a chain answer's own time being past `expires_at`, whether or not the
///   chain lists the request ([`run_out`]): after that time the request
///   can be neither made nor used. The time is that of the answer the
///   requests are read from, asked for in the same query: by the call
///   `requests`, and by the picture wherever it reads its requests from
///   the node (`picture`), which is what a live query is answered from.
///
/// Never the device's clock, and never that the request is not listed.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Kept {
    /// The request's name (the SHA-256 of `secret`) and its secret: 32
    /// bytes each.
    pub hash: [u8; 32],
    pub secret: [u8; 32],
    /// When the request runs out: the chain time `create_request` gave the
    /// action, seconds since 1970.
    pub expires_at: u32,
}
// (A table of its own name: rows the earlier Favor kept under `Kept`, in
// another shape, are never read as these.)
table!(Kept as "RequestSecret", persistent, [u8; 32], |row| row.hash);

/// Whether the request of a kept secret has run out at the chain's own
/// time `chain_time`: the service takes a request while its expiry is not
/// behind the chain's time, and makes one only with an expiry ahead of it.
pub fn run_out(kept: &Kept, chain_time: u32) -> bool {
    kept.expires_at < chain_time
}

/// Whether a failed submit says that NOTHING WAS APPLIED: the chain
/// refused, the person declined, nobody is signed in, the account's key
/// was replaced, or there is no fuel. These are the kinds whose own
/// meaning says so. Any other failure (no reply came, the module that was
/// asked ended, the host could not do it, or one this plugin does not
/// know) is taken as one that may have applied all the same: keeping a
/// secret too long costs nothing (it goes at its expiry), and erasing the
/// secret of a request that was made cannot be undone.
pub fn nothing_applied(failure: &Error) -> bool {
    [
        kind::CHAIN,
        kind::DECLINED,
        kind::NOT_SIGNED_IN,
        kind::KEY_REPLACED,
        kind::OUT_OF_FUEL,
    ]
    .contains(&failure.kind())
}

/// Erases every kept secret whose request has run out by the chain's own
/// time. Every kept row is looked at, a page at a time: a secret whose
/// request the chain does not list is among them.
async fn forget_run_out(chain_time: u32) -> Result<()> {
    let kept = Table::<Kept>::new();
    let (mut gone, mut page) = (Vec::new(), Page::first(100));
    loop {
        let rows = kept.range(page).await?;
        gone.extend(
            rows.nodes()
                .filter(|row| run_out(row, chain_time))
                .map(|row| row.hash),
        );
        if !rows.page_info.has_next_page {
            break;
        }
        page = Page::after(100, rows.page_info.end_cursor);
    }
    for hash in gone {
        kept.erase(&hash).await?;
    }
    Ok(())
}

/// The words every view shows: worked out here, once.
pub mod words {
    use super::UnitRow;

    pub const SIGN_IN: &str = "Sign in to see the favors you have given and been shown.";
    pub const OWN_VIEW: &str = "this is for the Favor app's own view";
    pub const NOT_READY: &str = "This network has not set Favor up for recording favors yet. Ties, favors returned and requests work.";
    pub const LONG_NOTE: &str = "A note is at most 256 bytes.";
    pub const REQUEST_ONLY_ON: &str =
        "From now on a favor you showed somebody is recorded only against a request of yours.";
    pub const REQUEST_ONLY_OFF: &str =
        "Anybody who has a way to you can record a favor you showed them.";
    pub const REQUEST_MADE: &str = "Request made. Give its secret to the person it is for.";
    pub const REQUEST_REVOKED: &str = "Request revoked: it cannot be used any more.";
    pub const NO_SUCH_UNIT: &str = "That is not one of Favor's units.";
    pub const TOO_MUCH: &str = "That is more than Favor records as one amount.";
    pub const NOT_A_QUOTE: &str = "That is not a quote. Ask for a fresh one.";
    pub const NO_SUCH_REQUEST: &str = "There is no such request.";

    /// An amount of a unit, as a sentence says it: `1.50 USD`, `200.00 PSI`.
    pub fn said(amount: u64, unit: &UnitRow) -> String {
        format!(
            "{} {}",
            crate::api::shown(amount, unit.places),
            unit.letters
        )
    }

    /// A quote the service refused. THE SERVICE REFUSES IN ONE WAY
    /// WHATEVER THE CAUSE (nobody is to find out by asking whether there
    /// is a request, what a person's setting is, or what stands between
    /// others), so the cause is not known here, and none is named as the
    /// one: each sentence says what MAY be so. `against_a_request`: the
    /// person gave a request's secret.
    pub fn no_way(payee: &str, against_a_request: bool) -> String {
        if against_a_request {
            format!("No way was found to record this favor against that request now. The request may have been used, withdrawn or run out, or be for another amount or person; or there may not be enough good will between you and @{payee}, directly or by way of others. Ask @{payee}.")
        } else {
            format!("No way was found to record this favor now. There may not be enough good will between you and @{payee}, directly or by way of others, or @{payee} may take favors only against a request. Try a smaller amount, or ask @{payee} for a request.")
        }
    }
    pub fn extended(peer: &str, amount: u64, unit: &UnitRow) -> String {
        if amount == 0 {
            format!(
                "Your good will to @{peer} in {} has ended. What is on record between you stays.",
                unit.letters
            )
        } else {
            format!("You extend @{peer} good will of {}.", said(amount, unit))
        }
    }
    pub fn recorded(payee: &str, amount: u64, unit: &UnitRow) -> String {
        format!(
            "Recorded: a favor of {} that @{payee} showed you.",
            said(amount, unit)
        )
    }
    pub fn returned(peer: &str, amount: u64, unit: &UnitRow) -> String {
        format!(
            "Recorded: @{peer} returned a favor of {}.",
            said(amount, unit)
        )
    }
}

/// A refusal of the chain's, as a person reads it.
fn plain(error: Error) -> Error {
    let text = error.text();
    for (has, says) in [
        ("request a fresh preview", "This favor cannot be recorded as quoted any more (something between you changed, or the quote ran out). Ask for a fresh quote."),
        ("A favor returned cannot be more", "That is more than the favors you have shown this person: a favor returned cannot be more than that."),
        ("No relationship with this person", "You have no tie with this person in this unit."),
        ("not one of Favor's built-in units", words::NO_SUCH_UNIT),
        ("Amount too large", words::TOO_MUCH),
        ("reference has already been used", "This was recorded already: the same record is not made twice."),
        ("Account does not exist", "There is no such account."),
        ("Choose someone other than yourself", "Choose somebody other than yourself."),
        ("request already exists", "That request exists already. Try again."),
        ("request not found", "You have no such request: it may have been used or withdrawn already."),
        ("Choose an expiry within 30 days", "A request is good for at most 30 days."),
    ] {
        if text.contains(has) {
            return Error::of(error.kind(), says);
        }
    }
    error
}

fn emit() -> events::api::Proxy<Notify> {
    events::api::Proxy(Notify::views())
}

/// This app's own view, and nobody else.
fn own_view() -> Result<()> {
    if host::origin() == host::service() && envelope::is_view(&host::sender()) {
        return Ok(());
    }
    Err(Error::new(words::OWN_VIEW))
}

fn signed_in() -> Result<String> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, words::SIGN_IN));
    }
    Ok(user)
}

/// The views' caller, signed in: what every call begins with.
fn mine() -> Result<String> {
    own_view()?;
    signed_in()
}

fn spelling(name: &str) -> &str {
    name.trim().trim_start_matches('@')
}

fn account(name: &str) -> Result<AccountNumber> {
    AccountNumber::from_exact(spelling(name))
        .map_err(|_| Error::new(format!("{name} is not an account's name.")))
}

/// The unit of this code: a row of the one table.
fn unit(code: u16) -> Result<&'static UnitRow> {
    units::row(units::Unit(code)).ok_or_else(|| Error::new(words::NO_SUCH_UNIT))
}

/// An amount as the service takes it: a whole number of the unit's
/// smallest steps, at most what it records as one amount.
fn amount(steps: u64) -> Result<u64> {
    if steps > favor::routing::MAX_AMOUNT {
        return Err(Error::new(words::TOO_MUCH));
    }
    Ok(steps)
}

fn positive(steps: u64) -> Result<u64> {
    if steps == 0 {
        return Err(Error::new("The amount is more than zero."));
    }
    amount(steps)
}

/// `n` bytes of the host's randomness (WASI `random_get`, which every
/// host of client plugins gives).
#[cfg(target_arch = "wasm32")]
fn random_bytes<const N: usize>() -> Result<[u8; N]> {
    #[link(wasm_import_module = "wasi_snapshot_preview1")]
    extern "C" {
        fn random_get(buffer: *mut u8, length: usize) -> i32;
    }
    let mut bytes = [0u8; N];
    if unsafe { random_get(bytes.as_mut_ptr(), bytes.len()) } != 0 {
        return Err(Error::new("the host gave no randomness"));
    }
    Ok(bytes)
}

#[cfg(not(target_arch = "wasm32"))]
fn random_bytes<const N: usize>() -> Result<[u8; N]> {
    use std::io::Read;
    let mut bytes = [0u8; N];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|_| Error::new("no randomness"))?;
    Ok(bytes)
}

/// A reference: what makes one record one record. 16 bytes of the host's
/// randomness ([`random_bytes`]), made here and nowhere else: never a
/// counter, never the clock, and never a view's own.
fn new_reference() -> Result<favor::Reference> {
    random_bytes::<{ favor::crypto::REFERENCE }>()
}

/// A query of the favor service whose answer nobody is told the block
/// of, and of which nothing is held: the data. (What is held, or handed
/// on with its block, is asked with `picture::ask`, which fails where the
/// host did not say the block.)
async fn ask(fields: String) -> Result<Value> {
    let read = host::read(answers::query(&fields)).await?;
    answers::data(&read.body)
}

/// One action of the favor service, as a transaction: shown, signed, pushed.
async fn push(action: psibase::Action) -> Result<host::Applied> {
    let mut transaction = host::transaction();
    transaction.add(action.method.to_string(), action.rawData.to_vec());
    let applied = transaction.submit().await.map_err(plain)?;
    emit().changed();
    Ok(applied)
}

/// One action of the favor service whose effect is known: `change` shows
/// at once, marked pending; when the chain has applied the action the
/// change waits for the chain's own word of it, and if the chain refuses
/// it is taken back.
async fn push_showing(action: psibase::Action, change: Change) -> Result<host::Applied> {
    let shown = picture::begin(change);
    match push(action).await {
        Ok(applied) => {
            picture::confirm(shown, applied.block.as_ref().map(|block| block.number));
            Ok(applied)
        }
        Err(refused) => {
            picture::drop_change(shown);
            Err(refused)
        }
    }
}

/// The secrets this device keeps, by the request's name.
async fn kept() -> Result<BTreeMap<held::Name, [u8; 32]>> {
    let table = Table::<Kept>::new();
    let mut all = BTreeMap::new();
    let mut page = Page::first(100);
    loop {
        let read = table.range(page).await?;
        let more = read.page_info.has_next_page;
        let after = read.page_info.end_cursor.clone();
        all.extend(
            read.edges
                .into_iter()
                .map(|edge| (edge.node.hash, edge.node.secret)),
        );
        if !more {
            return Ok(all);
        }
        page = Page::after(100, after);
    }
}

/// One answer of a live query.
///
/// WHAT THE QUERY SELECTS COULD NOT BE HAD NOW (the node refused a read,
/// the host could not say what an account is called, the device's table
/// could not be read): that is this query's own answer, and it is not the
/// end of the query. `live::serve` ends a query with the failure of an
/// evaluation, after which nothing would answer it when the node does. So
/// the failure is said IN the answer: every field that selects of the
/// picture fails with its words (as with nobody signed in), the query
/// stays open, and it is evaluated again at the next change, which is when
/// it asks again.
async fn evaluate(query: &[u8], reader: &picture::Reader) -> Result<Live> {
    let user = host::user();
    picture::user_is(&user);
    let failed = match answered(query, reader, &user).await {
        Ok(live) => return Ok(live),
        Err(failed) => failed,
    };
    let root = query::Root::failing(user, failed.text().to_string());
    let answer = psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default());
    Ok(Live {
        // (Nothing of it is as of a block.)
        block: 0,
        pending: root.pending.get(),
        followed: picture::followed(),
        answer,
    })
}

/// The query run over what is held, after the parts it selects and that
/// are not held were read. A query that was just opened while the
/// service's events are not followed reads all it selects.
async fn answered(query: &[u8], reader: &picture::Reader, user: &str) -> Result<Live> {
    let mut opened = reader.just_opened();
    let mut secrets = None;
    // (Each round has what the round before noted read or asked: a query
    // selects a fixed set of parts, so the next round has all of it. The
    // bound is for a part that goes stale while another is read.)
    for _ in 0..6 {
        let root = query::Root::new(user.to_string(), secrets.clone());
        let answer =
            psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default());
        let reads = root.reads.take();
        if std::mem::take(&mut opened) && !picture::following() {
            picture::stale(&reads);
        }
        if !picture::to_read(&reads).is_empty() {
            // (What was read is also another open query's to say.)
            if picture::ensure(&reads).await? {
                picture::announce();
            }
            continue;
        }
        if root.needs_secrets.get() && secrets.is_none() {
            secrets = Some(kept().await?);
            continue;
        }
        // What the hashed accounts it worded are called: asked of the
        // host, once for each account.
        let unnamed: Vec<AccountNumber> = root
            .unnamed
            .take()
            .into_iter()
            .map(AccountNumber::new)
            .collect();
        if !unnamed.is_empty() {
            for some in unnamed.chunks(pcp::names::MAX_ACCOUNT_NAMES) {
                let asked = some
                    .iter()
                    .map(|account| pcp::names::AccountNumber::new(account.value))
                    .collect();
                let names = match host::account_names(asked).await {
                    Ok(names) => names,
                    // A host WITHOUT the call, and no other failure: the
                    // text of the number is all there is (the library's
                    // contract of `account_names`).
                    Err(none) if none.is_unknown_method() => some
                        .iter()
                        .map(|account| pcp::names::AccountNumber::new(account.value).text())
                        .collect(),
                    // The node could not be read: the query's failure.
                    // Nothing is kept, and it is asked again.
                    Err(failed) => return Err(failed),
                };
                picture::learn(some, names)?;
            }
            continue;
        }
        let block = picture::as_of(&reads);
        return Ok(Live {
            block,
            pending: root.pending.get(),
            followed: picture::followed(),
            answer,
        });
    }
    Err(Error::new("what the query selects could not be read"))
}

fn done(
    text: impl Into<String>,
    applied: host::Applied,
    reference: Option<favor::Reference>,
) -> Done {
    Done {
        text: text.into(),
        block: applied.block.as_ref().map_or(0, |block| block.number),
        transaction: applied.id,
        reference,
    }
}

/// The invite app's plugin's one method this one calls, declared here so
/// that this crate does not link the invite app's.
mod invite_app {
    use psibase_client_plugin::interface;
    pub const INVITE: &str = "invite";
    interface! {
        pub trait Invite = "invite" {
            fn made_me(id: u32) -> bool;
        }
    }
}

impl ApiHandler for Plugin {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn live(&self, query: Vec<u8>) -> Result<Live> {
        // This app's own view, and nobody else. (Who is signed in is each
        // field's to say: with nobody signed in it fails, and is answered
        // again when somebody is.)
        own_view()?;
        // (Withdrawn: this task is dropped where it waits, and the reader with it.)
        let reader = picture::Reader::open();
        let changed = picture::changed();
        pcp::live::serve(&changed, || evaluate(&query, &reader)).await
    }

    async fn units(&self) -> Result<Vec<api::Unit>> {
        own_view()?;
        // The table this plugin is built with: the service's own.
        Ok(units::UNITS
            .iter()
            .map(|row| api::Unit {
                code: row.unit.0,
                letters: row.letters.to_string(),
                name: row.name.to_string(),
                places: row.places,
            })
            .collect())
    }

    async fn people(&self, page: Page) -> Result<Connection<Tie>> {
        mine()?;
        let (data, block) = picture::ask(answers::people(&page)).await?;
        answers::people_of(&data, block)
    }

    async fn tie(&self, peer: String, unit: u16) -> Result<Option<Tie>> {
        mine()?;
        let data = ask(answers::tie(
            &account(&peer)?.to_string(),
            self::unit(unit)?.unit.0,
        ))
        .await?;
        answers::the_tie(&data)
    }

    async fn made_by_invite(&self, id: u32) -> Result<bool> {
        own_view()?;
        // The invite app's word, about who is signed in: nothing is asked of the node from here.
        invite_app::invite::Proxy(psibase_client_plugin::Remote::new(invite_app::INVITE))
            .made_me(id)
            .await
    }

    async fn settings(&self) -> Result<Settings> {
        mine()?;
        answers::the_settings(&ask(answers::settings()).await?)
    }

    async fn profiles(&self, accounts: Vec<String>) -> Result<Vec<Person>> {
        mine()?;
        if accounts.len() > api::MAX_PROFILES {
            return Err(Error::new(format!(
                "At most {} people are asked about at a time.",
                api::MAX_PROFILES
            )));
        }
        if accounts.is_empty() {
            return Ok(Vec::new());
        }
        // Profiles owns this. Its plugin decides whether Favor may read
        // (one decision for the whole list; it asks the person once, keeps
        // a no, and raises one question for calls made together), so
        // nothing of that is repeated here: its answer or its refusal is
        // handed to the view as it is.
        let said = profiles_client_api::api::Proxy(Remote::new(profiles_client_api::SERVICE))
            .profiles(accounts)
            .await?;
        let mut people = Vec::with_capacity(said.len());
        for profile in said {
            people.push(Person {
                account: profile.account,
                display_name: profile.display_name,
                avatar: profile.avatar,
            });
        }
        Ok(people)
    }

    async fn history(&self, page: Page) -> Result<Connection<Entry>> {
        mine()?;
        let (data, block) = picture::ask(answers::history(&page)).await?;
        answers::history_of(&data, block)
    }

    async fn requests(&self, page: Page) -> Result<Connection<Request>> {
        mine()?;
        // The list and, in the same answer, the chain's own time at the
        // block it was read at.
        let (data, block) = picture::ask(answers::requests_at_the_chains_time(&page)).await?;
        let mut page = answers::requests_of(&data, block)?;
        // A secret that opens nothing any more is not kept: by the
        // chain's time and by nothing else (see [`Kept`]).
        forget_run_out(answers::the_settings(&data)?.server_time).await?;
        let kept = Table::<Kept>::new();
        for edge in &mut page.edges {
            if let Some(row) = kept.get(&edge.node.hash).await? {
                edge.node.secret = Some(row.secret);
            }
        }
        Ok(page)
    }

    async fn quote(
        &self,
        payee: String,
        unit: u16,
        amount: u64,
        request_secret: Option<[u8; 32]>,
    ) -> Result<Quote> {
        let user = mine()?;
        let payee = spelling(&payee);
        if account(payee)? == account(&user)? {
            return Err(Error::new("Choose somebody other than yourself."));
        }
        // The reference is made here, from the host's randomness, and
        // the quote carries it: `record_favor` signs it as it is.
        let (unit, amount, reference) = (
            self::unit(unit)?.unit.0,
            positive(amount)?,
            new_reference()?,
        );
        match ask(answers::quote(
            payee,
            unit,
            amount,
            &reference,
            request_secret.as_ref(),
        ))
        .await
        {
            // The service answers under the reference it was asked for.
            Ok(data) => answers::the_quote(&data).and_then(|quote| {
                if quote.reference == reference {
                    Ok(quote)
                } else {
                    Err(Error::new(words::NOT_A_QUOTE))
                }
            }),
            Err(refused) if refused.text().contains("request a fresh preview") => {
                // The service says no more than "not now" (what stands
                // between other people is theirs). Whether the network is
                // set up at all is not a secret.
                match ask(answers::settings())
                    .await
                    .and_then(|data| answers::the_settings(&data))
                {
                    Ok(settings) if !settings.routing_ready => Err(Error::new(words::NOT_READY)),
                    Ok(_) => Err(Error::new(words::no_way(payee, request_secret.is_some()))),
                    // The settings could not be read: which of the two
                    // it is is not known, and neither is said. That
                    // read's own failure.
                    Err(unread) => Err(unread),
                }
            }
            Err(refused) => Err(refused),
        }
    }

    async fn record_favor(&self, quote: Quote, memo: String) -> Result<Done> {
        mine()?;
        if memo.len() > 256 {
            return Err(Error::new(words::LONG_NOTE));
        }
        let payee = account(&quote.payee)?;
        let unit = self::unit(quote.unit)?;
        // A quote is what the service gave, handed back as it was: bytes
        // of one length, under the reference this plugin made for it.
        if quote.encoded_route.len() != favor::crypto::ENVELOPE {
            return Err(Error::new(words::NOT_A_QUOTE));
        }
        // What is signed is what was quoted: the total is the most that is put on record.
        let action = Service::pack().pay(
            payee,
            unit.unit,
            quote.amount,
            quote.total,
            BoundedList(quote.encoded_route.clone()),
            quote.reference,
            BoundedString(memo),
        );
        let applied = push(action).await?;
        Ok(done(
            words::recorded(&quote.payee, quote.amount, unit),
            applied,
            Some(quote.reference),
        ))
    }

    async fn extend(
        &self,
        peer: String,
        unit: u16,
        amount: u64,
        fee_ppm: u32,
        forwarding: bool,
    ) -> Result<Done> {
        let user = mine()?;
        let peer_name = spelling(&peer);
        let peer = account(peer_name)?;
        if peer == account(&user)? {
            return Err(Error::new("Choose somebody other than yourself."));
        }
        let (unit, amount) = (self::unit(unit)?, self::amount(amount)?);
        if fee_ppm > 1_000_000 {
            return Err(Error::new(
                "What you keep of a favor you pass on is at most all of it (1000000 millionths).",
            ));
        }
        let applied = push_showing(
            Service::pack().set_line(peer, unit.unit, amount, fee_ppm, forwarding),
            Change::Extend {
                peer,
                unit: unit.unit.0,
                amount,
                fee_ppm,
                forwarding,
            },
        )
        .await?;
        Ok(done(
            words::extended(peer_name, amount, unit),
            applied,
            None,
        ))
    }

    async fn reference(&self) -> Result<[u8; 16]> {
        mine()?;
        new_reference()
    }

    async fn record_return(
        &self,
        peer: String,
        unit: u16,
        amount: u64,
        reference: [u8; 16],
    ) -> Result<Done> {
        mine()?;
        let peer_name = spelling(&peer);
        let peer = account(peer_name)?;
        let (unit, amount) = (self::unit(unit)?, positive(amount)?);
        // Under the reference the view was given for this one return: a
        // second try of it is refused by the service, and records nothing.
        let applied = push_showing(
            Service::pack().settle(peer, unit.unit, amount, reference),
            Change::Return {
                peer,
                unit: unit.unit.0,
                amount,
            },
        )
        .await?;
        Ok(done(
            words::returned(peer_name, amount, unit),
            applied,
            Some(reference),
        ))
    }

    async fn set_receiving(&self, request_only: bool) -> Result<Done> {
        mine()?;
        let applied = push_showing(
            Service::pack().set_receiving(request_only),
            Change::Receiving { request_only },
        )
        .await?;
        Ok(done(
            if request_only {
                words::REQUEST_ONLY_ON
            } else {
                words::REQUEST_ONLY_OFF
            },
            applied,
            None,
        ))
    }

    async fn create_request(
        &self,
        unit: u16,
        amount: u64,
        valid_seconds: u32,
        from: String,
    ) -> Result<Made> {
        mine()?;
        let (unit, amount) = (self::unit(unit)?.unit, self::amount(amount)?);
        let from = if from.trim().is_empty() {
            None
        } else {
            Some(account(&from)?)
        };
        if valid_seconds == 0 || valid_seconds > 30 * 86400 {
            return Err(Error::new("A request is good for at most 30 days."));
        }
        // The chain's own time: a device's clock may be off.
        let now = answers::the_settings(&ask(answers::settings()).await?)?.server_time;
        let expires_at = now.saturating_add(valid_seconds);
        // The secret: 32 bytes of the host's randomness. Its name is what the chain is given.
        let secret = random_bytes::<32>()?;
        let hash = favor::crypto::secret_hash(&secret);
        // Kept BEFORE the transaction: a request whose secret was lost
        // could not be used by anybody. With its expiry, the chain time
        // the action is given: what erases it later is held against that.
        Table::<Kept>::new()
            .put(&Kept {
                hash,
                secret,
                expires_at,
            })
            .await?;
        let action =
            Service::pack().create_request(hash, unit, amount, i64::from(expires_at), from);
        let asked = Change::Ask {
            name: hash,
            unit: unit.0,
            amount,
            expires_at,
            from,
        };
        match push_showing(action, asked).await {
            Ok(applied) => Ok(Made {
                done: done(words::REQUEST_MADE, applied, None),
                hash,
                secret,
                expires_at,
            }),
            Err(failed) => {
                // Erased only where the failure says nothing was applied.
                // After any other (no reply came: it may have applied) the
                // secret STAYS, and the failure is passed on as it is: if
                // the request is there after all its secret is still
                // here, and if it never appears the secret goes when the
                // chain's time is past its expiry (`requests`).
                if nothing_applied(&failed) {
                    // THE ERASE'S OWN FAILURE IS DROPPED HERE, ON PURPOSE.
                    // What the person is told is the submit's failure,
                    // which is why nothing was made. Losing the erase's is
                    // harmless: the row that stays is the secret of a
                    // request that was never made, it opens nothing, no
                    // list shows it, and the next read of the requests
                    // (the call `requests`, or the picture's) erases it
                    // when the chain's own time is past its expiry
                    // (`forget_run_out`).
                    let _ = Table::<Kept>::new().erase(&hash).await;
                }
                Err(failed)
            }
        }
    }

    async fn revoke_request(&self, hash: [u8; 32]) -> Result<Done> {
        mine()?;
        let applied = push_showing(
            Service::pack().revoke_request(hash),
            Change::Withdraw { name: hash },
        )
        .await?;
        Table::<Kept>::new().erase(&hash).await?;
        Ok(done(words::REQUEST_REVOKED, applied, None))
    }
}

psibase_client_plugin::export! {
    contract: 2,
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [Kept],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Plugin, &m.method, &m.body).await
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_person_types_is_checked_before_anything_is_asked() {
        assert_eq!(account("alice").unwrap().to_string(), "alice");
        assert_eq!(account(" @alice ").unwrap().to_string(), "alice");
        assert!(account("Not An Account").is_err());
        let name = " @abcdefghijklmnopqrstuvwx ";
        assert!(account(name).unwrap().is_hashed());
        assert_eq!(spelling(name), "abcdefghijklmnopqrstuvwx");
        assert_eq!(unit(1002).unwrap().letters, "PSI");
        assert_eq!(unit(840).unwrap().unit, units::USD);
        assert!(unit(0).is_err() && unit(841).is_err() && unit(999).is_err());
        assert_eq!(amount(150).unwrap(), 150);
        assert_eq!(amount(0).unwrap(), 0);
        assert_eq!(amount(api::MAX_AMOUNT).unwrap(), api::MAX_AMOUNT);
        assert!(amount(api::MAX_AMOUNT + 1).is_err() && amount(u64::MAX).is_err());
        assert!(positive(0).is_err() && positive(api::MAX_AMOUNT + 1).is_err());
        assert_eq!(positive(200).unwrap(), 200);
    }

    #[test]
    fn a_reference_is_sixteen_bytes_of_the_hosts_randomness() {
        // Made new each time: never the same twice, and never a count.
        let made: Vec<favor::Reference> = (0..64).map(|_| new_reference().unwrap()).collect();
        for (at, one) in made.iter().enumerate() {
            assert_eq!(one.len(), 16);
            assert!(made[at + 1..].iter().all(|other| other != one));
        }
        assert!(made.iter().any(|one| one != &[0; 16]));
    }

    #[test]
    fn a_requests_secret_is_host_randomness_and_its_name_the_services_hash() {
        // 32 bytes of the host's randomness: two are never the same.
        let (secret, other) = (random_bytes::<32>().unwrap(), random_bytes::<32>().unwrap());
        assert_ne!(secret, other);
        // What is kept for a request is the pair the service would name it by.
        let kept = Kept {
            hash: favor::crypto::secret_hash(&secret),
            secret,
            expires_at: 1_800_003_600,
        };
        assert_ne!(kept.hash, kept.secret);
        assert_eq!(
            psio::from_pssz::<Kept>(&psio::to_pssz(&kept)).unwrap(),
            kept
        );
    }

    /// A kept secret runs out by the chain's time as its request does in
    /// the service: good while its expiry is not behind that time.
    #[test]
    fn a_kept_secret_runs_out_when_the_chains_time_is_past_its_expiry() {
        let kept = Kept {
            expires_at: 1_800_003_600,
            ..Kept::default()
        };
        assert!(!run_out(&kept, 0));
        assert!(!run_out(&kept, 1_800_003_599));
        assert!(!run_out(&kept, 1_800_003_600));
        assert!(run_out(&kept, 1_800_003_601));
        assert!(run_out(&kept, u32::MAX));
    }

    /// Which failures of a submit say that nothing was applied: these five
    /// kinds and no other. A failure of any other kind, of a kind this
    /// plugin does not know, or of none may have applied.
    #[test]
    fn only_these_failures_say_that_nothing_was_applied() {
        let said = |kind: &str| nothing_applied(&Error::of(kind, "words"));
        for kind in kind::ALL {
            assert_eq!(
                said(kind),
                [
                    kind::CHAIN,
                    kind::DECLINED,
                    kind::NOT_SIGNED_IN,
                    kind::KEY_REPLACED,
                    kind::OUT_OF_FUEL
                ]
                .contains(kind),
                "{kind}"
            );
        }
        assert!(!said(kind::UNKNOWN_OUTCOME) && !said(kind::INSTANCE_ENDED));
        assert!(!said(kind::HOST) && !said(kind::PLUGIN));
        assert!(!said("a-kind-of-tomorrow"));
        assert!(!nothing_applied(&Error::new("words of no kind")));
        assert!(!nothing_applied(&Error::timeout()));
        // The chain's refusal keeps its kind when it is put in plain words.
        assert!(nothing_applied(&plain(Error::of(
            kind::CHAIN,
            "favor: Payment request already exists"
        ))));
    }

    /// The interface's own figures are the service's, and the units a
    /// view is offered are the one table's, row for row.
    #[test]
    fn the_interface_and_the_service_have_one_table_and_one_bound() {
        assert_eq!(api::INVITE_UNIT, favor::INVITE_UNIT.0);
        assert_eq!(api::MAX_AMOUNT, favor::routing::MAX_AMOUNT);
        assert_eq!(api::MAX_PLACES, units::MAX_PLACES);
        assert_eq!(favor::crypto::ENVELOPE, 491);
        for row in units::UNITS {
            assert_eq!(unit(row.unit.0).unwrap(), row);
            // The largest amount of every unit is shown without loss:
            // what is written reads back as the amount.
            for amount in [api::MAX_AMOUNT, api::MAX_AMOUNT - 1, 1] {
                let text = api::shown(amount, row.places);
                assert_eq!(
                    units::typed(&text, row.places),
                    Some(amount),
                    "{text} {}",
                    row.letters
                );
            }
        }
    }

    /// The service refuses a quote in one way whatever the cause (a payer
    /// is not to find out by asking whether there is a request, what a
    /// person's setting is, or what stands between others): the plugin
    /// does not know the cause, and so names none as the one.
    #[test]
    fn a_refused_quote_is_said_without_naming_a_cause_that_may_be_false() {
        let plain = words::no_way("dan", false);
        assert_eq!(plain, "No way was found to record this favor now. There may not be enough good will between you and @dan, directly or by way of others, or @dan may take favors only against a request. Try a smaller amount, or ask @dan for a request.");
        let against = words::no_way("dan", true);
        assert_eq!(against, "No way was found to record this favor against that request now. The request may have been used, withdrawn or run out, or be for another amount or person; or there may not be enough good will between you and @dan, directly or by way of others. Ask @dan.");
        for said in [&plain, &against] {
            assert!(!said.contains("there is not enough good will"), "{said}");
            assert!(!said.contains("to extend you good will"), "{said}");
        }
    }

    #[test]
    fn the_sentences_say_what_was_done_in_favor_words() {
        let (psi, usd, hour, yen) = (
            unit(1002).unwrap(),
            unit(840).unwrap(),
            unit(1003).unwrap(),
            unit(392).unwrap(),
        );
        assert_eq!(
            words::extended("bob", 200 * 10_000, psi),
            "You extend @bob good will of 200.00 PSI."
        );
        assert!(
            words::extended("bob", 0, psi).starts_with("Your good will to @bob in PSI has ended.")
        );
        assert_eq!(
            words::recorded("bob", 150, hour),
            "Recorded: a favor of 1.50 HOUR that @bob showed you."
        );
        assert_eq!(
            words::returned("bob", 100, hour),
            "Recorded: @bob returned a favor of 1.00 HOUR."
        );
        assert_eq!(words::said(1, usd), "0.01 USD");
        assert_eq!(words::said(1, yen), "1 JPY");
        assert_eq!(words::said(1, unit(414).unwrap()), "0.001 KWD");
        assert_eq!(words::said(1, unit(1000).unwrap()), "0.00000001 BTC");
        let refusal = plain(Error::of(
            kind::CHAIN,
            "favor: A favor returned cannot be more than the favors you have shown this person",
        ));
        assert_eq!(refusal.kind(), kind::CHAIN);
        assert!(refusal
            .text()
            .starts_with("That is more than the favors you have shown this person"));
    }
}

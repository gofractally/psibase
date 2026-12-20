//! Favor's client plugin: `favor`'s `/client/client-plugin.wasm`.
//!
//! A favor is a non-binding accounting of good will or favors done; favors
//! should balance out. This plugin is how Favor's own views (the page and
//! the terminal view) read what is on record for the signed-in account and
//! record more: it asks its own service's queries (as GraphQL text, which
//! the host compiles; no compiler is linked here) and builds actions of
//! its own service only. No other app's plugin or page is answered.
//!
//! It keeps one thing on the device: the secret of each request made here,
//! so that it can be shown again while the request can be used. Everything
//! else is asked of the node when it is wanted.

pub use favor_client_api as api;

pub mod answers;

use api::{events, ApiHandler, Done, Entry, Made, Person, Quote, Request, Settings, Tie};
use favor::Wrapper as Service;
use psibase::{AccountNumber, ServiceWrapper};
use psibase_client_plugin::{
    envelope, host, kind, table, Connection, Error, Notify, Page, Remote, Result, Table,
};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use serde_json::Value;

struct Plugin;

/// The secret of a request made on this device. Kept by the host for this
/// device and this user; no other app's plugin can read it, and the chain
/// has only its hash.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Kept {
    pub hash: String,
    pub secret: String,
}
table!(Kept, persistent, String, |row| row.hash.clone());

/// The words every view shows: worked out here, once.
pub mod words {
    pub const SIGN_IN: &str = "Sign in to see the favors you have given and been shown.";
    pub const OWN_VIEW: &str = "this is for the Favor app's own view";
    pub const NOT_READY: &str = "This network has not set Favor up for recording favors yet. Ties, favors returned and requests work.";
    pub const RESERVED_NOTE: &str =
        "That note is the one an invite's favor carries. Choose another.";
    pub const LONG_NOTE: &str = "A note is at most 256 bytes.";
    pub const REQUEST_ONLY_ON: &str =
        "From now on a favor you showed somebody is recorded only against a request of yours.";
    pub const REQUEST_ONLY_OFF: &str =
        "Anybody who has a way to you can record a favor you showed them.";
    pub const REQUEST_MADE: &str = "Request made. Give its secret to the person it is for.";
    pub const REQUEST_REVOKED: &str = "Request revoked: it cannot be used any more.";

    pub fn no_way(payee: &str) -> String {
        format!("No way was found to record this favor now: there is not enough good will between you and @{payee}, directly or by way of others. Ask @{payee} to extend you good will, or try a smaller amount.")
    }
    pub fn extended(peer: &str, amount: &str, symbol: &str) -> String {
        if amount.trim_matches(|c| c == '0' || c == '.').is_empty() {
            format!("Your good will to @{peer} in {symbol} has ended. What is on record between you stays.")
        } else {
            format!("You extend @{peer} good will of {amount} {symbol}.")
        }
    }
    pub fn recorded(payee: &str, amount: &str, symbol: &str) -> String {
        format!("Recorded: a favor of {amount} {symbol} that @{payee} showed you.")
    }
    pub fn returned(peer: &str, amount: &str, symbol: &str) -> String {
        format!("Recorded: @{peer} returned a favor of {amount} {symbol}.")
    }
}

/// A refusal of the chain's, as a person reads it.
fn plain(error: Error) -> Error {
    let text = error.text();
    for (has, says) in [
        ("request a fresh preview", "This favor cannot be recorded as quoted any more (something between you changed, or the quote ran out). Ask for a fresh quote."),
        ("A favor returned cannot be more", "That is more than the favors you have shown this person: a favor returned cannot be more than that."),
        ("No relationship with this person", "You have no tie with this person in this symbol."),
        ("reference has already been used", "This was recorded already: the same record is not made twice."),
        ("Account does not exist", "There is no such account."),
        ("Choose someone other than yourself", "Choose somebody other than yourself."),
        ("request already exists", "That request exists already. Try again."),
        ("request not found", "There is no such request."),
        ("belongs to someone else", "That request is somebody else's."),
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

fn symbol(text: &str) -> Result<String> {
    favor::routing::symbol(text)
        .map_err(|_| Error::new("A symbol is 2 to 12 upper-case letters, such as PSI or HOURS."))?;
    Ok(text.to_string())
}

/// An amount as the service takes it, said back without what says nothing ("1.50" is "1.5").
fn amount(text: &str) -> Result<String> {
    let units = favor::routing::units(text.trim())
        .map_err(|_| Error::new("An amount is digits, with at most 8 decimal places."))?;
    Ok(favor::routing::decimal(units))
}

fn positive(text: &str) -> Result<String> {
    let said = amount(text)?;
    if said == "0" {
        return Err(Error::new("The amount is more than zero."));
    }
    Ok(said)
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

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The reference a record is made under: the caller's, or a new one (128
/// random bits as 32 hex digits).
fn reference_of(given: &str) -> Result<String> {
    if given.is_empty() {
        return Ok(hex(&random_bytes::<16>()?));
    }
    if !favor::valid_reference(given) {
        return Err(Error::new(
            "A reference is 8 to 64 letters, digits and hyphens.",
        ));
    }
    Ok(given.to_string())
}

/// A query of the favor service: the data, and the block it was read at.
async fn ask(fields: String) -> Result<(Value, u32)> {
    let read = host::read(answers::query(&fields)).await?;
    let block = read.block.as_ref().map_or(0, |block| block.number);
    Ok((answers::data(&read.body)?, block))
}

/// One action of the favor service, as a transaction: shown, signed, pushed.
async fn push(action: psibase::Action) -> Result<host::Applied> {
    let mut transaction = host::transaction();
    transaction.add(action.method.to_string(), action.rawData.to_vec());
    let applied = transaction.submit().await.map_err(plain)?;
    emit().changed();
    Ok(applied)
}

fn done(text: impl Into<String>, applied: host::Applied, reference: &str) -> Done {
    Done {
        text: text.into(),
        block: applied.block.as_ref().map_or(0, |block| block.number),
        transaction: applied.id,
        reference: reference.to_string(),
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

    async fn people(&self, page: Page) -> Result<Connection<Tie>> {
        mine()?;
        let (data, block) = ask(answers::people(&page)).await?;
        answers::people_of(&data, block)
    }

    async fn tie(&self, peer: String, symbol: String) -> Result<Option<Tie>> {
        mine()?;
        let (data, _) = ask(answers::tie(
            &account(&peer)?.to_string(),
            &self::symbol(&symbol)?,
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
        answers::the_settings(&ask(answers::settings()).await?.0)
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
        let (data, block) = ask(answers::history(&page)).await?;
        answers::history_of(&data, block)
    }

    async fn requests(&self, page: Page) -> Result<Connection<Request>> {
        mine()?;
        let (data, block) = ask(answers::requests(&page)).await?;
        let mut page = answers::requests_of(&data, block)?;
        let now = psibase_client_plugin::now_ms() / 1000;
        let kept = Table::<Kept>::new();
        for edge in &mut page.edges {
            let request = &mut edge.node;
            let Some(row) = kept.get(&request.hash).await? else {
                continue;
            };
            if request.used || request.revoked || u64::from(request.expires_at) < now {
                // A secret that opens nothing any more is not kept.
                kept.erase(&request.hash).await?;
            } else {
                request.secret = row.secret;
            }
        }
        Ok(page)
    }

    async fn quote(
        &self,
        payee: String,
        symbol: String,
        amount: String,
        reference: String,
        request_secret: String,
    ) -> Result<Quote> {
        let user = mine()?;
        let payee = spelling(&payee);
        if account(payee)? == account(&user)? {
            return Err(Error::new("Choose somebody other than yourself."));
        }
        let (symbol, amount, reference) = (
            self::symbol(&symbol)?,
            positive(&amount)?,
            reference_of(&reference)?,
        );
        if !request_secret.is_empty() && favor::crypto::hash_secret(&request_secret).is_err() {
            return Err(Error::new(
                "That is not a request's secret (64 hex digits).",
            ));
        }
        match ask(answers::quote(
            payee,
            &symbol,
            &amount,
            &reference,
            &request_secret,
        ))
        .await
        {
            Ok((data, _)) => answers::the_quote(&data),
            Err(refused) if refused.text().contains("request a fresh preview") => {
                // The service says no more than "not now" (what stands
                // between other people is theirs). Whether the network is
                // set up at all is not a secret.
                match ask(answers::settings())
                    .await
                    .and_then(|(data, _)| answers::the_settings(&data))
                {
                    Ok(settings) if !settings.routing_ready => Err(Error::new(words::NOT_READY)),
                    _ => Err(Error::new(words::no_way(payee))),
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
        if memo == favor::INVITE_MEMO {
            return Err(Error::new(words::RESERVED_NOTE));
        }
        let payee = account(&quote.payee)?;
        // What is signed is what was quoted: the total is the most that is put on record.
        let action = Service::pack().pay(
            payee,
            quote.symbol.clone(),
            quote.amount.clone(),
            quote.total.clone(),
            quote.encoded_route.clone(),
            quote.reference.clone(),
            memo,
        );
        let applied = push(action).await?;
        Ok(done(
            words::recorded(&quote.payee, &quote.amount, &quote.symbol),
            applied,
            &quote.reference,
        ))
    }

    async fn extend(
        &self,
        peer: String,
        symbol: String,
        amount: String,
        fee_ppm: u32,
        forwarding: bool,
    ) -> Result<Done> {
        let user = mine()?;
        let peer_name = spelling(&peer);
        let peer = account(peer_name)?;
        if peer == account(&user)? {
            return Err(Error::new("Choose somebody other than yourself."));
        }
        let (symbol, amount) = (self::symbol(&symbol)?, self::amount(&amount)?);
        if fee_ppm > 1_000_000 {
            return Err(Error::new(
                "What you keep of a favor you pass on is at most all of it (1000000 millionths).",
            ));
        }
        let applied = push(Service::pack().set_line(
            peer,
            symbol.clone(),
            amount.clone(),
            fee_ppm,
            forwarding,
        ))
        .await?;
        Ok(done(
            words::extended(peer_name, &amount, &symbol),
            applied,
            "",
        ))
    }

    async fn record_return(
        &self,
        peer: String,
        symbol: String,
        amount: String,
        reference: String,
    ) -> Result<Done> {
        mine()?;
        let peer_name = spelling(&peer);
        let peer = account(peer_name)?;
        let (symbol, amount, reference) = (
            self::symbol(&symbol)?,
            positive(&amount)?,
            reference_of(&reference)?,
        );
        let applied =
            push(Service::pack().settle(peer, symbol.clone(), amount.clone(), reference.clone()))
                .await?;
        Ok(done(
            words::returned(peer_name, &amount, &symbol),
            applied,
            &reference,
        ))
    }

    async fn set_receiving(&self, request_only: bool) -> Result<Done> {
        mine()?;
        let applied = push(Service::pack().set_receiving(request_only)).await?;
        Ok(done(
            if request_only {
                words::REQUEST_ONLY_ON
            } else {
                words::REQUEST_ONLY_OFF
            },
            applied,
            "",
        ))
    }

    async fn create_request(
        &self,
        symbol: String,
        amount: String,
        valid_seconds: u32,
        from: String,
    ) -> Result<Made> {
        mine()?;
        let (symbol, amount) = (self::symbol(&symbol)?, self::amount(&amount)?);
        let from = if from.trim().is_empty() {
            None
        } else {
            Some(account(&from)?)
        };
        if valid_seconds == 0 || valid_seconds > 30 * 86400 {
            return Err(Error::new("A request is good for at most 30 days."));
        }
        // The chain's own time: a device's clock may be off.
        let now = answers::the_settings(&ask(answers::settings()).await?.0)?.server_time;
        let expires_at = now.saturating_add(valid_seconds);
        let secret = hex(&random_bytes::<32>()?);
        let hash = favor::crypto::hash_secret(&secret).map_err(Error::new)?;
        // Kept BEFORE the transaction: a request whose secret was lost could not be used by anybody.
        Table::<Kept>::new()
            .put(&Kept {
                hash: hash.clone(),
                secret: secret.clone(),
            })
            .await?;
        let action = Service::pack().create_request(
            hash.clone(),
            symbol,
            amount,
            i64::from(expires_at),
            from,
        );
        match push(action).await {
            Ok(applied) => Ok(Made {
                done: done(words::REQUEST_MADE, applied, ""),
                hash,
                secret,
                expires_at,
            }),
            Err(refused) => {
                Table::<Kept>::new().erase(&hash).await?;
                Err(refused)
            }
        }
    }

    async fn revoke_request(&self, hash: String) -> Result<Done> {
        mine()?;
        let applied = push(Service::pack().revoke_request(hash.clone())).await?;
        Table::<Kept>::new().erase(&hash).await?;
        Ok(done(words::REQUEST_REVOKED, applied, ""))
    }
}

psibase_client_plugin::export! {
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
        assert_eq!(symbol("PSI").unwrap(), "PSI");
        assert!(symbol("psi").is_err() && symbol("P").is_err());
        assert_eq!(amount("1.50").unwrap(), "1.5");
        assert_eq!(amount("0").unwrap(), "0");
        assert!(amount("-1").is_err() && amount("1.000000001").is_err() && amount("").is_err());
        assert!(positive("0.0").is_err());
        assert_eq!(positive("200").unwrap(), "200");
        assert_eq!(reference_of("lunch-2026-12").unwrap(), "lunch-2026-12");
        assert!(reference_of("short").is_err() && reference_of("has space 1").is_err());
        let made = reference_of("").unwrap();
        assert!(made.len() == 32 && favor::valid_reference(&made));
        assert_ne!(made, reference_of("").unwrap());
    }

    #[test]
    fn a_requests_secret_is_what_the_service_hashes() {
        let secret = hex(&[7u8; 32]);
        let hash = favor::crypto::hash_secret(&secret).unwrap();
        assert_eq!(hash.len(), 64);
        assert!(favor::crypto::hash_secret("abc").is_err());
    }

    #[test]
    fn the_sentences_say_what_was_done_in_favor_words() {
        assert_eq!(
            words::extended("bob", "200", "PSI"),
            "You extend @bob good will of 200 PSI."
        );
        assert!(words::extended("bob", "0", "PSI")
            .starts_with("Your good will to @bob in PSI has ended."));
        assert_eq!(
            words::recorded("bob", "1.5", "HOURS"),
            "Recorded: a favor of 1.5 HOURS that @bob showed you."
        );
        assert_eq!(
            words::returned("bob", "1", "HOURS"),
            "Recorded: @bob returned a favor of 1 HOURS."
        );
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

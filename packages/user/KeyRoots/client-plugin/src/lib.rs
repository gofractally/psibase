//! The key roots directory's client plugin: `key-roots`'s
//! `/client/client-plugin.wasm`.
//!
//! For any app's plugin: what to seal to for an account IN ITS OWN APP
//! (`key_of`: an app's plugin is answered for its own app, the directory's
//! own view for any; `asked_about`), and, until the roots are removed, what
//! the directory says of some account names (`roots_of`). It asks its own
//! service (the query is answered to any signed-in account). It keeps ONE
//! thing on the device: the published key it has used for an account, so
//! that a key that changes is shown to the person and not adopted
//! (`review_key`, which is asked by the same two and nobody else). EVERY
//! ROW IT KEEPS IS KEYED BY THE ACCOUNT'S NUMBER, and an app's by the app's
//! number: a text of an account is read to its number once, where a call
//! hands it over, and the number is what is handed on. What an
//! app makes of an entry (the peer's key in the app, a note sealed to it)
//! is pure code in the interface crate; the private half is the host's
//! (`host::app_decap`, `host::app_sign`: the vault does it).
//!
//! FOR THE DIRECTORY'S OWN VIEW (the dock, as this directory's view) there
//! are two LIVE fields (`live`, `refresh`; `picture`, `query`): the keys
//! that changed, answered again whenever this instance notes, adopts or
//! dismisses one, and the signed-in account's published keys, answered
//! again when the directory's service says one was published or removed.
//! Nothing is read because time passed. See `CONTRACT-NOTES.md`.

pub use key_roots_client_api as api;

pub mod picture;
pub mod query;

use api::{
    key_state, state, AccountRead, ApiHandler, Changed, ChangedKeys, Entry, KeyOf, Named,
    Remembered, RememberedApp, NO_APP, SERVICE_NUMBER,
};
use picture::Look;
use psibase_client_plugin::names::{AccountNumber, MAX_ACCOUNT_NAMES};
use psibase_client_plugin::page::Page;
use psibase_client_plugin::table::Table;
use psibase_client_plugin::{host, kind, live::Live, rt, Error, Result};
use std::collections::{BTreeMap, BTreeSet};

struct KeyRoots;

/// AN ACCOUNT AS THE PLUGIN WORKS WITH IT, whichever of its texts it was
/// named by (its name, or for a hashed account the text of its number,
/// `#...`): its NUMBER, WHICH EVERY ROW ON THE DEVICE IS KEPT BY, so that
/// what is remembered of an account is one row whichever text it is asked
/// about by; and its NAME, for the three things that take a name.
pub struct Who {
    number: AccountNumber,
    /// The name the directory's service and the host's vault calls are
    /// asked by, and what a person is shown: the service takes an account's
    /// registered name and no other text. The text itself where a call
    /// handed over a name; for a hashed number, what the host says the
    /// account is called. None: the host has no name for the number.
    name: Option<String>,
}

impl Who {
    /// THE ACCOUNT'S NAME, for the three things that take one: the
    /// directory's service, the host's vault calls, and the words a person
    /// is shown. WHERE THE HOST HAS NO NAME FOR THE ACCOUNT THIS FAILS, in
    /// words that say so with the text the account was asked under (it was
    /// named by the text of its number: a name that is handed over is the
    /// name). NO OTHER TEXT STANDS IN FOR A NAME: neither the service nor
    /// the vault is ever handed the text of a number.
    fn name(&self) -> Result<&str> {
        self.name.as_deref().ok_or_else(|| {
            Error::new(format!(
                "the host could not say what the account {} is called",
                self.number.text()
            ))
        })
    }
}

/// The two refusals of a text, each written here and nowhere else: at the
/// call's edge ([`account_at`], [`app_at`]) and where a name is written
/// into a query's text ([`account_query`]) the words are the same words.
fn not_an_account(text: &str) -> Error {
    Error::new(format!("{text:?} is not an account name"))
}

fn not_an_app(name: &str) -> Error {
    Error::new(format!("{name:?} is not an app's name"))
}

/// THE CALL'S EDGE FOR AN ACCOUNT: the one place a text of it is read to
/// its number. Refused: what is no account's text, and a numbered account.
fn account_at(text: &str) -> Result<Named<'_>> {
    Named::account(text).ok_or_else(|| not_an_account(text))
}

/// The same for an app, which a call names by its NAME and no other text.
fn app_at(name: &str) -> Result<Named<'_>> {
    Named::app(name).ok_or_else(|| not_an_app(name))
}

fn signed_in() -> Result<()> {
    if host::user().is_empty() {
        Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"))
    } else {
        Ok(())
    }
}

/// What the host said an account is called ([`asked_names`]).
enum Called {
    /// Its name. Believed because it IS a name of the number asked about:
    /// the service would answer another account's name with that other
    /// account's key, and rightly.
    Name(String),
    /// The host has no name for it: it answered the text of the number (no
    /// stored spelling), or it has no such call.
    Unnamed,
    /// It answered a text that is not a name of the number: believed for
    /// nothing.
    Another,
}

const NOT_ITS_NAME: &str = "what the host said is not what the account is called";

/// The name a number gives back by itself, with nobody asked. None: a
/// hashed account (its text is `#...`), which is called what the registry
/// says and no text of the number.
fn own_name(number: AccountNumber) -> Option<String> {
    let text = number.text();
    (!text.is_empty() && !text.starts_with('#')).then_some(text)
}

/// WHAT THE HOST SAYS THE ACCOUNTS OF `numbers` ARE CALLED: those among
/// them that do not give their own name back, each asked about once, IN
/// ONE CALL OF THE HOST FOR THE LIST (`host::account_names` takes at most
/// [`MAX_ACCOUNT_NAMES`]; more are so many calls), never one for each. The
/// host keeps what it read, so this plugin keeps nothing.
///
/// NOBODY SIGNED IN: refused as that, BEFORE THE HOST IS ASKED (it reads a
/// name as the signed-in account). THE ANSWER IS ONE NAME FOR EACH NUMBER
/// ASKED, in the order asked: an answer of another length is refused in
/// fixed words, and no name of it is read.
async fn asked_names(
    numbers: impl IntoIterator<Item = AccountNumber>,
) -> Result<BTreeMap<AccountNumber, Called>> {
    let wanted: Vec<AccountNumber> = numbers
        .into_iter()
        .filter(|number| *number != NO_APP && own_name(*number).is_none())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut said = BTreeMap::new();
    if wanted.is_empty() {
        return Ok(said);
    }
    signed_in()?;
    // THE LIST IS CUT HERE into calls of the most the host takes. "One call of the host for a `roots_of`" leans on
    // the most accounts a `roots_of` takes being no more than that: two bounds, the interface's and the library's,
    // that nothing else ties. This does not compile if the first passes the second.
    const _: () = assert!(api::MAX_ACCOUNTS <= MAX_ACCOUNT_NAMES);
    for asked in wanted.chunks(MAX_ACCOUNT_NAMES) {
        let names = match host::account_names(asked.to_vec()).await {
            Ok(names) => names,
            // (A host without the call: the text of the number is all there is.)
            Err(error) if error.is_unknown_method() => {
                said.extend(asked.iter().map(|number| (*number, Called::Unnamed)));
                continue;
            }
            Err(error) => return Err(error),
        };
        if names.len() != asked.len() {
            return Err(Error::new(
                "the host answered another number of account names than were asked",
            ));
        }
        for (number, name) in asked.iter().zip(names) {
            let called = if name == number.text() {
                Called::Unnamed
            } else if api::number_of(&name) == Some(number.value) {
                Called::Name(name)
            } else {
                Called::Another
            };
            said.insert(*number, called);
        }
    }
    Ok(said)
}

/// The account a call named ([`account_at`]), with its NAME: the text
/// itself where that is a name; FOR THE TEXT OF A HASHED NUMBER what the
/// host says the account is called ([`asked_names`]).
///
/// A NAME that is handed over is taken as the account's name and the host
/// is not asked about it, because the directory's service refuses a hashed
/// name that is not the registered spelling in the very call that answers
/// about it, and that refusal is the one guard against a second spelling
/// of a hashed number: asked here as well, the rule would stand in two
/// places.
///
/// THIS IS THE ONE STEP OF A CALL'S EDGE THAT MAY ASK THE HOST. So it comes
/// LAST there, after every text the call was handed was read to its number
/// ([`account_at`], [`app_at`]): a call that is refused for one of its
/// texts has asked nobody anything.
async fn named(account: Named<'_>) -> Result<Who> {
    if account.is_name() {
        return Ok(Who {
            number: account.number,
            name: Some(account.text.to_string()),
        });
    }
    let name = match asked_names([account.number]).await?.remove(&account.number) {
        Some(Called::Name(name)) => Some(name),
        Some(Called::Unnamed) | None => None,
        Some(Called::Another) => return Err(Error::new(NOT_ITS_NAME)),
    };
    Ok(Who {
        number: account.number,
        name,
    })
}

/// The query for these names. A name is checked to be one before it is
/// written into the text.
pub fn query_text(accounts: &[String]) -> Result<String> {
    if accounts.len() > api::MAX_ACCOUNTS {
        return Err(Error::new(format!(
            "at most {} accounts",
            api::MAX_ACCOUNTS
        )));
    }
    let mut names = Vec::with_capacity(accounts.len());
    for name in accounts {
        if api::number_of(name).is_none() {
            return Err(Error::new(format!("{name:?} is not an account name")));
        }
        names.push(format!("\"{name}\""));
    }
    Ok(format!("query {{ rootsOf(accounts: [{}]) {{ account state roots {{ version suite encRoot sigRoot }} }} }}", names.join(", ")))
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).ok())
        .collect()
}

/// The entries of an answer, which must be about exactly `accounts`, in
/// order. An answer that is anything else is an error: nothing is guessed.
pub fn read_answer(accounts: &[String], answer: &str) -> Result<Vec<Entry>> {
    let bad = |what: &str| Error::new(format!("the key roots directory's answer: {what}"));
    let value: serde_json::Value =
        serde_json::from_str(answer).map_err(|_| bad("not an answer"))?;
    if let Some(errors) = value
        .get("errors")
        .and_then(|errors| errors.as_array())
        .filter(|errors| !errors.is_empty())
    {
        let text = errors[0]["message"].as_str().unwrap_or("refused");
        return Err(if text.starts_with("permission denied") {
            Error::of(kind::NOT_SIGNED_IN, text)
        } else {
            bad(text)
        });
    }
    let rows = value["data"]["rootsOf"]
        .as_array()
        .ok_or_else(|| bad("rootsOf is not a list"))?;
    if rows.len() != accounts.len() {
        return Err(bad("not the accounts that were asked about"));
    }
    let mut entries = Vec::with_capacity(rows.len());
    for (row, asked) in rows.iter().zip(accounts) {
        if row["account"].as_str() != Some(asked) {
            return Err(bad("not the accounts that were asked about"));
        }
        let roots = &row["roots"];
        let entry = match (row["state"].as_str(), roots.is_null()) {
            (Some("roots"), false) => {
                let number = |name: &str| {
                    roots[name]
                        .as_u64()
                        .ok_or_else(|| bad("a number is missing"))
                };
                let root = |name: &str| {
                    roots[name]
                        .as_str()
                        .and_then(unhex)
                        .filter(|bytes| bytes.len() == api::keys::XPUB_LEN)
                        .ok_or_else(|| bad("a root is not 65 bytes"))
                };
                Entry {
                    account: asked.clone(),
                    state: state::ROOTS,
                    version: u32::try_from(number("version")?)
                        .map_err(|_| bad("a version is not one"))?,
                    suite: u8::try_from(number("suite")?).map_err(|_| bad("a suite is not one"))?,
                    enc_root: root("encRoot")?,
                    sig_root: root("sigRoot")?,
                }
            }
            (Some("no-roots"), true) => Entry {
                account: asked.clone(),
                state: state::NO_ROOTS,
                ..Entry::default()
            },
            (Some("no-account"), true) => Entry {
                account: asked.clone(),
                state: state::NO_ACCOUNT,
                ..Entry::default()
            },
            _ => return Err(bad("a state that is not one")),
        };
        entries.push(entry);
    }
    Ok(entries)
}

/// The query for an account's published keys as `app` reads them. The
/// names are checked to be names before they are written into the text:
/// this is where a text meets the query's text, so the check is made here
/// whatever was checked before, and refused in the edge's own words.
pub fn account_query(account: &str, app: &str) -> Result<String> {
    if api::number_of(account).is_none() {
        return Err(not_an_account(account));
    }
    if api::number_of(app).is_none() {
        return Err(not_an_app(app));
    }
    Ok(format!("query {{ keysOf(accounts: [\"{account}\"], app: \"{app}\") {{ account state kind key firstContact }} }}"))
}

/// What an answer to [`account_query`] says, which must be one entry
/// about `account`. Anything else is an error: nothing is guessed.
/// (The directory's suite is the one there is: it writes no other.)
pub fn read_account(account: &str, answer: &str, block: u32) -> Result<AccountRead> {
    let bad = |what: &str| Error::new(format!("the key roots directory's answer: {what}"));
    let value: serde_json::Value =
        serde_json::from_str(answer).map_err(|_| bad("not an answer"))?;
    if let Some(errors) = value
        .get("errors")
        .and_then(|errors| errors.as_array())
        .filter(|errors| !errors.is_empty())
    {
        let text = errors[0]["message"].as_str().unwrap_or("refused");
        return Err(if text.starts_with("permission denied") {
            Error::of(kind::NOT_SIGNED_IN, text)
        } else {
            bad(text)
        });
    }
    let rows = value["data"]["keysOf"]
        .as_array()
        .filter(|rows| rows.len() == 1)
        .ok_or_else(|| bad("not one entry"))?;
    let row = &rows[0];
    if row["account"].as_str() != Some(account) {
        return Err(bad("not the account that was asked about"));
    }
    let hex = |name: &str| {
        row[name]
            .as_str()
            .and_then(unhex)
            .ok_or_else(|| bad("a key is missing"))
    };
    let (first, key) = (hex("firstContact")?, hex("key")?);
    let kind = row["kind"]
        .as_u64()
        .and_then(|kind| u8::try_from(kind).ok())
        .ok_or_else(|| bad("a kind is not one"))?;
    if !first.is_empty() && first.len() != api::keys::XPUB_LEN {
        return Err(bad("a key is not 65 bytes"));
    }
    let published = |kind: u8, key: Vec<u8>| AccountRead {
        state: key_state::KEY,
        suite: api::keys::APP_KEYS_SUITE,
        first_contact: first.clone(),
        kind,
        key,
        block,
    };
    match (row["state"].as_str(), first.is_empty(), kind, key.len()) {
        // The app's row, of a kind and its length.
        (Some("key"), false, 1, 33) | (Some("key"), false, 2, 65) => Ok(published(kind, key)),
        // (An app's row of an account with NO row of its own: the account's row is the root, and there is none.)
        (Some("key"), true, 1, 33) | (Some("key"), true, 2, 65) => Ok(AccountRead {
            state: key_state::NO_KEYS,
            block,
            ..AccountRead::default()
        }),
        (Some("first-contact"), false, 0, 0) => Ok(published(0, Vec::new())),
        (Some("no-keys"), true, 0, 0) => Ok(AccountRead {
            state: key_state::NO_KEYS,
            block,
            ..AccountRead::default()
        }),
        (Some("no-account"), true, 0, 0) => Ok(AccountRead {
            state: key_state::NO_ACCOUNT,
            block,
            ..AccountRead::default()
        }),
        _ => Err(bad("a state that is not one")),
    }
}

/// The directory's word on `account` now, with the block it was read at.
/// The service is asked by the account's NAME, about the app of the NAME
/// `app`.
///
/// WHERE THE HOST HAS NO NAME FOR THE ACCOUNT THIS FAILS, saying so
/// ([`Who::name`]): the directory takes a name, so it was not asked, and
/// no other text is tried. THERE IS THEN NO WORD OF THE DIRECTORY'S, AND
/// NONE IS MADE IN ITS PLACE. (A "no account" made here would be held for
/// a noted key as the directory's own word, and the next making of the
/// list would erase the note by it: a note is erased only by what the
/// directory answered.) So `key_of`, `review_key` and `adopt_key` fail
/// there too, before a table is written and before anything is handed to
/// `picture::looked`. (`roots_of` does not come here: see there.)
async fn account_now(account: &Who, app: &str) -> Result<AccountRead> {
    signed_in()?;
    let name = account.name()?;
    let read = host::read(account_query(name, app)?).await?;
    let text =
        String::from_utf8(read.body).map_err(|_| Error::new("the service's answer is not text"))?;
    read_account(name, &text, read.block.map_or(0, |stamp| stamp.number))
}

/// The question a person is asked about a changed key (`app` empty: the
/// account's own). THE FIRST CHOICE IS THE ONE THAT CHANGES NOTHING: a
/// client that answers for an absent person answers the first.
pub fn changed_question(account: &str, app: &str, was: &[u8], now: &[u8]) -> host::Question {
    let whose = if app.is_empty() {
        format!("{account}'s key")
    } else {
        format!("{account}'s key in {app}")
    };
    host::Question {
        title: format!("{whose} has changed"),
        text: format!(
            "{whose} has changed since you last wrote to them. This happens when they start again with another passkey; it also happens when someone else controls their account.\n\nBefore: {}\nNow:    {}",
            api::fingerprint(was),
            api::fingerprint(now)
        ),
        choices: vec!["Do not use the new key".into(), "Use the new key".into()],
    }
}

/// Whether the request being served came from the directory's OWN VIEW (the dock opens one for the account's
/// panel): what an app's plugin, or another app's view, is never.
pub fn is_own_view(sender: &str) -> bool {
    sender == format!("{}/view", api::SERVICE)
}

fn own_view() -> Result<()> {
    if is_own_view(&host::sender()) {
        Ok(())
    } else {
        Err(Error::new(
            "only the account's own panel reviews changed keys",
        ))
    }
}

/// The same rule, for the live fields.
fn own_view_only() -> Result<()> {
    if is_own_view(&host::sender()) {
        Ok(())
    } else {
        Err(Error::new(
            "only the account's own panel opens a live query of the key roots directory",
        ))
    }
}

/// WHO IS ANSWERED ABOUT AN APP (`key_of`, `review_key`): THE APP ITSELF, its plugin or its view, about its own
/// app (as `key_reply` holds it); and the directory's own view about any (the account's panel; a person's own call
/// in a terminal). Asked FIRST, before the node or a table is read: another app's plugin learns nothing of what this
/// device holds for the app, makes it remember nothing there, and has the person asked nothing in the app's name.
fn asked_about(app: &str) -> Result<()> {
    let sender = host::sender();
    if is_own_view(&sender) || (api::asking_app(&sender) == app && api::number_of(app).is_some()) {
        Ok(())
    } else {
        Err(Error::new(
            "an app's plugin is answered for its own app: the app is the one whose plugin calls",
        ))
    }
}

/// The answer from what the chain says and what the two tables hold, and
/// the rows to remember.
fn decided(
    account: &Who,
    app: Named<'_>,
    read: &AccountRead,
    held: Option<&Remembered>,
    held_app: Option<&RememberedApp>,
) -> Result<(KeyOf, Option<Remembered>, Option<RememberedApp>)> {
    let called = account.name()?;
    let no = |why: api::NoKeys| Error::new(format!("{called}'s published key: {why}"));
    let whom = Named {
        number: account.number,
        text: called,
    };
    let (base, remember) = api::decide(whom, app, read, held).map_err(no)?;
    let (answer, remember_app) =
        api::decide_app(account.number, app.number, base, read, held_app).map_err(no)?;
    Ok((answer, remember, remember_app))
}

/// The app's row as this device holds it for `decide_app`, by the two numbers (`key`): the one it remembered, else
/// the account's own answer in use (`api::held_app`). And whether it is the remembered row (false: the answer, or
/// nothing).
async fn held_app_of(
    key: &picture::Noted,
    read: &AccountRead,
) -> Result<(Option<RememberedApp>, Option<RememberedApp>)> {
    let row = Table::<RememberedApp>::new().get(key).await?;
    let answer = Table::<api::RememberedAnswer>::new().get(key).await?;
    Ok((api::held_app(read, row.clone(), answer.as_ref()), row))
}

/// THE APP WHOSE ASKS ARE COUNTED for what one app makes the device remember: the app whose plugin or view calls.
/// That is `app` itself (`asked_about` answers an app about its own app only), unless the caller is the directory's
/// own view, which asks about any app and is counted as the directory.
fn asker(app: Named<'_>) -> AccountNumber {
    if is_own_view(&host::sender()) {
        SERVICE_NUMBER
    } else {
        app.number
    }
}

/// THE ASK TO PUT IN A MESSAGE to `account` in `app`, where there is one to put: the one this device made for the
/// account's published key as it is now, or a new one of the vault's (the host reads the published key itself and
/// makes the random bytes). None: no vault here to make one, the host read another published key than this
/// plugin did, or the asking app has made the device remember as much as one app may.
///
/// THE VAULT'S CALL IS NAMED BY THE ACCOUNT'S NAME (`Who::name`), like the service's query: the host reads the
/// account's published key by it, and the service answers a name only. It is handed a name or it is not made.
///
/// THE ASK IS COUNTED UNDER THE APP IT IS MADE FOR: only the app's own plugin or view is given one (`key_of`), so
/// the app that asks is `app` itself.
async fn ask_for(account: &Who, app: Named<'_>, read: &AccountRead) -> Result<Option<Vec<u8>>> {
    let asks = Table::<api::AskMade>::new();
    let key = (account.number, app.number);
    let before = asks.get(&key).await?;
    if let Some(made) = before
        .as_ref()
        .filter(|made| made.first_contact == read.first_contact && made.ask.len() == api::ASK_LEN)
    {
        return Ok(Some(made.ask.clone()));
    }
    let asked = Table::<api::AskedBy>::new();
    let counted = asked.get(&app.number).await?;
    let count = counted.as_ref().map_or(0, |row| row.remembered);
    // (An ask made anew for an account whose published key changed takes the old one's place: nothing more is kept.)
    if before.is_none() && !api::may_remember(count, 1) {
        return Ok(None);
    }
    let Ok(made) = host::key_ask(account.name()?, app.text).await else {
        return Ok(None);
    };
    if made.first_contact != read.first_contact || made.ask.len() != api::ASK_LEN {
        return Ok(None);
    }
    asks.put(&api::AskMade {
        account: account.number,
        app: app.number,
        first_contact: made.first_contact,
        ask: made.ask.clone(),
    })
    .await?;
    if before.is_none() {
        asked
            .put(&api::AskedBy {
                app: app.number,
                remembered: count.saturating_add(1),
                full: counted.is_some_and(|row| row.full),
            })
            .await?;
    }
    Ok(Some(made.ask))
}

/// What a going-through of the keys that changed found ([`review`]).
pub struct Reviewed {
    /// The keys that changed, as `changed_keys` answers them: a noted key the directory could not be read for is
    /// left out.
    pub keys: ChangedKeys,
    /// The directory could not be read for a noted key: why (the first).
    pub unread: Option<String>,
}

/// The directory's word on the noted key `key`, for a going-through of the keys that changed: as this instance
/// holds it (`picture`), or read now where `look` says so or none is held. `app` is the NAME the service is asked
/// about (the directory's own for the account's own key). A word that is read is held from then on. None: it
/// could not be read; `unread` says why.
async fn word_on(
    look: Look,
    key: &picture::Noted,
    account: &Who,
    app: &str,
    unread: &mut Option<String>,
) -> Option<AccountRead> {
    if look == Look::Held {
        if let Some(read) = picture::read_of(key) {
            return Some(read);
        }
    }
    match account_now(account, app).await {
        Ok(read) => {
            picture::learned(key, &read);
            Some(read)
        }
        Err(error) => {
            picture::forget(key);
            unread.get_or_insert_with(|| error.text().to_string());
            None
        }
    }
}

/// The NAME of the account or app `number` for a going-through of the noted keys: the one the number gives back,
/// else what the host said (`said`: [`asked_names`]). None: there is no name to ask the directory by, and the
/// caller LEAVES THE NOTE AS IT IS. A text of the host's that is not a name of the number is the going-through's
/// failure (`unread`); a host that has no name for the number, or could not be asked, is not one more.
fn name_in(
    number: AccountNumber,
    said: &BTreeMap<AccountNumber, Called>,
    unread: &mut Option<String>,
) -> Option<String> {
    if let Some(name) = own_name(number) {
        return Some(name);
    }
    match said.get(&number) {
        Some(Called::Name(name)) => Some(name.clone()),
        Some(Called::Another) => {
            unread.get_or_insert_with(|| NOT_ITS_NAME.to_string());
            None
        }
        Some(Called::Unnamed) | None => None,
    }
}

/// What the host says the accounts of `numbers` are called, for a going-through of the noted keys. Where it
/// cannot be asked, that is the going-through's failure (`unread`: the first reason), and nothing is said of them.
async fn names_for(
    numbers: impl IntoIterator<Item = AccountNumber>,
    unread: &mut Option<String>,
) -> BTreeMap<AccountNumber, Called> {
    match asked_names(numbers).await {
        Ok(said) => said,
        Err(error) => {
            unread.get_or_insert_with(|| error.text().to_string());
            BTreeMap::new()
        }
    }
}

/// THE KEYS THAT CHANGED, from the plugin's tables on this device and the directory's word on each noted key:
/// what `changed_keys` answers and what the live field `changedKeys` is made from, by the same rules. A noted key
/// that is no longer one that changed is dropped from the table here, AND ONLY BY WHAT THE DIRECTORY ANSWERED
/// ABOUT ITS ACCOUNT: a note whose account the directory could not be asked about stays.
///
/// A row holds numbers. A NAME is needed to ask the directory and to say the key to a person: a number that does
/// not give its own name back (a hashed account) is named by the host, IN ONE CALL FOR EVERY PAGE OF ROWS.
pub async fn review(look: Look) -> Result<Reviewed> {
    let mut unread = None;
    // THE APPS THAT ARE FULL: a changed key among what they asked about since would not be shown.
    let mut full_apps = Vec::new();
    let asked = Table::<api::AskedBy>::new();
    let mut page = Page::first(psibase_client_plugin::page::MAX_PAGE);
    'apps: loop {
        let rows = asked.range(page).await?;
        for row in rows
            .edges
            .iter()
            .map(|edge| &edge.node)
            .filter(|row| row.full)
        {
            if full_apps.len() >= api::MAX_FULL_SAID {
                break 'apps;
            }
            full_apps.push(row.app);
        }
        if !rows.page_info.has_next_page {
            break;
        }
        page = Page::after(
            psibase_client_plugin::page::MAX_PAGE,
            rows.page_info.end_cursor.clone(),
        );
    }
    // (An app is said by its name. One the host has no name for is said by the text of its number: it is full all
    // the same.)
    let said = names_for(full_apps.iter().copied(), &mut unread).await;
    let full: Vec<String> = full_apps
        .iter()
        .map(|app| name_in(*app, &said, &mut unread).unwrap_or_else(|| app.text()))
        .collect();
    let answer = |keys: Vec<Changed>, more: bool| ChangedKeys {
        keys,
        more,
        full: full.clone(),
    };
    // FROM THE TABLE OF WHAT `key_of` FOUND CHANGED, every row of it: however many keys the device
    // remembers, none that changed is left out. Each is checked against the directory's word on it (`word_on`).
    let seen = Table::<api::ChangedSeen>::new();
    let mut found = Vec::new();
    let mut rows_seen = BTreeSet::new();
    let mut page = Page::first(psibase_client_plugin::page::MAX_PAGE);
    loop {
        let rows = seen.range(page).await?;
        // THE NAMES OF THIS PAGE'S HASHED ACCOUNTS AND APPS: one call of the host for the list, never one a row.
        let said = names_for(
            rows.edges
                .iter()
                .flat_map(|edge| [edge.node.account, edge.node.app]),
            &mut unread,
        )
        .await;
        for row in rows.edges.iter().map(|edge| &edge.node) {
            // (One more than is listed was found in the table: said, not hidden.)
            if found.len() >= api::MAX_REVIEWED {
                return Ok(Reviewed {
                    keys: answer(found, true),
                    unread,
                });
            }
            // (A row is kept by its account's number, and the app's: no text of either is read here.)
            let key = (row.account, row.app);
            rows_seen.insert(key);
            // WHAT THE ACCOUNT IS CALLED is the host's to say for a hashed account. WHERE THE HOST HAS NO NAME FOR
            // IT, OR CANNOT BE ASKED NOW, THE NOTE IS LEFT AS IT IS and nothing is said of it: the directory is
            // asked by name, so it was not asked, and only its answer about the account erases a note.
            let Some(called) = name_in(row.account, &said, &mut unread) else {
                continue;
            };
            let who = Who {
                number: row.account,
                name: Some(called.clone()),
            };
            let held = Table::<Remembered>::new().get(&who.number).await?;
            if row.app == NO_APP {
                // (An account that cannot be read now is left as it is: nothing is said of it.)
                let Some(read) = word_on(look, &key, &who, api::SERVICE, &mut unread).await else {
                    continue;
                };
                let (whom, directory) = (
                    Named {
                        number: who.number,
                        text: &called,
                    },
                    Named {
                        number: SERVICE_NUMBER,
                        text: api::SERVICE,
                    },
                );
                match (api::decide(whom, directory, &read, held.as_ref()), held) {
                    (Ok((answer, _)), Some(held)) if answer.state == key_state::CHANGED => found
                        .push(Changed {
                            account: called,
                            app: String::new(),
                            was: api::fingerprint(&held.first_contact),
                            now: api::fingerprint(&read.first_contact),
                            answer: false,
                        }),
                    // The chain holds the remembered key again (or it was adopted): no longer one that changed.
                    (Ok(_), _) => {
                        seen.erase(&key).await?;
                        picture::forget(&key);
                    }
                    _ => {}
                }
                continue;
            }
            // (The app is asked about, and said, by its NAME: as for the account.)
            let Some(app_name) = name_in(row.app, &said, &mut unread) else {
                continue;
            };
            let app = Named {
                number: row.app,
                text: &app_name,
            };
            let Some(read) = word_on(look, &key, &who, app.text, &mut unread).await else {
                continue;
            };
            let held_app = held_app_of(&key, &read).await?.0;
            // THE ACCOUNT'S OWN ANSWER THAT DIFFERS from the key in use (`key_reply`): listed while it is of the
            // published key the chain holds; one of another published key is dropped.
            let differing = Table::<api::DifferingAnswer>::new();
            if let Some(other) = differing.get(&key).await? {
                if read.state == key_state::KEY && other.first_contact == read.first_contact {
                    let child = api::first_contact_child(&read.first_contact, app.number)
                        .map(|key| key.to_vec())
                        .unwrap_or_default();
                    let was = if read.kind != 0 {
                        read.key.clone()
                    } else {
                        held_app.as_ref().map_or(child, |held| held.key.clone())
                    };
                    found.push(Changed {
                        account: called,
                        app: app_name,
                        was: api::fingerprint(&was),
                        now: api::fingerprint(&other.key),
                        answer: true,
                    });
                    continue;
                }
                if read.state == key_state::KEY {
                    differing.erase(&key).await?;
                }
            }
            match (
                decided(&who, app, &read, held.as_ref(), held_app.as_ref()),
                held_app,
            ) {
                (Ok((answer, _, _)), Some(held_app))
                    if answer.state == key_state::CHANGED && answer.changed == 2 =>
                {
                    found.push(Changed {
                        account: called,
                        app: app_name,
                        was: api::fingerprint(&held_app.key),
                        now: api::fingerprint(&read.key),
                        answer: false,
                    })
                }
                // (The ACCOUNT's key changed since: that is another row's, written when `key_of` next finds it.)
                (Ok((answer, _, _)), _) if answer.state == key_state::CHANGED => {}
                (Ok(_), _) => {
                    seen.erase(&key).await?;
                    picture::forget(&key);
                }
                _ => {}
            }
        }
        if !rows.page_info.has_next_page {
            // (The whole table was gone through: nothing is held of a key that is not in it.)
            picture::only(&rows_seen);
            return Ok(Reviewed {
                keys: answer(found, false),
                unread,
            });
        }
        page = Page::after(
            psibase_client_plugin::page::MAX_PAGE,
            rows.page_info.end_cursor.clone(),
        );
    }
}

/// One answer of a live query: the query run over what the plugin holds, once what it selects is held.
async fn evaluate(query: &[u8], reader: &picture::Reader) -> Result<Live> {
    let user = host::user();
    // (Nobody is signed in: nothing is asked, and each field says so.)
    if !user.is_empty() {
        let opened = reader.just_opened();
        if opened {
            let (changed, published) = query::selects(query);
            reader.selects(changed, published);
        }
        if reader.changed() {
            picture::changed_current(opened).await;
        }
        if reader.published() {
            picture::published_current(opened).await;
        }
    }
    let root = query::Root {
        user,
        changed: picture::changed_held(),
        published: picture::published_held(),
    };
    let answer = psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default());
    Ok(Live {
        // (The block the published keys are as of; the keys that changed are this device's, of no block.)
        block: if reader.published() {
            picture::as_of()
        } else {
            0
        },
        // (A live query changes nothing: nothing is shown ahead of the chain.)
        pending: false,
        // (Whether the directory's events come is a matter of the published keys. The keys that changed are kept
        // current by this instance's own writes.)
        followed: !reader.published() || picture::followed(),
        answer,
    })
}

impl KeyRoots {
    /// An answer that came beside a message from `account` in `app` (see `key_reply`). The app is the one whose
    /// plugin calls, so what is remembered here counts as its own.
    async fn take(&self, account: &Who, app: Named<'_>, bytes: &[u8]) -> Result<()> {
        let key = (account.number, app.number);
        let Some(made) = Table::<api::AskMade>::new().get(&key).await? else {
            return Ok(());
        };
        if !api::answers(&made.ask, bytes) {
            return Ok(());
        }
        let (answers, differing) = (
            Table::<api::RememberedAnswer>::new(),
            Table::<api::DifferingAnswer>::new(),
        );
        let (held_answer, held_other) = (answers.get(&key).await?, differing.get(&key).await?);
        let dismissed = Table::<api::DismissedAnswer>::new().get(&key).await?;
        if held_answer.as_ref().is_some_and(|a| a.answer == bytes)
            || held_other.as_ref().is_some_and(|d| d.answer == bytes)
            || dismissed.as_ref().is_some_and(|d| d.answer == bytes)
        {
            return Ok(());
        }
        // (Only under the account's published key that this device uses: a changed one is the panel's matter first.)
        let read = account_now(account, app.text).await?;
        let held = Table::<Remembered>::new().get(&account.number).await?;
        if read.state != key_state::KEY
            || made.first_contact != read.first_contact
            || !held.is_some_and(|held| held.first_contact == read.first_contact)
        {
            return Ok(());
        }
        // (The vault's call is named by the account's NAME, like the service's query: a name, or it is not made.
        // An account the host has no name for does not come this far: `account_now` failed for it above.)
        let opened =
            host::key_answer_open(account.name()?, app.text, made.ask.clone(), bytes.to_vec())
                .await?;
        if !opened.opened || opened.first_contact != read.first_contact {
            return Ok(());
        }
        let row = Table::<RememberedApp>::new().get(&key).await?;
        match api::take_answer(
            account.number,
            app.number,
            &read,
            row.as_ref(),
            held_answer.as_ref(),
            opened.kind,
            &opened.key,
            bytes,
        ) {
            api::Taken::Nothing => {}
            api::Taken::Remember(answer) => {
                // (Within what one app makes the device remember; past it the sender stays on the child.)
                let asked = Table::<api::AskedBy>::new();
                let counted = asked.get(&app.number).await?;
                let count = counted.as_ref().map_or(0, |row| row.remembered);
                if held_answer.is_some() || api::may_remember(count, 1) {
                    answers.put(&answer).await?;
                    // (The key in use for the app is another: what a noted key of it "was".)
                    picture::wrote_of(&key);
                    if held_answer.is_none() {
                        asked
                            .put(&api::AskedBy {
                                app: app.number,
                                remembered: count.saturating_add(1),
                                full: counted.is_some_and(|row| row.full),
                            })
                            .await?;
                    }
                }
            }
            // (The key the person dismissed, said again in other bytes: not listed again.)
            api::Taken::Differs(other) if dismissed.as_ref().is_some_and(|d| d.is(&other)) => {}
            api::Taken::Differs(other) => {
                differing.put(&other).await?;
                Table::<api::ChangedSeen>::new()
                    .put(&api::ChangedSeen {
                        account: account.number,
                        app: app.number,
                    })
                    .await?;
                // THE OPEN LIVE QUERIES ARE ANSWERED AGAIN, from the tables and the word just read.
                picture::noted(key, &read);
                picture::wrote();
            }
        }
        Ok(())
    }

    /// The person is asked about the key that changed (see `review_key`); true: they said to use the new one, and
    /// it is the one remembered.
    async fn reviewed(&self, account: &Who, app: Named<'_>, read: &AccountRead) -> Result<bool> {
        let (accounts, apps) = (Table::<Remembered>::new(), Table::<RememberedApp>::new());
        let (held, (held_app, held_row)) = (
            accounts.get(&account.number).await?,
            held_app_of(&(account.number, app.number), read).await?,
        );
        let (answer, _, _) = decided(account, app, read, held.as_ref(), held_app.as_ref())?;
        if answer.state != key_state::CHANGED {
            return Ok(false);
        }
        // (Over the very row the person was shown the fingerprint of, or not at all.)
        match (answer.changed, held, held_app) {
            (1, Some(held), _) => {
                let Some(row) = api::adopted(account.number, read) else {
                    return Ok(false);
                };
                Ok(host::ask(changed_question(
                    account.name()?,
                    "",
                    &held.first_contact,
                    &read.first_contact,
                ))
                .await?
                    == 1
                    && accounts.put_if(&row, Some(&held)).await?)
            }
            (2, _, Some(held)) => {
                let Some(row) = api::adopted_app(account.number, app.number, read) else {
                    return Ok(false);
                };
                // (Over the remembered row; or, where the key in use was the account's own answer, as a first row.)
                Ok(host::ask(changed_question(
                    account.name()?,
                    app.text,
                    &held.key,
                    &read.key,
                ))
                .await?
                    == 1
                    && apps.put_if(&row, held_row.as_ref()).await?)
            }
            _ => Ok(false),
        }
    }
}

impl ApiHandler for KeyRoots {
    async fn key_of(&self, account: String, app: String) -> Result<KeyOf> {
        // WHO MAY ASK, FIRST. (For an app's plugin this check reads the app's text already: against the app whose
        // plugin calls, and as an app's name.)
        asked_about(&app)?;
        // SOMEBODY IS SIGNED IN: asked here, before a text is read to its number at the edge and before the host is
        // asked for a name.
        signed_in()?;
        // THE CALL'S EDGE: the account, whichever of its texts the app's plugin handed over, and the app, are read
        // to their numbers here, once. Everything below is by the two numbers; no text of either is read again.
        // BOTH TEXTS ARE READ BEFORE ANYBODY IS ASKED ANYTHING: a call refused for either has not had the host
        // asked what the account is called. THEN THE NAME (`named`), which for the text of a number the host says.
        let (at, app) = (account_at(&account)?, app_at(&app)?);
        let who = named(at).await?;
        let read = account_now(&who, app.text).await?;
        let (accounts, apps) = (Table::<Remembered>::new(), Table::<RememberedApp>::new());
        let key = (who.number, app.number);
        let (mut answer, remember, remember_app) = decided(
            &who,
            app,
            &read,
            accounts.get(&who.number).await?.as_ref(),
            held_app_of(&key, &read).await?.0.as_ref(),
        )?;
        let by = asker(app);
        // WHAT ONE APP CAN MAKE THE DEVICE REMEMBER IS BOUNDED (`MAX_REMEMBERED_BY_APP`): past it the answer is
        // the same and nothing new is remembered for that app's asks.
        let more = remember.is_some() as u32 + remember_app.is_some() as u32;
        if more > 0 {
            let asked = Table::<api::AskedBy>::new();
            let before = asked.get(&by).await?;
            let count = before.as_ref().map_or(0, |row| row.remembered);
            // PAST THE BOUND THE ANSWER SAYS SO, and the app is noted as full for the account's panel.
            answer = api::capped(answer, count, more);
            if answer.unremembered && !before.as_ref().is_some_and(|row| row.full) {
                asked
                    .put(&api::AskedBy {
                        app: by,
                        remembered: count,
                        full: true,
                    })
                    .await?;
                // (The app is said as full from now on.)
                picture::wrote();
            }
            if api::may_remember(count, more) {
                // (Only where nothing was remembered: another task that remembered one meanwhile is not written
                // over, and the answer is made again from what it wrote.)
                let mut again = false;
                let mut put = 0;
                if let Some(row) = remember {
                    let done = accounts.put_if(&row, None).await?;
                    again |= !done;
                    put += done as u32;
                }
                if let Some(row) = remember_app {
                    let done = apps.put_if(&row, None).await?;
                    again |= !done;
                    put += done as u32;
                }
                if put > 0 {
                    asked
                        .put(&api::AskedBy {
                            app: by,
                            remembered: count.saturating_add(put),
                            full: false,
                        })
                        .await?;
                    if before.as_ref().is_some_and(|row| row.full) {
                        picture::wrote();
                    }
                }
                if again {
                    answer = KeyOf {
                        unremembered: answer.unremembered,
                        ..decided(
                            &who,
                            app,
                            &read,
                            accounts.get(&who.number).await?.as_ref(),
                            held_app_of(&key, &read).await?.0.as_ref(),
                        )?
                        .0
                    };
                }
            }
        }
        // THE THIRD BRANCH: the account's own answer about the app, where the app has no published row; and an
        // answer that differs from the key in use, which is shown and not adopted.
        answer = api::decide_answer(
            answer,
            &read,
            Table::<api::RememberedAnswer>::new()
                .get(&key)
                .await?
                .as_ref(),
            Table::<api::DifferingAnswer>::new()
                .get(&key)
                .await?
                .as_ref(),
        );
        // A KEY THAT CHANGED is noted where the account's panel lists from (`changed_keys`).
        if answer.state == key_state::CHANGED {
            // (The account's own key is noted with NO APP in the app's place: the number no app has.)
            let seen = api::ChangedSeen {
                account: who.number,
                app: if answer.changed == api::changed::ACCOUNT {
                    NO_APP
                } else {
                    app.number
                },
            };
            Table::<api::ChangedSeen>::new().put(&seen).await?;
            // THE OPEN LIVE QUERIES ARE ANSWERED AGAIN, from the tables and the word just read: no read of the
            // node is made for it.
            picture::noted((seen.account, seen.app), &read);
        }
        // (The word just read is also the newest on a key that is noted already: one that is as remembered again
        // leaves the list.)
        picture::looked(&(who.number, NO_APP), &read);
        picture::looked(&key, &read);
        // THE ASK rides while the key is the first-contact child: for the app whose plugin asks about its own app,
        // about somebody else (by number: the user's name and the text handed over may be two texts of one account;
        // the user's number is the kit's to say, `rt::user_number`, and no text is read for it here).
        // (The directory's own view, asking about an app, is given none: WHATEVER APP IT NAMES, ITS OWN AMONG THEM.
        // It is told by who sent the request, as `own_view` tells it, and not by the number its asks are counted
        // under, which is the number of the app `key-roots` too. Anybody else who came this far is an app's plugin
        // or view asking about its own app: `asked_about`.)
        if answer.state == key_state::KEY
            && answer.kind == api::key_kind::FIRST_CONTACT
            && !is_own_view(&host::sender())
            && rt::user_number() != who.number
        {
            answer.ask = ask_for(&who, app, &read).await?;
        }
        // WHAT THIS DEVICE HELD BEFORE IS THE PERSON'S TO SEE, in their account's panel: an app's plugin or view
        // is told neither the block a key was first read at nor the key that was used before. (The account's key
        // is remembered once for every app: either would tell an app that the person dealt with the account in
        // another app, and since when. `changed` it IS told: that is what stops it sealing to a changed key.)
        if !is_own_view(&host::sender()) {
            answer.block = 0;
            answer.was = Vec::new();
        }
        // (The answer names the account by the text it was asked under, as it always did.)
        answer.account = account;
        Ok(answer)
    }

    async fn key_reply(
        &self,
        account: String,
        app: String,
        ask: Option<Vec<u8>>,
        answer: Option<Vec<u8>>,
    ) -> Result<Option<Vec<u8>>> {
        // WHO MAY ASK, FIRST, as in `key_of` and `review_key`: a plugin that names another app than its own is told
        // so whether or not somebody is signed in. THE DIRECTORY'S OWN VIEW IS NO APP'S PLUGIN, whatever app it
        // names: its address reads as the app `key-roots`, so it is told apart by who sent the request, as `key_of`
        // tells it, and is refused in the same words.
        let sender = host::sender();
        let Some(app) = Named::app(&app)
            .filter(|app| !is_own_view(&sender) && api::asking_app(&sender) == app.text)
        else {
            return Err(Error::new("an app hands over what came in its own messages: the app is the one whose plugin calls"));
        };
        // THEN THAT SOMEBODY IS SIGNED IN, before the account's text is read to its number.
        signed_in()?;
        // THE CALL'S EDGE: the account's text is read to its number here, once.
        let account = account_at(&account)?;
        // (By number: the user's name and the text handed over may be two texts of one account.)
        if account.number == rt::user_number() {
            return Ok(None);
        }
        // THE NAME, for the vault's two calls and the service's query, which take a name.
        let who = named(account).await?;
        // THE ANSWER THAT CAME: taken to the vault only where this device made the ask it names, for the published
        // key the chain holds now, and only where these very bytes were not opened before. Whatever is wrong with
        // it, nothing is said and nothing changes. (An account the host has no name for: the directory cannot be
        // asked about it, so `take` ends there, before the vault.)
        if let Some(bytes) = answer {
            let _ = self.take(&who, app, &bytes).await;
        }
        // THE ASK THAT CAME: this account's vault's answer, to ride the message the person is sending now. The
        // host refuses where the user holds the app's key removed, outside a call the app's page began, or too
        // often: then there is nothing to put. THE VAULT IS HANDED THE ACCOUNT'S NAME OR NOTHING: where the host
        // has no name for the account the call is not made (never under the text of the number), and there is
        // nothing to put either.
        match (ask, &who.name) {
            (Some(ask), Some(name)) if ask.len() == api::ASK_LEN => {
                Ok(host::key_answer(name, app.text, ask)
                    .await
                    .ok()
                    .filter(|made| api::ANSWER_LENS.contains(&made.len())))
            }
            _ => Ok(None),
        }
    }

    async fn review_key(&self, account: String, app: String) -> Result<bool> {
        asked_about(&app)?;
        // (Sign-in, then the call's edge, in the order of `key_of`: both texts before the name.)
        signed_in()?;
        let (at, app) = (account_at(&account)?, app_at(&app)?);
        let who = named(at).await?;
        let read = account_now(&who, app.text).await?;
        picture::looked(&(who.number, NO_APP), &read);
        picture::looked(&(who.number, app.number), &read);
        let adopted = self.reviewed(&who, app, &read).await?;
        if adopted {
            // (The key is the one remembered now: it leaves the list.)
            picture::wrote();
        }
        Ok(adopted)
    }

    async fn changed_keys(&self) -> Result<ChangedKeys> {
        own_view()?;
        // (Every noted key is read now, as ever. What is found is also what the open live queries say from now on.)
        let number = picture::begin();
        let found = review(Look::Fresh).await;
        picture::made(number, &found);
        Ok(found?.keys)
    }

    async fn adopt_key(&self, account: String, app: String, now: String) -> Result<bool> {
        own_view()?;
        // SOMEBODY IS SIGNED IN: asked here, BEFORE ANY TABLE IS READ, as in every call that reads one. (The
        // tables are the signed-in account's.)
        signed_in()?;
        // THE CALL'S EDGE: the account's text is read to its number here, once.
        let account = account_at(&account)?;
        let (seen, adopted) = if app.is_empty() {
            // (The account's own key. What is remembered of it is found by the number: where there is nothing,
            // nobody is asked for a name.)
            let seen = (account.number, NO_APP);
            let Some(held) = Table::<Remembered>::new().get(&account.number).await? else {
                return Ok(false);
            };
            let who = named(account).await?;
            let read = account_now(&who, api::SERVICE).await?;
            // (A key that moved on again is listed with the fingerprint it has now.)
            picture::looked(&seen, &read);
            let Some(row) = api::adopted(who.number, &read).filter(|row| {
                row.first_contact != held.first_contact
                    && api::fingerprint(&row.first_contact) == now
            }) else {
                return Ok(false);
            };
            (
                seen,
                Table::<Remembered>::new().put_if(&row, Some(&held)).await?,
            )
        } else {
            let app = app_at(&app)?;
            let seen = (account.number, app.number);
            let who = named(account).await?;
            let read = account_now(&who, app.text).await?;
            picture::looked(&seen, &read);
            let (differing, answers, apps) = (
                Table::<api::DifferingAnswer>::new(),
                Table::<api::RememberedAnswer>::new(),
                Table::<RememberedApp>::new(),
            );
            // THE ACCOUNT'S OWN ANSWER THAT DIFFERED, where that is the key the person was shown: it is the key in
            // use from now on, and what this device remembered of a row before it is forgotten (the person chose).
            if let Some(other) = differing.get(&seen).await?.filter(|other| {
                read.state == key_state::KEY
                    && other.first_contact == read.first_contact
                    && api::fingerprint(&other.key) == now
            }) {
                answers.put(&other.clone().into()).await?;
                apps.erase(&seen).await?;
                differing.erase(&seen).await?;
                Table::<api::ChangedSeen>::new().erase(&seen).await?;
                // THE OPEN LIVE QUERIES ARE ANSWERED AGAIN, without the key.
                picture::forget(&seen);
                picture::wrote();
                return Ok(true);
            }
            let (held, held_row) = held_app_of(&seen, &read).await?;
            let Some(held) = held else { return Ok(false) };
            let Some(row) = api::adopted_app(who.number, app.number, &read).filter(|row| {
                (row.kind, &row.key) != (held.kind, &held.key) && api::fingerprint(&row.key) == now
            }) else {
                return Ok(false);
            };
            // (Over the remembered row; or, where the key in use was the account's own answer, as a first row.)
            (seen, apps.put_if(&row, held_row.as_ref()).await?)
        };
        if adopted {
            Table::<api::ChangedSeen>::new().erase(&seen).await?;
            // THE OPEN LIVE QUERIES ARE ANSWERED AGAIN, without the key.
            picture::forget(&seen);
            picture::wrote();
        }
        Ok(adopted)
    }

    async fn dismiss_key(&self, account: String, app: String, now: String) -> Result<bool> {
        own_view()?;
        // SOMEBODY IS SIGNED IN: asked here, before any table is read, as in `adopt_key`.
        signed_in()?;
        // THE CALL'S EDGE, as in `adopt_key`: the account's text and the app's are read to their numbers here,
        // once. THE EMPTY APP TEXT IS THE ACCOUNT'S OWN KEY, as there: a key the chain holds, which cannot be
        // dismissed (only an account's own answer can), so there is nothing to dismiss. ANY OTHER TEXT THAT IS NO
        // APP'S NAME IS REFUSED, in the words every call has for it.
        // (The answer that differs is found by the two numbers: no name is needed, and nobody is asked for one.)
        let account = account_at(&account)?;
        if app.is_empty() {
            return Ok(false);
        }
        let app = app_at(&app)?;
        let key = (account.number, app.number);
        let differing = Table::<api::DifferingAnswer>::new();
        // (The very answer the person was shown the fingerprint of, or nothing.)
        let Some(other) = differing
            .get(&key)
            .await?
            .filter(|other| api::fingerprint(&other.key) == now)
        else {
            return Ok(false);
        };
        Table::<api::DismissedAnswer>::new()
            .put(&other.into())
            .await?;
        differing.erase(&key).await?;
        // (The note that something changed here goes when `changed_keys` next finds nothing that did: the app's
        // published row may have changed as well, and that is still listed.)
        // THE OPEN LIVE QUERIES ARE ANSWERED AGAIN, without the answer.
        picture::wrote();
        Ok(true)
    }

    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn roots_of(&self, accounts: Vec<String>) -> Result<Vec<Entry>> {
        signed_in()?;
        if accounts.is_empty() {
            return Ok(Vec::new());
        }
        if accounts.len() > api::MAX_ACCOUNTS {
            return Err(Error::new(format!(
                "at most {} accounts",
                api::MAX_ACCOUNTS
            )));
        }
        // THE SERVICE IS ASKED BY NAME, as for `key_of`. Each entry names its account by the text it was asked
        // under. IN THIS LIST an account the host has no name for is an entry that says "no account", and is not
        // asked about: the others of the list are answered all the same. That is this call's own rule, and no word
        // of the directory's is made by it: nothing on the device is noted, held or erased by `roots_of`. (The
        // calls about ONE account fail where the host has no name for it: `account_now`.)
        let names: Vec<Option<String>> = {
            // THE CALL'S EDGE: each text is read to its number here, once.
            let mut edge = Vec::with_capacity(accounts.len());
            for account in &accounts {
                edge.push(account_at(account)?);
            }
            // ONE CALL OF THE HOST for the names of all that were handed over as the text of a number, never one
            // for each. (A name is taken as it is: see `named`.)
            let said = asked_names(
                edge.iter()
                    .filter(|account| !account.is_name())
                    .map(|account| account.number),
            )
            .await?;
            let mut names = Vec::with_capacity(edge.len());
            for account in &edge {
                names.push(if account.is_name() {
                    Some(account.text.to_string())
                } else {
                    match said.get(&account.number) {
                        Some(Called::Name(name)) => Some(name.clone()),
                        Some(Called::Unnamed) | None => None,
                        Some(Called::Another) => return Err(Error::new(NOT_ITS_NAME)),
                    }
                });
            }
            names
        };
        let asked: Vec<String> = names.iter().flatten().cloned().collect();
        let mut read = if asked.is_empty() {
            Vec::new()
        } else {
            read_answer(&asked, &host::query(query_text(&asked)?).await?)?
        }
        .into_iter();
        Ok(accounts
            .into_iter()
            .zip(names)
            .map(|(account, name)| match name.and_then(|_| read.next()) {
                Some(entry) => Entry { account, ..entry },
                None => Entry {
                    account,
                    state: state::NO_ACCOUNT,
                    ..Entry::default()
                },
            })
            .collect())
    }

    async fn live(&self, query: Vec<u8>) -> Result<Live> {
        own_view_only()?;
        // (Withdrawn: this task is dropped where it waits, and the reader with it.)
        let reader = picture::Reader::open();
        let changed = picture::changed();
        psibase_client_plugin::live::serve(&changed, || evaluate(&query, &reader)).await
    }

    async fn refresh(&self) -> Result<()> {
        own_view_only()?;
        signed_in()?;
        picture::refresh().await;
        Ok(())
    }
}

psibase_client_plugin::export! {
    contract: 4,
    interfaces: [api::api::Tag],
    tables: [Remembered, RememberedApp, api::ChangedSeen, api::AskedBy, api::RememberedAnswer, api::DifferingAnswer, api::AskMade, api::DismissedAnswer],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&KeyRoots, &m.method, &m.body).await
    },
}

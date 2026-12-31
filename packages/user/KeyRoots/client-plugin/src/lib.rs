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
//! (`review_key`, which is asked by the same two and nobody else). What an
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
    key_state, state, AccountRead, ApiHandler, Changed, ChangedKeys, Entry, KeyOf, Remembered,
    RememberedApp,
};
use picture::Look;
use psibase_client_plugin::names::AccountNumber;
use psibase_client_plugin::page::Page;
use psibase_client_plugin::table::Table;
use psibase_client_plugin::{host, kind, live::Live, Error, Result};
use std::collections::BTreeSet;

struct KeyRoots;

/// AN ACCOUNT AS THE PLUGIN WORKS WITH IT, whichever of its texts it was
/// named by (its name, or for a hashed account the text of its number,
/// `#...`): the NUMBER.
pub struct Who {
    number: u64,
    /// The text of the number (`api::account_text`): WHAT EVERY ROW ON THE
    /// DEVICE IS KEPT BY, so that what is remembered of an account is found
    /// whichever text it is asked about by.
    key: String,
    /// The name the directory's service is asked by: it takes an account's
    /// registered name and no other text, and checks a hashed name against
    /// the registry. The text itself where that is a name; for the text of a
    /// hashed number, what the host says the account is called. None: the
    /// host has no name for the number.
    name: Option<String>,
}

impl Who {
    /// What the account is called, to word something for a person and to
    /// name it to the host's vault calls: its name, or where the host has
    /// none the text of its number.
    fn called(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.key)
    }
}

fn not_an_account(text: &str) -> Error {
    Error::new(format!("{text:?} is not an account name"))
}

/// The account `text` is of. Refused: what is no account's text, and a
/// numbered account.
///
/// A NAME is taken as it is, and nothing is asked: the service refuses a
/// hashed name that is not the registered spelling. FOR THE TEXT OF A
/// HASHED NUMBER the host is asked what the account is called
/// (`host::account_names`; the host keeps what it read, so this plugin
/// keeps nothing). A name the host gives is believed ONLY WHERE IT IS A
/// NAME OF THIS NUMBER: the service would answer another account's name
/// with that other account's key, and rightly.
async fn who_is(text: &str) -> Result<Who> {
    let Some(number) = api::account_of(text) else {
        return Err(not_an_account(text));
    };
    let key = api::account_text(number);
    if api::number_of(text).is_some() {
        return Ok(Who {
            number,
            key,
            name: Some(text.to_string()),
        });
    }
    let said = match host::account_names(vec![AccountNumber::new(number)]).await {
        Ok(names) => names.into_iter().next(),
        // (A host without the call: the text of the number is all there is.)
        Err(error) if error.is_unknown_method() => None,
        Err(error) => return Err(error),
    };
    let name = match said {
        // (No stored spelling: the host answers the text of the number.)
        None => None,
        Some(name) if name == key => None,
        Some(name) if api::number_of(&name) == Some(number) => Some(name),
        Some(_) => {
            return Err(Error::new(
                "what the host said is not what the account is called",
            ))
        }
    };
    Ok(Who { number, key, name })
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
/// names are checked to be names before they are written into the text.
pub fn account_query(account: &str, app: &str) -> Result<String> {
    if api::number_of(account).is_none() {
        return Err(Error::new(format!("{account:?} is not an account name")));
    }
    if api::number_of(app).is_none() {
        return Err(Error::new(format!("{app:?} is not an app's name")));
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
/// The service is asked by the account's NAME. An account the host has no
/// name for is NO ACCOUNT, which is what the service says of a name nobody
/// has: nothing is asked, and no other text is tried.
async fn account_now(account: &Who, app: &str) -> Result<AccountRead> {
    if host::user().is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    let Some(name) = &account.name else {
        if api::number_of(app).is_none() {
            return Err(Error::new(format!("{app:?} is not an app's name")));
        }
        return Ok(AccountRead {
            state: key_state::NO_ACCOUNT,
            ..AccountRead::default()
        });
    };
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
    app: &str,
    read: &AccountRead,
    held: Option<&Remembered>,
    held_app: Option<&RememberedApp>,
) -> Result<(KeyOf, Option<Remembered>, Option<RememberedApp>)> {
    let no = |why: api::NoKeys| Error::new(format!("{}'s published key: {why}", account.called()));
    let (base, remember) = api::decide(&account.key, app, read, held).map_err(no)?;
    let (answer, remember_app) = api::decide_app(base, read, held_app).map_err(no)?;
    Ok((answer, remember, remember_app))
}

/// The app's row as this device holds it for `decide_app`: the one it remembered, else the account's own answer
/// in use (`api::held_app`). And whether it is the remembered row (false: the answer, or nothing).
async fn held_app_of(
    account: &Who,
    app: &str,
    read: &AccountRead,
) -> Result<(Option<RememberedApp>, Option<RememberedApp>)> {
    let key = (account.key.clone(), app.to_string());
    let row = Table::<RememberedApp>::new().get(&key).await?;
    let answer = Table::<api::RememberedAnswer>::new().get(&key).await?;
    Ok((api::held_app(read, row.clone(), answer.as_ref()), row))
}

/// THE ASK TO PUT IN A MESSAGE to `account` in `app`, where there is one to put: the one this device made for the
/// account's published key as it is now, or a new one of the vault's (the host reads the published key itself and
/// makes the random bytes). None: no vault here to make one, the host read another published key than this
/// plugin did, or the asking app has made the device remember as much as one app may.
async fn ask_for(
    account: &Who,
    app: &str,
    read: &AccountRead,
    by: &str,
) -> Result<Option<Vec<u8>>> {
    let asks = Table::<api::AskMade>::new();
    let key = (account.key.clone(), app.to_string());
    let before = asks.get(&key).await?;
    if let Some(made) = before
        .as_ref()
        .filter(|made| made.first_contact == read.first_contact && made.ask.len() == api::ASK_LEN)
    {
        return Ok(Some(made.ask.clone()));
    }
    let asked = Table::<api::AskedBy>::new();
    let counted = asked.get(&by.to_string()).await?;
    let count = counted.as_ref().map_or(0, |row| row.remembered);
    // (An ask made anew for an account whose published key changed takes the old one's place: nothing more is kept.)
    if before.is_none() && !api::may_remember(count, 1) {
        return Ok(None);
    }
    let Ok(made) = host::key_ask(account.called(), app).await else {
        return Ok(None);
    };
    if made.first_contact != read.first_contact || made.ask.len() != api::ASK_LEN {
        return Ok(None);
    }
    asks.put(&api::AskMade {
        account: account.key.clone(),
        app: app.into(),
        first_contact: made.first_contact,
        ask: made.ask.clone(),
    })
    .await?;
    if before.is_none() {
        asked
            .put(&api::AskedBy {
                app: by.into(),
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

/// The directory's word on the noted key `key` (its account's own key where the app is empty), for a
/// going-through of the keys that changed: as this instance holds it (`picture`), or read now where `look` says
/// so or none is held. A word that is read is held from then on. None: it could not be read; `unread` says why.
async fn word_on(
    look: Look,
    key: &picture::Noted,
    account: &Who,
    unread: &mut Option<String>,
) -> Option<AccountRead> {
    if look == Look::Held {
        if let Some(read) = picture::read_of(key) {
            return Some(read);
        }
    }
    let app = if key.1.is_empty() {
        api::SERVICE
    } else {
        key.1.as_str()
    };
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

/// THE KEYS THAT CHANGED, from the plugin's tables on this device and the directory's word on each noted key:
/// what `changed_keys` answers and what the live field `changedKeys` is made from, by the same rules. A noted key
/// that is no longer one that changed is dropped from the table here.
pub async fn review(look: Look) -> Result<Reviewed> {
    // THE APPS THAT ARE FULL: a changed key among what they asked about since would not be shown.
    let mut full = Vec::new();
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
            if full.len() >= api::MAX_FULL_SAID {
                break 'apps;
            }
            full.push(row.app.clone());
        }
        if !rows.page_info.has_next_page {
            break;
        }
        page = Page::after(
            psibase_client_plugin::page::MAX_PAGE,
            rows.page_info.end_cursor.clone(),
        );
    }
    let answer = |keys: Vec<Changed>, more: bool| ChangedKeys {
        keys,
        more,
        full: full.clone(),
    };
    // FROM THE TABLE OF WHAT `key_of` FOUND CHANGED, every row of it: however many keys the device
    // remembers, none that changed is left out. Each is checked against the directory's word on it (`word_on`).
    let seen = Table::<api::ChangedSeen>::new();
    let mut found = Vec::new();
    let mut unread = None;
    let mut rows_seen = BTreeSet::new();
    let mut page = Page::first(psibase_client_plugin::page::MAX_PAGE);
    loop {
        let rows = seen.range(page).await?;
        for row in rows.edges.iter().map(|edge| &edge.node) {
            // (One more than is listed was found in the table: said, not hidden.)
            if found.len() >= api::MAX_REVIEWED {
                return Ok(Reviewed {
                    keys: answer(found, true),
                    unread,
                });
            }
            let key = (row.account.clone(), row.app.clone());
            rows_seen.insert(key.clone());
            // (A row is kept by the text of its account's number. What the account is CALLED is the host's to say:
            // where it cannot be asked now, the row is left as it is.)
            let who = match who_is(&row.account).await {
                Ok(who) => who,
                Err(error) => {
                    unread.get_or_insert_with(|| error.text().to_string());
                    continue;
                }
            };
            let held = Table::<Remembered>::new().get(&who.key).await?;
            if row.app.is_empty() {
                // (An account that cannot be read now is left as it is: nothing is said of it.)
                let Some(read) = word_on(look, &key, &who, &mut unread).await else {
                    continue;
                };
                match (
                    api::decide(&who.key, api::SERVICE, &read, held.as_ref()),
                    held,
                ) {
                    (Ok((answer, _)), Some(held)) if answer.state == key_state::CHANGED => found
                        .push(Changed {
                            account: who.called().to_string(),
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
            let Some(read) = word_on(look, &key, &who, &mut unread).await else {
                continue;
            };
            let held_app = held_app_of(&who, &row.app, &read).await?.0;
            // (The rows of the other tables: by the text of the account's number.)
            let own = (who.key.clone(), row.app.clone());
            // THE ACCOUNT'S OWN ANSWER THAT DIFFERS from the key in use (`key_reply`): listed while it is of the
            // published key the chain holds; one of another published key is dropped.
            let differing = Table::<api::DifferingAnswer>::new();
            if let Some(other) = differing.get(&own).await? {
                if read.state == key_state::KEY && other.first_contact == read.first_contact {
                    let child = api::first_contact_key(&read.first_contact, &row.app)
                        .map(|key| key.to_vec())
                        .unwrap_or_default();
                    let was = if read.kind != 0 {
                        read.key.clone()
                    } else {
                        held_app.as_ref().map_or(child, |held| held.key.clone())
                    };
                    found.push(Changed {
                        account: who.called().to_string(),
                        app: row.app.clone(),
                        was: api::fingerprint(&was),
                        now: api::fingerprint(&other.key),
                        answer: true,
                    });
                    continue;
                }
                if read.state == key_state::KEY {
                    differing.erase(&own).await?;
                }
            }
            match (
                decided(&who, &row.app, &read, held.as_ref(), held_app.as_ref()),
                held_app,
            ) {
                (Ok((answer, _, _)), Some(held_app))
                    if answer.state == key_state::CHANGED && answer.changed == 2 =>
                {
                    found.push(Changed {
                        account: who.called().to_string(),
                        app: row.app.clone(),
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
    /// An answer that came beside a message from `account` in `app` (see `key_reply`).
    async fn take(&self, account: &Who, app: &str, by: &str, bytes: &[u8]) -> Result<()> {
        let key = (account.key.clone(), app.to_string());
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
        let read = account_now(account, app).await?;
        let held = Table::<Remembered>::new().get(&account.key).await?;
        if read.state != key_state::KEY
            || made.first_contact != read.first_contact
            || !held.is_some_and(|held| held.first_contact == read.first_contact)
        {
            return Ok(());
        }
        let opened =
            host::key_answer_open(account.called(), app, made.ask.clone(), bytes.to_vec()).await?;
        if !opened.opened || opened.first_contact != read.first_contact {
            return Ok(());
        }
        let row = Table::<RememberedApp>::new().get(&key).await?;
        match api::take_answer(
            &account.key,
            app,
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
                let counted = asked.get(&by.to_string()).await?;
                let count = counted.as_ref().map_or(0, |row| row.remembered);
                if held_answer.is_some() || api::may_remember(count, 1) {
                    answers.put(&answer).await?;
                    // (The key in use for the app is another: what a noted key of it "was".)
                    picture::wrote_of(&key);
                    if held_answer.is_none() {
                        asked
                            .put(&api::AskedBy {
                                app: by.into(),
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
                        account: account.key.clone(),
                        app: app.into(),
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
    async fn reviewed(&self, account: &Who, app: &str, read: &AccountRead) -> Result<bool> {
        let (accounts, apps) = (Table::<Remembered>::new(), Table::<RememberedApp>::new());
        let (held, (held_app, held_row)) = (
            accounts.get(&account.key).await?,
            held_app_of(account, app, read).await?,
        );
        let (answer, _, _) = decided(account, app, &read, held.as_ref(), held_app.as_ref())?;
        if answer.state != key_state::CHANGED {
            return Ok(false);
        }
        // (Over the very row the person was shown the fingerprint of, or not at all.)
        match (answer.changed, held, held_app) {
            (1, Some(held), _) => {
                let Some(row) = api::adopted(&account.key, &read) else {
                    return Ok(false);
                };
                Ok(host::ask(changed_question(
                    account.called(),
                    "",
                    &held.first_contact,
                    &read.first_contact,
                ))
                .await?
                    == 1
                    && accounts.put_if(&row, Some(&held)).await?)
            }
            (2, _, Some(held)) => {
                let Some(row) = api::adopted_app(&account.key, app, &read) else {
                    return Ok(false);
                };
                // (Over the remembered row; or, where the key in use was the account's own answer, as a first row.)
                Ok(host::ask(changed_question(
                    account.called(),
                    app,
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
        asked_about(&app)?;
        // THE ACCOUNT, whichever of its texts the app's plugin handed over: everything below is by its number.
        let who = who_is(&account).await?;
        let read = account_now(&who, &app).await?;
        let (accounts, apps) = (Table::<Remembered>::new(), Table::<RememberedApp>::new());
        let key = (who.key.clone(), app.clone());
        let (mut answer, remember, remember_app) = decided(
            &who,
            &app,
            &read,
            accounts.get(&who.key).await?.as_ref(),
            held_app_of(&who, &app, &read).await?.0.as_ref(),
        )?;
        // WHAT ONE APP CAN MAKE THE DEVICE REMEMBER IS BOUNDED (`MAX_REMEMBERED_BY_APP`): past it the answer is
        // the same and nothing new is remembered for that app's asks.
        let more = remember.is_some() as u32 + remember_app.is_some() as u32;
        if more > 0 {
            let (asked, by) = (
                Table::<api::AskedBy>::new(),
                api::asking_app(&host::sender()).to_string(),
            );
            let before = asked.get(&by).await?;
            let count = before.as_ref().map_or(0, |row| row.remembered);
            // PAST THE BOUND THE ANSWER SAYS SO, and the app is noted as full for the account's panel.
            answer = api::capped(answer, count, more);
            if answer.unremembered && !before.as_ref().is_some_and(|row| row.full) {
                asked
                    .put(&api::AskedBy {
                        app: by.clone(),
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
                            &app,
                            &read,
                            accounts.get(&who.key).await?.as_ref(),
                            held_app_of(&who, &app, &read).await?.0.as_ref(),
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
            let seen = api::ChangedSeen {
                account: who.key.clone(),
                app: if answer.changed == api::changed::ACCOUNT {
                    String::new()
                } else {
                    app.clone()
                },
            };
            Table::<api::ChangedSeen>::new().put(&seen).await?;
            // THE OPEN LIVE QUERIES ARE ANSWERED AGAIN, from the tables and the word just read: no read of the
            // node is made for it.
            picture::noted((seen.account, seen.app), &read);
        }
        // (The word just read is also the newest on a key that is noted already: one that is as remembered again
        // leaves the list.)
        picture::looked(&(who.key.clone(), String::new()), &read);
        picture::looked(&key, &read);
        // THE ASK rides while the key is the first-contact child: for the app whose plugin asks about its own app,
        // about somebody else (by number: the user's name and the text handed over may be two texts of one account).
        // (The directory's own view, asking about an app, is given none.)
        let by = api::asking_app(&host::sender()).to_string();
        if answer.state == key_state::KEY
            && answer.kind == api::key_kind::FIRST_CONTACT
            && by == app
            && api::account_of(&host::user()) != Some(who.number)
        {
            answer.ask = ask_for(&who, &app, &read, &by).await?;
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
        let user = host::user();
        if user.is_empty() {
            return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
        }
        let by = api::asking_app(&host::sender()).to_string();
        if by != app || api::number_of(&app).is_none() {
            return Err(Error::new("an app hands over what came in its own messages: the app is the one whose plugin calls"));
        }
        if api::account_of(&account).is_none() {
            return Err(not_an_account(&account));
        }
        // (By number: the user's name and the text handed over may be two texts of one account.)
        if api::account_of(&account) == api::account_of(&user) {
            return Ok(None);
        }
        let who = who_is(&account).await?;
        // THE ANSWER THAT CAME: taken to the vault only where this device made the ask it names, for the published
        // key the chain holds now, and only where these very bytes were not opened before. Whatever is wrong with
        // it, nothing is said and nothing changes.
        if let Some(bytes) = answer {
            let _ = self.take(&who, &app, &by, &bytes).await;
        }
        // THE ASK THAT CAME: this account's vault's answer, to ride the message the person is sending now. The
        // host refuses where the user holds the app's key removed, outside a call the app's page began, or too
        // often: then there is nothing to put.
        match ask {
            Some(ask) if ask.len() == api::ASK_LEN => Ok(host::key_answer(who.called(), &app, ask)
                .await
                .ok()
                .filter(|made| api::ANSWER_LENS.contains(&made.len()))),
            _ => Ok(None),
        }
    }

    async fn review_key(&self, account: String, app: String) -> Result<bool> {
        asked_about(&app)?;
        let who = who_is(&account).await?;
        let read = account_now(&who, &app).await?;
        picture::looked(&(who.key.clone(), String::new()), &read);
        picture::looked(&(who.key.clone(), app.clone()), &read);
        let adopted = self.reviewed(&who, &app, &read).await?;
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
        let who = who_is(&account).await?;
        let seen = (who.key.clone(), app.clone());
        let adopted = if app.is_empty() {
            let Some(held) = Table::<Remembered>::new().get(&who.key).await? else {
                return Ok(false);
            };
            let read = account_now(&who, api::SERVICE).await?;
            // (A key that moved on again is listed with the fingerprint it has now.)
            picture::looked(&seen, &read);
            let Some(row) = api::adopted(&who.key, &read).filter(|row| {
                row.first_contact != held.first_contact
                    && api::fingerprint(&row.first_contact) == now
            }) else {
                return Ok(false);
            };
            Table::<Remembered>::new().put_if(&row, Some(&held)).await?
        } else {
            let read = account_now(&who, &app).await?;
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
            let (held, held_row) = held_app_of(&who, &app, &read).await?;
            let Some(held) = held else { return Ok(false) };
            let Some(row) = api::adopted_app(&who.key, &app, &read).filter(|row| {
                (row.kind, &row.key) != (held.kind, &held.key) && api::fingerprint(&row.key) == now
            }) else {
                return Ok(false);
            };
            // (Over the remembered row; or, where the key in use was the account's own answer, as a first row.)
            apps.put_if(&row, held_row.as_ref()).await?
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
        let key = (who_is(&account).await?.key, app);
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
        if host::user().is_empty() {
            return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
        }
        if accounts.is_empty() {
            return Ok(Vec::new());
        }
        if accounts.len() > api::MAX_ACCOUNTS {
            return Err(Error::new(format!(
                "at most {} accounts",
                api::MAX_ACCOUNTS
            )));
        }
        // THE SERVICE IS ASKED BY NAME, as for `key_of`; an account the host has no name for is no account, and is
        // not asked about. Each entry names its account by the text it was asked under.
        let mut names = Vec::with_capacity(accounts.len());
        for account in &accounts {
            names.push(who_is(account).await?.name);
        }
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
        if host::user().is_empty() {
            return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
        }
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

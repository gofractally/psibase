//! Mailbox's client plugin: `mailbox`'s `/client/client-plugin.wasm`.
//!
//! It asks its own service through the person's own node and keeps
//! nothing. EVERY CALL IS GATED (`coordinator`): Home's own page, this
//! app's own page, or the person's own terminal. The query text and the
//! reading of an answer are here and nowhere else: an answer that is not
//! what was asked for is an error, never a guess.

pub use mailbox_client_api as api;

use api::{
    ApiHandler, Handled, Link, Slot, MAX_CLEAR, MAX_LINKS, MAX_PAGES, MAX_SLOTS, MAX_SWEEP,
    ROOT_LEN,
};
use psibase_client_plugin::{envelope, host, kind, Error, Result};
use serde_json::Value;

struct Mailbox;

/// The app whose page coordinates an account's mail.
pub const COORDINATOR: &str = "home";

/// The number of the account `text` says: a name, or the text of an
/// account's number (`#` and 13 characters), either with `+N`. None: text
/// that is no account's, and nothing.
///
/// AN ACCOUNT IS A NUMBER, AND IS COMPARED AS ONE. The service's answers
/// write an account (who a slot is from, whose a link is, the host it is
/// at, who a slot was sent to) as the text of its number, which for an
/// account whose name does not fit the number (a hashed account) is `#…`
/// and never the name; the host says who is signed in by the NAME. Two
/// texts of one account: so an account's text from the chain is never
/// compared with the text a caller or the host named it by, and never
/// held to the rule for a NAME (`psibase_client_plugin::names`,
/// gofractally/psibase#2718).
pub fn account_number(text: &str) -> Option<u64> {
    Some(psibase_names::account_number_from_str(text)).filter(|number| *number != 0)
}

/// Whether `text` says an account ([`account_number`]): what goes into a
/// query's text and an action, and what an answer names an account by.
/// (The names coder reads nothing with a quote, a space or a capital as
/// an account.)
pub fn is_account(text: &str) -> bool {
    account_number(text).is_some()
}

/// WHO MAY CALL: the page of `COORDINATOR` or of this app itself (a
/// terminal's `call` and this app's terminal view come as its own page).
/// Never a plugin, Home's own included, and never another app's page.
pub fn may_call(origin: &str, sender: &str, service: &str) -> bool {
    let page_of =
        |app: &str| origin == app && envelope::is_view(sender) && envelope::app_of(sender) == app;
    page_of(COORDINATOR) || page_of(service)
}

fn coordinator() -> Result<String> {
    if !may_call(&host::origin(), &host::sender(), &host::service()) {
        return Err(Error::new(
            "the coordinator only: mail on the network is read and sent by Home, for every app",
        ));
    }
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
    }
    Ok(user)
}

fn named(name: &str) -> Result<&str> {
    if is_account(name) {
        Ok(name)
    } else {
        Err(Error::new(format!("{name:?} is not an account name")))
    }
}

/// An account's number, as an action takes it.
fn number_of(name: &str) -> Result<u64> {
    account_number(name).ok_or_else(|| Error::new(format!("{name:?} is not an account name")))
}

// ---- the actions' packed arguments ----

/// `link(root, at)`: `at` empty is the zero account, the chain's own Files.
pub fn link_action(root: &[u8], at: &str) -> Result<Vec<u8>> {
    let root: [u8; ROOT_LEN] = root
        .try_into()
        .map_err(|_| Error::new("a content id here is 36 bytes"))?;
    let at = if at.is_empty() { 0 } else { number_of(at)? };
    Ok(psio::to_pssz(&(root, at)))
}

/// `notify(to, expires)`. Whether the expiry is within ninety days of the
/// block is the service's to say: the plugin has no clock it trusts.
pub fn notify_action(to: &str, expires: u32) -> Result<Vec<u8>> {
    if expires == 0 {
        return Err(Error::new("a slot has an expiry"));
    }
    Ok(psio::to_pssz(&(number_of(to)?, expires)))
}

/// `clear(entries)`.
pub fn clear_action(entries: &[Handled]) -> Result<Vec<u8>> {
    if entries.len() > MAX_CLEAR {
        return Err(Error::new(format!(
            "at most {MAX_CLEAR} slots are cleared at once"
        )));
    }
    let entries = entries
        .iter()
        .map(|entry| Ok((number_of(&entry.from)?, entry.version)))
        .collect::<Result<Vec<(u64, u32)>>>()?;
    Ok(psio::to_pssz(&(entries,)))
}

/// `sweep(n)`.
pub fn sweep_action(n: u32) -> Result<Vec<u8>> {
    if n > MAX_SWEEP {
        return Err(Error::new(format!(
            "at most {MAX_SWEEP} slots are swept at once"
        )));
    }
    Ok(psio::to_pssz(&(n,)))
}

// ---- the queries and their answers ----

pub fn slots_query(after: &str) -> Result<String> {
    if !after.is_empty() {
        named(after)?;
    }
    Ok(format!("query {{ mySlots(after: \"{after}\") {{ slots {{ from expires }} hasNextPage endCursor }} }}"))
}

pub fn sent_query(to: &str) -> Result<String> {
    Ok(format!(
        "query {{ sentSlot(to: \"{}\") {{ to expires }} }}",
        named(to)?
    ))
}

const LINK_FIELDS: &str = "account root at version";

pub fn link_query(account: &str) -> Result<String> {
    Ok(format!(
        "query {{ link(account: \"{}\") {{ {LINK_FIELDS} }} }}",
        named(account)?
    ))
}

pub fn links_query(accounts: &[String]) -> Result<String> {
    if accounts.len() > MAX_LINKS {
        return Err(Error::new(format!(
            "at most {MAX_LINKS} links are asked for at once"
        )));
    }
    let names = accounts
        .iter()
        .map(|account| named(account).map(|name| format!("\"{name}\"")))
        .collect::<Result<Vec<_>>>()?;
    Ok(format!(
        "query {{ links(accounts: [{}]) {{ {LINK_FIELDS} }} }}",
        names.join(", ")
    ))
}

fn bad(what: &str) -> Error {
    Error::new(format!("the mailbox's answer: {what}"))
}

fn data(answer: &str) -> Result<Value> {
    let mut value: Value = serde_json::from_str(answer).map_err(|_| bad("not an answer"))?;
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
    Ok(value["data"].take())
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

/// An account of an answer, as the chain wrote it: the text of its number
/// (`#…` for an account whose name does not fit it).
fn account_in(row: &Value, name: &str) -> Result<String> {
    row[name]
        .as_str()
        .filter(|text| is_account(text))
        .map(str::to_string)
        .ok_or_else(|| bad(&format!("{name} is not an account's name")))
}

fn number_in(row: &Value, name: &str) -> Result<u32> {
    row[name]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| bad(&format!("{name} is not a number")))
}

/// One page of `mySlots`: the slots, and where the next page starts (None: that was the last).
pub fn read_slots(answer: &str) -> Result<(Vec<Slot>, Option<String>)> {
    let data = data(answer)?;
    let page = &data["mySlots"];
    let slots = page["slots"]
        .as_array()
        .ok_or_else(|| bad("slots is not a list"))?
        .iter()
        .map(|row| {
            Ok(Slot {
                from: account_in(row, "from")?,
                expires: number_in(row, "expires")?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let more = page["hasNextPage"]
        .as_bool()
        .ok_or_else(|| bad("hasNextPage is missing"))?;
    Ok((
        slots,
        if more {
            Some(account_in(page, "endCursor")?)
        } else {
            None
        },
    ))
}

/// The expiry of an answer to [`sent_query`] for `to`. Whether the row
/// is the one asked about is said by the two accounts' NUMBERS
/// ([`account_number`]).
pub fn read_sent(to: &str, answer: &str) -> Result<Option<u32>> {
    let data = data(answer)?;
    let row = &data["sentSlot"];
    if row.is_null() {
        return Ok(None);
    }
    let of = row["to"].as_str().and_then(account_number);
    if of.is_none() || of != account_number(to) {
        return Err(bad("not the account that was asked about"));
    }
    number_in(row, "expires").map(Some)
}

fn link_of(row: &Value) -> Result<Link> {
    let root = row["root"]
        .as_str()
        .and_then(unhex)
        .filter(|root| root.len() == ROOT_LEN)
        .ok_or_else(|| bad("a root that is not 36 bytes"))?;
    let at = row["at"]
        .as_str()
        .filter(|at| at.is_empty() || is_account(at))
        .ok_or_else(|| bad("at is not an account's name"))?
        .to_string();
    Ok(Link {
        account: account_in(row, "account")?,
        root,
        at,
        version: number_in(row, "version")?,
    })
}

/// The link of an answer to [`link_query`] for `account`. Whether it is
/// the link asked about is said by the two accounts' NUMBERS; the link is
/// answered under the text it was asked for by.
pub fn read_link(account: &str, answer: &str) -> Result<Option<Link>> {
    let data = data(answer)?;
    let row = &data["link"];
    if row.is_null() {
        return Ok(None);
    }
    let mut link = link_of(row)?;
    if account_number(&link.account) != account_number(account) {
        return Err(bad("not the account that was asked about"));
    }
    link.account = account.to_string();
    Ok(Some(link))
}

/// The links of an answer to [`links_query`] for `asked`: each is of an account that was asked about
/// (by the accounts' NUMBERS), and is answered under the text its account was asked for by: what the
/// asker matches its answers by.
pub fn read_links(asked: &[String], answer: &str) -> Result<Vec<Link>> {
    let data = data(answer)?;
    data["links"]
        .as_array()
        .ok_or_else(|| bad("links is not a list"))?
        .iter()
        .map(|row| {
            let mut link = link_of(row)?;
            let of = account_number(&link.account);
            link.account = asked
                .iter()
                .find(|text| account_number(text) == of)
                .ok_or_else(|| bad("a link of an account that was not asked about"))?
                .clone();
            Ok(link)
        })
        .collect()
}

/// THE PAGES OF `mySlots`, PUT TOGETHER, AND WHERE THE ASKING STOPS: at the last page, at `MAX_SLOTS`
/// slots, at a page that ends where it began, and AFTER `MAX_PAGES` PAGES WHATEVER THEY HELD. (The
/// service ends a page after 400 rows read, and expired rows are read and not given: without the last
/// stop, a receiver with many expired slots nobody swept would be asked about for as long as they last.)
#[derive(Debug, Default)]
pub struct Pages {
    pub slots: Vec<Slot>,
    after: String,
    asked: usize,
    done: bool,
}

impl Pages {
    /// What the next question starts after ("" for the first). None: nothing more is asked.
    pub fn next(&self) -> Option<String> {
        (!self.done && self.asked < MAX_PAGES && self.slots.len() < MAX_SLOTS)
            .then(|| self.after.clone())
    }

    /// The answer to that question.
    pub fn take(&mut self, answer: &str) -> Result<()> {
        let (slots, next) = read_slots(answer)?;
        self.asked += 1;
        self.slots.extend(slots);
        self.slots.truncate(MAX_SLOTS);
        match next {
            Some(next) if next != self.after => self.after = next,
            _ => self.done = true,
        }
        Ok(())
    }
}

/// One action of the service, shown to the person, signed, pushed.
async fn act(method: &str, data: Vec<u8>) -> Result<String> {
    let mut transaction = host::transaction();
    transaction.add(method, data);
    Ok(transaction.submit().await?.id)
}

impl ApiHandler for Mailbox {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn my_slots(&self) -> Result<Vec<Slot>> {
        coordinator()?;
        let mut pages = Pages::default();
        while let Some(after) = pages.next() {
            let answer = host::query(slots_query(&after)?).await?;
            pages.take(&answer)?;
        }
        Ok(pages.slots)
    }

    async fn sent_slot(&self, to: String) -> Result<Option<u32>> {
        coordinator()?;
        read_sent(&to, &host::query(sent_query(&to)?).await?)
    }

    async fn link(&self, account: String) -> Result<Option<Link>> {
        let user = coordinator()?;
        let account = if account.is_empty() { user } else { account };
        read_link(&account, &host::query(link_query(&account)?).await?)
    }

    async fn links(&self, accounts: Vec<String>) -> Result<Vec<Link>> {
        coordinator()?;
        read_links(&accounts, &host::query(links_query(&accounts)?).await?)
    }

    async fn set_link(&self, root: Vec<u8>, at: String) -> Result<String> {
        coordinator()?;
        act("link", link_action(&root, &at)?).await
    }

    async fn notify(&self, to: String, expires: u32) -> Result<String> {
        let user = coordinator()?;
        // (By the two accounts' numbers: `to` may be the text of the
        // sender's own number, which is not the name it signed in with.)
        if account_number(&to).is_some_and(|to| Some(to) == account_number(&user)) {
            return Err(Error::new("a slot is at another account"));
        }
        act("notify", notify_action(&to, expires)?).await
    }

    async fn clear(&self, entries: Vec<Handled>) -> Result<String> {
        coordinator()?;
        act("clear", clear_action(&entries)?).await
    }

    async fn sweep(&self, n: u32) -> Result<String> {
        coordinator()?;
        act("sweep", sweep_action(n)?).await
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&Mailbox, &m.method, &m.body).await
    },
}

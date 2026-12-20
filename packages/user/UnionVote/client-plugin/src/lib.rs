//! Union Vote's client plugin: the reads of the union page, for a
//! terminal. See the interface crate for what it is.
//!
//! THE ONE PLACE OF QUERY TEXT AND ANSWER PARSING of this plugin is the
//! block below (`*_query`, `read_*`).

pub use union_vote_client_api as api;

pub mod picture;
pub mod query;

use api::{ApiHandler, Member, Motion, Union};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::{host, kind, Error, Result};
use serde_json::Value;
use std::cell::Cell;

struct UnionVote;

/// The number of the account `text` says: a name, or the text of an
/// account's number (`#` and 13 characters), either with `+N`. None: text
/// that is no account's, and nothing.
///
/// AN ACCOUNT IS A NUMBER, AND IS COMPARED AS ONE. An account has two
/// texts where its name does not fit the number (a hashed account): the
/// NAME, and the text of the number, `#…`, which is never the name. Which
/// of them an answer writes (a union, a member, who voted) is the
/// answerer's: the query service's own text says the number's, the
/// browser's host words the same answer with the names; the host says who
/// is signed in by the NAME. So an account's text from an answer is never
/// compared with the text a caller or the host named it by, and never held
/// to the rule for a NAME (`psibase_client_plugin::names`,
/// gofractally/psibase#2718).
pub fn account_number(text: &str) -> Option<u64> {
    Some(psibase_names::account_number_from_str(text)).filter(|number| *number != 0)
}

/// The text of the NUMBER of the account `text` says: `text` again for a
/// name that fits its number, `#` and 13 characters for one that does not,
/// and the same whichever of the account's texts `text` is. Empty: `text`
/// says no account. (What a view finds an account by in a record it read
/// itself: `api::Member::number`.)
pub fn number_text(text: &str) -> String {
    account_number(text)
        .map(psibase_names::account_number_to_string)
        .unwrap_or_default()
}

/// Whether `text` says an account ([`account_number`]): checked before it
/// is put into a query. (The names coder reads nothing with a quote, a
/// space or a capital as an account.)
pub fn is_account(text: &str) -> bool {
    account_number(text).is_some()
}

// ------------------------------------------------- query text and parsing

const UNION_FIELDS: &str = "account totalVotes needed period members { account votes }";
const MOTION_FIELDS: &str =
    "id title proposer state passed yes no total needed closes secondsLeft votes { member yes }";

pub(crate) fn checked(account: &str) -> Result<&str> {
    if is_account(account) {
        Ok(account)
    } else {
        Err(Error::new(format!("{account:?} is not an account name")))
    }
}

/// One union and its motions.
pub fn union_query(account: &str) -> Result<String> {
    let account = checked(account)?;
    Ok(format!(
        "query {{ union(account: \"{account}\") {{ {UNION_FIELDS} }} motionsOf(account: \"{account}\") {{ {MOTION_FIELDS} }} }}"
    ))
}

/// The names of the unions that list `member`.
pub fn unions_query(member: &str) -> Result<String> {
    let member = checked(member)?;
    Ok(format!(
        "query {{ unionsOf(member: \"{member}\") {{ account }} }}"
    ))
}

fn bad(what: &str) -> Error {
    Error::new(format!("Union Vote's answer: {what}"))
}

fn data(answer: &str) -> Result<Value> {
    let mut value: Value = serde_json::from_str(answer).map_err(|_| bad("not an answer"))?;
    if let Some(errors) = value
        .get("errors")
        .and_then(|errors| errors.as_array())
        .filter(|errors| !errors.is_empty())
    {
        return Err(bad(errors[0]["message"].as_str().unwrap_or("refused")));
    }
    Ok(value["data"].take())
}

fn text(row: &Value, name: &str) -> Result<String> {
    row[name]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| bad(&format!("{name} is missing")))
}

fn number(row: &Value, name: &str) -> Result<u64> {
    row[name]
        .as_u64()
        .or_else(|| row[name].as_str().and_then(|digits| digits.parse().ok()))
        .ok_or_else(|| bad(&format!("{name} is not a number")))
}

fn small(row: &Value, name: &str) -> Result<u32> {
    u32::try_from(number(row, name)?).map_err(|_| bad(&format!("{name} is too large")))
}

fn list<'a>(row: &'a Value, name: &str) -> Result<&'a Vec<Value>> {
    row[name]
        .as_array()
        .ok_or_else(|| bad(&format!("{name} is not a list")))
}

/// A motion as the account `reader` (None: nobody) reads it: whose a
/// vote is, and whether the reader moved it, are said by the accounts'
/// NUMBERS.
fn motion_of(row: &Value, reader: Option<u64>) -> Result<Motion> {
    let mut voted = String::new();
    for vote in list(row, "votes")? {
        if reader.is_some() && vote["member"].as_str().and_then(account_number) == reader {
            voted = match vote["yes"].as_bool() {
                Some(true) => "yes",
                Some(false) => "no",
                None => return Err(bad("a vote that is neither yes nor no")),
            }
            .to_string();
        }
    }
    let state = text(row, "state")?;
    if !matches!(
        state.as_str(),
        "open" | "executed" | "expired" | "withdrawn"
    ) {
        return Err(bad(
            "a state that is none of open, executed, expired, withdrawn",
        ));
    }
    let (id, title, proposer) = (
        number(row, "id")?,
        text(row, "title")?,
        text(row, "proposer")?,
    );
    Ok(Motion {
        id,
        title,
        you_moved: reader.is_some() && account_number(&proposer) == reader,
        proposer,
        state,
        passed: row["passed"]
            .as_bool()
            .ok_or_else(|| bad("passed is missing"))?,
        yes: number(row, "yes")?,
        no: number(row, "no")?,
        total: number(row, "total")?,
        needed: number(row, "needed")?,
        closes: text(row, "closes")?,
        seconds_left: small(row, "secondsLeft")?,
        voted,
    })
}

/// The answer to `union_query(account)`, as `user` (empty: nobody) reads it.
/// Whether the row is the union asked about, which member is the reader
/// (`you`, `yours`), which vote is the reader's and whether the reader
/// moved a motion are said by the accounts' NUMBERS ([`account_number`]);
/// the union is answered under the text it was asked for by, its members
/// as the answer wrote them, and each with the text of its number beside
/// it ([`number_text`]). A view takes these words and compares no name:
/// the text of a member is not always the name its account signs in with,
/// nor the text another answer writes for it.
pub fn read_union(account: &str, user: &str, answer: &str) -> Result<Union> {
    let data = data(answer)?;
    let row = &data["union"];
    if row.is_null() {
        return Ok(Union {
            account: account.to_string(),
            number: number_text(account),
            ..Union::default()
        });
    }
    let of = row["account"].as_str().and_then(account_number);
    if of.is_none() || of != account_number(account) {
        return Err(bad("not the union that was asked about"));
    }
    let reader = account_number(user);
    let members = list(row, "members")?
        .iter()
        .map(|m| {
            let account = text(m, "account")?;
            Ok(Member {
                you: reader.is_some() && account_number(&account) == reader,
                number: number_text(&account),
                account,
                votes: small(m, "votes")?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let motions = list(&data, "motionsOf")?
        .iter()
        .map(|m| motion_of(m, reader))
        .collect::<Result<Vec<_>>>()?;
    Ok(Union {
        account: account.to_string(),
        number: number_text(account),
        found: true,
        yours: members
            .iter()
            .find(|m| reader.is_some() && account_number(&m.account) == reader)
            .map_or(0, |m| m.votes),
        members,
        total: number(row, "totalVotes")?,
        needed: number(row, "needed")?,
        period: small(row, "period")?,
        motions,
    })
}

/// The answer to `unions_query`: the unions, each as the answer wrote it
/// (its name, or the text of its number).
pub fn read_unions(answer: &str) -> Result<Vec<String>> {
    list(&data(answer)?, "unionsOf")?
        .iter()
        .map(|u| text(u, "account"))
        .collect()
}

// ----------------------------------------------------------------- the API

async fn union(account: &str) -> Result<Union> {
    let answer = host::query(union_query(account)?).await?;
    read_union(account, &host::user(), &answer)
}

// ---------------------------------------------------------------- events

/// Which of the service's events says that a union's members changed
/// (`union_vote::events::MEMBERS_CHANGED`).
pub const MEMBERS_CHANGED_EVENT: u8 = 6;

/// The data of that event, as the service packs it: the union.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema)]
pub struct MembersChangedData {
    /// The account's number (an account packs as its number).
    pub account: u64,
}

/// An event's body as a subscriber is sent it: the union whose members
/// changed, if it is `service`'s member-change event. Nothing of who is
/// signed in is asked: the event is told for every change that arrives.
pub fn members_changed(body: &[u8], service: u64) -> Option<String> {
    let (emitter, index, data) = event_wire::unpack_body(body)?;
    if emitter != service || index != MEMBERS_CHANGED_EVENT {
        return None;
    }
    let event = psio::from_pssz::<MembersChangedData>(data).ok()?;
    (event.account != 0).then(|| psibase_names::account_number_to_string(event.account))
}

/// Which of the service's events say that a motion was opened, that a
/// member voted, and that a motion ended (`union_vote::events`).
pub const MOTION_OPENED_EVENT: u8 = 7;
pub const VOTED_EVENT: u8 = 8;
pub const MOTION_ENDED_EVENT: u8 = 9;

/// The data of `MOTION_OPENED_EVENT`, as the service packs it
/// (`union_vote::events::MotionOpened`; an account packs as its number).
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema)]
pub struct MotionOpenedData {
    pub id: u64,
    /// The union.
    pub account: u64,
    pub proposer: u64,
    pub title: psio::pssz::BoundedString<120>,
    /// Block times, seconds.
    pub opened: u32,
    pub closes: u32,
    /// The proposer voted yes in the same action, with the `votes` it holds.
    pub voted_yes: bool,
    pub votes: u32,
    /// The service's own count as it was opened.
    pub passed: bool,
}

/// The data of `VOTED_EVENT` (`union_vote::events::Voted`).
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema)]
pub struct VotedData {
    pub id: u64,
    pub account: u64,
    pub member: u64,
    pub yes: bool,
    /// The votes the member holds, as counted.
    pub votes: u32,
    /// Block time, seconds.
    pub when: u32,
    /// The service's own count after this vote.
    pub passed: bool,
    pub cannot_pass: bool,
}

/// The data of `MOTION_ENDED_EVENT` (`union_vote::events::MotionEnded`).
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::ToPsszSchema)]
pub struct MotionEndedData {
    pub id: u64,
    pub account: u64,
    /// 1 executed, 2 expired, 3 withdrawn.
    pub state: u8,
    /// Block time, seconds.
    pub ended: u32,
    /// The ended motions of the union that are no longer kept.
    pub forgotten: psio::pssz::BoundedList<u64, 64>,
}

/// One thing the service said, as a subscriber is sent it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    /// The members of this union changed (its account, as text).
    Members(String),
    Opened(MotionOpenedData),
    Voted(VotedData),
    Ended(MotionEndedData),
}

/// An event's body as a subscriber is sent it: what `service` said. None:
/// another service's event, an event this plugin does not know, or data
/// that is not the event's.
pub fn heard(body: &[u8], service: u64) -> Option<Heard> {
    let (emitter, index, data) = event_wire::unpack_body(body)?;
    if emitter != service {
        return None;
    }
    match index {
        MEMBERS_CHANGED_EVENT => members_changed(body, service).map(Heard::Members),
        MOTION_OPENED_EVENT => psio::from_pssz(data).ok().map(Heard::Opened),
        VOTED_EVENT => psio::from_pssz(data).ok().map(Heard::Voted),
        MOTION_ENDED_EVENT => psio::from_pssz(data).ok().map(Heard::Ended),
        _ => None,
    }
}

/// What the plugin tells its views for the events of one update: one
/// `roles_members_changed` per member change in it, in order.
pub fn to_tell(events: &[Vec<u8>], service: u64) -> Vec<api::events::MembersChanged> {
    events
        .iter()
        .filter_map(|body| members_changed(body, service))
        .map(|account| api::events::MembersChanged { account })
        .collect()
}

pub(crate) fn tell(event: api::events::MembersChanged) {
    api::events::api::Proxy(psibase_client_plugin::Notify::views())
        .roles_members_changed(event.account);
}

/// One answer of a live query: the query run over what is held, after
/// what it selects and is not held was read. A query that was just opened
/// reads again what could not be read before.
async fn evaluate(query: &[u8], opened: &Cell<bool>) -> Result<Live> {
    let user = host::user();
    picture::signed_in(&user);
    if opened.replace(false) {
        picture::forget_failures();
    }
    let limits = psio::graphql::Limits::default();
    let mut root = query::Root::of(&user);
    let mut answer = psio::graphql::service::answer(&root, query, &limits);
    let needs = root.needs();
    // (With nobody signed in too: a union and a motion are public.)
    if !needs.is_empty() {
        picture::ensure(&user, &needs).await;
        // (What another query is reading is waited for: no answer is sent
        // that lacks what is on its way.)
        loop {
            let read = picture::changed().wait();
            if !picture::being_read(&needs) {
                break;
            }
            read.await;
        }
        root = query::Root::of(&user);
        answer = psio::graphql::service::answer(&root, query, &limits);
    }
    Ok(Live {
        // (The newest block anything held was read at.)
        block: picture::block(),
        // (A live query changes nothing: nothing is shown ahead of the chain.)
        pending: false,
        // (A union's members and its motions are kept current where the node sends this plugin the
        // service's events and the account is told of that union: a member of it, or the union itself.)
        followed: picture::followed() && !root.not_followed(),
        answer,
    })
}

impl ApiHandler for UnionVote {
    /// The broker signs the plugin in when a view of the app is opened
    /// (a page, the terminal, or the dock with nothing asked): the
    /// service's events are followed from then on.
    async fn login(&self, user: String, _service: String, _chain: String) -> Result<()> {
        // (What is held of another account is nobody's to be told now.)
        picture::signed_in(&user);
        picture::start_following();
        Ok(())
    }

    async fn live(&self, query: Vec<u8>) -> Result<Live> {
        // (Withdrawn: this task is dropped where it waits.)
        let opened = Cell::new(true);
        let changed = picture::changed();
        psibase_client_plugin::live::serve(&changed, || evaluate(&query, &opened)).await
    }

    async fn check(&self) -> Result<()> {
        picture::check(&host::user()).await
    }

    async fn unions(&self) -> Result<Vec<Union>> {
        let user = host::user();
        if user.is_empty() {
            return Err(Error::of(kind::NOT_SIGNED_IN, "sign in first"));
        }
        let names = read_unions(&host::query(unions_query(&user)?).await?)?;
        let mut all = Vec::with_capacity(names.len());
        for name in names {
            all.push(union(&name).await?);
        }
        Ok(all)
    }

    async fn union(&self, account: String) -> Result<Union> {
        union(&account).await
    }
}

psibase_client_plugin::export! {
    contract: 2,
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&UnionVote, &m.method, &m.body).await
    },
}

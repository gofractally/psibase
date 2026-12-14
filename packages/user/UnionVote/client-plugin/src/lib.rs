//! Union Vote's client plugin: the reads of the union page, for a
//! terminal. See the interface crate for what it is.
//!
//! THE ONE PLACE OF QUERY TEXT AND ANSWER PARSING of this plugin is the
//! block below (`*_query`, `read_*`).

pub use union_vote_client_api as api;

use api::{ApiHandler, Member, Motion, Union};
use psibase_client_plugin::{host, kind, Error, Result};
use serde_json::Value;

struct UnionVote;

/// What an account name may be: checked before it is put into a query.
pub fn is_account(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 18
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

// ------------------------------------------------- query text and parsing

const UNION_FIELDS: &str = "account totalVotes needed period members { account votes }";
const MOTION_FIELDS: &str =
    "id title proposer state passed yes no total needed closes secondsLeft votes { member yes }";

fn checked(account: &str) -> Result<&str> {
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

fn motion_of(row: &Value, user: &str) -> Result<Motion> {
    let mut voted = String::new();
    for vote in list(row, "votes")? {
        if !user.is_empty() && vote["member"].as_str() == Some(user) {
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
    Ok(Motion {
        id: number(row, "id")?,
        title: text(row, "title")?,
        proposer: text(row, "proposer")?,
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
pub fn read_union(account: &str, user: &str, answer: &str) -> Result<Union> {
    let data = data(answer)?;
    let row = &data["union"];
    if row.is_null() {
        return Ok(Union {
            account: account.to_string(),
            ..Union::default()
        });
    }
    if row["account"].as_str() != Some(account) {
        return Err(bad("not the union that was asked about"));
    }
    let members = list(row, "members")?
        .iter()
        .map(|m| {
            Ok(Member {
                account: text(m, "account")?,
                votes: small(m, "votes")?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let motions = list(&data, "motionsOf")?
        .iter()
        .map(|m| motion_of(m, user))
        .collect::<Result<Vec<_>>>()?;
    Ok(Union {
        account: account.to_string(),
        found: true,
        yours: members
            .iter()
            .find(|m| m.account == user)
            .map_or(0, |m| m.votes),
        members,
        total: number(row, "totalVotes")?,
        needed: number(row, "needed")?,
        period: small(row, "period")?,
        motions,
    })
}

/// The answer to `unions_query`: the unions' names.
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
    pub account: psibase::AccountNumber,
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
    (event.account.value != 0).then(|| event.account.to_string())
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

fn tell(event: api::events::MembersChanged) {
    api::events::api::Proxy(psibase_client_plugin::Notify::views())
        .roles_members_changed(event.account);
}

thread_local! {
    /// The subscription to the service's events was started.
    static FOLLOWING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Follows the service's events for as long as the instance lives: the
/// node sends a subscriber the events the signed-in account may read.
/// The subscription's query asks for nothing that is kept.
async fn follow() -> Result<()> {
    let service = psibase::AccountNumber::from_exact(api::SERVICE)
        .map_err(|_| Error::new("the service's own name"))?
        .value;
    loop {
        let user = host::user();
        if user.is_empty() {
            let _ = host::sleep(2_000).await;
            continue;
        }
        let mut heard = false;
        let mut updates = host::subscribe(unions_query(&user)?);
        while let Some(update) = updates.next().await {
            let Ok(update) = update else { break };
            heard = true;
            for event in to_tell(&update.events, service) {
                tell(event);
            }
        }
        // Subscribed again at once: the host holds the next subscription
        // until the node can be asked. One that ended before it said
        // anything is not asked for in a loop.
        if !heard {
            let _ = host::sleep(2_000).await;
        }
    }
}

impl ApiHandler for UnionVote {
    /// The broker signs the plugin in when a view of the app is opened
    /// (a page, the terminal, or the dock with nothing asked): the
    /// service's events are followed from then on.
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        if !FOLLOWING.with(|f| f.replace(true)) {
            psibase_client_plugin::spawn(follow());
        }
        Ok(())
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
    interfaces: [api::api::Tag, api::events::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move {
        api::api_dispatch(&UnionVote, &m.method, &m.body).await
    },
}

//! WHAT ACCOUNTS SAY OF THEMSELVES, as Profiles' plugin says it: held here
//! from ONE LIVE QUERY of that plugin for the accounts the open queries of
//! this one show (more than a query of Profiles names: one for each part).
//! Each answer is put into what is held, and every open query here is
//! answered again. Nothing is asked twice, and nothing on a clock: the
//! query is opened anew only when the accounts shown are others.
//!
//! The query is prepared when this plugin is built, against the schema
//! Profiles' plugin publishes; it asks the user nothing (whether Contacts
//! may read is in its answer: [`state`]).

use profiles_client_api::live::{state as permission, MAX_PROFILES};
use psibase_client_plugin::live::{self, Live, Watch};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

psio_pql_macros::pql_query! {
    mod shown,
    schema = "../../Profiles/client-plugin/api/schema.bin",
    query = "query($accounts: [String!]!) { permission(what: \"profiles\") { state } profiles(accounts: $accounts) { account displayName bio picture pictureBlock } }",
}

/// What Profiles said of an account.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Seen {
    pub display_name: String,
    pub bio: String,
    pub picture: String,
    pub picture_block: u32,
}

/// One live query of Profiles' plugin, and what its last answer was as of.
struct Part {
    accounts: Vec<String>,
    /// None: it has not answered yet.
    as_of: Option<(u32, bool, bool)>,
    _watch: Watch,
}

#[derive(Default)]
struct People {
    seen: BTreeMap<String, Seen>,
    /// Whether Contacts may read, in Profiles' word (a `state`); empty:
    /// Profiles has not said.
    state: String,
    /// A query of Profiles ended by itself: what is held is not kept current.
    ended: bool,
    /// The accounts asked about now; none: no query is open.
    wanted: Option<BTreeSet<String>>,
    parts: Vec<Part>,
    /// Counts the times the queries were opened: an answer of one that
    /// was let go of is nobody's.
    opened: u64,
}

thread_local! {
    static PEOPLE: RefCell<People> = RefCell::new(People::default());
}

fn people<R>(f: impl FnOnce(&mut People) -> R) -> R {
    PEOPLE.with(|p| f(&mut p.borrow_mut()))
}

/// An answer of the query `part` of the opening `opened`, into what is held.
fn answered(opened: u64, part: usize, item: psibase_client_plugin::Result<Live>) {
    let changed = people(|p| {
        if p.opened != opened || part >= p.parts.len() {
            return false;
        }
        let live = match item {
            Ok(live) => live,
            Err(_) => {
                p.ended = true;
                return true;
            }
        };
        let Ok(shown::Answer::Data { data, .. }) = shown::read(&live.answer) else {
            p.ended = true;
            return true;
        };
        p.parts[part].as_of = Some((live.block, live.pending, live.followed));
        let data = data.unwrap_or(shown::Data {
            permission: None,
            profiles: None,
        });
        if let Some(said) = data.permission {
            p.state = said.state;
        }
        let accounts = p.parts[part].accounts.clone();
        // (A field that failed is null: Contacts may not read, and what
        // was held of these accounts is no longer said.)
        let mut profiles = data.profiles.unwrap_or_default().into_iter();
        for account in accounts {
            match profiles.next().flatten() {
                Some(profile) => {
                    p.seen.insert(
                        account,
                        Seen {
                            display_name: profile.display_name,
                            bio: profile.bio,
                            picture: profile.picture,
                            picture_block: profile.picture_block,
                        },
                    );
                }
                None => {
                    p.seen.remove(&account);
                }
            }
        }
        true
    });
    if changed {
        crate::announce();
    }
}

/// THE ACCOUNTS THE OPEN QUERIES SHOW ARE THESE: Profiles is asked about
/// them from now on. All of them are asked about already: nothing is done
/// (an account that is shown no more is let go of the next time another
/// has to be asked about).
/// A QUERY OF PROFILES THAT ENDED BY ITSELF is opened anew only when a view
/// opens a query here (`anew`: the person came to a page), never because
/// of the answer that says it ended: nothing is asked again and again.
/// (Called from a task that serves this app's own view: Profiles answers
/// an app's plugin for that app's own page.)
pub fn want(accounts: BTreeSet<String>, anew: bool) {
    let opened = people(|p| {
        if p.wanted.as_ref().is_some_and(|w| accounts.is_subset(w)) && !(p.ended && anew) {
            return None;
        }
        p.opened += 1;
        p.ended = false;
        p.parts.clear();
        p.seen.retain(|account, _| accounts.contains(account));
        p.wanted = Some(accounts.clone());
        Some(p.opened)
    });
    let Some(opened) = opened else {
        return;
    };
    let all: Vec<String> = accounts.into_iter().collect();
    // (With nobody to show, one query still says whether Contacts may read.)
    let mut chunks: Vec<Vec<String>> = all.chunks(MAX_PROFILES).map(<[String]>::to_vec).collect();
    if chunks.is_empty() {
        chunks.push(Vec::new());
    }
    for (at, accounts) in chunks.into_iter().enumerate() {
        let Ok(query) = (shown::Variables {
            accounts: accounts.clone(),
        })
        .request() else {
            continue;
        };
        // (The place is taken before the query can answer.)
        people(|p| {
            p.parts.push(Part {
                accounts,
                as_of: None,
                _watch: live::watch(profiles_client_api::SERVICE, query, move |item| {
                    answered(opened, at, item)
                }),
            })
        });
    }
}

/// Nothing is shown of Profiles any more: its queries are let go of and
/// what was held is dropped.
pub fn close() {
    people(|p| {
        if p.wanted.is_none() {
            return;
        }
        p.opened += 1;
        *p = People {
            opened: p.opened,
            ..People::default()
        };
    });
}

/// What is held of `account`.
pub fn seen(account: &str) -> Option<Seen> {
    people(|p| p.seen.get(account).cloned())
}

/// Whether Contacts may read, in Profiles' word; empty: it has not said.
pub fn state() -> String {
    people(|p| p.state.clone())
}

/// It is known that Profiles does not let Contacts read: the user has not
/// decided there, or said no; or Profiles cannot be asked.
pub fn refused() -> bool {
    people(|p| p.ended || (!p.state.is_empty() && p.state != permission::GRANTED))
}

/// What an answer that shows something of Profiles is as of: the newest
/// block of Profiles' answers, whether any of them has what the chain has
/// not confirmed, and whether all of it is kept current there. (Profiles
/// has not answered yet: nothing of it is shown, and nothing is stale.)
pub fn as_of() -> (u32, bool, bool) {
    people(|p| {
        let said = p.parts.iter().filter_map(|part| part.as_of);
        (
            said.clone().map(|a| a.0).max().unwrap_or(0),
            said.clone().any(|a| a.1),
            !p.ended && said.clone().all(|a| a.2),
        )
    })
}

/// (See `crate::hold`: what Profiles is taken to have said, as given.)
pub(crate) fn hold(seen: &[(&str, &str)], refused: bool) {
    people(|p| {
        *p = People {
            opened: p.opened + 1,
            state: match refused {
                true => permission::NONE.to_string(),
                false => permission::GRANTED.to_string(),
            },
            seen: seen
                .iter()
                .map(|(account, name)| {
                    (
                        account.to_string(),
                        Seen {
                            display_name: name.to_string(),
                            ..Seen::default()
                        },
                    )
                })
                .collect(),
            ..People::default()
        }
    });
}

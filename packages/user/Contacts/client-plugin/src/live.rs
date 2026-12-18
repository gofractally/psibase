//! The Contacts app's live schema: what its own view (and the dock, which
//! speaks as it) reads, as queries that are answered again when their
//! answer changes (gofractally/psibase#2583).
//!
//! A view prepares its queries against the schema this module's [`Root`]
//! publishes (`api/schema.bin`; the same as text, with every field's
//! description, is `api/schema.graphql`), opens each with `live`, and is
//! handed the first answer at once and the next whenever what the query
//! selects changed. It keeps no event handler, no timer, and never decides
//! when to read again.
//!
//! WHERE THE ANSWERS COME FROM. The list, the requests of other apps and
//! the permissions are ON THE DEVICE (the plugin's own tables, `lib.rs`):
//! nothing of them is on the chain, the service emits no event, and none
//! is needed. A resolver never waits: it NOTES the read of the plugin's
//! own tables it needs ([`Need`]) and answers null for the moment;
//! [`evaluate`] makes the noted reads and runs the query once more, until
//! nothing is missing. What was read is kept for every open query.
//!
//! WHEN IT IS MADE AGAIN. Nothing is read because time passed. Every
//! change of the tables is made BY THIS PLUGIN (its commands, another
//! app's request, what Profiles answered of a contact), and each says so
//! here ([`changed`]): every open query is answered again from the tables.
//! THE PLUGIN IS ONE FOR A PERSON'S TABS (the host is one shared worker
//! for the account), so a contact added in another tab, or in the dock,
//! is a change made by this same plugin and reaches every open page with
//! nothing asked. Where a browser gives each tab a host of its own (no
//! shared worker), a tab has a plugin of its own and is not told of
//! another tab's change.
//!
//! WHO MAY OPEN ONE: this app's own view, and nobody else. Every field
//! but `user` is the signed-in account's own and fails with
//! `not-signed-in` for nobody.
//!
//! A read that failed FAILS ITS FIELD: it is null and its reason is among
//! the answer's errors, in the plugin's words. The failure is kept, and
//! the read is made again when the view opens the query anew (its "Try
//! again"), or when something changed.

use crate::api::live::{Contacts as Listed, MAX_ASKED, NOT_SIGNED_IN};
use crate::api::{ApiHandler, Asking, Contact, Granted, Status, MAX_CONTACTS};
use crate::Contacts;
use psibase_client_plugin::live::Live;
use psibase_client_plugin::{self as pcp, envelope, host, Page, Result, Signal};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

thread_local! {
    /// Something a live query may select changed.
    static CHANGED: Signal = Signal::new();
    /// How many times the tables were said to have changed.
    static COUNT: Cell<u64> = const { Cell::new(0) };
    /// What was read, for every open query: each read with the count it
    /// was made at, and the account it was made for.
    static KEPT: RefCell<(String, BTreeMap<Need, (u64, Read)>)> = RefCell::default();
}

/// What a read answered: its value, or the failure's words.
type Read = std::result::Result<Rc<dyn Any>, String>;

/// One read of the plugin's own tables that a field is answered from.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Need {
    Status,
    /// The first `first` contacts (of those whose nickname begins with
    /// `prefix`, where that is not empty).
    Listed { first: u32, prefix: String },
    Contact(String),
    /// Whether these accounts are contacts, and each as the list has it.
    Several(Vec<String>),
    Permissions,
    Requests,
    Request(String),
}

/// THE TABLES CHANGED (the list, a request, a permission, a setting, what
/// is held of a contact's profile): every open query is answered again.
pub fn changed() {
    let _ = COUNT.try_with(|n| n.set(n.get() + 1));
    let _ = CHANGED.try_with(Signal::notify_all);
}

fn held<T: 'static>(value: T) -> Result<Rc<dyn Any>> {
    Ok(Rc::new(value))
}

/// Makes one read.
async fn read(need: &Need) -> Result<Rc<dyn Any>> {
    let plugin = Contacts;
    match need {
        Need::Status => held(plugin.status().await?),
        Need::Listed { first, prefix } => {
            let want = *first as usize;
            let mut rows: Vec<Contact> = Vec::new();
            let mut after: Option<String> = None;
            let more = loop {
                let page = match &after {
                    None => Page::first(pcp::page::MAX_PAGE),
                    Some(cursor) => Page::after(pcp::page::MAX_PAGE, cursor.clone()),
                };
                let got = if prefix.is_empty() {
                    plugin.contacts(page).await?
                } else {
                    plugin.find(prefix.clone(), page).await?
                };
                let (next, end) = (got.page_info.has_next_page, got.page_info.end_cursor);
                rows.extend(got.edges.into_iter().map(|edge| edge.node));
                if rows.len() > want {
                    rows.truncate(want);
                    break true;
                }
                if !next || end.is_empty() {
                    break false;
                }
                after = Some(end);
            };
            held(Listed { rows, more })
        }
        Need::Contact(account) => held(plugin.contact(account.clone()).await?),
        Need::Several(accounts) => {
            let mut all = Vec::with_capacity(accounts.len());
            for account in accounts {
                all.push(crate::kept_contact(account).await?);
            }
            held(all)
        }
        Need::Permissions => held(
            plugin
                .permissions(Page::first(pcp::page::MAX_PAGE))
                .await?
                .edges
                .into_iter()
                .map(|edge| edge.node)
                .collect::<Vec<Granted>>(),
        ),
        Need::Requests => held(
            plugin
                .requests(Page::first(pcp::page::MAX_PAGE))
                .await?
                .edges
                .into_iter()
                .map(|edge| edge.node)
                .collect::<Vec<Asking>>(),
        ),
        Need::Request(id) => held(plugin.pending_request(id.clone()).await?),
    }
}

/// What one run of a query is answered from.
#[derive(Default)]
pub struct Root {
    /// What this run selected and is not kept.
    needs: RefCell<Vec<Need>>,
}

impl Root {
    /// The read's answer for the signed-in account; `None`: it is not kept
    /// (noted, and made before the next run).
    fn get<T: Clone + 'static>(&self, need: Need) -> std::result::Result<Option<T>, String> {
        if host::user().is_empty() {
            return Err(NOT_SIGNED_IN.to_string());
        }
        let held = KEPT.with(|kept| kept.borrow().1.get(&need).map(|(_, read)| read.clone()));
        match held {
            Some(Ok(value)) => Ok(value.downcast_ref::<T>().cloned()),
            Some(Err(why)) => Err(why),
            None => {
                self.needs.borrow_mut().push(need);
                Ok(None)
            }
        }
    }
}

// THE `///` LINES OF THE RESOLVERS BELOW ARE PUBLISHED: each is its field's
// description for whoever reads this plugin's query schema. Notes on how
// it is answered are `//`. EVERY FIELD IS FOR THE APP'S OWN VIEW.
#[psio::graphql_object(name = "Query")]
impl Root {
    /// The account this answer is of: who is signed in where the plugin
    /// runs; empty for nobody. A view selects it with what it shows, and
    /// shows nothing of an answer that names another account.
    fn user(&self) -> String {
        host::user()
    }

    /// What the list's page says above and below the list: how many
    /// contacts there are, whether people are shown as their profiles say
    /// and whether Profiles lets Contacts read them, and how many requests
    /// of other apps wait for the user. Answered again when any of it
    /// changes. It fails with `not-signed-in` for nobody.
    fn status(&self) -> std::result::Result<Option<Status>, String> {
        self.get(Need::Status)
    }

    /// The signed-in account's contacts, kept on this device: the first
    /// `first` of them (1 to 1,000; a view that shows more asks with a
    /// larger number) in the list's order (by the name shown: the
    /// nickname, or the account where there is none; then by account).
    /// `prefix` not empty: only those whose nickname begins with it
    /// (letter case does not matter). `more`: there are more than `first`.
    /// Each with what Profiles says of the account (name, picture, a few
    /// words) where the user lets Contacts read it. Answered again when
    /// the list changes in any view of this device, and when what is
    /// known of a contact's profile does. It fails with `not-signed-in`
    /// for nobody.
    fn contacts(&self, first: u32, prefix: String) -> std::result::Result<Option<Listed>, String> {
        self.get(Need::Listed {
            first: first.clamp(1, MAX_CONTACTS as u32),
            prefix: prefix.trim().to_lowercase(),
        })
    }

    /// One contact, by its account; null if the account is not in the
    /// list (or the name is no account's). Answered again when the list
    /// changes. It fails with `not-signed-in` for nobody.
    fn contact(&self, account: String) -> std::result::Result<Option<Contact>, String> {
        Ok(self
            .get::<Option<Contact>>(Need::Contact(account))?
            .flatten())
    }

    /// Whether `account` is one of the signed-in account's contacts.
    /// Answered again when it becomes one, or no longer is, in any view
    /// of this device. Nothing is asked of Profiles for it. It fails with
    /// `not-signed-in` for nobody.
    fn is_contact(&self, account: String) -> std::result::Result<Option<bool>, String> {
        Ok(self
            .get::<Vec<Option<Contact>>>(Need::Several(vec![account]))?
            .map(|found| found.first().is_some_and(Option::is_some)))
    }

    /// Several accounts in one answer: one entry for each, in the order
    /// given, the contact as the list has it (its nickname, its note, and
    /// what is already held of its profile), NULL at the place of an
    /// account that is not a contact. At most 200; more is this field's
    /// failure, not a shorter answer. Answered again when the list
    /// changes. Nothing is asked of Profiles for it. It fails with
    /// `not-signed-in` for nobody.
    fn contacts_of(
        &self,
        accounts: Vec<String>,
    ) -> std::result::Result<Option<Vec<Option<Contact>>>, String> {
        if accounts.len() > MAX_ASKED {
            return Err(format!("at most {MAX_ASKED} accounts are asked about in one query"));
        }
        self.get(Need::Several(accounts))
    }

    /// The apps the user let ask which account a name stands for (at most
    /// 100). Answered again when one is allowed or taken back. It fails
    /// with `not-signed-in` for nobody.
    fn permissions(&self) -> std::result::Result<Option<Vec<Granted>>, String> {
        self.get(Need::Permissions)
    }

    /// The requests of other apps that wait for the user's decision (at
    /// most 100). Answered again when one comes or is decided. It fails
    /// with `not-signed-in` for nobody.
    fn requests(&self) -> std::result::Result<Option<Vec<Asking>>, String> {
        self.get(Need::Requests)
    }

    /// One request that waits for the user's decision, by its id; null if
    /// it is not waiting (any more). Answered again when it is decided.
    /// It fails with `not-signed-in` for nobody.
    fn request(&self, id: String) -> std::result::Result<Option<Asking>, String> {
        Ok(self.get::<Option<Asking>>(Need::Request(id))?.flatten())
    }
}

/// One answer of a live query: the query run over the reads it selects,
/// each made when it was first selected and again when the tables changed.
pub async fn evaluate(query: &[u8]) -> Result<Live> {
    // Another account's reads are nobody's now; what was read before the
    // last change is read again if a query selects it.
    let user = host::user();
    let count = COUNT.with(Cell::get);
    KEPT.with(|kept| {
        let mut kept = kept.borrow_mut();
        if kept.0 != user {
            *kept = (user, BTreeMap::new());
        }
        kept.1.retain(|_, (at, _)| *at == count);
    });
    for _ in 0..3 {
        let (answer, needs) = {
            let root = Root::default();
            let answer =
                psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default());
            (answer, root.needs.take())
        };
        if needs.is_empty() {
            return Ok(Live {
                // (Nothing here is of the chain: no block says how new it is.)
                block: 0,
                pending: false,
                // Every change is this plugin's own: an answer is always current.
                followed: true,
                answer,
            });
        }
        for need in needs {
            if KEPT.with(|kept| kept.borrow().1.contains_key(&need)) {
                continue;
            }
            // (The count as it was before the read began: a change said
            // while it is on its way makes it be read again.)
            let now = COUNT.with(Cell::get);
            let read = match read(&need).await {
                Ok(value) => Ok(value),
                Err(e) => Err(e.text().to_string()),
            };
            let asked_for = host::user();
            KEPT.with(|kept| {
                let mut kept = kept.borrow_mut();
                // (An answer for an account that has since signed out is nobody's.)
                if kept.0 == asked_for {
                    kept.1.insert(need, (now, read));
                }
            });
        }
    }
    Err(pcp::Error::new("what the query selects could not be read"))
}

/// Who may open a live query: this app's own view.
pub fn own_view() -> bool {
    host::origin() == host::service() && envelope::is_view(&host::sender())
}

/// Serves the live query the running task was asked: see the module.
pub async fn serve(query: Vec<u8>) -> Result<Live> {
    if !own_view() {
        return Err(pcp::Error::new(
            "a live query is opened by the Contacts app's own view",
        ));
    }
    // OPENED (ANEW): a read that failed is made again. This is what a
    // view's "Try again" does; nothing else retries.
    KEPT.with(|kept| kept.borrow_mut().1.retain(|_, (_, read)| read.is_ok()));
    let _ = CHANGED.try_with(Signal::notify_all);
    let changed = CHANGED.with(Signal::clone);
    pcp::live::serve(&changed, || evaluate(&query)).await
}

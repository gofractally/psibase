//! The plugin's live schema (`key_roots_client_api::live`), answered from
//! what the plugin holds (`picture`) and from nothing else: a resolver
//! never waits and asks nobody. Who is asking was decided before the
//! query ran (`live` is for the directory's own view), and what is held
//! was made current before it.

use crate::api::live::{self, ChangedKeys, PublishedKeys};
use std::cell::Cell;

/// What the plugin holds of something a field answers, for one run of a
/// query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held<T> {
    /// Nothing yet.
    Nothing,
    Is(T),
    /// It could not be read: why, in words.
    Failed(String),
}

impl<T: Clone> Held<T> {
    fn said(&self, not_yet: &str) -> Result<T, String> {
        match self {
            Held::Is(value) => Ok(value.clone()),
            Held::Failed(why) => Err(why.clone()),
            Held::Nothing => Err(not_yet.to_string()),
        }
    }
}

thread_local! {
    /// The fields the query that is running resolved: the changed keys,
    /// the published keys.
    static RESOLVED: Cell<(bool, bool)> = const { Cell::new((false, false)) };
}

pub struct Root {
    /// The signed-in account; empty: nobody.
    pub user: String,
    pub changed: Held<ChangedKeys>,
    pub published: Held<PublishedKeys>,
}

/// Which of the two fields `query` selects (the changed keys, the
/// published keys): found by running it once over nothing.
pub fn selects(query: &[u8]) -> (bool, bool) {
    RESOLVED.with(|resolved| resolved.set((false, false)));
    let nothing = Root {
        user: String::new(),
        changed: Held::Nothing,
        published: Held::Nothing,
    };
    let _ = psio::graphql::service::answer(&nothing, query, &psio::graphql::Limits::default());
    RESOLVED.with(Cell::get)
}

// THE `///` LINES OF THE RESOLVERS BELOW ARE PUBLISHED: they are each
// field's description for whoever reads this plugin's query schema (what
// it is, who may select it, when it fails). Notes on how it is answered
// are `//`.
#[psio::graphql_object(name = "Query")]
impl Root {
    /// The keys that are no longer the ones this device used, as this
    /// device knows them: the accounts whose published key (their own, or
    /// their key in an app) changed since an app here last sealed to
    /// them, and the accounts' own answers that differ from the key in
    /// use. What the one-shot `changed_keys` answers. It is answered
    /// again when a plugin on this device finds a key changed, and when
    /// one is adopted or dismissed. Only the directory's own view may
    /// open a query of it. It fails with `not-signed-in` if nobody is
    /// signed in, and with the reason, in words, if the directory could
    /// not be read for a key that changed.
    fn changed_keys(&self) -> Result<ChangedKeys, String> {
        RESOLVED.with(|resolved| resolved.set((true, resolved.get().1)));
        if self.user.is_empty() {
            return Err(live::NOT_SIGNED_IN.to_string());
        }
        self.changed
            .said("the keys that changed have not been listed yet")
    }

    /// Every published key row of the signed-in account, as the key
    /// roots directory holds them: its own row, its key roots, and its
    /// key for each app. It is answered again when the directory says
    /// one of them was published, replaced or removed. Only the
    /// directory's own view may open a query of it. It fails with
    /// `not-signed-in` if nobody is signed in, and with the reason, in
    /// words, if the directory could not be read.
    fn published_keys(&self) -> Result<PublishedKeys, String> {
        RESOLVED.with(|resolved| resolved.set((resolved.get().0, true)));
        if self.user.is_empty() {
            return Err(live::NOT_SIGNED_IN.to_string());
        }
        self.published
            .said("the key roots directory has not answered yet")
    }
}

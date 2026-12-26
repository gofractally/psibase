//! The plugin's live schema (`accounts_client_api::live`), answered from
//! what the plugin holds of the person's decisions and from nothing else: a
//! resolver never waits and asks nobody. (Whoever runs the query has them
//! read first: `evaluate` in the crate's root.)

use crate::api::live::{self, Asking, AskingPages, TrustedApp, TrustedPages};

/// The person's decisions, as the plugin's own rows say them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Decisions {
    /// The requests that wait, oldest first.
    pub asked: Vec<Asking>,
    pub trusted: Vec<TrustedApp>,
    /// The requests about an account's pages that wait, oldest first.
    pub asked_pages: Vec<AskingPages>,
    pub trusted_pages: Vec<TrustedPages>,
}

pub struct Root {
    /// The signed-in account; empty: nobody.
    pub user: String,
    pub decisions: Decisions,
}

impl Root {
    fn signed_in(&self) -> Result<(), String> {
        match self.user.is_empty() {
            true => Err(live::NOT_SIGNED_IN.to_string()),
            false => Ok(()),
        }
    }
}

// THE `///` LINES OF THE RESOLVERS BELOW ARE PUBLISHED: each is its field's
// description for whoever reads this plugin's query schema.
#[psio::graphql_object(name = "Query")]
impl Root {
    /// The requests of other apps to replace an account's program that
    /// wait for the person's decision, oldest first. Only the Accounts
    /// app's own view may select it; it fails with `not-signed-in` if
    /// nobody is signed in.
    fn requests(&self) -> Result<Vec<Asking>, String> {
        self.signed_in()?;
        Ok(self.decisions.asked.clone())
    }

    /// One request that waits for the person's decision, by its id; null
    /// if it is not waiting (any more). Only the Accounts app's own view
    /// may select it; it fails with `not-signed-in` if nobody is signed in.
    fn request(&self, id: String) -> Result<Option<Asking>, String> {
        self.signed_in()?;
        Ok(self
            .decisions
            .asked
            .iter()
            .find(|row| row.id == id)
            .cloned())
    }

    /// The apps the person always trusts to replace an account's program,
    /// each with the account it is trusted for. Only the Accounts app's
    /// own view may select it; it fails with `not-signed-in` if nobody is
    /// signed in.
    fn trusted(&self) -> Result<Vec<TrustedApp>, String> {
        self.signed_in()?;
        Ok(self.decisions.trusted.clone())
    }

    /// The requests of other apps to publish an account's pages, or to
    /// take them down, that wait for the person's decision, oldest first.
    /// Only the Accounts app's own view may select it; it fails with
    /// `not-signed-in` if nobody is signed in.
    fn page_requests(&self) -> Result<Vec<AskingPages>, String> {
        self.signed_in()?;
        Ok(self.decisions.asked_pages.clone())
    }

    /// One request about an account's pages that waits for the person's
    /// decision, by its id; null if it is not waiting (any more). Only the
    /// Accounts app's own view may select it; it fails with
    /// `not-signed-in` if nobody is signed in.
    fn page_request(&self, id: String) -> Result<Option<AskingPages>, String> {
        self.signed_in()?;
        Ok(self
            .decisions
            .asked_pages
            .iter()
            .find(|row| row.id == id)
            .cloned())
    }

    /// The apps the person always trusts to publish an account's pages,
    /// each with the account it is trusted for. Only the Accounts app's
    /// own view may select it; it fails with `not-signed-in` if nobody is
    /// signed in.
    fn trusted_pages(&self) -> Result<Vec<TrustedPages>, String> {
        self.signed_in()?;
        Ok(self.decisions.trusted_pages.clone())
    }
}

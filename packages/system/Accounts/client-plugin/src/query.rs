//! The plugin's live schema (`accounts_client_api::live`), answered from
//! what the plugin holds of the person's decisions and from what the open
//! query read of the chain, and from nothing else: a resolver never waits
//! and asks nobody. (Whoever runs the query has the decisions read first,
//! and reads what a run NOTED of the chain before it runs the query once
//! more: `evaluate` in the crate's root.)

use crate::api::live::{self, Asking, AskingPages, TrustedApp, TrustedPages};
use psibase::AccountNumber;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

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

/// What ONE OPEN QUERY read of the chain: whom each account it names has
/// its signing done by, as the accounts service said it when the query was
/// opened. It is that query's own for as long as the query is open: the
/// accounts service says a change to the account alone, so nothing tells
/// the plugin when to read another account again, and a query opened later
/// reads anew.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Chain {
    /// The auth service of each account that was read, by the name as the
    /// query writes it (two spellings of one number are two names: the
    /// accounts service finds an account by the spelling it is registered
    /// under). None: no account has the name.
    pub auth_services: BTreeMap<String, Option<String>>,
    /// Why the accounts service could not be read, where it could not: the
    /// field's failure for as long as the query is open. Never taken for
    /// "no account has the name".
    pub unread: Option<String>,
    /// The block what was read is as of (0: nothing was read, or the node
    /// did not say).
    pub block: u32,
}

pub struct Root {
    /// The signed-in account; empty: nobody.
    pub user: String,
    pub decisions: Decisions,
    /// What the open query read of the chain so far.
    pub chain: Chain,
    /// The accounts this run asked about that `chain` says nothing of:
    /// noted by the resolver, each once, in the order met.
    pub wanted: RefCell<Vec<String>>,
    /// Whether this run selected anything of the chain.
    pub of_chain: Cell<bool>,
}

impl Root {
    pub fn new(user: String, decisions: Decisions, chain: Chain) -> Root {
        Root {
            user,
            decisions,
            chain,
            wanted: RefCell::default(),
            of_chain: Cell::new(false),
        }
    }

    fn signed_in(&self) -> Result<(), String> {
        match self.user.is_empty() {
            true => Err(live::NOT_SIGNED_IN.to_string()),
            false => Ok(()),
        }
    }

    /// Whom the account `name` names has its signing done by, as the open
    /// query read it. None: no account has the name; or it is not read
    /// yet (noted, and read before the next run).
    fn auth_service(&self, name: &str) -> Option<String> {
        // (Text that is no account's is asked of nobody: no account has it.)
        AccountNumber::from_text(name)?;
        if let Some(said) = self.chain.auth_services.get(name) {
            return said.clone();
        }
        let mut wanted = self.wanted.borrow_mut();
        if !wanted.iter().any(|noted| noted == name) {
            wanted.push(name.to_string());
        }
        None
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

    /// Whom each of the accounts named has its signing done by (its auth
    /// service): one entry for each name, in the order given; the auth
    /// service's name as it is registered, or null at the place of a name
    /// no account has. At most 64 names; more is this field's failure, not
    /// a shorter answer. It is as the chain said it when the query was
    /// opened, and is not followed. Only the Accounts app's own view may
    /// select it; it fails with `not-signed-in` if nobody is signed in.
    fn auth_services(&self, accounts: Vec<String>) -> Result<Vec<Option<String>>, String> {
        self.signed_in()?;
        self.of_chain.set(true);
        if accounts.len() > live::MAX_AUTH_SERVICES {
            return Err(live::too_many_accounts(accounts.len()));
        }
        if let Some(why) = &self.chain.unread {
            return Err(why.clone());
        }
        Ok(accounts
            .iter()
            .map(|name| self.auth_service(name))
            .collect())
    }
}

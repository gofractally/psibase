//! The plugin's live schema (`contacts_client_api::live`), answered from
//! what the plugin holds and from nothing else: a resolver never waits and
//! asks nobody. (Whoever runs the query has the rows read first, and has
//! Profiles asked about the accounts a run showed: `evaluate` in the
//! crate's root.)

use crate::api::live::{self, Asking, Contact, ContactPage, Granted, Status};
use crate::{held, people, Kept};
use psibase::AccountNumber;
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;

pub struct Root {
    /// The signed-in account; empty: nobody.
    pub user: String,
    /// The accounts this run showed.
    pub shown: RefCell<BTreeSet<String>>,
    /// This run showed a window of the list.
    pub listed: Cell<bool>,
    /// This run said whether Profiles lets Contacts read.
    pub status: Cell<bool>,
}

impl Root {
    pub fn new(user: String) -> Root {
        Root {
            user,
            shown: RefCell::default(),
            listed: Cell::new(false),
            status: Cell::new(false),
        }
    }

    fn signed_in(&self) -> Result<(), String> {
        match self.user.is_empty() {
            true => Err(live::NOT_SIGNED_IN.to_string()),
            false => Ok(()),
        }
    }

    /// A contact as a view shows it: with what is held of what the account
    /// says of itself, unless the user turned that off.
    fn as_shown(&self, row: &Kept, profiles_on: bool) -> Contact {
        self.shown.borrow_mut().insert(row.account.clone());
        let seen = profiles_on
            .then(|| people::seen(&row.account))
            .flatten()
            .unwrap_or_default();
        Contact {
            account: row.account.clone(),
            nickname: row.nickname.clone(),
            note: row.note.clone(),
            added_at: row.added_at,
            display_name: seen.display_name,
            bio: seen.bio,
            picture: seen.picture,
            picture_block: seen.picture_block,
        }
    }
}

// THE `///` LINES OF THE RESOLVERS BELOW ARE PUBLISHED: each is its field's
// description for whoever reads this plugin's query schema.
#[psio::graphql_object(name = "Query")]
impl Root {
    /// A window of the user's list: `first` contacts (at most 200) after
    /// the first `skip`, in the order the list is shown in. With `prefix`:
    /// of the contacts whose nickname begins with it (letter case does not
    /// matter). Only the Contacts app's own view may select it; it fails
    /// with `not-signed-in` if nobody is signed in.
    fn contacts(
        &self,
        skip: u32,
        first: u32,
        prefix: Option<String>,
    ) -> Result<ContactPage, String> {
        self.signed_in()?;
        if first > live::MAX_WINDOW {
            return Err(format!(
                "at most {} contacts are in one window",
                live::MAX_WINDOW
            ));
        }
        self.listed.set(true);
        let prefix = prefix.map(|p| p.trim().to_lowercase());
        Ok(held(|h| {
            let (rows, total) = h.window(skip as usize, first as usize, prefix.as_deref());
            ContactPage {
                rows: rows
                    .into_iter()
                    .map(|row| self.as_shown(row, h.profiles_on))
                    .collect(),
                total: total as u32,
            }
        }))
    }

    /// One contact, by its account; null if it is not in the list. Only
    /// the Contacts app's own view may select it; it fails with
    /// `not-signed-in` if nobody is signed in.
    fn contact(&self, account: String) -> Result<Option<Contact>, String> {
        self.signed_in()?;
        let Ok(name) = AccountNumber::from_exact(account.trim().to_lowercase().as_str()) else {
            return Ok(None);
        };
        Ok(held(|h| {
            h.row(&name.to_string())
                .map(|row| self.as_shown(row, h.profiles_on))
        }))
    }

    /// How many contacts there are, whether what accounts say of
    /// themselves is shown, and how many requests wait. Only the Contacts
    /// app's own view may select it; it fails with `not-signed-in` if
    /// nobody is signed in.
    fn status(&self) -> Result<Status, String> {
        self.signed_in()?;
        self.status.set(true);
        Ok(held(|h| Status {
            contacts: h.len() as u32,
            profiles_on: h.profiles_on,
            profiles_refused: h.profiles_on && people::refused(),
            waiting: h.asked.len() as u32,
        }))
    }

    /// The apps the user let ask which account a name stands for, in the
    /// order of their names. Only the Contacts app's own view may select
    /// it; it fails with `not-signed-in` if nobody is signed in.
    fn permissions(&self) -> Result<Vec<Granted>, String> {
        self.signed_in()?;
        Ok(held(|h| {
            h.permissions
                .values()
                .map(|row| Granted {
                    app: row.app.clone(),
                    what: row.what.clone(),
                    since: row.since,
                })
                .collect()
        }))
    }

    /// The requests of other apps that wait for the user's decision. Only
    /// the Contacts app's own view may select it; it fails with
    /// `not-signed-in` if nobody is signed in.
    fn requests(&self) -> Result<Vec<Asking>, String> {
        self.signed_in()?;
        Ok(held(|h| h.asked.values().map(asking).collect()))
    }

    /// One request that waits for the user's decision, by its id; null if
    /// it is not waiting (any more). Only the Contacts app's own view may
    /// select it; it fails with `not-signed-in` if nobody is signed in.
    fn request(&self, id: String) -> Result<Option<Asking>, String> {
        self.signed_in()?;
        Ok(held(|h| h.asked.get(&id).map(asking)))
    }
}

fn asking(row: &crate::Asked) -> Asking {
    Asking {
        id: row.id.clone(),
        app: row.app.clone(),
        origin: row.origin.clone(),
        what: row.what.clone(),
        text: row.text.clone(),
        asked_at: row.asked_at,
    }
}

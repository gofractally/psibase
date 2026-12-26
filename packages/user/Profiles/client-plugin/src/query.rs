//! The plugin's live schema (`profiles_client_api::live`), answered from
//! the plugin's picture and from nothing else.
//!
//! A resolver never waits and asks nobody: what it needs and is not held
//! it NOTES ([`Root::needs`]) and answers empty for the moment; whoever
//! runs the query then has that read and runs it once more. Who is asking
//! was decided before the query ran ([`Caller`]): a field the asker may not
//! read fails, with the reason.

use crate::api::live::{self, Asking, Granted, Mine, Permission, Picture, Profile};
use crate::api::what;
use crate::picture::{self, PictureChange, Reads};
use psibase::AccountNumber;
use std::cell::{Cell, RefCell};

/// Who opened the query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Caller {
    /// This app's own view.
    Own,
    /// Another app's plugin, for its own page.
    App(String),
}

/// The user's decisions, as the plugin's own rows say them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Decisions {
    pub granted: Vec<Granted>,
    pub declined: Vec<Granted>,
    pub asked: Vec<Asking>,
}

pub struct Root {
    pub caller: Caller,
    /// The signed-in account; empty: nobody.
    pub user: String,
    /// None: not read yet (a resolver that needs them says so).
    pub decisions: Option<Decisions>,
    /// What this run selected of the chain.
    pub reads: RefCell<Reads>,
    /// Whether this run needed the user's decisions.
    pub needs_decisions: Cell<bool>,
    /// Whether the answer includes what the chain has not yet said.
    pub pending: Cell<bool>,
}

impl Root {
    pub fn new(caller: Caller, user: String, decisions: Option<Decisions>) -> Root {
        Root {
            caller,
            user,
            decisions,
            reads: RefCell::default(),
            needs_decisions: Cell::new(false),
            pending: Cell::new(false),
        }
    }

    fn own(&self) -> Result<(), String> {
        match self.caller {
            Caller::Own => Ok(()),
            Caller::App(_) => Err(live::NOT_YOURS.to_string()),
        }
    }

    fn decisions(&self) -> Option<&Decisions> {
        if self.decisions.is_none() {
            self.needs_decisions.set(true);
        }
        self.decisions.as_ref()
    }

    /// What the user decided about the asking app. `app` is the broker's
    /// NAME for it; a yes and a no are kept under the app's key, and a
    /// request names the app as the broker did (`crate::app_key`).
    fn decided(&self, app: &str) -> Permission {
        let key = crate::app_key(app);
        let (state, since) = match self.decisions() {
            None => (live::state::NONE, 0),
            Some(d) => {
                if let Some(row) = d.granted.iter().find(|row| row.app == key) {
                    (live::state::GRANTED, row.since)
                } else if let Some(row) = d.declined.iter().find(|row| row.app == key) {
                    (live::state::DECLINED, row.since)
                } else if let Some(row) = d.asked.iter().find(|row| crate::app_key(&row.app) == key)
                {
                    (live::state::ASKED, row.asked_at)
                } else {
                    (live::state::NONE, 0)
                }
            }
        };
        Permission {
            what: what::PROFILES.to_string(),
            state: state.to_string(),
            since,
        }
    }

    /// Whether the asker may read profiles: its own view may; another
    /// app's plugin with the user's permission, and only for a user.
    fn may_read(&self) -> Result<(), String> {
        let Caller::App(app) = &self.caller else {
            return Ok(());
        };
        if self.user.is_empty() {
            return Err(live::NOT_SIGNED_IN.to_string());
        }
        match self.decided(app).state.as_str() {
            live::state::GRANTED => Ok(()),
            live::state::DECLINED => Err(live::DECLINED.to_string()),
            _ => Err(live::NEEDS_PERMISSION.to_string()),
        }
    }

    /// The signed-in account; None: nobody.
    ///
    /// AN ACCOUNT IS A NUMBER, AND IS COMPARED AS ONE. `user` is the NAME
    /// the host says is signed in; an account asked about is known by its
    /// number, whose text for an account whose name does not fit it (a
    /// hashed account) is `#…` and never the name. Whether an account is
    /// the user's own is therefore said by the two numbers, never by two
    /// texts (`psibase_client_plugin::names`, gofractally/psibase#2718).
    fn user_account(&self) -> Option<AccountNumber> {
        AccountNumber::from_exact(&self.user)
            .ok()
            .filter(|user| user.value != 0)
    }

    /// The account's profile as it is held, with the user's own
    /// unconfirmed changes over it. None: it has made none (or nothing is
    /// held yet: noted, and read before the next run).
    fn held(&self, account: AccountNumber) -> Option<Profile> {
        self.reads.borrow_mut().profiles.insert(account);
        let row = picture::row(account);
        let mut profile = row.filter(|row| row.found).map(|row| Profile {
            account: account.to_string(),
            display_name: row.display_name,
            bio: row.bio,
            picture: row.picture,
            picture_block: row.picture_block,
        });
        if Some(account) == self.user_account() {
            if let Some(change) = picture::unconfirmed() {
                if let Some(words) = change.words {
                    self.pending.set(true);
                    let p = profile.get_or_insert_with(|| Profile {
                        account: account.to_string(),
                        ..Profile::default()
                    });
                    p.display_name = words.display_name;
                    p.bio = words.bio;
                }
                // (A picture that was set and is not yet confirmed has no
                // address: only the user's own view shows its bytes.)
                if let (Some(PictureChange::Removed), Some(p)) = (&change.picture, &mut profile) {
                    self.pending.set(true);
                    p.picture = String::new();
                }
            }
        }
        profile
    }

    fn provider_held(&self, account: AccountNumber) -> String {
        self.reads.borrow_mut().providers.insert(account);
        if Some(account) == self.user_account() {
            if let Some(origin) = picture::unconfirmed().and_then(|change| change.provider) {
                self.pending.set(true);
                return origin;
            }
        }
        picture::provider(account).unwrap_or_default()
    }
}

/// The account a query names, by one of its texts.
fn account(name: &str) -> Option<AccountNumber> {
    AccountNumber::from_exact(name).ok()
}

// THE `///` LINES OF THE RESOLVERS BELOW ARE PUBLISHED: each is its field's
// description for whoever reads this plugin's query schema (what it is, who
// may select it, when it fails). Notes on how it is answered are `//`.
#[psio::graphql_object(name = "Query")]
impl Root {
    /// An account's profile; null if the account has made none. The
    /// Profiles app's own view may always select it. Another app's plugin
    /// may once the user has let that app read profiles: until then the
    /// field fails with `needs-permission` (the app asks with
    /// `request_permission`), with `declined` if the user said no, and
    /// with `not-signed-in` if nobody is signed in.
    fn profile(&self, account: String) -> Result<Option<Profile>, String> {
        self.may_read()?;
        let asked =
            self::account(&account).ok_or_else(|| format!("{account} is not an account"))?;
        Ok(self.held(asked))
    }

    /// The profiles of several accounts in one answer: one entry for each,
    /// in the order given. An account that has made none (or a name that
    /// is no account) is null at its place. At most 200 accounts; more is
    /// this field's failure, not a shorter answer. Who may select it, and
    /// how it fails, is as for `profile`.
    fn profiles(&self, accounts: Vec<String>) -> Result<Vec<Option<Profile>>, String> {
        self.may_read()?;
        if accounts.len() > live::MAX_PROFILES {
            return Err(format!(
                "at most {} profiles are read in one query",
                live::MAX_PROFILES
            ));
        }
        Ok(accounts
            .into_iter()
            .map(|asked| self::account(&asked).and_then(|asked| self.held(asked)))
            .collect())
    }

    /// An account's preferred provider (a node's origin, such as
    /// `https://node.example`); empty if it has named none. Who may select
    /// it, and how it fails, is as for `profile`.
    fn provider(&self, account: String) -> Result<String, String> {
        self.may_read()?;
        let asked =
            self::account(&account).ok_or_else(|| format!("{account} is not an account"))?;
        Ok(self.provider_held(asked))
    }

    /// Whether the asking app may read `what` (`profiles`), and since when.
    /// Any app's plugin may select it, about itself, and it asks the user
    /// nothing. It does not fail with `needs-permission` or `declined`: the
    /// answer's `state` says which it is.
    fn permission(&self, what: String) -> Result<Permission, String> {
        if what != what::PROFILES {
            return Err(format!("{what} is nothing Profiles gives a permission for"));
        }
        Ok(match &self.caller {
            Caller::Own => Permission {
                what,
                state: live::state::GRANTED.to_string(),
                since: 0,
            },
            Caller::App(app) => self.decided(app),
        })
    }

    /// The signed-in user's own profile. Only the Profiles app's own view
    /// may select it; it fails with `not-signed-in` if nobody is signed in.
    fn me(&self) -> Result<Mine, String> {
        self.own()?;
        // (What is held of the user is held by the account's number; the
        // user is said by the name signed in with.)
        let Some(user) = self.user_account() else {
            return Err(live::NOT_SIGNED_IN.to_string());
        };
        self.reads.borrow_mut().profiles.insert(user);
        let row = picture::row(user).unwrap_or_default();
        let mut mine = Mine {
            account: self.user.clone(),
            display_name: row.display_name,
            bio: row.bio,
            picture: row.picture,
            picture_block: row.picture_block,
            unsaved_picture: None,
            provider: self.provider_held(user),
        };
        if let Some(change) = picture::unconfirmed() {
            self.pending.set(true);
            if let Some(words) = change.words {
                mine.display_name = words.display_name;
                mine.bio = words.bio;
            }
            match change.picture {
                Some(PictureChange::Set {
                    content_type,
                    image,
                }) => {
                    mine.unsaved_picture = Some(Picture {
                        content_type,
                        image,
                    })
                }
                Some(PictureChange::Removed) => mine.picture = String::new(),
                None => {}
            }
        }
        Ok(mine)
    }

    /// The apps the user let read profiles. Only the Profiles app's own
    /// view may select it.
    fn permissions(&self) -> Result<Vec<Granted>, String> {
        self.own()?;
        Ok(self
            .decisions()
            .map(|d| d.granted.clone())
            .unwrap_or_default())
    }

    /// The apps the user said no to. Only the Profiles app's own view may
    /// select it.
    fn declined(&self) -> Result<Vec<Granted>, String> {
        self.own()?;
        Ok(self
            .decisions()
            .map(|d| d.declined.clone())
            .unwrap_or_default())
    }

    /// The requests to read profiles that wait for the user's decision.
    /// Only the Profiles app's own view may select it.
    fn requests(&self) -> Result<Vec<Asking>, String> {
        self.own()?;
        Ok(self
            .decisions()
            .map(|d| d.asked.clone())
            .unwrap_or_default())
    }

    /// One request that waits for the user's decision, by its id; null if
    /// it is not waiting (any more). Only the Profiles app's own view may
    /// select it.
    fn request(&self, id: String) -> Result<Option<Asking>, String> {
        self.own()?;
        Ok(self
            .decisions()
            .and_then(|d| d.asked.iter().find(|row| row.id == id).cloned()))
    }
}

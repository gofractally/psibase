//! The plugin's live schema (`roles_client_api::live`), answered from the
//! plugin's picture and from nothing else: a resolver never waits and asks
//! nobody. Who is asking was decided before the query ran (`live` is for
//! this app's own view), and what the picture holds was read before it.

use crate::api::live::{self, Role};

/// What the picture holds of the registry's answer, for one run of a query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held {
    /// Nothing was read yet.
    Nothing,
    /// The registry's rows, all of them, as it answered them.
    Rows(Vec<Role>),
    /// The registry could not be read: why, in words.
    Failed(String),
}

/// WHICH ACCOUNTS A PERSON IS NOT SHOWN AS A ROLE: a service's own
/// sub-account, an account name with a `+` in it (`roles+1`). Installing a
/// package writes rows of ownership for them, and they are not something a
/// person acts as. THE ONE PLACE this is said: change it here.
pub fn is_sub_account(account: &str) -> bool {
    account.contains('+')
}

/// The registry's rows as this app's own view is answered them: without
/// the rows of sub-accounts ([`is_sub_account`]). That the registry left
/// rows out of its answer (`more`, which it says on its last row) is said
/// on the last row that is answered here.
pub fn shown(rows: &[Role]) -> Vec<Role> {
    let cut = rows.iter().any(|row| row.more == Some(true));
    let mut shown: Vec<Role> = rows
        .iter()
        .filter(|row| !is_sub_account(&row.account))
        .map(|row| Role {
            more: None,
            ..row.clone()
        })
        .collect();
    if let (true, Some(last)) = (cut, shown.last_mut()) {
        last.more = Some(true);
    }
    shown
}

pub struct Root {
    /// The signed-in account; empty: nobody.
    pub user: String,
    pub held: Held,
}

// THE `///` LINES OF THE RESOLVER BELOW ARE PUBLISHED: they are the
// field's description for whoever reads this plugin's query schema (what
// it is, who may select it, when it fails). Notes on how it is answered
// are `//`.
#[psio::graphql_object(name = "Query")]
impl Root {
    /// The accounts the signed-in person may act as, as the roles
    /// registry says them: their own roles, and under each the roles
    /// that role has in turn (`via` names the account they are reached
    /// through). The accounts owned outright come after the others. A
    /// service's own sub-accounts (a name with a `+`) are left out. Only
    /// the Roles app's own view may open a query of it. It fails with
    /// `not-signed-in` if nobody is signed in, and with the reason, in
    /// words, if the registry could not be read.
    fn roles_of(&self) -> Result<Vec<Role>, String> {
        if self.user.is_empty() {
            return Err(live::NOT_SIGNED_IN.to_string());
        }
        match &self.held {
            Held::Rows(rows) => Ok(shown(rows)),
            Held::Failed(why) => Err(why.clone()),
            Held::Nothing => Err("the roles registry has not answered yet".to_string()),
        }
    }
}

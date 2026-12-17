//! The plugin's live schema (`auth_delg_client_api::live`), answered from
//! what the plugin holds and from nothing else: a resolver never waits
//! and asks nobody. (Whoever runs the query has it read first: `evaluate`
//! in the crate's root.)

use crate::api::live::{self, Owner};

pub struct Root {
    /// The signed-in account; empty: nobody.
    pub user: String,
    /// Its owner as it is held; none: it has none.
    pub owner: Option<String>,
}

// THE `///` LINES OF THE RESOLVERS BELOW ARE PUBLISHED: each is its field's
// description for whoever reads this plugin's query schema.
#[psio::graphql_object(name = "Query")]
impl Root {
    /// The signed-in account and the account that owns it; null if it has
    /// no owner under this service. It fails with `not-signed-in` if
    /// nobody is signed in.
    fn owner(&self) -> Result<Option<Owner>, String> {
        if self.user.is_empty() {
            return Err(live::NOT_SIGNED_IN.to_string());
        }
        Ok(self.owner.clone().map(|owner| Owner {
            account: self.user.clone(),
            owner,
        }))
    }

    /// Whether changes made elsewhere arrive by themselves. False: the
    /// answer is as of when the query was opened.
    fn followed(&self) -> bool {
        // (The service says no event when an owner changes: there is
        // nothing to follow.)
        false
    }
}

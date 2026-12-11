//! The app store, `appstore` (`packages/user/AppStore`, STORE.md): the
//! actions a client sends it. The service itself declares them
//! (`packages/user/AppStore/service/src/lib.rs`).

#[crate::service(name = "appstore", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
pub mod service {
    use crate::AccountNumber;

    /// The sender lists itself as an app, or brings its listing up to
    /// date: `folder` is the deployed folder (a path of its files),
    /// `site` that folder's sub-folder that is the sender's site now.
    #[action]
    fn list(folder: String, site: String, name: String, line: String, category: String) {
        unimplemented!()
    }

    /// The sender takes itself out of the store.
    #[action]
    fn unlist() {
        unimplemented!()
    }

    /// Removes the listing of `app` if its site is no longer the site it
    /// was listed with. Anyone.
    #[action]
    fn refresh(app: AccountNumber) -> bool {
        unimplemented!()
    }

    /// The sender adds `app` to its dock.
    #[action]
    fn add(app: AccountNumber) {
        unimplemented!()
    }

    /// The sender removes `app` from its dock.
    #[action]
    fn remove(app: AccountNumber) {
        unimplemented!()
    }

    /// Sets the apps featured at the top of the store's front page. The
    /// store's own account only.
    #[action]
    fn setFeatured(apps: Vec<AccountNumber>) {
        unimplemented!()
    }

    /// Sets the apps everybody has without adding them. The store's own
    /// account only.
    #[action]
    fn setPreAdded(apps: Vec<AccountNumber>) {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}

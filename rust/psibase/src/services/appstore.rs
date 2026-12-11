//! The app store, `appstore` (`packages/user/AppStore`, STORE.md): the
//! actions a client sends it. The service itself declares them
//! (`packages/user/AppStore/service/src/lib.rs`).

#[crate::service(name = "appstore", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
pub mod service {
    use crate::{AccountNumber, Audience};

    /// The sender lists itself as an app, or brings its listing up to
    /// date: `folder` is where its listing is in its files (`/site` for a
    /// deployed app folder). The sender must have a site.
    #[action]
    fn list(folder: String, name: String, line: String, category: String) {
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

    /// `app` is listed, or its listing changed: the row's new values.
    #[event(history)]
    pub fn listed(audience: Audience, app: AccountNumber, name: String, line: String, category: u8, folder_id: String, published: u32, updated: u32) {}

    /// `app` is no longer listed.
    #[event(history)]
    pub fn unlisted(audience: Audience, app: AccountNumber) {}

    /// `account` added (`on`) or removed `app`; `count`: how many have it now.
    #[event(history)]
    pub fn added(audience: Audience, account: AccountNumber, app: AccountNumber, on: bool, count: u64) {}

    /// `account` removed the pre-added `app` from its own dock, or took it back.
    #[event(history)]
    pub fn shown(audience: Audience, account: AccountNumber, app: AccountNumber, on: bool) {}

    /// The pre-added apps are now these.
    #[event(history)]
    pub fn preAddedSet(audience: Audience, apps: Vec<AccountNumber>) {}

    /// The featured apps are now these.
    #[event(history)]
    pub fn featuredSet(audience: Audience, apps: Vec<AccountNumber>) {}
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}

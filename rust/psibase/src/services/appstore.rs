//! The app store, `appstore` (`packages/user/AppStore`, STORE.md): the
//! actions a client sends it. The service itself declares them
//! (`packages/user/AppStore/service/src/lib.rs`).

#[crate::service(name = "appstore", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
pub mod service {
    use crate::{AccountNumber, Audience};

    /// Publish the sender's staged folder as its site, if its content id
    /// still equals `expected`. Preserve an active listing of `/site`.
    #[action]
    fn release(folder: String, expected: String) {
        unimplemented!()
    }

    /// The sender lists itself as an app, or brings its listing up to
    /// date: `folder` is where its listing is in its files (`/site` for a
    /// deployed app folder). The sender must have a site.
    #[action]
    fn list(folder: String, name: String, line: String, category: String) {
        unimplemented!()
    }

    /// `list`, for a package's postinstall and postboot: where the sender
    /// has no site yet, or `folder` is not there yet, nothing is listed
    /// and the answer is false, with no error. True: listed.
    #[action]
    fn listIfReady(folder: String, name: String, line: String, category: String) -> bool {
        unimplemented!()
    }

    /// The sender takes itself out of the store.
    #[action]
    fn unlist() {
        unimplemented!()
    }

    /// Removes the listing of `app` if it is no longer true: the account
    /// has no site, or the folder it listed is not what it was. Anyone.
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

    /// The apps everybody has, as the package has them: kept only where
    /// no list was ever set (what installing the package sends). The
    /// store's own account only.
    #[action]
    fn initPreAdded(apps: Vec<AccountNumber>) {
        unimplemented!()
    }

    /// The sender rates `app`, `stars` from 1 to 5, with `text` (plain
    /// text, at most 1,000 characters, may be empty). The sender must
    /// have the app. Sent again, it replaces the sender's review.
    #[action]
    fn review(app: AccountNumber, stars: u8, text: String) {
        unimplemented!()
    }

    /// The sender removes its own review of `app`.
    #[action]
    fn removeReview(app: AccountNumber) {
        unimplemented!()
    }

    /// `account` reviewed `app` with `stars`; `was`: the stars of the
    /// review this replaced, 0 if it is new. `reviews`, `sum`: how many
    /// reviews the app has now and all their stars together.
    #[event(history)]
    pub fn reviewed(
        audience: Audience,
        account: AccountNumber,
        app: AccountNumber,
        stars: u8,
        was: u8,
        time: u32,
        reviews: u64,
        sum: u64,
    ) {
    }

    /// `account` removed its review of `app`, which had `stars`.
    #[event(history)]
    pub fn reviewRemoved(
        audience: Audience,
        account: AccountNumber,
        app: AccountNumber,
        stars: u8,
        reviews: u64,
        sum: u64,
    ) {
    }

    /// `app` is listed, or its listing changed: the row's new values.
    #[event(history)]
    pub fn listed(
        audience: Audience,
        app: AccountNumber,
        name: String,
        line: String,
        category: u8,
        folder_id: String,
        published: u32,
        updated: u32,
    ) {
    }

    /// `app` is no longer listed.
    #[event(history)]
    pub fn unlisted(audience: Audience, app: AccountNumber) {}

    /// `account` added (`on`) or removed `app`; `count`: how many have it now.
    #[event(history)]
    pub fn added(
        audience: Audience,
        account: AccountNumber,
        app: AccountNumber,
        on: bool,
        count: u64,
    ) {
    }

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

//! The directory of KEY ROOTS (the owner's ruling of 2026-12-12;
//! `packages/user/Vault/README.md`, "Key roots").
//!
//! An account has two roots, each an extended public key on secp256k1 (a
//! compressed point and a 32-byte chain code, 65 bytes): one that things
//! are sealed to (`enc_root`), one that its signatures are checked under
//! (`sig_root`). From a root and an app's account number ANYBODY derives
//! the account's public key in that app (`psibase_app_keys::app_public`),
//! so an account can be written to in an app it has never opened. The
//! private halves never leave the account's vault.
//!
//! WHO MAY SET A ROW: the account, in a transaction it signs. Nobody else,
//! and there is no path for a sponsor: whoever could set an account's
//! roots could read what is sealed to it. The chain's word that the roots
//! are the account's own is that signature and nothing else.
//!
//! VERSIONS. The first pair is version 1; every change is the next. A
//! change names the version it replaces (`expectVersion`; 0: none), so two
//! devices cannot each replace the other's unknowingly. ("From none" over
//! a pair that is there does nothing and succeeds: see `set`.) The pair that was
//! replaced is KEPT (`History`), with when it was replaced: a signature
//! made under an old root can still be checked, and a peer that pinned a
//! version can see that it moved on. Nothing is ever removed.
//!
//! ONE PAIR AN ACCOUNT, FOR EVERY APP. Nothing here is per app.
//!
//! EVERY INPUT IS BOUNDED AND CHECKED before anything is stored: the suite
//! is one this service knows; each root is 65 bytes whose first 33 are a
//! point of the curve (checked here, with the curve's arithmetic, so that
//! no reader meets a root no key can be made from); the two differ. `set`
//! reads one row and writes at most two.
//!
//! STORAGE, in the node's billed bytes (measured by the tests): the first
//! `set` adds one row; a change rewrites it (the same size) and adds one
//! `History` row. The account that sets pays.

//!
//! EACH APP'S OWN KEY, AND FIRST CONTACT (`../APP-KEYS-DESIGN.md`). Beside
//! the roots, which stay until signing is ruled:
//!
//! - `Account`: an account's FIRST-CONTACT extended public key, one an
//!   account. From it and an app's number anybody derives the key to seal
//!   to for an app the account has not opened.
//! - `AppKey`: the ONE key an account publishes for an app (the owner,
//!   2026-12-13: "key rows should be limited to one per app"): a plain
//!   key, or an extended one, as the app chose.
//!
//! WHO WRITES THEM: the account, in a transaction it signs
//! (`publishAccount`, `publishAppKey`, `removeAppKey`). And ONE other
//! writer, once: `auth-sig`, inside the action that creates the account,
//! writes the first-contact key the new account handed over with its
//! owner and active keys (`initAccount`), so that an account is reachable
//! from its first block.
//!
//! THE `publish` ACTIONS ONLY CREATE, AND DO NOT ABORT FOR WHAT THE CHAIN
//! HOLDS. They ride at the end of a transaction the person is making for
//! something else; a refusal would take that transaction down. Where the
//! row is there (the same key, or another: another device's passkey got
//! there first) they do nothing and succeed, and the reader of the row
//! finds out which. They abort only for arguments this service does not
//! take, which an honest sender never sends.
//!
//! WHO IS TOLD (`KeyRootsUi::KeyPublished`, a UI event): THE ACCOUNT, AND
//! NOBODY ELSE, when a published key row of its own is written or removed:
//! its row for an app (`publishAppKey` that found no row, `removeAppKey`
//! that found one; the row's kind, 1 or 2), its own row (`publishAccount`
//! that found no row, `initAccount`, `removeAccount` that found one; kind
//! 3, no app), its roots (`set` that wrote a pair; kind 4, no app). An
//! action that leaves the row as it is says nothing, and neither does
//! `publishStatement` (a statement key is no row of its own, and nothing
//! uses one yet). The event is 19 bytes of data
//! (`key_roots_core::KEY_PUBLISHED_DATA`: the account, the app, the kind,
//! `on`), 58 with its one reader and what names the event
//! (`KEY_PUBLISHED_RECORD`); the node keeps none of it and bills no
//! storage for it. What it costs is one host call and one copy of those
//! 58 bytes into the block's buffer, in the transaction that changes the
//! row; a transaction that changes none of these rows pays nothing.

/// The suite this service knows: `psibase_app_keys::SUITE`.
pub const SUITE: u8 = psibase_app_keys::SUITE;
/// A root: a compressed point, then its chain code.
pub const ROOT_LEN: usize = psibase_app_keys::XPUB_LEN;

pub const NOT_AT_VERSION: &str = "the roots are not at the version expected";
pub const UNKNOWN_SUITE: &str = "a suite this service does not know";
pub const NOT_A_ROOT: &str =
    "a root is 65 bytes: a compressed point of secp256k1, then a chain code";
pub const SAME_ROOT: &str = "the root that is sealed to and the root that signs must differ";
pub const UNCHANGED: &str = "these are the account's roots already";

/// The suite of an app's keys and of first contact: `psibase_app_keys::APP_KEYS_SUITE`.
pub const APP_KEYS_SUITE: u8 = psibase_app_keys::APP_KEYS_SUITE;
/// The kinds of key an app publishes (1: plain, 2: extended), as the
/// declarations crate says them.
pub const KIND_PLAIN: u8 = key_roots_core::KIND_PLAIN;
pub const KIND_EXTENDED: u8 = key_roots_core::KIND_EXTENDED;
/// What an event calls the account's own row and its roots: never a
/// stored kind, and never an app key's.
pub const KIND_ACCOUNT: u8 = key_roots_core::KIND_ACCOUNT;
pub const KIND_ROOTS: u8 = key_roots_core::KIND_ROOTS;
/// THE SERVICE'S UI EVENTS (`key-roots-core`): the service emits them,
/// its client plugin decodes them by the same declaration. This is the
/// name every other crate knows them by.
pub use key_roots_core::ui::KeyRootsUi;
/// The one other writer of an `Account` row.
pub const AUTH_SIG: psibase::AccountNumber = psibase::account!("auth-sig");

pub const NOT_FIRST_CONTACT: &str =
    "a first-contact key is 65 bytes: a compressed point of secp256k1, then a chain code";
pub const NOT_A_KEY: &str =
    "a plain key is 33 bytes, a compressed point of secp256k1; an extended key is 65, that and a chain code";
pub const NOT_A_KIND: &str = "a key is plain (1) or extended (2)";
pub const NOT_AN_APP: &str = "not an app's account";
pub const ONLY_AUTH_SIG: &str =
    "only auth-sig hands over an account's first keys, where it creates the account";
pub const HAS_KEYS: &str = "the account has its first-contact key already";
pub const HAD_KEYS: &str =
    "the account had a first-contact key and removed it: only the account publishes another";
pub const NOT_A_STATEMENT_KEY: &str =
    "a statement key is 33 bytes: a compressed point of secp256k1";
pub const NO_ACCOUNT_ROW: &str =
    "the account has published no first-contact key: a statement key is added to that row";

/// What a new account hands over, when it is made, for this service: its
/// first-contact extended public key, and A STATEMENT KEY IF IT HAS ONE.
/// The statement key is the last member and optional: a record without
/// it is packed as it always was. NOTHING MAKES OR USES A STATEMENT KEY
/// YET (the design's section 9A awaits the owner's word): the member is
/// here from the first version so that the choice stays open.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct InitKeys {
    /// 2.
    pub suite: u8,
    /// 65 bytes: a compressed point, then its chain code.
    pub first_contact: Vec<u8>,
    /// 33 bytes, a compressed point; or none.
    pub statement: Option<Vec<u8>>,
}

/// Whether `key` is a key of `kind` as a row holds it.
pub fn a_key(kind: u8, key: &[u8]) -> bool {
    match kind {
        KIND_PLAIN => psibase_app_keys::is_public_key(key),
        KIND_EXTENDED => a_root(key),
        _ => false,
    }
}

#[psibase::service_tables]
pub mod tables {
    use psibase::AccountNumber;

    /// An account's roots as they are now. Public.
    #[table(name = "RootsTable", index = 0)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Roots {
        #[primary_key]
        pub account: AccountNumber,
        /// 1 for the first pair, one more with every change.
        pub version: u32,
        /// What the roots are and how keys are made from them: 1.
        pub suite: u8,
        /// What others seal to: 65 bytes.
        pub enc_root: Vec<u8>,
        /// What others check this account's signatures under: 65 bytes.
        pub sig_root: Vec<u8>,
        /// The time of the block that set them, in seconds.
        pub set_at: u32,
    }

    /// A pair that was replaced. Public; never removed.
    #[table(name = "HistoryTable", index = 1)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct History {
        pub account: AccountNumber,
        pub version: u32,
        pub suite: u8,
        pub enc_root: Vec<u8>,
        pub sig_root: Vec<u8>,
        pub set_at: u32,
        /// The time of the block that set the next pair, in seconds.
        pub replaced_at: u32,
    }
    impl History {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32) {
            (self.account, self.version)
        }
    }

    /// An account's first-contact key. Public.
    #[table(name = "AccountTable", index = 2)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Account {
        #[primary_key]
        pub account: AccountNumber,
        /// 1. (Nothing replaces the row yet.)
        pub version: u32,
        /// 2.
        pub suite: u8,
        /// The first-contact extended public key: 65 bytes.
        pub first_contact: Vec<u8>,
        /// The account's statement key, 33 bytes, or none. THE ONE MEMBER
        /// THAT IS EVER WRITTEN AFTER THE ROW IS MADE: filled once, by
        /// the account, where it is empty (`publishStatement`); never
        /// replaced, AND NOT BY REMOVING THE ROW EITHER: a row published
        /// after `removeAccount` has the statement key the removed one
        /// had (`Removed`). The last member and optional: a row without
        /// it is packed as a row was before the member existed.
        pub statement: Option<Vec<u8>>,
    }

    /// AN ACCOUNT THAT REMOVED ITS `Account` ROW, for ever: written by
    /// `removeAccount` and never erased. Two rules rest on it.
    /// `initAccount` is refused for it (it is an account that existed
    /// before, though it has no row). And ITS STATEMENT KEY STAYS: what
    /// the removed row held is kept here and is the statement key of
    /// the row the account publishes next, so that removing a
    /// first-contact key never replaces a statement key.
    #[table(name = "RemovedTable", index = 4)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Removed {
        #[primary_key]
        pub account: AccountNumber,
        /// The statement key the account's row held when it was last
        /// removed, or none.
        pub statement: Option<Vec<u8>>,
    }

    /// The one key an account publishes for an app. Public.
    #[table(name = "AppKeyTable", index = 3)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct AppKey {
        pub account: AccountNumber,
        pub app: AccountNumber,
        /// 1: plain, 33 bytes. 2: extended, 65 bytes.
        pub kind: u8,
        pub key: Vec<u8>,
    }
    impl AppKey {
        #[primary_key]
        fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.account, self.app)
        }
    }
}

/// Whether `root` is one: 65 bytes, the first 33 a point of the curve.
pub fn a_root(root: &[u8]) -> bool {
    psibase_app_keys::Xpub::decode(root).is_ok()
}

#[psibase::service(
    name = "key-roots",
    tables = "tables",
    ui_events = "key_roots_core::ui::KeyRootsUi"
)]
#[allow(non_snake_case)]
pub mod service {
    use crate::tables::*;
    use crate::*;
    use psibase::services::transact::Wrapper as Transact;
    use psibase::*;

    /// The block's time, in seconds. One field of the header, read where it lies.
    fn now() -> u32 {
        let act = Transact::pack_from(get_service()).currentBlock();
        let header = call_or_abort(act.sender, act.service, act.method, &act.rawData, 0);
        use psibase::BlockHeaderPsszAccessors;
        let time = psio::PsszView::<BlockHeader>::trusted(&header).time();
        u32::from_le_bytes(time.bytes()[..4].try_into().unwrap())
    }

    fn stored<E>(result: Result<(), E>) {
        if result.is_err() {
            abort_message("a row could not be stored");
        }
    }

    /// No app: what an event about the account's own row or its roots
    /// names as its app.
    const NO_APP: AccountNumber = AccountNumber::new(0);

    /// Tells `account`, and nobody else, that a published key row of its
    /// own is another than it was: there (`on`), or removed. `kind`: an
    /// app key's (its key for `app`), or which of its own rows.
    fn tell(account: AccountNumber, app: AccountNumber, kind: u8, on: bool) {
        KeyRootsUi::KeyPublished {
            account,
            app,
            kind,
            on,
        }
        .emit(&[account]);
    }

    /// Sets the SENDER's roots. `expectVersion`: the version of the roots
    /// it has now, 0 for none; the new pair has the next. `suite`: 1. Each
    /// root is 65 bytes, a compressed point of secp256k1 and a chain code.
    /// The pair that was there is kept as history. Refused, and nothing
    /// changed: another version than expected, an unknown suite, a root
    /// that is not one, the two roots the same, the pair the account has.
    ///
    /// "FROM NONE" (`expectVersion` 0) ONLY CREATES, AND DOES NOT ABORT FOR
    /// WHAT THE CHAIN HOLDS, like the `publish` actions and for their
    /// reason: a host adds it to the end of a transaction the person makes
    /// for something else, after reading that there is no pair, and another
    /// device of the account may be first by a block. Where the account has
    /// a pair (this one, or another: another passkey's) NOTHING IS DONE and
    /// the action succeeds; the pair there is never written over and the
    /// one offered is never adopted. The reader of the row finds out which.
    #[action]
    fn set(expectVersion: u32, suite: u8, encRoot: Vec<u8>, sigRoot: Vec<u8>) {
        if suite != SUITE {
            abort_message(UNKNOWN_SUITE);
        }
        if encRoot.len() != ROOT_LEN
            || sigRoot.len() != ROOT_LEN
            || !a_root(&encRoot)
            || !a_root(&sigRoot)
        {
            abort_message(NOT_A_ROOT);
        }
        if encRoot[..33] == sigRoot[..33] {
            abort_message(SAME_ROOT);
        }
        let account = get_sender();
        let roots = RootsTable::new();
        let before = roots.get_index_pk().get(&account);
        if expectVersion == 0 && before.is_some() {
            return;
        }
        if before.as_ref().map_or(0, |row| row.version) != expectVersion {
            abort_message(NOT_AT_VERSION);
        }
        let Some(version) = expectVersion.checked_add(1) else {
            abort_message("no more versions")
        };
        let at = now();
        if let Some(old) = before {
            if old.suite == suite && old.enc_root == encRoot && old.sig_root == sigRoot {
                abort_message(UNCHANGED);
            }
            let kept = History {
                account,
                version: old.version,
                suite: old.suite,
                enc_root: old.enc_root,
                sig_root: old.sig_root,
                set_at: old.set_at,
                replaced_at: at,
            };
            stored(HistoryTable::new().put(&kept));
        }
        stored(roots.put(&Roots {
            account,
            version,
            suite,
            enc_root: encRoot,
            sig_root: sigRoot,
            set_at: at,
        }));
        tell(account, NO_APP, KIND_ROOTS, true);
    }

    /// An `Account` row's content, checked: aborts on what is not one.
    fn first_contact(suite: u8, key: &[u8]) {
        if suite != APP_KEYS_SUITE {
            abort_message(UNKNOWN_SUITE);
        }
        if !a_root(key) {
            abort_message(NOT_FIRST_CONTACT);
        }
    }

    /// Publishes the SENDER's first-contact key, if the account has none.
    /// Where it has one (this key or another) NOTHING IS DONE and the
    /// action succeeds: see the top of this file. Aborts only on a suite
    /// that is not 2 or a key that is not 65 bytes with a point first.
    #[action]
    fn publishAccount(suite: u8, firstContact: Vec<u8>) {
        first_contact(suite, &firstContact);
        let account = get_sender();
        let table = AccountTable::new();
        if table.get_index_pk().get(&account).is_some() {
            return;
        }
        // (An account that removed its row: its statement key is the one it had.)
        let statement = RemovedTable::new()
            .get_index_pk()
            .get(&account)
            .and_then(|removed| removed.statement);
        stored(table.put(&Account {
            account,
            version: 1,
            suite,
            first_contact: firstContact,
            statement,
        }));
        tell(account, NO_APP, KIND_ACCOUNT, true);
    }

    /// FILLS the statement key of the SENDER's `Account` row, where the
    /// row has none: the one write to a row that is there, and it
    /// changes nothing else of it. Where the row has a statement key
    /// (this one or another) NOTHING IS DONE and the action succeeds, as
    /// `publishAccount` does: a key that is there is never replaced.
    /// Aborts on a key that is not 33 bytes with a point, and where the
    /// account has no row. The sender's own row and no other's: there is
    /// no account among the arguments.
    #[action]
    fn publishStatement(statement: Vec<u8>) {
        if !psibase_app_keys::is_public_key(&statement) {
            abort_message(NOT_A_STATEMENT_KEY);
        }
        let account = get_sender();
        let table = AccountTable::new();
        let Some(mut row) = table.get_index_pk().get(&account) else {
            abort_message(NO_ACCOUNT_ROW)
        };
        if row.statement.is_some() {
            return;
        }
        row.statement = Some(statement);
        stored(table.put(&row));
    }

    /// The first-contact key a NEW account handed over with its owner and
    /// active keys. ONLY `auth-sig` sends this, from the action in which
    /// it created `account`, and only where the account has NO ROW AND
    /// NEVER REMOVED ONE (`Removed`). WHAT THIS DOES NOT CHECK, and the
    /// caller must before anything calls it: that `account` was created
    /// in this same transaction. An account made before this service,
    /// which never published, has no row and no mark here, and this
    /// service cannot tell it from a new one. Anything refused aborts,
    /// and the creation with it.
    #[action]
    fn initAccount(account: AccountNumber, init: InitKeys) {
        if get_sender() != AUTH_SIG {
            abort_message(ONLY_AUTH_SIG);
        }
        first_contact(init.suite, &init.first_contact);
        if init
            .statement
            .as_ref()
            .is_some_and(|key| !psibase_app_keys::is_public_key(key))
        {
            abort_message(NOT_A_STATEMENT_KEY);
        }
        let table = AccountTable::new();
        if table.get_index_pk().get(&account).is_some() {
            abort_message(HAS_KEYS);
        }
        if RemovedTable::new().get_index_pk().get(&account).is_some() {
            abort_message(HAD_KEYS);
        }
        stored(table.put(&Account {
            account,
            version: 1,
            suite: init.suite,
            first_contact: init.first_contact,
            statement: init.statement,
        }));
        tell(account, NO_APP, KIND_ACCOUNT, true);
    }

    /// Publishes the SENDER's one key for `app`, if it has none there.
    /// `kind`: 1 a plain key (33 bytes), 2 an extended one (65). Where the
    /// account has a row for the app (this key, another, the other kind)
    /// NOTHING IS DONE and the action succeeds. Aborts only on a kind
    /// that is not one, a key that is not of its kind, an app of no name.
    #[action]
    fn publishAppKey(app: AccountNumber, kind: u8, key: Vec<u8>) {
        if kind != KIND_PLAIN && kind != KIND_EXTENDED {
            abort_message(NOT_A_KIND);
        }
        if !a_key(kind, &key) {
            abort_message(NOT_A_KEY);
        }
        // A hashed app needs a registered spelling. Without one the
        // account panel cannot identify the app or let its owner remove it.
        if app.value == 0
            || (app.is_hashed() && !psibase::services::accounts::Wrapper::call().exists(app))
        {
            abort_message(NOT_AN_APP);
        }
        let account = get_sender();
        let table = AppKeyTable::new();
        if table.get_index_pk().get(&(account, app)).is_some() {
            return;
        }
        stored(table.put(&AppKey {
            account,
            app,
            kind,
            key,
        }));
        tell(account, app, kind, true);
    }

    /// Removes the SENDER's key for `app`. No row: nothing is done.
    /// (A key published again from the same passkey is the same key:
    /// removing does not make a new one.)
    #[action]
    fn removeAppKey(app: AccountNumber) {
        let account = get_sender();
        let table = AppKeyTable::new();
        if let Some(row) = table.get_index_pk().get(&(account, app)) {
            table.erase(&(account, app));
            tell(account, app, row.kind, false);
        }
    }

    /// Removes the SENDER's `Account` row (its first-contact key). No
    /// row: nothing is done. The account's rows are the account's to
    /// remove, as an app's row is: this is the cure for a row that holds
    /// a key the account's passkey does not make (remove it, and the
    /// true key is published with the account's next transaction).
    /// Until it is published again nobody can write to the account
    /// first; its apps' rows stay. WHAT STAYS OF THE ROW: that the
    /// account had one (so `initAccount` is refused for it for ever),
    /// and its statement key, which the next row has again. A statement
    /// key is replaced by nothing here: that is to be an action of its
    /// own, with a history, when there is one.
    #[action]
    fn removeAccount() {
        let account = get_sender();
        let table = AccountTable::new();
        if let Some(row) = table.get_index_pk().get(&account) {
            stored(RemovedTable::new().put(&Removed {
                account,
                statement: row.statement,
            }));
            table.erase(&account);
            tell(account, NO_APP, KIND_ACCOUNT, false);
        }
    }
}

#[cfg(test)]
mod app_key_tests;
#[cfg(test)]
mod event_tests;
#[cfg(test)]
mod own_rows_tests;
#[cfg(test)]
mod tests;

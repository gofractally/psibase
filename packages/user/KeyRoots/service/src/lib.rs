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
//! devices cannot each replace the other's unknowingly. The pair that was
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
}

/// Whether `root` is one: 65 bytes, the first 33 a point of the curve.
pub fn a_root(root: &[u8]) -> bool {
    psibase_app_keys::Xpub::decode(root).is_ok()
}

#[psibase::service(name = "key-roots", tables = "tables")]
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
        let micros = i64::from_le_bytes(time.bytes()[..8].try_into().unwrap());
        (micros / 1_000_000) as u32
    }

    fn stored<E>(result: Result<(), E>) {
        if result.is_err() {
            abort_message("a row could not be stored");
        }
    }

    /// Sets the SENDER's roots. `expectVersion`: the version of the roots
    /// it has now, 0 for none; the new pair has the next. `suite`: 1. Each
    /// root is 65 bytes, a compressed point of secp256k1 and a chain code.
    /// The pair that was there is kept as history. Refused, and nothing
    /// changed: another version than expected, an unknown suite, a root
    /// that is not one, the two roots the same, the pair the account has.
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
    }
}

#[cfg(test)]
mod tests;

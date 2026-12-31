// TODO: service flags
#[crate::service(name = "setcode", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    use crate::{AccountNumber, Checksum256};

    #[action]
    fn init() {}

    /// Sets the code of `service`. `code` is the module compressed (one
    /// Brotli stream) and `inflatedSize` the number of bytes it inflates
    /// to; the node checks that when it stores the code
    /// (doc/consensus/claims.md, section 5). No bytes and size 0 remove
    /// the account's code.
    ///
    /// The sender is `service`, or has its consent (`authCode`). Code an
    /// account runs acts as the account with no auth service asked, so an
    /// auth service that asks more for a change of who controls an account
    /// asks it for this action: `auth-sig` the owner key, `auth-multi` its
    /// control rule. The same for `authCode`, `setCodeStaged` and
    /// `setFlags`.
    #[action]
    fn setCode(
        service: AccountNumber,
        vmType: u8,
        vmVersion: u8,
        inflatedSize: u32,
        code: Vec<u8>,
    ) {
        unimplemented!()
    }

    /// The sender's consent, for the rest of this transaction, to one
    /// `setCode` of `service` (the sender, or one of its numbered
    /// sub-accounts) by any sender, with code whose SHA256 is `codeHash`,
    /// under exactly this `vmType` and `vmVersion` (0: the chain's default
    /// version, as in `setCode`).
    /// Held in the service's memory; the `setCode` that uses it removes it.
    /// A change of control to the sender's auth service, as `setCode` is.
    #[action]
    fn authCode(service: AccountNumber, codeHash: Checksum256, vmType: u8, vmVersion: u8) {
        unimplemented!()
    }

    /// Stores `code` (the module compressed, which inflates to
    /// `inflatedSize` bytes) for a later `setCodeStaged` by `service`.
    #[action]
    fn stageCode(
        service: AccountNumber,
        id: u64,
        vmType: u8,
        vmVersion: u8,
        inflatedSize: u32,
        code: Vec<u8>,
    ) {
        unimplemented!();
    }

    #[action]
    fn unstageCode(service: AccountNumber, id: u64) {
        unimplemented!();
    }

    /// The sender takes the code that `from` staged for it under `id`,
    /// which must be `codeHash`. A change of control to the sender's auth
    /// service, as `setCode` is.
    #[action]
    fn setCodeStaged(
        from: AccountNumber,
        id: u64,
        vmType: u8,
        vmVersion: u8,
        codeHash: Checksum256,
    ) {
        unimplemented!();
    }

    /// The sender holds code that is stored: one more holder of it, so
    /// the code stays stored while the hold stands, whoever else lets go
    /// of it. For a service that stores what only that code can check (a
    /// key, with the id of its checker's code). `vmVersion` is the
    /// version the code is stored under. Refused for code that is not
    /// stored; a hold the sender already has changes nothing.
    #[action]
    fn holdCode(codeHash: Checksum256, vmType: u8, vmVersion: u8) {
        unimplemented!()
    }

    /// The sender lets go of code it holds (`holdCode`).
    #[action]
    fn releaseCode(codeHash: Checksum256, vmType: u8, vmVersion: u8) {
        unimplemented!()
    }

    /// Sets one of `account`'s further code entries
    /// (gofractally/psibase#3374): the entry of the kind `kind` is `hash`
    /// from here on, in the account's row of native table 34
    /// (`CodeEntriesRow`). A `hash` of 32 zero bytes removes the entry of
    /// that kind; removing an account's last entry removes its row. Kind 0
    /// is refused: an account's own program is set with `setCode`. Kind 1
    /// (`SITE_KIND`) is the folder of an app's pages and plugins. The node
    /// stores the hash and never opens what it names.
    ///
    /// The sender is the account itself, or the account consented to
    /// exactly this write in this transaction (`authEntry`). A write that
    /// leaves the row as it is writes nothing. An account whose primary is
    /// 0 (account 0, and the numbers 1 to 255) is no account: refused
    /// before anything else is looked at, whoever sends it.
    #[action]
    fn setEntry(account: AccountNumber, kind: u8, hash: Checksum256) {
        unimplemented!()
    }

    /// The sender's consent, for the rest of this transaction, to one
    /// `setEntry` of exactly this `account` (the sender, or one of its
    /// numbered sub-accounts), `kind` and `hash` by any sender. Held in
    /// the service's memory, as `authCode`'s consent is.
    ///
    /// A consent is used up only by a matching `setEntry` whose sender is
    /// NOT the account, whether or not that write changes the row. The
    /// account's own `setEntry` leaves a consent it gave earlier standing
    /// until the transaction ends. No consent is taken for an account
    /// whose primary is 0.
    #[action]
    fn authEntry(account: AccountNumber, kind: u8, hash: Checksum256) {
        unimplemented!()
    }

    /// Sets the flags of `service`: what the node lets its code do, the
    /// writing of any account's code among it. Only this service's own
    /// account sends it. A change of control to that account's auth
    /// service, as `setCode` is.
    #[action]
    fn setFlags(service: crate::AccountNumber, flags: u64) {
        unimplemented!()
    }

    #[action]
    fn verifySeq() -> u64 {
        unimplemented!()
    }

    /// The execution policy version given to code deployed with version 0.
    #[action]
    fn defaultVmVersion() -> u8 {
        unimplemented!()
    }

    /// Sets the version later deployments get by default. Code already
    /// deployed keeps the version it was deployed under.
    #[action]
    fn setDefaultVmVersion(vmVersion: u8) {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}

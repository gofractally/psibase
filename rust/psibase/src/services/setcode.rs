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
    /// the account's code. A change of the code the account runs, by this
    /// action, `setCodeStaged` or `setCodeByHash`, is told to `accounts`
    /// (`codeChanged`), which moves the account's `authSequence`; the
    /// code it runs already is no change.
    ///
    /// WHO SETS AN ACCOUNT'S CODE IS ITS PRIMARY ACCOUNT, on every road
    /// (this action, `setCodeStaged`, `setCodeByHash`): the primary account
    /// sends, or another sender uses up the primary's consent to exactly
    /// this code (`authCode`, given earlier in the same transaction). A
    /// primary account is its own primary, so it sets its own code by its
    /// own send. A SUB-ACCOUNT'S OWN SEND IS NOT ENOUGH: without its
    /// primary's consent to exactly this code it is refused, also where
    /// its primary runs the action as it (`transact::runAs`); and a
    /// sub-account cannot consent. Hosts run the code at some numbers of
    /// an account unasked (`+1` answers its queries), and a primary may
    /// name any signing service for a sub-account it makes.
    ///
    /// The code of a sub-account is REMOVED (no bytes) by its primary's
    /// own send, or by `removeAllCode`: no consent to a removal exists.
    ///
    /// Aborts for a sender that is not the primary and has no such
    /// consent: for a primary account, `sender must match service
    /// account, ...`; for a sub-account, `the code of a sub-account is
    /// set by its primary account: ...`.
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

    /// Removes the code the sender runs and the code each of its
    /// sub-accounts `+1` to `+255` runs, one that the accounts service has
    /// no row for too: every name under the sender whose code row names
    /// code, found by one pass over the native code rows
    /// (`running_code_under`). For each such name it does what `setCode`
    /// of that name with no code does: the code is let go of, the row
    /// names no code (and goes, where it has no flags), the change is told
    /// as every change of code is, and `accounts` is told (`codeChanged`),
    /// which moves the name's `authSequence`. A code row that names no
    /// code is left as it is.
    ///
    /// Where no name runs code, nothing is done and nothing is refused:
    /// the same send is taken whatever code is there, but for a name
    /// flagged as verify code (below). That is what it is for. An owner
    /// who freezes an account removes its code first (`transact::asOwner`
    /// of this action, then of `accounts::ownerFreeze`, in one
    /// transaction), and whoever holds the manager's key does not make
    /// that transaction fail by giving one more sub-account code after
    /// the owner looked.
    ///
    /// THE OWNER SENDS THE TWO IN A TRANSACTION THAT IS NOT SEQUENCED. A
    /// sequenced transaction is held to its sender's sequence whoever
    /// signs it (`accounts::useTxSeq`), so whoever holds the manager's
    /// key could send as the account with a higher sequence first, and
    /// the owner's would be refused. One that is not sequenced asks no
    /// sequence. It is applied only in a block whose time is below its
    /// expiration and at most 10 seconds before it, and one that misses
    /// that is signed again with the owner's key. A producer's run limit
    /// holds for it as for every transaction (200 ms where the chain set
    /// none, 50 ms the least a chain may set, or what a billing service
    /// sets for it): the work is bounded by the 256 names, and by the
    /// 255 sub-accounts whose leave to act as the account ends with the
    /// account's code. Where a chain has a billing service, whether the
    /// transaction is paid for is that service's to say.
    ///
    /// What it gives the sender is one send for all the names, made or
    /// not. An account also removes the code of one sub-account by its
    /// own `setCode` of that name with no bytes, whether the name was
    /// ever made. Its consent (`authCode`) replaces a sub-account's code
    /// and removes none: it is refused for the hash of no code.
    ///
    /// Aborts: for a sender that is a sub-account, which has no
    /// sub-accounts, and whose own code is removed by its primary
    /// account; and as `setCode` does for the removal of one name's code.
    ///
    /// A NAME FLAGGED AS VERIFY CODE is the exception to "whatever code
    /// is there". Only the chain's administration flags one (`setFlags`
    /// is taken from `setcode` itself and from nobody else). The code of
    /// such a name is not removed, and the whole action is refused, in
    /// three cases: while a change of consensus is pending, and where a
    /// producer's claim names that code, as `setCode` with no code is
    /// refused in both; and on a chain whose default code version admits
    /// tail calls, which the node refuses for a verify row, because this
    /// action writes the row under the chain's default version, where
    /// `setCode` can name another.
    #[action]
    fn removeAllCode() {
        unimplemented!()
    }

    /// The sender's consent, for the rest of this transaction, to one
    /// `setCode`, `setCodeStaged` or `setCodeByHash` of `service` by a
    /// sender that is not the sender of this action, with code whose
    /// SHA256 is `codeHash`, under exactly this `vmType` and `vmVersion`
    /// (0: the chain's default version, as in `setCode`).
    /// Held in the service's memory; the action that uses it removes it.
    ///
    /// THE SENDER IS A PRIMARY ACCOUNT, and `service` is the sender or one
    /// of its numbered sub-accounts. A sub-account consents to no code,
    /// not even its own (`setCode`, "who sets an account's code").
    ///
    /// Aborts: `only a primary account may authorise code: its own, or
    /// that of one of its sub-accounts`; `authCode names the hash of the
    /// code to be set` for the hash of no code.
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

    /// The sender takes the code staged for it (`stageCode` by `from`
    /// under `id`), named by its hash; the staged row goes. `vmVersion`
    /// 0 accepts the version the code was staged under, and any other
    /// must name it.
    ///
    /// A SUB-ACCOUNT NEEDS ITS PRIMARY ACCOUNT'S CONSENT, given earlier in
    /// the same transaction: `authCode(sender, codeHash, vmType, v)`,
    /// where `v` is the version the code was staged under (0 where that
    /// is the chain's default). The consent is used up. A primary account
    /// needs none. See `setCode`, "who sets an account's code".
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

    /// `service` takes code that is stored, named by its hash: the code
    /// some account runs, staged or holds. No bytes are sent and no size
    /// is stated. `vmType` and `vmVersion` are the ones the code is stored
    /// under, exactly: no default is put in the version's place (as
    /// `holdCode` names it). The sender is the account's primary account
    /// (a primary account itself), or that primary consented to exactly
    /// this code in this transaction (`authCode`): `setCode`, "who sets
    /// an account's code".
    ///
    /// The account is one more holder of the code and lets go of the code
    /// it ran; its flags stay its own. The change is told to `accounts`
    /// (`codeChanged`), as every change of an account's code is. The
    /// tuple the account runs already changes nothing.
    ///
    /// Aborts: `unsupported type or version`; `empty code hash`; the words
    /// of `setCode` for a sender that is neither the account's primary
    /// nor consented to by it; `code is not stored`.
    #[action]
    fn setCodeByHash(service: AccountNumber, codeHash: Checksum256, vmType: u8, vmVersion: u8) {
        unimplemented!()
    }
}

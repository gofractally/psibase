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

//! WHAT THE OWNER OF A KEY IMPLEMENTS TO BE TOLD. A key's owner is the
//! account that asked for the key; where that account is a service that
//! has asked (`signhash.tellOwner`), `publishSig` calls its `sigPublished`
//! once the signature is stored, in the provider's own transaction. So an
//! app that waits for signatures need not be asked again and again whether
//! they have come.
//!
//! THE OWNER MUST NOT ABORT THERE. A call that aborts takes the provider's
//! transaction with it, and the signature is not published: an owner that
//! aborts keeps its own signatures from being stored, and nobody else's (a
//! provider's daemon goes on to its next request). What it cannot do yet it
//! leaves undone and returns.
//!
//! A crate of its own because a crate holds one service declaration (the
//! declaration brings what a service's chain tests link against).

#[psibase::service(name = "sig-owner", dispatch = false)]
#[allow(non_snake_case, unused_variables)]
pub mod service {
    /// The signature of the hash request `request` is stored, and
    /// `signhash.getRequest` answers it: `signhash` may be read while the
    /// owner is told. The sender is `signhash`.
    #[action]
    fn sigPublished(request: u64) {
        unimplemented!()
    }
}

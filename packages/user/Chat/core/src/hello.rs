//! The handshake of a new direct channel, and the binding of a call to
//! its DTLS session.
//!
//! Each side sends a signed `Hello` naming the two DTLS fingerprints of
//! the SDP it applied. A side accepts the other's when it is signed by the
//! peer's pinned key and names the same two certificates, mirrored; then
//! it answers a `Proof`, a signature over both `Hello`s. A channel is
//! verified when the peer's `Hello` and `Proof` both verified. Somebody in
//! the middle has another certificate, so the fingerprints differ; a
//! replayed `Hello` cannot be followed by a `Proof`, which covers the
//! fresh nonce of the other side.

use crate::keys::{digest, verify_digest, Identity, PinnedKey};
use crate::wire::{self, Account, CallBind, CallBindSigned, Hello, Proof, SignedHello, Transcript};
use crate::Id;

pub const DOMAIN_HELLO: &[u8] = b"psibase chat/1/hello";
pub const DOMAIN_PROOF: &[u8] = b"psibase chat/1/proof";
pub const DOMAIN_CALLBIND: &[u8] = b"psibase chat/1/callbind";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelloError {
    /// Not the account the channel was made for.
    WrongAccount,
    /// The peer's key version is not the pinned one: read its chain row again.
    WrongKeyVersion,
    /// The fingerprints are not those of this side's session: somebody is
    /// in the middle, or the Hello is of another session.
    WrongFingerprint,
    /// This side's own Hello, sent back.
    Reflected,
    BadSignature,
    /// A CallBind for another call.
    WrongCall,
}

fn hello_digest(hello: &Hello) -> [u8; 32] {
    digest(
        DOMAIN_HELLO,
        &wire::pack(hello).expect("a Hello is fixed-size"),
    )
}

fn proof_digest(signer: &Hello, peer: &Hello) -> [u8; 32] {
    let transcript = Transcript {
        signer: signer.clone(),
        peer: peer.clone(),
    };
    digest(
        DOMAIN_PROOF,
        &wire::pack(&transcript).expect("a Transcript is fixed-size"),
    )
}

/// This side's Hello. `nonce` is 32 fresh random bytes; `fp_local` and
/// `fp_remote` are the SHA-256 DTLS fingerprints of this side's and the
/// other side's certificate, read from the SDP actually applied.
pub fn make_hello(
    identity: &Identity,
    account: Account,
    version: u32,
    device: Id,
    nonce: [u8; 32],
    fp_local: [u8; 32],
    fp_remote: [u8; 32],
) -> SignedHello {
    let hello = Hello {
        account,
        version,
        device,
        nonce,
        fp_local,
        fp_remote,
    };
    let sig = identity.sign_digest(&hello_digest(&hello));
    SignedHello { hello, sig }
}

/// Checks the peer's Hello against this side's own (`mine`: this side's
/// fingerprints, device and nonce) and the peer's pinned key.
pub fn verify_hello(
    mine: &Hello,
    theirs: &SignedHello,
    peer: &PinnedKey,
) -> Result<(), HelloError> {
    let hello = &theirs.hello;
    if hello.account != peer.account {
        return Err(HelloError::WrongAccount);
    }
    if hello.version != peer.version {
        return Err(HelloError::WrongKeyVersion);
    }
    if hello.fp_local != mine.fp_remote || hello.fp_remote != mine.fp_local {
        return Err(HelloError::WrongFingerprint);
    }
    if hello.device == mine.device || hello.nonce == mine.nonce {
        return Err(HelloError::Reflected);
    }
    if !verify_digest(&peer.sign, &hello_digest(hello), &theirs.sig) {
        return Err(HelloError::BadSignature);
    }
    Ok(())
}

/// The answer to a Hello that verified: a signature over this side's
/// Hello and the peer's.
pub fn make_proof(identity: &Identity, mine: &Hello, theirs: &Hello) -> Proof {
    Proof {
        sig: identity.sign_digest(&proof_digest(mine, theirs)),
    }
}

/// Checks the peer's Proof: it covers the peer's Hello and this side's,
/// with this side's fresh nonce.
pub fn verify_proof(
    mine: &Hello,
    theirs: &Hello,
    proof: &Proof,
    peer: &PinnedKey,
) -> Result<(), HelloError> {
    if theirs.account != peer.account {
        return Err(HelloError::WrongAccount);
    }
    if theirs.version != peer.version {
        return Err(HelloError::WrongKeyVersion);
    }
    if !verify_digest(&peer.sign, &proof_digest(theirs, mine), &proof.sig) {
        return Err(HelloError::BadSignature);
    }
    Ok(())
}

fn bind_digest(account: Account, version: u32, bind: &CallBind) -> [u8; 32] {
    let signed = CallBindSigned {
        account,
        version,
        call: bind.call,
        fp_local: bind.fp_local,
        fp_remote: bind.fp_remote,
    };
    digest(
        DOMAIN_CALLBIND,
        &wire::pack(&signed).expect("a CallBindSigned is fixed-size"),
    )
}

/// Binds `call` to the DTLS session whose fingerprints are given (this
/// side's certificate and the other side's, from the SDP in use).
pub fn make_call_bind(
    identity: &Identity,
    account: Account,
    version: u32,
    call: Id,
    fp_local: [u8; 32],
    fp_remote: [u8; 32],
) -> CallBind {
    let mut bind = CallBind {
        call,
        fp_local,
        fp_remote,
        sig: [0u8; 64],
    };
    bind.sig = identity.sign_digest(&bind_digest(account, version, &bind));
    bind
}

/// Checks the peer's CallBind: for this call, for the session this side
/// sees (its own fingerprints, mirrored), signed by the peer's pinned key.
pub fn verify_call_bind(
    bind: &CallBind,
    peer: &PinnedKey,
    call: &Id,
    my_fp_local: &[u8; 32],
    my_fp_remote: &[u8; 32],
) -> Result<(), HelloError> {
    if &bind.call != call {
        return Err(HelloError::WrongCall);
    }
    if &bind.fp_local != my_fp_remote || &bind.fp_remote != my_fp_local {
        return Err(HelloError::WrongFingerprint);
    }
    if !verify_digest(
        &peer.sign,
        &bind_digest(peer.account, peer.version, bind),
        &bind.sig,
    ) {
        return Err(HelloError::BadSignature);
    }
    Ok(())
}

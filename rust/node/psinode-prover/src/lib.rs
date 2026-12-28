//! The provers of a psibase node (plan task T21).
//!
//! | Module | C++ |
//! |---|---|
//! | [`prover`] | `Prover.hpp`, `Prover.cpp`, `VerifyProver.{hpp,cpp}` |
//! | [`software`] | `OpenSSLProver.{hpp,cpp}`, the `--key` option of `psinode` |
//! | [`keys`], [`pem`] | what OpenSSL does for them: key files, claims, signatures |
//! | [`pkcs11_uri`] | the RFC 7512 URIs of `pkcs11.cpp` |
//! | `pkcs11` (feature `pkcs11`) | `PKCS11Prover.{hpp,cpp}`, the binding in `pkcs11.{hpp,cpp}` |
//! | [`secrets`] | `Secrets.{hpp,cpp}` |
//!
//! See `NOTES.md` for the formats, what was compared with the C++ node and
//! what was not.

mod der;
pub mod keys;
pub mod pem;
#[cfg(feature = "pkcs11")]
pub mod pkcs11;
pub mod pkcs11_uri;
pub mod prover;
pub mod secrets;
pub mod software;
pub mod vault;

pub use keys::{
    fingerprint, is_low_s, normalize_signature, public_key_pem, spki_from_point, verify,
    verify_prehashed, PrivateKey, VerifyError,
};
pub use prover::{
    answers_for, check_verifier, CheckedProver, CompoundProver, FixedProver, HeldKey,
    NativeEcdsaVerifier, ProofVerifier, Prover, VerifyProver,
};
pub use secrets::Secrets;
pub use software::{prover_from_key_option, OpenSSLProver, SoftwareProver};
pub use vault::VaultProver;

use psibase::AccountNumber;

/// What can go wrong in a prover. The C++ throws `std::runtime_error` with
/// these texts where a text is given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// A key that does not parse; the reason. (C++: "openssl error: ...")
    InvalidKey(String),
    /// A key of a kind no verifier accepts: another algorithm or curve
    UnsupportedKey,
    /// C++ `checkVerifier`: "Unsupported public key"
    UnsupportedPublicKey,
    /// C++ `checkVerifier`: "<service> does not verify this kind of key"
    WrongVerifier(AccountNumber),
    /// C++ `curveNidFor`: "Unsupported verify service: <service>"
    UnsupportedVerifyService(AccountNumber),
    /// C++ `CheckedProver`: "No key found for <claim as JSON>"
    NoKey(String),
    /// A `--key` value that is refused; the C++ text
    KeyOption(String),
    /// A proof that its verify service refused
    Verify(String),
    /// The secrets file; the C++ text
    Secrets(String),
    /// A PKCS #11 URI that does not parse; the C++ text
    Pkcs11Uri(String),
    /// A PKCS #11 module or token failed
    Pkcs11(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::InvalidKey(reason) => write!(f, "invalid key: {reason}"),
            Error::UnsupportedKey => f.write_str("Unsupported key type"),
            Error::UnsupportedPublicKey => f.write_str("Unsupported public key"),
            Error::WrongVerifier(service) => {
                write!(f, "{service} does not verify this kind of key")
            }
            Error::UnsupportedVerifyService(service) => {
                write!(f, "Unsupported verify service: {service}")
            }
            Error::NoKey(claim) => write!(f, "No key found for {claim}"),
            Error::KeyOption(text) | Error::Verify(text) | Error::Secrets(text) => {
                f.write_str(text)
            }
            Error::Pkcs11Uri(text) | Error::Pkcs11(text) => f.write_str(text),
        }
    }
}

impl std::error::Error for Error {}

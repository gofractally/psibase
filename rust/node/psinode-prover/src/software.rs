//! The software prover: a private key held in memory
//! (`libraries/psibase/native/src/OpenSSLProver.cpp`).
//!
//! The C++ class is named for the library it signs with. This one signs
//! with the `k256` and `p256` crates and produces the same keys, the same
//! key encodings and signatures that the same verifiers accept; see
//! `NOTES.md` for what was compared and how.

use crate::keys::PrivateKey;
use crate::prover::{answers_for, check_verifier, HeldKey, Prover};
use crate::Error;
use psibase::{AccountNumber, Claim, ClaimKey};

/// C++ `psibase::OpenSSLProver`
pub struct SoftwareProver {
    /// The key's type, by the name a key at rest has for it
    service: AccountNumber,
    /// DER SubjectPublicKeyInfo: the `rawData` of a claim for this key
    pub_key: Vec<u8>,
    private_key: PrivateKey,
}

/// The name a reader of the C++ will look for
pub type OpenSSLProver = SoftwareProver;

impl SoftwareProver {
    /// Creates a new key of the type that `service` verifies. Fails if
    /// `service` is not a known verifier (`verifier.hpp`). The public key
    /// of a generated key is compressed.
    pub fn generate(service: AccountNumber) -> Result<Self, Error> {
        let key_type = crate::keys::signing_type_verified_by(service)
            .ok_or(Error::UnsupportedVerifyService(service))?;
        Self::with_key(service, PrivateKey::generate(key_type))
    }

    /// Loads a DER private key (PKCS #8 or SEC1, as `d2i_AutoPrivateKey`
    /// takes them). Fails unless `service` is a verifier for it.
    pub fn from_der(service: AccountNumber, key: &[u8]) -> Result<Self, Error> {
        Self::with_key(service, PrivateKey::from_der(key)?)
    }

    /// A secp256k1 key read from WIF, of the type named `verify-k1`. Its
    /// public key has the form the string asks for: the compressed point,
    /// or the uncompressed one for the older `5...` strings.
    pub fn from_wif(key: &psibase::WifKey) -> Result<Self, Error> {
        Self::with_key(psibase::VERIFY_K1, PrivateKey::from_wif(key)?)
    }

    /// A prover for `key`, whose type `service` names
    pub fn with_key(service: AccountNumber, key: PrivateKey) -> Result<Self, Error> {
        let pub_key = key.public_key_der();
        check_verifier(service, &pub_key)?;
        Ok(SoftwareProver {
            service,
            pub_key,
            private_key: key,
        })
    }

    /// This prover's key: its type and its public half. A key and no
    /// claim. (C++ `OpenSSLProver::get()` gives a claim.)
    pub fn key(&self) -> HeldKey {
        HeldKey {
            service: self.service,
            rawData: self.pub_key.clone(),
        }
    }

    /// The service and the private key as SEC1 DER, the form the node
    /// keeps in its config file (C++ `get(vector<ClaimKey>&)`)
    pub fn claim_key(&self) -> ClaimKey {
        ClaimKey {
            service: self.service,
            rawData: self.private_key.to_sec1_der(),
        }
    }

    pub fn private_key(&self) -> &PrivateKey {
        &self.private_key
    }

    fn is_for(&self, claim: &Claim) -> bool {
        answers_for(&self.pub_key, claim)
    }
}

impl Prover for SoftwareProver {
    fn prove(&self, data: &[u8], claim: &Claim) -> Result<Vec<u8>, Error> {
        if self.is_for(claim) {
            Ok(self.private_key.sign(data).to_vec())
        } else {
            Ok(Vec::new())
        }
    }

    fn remove(&self, claim: &Claim) -> bool {
        self.is_for(claim)
    }

    fn get_keys(&self, out: &mut Vec<HeldKey>) {
        out.push(self.key());
    }

    fn get_claim_keys(&self, out: &mut Vec<ClaimKey>) {
        out.push(self.claim_key());
    }
}

/// The prover for one value of psinode's `--key` option (`key =` in the
/// config file): a `ClaimKey` JSON object `{"service":"verify-k1",
/// "rawData":"<hex of a DER private key>"}`, or a secp256k1 private key in
/// WIF (C++ `validate(..., std::shared_ptr<Prover>*, int)`,
/// `programs/psinode/main.cpp:304-345`). The error texts are the C++ ones.
pub fn prover_from_key_option(s: &str) -> Result<SoftwareProver, Error> {
    if s.starts_with('{') {
        // The text of PSIO's error, without where in the value it is: what
        // the C++ exception says.
        let key: ClaimKey = psio::json::decode::<psio::json::IJson, ClaimKey>(s)
            .map_err(|e| Error::KeyOption(e.what.to_string()))?;
        if crate::keys::signing_type_verified_by(key.service).is_some() {
            SoftwareProver::from_der(key.service, &key.rawData)
        } else {
            Err(Error::KeyOption(format!(
                "Not implemented: keys from service {}",
                key.service
            )))
        }
    } else if psibase::looks_like_wif(s) {
        // A secp256k1 private key in WIF, as `psibase key generate` writes it
        let key = psibase::wif_decode(s).map_err(|e| Error::KeyOption(e.message().to_string()))?;
        SoftwareProver::from_wif(&key)
    } else {
        Err(Error::KeyOption(
            "Not implemented: Key must be a ClaimKey object or a secp256k1 private key in WIF"
                .into(),
        ))
    }
}

//! Private and public keys in the forms the C++ node reads and writes with
//! OpenSSL (`OpenSSLProver.cpp`): secp256k1 ("K1") and P-256 ("R1").
//!
//! | Form | C++ | Here |
//! |---|---|---|
//! | public key, the `rawData` of a claim | `i2d_PUBKEY`: DER SubjectPublicKeyInfo | [`PrivateKey::public_key_der`] |
//! | private key in `key = {...}` of the config file | `i2d_PrivateKey`: SEC1 ECPrivateKey with the curve and the public key | [`PrivateKey::to_sec1_der`] |
//! | private key file | PKCS #8 PrivateKeyInfo, DER or PEM (`openssl genpkey`) | [`PrivateKey::to_pkcs8_der`], [`PrivateKey::to_pkcs8_pem`] |
//! | private key read | `d2i_AutoPrivateKey`: either of the two | [`PrivateKey::from_der`] |
//! | signature | 64 bytes `r ‖ s`, s ≤ n/2 | [`PrivateKey::sign`] |
//!
//! The form of the public point (compressed, 33 bytes; uncompressed, 65) is
//! part of which key a claim names: a claim is compared with the stored key
//! byte for byte. A generated key is compressed (`generateKey` calls
//! `setCompressedKey`); a key that was read keeps the form of the point in
//! the file, and is uncompressed when the file has no point.

use crate::der::{self, Reader};
use crate::Error;
use k256::ecdsa::signature::hazmat::{PrehashSigner, PrehashVerifier};
use psibase::KeyType;
use sha2::{Digest, Sha256};

// OBJECT IDENTIFIER elements, encoded
const OID_EC_PUBLIC_KEY: [u8; 9] = [0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
const OID_SECP256K1: [u8; 7] = [0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a];
const OID_PRIME256V1: [u8; 10] = [0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];

const OID_SECP384R1: [u8; 7] = [0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x22];

/// Whether this crate holds and signs with keys of the type: the two
/// 256-bit curves. P-384 is an account key type (`psibase::KeyType`), but
/// the node's prover has no such key yet (gofractally/psibase#2554), so
/// everything here that goes by a key's type asks through the three
/// functions below and treats a P-384 key as a key it does not support.
pub fn is_signing_type(key_type: KeyType) -> bool {
    match key_type {
        KeyType::Secp256k1 | KeyType::Secp256r1 => true,
        KeyType::Secp384r1 => false,
    }
}

/// `psibase::key_type` for the types this crate signs with
pub fn signing_key_type(spki: &[u8]) -> Option<KeyType> {
    psibase::key_type(spki).filter(|t| is_signing_type(*t))
}

/// `psibase::verified_key_type` for the types this crate signs with
pub fn signing_type_verified_by(service: psibase::AccountNumber) -> Option<KeyType> {
    psibase::verified_key_type(service).filter(|t| is_signing_type(*t))
}

fn curve_oid(key_type: KeyType) -> &'static [u8] {
    match key_type {
        KeyType::Secp256k1 => &OID_SECP256K1,
        KeyType::Secp256r1 => &OID_PRIME256V1,
        KeyType::Secp384r1 => &OID_SECP384R1,
    }
}

fn curve_of_oid(oid: &[u8]) -> Result<KeyType, Error> {
    if oid == OID_SECP256K1 {
        Ok(KeyType::Secp256k1)
    } else if oid == OID_PRIME256V1 {
        Ok(KeyType::Secp256r1)
    } else {
        Err(Error::UnsupportedKey)
    }
}

/// n for each curve, big-endian (`verifier.hpp` has n / 2)
const K1_ORDER: [u8; 32] = [
    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xfe,
    0xba, 0xae, 0xdc, 0xe6, 0xaf, 0x48, 0xa0, 0x3b, 0xbf, 0xd2, 0x5e, 0x8c, 0xd0, 0x36, 0x41, 0x41,
];
const R1_ORDER: [u8; 32] = [
    0xff, 0xff, 0xff, 0xff, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
    0xbc, 0xe6, 0xfa, 0xad, 0xa7, 0x17, 0x9e, 0x84, 0xf3, 0xb9, 0xca, 0xc2, 0xfc, 0x63, 0x25, 0x51,
];

fn order(key_type: KeyType) -> &'static [u8; 32] {
    match key_type {
        KeyType::Secp256k1 => &K1_ORDER,
        KeyType::Secp256r1 => &R1_ORDER,
        // (callers ask `is_signing_type` first: a 64-byte signature is
        // never a P-384 signature)
        KeyType::Secp384r1 => unreachable!("a 256-bit order was asked for P-384"),
    }
}

/// n - s
fn negate(s: &[u8], key_type: KeyType) -> [u8; 32] {
    let n = order(key_type);
    let mut other = [0u8; 32];
    let mut borrow = 0i16;
    for i in (0..32).rev() {
        let d = n[i] as i16 - s[i] as i16 - borrow;
        borrow = (d < 0) as i16;
        other[i] = (d + 256 * borrow) as u8;
    }
    other
}

/// Whether the 64-byte signature `r ‖ s` has s ≤ n/2 on this curve
/// (C++ `verifier::isLowS`)
pub fn is_low_s(signature: &[u8; 64], key_type: KeyType) -> bool {
    // (64 bytes are not a P-384 signature in any form)
    if !is_signing_type(key_type) {
        return false;
    }
    // s <= n/2 exactly when s <= n - s, because n is odd.
    signature[32..] <= negate(&signature[32..], key_type)[..]
}

/// Rewrites a raw `r ‖ s` signature into the low-S form, s ≤ n/2 (C++
/// `normalizeSignature`). The verifiers accept no other form. A signature
/// that is not 64 bytes is left as it is.
pub fn normalize_signature(signature: &mut [u8], key_type: KeyType) {
    if signature.len() != 64 || !is_signing_type(key_type) {
        return;
    }
    let other = negate(&signature[32..], key_type);
    if other[..] < signature[32..] {
        signature[32..].copy_from_slice(&other);
    }
}

/// The DER SubjectPublicKeyInfo of an encoded point (C++ `i2d_PUBKEY`)
pub fn spki_from_point(key_type: KeyType, point: &[u8]) -> Vec<u8> {
    let algorithm = der::tlv(
        der::SEQUENCE,
        &der::concat(&[&OID_EC_PUBLIC_KEY, curve_oid(key_type)]),
    );
    let bits = der::tlv(der::BIT_STRING, &der::concat(&[&[0], point]));
    der::tlv(der::SEQUENCE, &der::concat(&[&algorithm, &bits]))
}

/// The SHA-256 of a DER SubjectPublicKeyInfo: the fingerprint of a key, and
/// the `CKA_ID` the node gives a key it stores in a PKCS #11 token
/// (`PKCS11Prover.cpp`, `storeEcKey`).
pub fn fingerprint(spki: &[u8]) -> [u8; 32] {
    Sha256::digest(spki).into()
}

/// `spki` as a PEM document (`-----BEGIN PUBLIC KEY-----`)
pub fn public_key_pem(spki: &[u8]) -> String {
    crate::pem::pem_encode(spki, "PUBLIC KEY")
}

/// Reads a public key file: PEM `PUBLIC KEY` or the DER itself. The result
/// is the DER SubjectPublicKeyInfo, which must be one a verifier accepts
/// (`verifier.hpp`, `keyType`).
pub fn public_key_from_file_contents(contents: &[u8]) -> Result<Vec<u8>, Error> {
    let der = match std::str::from_utf8(contents) {
        Ok(text) if crate::pem::pem_label(text).is_some() => {
            crate::pem::pem_decode(text, "PUBLIC KEY")
                .ok_or_else(|| Error::InvalidKey("not a PEM public key".into()))?
        }
        _ => contents.to_vec(),
    };
    if signing_key_type(&der).is_none() {
        return Err(Error::UnsupportedKey);
    }
    Ok(der)
}

enum Secret {
    K1(k256::ecdsa::SigningKey),
    R1(p256::ecdsa::SigningKey),
}

/// A secp256k1 or P-256 private key with the form of its public point.
/// The secret is erased when the key is dropped (the `ecdsa` crate's
/// `SigningKey` does that).
pub struct PrivateKey {
    secret: Secret,
    /// The public point as claims name it: 33 or 65 bytes
    point: Vec<u8>,
}

// Not derived: the key must not end up in a log.
impl std::fmt::Debug for PrivateKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PrivateKey")
            .field("key_type", &self.key_type())
            .field("compressed", &self.compressed())
            .finish_non_exhaustive()
    }
}

impl PrivateKey {
    /// A new key (C++ `generateKey`). Its public key is in the compressed
    /// form. `key_type` is one this crate signs with (`is_signing_type`):
    /// asking for another is a mistake of the caller and panics.
    pub fn generate(key_type: KeyType) -> Self {
        let mut rng = rand_core::OsRng;
        let secret = match key_type {
            KeyType::Secp256k1 => Secret::K1(k256::ecdsa::SigningKey::random(&mut rng)),
            KeyType::Secp256r1 => Secret::R1(p256::ecdsa::SigningKey::random(&mut rng)),
            KeyType::Secp384r1 => panic!("PrivateKey::generate: the prover has no P-384 keys"),
        };
        Self::with_form(secret, true)
    }

    /// The key with this secret number, big-endian. Fails if it is 0 or not
    /// below the group order.
    pub fn from_secret(
        key_type: KeyType,
        secret: &[u8; 32],
        compressed: bool,
    ) -> Result<Self, Error> {
        let bad = |_| Error::InvalidKey("the private key is 0 or not below the group order".into());
        let secret = match key_type {
            KeyType::Secp256k1 => {
                Secret::K1(k256::ecdsa::SigningKey::from_slice(secret).map_err(bad)?)
            }
            KeyType::Secp256r1 => {
                Secret::R1(p256::ecdsa::SigningKey::from_slice(secret).map_err(bad)?)
            }
            KeyType::Secp384r1 => return Err(Error::UnsupportedKey),
        };
        Ok(Self::with_form(secret, compressed))
    }

    /// A secp256k1 key read from WIF (C++ `OpenSSLProver(const WifKey&)`):
    /// the public key is in the form the string asks for.
    pub fn from_wif(key: &psibase::WifKey) -> Result<Self, Error> {
        Self::from_secret(KeyType::Secp256k1, &key.secret, key.compressed)
    }

    fn with_form(secret: Secret, compressed: bool) -> Self {
        let point = match &secret {
            Secret::K1(key) => key
                .verifying_key()
                .to_encoded_point(compressed)
                .as_bytes()
                .to_vec(),
            Secret::R1(key) => key
                .verifying_key()
                .to_encoded_point(compressed)
                .as_bytes()
                .to_vec(),
        };
        PrivateKey { secret, point }
    }

    pub fn key_type(&self) -> KeyType {
        match self.secret {
            Secret::K1(_) => KeyType::Secp256k1,
            Secret::R1(_) => KeyType::Secp256r1,
        }
    }

    /// Whether claims name the compressed form of the public key
    pub fn compressed(&self) -> bool {
        self.point.len() == 33
    }

    /// The same key with the other form of its public key
    pub fn with_compressed(self, compressed: bool) -> Self {
        Self::with_form(self.secret, compressed)
    }

    /// The secret number, big-endian
    pub fn secret_bytes(&self) -> [u8; 32] {
        match &self.secret {
            Secret::K1(key) => key.to_bytes().into(),
            Secret::R1(key) => key.to_bytes().into(),
        }
    }

    /// The public point: `02/03 ‖ X` or `04 ‖ X ‖ Y`
    pub fn public_point(&self) -> &[u8] {
        &self.point
    }

    /// The DER SubjectPublicKeyInfo: the `rawData` of a claim for this key
    /// (C++ `getPublicKey`, `i2d_PUBKEY`)
    pub fn public_key_der(&self) -> Vec<u8> {
        spki_from_point(self.key_type(), &self.point)
    }

    pub fn public_key_pem(&self) -> String {
        public_key_pem(&self.public_key_der())
    }

    /// SEC1 `ECPrivateKey { 1, secret, [0] curve, [1] public key }`: what
    /// `i2d_PrivateKey` writes for an EC key, and so what the node writes to
    /// `key = {"service":...,"rawData":...}` in its config file.
    pub fn to_sec1_der(&self) -> Vec<u8> {
        self.ec_private_key(true)
    }

    fn ec_private_key(&self, with_parameters: bool) -> Vec<u8> {
        let secret = self.secret_bytes();
        let version = der::tlv(der::INTEGER, &[1]);
        let private = der::tlv(der::OCTET_STRING, &secret);
        let parameters = if with_parameters {
            der::tlv(der::context(0), curve_oid(self.key_type()))
        } else {
            Vec::new()
        };
        let public = der::tlv(
            der::context(1),
            &der::tlv(der::BIT_STRING, &der::concat(&[&[0], &self.point])),
        );
        der::tlv(
            der::SEQUENCE,
            &der::concat(&[&version, &private, &parameters, &public]),
        )
    }

    /// PKCS #8 `PrivateKeyInfo { 0, { id-ecPublicKey, curve }, ECPrivateKey
    /// { 1, secret, [1] public key } }`: what `openssl genpkey` and
    /// `i2d_PKCS8PrivateKey` write (the curve is not repeated inside).
    pub fn to_pkcs8_der(&self) -> Vec<u8> {
        let version = der::tlv(der::INTEGER, &[0]);
        let algorithm = der::tlv(
            der::SEQUENCE,
            &der::concat(&[&OID_EC_PUBLIC_KEY, curve_oid(self.key_type())]),
        );
        let key = der::tlv(der::OCTET_STRING, &self.ec_private_key(false));
        der::tlv(der::SEQUENCE, &der::concat(&[&version, &algorithm, &key]))
    }

    /// The PKCS #8 form as a PEM document (`-----BEGIN PRIVATE KEY-----`)
    pub fn to_pkcs8_pem(&self) -> String {
        crate::pem::pem_encode(&self.to_pkcs8_der(), "PRIVATE KEY")
    }

    /// Reads a DER private key as `d2i_AutoPrivateKey` does for the keys
    /// the node supports: a PKCS #8 `PrivateKeyInfo` for id-ecPublicKey with
    /// a named curve, or a SEC1 `ECPrivateKey` that names its curve.
    ///
    /// The public key keeps the form of the point in the file; with no
    /// point in the file it is uncompressed, as OpenSSL has it.
    pub fn from_der(data: &[u8]) -> Result<Self, Error> {
        let mut outer = Reader::new(data);
        let mut seq = Reader::new(outer.expect(der::SEQUENCE)?);
        outer.finish()?;
        let version = seq.expect(der::INTEGER)?;
        match seq.peek_tag() {
            Some(der::OCTET_STRING) if version == [1] => Self::from_ec_private_key(seq, None),
            Some(der::SEQUENCE) if version == [0] || version == [1] => {
                let mut algorithm = Reader::new(seq.expect(der::SEQUENCE)?);
                let (tag, oid) = algorithm.any()?;
                if tag != der::OID || der::tlv(tag, oid) != OID_EC_PUBLIC_KEY {
                    return Err(Error::UnsupportedKey);
                }
                // Explicit curve parameters (a SEQUENCE here) are not
                // supported: a verifier only knows the two named curves.
                let (tag, oid) = algorithm.any()?;
                if tag != der::OID {
                    return Err(Error::UnsupportedKey);
                }
                let key_type = curve_of_oid(&der::tlv(tag, oid))?;
                algorithm.finish()?;
                let private_key = seq.expect(der::OCTET_STRING)?;
                // attributes [0] and, in version 1, publicKey [1] may
                // follow; they say nothing this needs.
                let mut inner = Reader::new(private_key);
                let mut ec = Reader::new(inner.expect(der::SEQUENCE)?);
                inner.finish()?;
                if ec.expect(der::INTEGER)? != [1] {
                    return Err(Error::InvalidKey("unexpected ECPrivateKey version".into()));
                }
                Self::from_ec_private_key(ec, Some(key_type))
            }
            _ => Err(Error::UnsupportedKey),
        }
    }

    /// The rest of an ECPrivateKey after its version. `outer` is the curve
    /// that an enclosing PrivateKeyInfo named.
    fn from_ec_private_key(mut ec: Reader<'_>, outer: Option<KeyType>) -> Result<Self, Error> {
        let secret = ec.expect(der::OCTET_STRING)?;
        let mut inner = None;
        let mut point = None;
        while !ec.is_empty() {
            let (tag, contents) = ec.any()?;
            if tag == der::context(0) && inner.is_none() && point.is_none() {
                let mut r = Reader::new(contents);
                let (tag, oid) = r.any()?;
                if tag != der::OID {
                    return Err(Error::UnsupportedKey);
                }
                r.finish()?;
                inner = Some(curve_of_oid(&der::tlv(tag, oid))?);
            } else if tag == der::context(1) && point.is_none() {
                let mut r = Reader::new(contents);
                let bits = r.expect(der::BIT_STRING)?;
                r.finish()?;
                match bits.split_first() {
                    Some((0, p)) => point = Some(p),
                    _ => return Err(Error::InvalidKey("malformed public key".into())),
                }
            } else {
                return Err(Error::InvalidKey(
                    "unexpected element in ECPrivateKey".into(),
                ));
            }
        }
        let key_type = match (outer, inner) {
            (Some(a), Some(b)) if a != b => {
                return Err(Error::InvalidKey(
                    "the key names two different curves".into(),
                ))
            }
            (Some(a), _) => a,
            (None, Some(b)) => b,
            // OpenSSL: "missing parameters"
            (None, None) => {
                return Err(Error::InvalidKey("the key does not name its curve".into()))
            }
        };
        // OpenSSL reads the number whatever its length; it writes 32 bytes.
        if secret.is_empty() || secret.len() > 32 {
            return Err(Error::InvalidKey("the private key is not 32 bytes".into()));
        }
        let mut padded = [0u8; 32];
        padded[32 - secret.len()..].copy_from_slice(secret);
        let compressed = match point {
            None => false,
            Some(p) if p.len() == 33 && (p[0] == 2 || p[0] == 3) => true,
            Some(p) if p.len() == 65 && p[0] == 4 => false,
            // The hybrid form (06/07) is a third encoding that the verify
            // services refuse; a key that claims it could never sign.
            Some(_) => return Err(Error::InvalidKey("unsupported public key encoding".into())),
        };
        let result = Self::from_secret(key_type, &padded, compressed);
        padded.fill(0);
        let result = result?;
        if let Some(p) = point {
            // OpenSSL takes the point in the file as the public key without
            // comparing it with the private key. Such a file would make
            // claims for a key it cannot sign for; it is refused here.
            if p != result.point {
                return Err(Error::InvalidKey(
                    "the public key in the file is not the public key of the private key".into(),
                ));
            }
        }
        Ok(result)
    }

    /// Reads a PEM private key: `PRIVATE KEY` (PKCS #8) or `EC PRIVATE KEY`
    /// (SEC1, what `openssl ecparam -genkey` writes)
    pub fn from_pem(text: &str) -> Result<Self, Error> {
        // `openssl ecparam -genkey` writes an EC PARAMETERS block first.
        let start = text
            .find("-----BEGIN PRIVATE KEY-----")
            .or_else(|| text.find("-----BEGIN EC PRIVATE KEY-----"));
        let text = match start {
            Some(pos) => &text[pos..],
            None => text,
        };
        let der = crate::pem::pem_decode(text, "PRIVATE KEY")
            .or_else(|| crate::pem::pem_decode(text, "EC PRIVATE KEY"))
            .ok_or_else(|| Error::InvalidKey("not a PEM private key".into()))?;
        Self::from_der(&der)
    }

    /// Reads the contents of a private key file: PEM, DER, or (secp256k1
    /// only) a line of WIF.
    pub fn from_file_contents(contents: &[u8]) -> Result<Self, Error> {
        if let Ok(text) = std::str::from_utf8(contents) {
            if psibase::looks_like_wif(text) {
                let key = psibase::wif_decode(text)
                    .map_err(|e| Error::InvalidKey(e.message().to_string()))?;
                return Self::from_wif(&key);
            }
            if text.contains("-----BEGIN ") {
                return Self::from_pem(text);
            }
        }
        Self::from_der(contents)
    }

    /// The WIF string of a secp256k1 key, asking for the form of public key
    /// this key has. `None` for a P-256 key: it has no such form.
    pub fn to_wif(&self) -> Option<String> {
        match self.key_type() {
            KeyType::Secp256k1 => psibase::wif_encode(
                &self.secret_bytes(),
                self.compressed(),
                psibase::WifNetwork::Mainnet,
            )
            .ok(),
            KeyType::Secp256r1 | KeyType::Secp384r1 => None,
        }
    }

    /// Signs the SHA-256 of `data` (C++ `EVP_DigestSign` with
    /// `EVP_sha256()`, then `der2compact` and `normalizeSignature`): 64
    /// bytes `r ‖ s`, each 32 bytes big-endian, with s ≤ n/2.
    ///
    /// The nonce is the deterministic one of RFC 6979, so the same key and
    /// data give the same signature. OpenSSL draws a random nonce; both are
    /// ECDSA signatures that any verifier accepts.
    pub fn sign(&self, data: &[u8]) -> [u8; 64] {
        self.sign_prehashed(&Sha256::digest(data).into())
    }

    /// Signs a SHA-256 digest that the caller computed
    pub fn sign_prehashed(&self, digest: &[u8; 32]) -> [u8; 64] {
        let mut signature: [u8; 64] = match &self.secret {
            Secret::K1(key) => {
                let sig: k256::ecdsa::Signature = key
                    .sign_prehash(digest)
                    .expect("ECDSA signing cannot fail for a 32-byte digest");
                sig.to_bytes().into()
            }
            Secret::R1(key) => {
                let sig: p256::ecdsa::Signature = key
                    .sign_prehash(digest)
                    .expect("ECDSA signing cannot fail for a 32-byte digest");
                sig.to_bytes().into()
            }
        };
        normalize_signature(&mut signature, self.key_type());
        signature
    }
}

/// Why a signature was not accepted
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifyError {
    /// Not the SubjectPublicKeyInfo of a key a verifier accepts, or a point
    /// that is not on the curve, or the hybrid encoding
    UnsupportedPublicKey,
    /// Not 64 bytes, r or s out of range, s > n/2, or not the signature of
    /// this data by this key
    SignatureInvalid,
}

impl std::fmt::Display for VerifyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            VerifyError::UnsupportedPublicKey => "unsupported public key",
            VerifyError::SignatureInvalid => "signature invalid",
        })
    }
}
impl std::error::Error for VerifyError {}

/// Checks `signature` over a SHA-256 `digest` for the key whose DER
/// SubjectPublicKeyInfo is `spki`, with the rules of the verify services
/// (`packages/system/VerifyK1`, `VerifyR1`, `VerifyBr1`): the key exactly as
/// `verifier.hpp` recognizes it, compressed or uncompressed and not hybrid;
/// the signature 64 bytes `r ‖ s` with s ≤ n/2.
///
/// **This is not how a node verifies.** A node runs the verify service's
/// wasm (plan 2.5). This function is for tools and tests, and is how the
/// tests show that signatures made by the C++ node verify here.
pub fn verify_prehashed(
    spki: &[u8],
    digest: &[u8; 32],
    signature: &[u8],
) -> Result<(), VerifyError> {
    let key_type = signing_key_type(spki).ok_or(VerifyError::UnsupportedPublicKey)?;
    let point = psibase::ec_point(spki, key_type).ok_or(VerifyError::UnsupportedPublicKey)?;
    let well_formed = match point.len() {
        65 => point[0] == 4,
        _ => point[0] == 2 || point[0] == 3,
    };
    if !well_formed {
        return Err(VerifyError::UnsupportedPublicKey);
    }
    let signature: &[u8; 64] = signature
        .try_into()
        .map_err(|_| VerifyError::SignatureInvalid)?;
    if !is_low_s(signature, key_type) {
        return Err(VerifyError::SignatureInvalid);
    }
    match key_type {
        KeyType::Secp256k1 => {
            let key = k256::ecdsa::VerifyingKey::from_sec1_bytes(point)
                .map_err(|_| VerifyError::UnsupportedPublicKey)?;
            let sig = k256::ecdsa::Signature::from_slice(signature)
                .map_err(|_| VerifyError::SignatureInvalid)?;
            key.verify_prehash(digest, &sig)
                .map_err(|_| VerifyError::SignatureInvalid)
        }
        KeyType::Secp256r1 => {
            let key = p256::ecdsa::VerifyingKey::from_sec1_bytes(point)
                .map_err(|_| VerifyError::UnsupportedPublicKey)?;
            let sig = p256::ecdsa::Signature::from_slice(signature)
                .map_err(|_| VerifyError::SignatureInvalid)?;
            key.verify_prehash(digest, &sig)
                .map_err(|_| VerifyError::SignatureInvalid)
        }
        KeyType::Secp384r1 => Err(VerifyError::UnsupportedPublicKey),
    }
}

/// [`verify_prehashed`] over the SHA-256 of `data`
pub fn verify(spki: &[u8], data: &[u8], signature: &[u8]) -> Result<(), VerifyError> {
    verify_prehashed(spki, &Sha256::digest(data).into(), signature)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len() / 2)
            .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
            .collect()
    }

    /// RFC 6979 A.2.5: P-256, SHA-256. The nonce is the deterministic one,
    /// so the signature is the one in the RFC, with s in the low form.
    #[test]
    fn rfc6979_p256() {
        let x: [u8; 32] = unhex("C9AFA9D845BA75166B5C215767B1D6934E50C3DB36E89B127B8A622B120F6721")
            .try_into()
            .unwrap();
        let key = PrivateKey::from_secret(KeyType::Secp256r1, &x, false).unwrap();
        // The public key of the RFC
        assert_eq!(
            key.public_point()[1..],
            unhex("60FED4BA255A9D31C961EB74C6356D68C049B8923B61FA6CE669622E60F29FB67903FE1008B8BC99A41AE9E95628BC64F2F1B20C2D7E9F5177A3C294D4462299")[..]
        );
        for (message, r, s) in [
            (
                "sample",
                "EFD48B2AACB6A8FD1140DD9CD45E81D69D2C877B56AAF991C34D0EA84EAF3716",
                "F7CB1C942D657C41D436C7A1B6E29F65F3E900DBB9AFF4064DC4AB2F843ACDA8",
            ),
            (
                "test",
                "F1ABB023518351CD71D881567B1EA663ED3EFCF6C5132B354F28D3B0B7D38367",
                "019F4113742A2B14BD25926B49C649155F267E60D3814B4C0CC84250E46F0083",
            ),
        ] {
            let signature = key.sign(message.as_bytes());
            assert_eq!(signature[..32], unhex(r)[..], "{message}: r");
            let s = unhex(s);
            let low = if s[0] >= 0x80 {
                negate(&s, KeyType::Secp256r1).to_vec()
            } else {
                s
            };
            assert_eq!(signature[32..], low[..], "{message}: s");
            assert!(is_low_s(&signature, KeyType::Secp256r1));
            assert_eq!(
                verify(&key.public_key_der(), message.as_bytes(), &signature),
                Ok(())
            );
        }
    }

    /// The deterministic secp256k1 signature that Bitcoin libraries test
    /// with: key 1, "Satoshi Nakamoto".
    #[test]
    fn rfc6979_secp256k1() {
        let mut x = [0u8; 32];
        x[31] = 1;
        let key = PrivateKey::from_secret(KeyType::Secp256k1, &x, true).unwrap();
        let signature = key.sign(b"Satoshi Nakamoto");
        assert_eq!(
            signature[..],
            unhex("934b1ea10a4b3c1757e2b0c017d0b6143ce3c9a7e6a4a49860d7a6ab210ee3d82442ce9d2b916064108014783e923ec36b49743e2ffa1c4496f01a512aafd9e5")[..]
        );
        assert_eq!(
            verify(&key.public_key_der(), b"Satoshi Nakamoto", &signature),
            Ok(())
        );
    }

    #[test]
    fn half_orders_are_those_of_verifier_hpp() {
        // verifier.hpp, k1HalfOrder and r1HalfOrder: the largest low s
        for (key_type, half) in [
            (
                KeyType::Secp256k1,
                "7fffffffffffffffffffffffffffffff5d576e7357a4501ddfe92f46681b20a0",
            ),
            (
                KeyType::Secp256r1,
                "7fffffff800000007fffffffffffffffde737d56d38bcf4279dce5617e3192a8",
            ),
        ] {
            let mut sig = [0u8; 64];
            sig[32..].copy_from_slice(&unhex(half));
            assert!(is_low_s(&sig, key_type));
            let mut normalized = sig;
            normalize_signature(&mut normalized, key_type);
            assert_eq!(normalized, sig);
            // half + 1 is high, and its twin is half
            sig[63] += 1;
            assert!(!is_low_s(&sig, key_type));
            normalize_signature(&mut sig, key_type);
            assert_eq!(sig[32..], unhex(half)[..]);
        }
    }

    #[test]
    fn encodings_round_trip() {
        for key_type in [KeyType::Secp256k1, KeyType::Secp256r1] {
            for compressed in [true, false] {
                let key = PrivateKey::generate(key_type).with_compressed(compressed);
                assert_eq!(key.compressed(), compressed);
                let spki = key.public_key_der();
                assert_eq!(psibase::key_type(&spki), Some(key_type));
                assert_eq!(
                    psibase::ec_point(&spki, key_type).unwrap().len(),
                    if compressed { 33 } else { 65 }
                );
                for der in [key.to_sec1_der(), key.to_pkcs8_der()] {
                    let back = PrivateKey::from_der(&der).unwrap();
                    assert_eq!(back.public_key_der(), spki);
                    assert_eq!(back.secret_bytes(), key.secret_bytes());
                    assert_eq!(back.to_sec1_der(), key.to_sec1_der());
                    assert_eq!(back.to_pkcs8_der(), key.to_pkcs8_der());
                }
                let back = PrivateKey::from_pem(&key.to_pkcs8_pem()).unwrap();
                assert_eq!(back.public_key_der(), spki);
                assert_eq!(
                    public_key_from_file_contents(key.public_key_pem().as_bytes()).unwrap(),
                    spki
                );
                assert_eq!(public_key_from_file_contents(&spki).unwrap(), spki);
                let signature = key.sign(b"data");
                assert_eq!(verify(&spki, b"data", &signature), Ok(()));
                assert_eq!(
                    verify(&spki, b"datb", &signature),
                    Err(VerifyError::SignatureInvalid)
                );
                // The other encoding of the same key verifies the same signature.
                let other = key.with_compressed(!compressed);
                assert_eq!(verify(&other.public_key_der(), b"data", &signature), Ok(()));
            }
        }
    }

    #[test]
    fn verify_refuses_what_the_services_refuse() {
        let key = PrivateKey::generate(KeyType::Secp256k1).with_compressed(false);
        let spki = key.public_key_der();
        let signature = key.sign(b"x");
        // the high-S twin
        let mut high = signature;
        high[32..].copy_from_slice(&negate(&signature[32..], KeyType::Secp256k1));
        assert_eq!(
            verify(&spki, b"x", &high),
            Err(VerifyError::SignatureInvalid)
        );
        // lengths
        assert_eq!(
            verify(&spki, b"x", &signature[..63]),
            Err(VerifyError::SignatureInvalid)
        );
        assert_eq!(
            verify(&spki, b"x", &[0u8; 64]),
            Err(VerifyError::SignatureInvalid)
        );
        // the hybrid encoding of the point
        let mut hybrid = spki.clone();
        let last = *hybrid.last().unwrap();
        hybrid[23] = 6 | (last & 1);
        assert_eq!(
            verify(&hybrid, b"x", &signature),
            Err(VerifyError::UnsupportedPublicKey)
        );
        // a point that is not on the curve
        let mut off = spki.clone();
        *off.last_mut().unwrap() ^= 1;
        assert_eq!(
            verify(&off, b"x", &signature),
            Err(VerifyError::UnsupportedPublicKey)
        );
        // trailing bytes, another curve's key for this curve's signature
        let mut long = spki.clone();
        long.push(0);
        assert_eq!(
            verify(&long, b"x", &signature),
            Err(VerifyError::UnsupportedPublicKey)
        );
        let r1 = PrivateKey::generate(KeyType::Secp256r1);
        assert_eq!(
            verify(&r1.public_key_der(), b"x", &signature),
            Err(VerifyError::SignatureInvalid)
        );
    }

    #[test]
    fn keys_do_not_print() {
        let key = PrivateKey::generate(KeyType::Secp256k1);
        let text = format!("{key:?}");
        let secret: String = key
            .secret_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert!(!text.to_lowercase().contains(&secret[..8]));
    }
}

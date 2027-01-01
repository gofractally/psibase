use p256::ecdsa::{SigningKey, VerifyingKey};
use p256::pkcs8::{EncodePrivateKey, EncodePublicKey};
use rand_core::OsRng;

use custom_error::custom_error;
use std::str::FromStr;

use der::asn1::{AnyRef, BitStringRef};
#[cfg(not(target_family = "wasm"))]
use der::{
    asn1::{ObjectIdentifier, OctetStringRef},
    Decode, Encode,
};
#[cfg(not(target_family = "wasm"))]
use spki::SubjectPublicKeyInfo;

#[cfg(not(target_family = "wasm"))]
use sha2::{Digest, Sha256, Sha384};

#[cfg(not(target_family = "wasm"))]
use subprocess::{Exec, Redirection};

#[cfg(not(target_family = "wasm"))]
use cryptoki::{
    context::{CInitializeArgs, Pkcs11},
    mechanism::Mechanism,
    object::{Attribute, AttributeType, KeyType, ObjectClass, ObjectHandle},
    session::{Session, SessionState, UserType},
    slot::{Slot, SlotInfo, TokenInfo},
    types::{AuthPin, RawAuthPin, Version},
};
#[cfg(not(target_family = "wasm"))]
use cryptoki_sys::CK_VERSION;

#[cfg(not(target_family = "wasm"))]
use std::{
    collections::{hash_map, HashMap},
    sync::{Arc, Mutex, OnceLock},
};

#[cfg(not(target_family = "wasm"))]
use percent_encoding::percent_decode_str;
#[cfg(not(target_family = "wasm"))]
use url::Url;

use crate::{account_raw, AccountNumber};

custom_error! {
    #[allow(clippy::enum_variant_names)] pub Error

    InvalidKey          = "Invalid key",
    VerifierNotAllowed  = "That service does not verify this kind of key",
    ExpectedPublicKey   = "Expected public key",
    ExpectedPrivateKey  = "Expected private key",
    InvalidPKCS11URI    = "Invalid PKCS #11 URI",
    NoMatchingKey       = "Key not found",
    PublicKeyNotFound   = "Public key not found",
    KeyTypeNotSupported = "Key type not supported",
    BadPinSource        = "Cannot interpret pin-source",
    PublicKeyRequired   = "Private key does not include public key",
}

#[cfg(not(target_family = "wasm"))]
custom_error! { pub K1Error
    OnlyK1              = "Only K1 keys are fully supported",
    Msg{s:String}       = "{s}",
}

#[cfg(not(target_family = "wasm"))]
#[derive(Debug, Clone)]
struct PKCS8PrivateKeyK1 {
    key: secp256k1::SecretKey,
    pubkey: Vec<u8>,
}

#[cfg(not(target_family = "wasm"))]
pub trait Signer: std::fmt::Debug + Sync + Send {
    /// The public key: the DER bytes of its SubjectPublicKeyInfo. A signer
    /// knows its key and how to sign with it, not which code checks its
    /// signatures on a chain: the id a transaction's claim names is given
    /// by whoever forms the transaction ([`CheckedKey`];
    /// doc/consensus/claims-build.md, 3.4).
    fn public_key(&self) -> Vec<u8>;
    fn sign(&self, data: &[u8]) -> Vec<u8>;
    /// Whether signing is done by a device or a person (a PKCS #11 token, a
    /// hardware key), which may ask for a PIN or a touch and take longer
    /// than the few seconds a hash-mode transaction lives: such a key's
    /// transactions are sequenced (gofractally/psibase#2512).
    fn confirmed_by_device(&self) -> bool {
        false
    }
}

#[cfg(not(target_family = "wasm"))]
const OID_ECDSA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.2.1");
#[cfg(not(target_family = "wasm"))]
const OID_SECP256K1: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.3.132.0.10");
#[cfg(not(target_family = "wasm"))]
const OID_NIST_P256: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.3.1.7");

#[cfg(not(target_family = "wasm"))]
impl Signer for PKCS8PrivateKeyK1 {
    fn public_key(&self) -> Vec<u8> {
        self.pubkey.clone()
    }
    fn sign(&self, data: &[u8]) -> Vec<u8> {
        let digest = secp256k1::Message::from_hashed_data::<secp256k1::hashes::sha256::Hash>(data);
        secp256k1::SECP256K1
            .sign_ecdsa(&digest, &self.key)
            .serialize_compact()
            .into()
    }
}

/// Refuses a key that no verifier accepts, so that it fails where it is
/// loaded and not when a transaction signed with it is rejected.
#[cfg(not(target_family = "wasm"))]
fn check_supported(pubkey: &[u8]) -> Result<(), Error> {
    crate::verifier_for(pubkey)
        .map(|_| ())
        .ok_or(Error::KeyTypeNotSupported)
}

/// The group order n of a curve, big-endian, if `spki` is a public key on
/// secp256k1 or P-256.
#[cfg(not(target_family = "wasm"))]
fn group_order(spki: &[u8]) -> Option<[u8; 32]> {
    const K1_OID: [u8; 7] = [0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a];
    const R1_OID: [u8; 10] = [0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
    const K1_ORDER: [u8; 32] = [
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xfe, 0xba, 0xae, 0xdc, 0xe6, 0xaf, 0x48, 0xa0, 0x3b, 0xbf, 0xd2, 0x5e, 0x8c, 0xd0, 0x36,
        0x41, 0x41,
    ];
    const R1_ORDER: [u8; 32] = [
        0xff, 0xff, 0xff, 0xff, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xbc, 0xe6, 0xfa, 0xad, 0xa7, 0x17, 0x9e, 0x84, 0xf3, 0xb9, 0xca, 0xc2, 0xfc, 0x63,
        0x25, 0x51,
    ];
    let contains = |oid: &[u8]| spki.windows(oid.len()).any(|w| w == oid);
    if contains(&K1_OID) {
        Some(K1_ORDER)
    } else if contains(&R1_OID) {
        Some(R1_ORDER)
    } else {
        None
    }
}

/// The group order n of P-384, big-endian
#[cfg(not(target_family = "wasm"))]
const P384_ORDER: [u8; 48] = [
    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xc7, 0x63, 0x4d, 0x81, 0xf4, 0x37, 0x2d, 0xdf,
    0x58, 0x1a, 0x0d, 0xb2, 0x48, 0xb0, 0xa7, 0x7a, 0xec, 0xec, 0x19, 0x6a, 0xcc, 0xc5, 0x29, 0x73,
];

/// Rewrites an r || s ECDSA signature (64 bytes; 96 for a P-384 key) into
/// the low-S form, s <= n/2. The verifiers accept no other form. (r, n - s)
/// is the same signature with the other of its two encodings.
#[cfg(not(target_family = "wasm"))]
fn normalize_signature(mut signature: Vec<u8>, pubkey: &[u8]) -> Vec<u8> {
    let order_256;
    let order: &[u8] = if crate::key_type(pubkey) == Some(crate::KeyType::Secp384r1) {
        &P384_ORDER
    } else if let Some(order) = group_order(pubkey) {
        order_256 = order;
        &order_256
    } else {
        return signature;
    };
    let size = order.len();
    if signature.len() != 2 * size {
        return signature;
    }
    // other = n - s
    let mut other = vec![0u8; size];
    let mut borrow = 0i16;
    for i in (0..size).rev() {
        let d = order[i] as i16 - signature[size + i] as i16 - borrow;
        borrow = (d < 0) as i16;
        other[i] = (d + 256 * borrow) as u8;
    }
    // s > n/2 exactly when n - s < s, because n is odd.
    if other[..] < signature[size..] {
        signature[size..].copy_from_slice(&other);
    }
    signature
}

#[cfg(not(target_family = "wasm"))]
#[derive(Debug)]
struct EcdsaPrivateKey {
    key_pair: ring::signature::EcdsaKeyPair,
    pubkey: Vec<u8>,
}

#[cfg(not(target_family = "wasm"))]
fn get_system_random() -> &'static ring::rand::SystemRandom {
    static INSTANCE: OnceLock<ring::rand::SystemRandom> = OnceLock::new();
    INSTANCE.get_or_init(|| ring::rand::SystemRandom::new())
}

#[cfg(not(target_family = "wasm"))]
impl Signer for EcdsaPrivateKey {
    fn public_key(&self) -> Vec<u8> {
        self.pubkey.clone()
    }
    fn sign(&self, data: &[u8]) -> Vec<u8> {
        let signature = self
            .key_pair
            .sign(get_system_random(), data)
            .expect("Failed to sign")
            .as_ref()
            .to_vec();
        normalize_signature(signature, &self.pubkey)
    }
}

#[cfg(not(target_family = "wasm"))]
const OID_SECP384R1: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.3.132.0.34");

/// A key type's signer module, as a program holds it
/// (gofractally/psibase#2554): the one program that makes the type's public
/// keys and proofs, the same file in a browser and on the command line.
/// This library does not load modules (it is also linked by programs that
/// sign nothing); a program that signs gives it a way to get one with
/// [`set_signer_modules`]. `rust/psibase_signer` is the loader.
#[cfg(not(target_family = "wasm"))]
pub struct SignerModule {
    /// The public key of a raw private key of the type, as a claim carries
    /// it
    pub public_key_of_secret: Box<dyn Fn(&[u8]) -> Result<Vec<u8>, anyhow::Error> + Send + Sync>,
    /// The proof of a raw private key over a transaction id, as the verify
    /// service accepts it
    pub sign_with_secret:
        Box<dyn Fn(&[u8], &[u8; 32]) -> Result<Vec<u8>, anyhow::Error> + Send + Sync>,
}

#[cfg(not(target_family = "wasm"))]
impl std::fmt::Debug for SignerModule {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SignerModule")
    }
}

/// How this program gets the signer module of a verify service
#[cfg(not(target_family = "wasm"))]
pub type SignerModules =
    Box<dyn Fn(crate::AccountNumber) -> Result<Arc<SignerModule>, anyhow::Error> + Send + Sync>;

#[cfg(not(target_family = "wasm"))]
static SIGNER_MODULES: std::sync::OnceLock<SignerModules> = std::sync::OnceLock::new();

/// Gives the library the program's way to get signer modules. Once, at the
/// start of the program; a second call changes nothing and returns false.
#[cfg(not(target_family = "wasm"))]
pub fn set_signer_modules(modules: SignerModules) -> bool {
    SIGNER_MODULES.set(modules).is_ok()
}

#[cfg(not(target_family = "wasm"))]
fn signer_module(verifier: crate::AccountNumber) -> Result<Arc<SignerModule>, anyhow::Error> {
    match SIGNER_MODULES.get() {
        Some(modules) => modules(verifier),
        None => Err(anyhow::anyhow!(
            "a key of {verifier} is used through its signer module, and this program loads none"
        )),
    }
}

/// A P-384 private key held in memory (gofractally/psibase#2554). What is
/// done with the secret (its public key, a proof) is done by verify-384's
/// signer module, not here.
#[cfg(not(target_family = "wasm"))]
#[derive(Debug, Clone)]
struct P384PrivateKey {
    secret: Vec<u8>,
    pubkey: Vec<u8>,
    module: Arc<SignerModule>,
}

/// The DER SubjectPublicKeyInfo of a P-384 key with its point as given:
/// 49 bytes (compressed) or 97 (uncompressed), the two forms verify-384
/// takes. Fails for any other length, a hybrid point, or a point that is
/// not on the curve, so that a key no verifier would take is refused where
/// it is loaded.
#[cfg(not(target_family = "wasm"))]
fn p384_public_key_info(point: &[u8]) -> Result<Vec<u8>, anyhow::Error> {
    let form_ok = match point.first() {
        Some(0x02) | Some(0x03) => point.len() == 49,
        Some(0x04) => point.len() == 97,
        _ => false,
    };
    if !form_ok || p384::PublicKey::from_sec1_bytes(point).is_err() {
        return Err(Error::InvalidKey.into());
    }
    Ok(Encode::to_der(&SubjectPublicKeyInfo {
        algorithm: spki::AlgorithmIdentifier {
            oid: OID_ECDSA,
            parameters: Some(OID_SECP384R1),
        },
        subject_public_key: BitStringRef::from_bytes(point)?,
    })?)
}

/// The point of the public key of the private key `secret` (48 bytes,
/// big-endian, in [1, n-1]: the module refuses anything else), compressed
/// (49 bytes) or not (97). The module gives the compressed point; the other
/// form of the same point is arithmetic on a public value.
#[cfg(not(target_family = "wasm"))]
fn p384_point(
    module: &SignerModule,
    secret: &[u8],
    compressed: bool,
) -> Result<Vec<u8>, anyhow::Error> {
    use p384::elliptic_curve::sec1::ToEncodedPoint;
    let spki = (module.public_key_of_secret)(secret)?;
    let point = crate::ec_point(&spki, crate::KeyType::Secp384r1)
        .filter(|point| point.len() == 49)
        .ok_or_else(|| anyhow::anyhow!("the signer module gave what is not a P-384 key"))?;
    let key = p384::PublicKey::from_sec1_bytes(point)
        .map_err(|_| anyhow::anyhow!("the signer module gave what is not a P-384 key"))?;
    Ok(key.to_encoded_point(compressed).as_bytes().to_vec())
}

/// What a P-384 key signs and how (the rule of the verify-384 service): the
/// message is the 32-byte transaction id, SHA-256 of the packed
/// transaction; the signature is ECDSA with SHA-384 over that id, as
/// r || s, 96 bytes, in the low-S form. Deterministic (RFC 6979). Made by
/// the signer module.
#[cfg(not(target_family = "wasm"))]
impl Signer for P384PrivateKey {
    fn public_key(&self) -> Vec<u8> {
        self.pubkey.clone()
    }
    fn sign(&self, data: &[u8]) -> Vec<u8> {
        let id: [u8; 32] = Sha256::digest(data).into();
        (self.module.sign_with_secret)(&self.secret, &id).expect("Failed to sign")
    }
}

#[cfg(not(target_family = "wasm"))]
#[derive(Debug, Clone)]
struct PKCS11PrivateKey {
    session: Arc<Mutex<Session>>,
    key: ObjectHandle,
    pubkey: Vec<u8>,
}

#[cfg(not(target_family = "wasm"))]
fn extract_first<T>(mut v: Vec<T>) -> Result<T, Error> {
    v.truncate(1);
    if let Some(result) = v.pop() {
        Ok(result)
    } else {
        Err(Error::PublicKeyNotFound)
    }
}

#[cfg(not(target_family = "wasm"))]
fn get_ec_public_key_der(session: &Session, key: ObjectHandle) -> Result<Vec<u8>, anyhow::Error> {
    let attrs = session.get_attributes(key, &[AttributeType::EcParams, AttributeType::EcPoint])?;
    let [Attribute::EcParams(params), Attribute::EcPoint(point)] = &attrs[..] else {
        return Err(Error::PublicKeyNotFound)?;
    };

    let algid = spki::AlgorithmIdentifier {
        oid: OID_ECDSA,
        parameters: Some(ObjectIdentifier::from_der(&params)?),
    };
    Ok(Encode::to_der(&SubjectPublicKeyInfo {
        algorithm: algid,
        subject_public_key: BitStringRef::from_bytes(OctetStringRef::from_der(&point)?.as_bytes())?,
    })?)
}

#[cfg(not(target_family = "wasm"))]
fn get_public_key_der(session: &Session, key: ObjectHandle) -> Result<Vec<u8>, anyhow::Error> {
    match session.get_attributes(key, &[AttributeType::Class, AttributeType::KeyType])?[..] {
        [Attribute::Class(ObjectClass::PUBLIC_KEY), Attribute::KeyType(KeyType::EC)] => {
            get_ec_public_key_der(session, key)
        }
        _ => Err(Error::KeyTypeNotSupported)?,
    }
}

#[cfg(not(target_family = "wasm"))]
fn lookup_public_key(session: &Session, key: ObjectHandle) -> Result<ObjectHandle, anyhow::Error> {
    let id = extract_first(session.get_attributes(key, &[AttributeType::Id])?)?;
    Ok(extract_first(session.find_objects(&[
        id,
        Attribute::Class(ObjectClass::PUBLIC_KEY),
    ])?)?)
}

/// What a token is handed to sign `data` with the key `pubkey`: the token
/// signs the digest it is given as it is. For the 256-bit curves that is
/// the transaction id, SHA-256 of the data. verify-384 holds a proof
/// against SHA-384 of that id (what `P384PrivateKey` signs), so a P-384 key
/// is handed that.
#[cfg(not(target_family = "wasm"))]
fn token_digest(pubkey: &[u8], data: &[u8]) -> Vec<u8> {
    let id = Sha256::digest(data);
    match crate::key_type(pubkey) {
        Some(crate::KeyType::Secp384r1) => Sha384::digest(id).to_vec(),
        _ => id.to_vec(),
    }
}

#[cfg(not(target_family = "wasm"))]
impl Signer for PKCS11PrivateKey {
    fn public_key(&self) -> Vec<u8> {
        self.pubkey.clone()
    }
    fn sign(&self, data: &[u8]) -> Vec<u8> {
        let digest = token_digest(&self.pubkey, data);
        let session = self.session.lock().unwrap();
        // The token returns whichever s it computed.
        let signature = session.sign(&Mechanism::Ecdsa, self.key, &digest).unwrap();
        normalize_signature(signature, &self.pubkey)
    }
    fn confirmed_by_device(&self) -> bool {
        true
    }
}

#[cfg(not(target_family = "wasm"))]
struct PKCS11URI {
    // query
    pin_value: Option<String>,
    pin_source: Option<String>,
    module_path: Option<String>,
    module_name: Option<String>,
    // library
    library_description: Option<String>,
    library_manufacturer: Option<String>,
    library_version: Option<Version>,
    // slot
    slot_description: Option<String>,
    slot_id: Option<Slot>,
    slot_manufacturer: Option<String>,
    // token
    manufacturer: Option<String>,
    model: Option<String>,
    serial: Option<String>,
    token: Option<String>,
    // object
    id: Option<Vec<u8>>,
    object: Option<Vec<u8>>,
    type_: Option<ObjectClass>,
}

#[cfg(not(target_family = "wasm"))]
fn parse_version(v: &str) -> Result<Version, anyhow::Error> {
    if let Some((major, minor)) = v.split_once('.') {
        return Ok(Version::from(CK_VERSION {
            major: major.parse()?,
            minor: minor.parse()?,
        }));
    } else {
        return Err(Error::InvalidPKCS11URI)?;
    }
}

#[cfg(not(target_family = "wasm"))]
impl FromStr for PKCS11URI {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<PKCS11URI, anyhow::Error> {
        let url = Url::parse(s)?;
        let mut result = PKCS11URI {
            pin_value: None,
            pin_source: None,
            module_path: None,
            module_name: None,
            library_description: None,
            library_manufacturer: None,
            library_version: None,
            slot_description: None,
            slot_id: None,
            slot_manufacturer: None,
            manufacturer: None,
            model: None,
            serial: None,
            token: None,
            id: None,
            object: None,
            type_: None,
        };
        for (k, v) in url.query_pairs() {
            match &k as &str {
                "pin-value" => {
                    result.pin_value = Some(String::from_utf8(percent_decode_str(&v).collect())?)
                }
                "pin-source" => {
                    result.pin_source = Some(String::from_utf8(percent_decode_str(&v).collect())?)
                }
                "module-path" => {
                    result.module_path = Some(String::from_utf8(percent_decode_str(&v).collect())?)
                }
                "module-name" => {
                    result.module_name = Some(String::from_utf8(percent_decode_str(&v).collect())?)
                }
                _ => return Err(Error::InvalidPKCS11URI.into()),
            }
        }
        for attr in url.path().split(';') {
            if let Some((k, v)) = attr.split_once('=') {
                match k {
                    "library-description" => {
                        result.library_description =
                            Some(String::from_utf8(percent_decode_str(v).collect())?)
                    }
                    "library-manufacturer" => {
                        result.library_manufacturer =
                            Some(String::from_utf8(percent_decode_str(v).collect())?)
                    }
                    "library-version" => result.library_version = Some(parse_version(v)?),
                    "slot-description" => {
                        result.slot_description =
                            Some(String::from_utf8(percent_decode_str(&v).collect())?)
                    }
                    "slot-id" => {
                        result.slot_id = Some(Slot::try_from(u64::from_str(&String::from_utf8(
                            percent_decode_str(&v).collect(),
                        )?)?)?)
                    }
                    "slot-manufacturer" => {
                        result.slot_manufacturer =
                            Some(String::from_utf8(percent_decode_str(&v).collect())?)
                    }
                    "manufacturer" => {
                        result.manufacturer =
                            Some(String::from_utf8(percent_decode_str(&v).collect())?)
                    }
                    "model" => {
                        result.model = Some(String::from_utf8(percent_decode_str(&v).collect())?)
                    }
                    "serial" => {
                        result.serial = Some(String::from_utf8(percent_decode_str(&v).collect())?)
                    }
                    "token" => {
                        result.token = Some(String::from_utf8(percent_decode_str(&v).collect())?)
                    }
                    "id" => result.id = Some(percent_decode_str(v).collect()),
                    "object" => result.object = Some(percent_decode_str(v).collect()),
                    "type" => {
                        result.type_ = Some(
                            match String::from_utf8(percent_decode_str(&v).collect())?.as_str() {
                                "cert" => ObjectClass::CERTIFICATE,
                                "data" => ObjectClass::DATA,
                                "private" => ObjectClass::PRIVATE_KEY,
                                "public" => ObjectClass::PUBLIC_KEY,
                                "secret-key" => ObjectClass::SECRET_KEY,
                                _ => Err(Error::InvalidPKCS11URI)?,
                            },
                        )
                    }
                    _ => return Err(Error::InvalidPKCS11URI.into()),
                }
            } else {
                return Err(Error::InvalidPKCS11URI.into());
            }
        }
        Ok(result)
    }
}

#[cfg(not(target_family = "wasm"))]
impl PKCS11URI {
    fn matches_slot(&self, slot: Slot, sinfo: &SlotInfo) -> bool {
        if let Some(desc) = &self.slot_description {
            if desc != sinfo.slot_description() {
                return false;
            }
        }
        if let Some(id) = self.slot_id {
            if id != slot {
                return false;
            }
        }
        if let Some(manuf) = &self.slot_manufacturer {
            if manuf != sinfo.manufacturer_id() {
                return false;
            }
        }
        true
    }
    fn matches_token(&self, tinfo: &TokenInfo) -> bool {
        if let Some(manuf) = &self.manufacturer {
            if manuf != tinfo.manufacturer_id() {
                return false;
            }
        }
        if let Some(model) = &self.model {
            if model != tinfo.model() {
                return false;
            }
        }
        if let Some(serial) = &self.serial {
            if serial != tinfo.serial_number() {
                return false;
            }
        }
        if let Some(token) = &self.token {
            if token != tinfo.label() {
                return false;
            }
        }
        true
    }
    fn attrs(&self) -> Vec<Attribute> {
        let mut result = vec![];
        if let Some(id) = &self.id {
            result.push(Attribute::Id(id.clone()))
        }
        if let Some(object) = &self.object {
            result.push(Attribute::Label(object.clone()))
        }
        if let Some(type_) = self.type_ {
            result.push(Attribute::Class(type_))
        }
        result
    }
    fn get_module(&self) -> Result<String, anyhow::Error> {
        if let Some(path) = &self.module_path {
            Ok(path.to_string())
        } else if let Some(name) = &self.module_name {
            Ok(name.to_string() + ".so")
        } else {
            Ok("p11-kit-proxy.so".to_string())
        }
    }
}

fn read_key_file(
    key: &str,
    expected_label: &str,
    err: Error,
) -> Result<der::Document, anyhow::Error> {
    match der::Document::read_pem_file(key) {
        Ok((label, data)) => {
            if label != expected_label {
                Err(err.into())
            } else {
                Ok(data)
            }
        }
        Err(pem_err) => {
            if let Ok(data) = der::Document::read_der_file(key) {
                Ok(data)
            } else {
                Err(pem_err.into())
            }
        }
    }
}

#[cfg(not(target_family = "wasm"))]
struct PKCS11ModuleSet {
    modules: HashMap<String, (Pkcs11, HashMap<Slot, Arc<Mutex<Session>>>)>,
}

#[cfg(not(target_family = "wasm"))]
impl PKCS11ModuleSet {
    fn get_or_create(
        &mut self,
        filename: String,
    ) -> Result<&mut (Pkcs11, HashMap<Slot, Arc<Mutex<Session>>>), anyhow::Error> {
        match self.modules.entry(filename) {
            hash_map::Entry::Vacant(entry) => {
                let context = Pkcs11::new(entry.key())?;
                context.initialize(CInitializeArgs::OsThreads)?;
                Ok(entry.insert((context, HashMap::new())))
            }
            hash_map::Entry::Occupied(entry) => Ok(entry.into_mut()),
        }
    }
    fn instance() -> &'static Mutex<PKCS11ModuleSet> {
        static INSTANCE: OnceLock<Mutex<PKCS11ModuleSet>> = OnceLock::new();
        INSTANCE.get_or_init(|| {
            Mutex::new(PKCS11ModuleSet {
                modules: HashMap::new(),
            })
        })
    }
}

#[cfg(not(target_family = "wasm"))]
fn get_session<'a>(
    context: &Pkcs11,
    sessions: &'a mut HashMap<Slot, Arc<Mutex<Session>>>,
    slot: Slot,
) -> Result<&'a Arc<Mutex<Session>>, anyhow::Error> {
    match sessions.entry(slot) {
        hash_map::Entry::Vacant(entry) => {
            Ok(entry.insert(Arc::new(Mutex::new(context.open_ro_session(slot)?))))
        }
        hash_map::Entry::Occupied(entry) => Ok(entry.into_mut()),
    }
}

#[cfg(not(target_family = "wasm"))]
fn login(
    context: &Pkcs11,
    session: &Session,
    uri: &PKCS11URI,
    slot: Slot,
    prompt: bool,
) -> Result<(), anyhow::Error> {
    if session.get_session_info()?.session_state() == SessionState::RoUser {
        // Already logged in
    } else if let Some(pin) = &uri.pin_value {
        session.login(UserType::User, Some(&AuthPin::from_str(pin)?))?;
    } else if let Some(pin_source) = &uri.pin_source {
        if let Ok(pin_url) = Url::parse(pin_source) {
            if pin_url.scheme() == "file" {
                let pin = std::fs::read(pin_url.path())?;
                session.login_with_raw(UserType::User, &RawAuthPin::from(pin))?;
            } else {
                Err(Error::BadPinSource)?;
            }
        } else if pin_source.starts_with('|') {
            let pin = Exec::shell(&pin_source[1..])
                .stdout(Redirection::Pipe)
                .capture()?
                .stdout;
            session.login_with_raw(UserType::User, &RawAuthPin::from(pin))?;
        } else {
            Err(Error::BadPinSource)?;
        }
    } else if prompt {
        if context
            .get_token_info(slot)?
            .protected_authentication_path()
        {
            session.login(UserType::User, None)?;
        } else {
            // TODO: identify token
            let pin = rpassword::prompt_password("Enter pin: ")?;
            session.login(UserType::User, Some(&AuthPin::from_str(&pin)?))?;
        }
    }
    Ok(())
}

#[cfg(not(target_family = "wasm"))]
fn load_pkcs11_private_key(key: &str) -> Result<Arc<dyn Signer>, anyhow::Error> {
    let mut uri = PKCS11URI::from_str(key)?;
    if let Some(class) = uri.type_ {
        if class != ObjectClass::PRIVATE_KEY {
            Err(Error::ExpectedPrivateKey)?
        }
    } else {
        uri.type_ = Some(ObjectClass::PRIVATE_KEY)
    }
    let mut modules = PKCS11ModuleSet::instance().lock().unwrap();
    let (context, sessions) = modules.get_or_create(uri.get_module()?)?;
    let attrs = uri.attrs();
    for slot in context.get_slots_with_initialized_token()? {
        if uri.matches_slot(slot, &context.get_slot_info(slot)?)
            && uri.matches_token(&context.get_token_info(slot)?)
        {
            let session_mutex = get_session(context, sessions, slot)?;
            let session = session_mutex.lock().unwrap();
            login(context, &session, &uri, slot, true)?;

            for obj in session.find_objects(&attrs)? {
                let pubkey = get_public_key_der(&session, lookup_public_key(&session, obj)?)?;
                check_supported(&pubkey)?;
                let result = PKCS11PrivateKey {
                    session: session_mutex.clone(),
                    key: obj,
                    pubkey,
                };
                return Ok(Arc::new(result));
            }
        }
    }
    return Err(Error::NoMatchingKey.into());
}

/// The WIF text that `key` is or names: the string itself, or the contents
/// of a small file that holds one. None if `key` is neither (a PEM or DER
/// file, or nothing readable).
#[cfg(not(target_family = "wasm"))]
fn read_wif(key: &str) -> Option<String> {
    if crate::looks_like_wif(key) {
        return Some(key.to_string());
    }
    match std::fs::read_to_string(key) {
        // Only a small text file can be one; anything else is left to the
        // PEM and DER readers.
        Ok(contents) if contents.len() < 128 && crate::looks_like_wif(&contents) => Some(contents),
        _ => None,
    }
}

/// The SubjectPublicKeyInfo of a secp256k1 key with its point in the given
/// form. The form matters: a claim must name the key byte for byte as the
/// account stores it.
#[cfg(not(target_family = "wasm"))]
fn k1_public_key_info(
    secret_key: &secp256k1::SecretKey,
    compressed: bool,
) -> Result<Vec<u8>, anyhow::Error> {
    let public_key = secp256k1::PublicKey::from_secret_key(secp256k1::SECP256K1, secret_key);
    let point: Vec<u8> = if compressed {
        public_key.serialize().to_vec()
    } else {
        public_key.serialize_uncompressed().to_vec()
    };
    Ok(Encode::to_der(&SubjectPublicKeyInfo {
        algorithm: spki::AlgorithmIdentifier {
            oid: OID_ECDSA,
            parameters: Some(OID_SECP256K1),
        },
        subject_public_key: BitStringRef::from_bytes(&point)?,
    })?)
}

/// The signer for a WIF private key, given either as the string itself or
/// as a file that holds it. None if `key` is neither. The claim names the
/// public key in the form the string asks for (compressed for K... and
/// L..., uncompressed for 5...), which must be the form the account stores.
#[cfg(not(target_family = "wasm"))]
fn load_wif_private_key(key: &str) -> Result<Option<Arc<dyn Signer>>, anyhow::Error> {
    let Some(text) = read_wif(key) else {
        return Ok(None);
    };
    let wif = crate::wif_decode(&text)?;
    let secret_key = secp256k1::SecretKey::from_slice(&wif.secret)?;
    let pubkey_info = k1_public_key_info(&secret_key, wif.compressed)?;
    check_supported(&pubkey_info)?;
    Ok(Some(Arc::new(PKCS8PrivateKeyK1 {
        key: secret_key,
        pubkey: pubkey_info,
    })))
}

#[cfg(not(target_family = "wasm"))]
pub fn load_private_key(key: &str) -> Result<Arc<dyn Signer>, anyhow::Error> {
    if key.starts_with("pkcs11:") {
        return load_pkcs11_private_key(key);
    }
    if let Some(signer) = load_wif_private_key(key)? {
        return Ok(signer);
    }

    let data = read_key_file(key, "PRIVATE KEY", Error::ExpectedPrivateKey)?;
    let pkcs8_key = data.decode_msg::<pkcs8::PrivateKeyInfo>()?;
    match pkcs8_key.algorithm.oids()? {
        (OID_ECDSA, Some(oid)) => {
            let algid = spki::AlgorithmIdentifier {
                oid: OID_ECDSA,
                parameters: Some(oid),
            };

            if oid == OID_SECP384R1 {
                // A P-384 key claims the public key in the form the file
                // has it, which must be the form the account stores; a file
                // without one signs for the compressed key.
                let ec_key = sec1::EcPrivateKey::from_der(pkcs8_key.private_key)?;
                let module = signer_module(crate::VERIFY_384)?;
                let secret = ec_key.private_key;
                let point = match ec_key.public_key {
                    Some(point) => {
                        if point != &p384_point(&module, secret, point.len() == 49)?[..] {
                            return Err(Error::InvalidKey.into());
                        }
                        point.to_vec()
                    }
                    None => p384_point(&module, secret, true)?,
                };
                return Ok(Arc::new(P384PrivateKey {
                    pubkey: p384_public_key_info(&point)?,
                    secret: secret.to_vec(),
                    module,
                }));
            }
            let pubkey = sec1::EcPrivateKey::from_der(pkcs8_key.private_key)?.public_key;
            let pubkey_info = Encode::to_der(&SubjectPublicKeyInfo {
                algorithm: algid,
                subject_public_key: BitStringRef::from_bytes(
                    &pubkey.ok_or(Error::PublicKeyRequired)?,
                )?,
            })?;
            check_supported(&pubkey_info)?;
            match oid {
                OID_SECP256K1 => Ok(Arc::new(PKCS8PrivateKeyK1 {
                    key: secp256k1::SecretKey::from_slice(
                        sec1::EcPrivateKey::from_der(pkcs8_key.private_key)?.private_key,
                    )?,
                    pubkey: pubkey_info,
                })),
                OID_NIST_P256 => Ok(Arc::new(EcdsaPrivateKey {
                    key_pair: ring::signature::EcdsaKeyPair::from_pkcs8(
                        &ring::signature::ECDSA_P256_SHA256_FIXED_SIGNING,
                        data.as_bytes(),
                        get_system_random(),
                    )?,
                    pubkey: pubkey_info,
                })),
                _ => Err(Error::KeyTypeNotSupported.into()),
            }
        }
        _ => Err(Error::KeyTypeNotSupported.into()),
    }
}

#[cfg(not(target_family = "wasm"))]
fn load_pkcs11_public_key(key: &str) -> Result<Vec<u8>, anyhow::Error> {
    let mut uri = PKCS11URI::from_str(key)?;
    if let Some(class) = uri.type_ {
        if class != ObjectClass::PUBLIC_KEY {
            Err(Error::ExpectedPublicKey)?
        }
    } else {
        uri.type_ = Some(ObjectClass::PUBLIC_KEY)
    }
    let mut modules = PKCS11ModuleSet::instance().lock().unwrap();
    let (context, sessions) = modules.get_or_create(uri.get_module()?)?;
    let attrs = uri.attrs();
    for slot in context.get_slots_with_initialized_token()? {
        if uri.matches_slot(slot, &context.get_slot_info(slot)?)
            && uri.matches_token(&context.get_token_info(slot)?)
        {
            let session = get_session(context, sessions, slot)?.lock().unwrap();
            login(context, &session, &uri, slot, false)?;

            for obj in session.find_objects(&attrs)? {
                return get_public_key_der(&session, obj);
            }
        }
    }
    return Err(Error::NoMatchingKey.into());
}

#[cfg(not(target_family = "wasm"))]
#[derive(Debug, Clone)]
pub struct AnyPrivateKey {
    key: Arc<dyn Signer>,
}

/// A key that signs a transaction, with the hash of the code that checks
/// its signature there: the 32 bytes its claim names. The hash is not the
/// key's to know. Whoever forms the transaction read it from the chain
/// (`psibase::ClaimHashes`, `psibase::get_checked_keys`): the hash stored
/// with the key for the account that signs, or the hash of the code the
/// key type's checker account holds now (doc/consensus/claims-build.md,
/// 3.4).
#[cfg(not(target_family = "wasm"))]
#[derive(Debug, Clone)]
pub struct CheckedKey {
    key: AnyPrivateKey,
    checker: crate::Checksum256,
    /// For a key whose checker is the list's: the accounts `auth-sig` was
    /// asked about. It holds this key for none of them.
    asked: Option<crate::SignsFor>,
}

#[cfg(not(target_family = "wasm"))]
impl CheckedKey {
    /// The claim the key's signature is the proof of.
    pub fn claim(&self) -> crate::Claim {
        crate::key_claim(&self.checker, &self.key.public_key())
    }

    pub fn key(&self) -> &AnyPrivateKey {
        &self.key
    }

    pub fn checker(&self) -> crate::Checksum256 {
        self.checker
    }

    /// Whether the hash is the one the key type's checker account holds
    /// now, taken from the node's list because no record that was read
    /// holds the key: the key signs as a key no account holds.
    pub fn from_the_list(&self) -> bool {
        self.asked.is_some()
    }
}

/// The ending of a public key (the DER bytes of its SubjectPublicKeyInfo)
/// as a person sees the key: the last 8 characters of its PEM text, which
/// is what `psibase key show KEY` prints and a public key file holds.
pub fn key_ending(spki: &[u8]) -> String {
    let pem = public_key_pem(spki);
    let body: Vec<char> = pem
        .lines()
        .filter(|line| !line.starts_with("-----"))
        .flat_map(str::chars)
        .collect();
    body[body.len().saturating_sub(8)..].iter().collect()
}

/// One line for a person whose transaction a node refused, where a key
/// signed as a key no account holds ([`CheckedKey::from_the_list`]): the
/// key, and the accounts `auth-sig` was asked about, for none of which it
/// holds the key. `None` where every key's id came from a record.
///
/// The accounts are the ones that were asked about, with a record or
/// without one, whatever the tool sends as: a tool that asks about fewer
/// accounts than it has senders says so by this.
///
/// Where the tool has the option `--key-of` ([`crate::SignsFor::has_key_of`])
/// and no account was named with it, the line says how to name the account
/// that holds the key. The usual reason for such a refusal is that the key
/// is the key of an account that is not a sender (the account that owns
/// the sender), and it was stored with the hash of code its checker's
/// account no longer holds. The line says too that the option does not
/// reach the key of a member of a shared account (`auth-multi`): only
/// `auth-sig`'s records are read. A tool without the option is told of
/// none.
///
/// The line is for a node's REFUSAL of what was sent
/// ([`crate::refused_key_line`] gives it there and nowhere else): it says
/// how a key signed, not why a send failed.
#[cfg(not(target_family = "wasm"))]
pub fn key_of_hint(keys: &[CheckedKey]) -> Option<String> {
    let listed: Vec<(&CheckedKey, &crate::SignsFor)> = keys
        .iter()
        .filter_map(|key| Some((key, key.asked.as_ref()?)))
        .collect();
    let endings: Vec<String> = listed
        .iter()
        .map(|(key, _)| format!("`...{}`", key_ending(&key.key.public_key())))
        .collect();
    let (which, what, held, advice) = match endings.len() {
        0 => return None,
        1 => (
            "The key ending in",
            "a key",
            "auth-sig holds it for none of",
            "If auth-sig holds it for another account",
        ),
        _ => (
            "The keys ending in",
            "keys",
            "auth-sig holds none of them for any of",
            "If auth-sig holds one of them for another account",
        ),
    };
    // One reading asks about the same accounts for every key
    let asked = listed[0].1;
    let mut line = format!(
        "{which} {} signed as {what} no account holds: {held} {}",
        endings.join(", "),
        asked.asked_words()
    );
    if asked.has_key_of {
        if asked.named.is_empty() {
            line += &format!(". {advice}, name that account with --key-of ACCOUNT");
        }
        line += " (the option does not reach a shared account's member keys, auth-multi)";
    }
    Some(line)
}

/// Splits `VERIFIER=KEY`, the form in which a key is given together with
/// the service that verifies its signatures. Anything else is a key alone.
fn split_verifier(s: &str) -> (Option<AccountNumber>, &str) {
    if let Some((name, key)) = s.split_once('=') {
        if let Ok(service) = AccountNumber::from_exact(name) {
            if crate::verified_key_type(service).is_some() {
                return (Some(service), key);
            }
        }
    }
    (None, s)
}

#[cfg(not(target_family = "wasm"))]
impl AnyPrivateKey {
    /// The public key: the DER bytes of its SubjectPublicKeyInfo.
    pub fn public_key(&self) -> Vec<u8> {
        self.key.public_key()
    }

    /// The key as it signs a transaction whose claim names the code of the
    /// hash `checker` ([`CheckedKey`]).
    pub fn checked_by(&self, checker: crate::Checksum256) -> CheckedKey {
        CheckedKey {
            key: self.clone(),
            checker,
            asked: None,
        }
    }

    /// The same, `checker` being the hash the key type's checker account
    /// holds now, taken from the node's list because no record that was
    /// read holds the key ([`CheckedKey::from_the_list`]). `asked`: the
    /// accounts `auth-sig` was asked about.
    pub fn checked_by_the_list(
        &self,
        checker: crate::Checksum256,
        asked: &crate::SignsFor,
    ) -> CheckedKey {
        CheckedKey {
            asked: Some(asked.clone()),
            ..self.checked_by(checker)
        }
    }

    /// Whether the key is held by a device (given as a PKCS #11 URI): see
    /// [`Signer::confirmed_by_device`].
    pub fn confirmed_by_device(&self) -> bool {
        self.key.confirmed_by_device()
    }
}

#[cfg(not(target_family = "wasm"))]
impl crate::ReplayMode {
    /// The mode a tool signs in: sequenced if it was asked for, or if any
    /// of the keys is one a person or a device confirms (the few seconds
    /// of the hash mode can pass at a PIN prompt); the hash mode
    /// otherwise.
    pub fn for_keys(sequenced_asked: bool, keys: &[AnyPrivateKey]) -> Self {
        if sequenced_asked || keys.iter().any(|k| k.confirmed_by_device()) {
            Self::Sequenced
        } else {
            Self::Hash
        }
    }
}

/// `KEY` is a PKCS #11 URI, the path of a PEM or DER private key file, or a
/// secp256k1 private key in WIF (the string, or a file holding it). The
/// key alone: which code checks its signatures is read from the chain when
/// a transaction is formed, and is not said with the key.
#[cfg(not(target_family = "wasm"))]
impl FromStr for AnyPrivateKey {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        // (The key's own text is not repeated: it may be the key.)
        if let (Some(verifier), _) = split_verifier(s) {
            anyhow::bail!(
                "`{verifier}=KEY` is not a key to sign with: give the key alone. The checker \
                 of its signatures is read from the chain, from the record of the account \
                 that signs"
            );
        }
        Ok(Self {
            key: load_private_key(s)?,
        })
    }
}

/// A PUBLIC KEY, with the ACCOUNT of the verifier chosen for it: a key at
/// rest (`ClaimKey`), and no claim. `key.service` names a verifier's
/// account, which says the key's type and which checker account's code an
/// auth service is to store the key with; it is never copied into a claim.
/// A claim names code by its hash, read on the chain the claim is for
/// (doc/consensus/claims-build.md, H.2 and 5.5).
#[derive(Debug, Clone)]
pub struct AnyPublicKey {
    pub key: crate::ClaimKey,
}

impl AnyPublicKey {
    /// A key given as a DER SubjectPublicKeyInfo, with the default
    /// verifier's account for the key's type. Fails if no verifier accepts
    /// the key.
    pub fn from_spki(spki: Vec<u8>) -> Result<Self, Error> {
        let service = crate::verifier_for(&spki).ok_or(Error::KeyTypeNotSupported)?;
        Ok(Self {
            key: crate::ClaimKey {
                service,
                rawData: spki.into(),
            },
        })
    }

    /// The same key with the verifier's account `verifier`. Fails unless
    /// `verifier` is one of the verifiers allowed for the key.
    pub fn with_verifier(mut self, verifier: AccountNumber) -> Result<Self, Error> {
        if !crate::is_allowed_verifier(verifier, &self.key.rawData) {
            return Err(Error::VerifierNotAllowed);
        }
        self.key.service = verifier;
        Ok(self)
    }

    /// Whether the key has the default verifier for its type
    pub fn has_default_verifier(&self) -> bool {
        crate::verifier_for(&self.key.rawData) == Some(self.key.service)
    }

    pub fn auth_service(&self) -> AccountNumber {
        if crate::verified_key_type(self.key.service).is_some() {
            AccountNumber::new(account_raw!("auth-sig"))
        } else {
            panic!("Unknown verify service: {}", self.key.service.to_string());
        }
    }
}

/// `KEY` is a PKCS #11 URI or the path of a PEM or DER public key file, or a
/// secp256k1 private key in WIF (the string, or a file holding it), which
/// stands for its public key.
/// `VERIFIER=KEY` is the same key with that verify service chosen for it
/// in place of the default for its type, e.g. `verify-br1=alice.pub`.
impl FromStr for AnyPublicKey {
    type Err = anyhow::Error;
    fn from_str(key: &str) -> Result<Self, Self::Err> {
        let (verifier, key) = split_verifier(key);
        let with = |result: Self| -> Result<Self, anyhow::Error> {
            match verifier {
                Some(verifier) => Ok(result.with_verifier(verifier)?),
                None => Ok(result),
            }
        };
        #[cfg(not(target_family = "wasm"))]
        if key.starts_with("pkcs11:") {
            return with(Self::from_spki(load_pkcs11_public_key(key)?)?);
        }

        // A WIF private key stands for its public key, in the form the
        // string asks for: the key that `--sign` with the same string claims.
        #[cfg(not(target_family = "wasm"))]
        if let Some(text) = read_wif(key) {
            let wif = crate::wif_decode(&text)?;
            let secret_key = secp256k1::SecretKey::from_slice(&wif.secret)?;
            return with(Self::from_spki(k1_public_key_info(
                &secret_key,
                wif.compressed,
            )?)?);
        }

        let data = read_key_file(key, "PUBLIC KEY", Error::ExpectedPublicKey)?;

        data.decode_msg::<spki::SubjectPublicKeyInfo<AnyRef, BitStringRef>>()?;
        with(Self::from_spki(data.into_vec())?)
    }
}

/// Signs `trx` with `keys` for the block that `head` names
/// (`doc/consensus/claims.md`, section 8). The transaction's claims become
/// the keys' claims, each naming the id its key was given
/// ([`CheckedKey::claim`]); its header names the head's block and states the
/// budget for those claims; each key signs [`crate::signed_hash`] of that
/// block's whole id and the transaction's id. The header's other members
/// (its expiration or sequence, its flags) are the caller's.
///
/// THE BUDGET is the smallest that covers, for each key, a setup and what
/// the check of a key of its type needs UNDER THE HEAD'S PAIR: the need of
/// the type's default verifier ([`crate::key_check_need_parts`]), with its
/// pages at that pair's price. A key of a type whose verifier
/// has no need there signs nothing: the error says that the need is not
/// measured yet, and no figure is guessed ([`sign_transaction_stating`] is
/// for a caller that knows one). The need goes by the key's TYPE and not
/// by the code its claim names: the library has a number for the code of
/// a verifier that was measured and none for a hash, and a hash stored
/// with a key may be that of other code (doc/consensus/claims-build.md,
/// 4.1).
///
/// `head` and the keys' hashes are what the node the transaction goes to
/// answered just before ([`crate::get_signing_head`],
/// [`crate::get_checked_keys`]): a signature made for one block is not one
/// for another, and a hash is read each time a transaction is formed.
#[cfg(not(target_family = "wasm"))]
pub fn sign_transaction(
    trx: crate::Transaction,
    head: &crate::SigningHead,
    keys: &[CheckedKey],
) -> Result<crate::SignedTransaction, K1Error> {
    sign_naming(
        trx,
        head.refBlockIndex,
        &head.refBlockId,
        head.pair(),
        keys,
        None,
    )
}

/// [`sign_transaction`] by a caller that states itself what the check of
/// each key's signature needs beyond its setup: `needs`, one for each key
/// in the keys' order. For a key of a type whose verifier the library's
/// table has no need for, and for a key whose checker is code the caller
/// knows to need another number; the table is not asked.
#[cfg(not(target_family = "wasm"))]
pub fn sign_transaction_stating(
    trx: crate::Transaction,
    head: &crate::SigningHead,
    keys: &[CheckedKey],
    needs: &[u64],
) -> Result<crate::SignedTransaction, K1Error> {
    sign_naming(
        trx,
        head.refBlockIndex,
        &head.refBlockId,
        head.pair(),
        keys,
        Some(needs),
    )
}

/// Signs a SIGN-IN with `keys`: a transaction that is never put in a
/// block and names none. Its header's index is 0 and the keys sign
/// [`crate::signed_hash`] with [`crate::NO_BLOCK_ID`] in the block's
/// place, so it can never be used as a transaction. `pair` is the pair of
/// a head just read from the node the sign-in is sent to
/// ([`crate::SigningHead::pair`]): the pair that node's door holds it to
/// (doc/consensus/claims-build.md, 3.5).
#[cfg(not(target_family = "wasm"))]
pub fn sign_login(
    trx: crate::Transaction,
    pair: crate::claim_gas::Pair,
    keys: &[CheckedKey],
) -> Result<crate::SignedTransaction, K1Error> {
    sign_naming(trx, 0, &crate::NO_BLOCK_ID, pair, keys, None)
}

#[cfg(not(target_family = "wasm"))]
fn sign_naming(
    mut trx: crate::Transaction,
    ref_block_index: u8,
    block_id: &crate::Checksum256,
    pair: crate::claim_gas::Pair,
    keys: &[CheckedKey],
    stated: Option<&[u64]>,
) -> Result<crate::SignedTransaction, K1Error> {
    trx.claims = keys.iter().map(CheckedKey::claim).collect();
    trx.tapos.refBlockIndex = ref_block_index;
    // What the check of each key's signature needs: what the caller
    // states, or else the need of the default verifier of the key's type
    // under `pair`: its pages at that pair's price, not the default one.
    // (The claim names a hash, and no number goes by a hash.)
    let needs = match stated {
        Some(needs) if needs.len() == keys.len() => needs.to_vec(),
        Some(needs) => {
            return Err(K1Error::Msg {
                s: format!("{} needs are stated for {} keys", needs.len(), keys.len()),
            })
        }
        None => trx
            .claims
            .iter()
            .map(|claim| crate::key_check_need_parts(&claim.rawData).map(|need| need.under(pair)))
            .collect::<Result<Vec<u64>, _>>()
            .map_err(|why| K1Error::Msg { s: why.to_string() })?,
    };
    trx.tapos.claimBudget = crate::claim_gas::budget(pair, &needs).ok_or_else(|| K1Error::Msg {
        s: format!(
            "{} signatures need more than the chain allows one transaction's proofs",
            keys.len()
        ),
    })?;
    let transaction = psio::to_pssz(&trx);
    // A key signs the SHA-256 of what it is given: given the 86 bytes, it
    // signs `signed_hash`.
    let signed = crate::signed_hash_preimage(block_id, &crate::sha256(&transaction));
    let proofs = keys
        .iter()
        .map(|k| k.key.key.sign(&signed).into())
        .collect();
    Ok(crate::SignedTransaction {
        transaction: psio::pssz::Nested::unchecked(transaction),
        proofs,
        subjectiveData: None,
    })
}

/// A new secp256k1 private key, as the WIF key that `wif_encode` writes by
/// default: compressed public key, mainnet.
#[cfg(not(target_family = "wasm"))]
pub fn generate_k1_private_key() -> crate::WifKey {
    use rand_core::RngCore;
    let mut secret = [0u8; 32];
    loop {
        OsRng.fill_bytes(&mut secret);
        // Refuses 0 and anything not below the group order
        if secp256k1::SecretKey::from_slice(&secret).is_ok() {
            return crate::WifKey {
                secret,
                compressed: true,
                network: crate::WifNetwork::Mainnet,
            };
        }
    }
}

/// The secp256k1 private key that `key` is or names (WIF, a file holding
/// WIF, or a PEM or DER PKCS #8 file), with the form of its public key:
/// what WIF's compression flag says, or the form of the point in the file.
/// Fails for keys on other curves and for keys on a PKCS #11 device.
#[cfg(not(target_family = "wasm"))]
pub fn load_k1_private_key(key: &str) -> Result<crate::WifKey, anyhow::Error> {
    if key.starts_with("pkcs11:") {
        return Err(anyhow::anyhow!(
            "a key on a PKCS #11 device cannot be exported"
        ));
    }
    if let Some(text) = read_wif(key) {
        return Ok(crate::wif_decode(&text)?);
    }
    let data = read_key_file(key, "PRIVATE KEY", Error::ExpectedPrivateKey)?;
    let pkcs8_key = data.decode_msg::<pkcs8::PrivateKeyInfo>()?;
    if pkcs8_key.algorithm.oids()? != (OID_ECDSA, Some(OID_SECP256K1)) {
        return Err(anyhow::anyhow!(
            "only secp256k1 keys have a WIF form; other keys stay PEM"
        ));
    }
    let ec_key = sec1::EcPrivateKey::from_der(pkcs8_key.private_key)?;
    let secret_key = secp256k1::SecretKey::from_slice(ec_key.private_key)?;
    Ok(crate::WifKey {
        secret: secret_key.secret_bytes(),
        // A file without the public key signs with the compressed one
        compressed: ec_key.public_key.map_or(true, |point| point.len() == 33),
        network: crate::WifNetwork::Mainnet,
    })
}

/// A secp256k1 private key as a PKCS #8 PEM document, the form that OpenSSL
/// reads. The public key inside is in the form `key.compressed` says, so
/// that signing with the PEM file claims the same public key as signing
/// with the WIF string.
#[cfg(not(target_family = "wasm"))]
pub fn k1_private_key_pem(key: &crate::WifKey) -> Result<String, anyhow::Error> {
    let secret_key = secp256k1::SecretKey::from_slice(&key.secret)?;
    let public_key = secp256k1::PublicKey::from_secret_key(secp256k1::SECP256K1, &secret_key);
    let point: Vec<u8> = if key.compressed {
        public_key.serialize().to_vec()
    } else {
        public_key.serialize_uncompressed().to_vec()
    };
    let ec_key = Encode::to_der(&sec1::EcPrivateKey {
        private_key: &key.secret,
        parameters: None,
        public_key: Some(&point),
    })?;
    let der = Encode::to_der(&pkcs8::PrivateKeyInfo {
        algorithm: spki::AlgorithmIdentifier {
            oid: OID_ECDSA,
            parameters: Some(AnyRef::from(&OID_SECP256K1)),
        },
        private_key: &ec_key,
        public_key: None,
    })?;
    Ok(pem::encode_config(
        &pem::Pem::new("PRIVATE KEY", der),
        pem::EncodeConfig::new().set_line_ending(pem::LineEnding::LF),
    ))
}

/// A new P-384 private key as a PKCS #8 PEM document, the form OpenSSL
/// reads and the only text form such a key has (WIF is secp256k1's). The
/// public key inside is compressed (49 bytes): signing with the file claims
/// that key, and it is the smaller of the two forms an account can store.
#[cfg(not(target_family = "wasm"))]
pub fn generate_p384_private_key_pem() -> Result<String, anyhow::Error> {
    use rand_core::RngCore;
    let module = signer_module(crate::VERIFY_384)?;
    // 48 random bytes are a private key unless they are zero or not below
    // the group order (about one draw in 2^190): then the module refuses
    // them and others are drawn.
    for _ in 0..8 {
        let mut secret = [0u8; 48];
        OsRng.fill_bytes(&mut secret);
        if (module.public_key_of_secret)(&secret).is_ok() {
            return p384_private_key_pem(&secret, true);
        }
    }
    Err(anyhow::anyhow!(
        "the signer module of verify-384 takes no key"
    ))
}

/// The PKCS #8 PEM document of the P-384 private key `secret` (48 bytes,
/// big-endian), with its public key in the form asked for.
#[cfg(not(target_family = "wasm"))]
pub fn p384_private_key_pem(secret: &[u8], compressed: bool) -> Result<String, anyhow::Error> {
    let module = signer_module(crate::VERIFY_384)?;
    let point = p384_point(&module, secret, compressed)?;
    let ec_key = Encode::to_der(&sec1::EcPrivateKey {
        private_key: secret,
        parameters: None,
        public_key: Some(&point),
    })?;
    let der = Encode::to_der(&pkcs8::PrivateKeyInfo {
        algorithm: spki::AlgorithmIdentifier {
            oid: OID_ECDSA,
            parameters: Some(AnyRef::from(&OID_SECP384R1)),
        },
        private_key: &ec_key,
        public_key: None,
    })?;
    Ok(pem::encode_config(
        &pem::Pem::new("PRIVATE KEY", der),
        pem::EncodeConfig::new().set_line_ending(pem::LineEnding::LF),
    ))
}

/// A DER SubjectPublicKeyInfo as a PEM document
pub fn public_key_pem(spki: &[u8]) -> String {
    pem::encode_config(
        &pem::Pem::new("PUBLIC KEY", spki),
        pem::EncodeConfig::new().set_line_ending(pem::LineEnding::LF),
    )
}

/// A new P-256 key pair as PEM documents (public, private). This is what
/// the plugins that keep keys in the browser use. `generate_k1_private_key`
/// makes the secp256k1 key that the command line writes as WIF.
pub fn generate_keypair() -> Result<(String, String), anyhow::Error> {
    let signing_key = SigningKey::random(&mut OsRng);
    let verifying_key: &VerifyingKey = signing_key.verifying_key();

    let private_key = signing_key.to_pkcs8_pem(sec1::LineEnding::LF)?.to_string();
    let public_key = verifying_key
        .to_public_key_pem(sec1::LineEnding::LF)?
        .to_string();

    Ok((public_key, private_key))
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    /// A key as a signing tool sees one: `device` says whether a person
    /// or a device confirms each signature.
    #[derive(Debug)]
    struct KeyOfKind {
        device: bool,
    }
    impl super::Signer for KeyOfKind {
        fn public_key(&self) -> Vec<u8> {
            vec![]
        }
        fn sign(&self, _data: &[u8]) -> Vec<u8> {
            vec![]
        }
        fn confirmed_by_device(&self) -> bool {
            self.device
        }
    }

    #[test]
    fn the_mode_a_tool_signs_in_follows_the_kind_of_key() {
        use crate::ReplayMode;
        let key = |device| super::AnyPrivateKey {
            key: std::sync::Arc::new(KeyOfKind { device }),
        };
        let (file, token) = (key(false), key(true));
        // No key (an account anybody may sign for), or keys in files: hash
        assert_eq!(ReplayMode::for_keys(false, &[]), ReplayMode::Hash);
        assert_eq!(
            ReplayMode::for_keys(false, &[file.clone(), file.clone()]),
            ReplayMode::Hash
        );
        // A key a device confirms, alone or among others: sequenced
        assert_eq!(
            ReplayMode::for_keys(false, &[token.clone()]),
            ReplayMode::Sequenced
        );
        assert_eq!(
            ReplayMode::for_keys(false, &[file.clone(), token.clone()]),
            ReplayMode::Sequenced
        );
        // Asked for: sequenced whatever the keys
        assert_eq!(ReplayMode::for_keys(true, &[]), ReplayMode::Sequenced);
        assert_eq!(
            ReplayMode::for_keys(true, &[file.clone()]),
            ReplayMode::Sequenced
        );
        // The id a key's claim names does not change who confirms
        assert!(token.checked_by([7; 32].into()).key().confirmed_by_device());
        assert!(!file.checked_by([7; 32].into()).key().confirmed_by_device());
    }

    use super::*;
    use p256::ecdsa::signature::Verifier;
    use p256::pkcs8::DecodePublicKey;

    const K1_PARAMS: [u8; 7] = [0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a];
    const R1_PARAMS: [u8; 10] = [0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
    const P384_PARAMS: [u8; 7] = [0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x22];

    /// What the verify-384 service does with a claim's key, a transaction
    /// id and a proof, or the step that refuses them. It follows
    /// `verify_message` of the verify-384 core
    /// (packages/system/VerifyP384/core/src/lib.rs) step for step, in its
    /// order: the proof's length, the key's encoding, the point's form, the
    /// point on the curve, r and s in range, s low, and the signature
    /// against SHA-384 of the id.
    fn verify_384(spki: &[u8], id: &[u8; 32], proof: &[u8]) -> Result<(), &'static str> {
        use p384::ecdsa::signature::hazmat::PrehashVerifier;
        use p384::elliptic_curve::scalar::IsHigh;
        if proof.len() != 96 {
            return Err("the proof is not 96 bytes");
        }
        let point = crate::ec_point(spki, crate::KeyType::Secp384r1)
            .ok_or("the key is not a P-384 SubjectPublicKeyInfo")?;
        let prefix = if point.len() == 97 {
            0x04
        } else {
            0x02 | (point[0] & 1)
        };
        if point[0] != prefix {
            return Err("the point is in a form that is not accepted");
        }
        let key = p384::ecdsa::VerifyingKey::from_sec1_bytes(point)
            .map_err(|_| "the point is not on the curve")?;
        let signature =
            p384::ecdsa::Signature::from_slice(proof).map_err(|_| "r or s is out of range")?;
        if bool::from(signature.s().is_high()) {
            return Err("s is high");
        }
        key.verify_prehash(&sha2::Sha384::digest(id), &signature)
            .map_err(|_| "not the key's signature over SHA-384 of the id")
    }

    /// n / 2 for the curve of `pubkey`
    fn half_order(pubkey: &[u8]) -> [u8; 32] {
        let mut half = group_order(pubkey).unwrap();
        let mut carry = 0u8;
        for byte in half.iter_mut() {
            let next = *byte & 1;
            *byte = (*byte >> 1) | (carry << 7);
            carry = next;
        }
        half
    }

    fn is_low_s(signature: &[u8], pubkey: &[u8]) -> bool {
        signature.len() == 64 && signature[32..] <= half_order(pubkey)[..]
    }

    /// (r, n - s): the other encoding of the same signature
    fn other_s(signature: &[u8], pubkey: &[u8]) -> Vec<u8> {
        let order = group_order(pubkey).unwrap();
        let mut result = signature.to_vec();
        let mut borrow = 0i16;
        for i in (0..32).rev() {
            let d = order[i] as i16 - signature[32 + i] as i16 - borrow;
            borrow = (d < 0) as i16;
            result[32 + i] = (d + 256 * borrow) as u8;
        }
        result
    }

    fn verify(signature: &[u8], data: &[u8], pubkey: &[u8]) {
        if pubkey.windows(K1_PARAMS.len()).any(|w| w == K1_PARAMS) {
            let digest =
                secp256k1::Message::from_hashed_data::<secp256k1::hashes::sha256::Hash>(data);
            let key = secp256k1::PublicKey::from_slice(&pubkey[pubkey.len() - 65..]).unwrap();
            let signature = secp256k1::ecdsa::Signature::from_compact(signature).unwrap();
            secp256k1::SECP256K1
                .verify_ecdsa(&digest, &signature, &key)
                .unwrap();
        } else {
            VerifyingKey::from_public_key_der(pubkey)
                .unwrap()
                .verify(
                    data,
                    &p256::ecdsa::Signature::from_slice(signature).unwrap(),
                )
                .unwrap();
        }
    }

    #[test]
    fn normalize_signature_picks_the_low_s_form() {
        for params in [&K1_PARAMS[..], &R1_PARAMS[..]] {
            let half = half_order(params);
            let mut above = half;
            *above.last_mut().unwrap() += 1;
            let mut one = [0u8; 32];
            one[31] = 1;
            for s in [one, half, above, [0x5a; 32], [0xa5; 32]] {
                let mut signature = vec![7u8; 32];
                signature.extend_from_slice(&s);
                let other = other_s(&signature, params);
                // Exactly one of the two encodings is low.
                assert_ne!(is_low_s(&signature, params), is_low_s(&other, params));
                let low = if is_low_s(&signature, params) {
                    signature.clone()
                } else {
                    other.clone()
                };
                assert_eq!(normalize_signature(signature, params), low);
                assert_eq!(normalize_signature(other, params), low);
            }
        }
    }

    /// The SubjectPublicKeyInfo of a key on the curve `params` with the
    /// encoded point `point`, byte by byte. Nothing that is given one of
    /// these looks at the point, which need not be on the curve.
    fn spki_of(params: &[u8], point: &[u8]) -> Vec<u8> {
        // id-ecPublicKey
        const EC_PUBLIC_KEY: [u8; 9] = [0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
        let algorithm = EC_PUBLIC_KEY.len() + params.len();
        let mut key = vec![0x30, (2 + algorithm + 3 + point.len()) as u8];
        key.extend_from_slice(&[0x30, algorithm as u8]);
        key.extend_from_slice(&EC_PUBLIC_KEY);
        key.extend_from_slice(params);
        key.extend_from_slice(&[0x03, (point.len() + 1) as u8, 0x00]);
        key.extend_from_slice(point);
        key
    }

    /// The low-S rewrite for a P-384 key, with no token: the order it uses
    /// is the curve's, and what it makes of a 96-byte signature is what the
    /// `p384` crate makes of it. A signature of another curve's size is not
    /// its to rewrite.
    #[test]
    fn normalize_signature_picks_the_low_s_form_for_p384() {
        use p384::elliptic_curve::bigint::{Encoding, U384};
        use p384::elliptic_curve::scalar::IsHigh;
        use p384::elliptic_curve::Curve;

        let n = p384::NistP384::ORDER;
        assert_eq!(P384_ORDER, n.to_be_bytes());

        // A key with a compressed point and one with an uncompressed point
        let keys = [
            spki_of(&P384_PARAMS, &[&[0x02][..], &[0x11; 48]].concat()),
            spki_of(&P384_PARAMS, &[&[0x04][..], &[0x11; 96]].concat()),
        ];
        for key in &keys {
            assert_eq!(crate::key_type(key), Some(crate::KeyType::Secp384r1));
        }
        let signature_with = |s: &U384| [[7u8; 48], s.to_be_bytes()].concat();

        let one = U384::ONE;
        // (n - 1) / 2, the largest low s, and (n + 1) / 2, the smallest high
        let half = n.shr_vartime(1);
        let above = half.wrapping_add(&one);
        let last = n.wrapping_sub(&one);
        for (s, low) in [(one, one), (half, half), (above, half), (last, one)] {
            assert_eq!(
                normalize_signature(signature_with(&s), &keys[0]),
                signature_with(&low)
            );
        }

        // Those and a few others (the last borrows in every byte), each
        // with its other encoding, against the crate's own answer
        let mut borrows = [0xffu8; 48];
        borrows[0] = 0x80;
        let others = [[0x5a; 48], [0xa5; 48], borrows].map(|s| U384::from_be_slice(&s));
        for s in [one, half, above, last].into_iter().chain(others) {
            let pair = [s, n.wrapping_sub(&s)]
                .map(|s| p384::ecdsa::Signature::from_slice(&signature_with(&s)).unwrap());
            // Exactly one of the two encodings is high.
            assert_ne!(
                bool::from(pair[0].s().is_high()),
                bool::from(pair[1].s().is_high())
            );
            for signature in pair {
                let low = signature.normalize_s().unwrap_or(signature);
                for key in &keys {
                    assert_eq!(
                        normalize_signature(signature.to_bytes().to_vec(), key),
                        low.to_bytes().to_vec()
                    );
                }
            }
        }

        // A signature of the 256-bit curves' size under a P-384 key, and
        // one of P-384's size under a key of those curves, come back as
        // they are. (Their s would be a high one: a rewrite would show.)
        for key in &keys {
            assert_eq!(normalize_signature(vec![0xa5; 64], key), vec![0xa5; 64]);
        }
        let point = [&[0x04][..], &[0x11; 64]].concat();
        for (params, key_type) in [
            (&K1_PARAMS[..], crate::KeyType::Secp256k1),
            (&R1_PARAMS[..], crate::KeyType::Secp256r1),
        ] {
            let key = spki_of(params, &point);
            assert_eq!(crate::key_type(&key), Some(key_type));
            assert_eq!(normalize_signature(vec![0xa5; 96], &key), vec![0xa5; 96]);
        }
    }

    /// What a token is handed for a key of each type, with no token: the
    /// transaction id (SHA-256 of the data) for the two 256-bit curves,
    /// SHA-384 of that id for P-384. The digests here are of "abc" and were
    /// made by another program (`openssl dgst`), not by this one's hashes.
    #[test]
    fn a_token_is_handed_the_digest_its_key_type_signs() {
        fn unhex(text: &str) -> Vec<u8> {
            (0..text.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
                .collect()
        }
        // SHA-256("abc"), and SHA-384 of those 32 bytes
        let id = unhex("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let id_384 = unhex(concat!(
            "707c665f3478082cad5b4e4c2e616b4672949438b4811f82",
            "6031de3a6f5ac1d46b019655abfd5802adafe4b5bc2f61a7"
        ));
        for (params, key_type, coordinate, digest) in [
            (&K1_PARAMS[..], crate::KeyType::Secp256k1, 32, &id),
            (&R1_PARAMS[..], crate::KeyType::Secp256r1, 32, &id),
            (&P384_PARAMS[..], crate::KeyType::Secp384r1, 48, &id_384),
        ] {
            // the key with a compressed point, and with an uncompressed one
            for point in [
                [&[0x02][..], &vec![0x11; coordinate]].concat(),
                [&[0x04][..], &vec![0x11; 2 * coordinate]].concat(),
            ] {
                let key = spki_of(params, &point);
                assert_eq!(crate::key_type(&key), Some(key_type));
                assert_eq!(&token_digest(&key, b"abc"), digest, "{key_type:?}");
            }
        }
    }

    #[test]
    fn p256_key_file_signs_low_s() {
        let (_public, private) = generate_keypair().unwrap();
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), private).unwrap();
        let signer = load_private_key(file.path().to_str().unwrap()).unwrap();
        let pubkey = signer.public_key();
        for i in 0u32..128 {
            let data = i.to_le_bytes();
            let signature = signer.sign(&data);
            assert!(is_low_s(&signature, &pubkey), "message {i}");
            verify(&signature, &data, &pubkey);
        }
    }

    /// Signs with keys held by a PKCS #11 token (SoftHSM). A token returns
    /// whichever s it computed and cannot be told otherwise, so this checks
    /// that the signer normalizes afterwards. It also holds every proof of
    /// a P-384 key on the token to verify-384's rule (`verify_384`): such a
    /// key is handed another digest than the 256-bit curves' keys are, and
    /// its proof is 96 bytes.
    ///
    /// Runs when PSIBASE_TEST_SOFTHSM2 is the path of libsofthsm2.so.
    #[test]
    fn pkcs11_token_signs_low_s() {
        let Ok(module) = std::env::var("PSIBASE_TEST_SOFTHSM2") else {
            eprintln!("PSIBASE_TEST_SOFTHSM2 is not set; skipping the PKCS #11 signer test");
            return;
        };
        let util =
            std::env::var("PSIBASE_TEST_SOFTHSM2_UTIL").unwrap_or("softhsm2-util".to_string());
        const PIN: &str = "567890";

        let dir = tempfile::tempdir().unwrap();
        let tokens = dir.path().join("tokens");
        std::fs::create_dir(&tokens).unwrap();
        let conf = dir.path().join("softhsm2.conf");
        std::fs::write(
            &conf,
            format!(
                "directories.tokendir = {}\nobjectstore.backend = file\nlog.level = ERROR\n",
                tokens.display()
            ),
        )
        .unwrap();
        // Read by softhsm2-util and by the module when it is loaded below.
        std::env::set_var("SOFTHSM2_CONF", &conf);
        // softhsm2-util looks for the library at a compiled-in path, which is
        // wrong for a SoftHSM that is unpacked rather than installed.
        let status = std::process::Command::new(util)
            .args(["--module", &module])
            .args(["--init-token", "--free", "--label", "psibase-test"])
            .args(["--so-pin", "12345678", "--pin", PIN])
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());

        let keys = [("r1", &R1_PARAMS[..]), ("k1", &K1_PARAMS[..])];
        {
            let mut modules = PKCS11ModuleSet::instance().lock().unwrap();
            let (context, _) = modules.get_or_create(module.clone()).unwrap();
            let slot = context.get_slots_with_initialized_token().unwrap()[0];
            let session = context.open_rw_session(slot).unwrap();
            session
                .login(UserType::User, Some(&AuthPin::from_str(PIN).unwrap()))
                .unwrap();
            for (label, params) in keys.into_iter().chain([("p384", &P384_PARAMS[..])]) {
                session
                    .generate_key_pair(
                        &Mechanism::EccKeyPairGen,
                        &[
                            Attribute::Token(true),
                            Attribute::Verify(true),
                            Attribute::EcParams(params.to_vec()),
                            Attribute::Id(label.into()),
                            Attribute::Label(label.into()),
                        ],
                        &[
                            Attribute::Token(true),
                            Attribute::Sign(true),
                            Attribute::Id(label.into()),
                            Attribute::Label(label.into()),
                        ],
                    )
                    .unwrap();
            }
            session.logout().unwrap();
        }

        for (label, _) in keys {
            let uri = format!(
                "pkcs11:token=psibase-test;object={label}?module-path={module}&pin-value={PIN}"
            );
            let signer = load_private_key(&uri).unwrap();
            let pubkey = signer.public_key();
            for i in 0u32..64 {
                let data = i.to_le_bytes();
                let signature = signer.sign(&data);
                assert!(is_low_s(&signature, &pubkey), "{label} message {i}");
                verify(&signature, &data, &pubkey);
            }

            // What the token returns before normalization. If none of these
            // were high-S, the assertions above would not have tested anything.
            let mut modules = PKCS11ModuleSet::instance().lock().unwrap();
            let (context, sessions) = modules.get_or_create(module.clone()).unwrap();
            let slot = context.get_slots_with_initialized_token().unwrap()[0];
            let session = get_session(context, sessions, slot)
                .unwrap()
                .lock()
                .unwrap();
            let key = extract_first(
                session
                    .find_objects(&[
                        Attribute::Class(ObjectClass::PRIVATE_KEY),
                        Attribute::Label(label.into()),
                    ])
                    .unwrap(),
            )
            .unwrap();
            let high = (0u32..64)
                .filter(|i| {
                    let digest = Sha256::digest(i.to_le_bytes());
                    let raw = session.sign(&Mechanism::Ecdsa, key, &digest).unwrap();
                    !is_low_s(&raw, &pubkey)
                })
                .count();
            assert!(
                high > 0,
                "{label}: the token never returned a high-S signature"
            );
        }

        // A P-384 key on the token signs for verify-384, whose rule is not
        // the 256-bit verifiers': the digest is SHA-384 of the transaction
        // id, and the proof is 96 bytes (gofractally/psibase#3360). Every
        // proof is put to that rule; the refusals are counted by the step
        // that refused.
        let uri =
            format!("pkcs11:token=psibase-test;object=p384?module-path={module}&pin-value={PIN}");
        let signer = load_private_key(&uri).unwrap();
        // (a signer knows its key, not which code checks it on a chain:
        // what is held of the key here is that it is a P-384 one)
        let pubkey = signer.public_key();
        assert!(crate::ec_point(&pubkey, crate::KeyType::Secp384r1).is_some());
        let mut refused = std::collections::BTreeMap::<&str, u32>::new();
        for i in 0u32..64 {
            let data = i.to_le_bytes();
            let id: [u8; 32] = Sha256::digest(data).into();
            if let Err(why) = verify_384(&pubkey, &id, &signer.sign(&data)) {
                *refused.entry(why).or_default() += 1;
            }
        }
        assert!(
            refused.is_empty(),
            "verify-384 refuses proofs of the token's P-384 key, of 64: {refused:?}"
        );

        // What the token returns for that digest before normalization. If
        // these were all high-S or all low-S, the loop above would not have
        // met both.
        let mut modules = PKCS11ModuleSet::instance().lock().unwrap();
        let (context, sessions) = modules.get_or_create(module.clone()).unwrap();
        let slot = context.get_slots_with_initialized_token().unwrap()[0];
        let session = get_session(context, sessions, slot)
            .unwrap()
            .lock()
            .unwrap();
        let key = extract_first(
            session
                .find_objects(&[
                    Attribute::Class(ObjectClass::PRIVATE_KEY),
                    Attribute::Label("p384".into()),
                ])
                .unwrap(),
        )
        .unwrap();
        let high = (0u32..64)
            .filter(|i| {
                use p384::elliptic_curve::scalar::IsHigh;
                let digest = sha2::Sha384::digest(Sha256::digest(i.to_le_bytes()));
                let raw = session.sign(&Mechanism::Ecdsa, key, &digest).unwrap();
                let raw = p384::ecdsa::Signature::from_slice(&raw).unwrap();
                bool::from(raw.s().is_high())
            })
            .count();
        assert!(
            high > 0 && high < 64,
            "p384: the token returned {high} high-S signatures of 64"
        );
    }
}

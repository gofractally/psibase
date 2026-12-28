//! The PKCS #11 prover (`libraries/psibase/native/src/PKCS11Prover.cpp`)
//! and the little of the binding in `pkcs11.{hpp,cpp}` that it and the node
//! use, over the `cryptoki` crate.
//!
//! Only with the feature `pkcs11`: it loads a vendor's shared library into
//! the process.
//!
//! What the C++ does and this does the same way:
//!
//! - Keys of the node are the private key objects with `CKA_KEY_TYPE =
//!   CKK_EC` and `CKA_LABEL = "psibase block signing key"`.
//! - The public key of a private key is the public key object with the same
//!   `CKA_ID` (the private key object itself if there is none): `CKA_EC_PARAMS`
//!   is the curve, `CKA_EC_POINT` a DER OCTET STRING holding the point. The
//!   claim is the SubjectPublicKeyInfo of that curve and point, in the form
//!   the token stores the point.
//! - Signing uses `CKM_ECDSA_SHA256` when the key (`CKA_ALLOWED_MECHANISMS`)
//!   or else the token offers it, otherwise `CKM_ECDSA` over a SHA-256
//!   computed here. The token returns `r ‖ s`; s is brought to the low form.
//! - A new key is generated on the token (`CKM_EC_KEY_PAIR_GEN`) when the
//!   token can, with a random 8-byte `CKA_ID`; otherwise it is generated in
//!   software and stored. A key that is given is stored with the SHA-256 of
//!   its SubjectPublicKeyInfo as `CKA_ID`.

use crate::der;
use crate::keys::{fingerprint, normalize_signature, spki_from_point, PrivateKey};
use crate::pkcs11_uri::{self, LibraryInfo, SlotInfo, TokenInfo};
use crate::prover::{answers_for, check_verifier, CompoundProver, HeldKey, Prover};
use crate::Error;
use cryptoki::context::{CInitializeArgs, Pkcs11};
use cryptoki::mechanism::{Mechanism, MechanismType};
use cryptoki::object::{
    Attribute, AttributeInfo, AttributeType, KeyType as CkKeyType, ObjectClass, ObjectHandle,
};
use cryptoki::session::{Session, SessionState, UserType};
use cryptoki::slot::Slot;
use cryptoki::types::AuthPin;
use psibase::{AccountNumber, Claim, ClaimKey, KeyType};
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};

/// The label of the node's keys on a token (C++ `key_label`)
pub const KEY_LABEL: &str = "psibase block signing key";

fn ck(e: cryptoki::error::Error) -> Error {
    Error::Pkcs11(e.to_string())
}

// OBJECT IDENTIFIER elements: the CKA_EC_PARAMS of the curves
const PARAMS_SECP256K1: [u8; 7] = [0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a];
const PARAMS_PRIME256V1: [u8; 10] = [0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
const PARAMS_SECP384R1: [u8; 7] = [0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x22];

fn ec_params(key_type: KeyType) -> &'static [u8] {
    match key_type {
        KeyType::Secp256k1 => &PARAMS_SECP256K1,
        KeyType::Secp256r1 => &PARAMS_PRIME256V1,
        // Never asked for: the node makes and loads keys of the signing
        // types only (`keys::is_signing_type`), and P-384 is not one.
        KeyType::Secp384r1 => &PARAMS_SECP384R1,
    }
}

/// A loaded and initialized module (C++ `pkcs11::pkcs11_library`). The
/// module is finalized and unloaded when the last reference is dropped;
/// the node unloads modules before loading new ones
/// (`programs/psinode/main.cpp`, `setPKCS11Libs`), because loading one
/// module twice under two names does not work.
pub struct Pkcs11Library {
    ctx: Pkcs11,
}

impl Pkcs11Library {
    /// `dlopen`, `C_GetFunctionList`, `C_Initialize`
    pub fn load(path: &str) -> Result<Arc<Self>, Error> {
        let ctx = Pkcs11::new(path).map_err(ck)?;
        ctx.initialize(CInitializeArgs::OsThreads).map_err(ck)?;
        Ok(Arc::new(Pkcs11Library { ctx }))
    }

    pub fn info(&self) -> Result<LibraryInfo, Error> {
        let info = self.ctx.get_library_info().map_err(ck)?;
        let v = info.library_version();
        Ok(LibraryInfo {
            manufacturer_id: info.manufacturer_id().to_string(),
            library_description: info.library_description().to_string(),
            library_version: (v.major(), v.minor()),
        })
    }

    /// C++ `GetSlotList(tokenPresent)`
    pub fn slots(&self, token_present: bool) -> Result<Vec<Slot>, Error> {
        if token_present {
            self.ctx.get_slots_with_token().map_err(ck)
        } else {
            self.ctx.get_all_slots().map_err(ck)
        }
    }

    pub fn slot_info(&self, slot: Slot) -> Result<SlotInfo, Error> {
        let info = self.ctx.get_slot_info(slot).map_err(ck)?;
        Ok(SlotInfo {
            slot_description: info.slot_description().to_string(),
            manufacturer_id: info.manufacturer_id().to_string(),
        })
    }

    pub fn token_info(&self, slot: Slot) -> Result<TokenInfo, Error> {
        let info = self.ctx.get_token_info(slot).map_err(ck)?;
        Ok(TokenInfo {
            label: info.label().to_string(),
            manufacturer_id: info.manufacturer_id().to_string(),
            model: info.model().to_string(),
            serial_number: info.serial_number().to_string(),
        })
    }

    /// Whether the token in `slot` is initialized. The node lists only
    /// those (`get_pkcs11_tokens`).
    pub fn token_initialized(&self, slot: Slot) -> Result<bool, Error> {
        Ok(self
            .ctx
            .get_token_info(slot)
            .map_err(ck)?
            .token_initialized())
    }

    /// The slot of the one token that `uri` names (C++ `getPKCS11Slot`,
    /// for one library). Fails with the C++ texts when none or several
    /// match.
    pub fn find_token(&self, uri: &pkcs11_uri::Uri) -> Result<Option<Slot>, Error> {
        let mut found = None;
        if uri.matches_library(&self.info()?) {
            for slot in self.slots(true)? {
                if uri.matches_slot(slot.id(), &self.slot_info(slot)?)
                    && uri.matches_token(&self.token_info(slot)?)
                {
                    if found.is_some() {
                        return Err(Error::Pkcs11("Multiple tokens match URI".into()));
                    }
                    found = Some(slot);
                }
            }
        }
        Ok(found)
    }
}

/// A read-write session with a token (C++ `pkcs11::session`). A PKCS #11
/// session carries one operation at a time, so it is behind a lock.
pub struct Pkcs11Session {
    // Declared before `lib`: the session is closed before the module can
    // be finalized.
    session: Mutex<Session>,
    lib: Arc<Pkcs11Library>,
    slot: Slot,
}

impl Pkcs11Session {
    pub fn open(lib: Arc<Pkcs11Library>, slot: Slot) -> Result<Arc<Self>, Error> {
        let session = lib.ctx.open_rw_session(slot).map_err(ck)?;
        Ok(Arc::new(Pkcs11Session {
            session: Mutex::new(session),
            lib,
            slot,
        }))
    }

    pub fn library(&self) -> &Arc<Pkcs11Library> {
        &self.lib
    }

    pub fn slot(&self) -> Slot {
        self.slot
    }

    /// C++ `session::Login(std::string_view pin)`
    pub fn login(&self, pin: &str) -> Result<(), Error> {
        let pin = AuthPin::new(pin.to_string());
        self.session
            .lock()
            .unwrap()
            .login(UserType::User, Some(&pin))
            .map_err(ck)
    }

    /// C++ `session::Login()`: only a token with its own PIN pad
    pub fn login_protected(&self) -> Result<(), Error> {
        let info = self.lib.ctx.get_token_info(self.slot).map_err(ck)?;
        if info.protected_authentication_path() {
            self.session
                .lock()
                .unwrap()
                .login(UserType::User, None)
                .map_err(ck)
        } else {
            Err(Error::Pkcs11("pin required".into()))
        }
    }

    pub fn logout(&self) -> Result<(), Error> {
        self.session.lock().unwrap().logout().map_err(ck)
    }

    /// Whether the user is logged in (C++: state `rw_user_functions`)
    pub fn unlocked(&self) -> Result<bool, Error> {
        let info = self
            .session
            .lock()
            .unwrap()
            .get_session_info()
            .map_err(ck)?;
        Ok(info.session_state() == SessionState::RwUser)
    }

    fn mechanisms(&self) -> Result<Vec<MechanismType>, Error> {
        self.lib.ctx.get_mechanism_list(self.slot).map_err(ck)
    }
}

/// The DER SubjectPublicKeyInfo of the public key that belongs to
/// `private_key` (C++ `getPublicKey(session, key)`, `getEcPublicKey`)
fn get_public_key(session: &Session, private_key: ObjectHandle) -> Result<Vec<u8>, Error> {
    let attrs = session
        .get_attributes(private_key, &[AttributeType::Class, AttributeType::KeyType])
        .map_err(ck)?;
    let mut class = None;
    let mut key_type = None;
    for attr in attrs {
        match attr {
            Attribute::Class(c) => class = Some(c),
            Attribute::KeyType(t) => key_type = Some(t),
            _ => {}
        }
    }
    if class != Some(ObjectClass::PRIVATE_KEY) {
        return Err(Error::Pkcs11("Private key expected".into()));
    }
    if key_type != Some(CkKeyType::EC) {
        return Err(Error::Pkcs11("Unnimplemented key type".into()));
    }
    // look up the corresponding public key
    let id = session
        .get_attributes(private_key, &[AttributeType::Id])
        .map_err(ck)?
        .into_iter()
        .find(|a| matches!(a, Attribute::Id(_)))
        .ok_or_else(|| Error::Pkcs11("The key has no CKA_ID".into()))?;
    let public = session
        .find_objects(&[Attribute::Class(ObjectClass::PUBLIC_KEY), id])
        .map_err(ck)?;
    let key = public.first().copied().unwrap_or(private_key);
    let mut params = None;
    let mut point = None;
    for attr in session
        .get_attributes(key, &[AttributeType::EcParams, AttributeType::EcPoint])
        .map_err(ck)?
    {
        match attr {
            Attribute::EcParams(p) => params = Some(p),
            Attribute::EcPoint(p) => point = Some(p),
            _ => {}
        }
    }
    let (Some(params), Some(point)) = (params, point) else {
        return Err(Error::Pkcs11(
            "The key has no public key on the token".into(),
        ));
    };
    let key_type = if params == PARAMS_SECP256K1 {
        KeyType::Secp256k1
    } else if params == PARAMS_PRIME256V1 {
        KeyType::Secp256r1
    } else {
        return Err(Error::UnsupportedPublicKey);
    };
    // CKA_EC_POINT is the DER OCTET STRING of the point
    let mut reader = der::Reader::new(&point);
    let raw = reader
        .expect(der::OCTET_STRING)
        .map_err(|_| Error::Pkcs11("CKA_EC_POINT is not an OCTET STRING".into()))?;
    Ok(spki_from_point(key_type, raw))
}

/// C++ `storeEcKey`: the private key and the public key as two token
/// objects with the fingerprint of the key as their `CKA_ID`
fn store_key(session: &Session, label: &str, key: &PrivateKey) -> Result<ObjectHandle, Error> {
    let params = ec_params(key.key_type()).to_vec();
    let id = fingerprint(&key.public_key_der()).to_vec();
    let private = session
        .create_object(&[
            Attribute::Class(ObjectClass::PRIVATE_KEY),
            Attribute::KeyType(CkKeyType::EC),
            Attribute::Token(true),
            Attribute::Label(label.as_bytes().to_vec()),
            Attribute::Id(id.clone()),
            Attribute::EcParams(params.clone()),
            Attribute::Value(key.secret_bytes().to_vec()),
        ])
        .map_err(ck)?;
    session
        .create_object(&[
            Attribute::Class(ObjectClass::PUBLIC_KEY),
            Attribute::KeyType(CkKeyType::EC),
            Attribute::Token(true),
            Attribute::Label(label.as_bytes().to_vec()),
            Attribute::Id(id),
            Attribute::EcParams(params),
            Attribute::EcPoint(der::tlv(der::OCTET_STRING, key.public_point())),
        ])
        .map_err(ck)?;
    Ok(private)
}

/// C++ `generateKey(session, label, nid)`
fn generate_key(
    session: &Pkcs11Session,
    guard: &Session,
    label: &str,
    key_type: KeyType,
) -> Result<ObjectHandle, Error> {
    if session
        .mechanisms()?
        .contains(&MechanismType::ECC_KEY_PAIR_GEN)
    {
        // The ID is only a convenience. It isn't required for security.
        let id = loop {
            let mut id = vec![0u8; 8];
            rand_core::RngCore::fill_bytes(&mut rand_core::OsRng, &mut id);
            if guard
                .find_objects(&[Attribute::Id(id.clone())])
                .map_err(ck)?
                .is_empty()
            {
                break id;
            }
        };
        let (_public, private) = guard
            .generate_key_pair(
                &Mechanism::EccKeyPairGen,
                &[
                    Attribute::Token(true),
                    Attribute::Id(id.clone()),
                    Attribute::Label(label.as_bytes().to_vec()),
                    Attribute::Verify(true),
                    Attribute::EcParams(ec_params(key_type).to_vec()),
                ],
                &[
                    Attribute::Token(true),
                    Attribute::Id(id),
                    Attribute::Label(label.as_bytes().to_vec()),
                    Attribute::Sign(true),
                ],
            )
            .map_err(ck)?;
        return Ok(private);
    }
    // If there is no suitable key gen mechanism, fall back on generating
    // and importing a key
    store_key(guard, label, &PrivateKey::generate(key_type))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SignMechanism {
    /// `CKM_ECDSA_SHA256`: the token hashes
    EcdsaSha256,
    /// `CKM_ECDSA` over a digest computed here (C++ `prehash`)
    Ecdsa,
}

/// C++ `psibase::PKCS11Prover`
pub struct PKCS11Prover {
    service: AccountNumber,
    pub_key: Vec<u8>,
    session: Arc<Pkcs11Session>,
    private_key: ObjectHandle,
    mechanism: SignMechanism,
}

impl PKCS11Prover {
    /// A prover for a key that is on the token. `service` must be a
    /// verifier for the key.
    pub fn new(
        session: Arc<Pkcs11Session>,
        service: AccountNumber,
        private_key: ObjectHandle,
    ) -> Result<Self, Error> {
        let guard = session.session.lock().unwrap();
        let prover = Self::with_guard(&session, &guard, service, private_key);
        drop(guard);
        prover
    }

    fn with_guard(
        session: &Arc<Pkcs11Session>,
        guard: &Session,
        service: AccountNumber,
        private_key: ObjectHandle,
    ) -> Result<Self, Error> {
        let pub_key = get_public_key(guard, private_key)?;
        // C++ convertPublicKey: every verifier takes the SubjectPublicKeyInfo
        // as it is; the service has to be one for this key.
        check_verifier(service, &pub_key)?;
        // Use the CKA_ALLOWED_MECHANISMS attribute if available or the
        // token's mechanism list otherwise.
        //
        // The size is asked for first: cryptoki 0.6.2 reads an empty value
        // of this attribute through a null slice (object.rs:874), which a
        // debug build stops at. SoftHSM gives the attribute with no value.
        let has_value = matches!(
            guard
                .get_attribute_info(private_key, &[AttributeType::AllowedMechanisms])
                .ok()
                .as_deref(),
            Some([AttributeInfo::Available(size)]) if *size > 0
        );
        let allowed = if has_value {
            guard
                .get_attributes(private_key, &[AttributeType::AllowedMechanisms])
                .ok()
                .and_then(|attrs| {
                    attrs.into_iter().find_map(|a| match a {
                        Attribute::AllowedMechanisms(m) if !m.is_empty() => Some(m),
                        _ => None,
                    })
                })
        } else {
            None
        };
        let mechanisms = match allowed {
            Some(m) => m,
            None => session.mechanisms()?,
        };
        let mechanism = if mechanisms.contains(&MechanismType::ECDSA_SHA256) {
            SignMechanism::EcdsaSha256
        } else if mechanisms.contains(&MechanismType::ECDSA) {
            SignMechanism::Ecdsa
        } else {
            return Err(Error::Pkcs11("Key does not support ecdsa".into()));
        };
        Ok(PKCS11Prover {
            service,
            pub_key,
            session: session.clone(),
            private_key,
            mechanism,
        })
    }

    /// Generates a key of the type that `service` verifies, on the token
    pub fn generate(session: Arc<Pkcs11Session>, service: AccountNumber) -> Result<Self, Error> {
        let key_type = crate::keys::signing_type_verified_by(service)
            .ok_or(Error::UnsupportedVerifyService(service))?;
        let guard = session.session.lock().unwrap();
        let key = generate_key(&session, &guard, KEY_LABEL, key_type)?;
        let prover = Self::with_guard(&session, &guard, service, key);
        drop(guard);
        prover
    }

    /// Stores a DER private key on the token and returns its prover (C++
    /// `parseAndStoreKey`). The service is checked before the key is
    /// stored, so a mismatch leaves nothing behind.
    pub fn import(
        session: Arc<Pkcs11Session>,
        service: AccountNumber,
        key: &[u8],
    ) -> Result<Self, Error> {
        if crate::keys::signing_type_verified_by(service).is_none() {
            return Err(Error::Pkcs11("Unsupported verify service".into()));
        }
        let parsed = PrivateKey::from_der(key)?;
        check_verifier(service, &parsed.public_key_der())?;
        let guard = session.session.lock().unwrap();
        let handle = store_key(&guard, KEY_LABEL, &parsed)?;
        let prover = Self::with_guard(&session, &guard, service, handle);
        drop(guard);
        prover
    }

    /// This prover's key: its type and its public half. A key and no
    /// claim.
    pub fn key(&self) -> HeldKey {
        HeldKey {
            service: self.service,
            rawData: self.pub_key.clone(),
        }
    }

    fn is_for(&self, claim: &Claim) -> bool {
        answers_for(&self.pub_key, claim)
    }
}

impl Prover for PKCS11Prover {
    fn prove(&self, data: &[u8], claim: &Claim) -> Result<Vec<u8>, Error> {
        if !self.is_for(claim) {
            return Ok(Vec::new());
        }
        let guard = self.session.session.lock().unwrap();
        let mut signature = match self.mechanism {
            SignMechanism::EcdsaSha256 => {
                guard.sign(&Mechanism::EcdsaSha256, self.private_key, data)
            }
            SignMechanism::Ecdsa => {
                guard.sign(&Mechanism::Ecdsa, self.private_key, &Sha256::digest(data))
            }
        }
        .map_err(ck)?;
        // The token returns whichever s it computed (C++ formatSignature).
        if let Some(key_type) = crate::keys::signing_key_type(&self.pub_key) {
            normalize_signature(&mut signature, key_type);
        }
        Ok(signature)
    }

    fn remove(&self, claim: &Claim) -> bool {
        self.is_for(claim)
    }

    fn get_keys(&self, out: &mut Vec<HeldKey>) {
        out.push(self.key());
    }

    fn get_claim_keys(&self, _out: &mut Vec<ClaimKey>) {
        // PKCS #11 keys are stored in the token. They are not exported to
        // the config file.
    }
}

/// Adds a prover to `out` for every key on the token with this label (C++
/// `loadPKCS11Keys`). Each key is loaded for the default verifier of its
/// type. A key that cannot be loaded is skipped; the reasons are returned
/// (the C++ logs "Load key failed: ..." at warning).
pub fn load_pkcs11_keys_with_label(
    session: &Arc<Pkcs11Session>,
    label: &str,
    out: &CompoundProver,
) -> Result<Vec<String>, Error> {
    let keys = session
        .session
        .lock()
        .unwrap()
        .find_objects(&[
            Attribute::Class(ObjectClass::PRIVATE_KEY),
            Attribute::KeyType(CkKeyType::EC),
            Attribute::Label(label.as_bytes().to_vec()),
        ])
        .map_err(ck)?;
    let mut warnings = Vec::new();
    for key in keys {
        let guard = session.session.lock().unwrap();
        // The key itself says which service verifies it.
        let result = get_public_key(&guard, key).and_then(|public| {
            let service = psibase::verifier_for(&public).ok_or(Error::UnsupportedPublicKey)?;
            PKCS11Prover::with_guard(session, &guard, service, key)
        });
        drop(guard);
        match result {
            Ok(prover) => out.add(Arc::new(prover)),
            Err(e) => warnings.push(format!("Load key failed: {e}")),
        }
    }
    Ok(warnings)
}

/// [`load_pkcs11_keys_with_label`] with the node's label
pub fn load_pkcs11_keys(
    session: &Arc<Pkcs11Session>,
    out: &CompoundProver,
) -> Result<Vec<String>, Error> {
    load_pkcs11_keys_with_label(session, KEY_LABEL, out)
}

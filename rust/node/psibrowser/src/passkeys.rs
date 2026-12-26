//! The passkeys this program keeps, and the authenticator that uses them.
//!
//! The operating system's web view refuses WebAuthn to a program the
//! site's domain has not vouched for (and no domain can vouch for every
//! network, or for `localhost`). So this program is the authenticator: a
//! page's `navigator.credentials.create` and `.get` come here (`shell.rs`
//! has the bridge), and what they get back is what a platform
//! authenticator would give: a credential id, an ES256 key and signature
//! over real authenticator data, the PRF secret (hmac-secret, as WebAuthn
//! derives it) and the large blob.
//!
//! What is checked here and not taken from the page: the origin (the
//! bridge gives the frame's own), and that the relying party id is the
//! origin's host or a parent of it inside the network. The user is asked
//! for every creation and every use ([`Asker`]); nothing is released
//! without a yes.
//!
//! Where they are kept is a [`Store`]: the user's login keychain on macOS,
//! one item per relying party. A passkey is the user's and exportable to
//! whoever can read that item; a key that never leaves hardware (the
//! Secure Enclave, a security key) is another store behind the same
//! interface, not built.

use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use hmac::{Hmac, Mac};
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

/// A WebAuthn failure as a page sees it: a `DOMException`'s name and message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub name: &'static str,
    pub message: String,
}

fn refuse(name: &'static str, message: impl Into<String>) -> Refusal {
    Refusal {
        name,
        message: message.into(),
    }
}

/// What a page is told when the user says no, or there is nothing to use:
/// WebAuthn does not let a page tell these apart.
fn not_allowed() -> Refusal {
    refuse(
        "NotAllowedError",
        "The request is not allowed by the user agent or the platform in the current context, possibly because the user denied permission.",
    )
}

mod hex_bytes {
    use serde::{Deserialize, Deserializer, Serializer};
    use std::fmt::Write;
    use zeroize::Zeroizing;
    pub fn serialize<S: Serializer>(bytes: &[u8], s: S) -> Result<S::Ok, S::Error> {
        let mut text = Zeroizing::new(String::with_capacity(bytes.len() * 2));
        for byte in bytes {
            write!(&mut *text, "{byte:02x}").expect("writing to a String");
        }
        s.serialize_str(&text)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        let text = Zeroizing::new(String::deserialize(d)?);
        if text.len() % 2 != 0 || !text.is_ascii() {
            return Err(serde::de::Error::custom("not hex"));
        }
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).map_err(serde::de::Error::custom))
            .collect()
    }
}

/// One passkey. (No `Debug`: it holds the key.)
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Credential {
    #[serde(with = "hex_bytes")]
    pub id: Vec<u8>,
    #[serde(with = "hex_bytes")]
    pub user_id: Vec<u8>,
    pub user_name: String,
    pub display_name: String,
    /// The P-256 private key (the scalar, 32 bytes)
    #[serde(with = "hex_bytes")]
    key: Vec<u8>,
    /// What the PRF secret is derived from (CTAP `CredRandom`)
    #[serde(with = "hex_bytes")]
    cred_random: Vec<u8>,
    #[serde(with = "hex_bytes", default)]
    large_blob: Vec<u8>,
}

impl Drop for Credential {
    fn drop(&mut self) {
        use zeroize::Zeroize;
        self.key.zeroize();
        self.cred_random.zeroize();
        self.large_blob.zeroize();
    }
}

#[cfg(feature = "pside")]
impl Credential {
    pub(crate) fn owner_answer(&self) -> zeroize::Zeroizing<[u8; 32]> {
        zeroize::Zeroizing::new(prf(self, b"psibase/prf/application-key/v1"))
    }
}

/// Where passkeys are kept, by relying party id.
pub trait Store: Send + Sync {
    fn load(&self, rp_id: &str) -> Result<Vec<Credential>, String>;
    fn save(&self, rp_id: &str, credentials: &[Credential]) -> Result<(), String>;
}

/// How the user is asked. Called on a thread that may wait.
pub trait Asker: Send + Sync {
    /// The user's yes to `reason` (a phrase that completes "… is trying to").
    fn confirm(&self, reason: &str) -> bool;
    /// Which of `names`; `None`: none.
    fn choose(&self, prompt: &str, names: &[String]) -> Option<usize>;
}

/// The page a request came from, as the bridge knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    /// `http://supervisor.psibase.localhost:8080`
    pub origin: String,
    /// `supervisor.psibase.localhost`
    pub host: String,
    /// The network's own name (`psibase.localhost`): the highest relying
    /// party id a page of it may name.
    pub network: String,
}

fn is_or_is_under(name: &str, parent: &str) -> bool {
    name == parent
        || name
            .strip_suffix(parent)
            .is_some_and(|rest| rest.ends_with('.') && rest.len() > 1)
}

impl Origin {
    /// The relying party id of a request: the one it names, if this origin
    /// may (its own host, or a parent of it that is the network's name or
    /// under it); its own host if it names none.
    pub fn rp_id(&self, named: Option<&str>) -> Result<String, Refusal> {
        let Some(named) = named else {
            return Ok(self.host.clone());
        };
        let named = named.to_ascii_lowercase();
        if is_or_is_under(&self.host, &named) && is_or_is_under(&named, &self.network) {
            Ok(named)
        } else {
            Err(refuse("SecurityError", "The relying party ID is not a registrable domain suffix of, nor equal to the current domain."))
        }
    }
}

/// This authenticator's id in attested credential data.
const AAGUID: [u8; 16] = *b"psibrowser\0\0\0\0\0\0";

const FLAG_USER_PRESENT: u8 = 0x01;
const FLAG_USER_VERIFIED: u8 = 0x04;
const FLAG_ATTESTED_DATA: u8 = 0x40;

/// `SubjectPublicKeyInfo` of a P-256 key, up to the point.
const SPKI_PREFIX: [u8; 26] = [
    0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a,
    0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
];

fn b64(bytes: &[u8]) -> String {
    B64.encode(bytes)
}

fn bytes_at(value: &Value, path: &[&str]) -> Result<Option<Vec<u8>>, Refusal> {
    let mut at = value;
    for name in path {
        match at.get(name) {
            Some(next) if !next.is_null() => at = next,
            _ => return Ok(None),
        }
    }
    let text = at
        .as_str()
        .ok_or_else(|| refuse("TypeError", format!("{} is not bytes", path.join("."))))?;
    B64.decode(text)
        .map(Some)
        .map_err(|_| refuse("TypeError", format!("{} is not bytes", path.join("."))))
}

fn text_at<'a>(value: &'a Value, path: &[&str]) -> Option<&'a str> {
    let mut at = value;
    for name in path {
        at = at.get(name)?;
    }
    at.as_str()
}

fn signing_key(credential: &Credential) -> Result<SigningKey, Refusal> {
    SigningKey::from_slice(&credential.key)
        .map_err(|_| refuse("UnknownError", "a stored passkey is damaged"))
}

/// The key's point, uncompressed: `04 ‖ x ‖ y`.
fn public_point(key: &SigningKey) -> Vec<u8> {
    key.verifying_key()
        .to_encoded_point(false)
        .as_bytes()
        .to_vec()
}

/// The PRF secret of WebAuthn's `prf` extension for `input`, as a CTAP
/// authenticator with hmac-secret gives it.
fn prf(credential: &Credential, input: &[u8]) -> [u8; 32] {
    let mut salt = Sha256::new();
    salt.update(b"WebAuthn PRF\0");
    salt.update(input);
    let mut mac = Hmac::<Sha256>::new_from_slice(&credential.cred_random).expect("any key length");
    mac.update(&salt.finalize());
    mac.finalize().into_bytes().into()
}

fn client_data(kind: &str, challenge: &[u8], origin: &Origin) -> Vec<u8> {
    // The serialization WebAuthn specifies (field order and all), so that a
    // verifier that compares bytes is satisfied too.
    format!(
        "{{\"type\":{},\"challenge\":{},\"origin\":{},\"crossOrigin\":false}}",
        Value::from(kind),
        Value::from(b64(challenge)),
        Value::from(origin.origin.as_str())
    )
    .into_bytes()
}

fn authenticator_data(rp_id: &str, flags: u8, attested: Option<(&[u8], &[u8])>) -> Vec<u8> {
    let mut data = Sha256::digest(rp_id.as_bytes()).to_vec();
    data.push(
        flags
            | if attested.is_some() {
                FLAG_ATTESTED_DATA
            } else {
                0
            },
    );
    // The signature counter: 0, always (a passkey that may be copied has none).
    data.extend_from_slice(&[0; 4]);
    if let Some((id, point)) = attested {
        data.extend_from_slice(&AAGUID);
        data.extend_from_slice(&(id.len() as u16).to_be_bytes());
        data.extend_from_slice(id);
        // The COSE key: {1: 2 (EC2), 3: -7 (ES256), -1: 1 (P-256), -2: x, -3: y}
        data.extend_from_slice(&[0xa5, 0x01, 0x02, 0x03, 0x26, 0x20, 0x01, 0x21, 0x58, 0x20]);
        data.extend_from_slice(&point[1..33]);
        data.extend_from_slice(&[0x22, 0x58, 0x20]);
        data.extend_from_slice(&point[33..65]);
    }
    data
}

/// `{"fmt": "none", "attStmt": {}, "authData": <bytes>}` in CBOR.
fn attestation_object(authenticator_data: &[u8]) -> Vec<u8> {
    let mut object = vec![0xa3, 0x63];
    object.extend_from_slice(b"fmt");
    object.push(0x64);
    object.extend_from_slice(b"none");
    object.push(0x67);
    object.extend_from_slice(b"attStmt");
    object.push(0xa0);
    object.push(0x68);
    object.extend_from_slice(b"authData");
    object.push(0x59);
    object.extend_from_slice(&(authenticator_data.len() as u16).to_be_bytes());
    object.extend_from_slice(authenticator_data);
    object
}

fn random(n: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; n];
    OsRng.fill_bytes(&mut bytes);
    bytes
}

/// The extension results both ceremonies give.
fn extension_results(credential: &Credential, public_key: &Value) -> Result<Value, Refusal> {
    let mut results = serde_json::Map::new();
    if public_key
        .get("extensions")
        .and_then(|e| e.get("prf"))
        .is_some_and(|p| !p.is_null())
    {
        let mut prf_out = json!({ "enabled": true });
        // One answer for each input asked, in the one ceremony: `second`
        // only where a second input was asked with the first.
        if let Some(input) = bytes_at(public_key, &["extensions", "prf", "eval", "first"])? {
            let mut answers = json!({ "first": b64(&prf(credential, &input)) });
            if let Some(input) = bytes_at(public_key, &["extensions", "prf", "eval", "second"])? {
                answers["second"] = json!(b64(&prf(credential, &input)));
            }
            prf_out["results"] = answers;
        }
        results.insert("prf".to_string(), prf_out);
    }
    Ok(Value::Object(results))
}

/// The authenticator: a store and a way to ask the user.
pub struct Authenticator {
    pub store: Box<dyn Store>,
    pub asker: Box<dyn Asker>,
}

impl Authenticator {
    /// One request of the bridge: `op` and its arguments (bytes are
    /// base64url text). The answer is what the bridge's script turns into
    /// the page's result.
    pub fn handle(&self, origin: &Origin, op: &str, payload: &Value) -> Result<Value, Refusal> {
        match op {
            "create" => self.create(origin, payload),
            "get" => self.get(origin, payload),
            "forget" => self.forget(origin, payload),
            "relabel" => self.relabel(origin, payload),
            _ => Err(refuse("NotSupportedError", format!("no operation {op}"))),
        }
    }

    fn load(&self, rp_id: &str) -> Result<Vec<Credential>, Refusal> {
        self.store.load(rp_id).map_err(|e| {
            refuse(
                "UnknownError",
                format!("the passkeys could not be read: {e}"),
            )
        })
    }

    fn save(&self, rp_id: &str, credentials: &[Credential]) -> Result<(), Refusal> {
        self.store.save(rp_id, credentials).map_err(|e| {
            refuse(
                "UnknownError",
                format!("the passkey could not be kept: {e}"),
            )
        })
    }

    /// `navigator.credentials.create({publicKey})`
    fn create(&self, origin: &Origin, public_key: &Value) -> Result<Value, Refusal> {
        let rp_id = origin.rp_id(text_at(public_key, &["rp", "id"]))?;
        let challenge = bytes_at(public_key, &["challenge"])?
            .ok_or_else(|| refuse("TypeError", "challenge is required"))?;
        let user_id = bytes_at(public_key, &["user", "id"])?
            .ok_or_else(|| refuse("TypeError", "user.id is required"))?;
        if user_id.is_empty() || user_id.len() > 64 {
            return Err(refuse("TypeError", "user.id is 1 to 64 bytes"));
        }
        let user_name = text_at(public_key, &["user", "name"])
            .unwrap_or("")
            .to_string();
        let display_name = text_at(public_key, &["user", "displayName"])
            .unwrap_or("")
            .to_string();
        let es256 = public_key
            .get("pubKeyCredParams")
            .and_then(Value::as_array)
            .is_some_and(|params| {
                params
                    .iter()
                    .any(|p| p.get("alg").and_then(Value::as_i64) == Some(-7))
            });
        if !es256 {
            return Err(refuse(
                "NotSupportedError",
                "This authenticator makes ES256 keys only.",
            ));
        }
        if !self.asker.confirm(&format!(
            "create a passkey for \u{201c}{user_name}\u{201d} on {rp_id}"
        )) {
            return Err(not_allowed());
        }
        let key = SigningKey::random(&mut OsRng);
        let credential = Credential {
            id: random(32),
            user_id,
            user_name,
            display_name,
            key: key.to_bytes().to_vec(),
            cred_random: random(32),
            large_blob: Vec::new(),
        };
        // One passkey per user id: a new one for the same user replaces it.
        let mut all = self.load(&rp_id)?;
        all.retain(|c| c.user_id != credential.user_id);
        all.push(credential.clone());
        self.save(&rp_id, &all)?;

        let point = public_point(&key);
        let data = authenticator_data(
            &rp_id,
            FLAG_USER_PRESENT | FLAG_USER_VERIFIED,
            Some((&credential.id, &point)),
        );
        let mut results = extension_results(&credential, public_key)?;
        if public_key
            .get("extensions")
            .and_then(|e| e.get("largeBlob"))
            .is_some_and(|b| !b.is_null())
        {
            results["largeBlob"] = json!({ "supported": true });
        }
        let mut spki = SPKI_PREFIX.to_vec();
        spki.extend_from_slice(&point);
        Ok(json!({
            "id": b64(&credential.id),
            "clientDataJSON": b64(&client_data("webauthn.create", &challenge, origin)),
            "authenticatorData": b64(&data),
            "attestationObject": b64(&attestation_object(&data)),
            "publicKey": b64(&spki),
            "extensions": results,
        }))
    }

    /// `navigator.credentials.get({publicKey})`
    fn get(&self, origin: &Origin, public_key: &Value) -> Result<Value, Refusal> {
        let rp_id = origin.rp_id(text_at(public_key, &["rpId"]))?;
        let challenge = bytes_at(public_key, &["challenge"])?
            .ok_or_else(|| refuse("TypeError", "challenge is required"))?;
        let mut all = self.load(&rp_id)?;
        let allowed: Vec<Vec<u8>> =
            match public_key.get("allowCredentials").and_then(Value::as_array) {
                Some(list) => list
                    .iter()
                    .map(|entry| bytes_at(entry, &["id"]).map(Option::unwrap_or_default))
                    .collect::<Result<_, _>>()?,
                None => Vec::new(),
            };
        let candidates: Vec<usize> = (0..all.len())
            .filter(|&i| allowed.is_empty() || allowed.contains(&all[i].id))
            .collect();
        let label = |c: &Credential| {
            if c.user_name.is_empty() {
                "a passkey".to_string()
            } else {
                c.user_name.clone()
            }
        };
        let index = match candidates.as_slice() {
            // Nothing to use: as when the user says no, and with no question.
            [] => return Err(not_allowed()),
            [one] => {
                if !self.asker.confirm(&format!(
                    "use the passkey of \u{201c}{}\u{201d} on {rp_id}",
                    label(&all[*one])
                )) {
                    return Err(not_allowed());
                }
                *one
            }
            several => {
                let names: Vec<String> = several.iter().map(|&i| label(&all[i])).collect();
                let Some(chosen) = self
                    .asker
                    .choose(&format!("Which passkey for {rp_id}?"), &names)
                else {
                    return Err(not_allowed());
                };
                let index = *several.get(chosen).ok_or_else(not_allowed)?;
                if !self.asker.confirm(&format!(
                    "use the passkey of \u{201c}{}\u{201d} on {rp_id}",
                    label(&all[index])
                )) {
                    return Err(not_allowed());
                }
                index
            }
        };
        let mut results = extension_results(&all[index], public_key)?;
        if let Some(blob) = public_key
            .get("extensions")
            .and_then(|e| e.get("largeBlob"))
            .filter(|b| !b.is_null())
        {
            if let Some(write) = bytes_at(blob, &["write"])? {
                // Written only to a passkey the page named, as WebAuthn says.
                let written = allowed.len() == 1;
                if written {
                    all[index].large_blob = write;
                    self.save(&rp_id, &all)?;
                }
                results["largeBlob"] = json!({ "written": written });
            } else if blob.get("read").and_then(Value::as_bool) == Some(true) {
                results["largeBlob"] = if all[index].large_blob.is_empty() {
                    json!({})
                } else {
                    json!({ "blob": b64(&all[index].large_blob) })
                };
            }
        }
        let credential = &all[index];
        let client = client_data("webauthn.get", &challenge, origin);
        let data = authenticator_data(&rp_id, FLAG_USER_PRESENT | FLAG_USER_VERIFIED, None);
        let mut signed = data.clone();
        signed.extend_from_slice(&Sha256::digest(&client));
        let signature: Signature = signing_key(credential)?.sign(&signed);
        Ok(json!({
            "id": b64(&credential.id),
            "clientDataJSON": b64(&client),
            "authenticatorData": b64(&data),
            "signature": b64(signature.to_der().as_bytes()),
            "userHandle": b64(&credential.user_id),
            "extensions": results,
        }))
    }

    /// `PublicKeyCredential.signalUnknownCredential({rpId, credentialId})`:
    /// the site says this passkey is of no further use.
    fn forget(&self, origin: &Origin, payload: &Value) -> Result<Value, Refusal> {
        let rp_id = origin.rp_id(text_at(payload, &["rpId"]))?;
        let id = bytes_at(payload, &["credentialId"])?.unwrap_or_default();
        let mut all = self.load(&rp_id)?;
        let before = all.len();
        all.retain(|c| c.id != id);
        if all.len() != before {
            self.save(&rp_id, &all)?;
        }
        Ok(Value::Null)
    }

    /// `PublicKeyCredential.signalCurrentUserDetails({rpId, userId, name, displayName})`
    fn relabel(&self, origin: &Origin, payload: &Value) -> Result<Value, Refusal> {
        let rp_id = origin.rp_id(text_at(payload, &["rpId"]))?;
        let user_id = bytes_at(payload, &["userId"])?.unwrap_or_default();
        let mut all = self.load(&rp_id)?;
        let mut changed = false;
        for credential in all.iter_mut().filter(|c| c.user_id == user_id) {
            if let Some(name) = text_at(payload, &["name"]) {
                changed |= credential.user_name != name;
                credential.user_name = name.to_string();
            }
            if let Some(name) = text_at(payload, &["displayName"]) {
                changed |= credential.display_name != name;
                credential.display_name = name.to_string();
            }
        }
        if changed {
            self.save(&rp_id, &all)?;
        }
        Ok(Value::Null)
    }
}

#[cfg(target_os = "macos")]
pub mod macos {
    //! The login keychain as the store, and the system's own
    //! authentication (Touch ID, or the account's password) as the question.

    use super::{Asker, Credential, Store};

    /// The keychain items' service; the account is the relying party id.
    const SERVICE: &str = "psibrowser passkeys";

    /// `errSecItemNotFound`
    const NOT_FOUND: i32 = -25300;

    pub struct Keychain;

    impl Store for Keychain {
        fn load(&self, rp_id: &str) -> Result<Vec<Credential>, String> {
            match security_framework::passwords::get_generic_password(SERVICE, rp_id) {
                Ok(bytes) => serde_json::from_slice(&zeroize::Zeroizing::new(bytes))
                    .map_err(|e| format!("the keychain item for {rp_id}: {e}")),
                Err(e) if e.code() == NOT_FOUND => Ok(Vec::new()),
                Err(e) => Err(e.to_string()),
            }
        }

        fn save(&self, rp_id: &str, credentials: &[Credential]) -> Result<(), String> {
            let bytes = zeroize::Zeroizing::new(
                serde_json::to_vec(credentials).map_err(|e| e.to_string())?,
            );
            security_framework::passwords::set_generic_password(SERVICE, rp_id, &bytes)
                .map_err(|e| e.to_string())
        }
    }

    /// Removes every passkey kept for a relying party (the keychain test's cleanup).
    #[cfg(test)]
    pub fn forget_relying_party(rp_id: &str) -> Result<(), String> {
        match security_framework::passwords::delete_generic_password(SERVICE, rp_id) {
            Ok(()) => Ok(()),
            Err(e) if e.code() == NOT_FOUND => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }

    /// Asks with the system's authentication dialog; where the machine has
    /// none to offer (no Touch ID and no password), with a plain dialog.
    pub struct System;

    fn dialog(script: &str) -> Option<String> {
        let output = std::process::Command::new("/usr/bin/osascript")
            .arg("-e")
            .arg(script)
            .output()
            .ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    fn quoted(text: &str) -> String {
        format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
    }

    impl System {
        pub fn authenticate(&self, reason: &str, allow_dialog: bool) -> bool {
            use objc2_foundation::NSString;
            use objc2_local_authentication::{LAContext, LAPolicy};
            let policy = LAPolicy::DeviceOwnerAuthentication;
            // SAFETY: LocalAuthentication calls with valid arguments; the
            // reply block is called once, on a queue of the framework's.
            unsafe {
                let context = LAContext::new();
                if context.canEvaluatePolicy_error(policy).is_err() {
                    if !allow_dialog {
                        return false;
                    }
                    return dialog(&format!(
                        "display dialog {} with title \"psibrowser\" buttons {{\"Cancel\", \"Allow\"}} default button \"Cancel\" with icon caution",
                        quoted(&format!("psibrowser is trying to {reason}."))
                    ))
                    .is_some_and(|answer| answer.contains("Allow"));
                }
                let (tx, rx) = std::sync::mpsc::channel();
                let reply = block2::RcBlock::new(
                    move |ok: objc2::runtime::Bool, _error: *mut objc2_foundation::NSError| {
                        let _ = tx.send(ok.as_bool());
                    },
                );
                context.evaluatePolicy_localizedReason_reply(
                    policy,
                    &NSString::from_str(reason),
                    &reply,
                );
                rx.recv().unwrap_or(false)
            }
        }
    }

    impl Asker for System {
        fn confirm(&self, reason: &str) -> bool {
            self.authenticate(reason, true)
        }
        fn choose(&self, prompt: &str, names: &[String]) -> Option<usize> {
            let list = names
                .iter()
                .map(|n| quoted(n))
                .collect::<Vec<_>>()
                .join(", ");
            let answer = dialog(&format!(
                "choose from list {{{list}}} with title \"psibrowser\" with prompt {}",
                quoted(prompt)
            ))?;
            names.iter().position(|n| *n == answer)
        }
    }
}

/// A store that forgets when the program ends.
#[derive(Default)]
pub struct Memory(std::sync::Mutex<std::collections::BTreeMap<String, Vec<Credential>>>);

impl Store for Memory {
    fn load(&self, rp_id: &str) -> Result<Vec<Credential>, String> {
        Ok(self
            .0
            .lock()
            .map_err(|e| e.to_string())?
            .get(rp_id)
            .cloned()
            .unwrap_or_default())
    }
    fn save(&self, rp_id: &str, credentials: &[Credential]) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|e| e.to_string())?
            .insert(rp_id.to_string(), credentials.to_vec());
        Ok(())
    }
}

/// Says yes to everything and takes the first of any choice.
pub struct Unattended;

impl Asker for Unattended {
    fn confirm(&self, _: &str) -> bool {
        true
    }
    fn choose(&self, _: &str, names: &[String]) -> Option<usize> {
        (!names.is_empty()).then_some(0)
    }
}

/// For driving the program with nobody at it: passkeys that are made and
/// used without a question and forgotten when the program ends. It reaches
/// no passkey the user has: the keychain is not opened.
pub fn unattended() -> Authenticator {
    Authenticator {
        store: Box::<Memory>::default(),
        asker: Box::new(Unattended),
    }
}

/// The authenticator of this platform, if it has one.
pub fn platform() -> Option<Authenticator> {
    #[cfg(target_os = "macos")]
    {
        Some(Authenticator {
            store: Box::new(macos::Keychain),
            asker: Box::new(macos::System),
        })
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::signature::Verifier;
    use p256::ecdsa::VerifyingKey;

    /// Says what it was made to say, and picks the passkey it was told to.
    struct Says(bool, Option<usize>);

    impl Asker for Says {
        fn confirm(&self, _: &str) -> bool {
            self.0
        }
        fn choose(&self, _: &str, _: &[String]) -> Option<usize> {
            self.1
        }
    }

    fn authenticator(yes: bool, pick: Option<usize>) -> Authenticator {
        Authenticator {
            store: Box::<Memory>::default(),
            asker: Box::new(Says(yes, pick)),
        }
    }

    fn origin() -> Origin {
        Origin {
            origin: "http://supervisor.psibase.localhost:8080".to_string(),
            host: "supervisor.psibase.localhost".to_string(),
            network: "psibase.localhost".to_string(),
        }
    }

    // The one input the vault's page asks of a passkey
    // (packages/user/Vault/ui/src/passkey/account-keys.ts `prfInput`), and
    // a second one: a device answers each input it is asked, and the
    // vault's page reads the first answer only.
    const PRF_INPUT: &[u8] = b"psibase/prf/application-key/v1";
    const PRF_INPUT_2: &[u8] = b"psibase/prf/application-key/v1/2";

    fn creation(user: &str) -> Value {
        json!({
            "rp": { "name": "psibase.localhost" },
            "user": { "id": b64(user.as_bytes()), "name": user, "displayName": user },
            "challenge": b64(&[7; 32]),
            "pubKeyCredParams": [{ "type": "public-key", "alg": -7 }, { "type": "public-key", "alg": -257 }],
            "extensions": { "prf": { "eval": { "first": b64(PRF_INPUT), "second": b64(PRF_INPUT_2) } }, "largeBlob": { "support": "preferred" } },
        })
    }

    fn request(allow: &[&str], blob: Value) -> Value {
        json!({
            "challenge": b64(&[9; 32]),
            "allowCredentials": allow.iter().map(|id| json!({ "type": "public-key", "id": id })).collect::<Vec<_>>(),
            "extensions": { "prf": { "eval": { "first": b64(PRF_INPUT), "second": b64(PRF_INPUT_2) } }, "largeBlob": blob },
        })
    }

    fn un64(value: &Value) -> Vec<u8> {
        B64.decode(value.as_str().expect("text"))
            .expect("base64url")
    }

    #[test]
    fn a_passkey_is_made_and_used_and_both_give_the_same_secret() {
        let a = authenticator(true, None);
        let made = a
            .handle(&origin(), "create", &creation("alice@00"))
            .unwrap();
        let id = made["id"].as_str().unwrap().to_string();
        assert_eq!(un64(&made["id"]).len(), 32);
        assert_eq!(made["extensions"]["prf"]["enabled"], true);
        assert_eq!(made["extensions"]["largeBlob"]["supported"], true);
        let secret = un64(&made["extensions"]["prf"]["results"]["first"]);
        assert_eq!(secret.len(), 32);
        // BOTH inputs are answered in the one ceremony, each with its own
        // 32 bytes.
        let second = un64(&made["extensions"]["prf"]["results"]["second"]);
        assert_eq!(second.len(), 32);
        assert_ne!(second, secret);

        // The attested data: the relying party is the page's host, the user
        // was present and verified, the key is the one `publicKey` gives.
        let data = un64(&made["authenticatorData"]);
        assert_eq!(
            &data[..32],
            Sha256::digest(b"supervisor.psibase.localhost").as_slice()
        );
        assert_eq!(
            data[32],
            FLAG_USER_PRESENT | FLAG_USER_VERIFIED | FLAG_ATTESTED_DATA
        );
        assert_eq!(&data[55..87], un64(&made["id"]).as_slice());
        let spki = un64(&made["publicKey"]);
        assert_eq!(&spki[..26], &SPKI_PREFIX);
        assert_eq!(&data[97..129], &spki[27..59], "x");
        assert_eq!(&data[132..164], &spki[59..91], "y");
        assert!(un64(&made["attestationObject"]).ends_with(&data));
        let client: Value = serde_json::from_slice(&un64(&made["clientDataJSON"])).unwrap();
        assert_eq!(client["type"], "webauthn.create");
        assert_eq!(client["origin"], "http://supervisor.psibase.localhost:8080");
        assert_eq!(un64(&client["challenge"]), vec![7; 32]);

        // Used: the signature verifies under that key, the secret is the same.
        let used = a
            .handle(&origin(), "get", &request(&[&id], json!({ "read": true })))
            .unwrap();
        assert_eq!(used["id"], id);
        assert_eq!(un64(&used["userHandle"]), b"alice@00");
        assert_eq!(un64(&used["extensions"]["prf"]["results"]["first"]), secret);
        assert_eq!(
            un64(&used["extensions"]["prf"]["results"]["second"]),
            second
        );
        // (One input asked: one answer, and no `second`.)
        let mut one = request(&[&id], json!({ "read": true }));
        one["extensions"]["prf"]["eval"] = json!({ "first": b64(PRF_INPUT) });
        let alone = a.handle(&origin(), "get", &one).unwrap();
        assert_eq!(
            un64(&alone["extensions"]["prf"]["results"]["first"]),
            secret
        );
        assert!(alone["extensions"]["prf"]["results"]
            .get("second")
            .is_none());
        let key = VerifyingKey::from_sec1_bytes(&spki[26..]).unwrap();
        let mut signed = un64(&used["authenticatorData"]);
        assert_eq!(signed[32], FLAG_USER_PRESENT | FLAG_USER_VERIFIED);
        signed.extend_from_slice(&Sha256::digest(un64(&used["clientDataJSON"])));
        let signature = Signature::from_der(&un64(&used["signature"])).unwrap();
        key.verify(&signed, &signature)
            .expect("the assertion verifies");

        // Found without being named, too (one passkey: no choice to make).
        let found = a
            .handle(&origin(), "get", &request(&[], json!({ "read": true })))
            .unwrap();
        assert_eq!(found["id"], id);
    }

    #[test]
    fn the_secret_is_what_hmac_secret_gives() {
        // Computed apart from this code: HMAC-SHA256(key = 32 bytes of 01,
        // SHA-256("WebAuthn PRF" ‖ 00 ‖ input)).
        let credential = Credential {
            id: vec![],
            user_id: vec![],
            user_name: String::new(),
            display_name: String::new(),
            key: vec![],
            cred_random: vec![1; 32],
            large_blob: vec![],
        };
        let hex: String = prf(&credential, PRF_INPUT)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            hex,
            "8f155db3f16861698015711f509a481e916f7b98b483379d0ae6b574c1787daf"
        );
    }

    #[test]
    fn nothing_without_the_users_yes() {
        let no = authenticator(false, None);
        assert_eq!(
            no.handle(&origin(), "create", &creation("alice@00"))
                .unwrap_err()
                .name,
            "NotAllowedError"
        );
        assert!(
            no.store
                .load("supervisor.psibase.localhost")
                .unwrap()
                .is_empty(),
            "nothing was kept"
        );

        // A passkey exists; its use is refused the same way.
        let store = Memory::default();
        let yes = Authenticator {
            store: Box::new(store),
            asker: Box::new(Says(true, None)),
        };
        yes.handle(&origin(), "create", &creation("alice@00"))
            .unwrap();
        let refusing = Authenticator {
            store: yes.store,
            asker: Box::new(Says(false, None)),
        };
        assert_eq!(
            refusing
                .handle(&origin(), "get", &request(&[], Value::Null))
                .unwrap_err()
                .name,
            "NotAllowedError"
        );
    }

    #[test]
    fn no_passkey_is_the_same_answer_as_no() {
        let a = authenticator(true, None);
        assert_eq!(
            a.handle(&origin(), "get", &request(&[], Value::Null))
                .unwrap_err(),
            not_allowed()
        );
        a.handle(&origin(), "create", &creation("alice@00"))
            .unwrap();
        let other = b64(&[1; 32]);
        assert_eq!(
            a.handle(&origin(), "get", &request(&[&other], Value::Null))
                .unwrap_err(),
            not_allowed()
        );
    }

    #[test]
    fn one_passkey_per_user_and_a_choice_between_users() {
        let a = authenticator(true, Some(1));
        let first = a
            .handle(&origin(), "create", &creation("alice@00"))
            .unwrap();
        let again = a
            .handle(&origin(), "create", &creation("alice@00"))
            .unwrap();
        assert_ne!(first["id"], again["id"]);
        assert_eq!(
            a.store.load("supervisor.psibase.localhost").unwrap().len(),
            1,
            "replaced"
        );
        let bob = a.handle(&origin(), "create", &creation("bob@00")).unwrap();
        let used = a
            .handle(&origin(), "get", &request(&[], Value::Null))
            .unwrap();
        assert_eq!(used["id"], bob["id"], "the one that was chosen");
        // No choice made: no.
        let undecided = Authenticator {
            store: a.store,
            asker: Box::new(Says(true, None)),
        };
        assert_eq!(
            undecided
                .handle(&origin(), "get", &request(&[], Value::Null))
                .unwrap_err(),
            not_allowed()
        );
    }

    #[test]
    fn the_large_blob_is_written_to_a_named_passkey_and_read_back() {
        let a = authenticator(true, None);
        let made = a
            .handle(&origin(), "create", &creation("alice@00"))
            .unwrap();
        let id = made["id"].as_str().unwrap().to_string();
        let empty = a
            .handle(&origin(), "get", &request(&[&id], json!({ "read": true })))
            .unwrap();
        assert!(empty["extensions"]["largeBlob"].get("blob").is_none());
        let unnamed = a
            .handle(
                &origin(),
                "get",
                &request(&[], json!({ "write": b64(b"notes") })),
            )
            .unwrap();
        assert_eq!(unnamed["extensions"]["largeBlob"]["written"], false);
        let wrote = a
            .handle(
                &origin(),
                "get",
                &request(&[&id], json!({ "write": b64(b"notes") })),
            )
            .unwrap();
        assert_eq!(wrote["extensions"]["largeBlob"]["written"], true);
        let read = a
            .handle(&origin(), "get", &request(&[&id], json!({ "read": true })))
            .unwrap();
        assert_eq!(un64(&read["extensions"]["largeBlob"]["blob"]), b"notes");
    }

    #[test]
    fn a_relying_party_is_the_pages_host_or_a_parent_inside_the_network() {
        let o = origin();
        assert_eq!(o.rp_id(None).unwrap(), "supervisor.psibase.localhost");
        assert_eq!(
            o.rp_id(Some("supervisor.psibase.localhost")).unwrap(),
            "supervisor.psibase.localhost"
        );
        assert_eq!(
            o.rp_id(Some("psibase.localhost")).unwrap(),
            "psibase.localhost"
        );
        for other in [
            "localhost",
            "tokens.psibase.localhost",
            "example.com",
            "base.localhost",
            "",
            ".",
        ] {
            assert_eq!(
                o.rp_id(Some(other)).unwrap_err().name,
                "SecurityError",
                "{other}"
            );
        }
        // Passkeys of one relying party are not another's.
        let a = authenticator(true, None);
        a.handle(&o, "create", &creation("alice@00")).unwrap();
        let tokens = Origin {
            origin: "http://tokens.psibase.localhost:8080".to_string(),
            host: "tokens.psibase.localhost".to_string(),
            network: "psibase.localhost".to_string(),
        };
        assert_eq!(
            a.handle(&tokens, "get", &request(&[], Value::Null))
                .unwrap_err(),
            not_allowed()
        );
    }

    #[test]
    fn a_passkey_the_site_disowns_is_forgotten_and_one_it_renames_is_renamed() {
        let a = authenticator(true, None);
        let made = a
            .handle(&origin(), "create", &creation("alice@00"))
            .unwrap();
        let rp = "supervisor.psibase.localhost";
        a.handle(&origin(), "relabel", &json!({ "rpId": rp, "userId": b64(b"alice@00"), "name": "alice", "displayName": "Alice" }))
            .unwrap();
        assert_eq!(a.store.load(rp).unwrap()[0].user_name, "alice");
        a.handle(
            &origin(),
            "forget",
            &json!({ "rpId": rp, "credentialId": made["id"] }),
        )
        .unwrap();
        assert!(a.store.load(rp).unwrap().is_empty());
        assert_eq!(
            a.handle(
                &origin(),
                "forget",
                &json!({ "rpId": "example.com", "credentialId": made["id"] })
            )
            .unwrap_err()
            .name,
            "SecurityError"
        );
    }

    #[test]
    fn a_stored_passkey_reads_back() {
        let a = authenticator(true, None);
        a.handle(&origin(), "create", &creation("alice@00"))
            .unwrap();
        let all = a.store.load("supervisor.psibase.localhost").unwrap();
        let text = serde_json::to_vec(&all).unwrap();
        assert!(serde_json::from_slice::<Vec<Credential>>(&text).unwrap() == all);
    }

    /// Writes to the login keychain of whoever runs it (and removes what
    /// it wrote), so it runs only when asked: `cargo test -- --ignored`.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore]
    fn the_keychain_keeps_passkeys() {
        let rp = format!("test-{}.psibrowser.invalid", std::process::id());
        let keychain = macos::Keychain;
        assert!(keychain.load(&rp).unwrap().is_empty());
        let a = Authenticator {
            store: Box::new(macos::Keychain),
            asker: Box::new(Says(true, None)),
        };
        let o = Origin {
            origin: format!("http://{rp}:1"),
            host: rp.clone(),
            network: rp.clone(),
        };
        let made = a.handle(&o, "create", &creation("alice@00")).unwrap();
        let used = a.handle(&o, "get", &request(&[], Value::Null)).unwrap();
        assert_eq!(made["id"], used["id"]);
        assert_eq!(
            made["extensions"]["prf"]["results"]["first"],
            used["extensions"]["prf"]["results"]["first"]
        );
        assert_eq!(keychain.load(&rp).unwrap().len(), 1);
        macos::forget_relying_party(&rp).unwrap();
        assert!(keychain.load(&rp).unwrap().is_empty());
    }
}

//! Only a hosted network's top-level Vault can use PsiDE's passkey adapter.
use crate::{
    passkeys::{self, Asker, Credential, Origin, Refusal, Store},
    Msg,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use rand_core::{OsRng, RngCore};
use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tao::event_loop::EventLoopProxy;
use wry::{WebView, WebViewBuilder};

const SHIM: &str = include_str!("webauthn.js");
const MAX_BODY: usize = 256 * 1024;

fn vault(authority: &str) -> Option<Origin> {
    let (root, port) = match authority.split_once(':') {
        None => (authority, String::new()),
        Some((root, s)) => {
            let port = s.parse::<u16>().ok()?;
            if port == 0 || port.to_string() != s {
                return None;
            }
            (
                root,
                if port == 443 {
                    String::new()
                } else {
                    format!(":{port}")
                },
            )
        }
    };
    if root.len() > 247
        || root.split('.').any(|s| {
            s.is_empty()
                || s.len() > 63
                || s.starts_with('-')
                || s.ends_with('-')
                || !s
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        })
    {
        return None;
    }
    let host = format!("vault.{root}");
    Some(Origin {
        origin: format!("https://{host}{port}"),
        host,
        network: root.into(),
    })
}

fn exact(url: &str, origin: &str) -> bool {
    url.strip_prefix(origin).is_some_and(|suffix| {
        (suffix.is_empty() || suffix.starts_with(['/', '?', '#']))
            && !suffix.contains('\\')
            && !suffix.bytes().any(|c| c.is_ascii_control())
    })
}

// Keep the actual RP used in the WebAuthn response unchanged. The existing
// Keychain service receives an account distinct from every bare RP and
// from every other canonical hosted origin, including non-default ports.
// Only the native client chooses the storage realm. WebAuthn input, even
// an explicit credential ID or RP ID, can never select an earlier one.
fn key_scope(origin: &str, realm: Option<&str>) -> String {
    match realm {
        None => origin.into(), // original pinned clients
        Some(nonce) => format!("{origin}/vault/{nonce}"),
    }
}
struct Scoped<S> {
    inner: S,
    origin: String,
}
impl<S> Scoped<S> {
    fn account(&self, rp: &str) -> String {
        format!("pside/hosted/v1/{}/rp/{rp}", self.origin)
    }
}
impl<S: Store> Store for Scoped<S> {
    fn load(&self, rp: &str) -> Result<Vec<Credential>, String> {
        self.inner.load(&self.account(rp))
    }
    fn save(&self, rp: &str, credentials: &[Credential]) -> Result<(), String> {
        self.inner.save(&self.account(rp), credentials)
    }
}

#[cfg(target_os = "macos")]
struct Confirm(String);
#[cfg(target_os = "macos")]
impl Asker for Confirm {
    fn confirm(&self, reason: &str) -> bool {
        passkeys::macos::System.confirm(&format!("{reason} ({})", self.0))
    }
    fn choose(&self, prompt: &str, names: &[String]) -> Option<usize> {
        passkeys::macos::System.choose(&format!("{prompt} ({})", self.0), names)
    }
}

struct Permit(Arc<AtomicBool>);
impl Drop for Permit {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}
struct Destination {
    vault: Origin,
    document: String,
    id: String,
    _permit: Permit,
}
pub struct Request {
    to: Destination,
    op: String,
    payload: Value,
}
pub struct Reply {
    to: Destination,
    result: Result<Value, Refusal>,
}

// Only the main-frame initializer holds the per-view capability. Bind the
// original IPC function before page code runs. A separate document nonce
// invalidates replies after a reload at the very same address.
fn script(origin: &str, channel: &str) -> String {
    let shim=SHIM.replacen("window.ipc.postMessage(", "sendToPsiDE(",1)
        .replacen("var id = nonce();", "if (Object.keys(pending).length) return reject(new DOMException('A passkey request is pending.', 'InvalidStateError')); var id = nonce();",1);
    format!(
        r#"(() => {{
        if (window !== window.top || location.origin !== {origin} || !window.ipc) return;
        const post = window.ipc.postMessage.bind(window.ipc);
        const doc = Array.from(crypto.getRandomValues(new Uint8Array(16)), b => b.toString(16).padStart(2, '0')).join('');
        Object.defineProperty(window, '__psideVaultDoc', {{value:doc}});
        const sendToPsiDE = text => post({channel} + ':' + doc + ':' + text);
        {shim}
    }})();"#,
        origin = json!(origin),
        channel = json!(channel)
    )
}

fn parse(
    vault: &Origin,
    frame: &str,
    channel: &str,
    body: &str,
    pending: &Arc<AtomicBool>,
) -> Option<Request> {
    if body.len() > MAX_BODY || !exact(frame, &vault.origin) {
        return None;
    }
    let (token, body) = body.split_once(':')?;
    let (doc, body) = body.split_once(':')?;
    if token != channel || doc.len() != 32 || !doc.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    pending
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .ok()?;
    let permit = Permit(pending.clone());
    let mut value: Value = serde_json::from_str(body).ok()?;
    let id = value.get("id")?.as_str()?;
    let op = value.get("op")?.as_str()?;
    if value.get("psibrowser")?.as_str()? != "webauthn"
        || !matches!(op, "get" | "create" | "relabel" | "forget")
        || !value.get("payload")?.is_object()
        || id.is_empty()
        || id.len() > 96
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_'))
    {
        return None;
    }
    Some(Request {
        to: Destination {
            vault: vault.clone(),
            document: doc.into(),
            id: id.into(),
            _permit: permit,
        },
        op: op.into(),
        payload: value["payload"].take(),
    })
}

pub fn configure(
    builder: WebViewBuilder<'static>,
    proxy: EventLoopProxy<Msg>,
    authority: &str,
) -> WebViewBuilder<'static> {
    let Some(vault) = vault(authority) else {
        return builder;
    };
    let mut random = [0u8; 32];
    OsRng.fill_bytes(&mut random);
    let channel = URL_SAFE_NO_PAD.encode(random);
    let pending = Arc::new(AtomicBool::new(false));
    builder
        .with_initialization_script_for_main_only(script(&vault.origin, &channel), true)
        .with_ipc_handler(move |msg| {
            if let Some(call) = parse(
                &vault,
                &msg.uri().to_string(),
                &channel,
                msg.body(),
                &pending,
            ) {
                let _ = proxy.send_event(Msg::Passkey(call));
            }
        })
}

fn denied() -> Refusal {
    Refusal {
        name: "NotAllowedError",
        message: "The passkey request was not completed.".into(),
    }
}
#[cfg(target_os = "macos")]
fn authenticate(call: &Request, realm: Option<&str>) -> Result<Value, Refusal> {
    let vault = &call.to.vault;
    let auth = passkeys::Authenticator {
        store: Box::new(Scoped {
            inner: passkeys::macos::Keychain,
            origin: key_scope(&vault.origin, realm),
        }),
        asker: Box::new(Confirm(vault.origin.clone())),
    };
    // Create and get require System confirmation in the shared authenticator.
    // Passkey management signals normally skip it, so ask explicitly.
    let action = match call.op.as_str() {
        "forget" => Some("remove a saved passkey"),
        "relabel" => Some("change a saved passkey's label"),
        _ => None,
    };
    if action.is_some_and(|reason| !auth.asker.confirm(reason)) {
        return Err(denied());
    }
    auth.handle(vault, &call.op, &call.payload)
}
#[cfg(not(target_os = "macos"))]
fn authenticate(_: &Request, _: Option<&str>) -> Result<Value, Refusal> {
    Err(denied())
}

// Never registered as a web operation. A native approval can use the
// original passkey after rotation, even while the new Vault has no access
// to that passkey. Do not fall back to an unauthenticated dialog.
#[cfg(all(target_os = "macos", not(feature = "pside-webkit-test"), not(test)))]
pub fn approve_owner(
    network: &str,
    initial_realm: Option<&str>,
    owner: &crate::owner_approval::Owner,
    message: &[u8],
) -> crate::deployments::Check<Vec<u8>> {
    let v = vault(network).ok_or("Invalid Vault network")?;
    if owner.verifier != "verify-k1"
        || !passkeys::macos::System.authenticate(
            &format!(
                "sign a PsiDE upgrade as {} on {}",
                owner.account, owner.authority
            ),
            false,
        )
    {
        return Err("Upgrade authentication was cancelled or unavailable.".into());
    }
    let store = Scoped {
        inner: passkeys::macos::Keychain,
        origin: key_scope(&v.origin, initial_realm),
    };
    sign_with_passkey(&store, &v.host, owner, message)
}

#[cfg(any(test, all(target_os = "macos", not(feature = "pside-webkit-test"))))]
fn sign_with_passkey(
    store: &dyn Store,
    rp: &str,
    owner: &crate::owner_approval::Owner,
    message: &[u8],
) -> crate::deployments::Check<Vec<u8>> {
    let spki = owner.key()?;
    let account = owner.id()?;
    let chain = crate::owner_approval::digest(&owner.chain)?;
    let seq = owner.sequence()?;
    if owner.verifier != "verify-k1" {
        return Err("A K1 owner is required.".into());
    }
    let credentials = store
        .load(rp)
        .map_err(|_| "Could not open the original Mac passkey.")?;
    for credential in &credentials {
        let answer = credential.owner_answer();
        if let Ok(signature) =
            crate::owner_key::sign_passkey(&spki, message, &answer, &chain, account, seq)
        {
            return Ok(signature);
        }
    }
    Err("No matching owner passkey was found on this Mac.".into())
}

fn current(view: &WebView, to: &Destination) -> bool {
    view.url().is_ok_and(|url| exact(&url, &to.vault.origin))
}

pub fn handle(view: &WebView, proxy: EventLoopProxy<Msg>, request: Request, realm: Option<String>) {
    if !current(view, &request.to) {
        return;
    }
    // Limit to one active prompt across windows. Hold the lock over the
    // Keychain read/modify/write, entirely off the UI event loop.
    static ACTIVE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _ = std::thread::Builder::new()
        .name("hosted-passkey".into())
        .spawn(move || {
            let result = match ACTIVE.try_lock() {
                Ok(_guard) => authenticate(&request, realm.as_deref()),
                Err(_) => Err(denied()),
            };
            let _ = proxy.send_event(Msg::PasskeyReply(Reply {
                to: request.to,
                result,
            }));
        });
}

fn answer(to: &Destination, result: Result<Value, Refusal>) -> String {
    let ok = result.is_ok();
    // Do not leak native Keychain errors to page code.
    let value = result.unwrap_or_else(
        |e| json!({"name":e.name,"message":"The passkey request was not completed."}),
    );
    let value = value
        .to_string()
        .replace('<', "\\u003c")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029");
    format!("if(window===window.top&&location.origin==={}&&window.__psideVaultDoc==={})window.__psibrowserWebauthn?.({},{ok},{value});",
        json!(to.vault.origin),json!(to.document),json!(to.id))
}

pub fn reply(view: &WebView, answer_msg: Reply) {
    if current(view, &answer_msg.to) {
        let _ = view.evaluate_script(&answer(&answer_msg.to, answer_msg.result));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_vault_and_network_scope() {
        let a = vault("alpha.localhost:9657").unwrap();
        assert_eq!(a.origin, "https://vault.alpha.localhost:9657");
        assert!(exact(
            &format!("{}/passkey.html?mode=login", a.origin),
            &a.origin
        ));
        for u in [
            "https://vault.alpha.localhost",
            "https://vault.alpha.localhost:96570/",
            "https://vault.alpha.localhost:9657@evil.tld/",
            "https://home.alpha.localhost:9657/",
            "http://vault.alpha.localhost:9657/",
            "https://evil.vault.alpha.localhost:9657/",
            "https://vault.alpha.localhost:9657.evil.tld/",
            "about:blank",
        ] {
            assert!(!exact(u, &a.origin));
        }
        for host in [
            "",
            "bad.tld/path",
            "user@bad.tld",
            "x..y",
            "a:0",
            "a:042",
            "x:99999",
            "a:1:2",
            "a%2Fb",
        ] {
            assert!(vault(host).is_none());
        }
        assert_eq!(vault("example.org:443"), vault("example.org"));
        assert!(a.rp_id(Some("alpha.localhost")).is_ok());
        assert!(a.rp_id(Some("localhost")).is_err());
    }

    #[test]
    fn keychain_account_scopes_do_not_collide() {
        let name = |root: &str, rp: &str| {
            Scoped {
                inner: (),
                origin: vault(root).unwrap().origin,
            }
            .account(rp)
        };
        let key = name("test.tld", "test.tld");
        assert_ne!(key, "test.tld");
        assert_ne!(key, name("test.tld:4040", "test.tld"));
        assert_ne!(key, name("other.tld", "test.tld"));
        assert_ne!(key, name("test.tld", "vault.test.tld"));
    }

    #[test]
    fn replacement_vault_cannot_get_relabel_or_sign_with_the_original_passkey() {
        use crate::owner_approval::Owner;
        use k256::pkcs8::EncodePublicKey;
        use psibase::files_format::hex;
        use psibase_vault::derivation as d;
        struct Shared(Arc<passkeys::Memory>);
        impl Store for Shared {
            fn load(&self, rp: &str) -> Result<Vec<Credential>, String> {
                self.0.load(rp)
            }
            fn save(&self, rp: &str, rows: &[Credential]) -> Result<(), String> {
                self.0.save(rp, rows)
            }
        }
        let memory = Arc::new(passkeys::Memory::default());
        let v = vault("verified.pside.test").unwrap();
        let auth = |realm| passkeys::Authenticator {
            store: Box::new(Scoped {
                inner: Shared(memory.clone()),
                origin: key_scope(&v.origin, realm),
            }),
            asker: Box::new(passkeys::Unattended),
        };
        let old = auth(None);
        let made=old.handle(&v,"create",&json!({
            "rp":{"name":"PsiDE"},"user":{"name":"alice","displayName":"Alice","id":"AQ"},
            "challenge":URL_SAFE_NO_PAD.encode([7;32]),"pubKeyCredParams":[{"type":"public-key","alg":-7}]
        })).unwrap();
        let answer = old.store.load(&v.host).unwrap()[0].owner_answer();
        let chain = [9; 32];
        let mut owner = Owner {
            format: 1,
            authority: "test.localhost".into(),
            chain: hex(&chain),
            account: "alice".into(),
            seq: "0".into(),
            verifier: "verify-k1".into(),
            spki: String::new(),
        };
        let root = d::passkey_root(&chain, &d::passkey_secret(&answer));
        let scalar = d::k1_private_key(
            &chain,
            &d::owner_seed(&chain, &root, owner.id().unwrap(), 0),
        );
        let key = k256::ecdsa::SigningKey::from_slice(&scalar).unwrap();
        owner.spki = hex(key.verifying_key().to_public_key_der().unwrap().as_bytes());
        let message = b"local test";
        for n in ["first-upgrade", "first-upgrade", "rollback"] {
            let new = auth(Some(n));
            let payload = json!({"rpId":v.host,"challenge":URL_SAFE_NO_PAD.encode([8;32]),"allowCredentials":[{"type":"public-key","id":made["id"]}],"extensions":{"prf":{"eval":{"first":URL_SAFE_NO_PAD.encode(b"psibase/prf/application-key/v1")}}}});
            assert!(new.handle(&v, "get", &payload).is_err());
            assert!(new.handle(&v, "approve_owner", &payload).is_err());
            let _ = new.handle(
                &v,
                "forget",
                &json!({"rpId":v.host,"credentialId":made["id"]}),
            );
            let _ = new.handle(
                &v,
                "relabel",
                &json!({"rpId":v.host,"userId":"AQ","name":"other","displayName":"Other"}),
            );
            assert!(sign_with_passkey(new.store.as_ref(), &v.host, &owner, message).is_err());
            assert_eq!(old.store.load(&v.host).unwrap()[0].user_name, "alice");
            let sig = sign_with_passkey(old.store.as_ref(), &v.host, &owner, message).unwrap();
            assert!(crate::owner_key::verify(
                "verify-k1",
                &owner.key().unwrap(),
                message,
                &sig
            ));
        }
    }
    #[test]
    fn only_initialized_main_frame_can_queue_one_call() {
        let vault = vault("test.tld").unwrap();
        let pending = Arc::new(AtomicBool::new(false));
        let doc = "ab".repeat(16);
        let body = format!(
            "channel:{doc}:{}",
            json!({"psibrowser":"webauthn","op":"get","id":"1.token","payload":{}})
        );
        let ask = |frame: &str, s: &str| parse(&vault, frame, "channel", s, &pending);
        assert!(ask("https://app.test.tld", &body).is_none());
        assert!(ask(&vault.origin, &body.replace("channel:", "foreign:")).is_none());
        assert!(ask(&vault.origin, &body.replace("\"get\"", "\"eval\"")).is_none());
        assert!(ask(&vault.origin, &"x".repeat(MAX_BODY + 1)).is_none());
        let call = ask(&vault.origin, &body).unwrap();
        assert!(ask(&vault.origin, &body).is_none());
        let code = answer(
            &call.to,
            Err(Refusal {
                name: "UnknownError",
                message: "private detail".into(),
            }),
        );
        assert!(!code.contains("private detail"));
        assert!(code.contains(&doc) && code.contains(&vault.origin));
        drop(call);
        assert!(ask(&vault.origin, &body).is_some());
        let init = script(&vault.origin, "token");
        assert!(init.contains("sendToPsiDE(JSON.stringify("));
        assert!(!init.contains("window.ipc.postMessage(JSON.stringify("));
    }
}

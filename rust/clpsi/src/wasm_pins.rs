//! Optional, operator-supplied pins for clpsi's client plugins and terminal views.
//! These identify executable bytes. They say nothing about the network's current
//! state, the authority behind a deployment, or its safety. One immutable policy
//! covers every driver in this process, including restarts and cross-app calls.
use crate::apps::{PLUGIN_FILE, VIEW_FILE};
use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::Read;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::sync::OnceLock;

const MAX_BYTES: u64 = 1 << 20;
static POLICY: OnceLock<Pins> = OnceLock::new();

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u32,
    modules: Vec<Module>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Module {
    app: String,
    path: String,
    sha256: String,
}

struct Pins(BTreeMap<(String, String), String>);

impl Pins {
    fn read(path: &Path) -> Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)?;
        let info = file.metadata()?;
        ensure!(info.is_file(), "Expected a regular Wasm pin file");
        ensure!(
            info.permissions().mode() & 0o022 == 0,
            "Wasm pin file must not be writable by group or others"
        );
        let mut bytes = Vec::new();
        file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() as u64 <= MAX_BYTES,
            "Wasm pin file exceeds 1 MiB"
        );
        Self::parse(&bytes)
    }

    fn parse(bytes: &[u8]) -> Result<Self> {
        let manifest: Manifest = serde_json::from_slice(bytes).context("Invalid Wasm pin file")?;
        ensure!(manifest.version == 1, "Unsupported Wasm pin version");
        ensure!(!manifest.modules.is_empty(), "No modules in Wasm pin file");
        let mut pins = BTreeMap::new();
        for Module { app, path, sha256 } in manifest.modules {
            ensure!(
                psibase_broker::valid_app(&app),
                "Invalid app in Wasm pin file"
            );
            ensure!(
                matches!(path.as_str(), PLUGIN_FILE | VIEW_FILE),
                "Invalid Wasm pin path for {app}"
            );
            ensure!(
                sha256.len() == 64
                    && sha256
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
                "Expected a lowercase SHA-256 digest for {app}/{path}"
            );
            ensure!(
                pins.insert((app, path), sha256).is_none(),
                "Duplicate Wasm pin for an app path"
            );
        }
        Ok(Self(pins))
    }

    fn expected(&self, app: &str, path: &str) -> Result<&str> {
        self.0
            .get(&(app.to_owned(), path.to_owned()))
            .map(String::as_str)
            .with_context(|| format!("No trusted Wasm pin for {app}/{path}"))
    }
}

pub fn install(path: &Path) -> Result<()> {
    let pins =
        Pins::read(path).with_context(|| format!("Loading Wasm pins from {}", path.display()))?;
    if POLICY.set(pins).is_err() {
        bail!("Wasm pins already installed for this process");
    }
    Ok(())
}

pub fn active() -> bool {
    POLICY.get().is_some()
}

// Check membership before contacting the provider, even for dependencies.
pub fn expected(app: &str, path: &str) -> Result<Option<&'static str>> {
    POLICY
        .get()
        .map(|pins| pins.expected(app, path))
        .transpose()
}

pub fn checked_hash(app: &str, path: &str, bytes: &[u8], expected: Option<&str>) -> Result<String> {
    let hash = format!("{:x}", Sha256::digest(bytes));
    if let Some(pin) = expected {
        ensure!(hash == pin, "Wasm pin mismatch for {app}/{path}");
    }
    Ok(hash)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn module() -> serde_json::Value {
        json!({"app":"tokens","path":PLUGIN_FILE,"sha256":format!("{:x}",Sha256::digest(b"module"))})
    }
    fn parse(value: serde_json::Value) -> Result<Pins> {
        Pins::parse(&serde_json::to_vec(&value)?)
    }
    #[test]
    fn identity_path_and_bytes_must_all_match() {
        let pins = parse(json!({"version":1,"modules":[module()]})).unwrap();
        let pin = Some(pins.expected("tokens", PLUGIN_FILE).unwrap());
        assert!(checked_hash("tokens", PLUGIN_FILE, b"module", pin).is_ok());
        assert!(checked_hash("tokens", PLUGIN_FILE, b"module!", pin).is_err());
        assert!(pins.expected("tokens", VIEW_FILE).is_err());
        assert!(pins.expected("accounts", PLUGIN_FILE).is_err());
    }

    #[test]
    fn view_and_dependency_need_their_own_entries() {
        let mut view = module();
        view["path"] = json!(VIEW_FILE);
        let mut dependency = module();
        dependency["app"] = json!("accounts");
        let pins = parse(json!({"version":1,"modules":[module(),view,dependency]})).unwrap();
        assert!(pins.expected("tokens", VIEW_FILE).is_ok());
        assert!(pins.expected("accounts", PLUGIN_FILE).is_ok());
        assert!(pins.expected("accounts", VIEW_FILE).is_err());
    }

    #[test]
    fn invalid_or_ambiguous_manifest_fails_closed() {
        for bad in [
            json!({"version":1,"modules":[]}),
            json!({"version":2,"modules":[module()]}),
            json!({"version":1,"modules":[module(),module()]}),
            json!({"version":1,"modules":[module()],"fallback":true}),
        ] {
            assert!(parse(bad).is_err());
        }
        for (field, value) in [
            ("app", "Tokens"),
            ("app", "x-admin"),
            ("path", "client/../cli/cli.wasm"),
            ("sha256", "bad"),
            ("sha256", &"A".repeat(64)),
            ("extra", "anything"),
        ] {
            let mut bad = module();
            bad[field] = json!(value);
            assert!(parse(json!({"version":1,"modules":[bad]})).is_err());
        }
    }
}

//! Where an app's modules come from: its site on the node
//! (`https://<service>.<root>/client/client-plugin.wasm`, `/cli/cli.wasm`), or a
//! directory on disk named with `--dev <service>=<dir>`.
//!
//! A module is fetched at every start (so a start always runs what the
//! chain has now), and what is fetched is kept under `cache/<sha256>.wasm`,
//! which only shows what ran. While it runs, clpsi asks from time to time
//! whether the file is still the one it started ([`Apps::changed`]): the
//! site's ETag makes that a request with no body when nothing changed
//! (`If-None-Match`, 304); what is compared in the end is the SHA-256 of
//! the bytes.

use crate::config::{write_private, Home};
use crate::node::Node;
use crate::wasm::Code;
use anyhow::{Context, Result};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use wasmtime::Engine;

/// A module that was started: the hash of its bytes, and the tag its site
/// gave them (none for a file on disk, or a site that gives none).
#[derive(Clone)]
pub struct Running {
    pub hash: [u8; 32],
    pub etag: Option<String>,
}

pub const PLUGIN_FILE: &str = "client/client-plugin.wasm";
pub const VIEW_FILE: &str = "cli/cli.wasm";

/// What a node is reached with, to make another connection to it from
/// another thread.
#[derive(Clone)]
pub struct NodeArgs {
    pub api: String,
    pub proxy: Option<String>,
    pub ca: Option<String>,
    pub local: bool,
    pub token: Option<String>,
}

impl NodeArgs {
    pub fn node(&self) -> Result<Node> {
        let mut node = Node::new(
            &self.api,
            self.proxy.as_deref(),
            self.ca.as_deref(),
            self.local,
        )?;
        node.token = self.token.clone();
        Ok(node)
    }
}

#[derive(Clone)]
pub struct Apps {
    pub engine: Engine,
    pub dev: HashMap<String, PathBuf>,
    pub node: NodeArgs,
    pub home: Home,
    /// What was started, by (service, file): shared by every copy.
    pub running: Arc<Mutex<HashMap<(String, String), Running>>>,
}

impl Apps {
    /// The bytes of `file` of `service`, without waiting on this thread's
    /// runtime: the fetch runs on a thread of its own.
    fn bytes(&self, service: &str, file: &str) -> Result<Vec<u8>> {
        Ok(self
            .fetch(service, file, None)?
            .expect("no tag was given: the file is answered")
            .0)
    }

    /// The file, or `None` if its site says it is still what `etag` names.
    fn fetch(
        &self,
        service: &str,
        file: &str,
        etag: Option<String>,
    ) -> Result<Option<(Vec<u8>, Option<String>)>> {
        let pin = crate::wasm_pins::expected(service, file)?;
        if crate::light::active() {
            anyhow::ensure!(
                self.dev.is_empty(),
                "Local modules cannot override signed deployments"
            );
            let bytes = crate::light::fetch(&self.node.node()?, service, file)?;
            anyhow::ensure!(
                bytes.starts_with(b"\0asm"),
                "Deployment does not contain Wasm"
            );
            crate::wasm_pins::checked_hash(service, file, &bytes, pin)?;
            return Ok(Some((bytes, None)));
        }
        if let Some(dir) = self.dev.get(service) {
            let path = dir.join(file);
            let bytes =
                std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
            if !bytes.starts_with(b"\0asm") {
                anyhow::bail!("{} is not a wasm module", path.display());
            }
            if pin.is_some() {
                crate::wasm_pins::checked_hash(service, file, &bytes, pin)?;
            }
            return Ok(Some((bytes, None)));
        }
        let (args, remote_service, path) =
            (self.node.clone(), service.to_string(), format!("/{file}"));
        let fetched = std::thread::spawn(move || -> Result<Option<(Vec<u8>, Option<String>)>> {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            runtime.block_on(async {
                args.node()?
                    .fetch_if_changed(&remote_service, &path, etag.as_deref())
                    .await
            })
        })
        .join()
        .map_err(|_| anyhow::anyhow!("the fetch failed"))??;
        let Some((bytes, etag)) = fetched else {
            return Ok(None);
        };
        // A site that is a single-page app answers a path with no file
        // with its index page and 200: what arrived must be a wasm module.
        if !bytes.starts_with(b"\0asm") {
            anyhow::bail!("the app's site has no /{file} (what it answered is not a wasm module)");
        }
        // Verify the decoded Wasm, exactly as it will enter Wasmtime.
        let hash = crate::wasm_pins::checked_hash(service, file, &bytes, pin)?;
        let cached = self.home.path(format!("cache/{hash}.wasm"));
        if !cached.exists() {
            let _ = write_private(&cached, &bytes);
        }
        Ok(Some((bytes, etag)))
    }

    /// The file's bytes, to be started: what they are is remembered.
    fn started(&self, service: &str, file: &str) -> Result<Vec<u8>> {
        let (bytes, etag) = self
            .fetch(service, file, None)?
            .expect("no tag was given: the file is answered");
        let running = Running {
            hash: Sha256::digest(&bytes).into(),
            etag,
        };
        self.running
            .lock()
            .unwrap()
            .insert((service.to_string(), file.to_string()), running);
        Ok(bytes)
    }

    /// The modules that were started and are no longer what their app has
    /// (its site, or the `--dev` directory): (service, file). It waits for
    /// the network: call it from a thread of its own. A file that cannot
    /// be read now is not reported: what runs keeps running.
    pub fn changed(&self) -> Vec<(String, String)> {
        let running: Vec<((String, String), Running)> = self
            .running
            .lock()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        // One fresh, signed summary covers the complete set. Do not pull
        // every multi-megabyte Wasm file again during an idle poll.
        if crate::light::active() {
            if self
                .node
                .node()
                .and_then(|node| crate::light::confirm(&node))
                .is_ok()
            {
                return Vec::new();
            }
            return running.into_iter().map(|(key, _)| key).collect();
        }
        let mut changed = Vec::new();
        for ((service, file), was) in running {
            match self.fetch(&service, &file, was.etag.clone()) {
                Ok(Some((bytes, _))) => {
                    let hash: [u8; 32] = Sha256::digest(&bytes).into();
                    if hash != was.hash {
                        changed.push((service, file));
                    }
                }
                Ok(None) | Err(_) => {}
            }
        }
        changed
    }

    /// Whether the app has a terminal view (its site serves one, or
    /// `--dev` has one).
    pub fn has_view(&self, service: &str) -> bool {
        self.bytes(service, VIEW_FILE).is_ok()
    }

    pub fn has_plugin(&self, service: &str) -> bool {
        self.bytes(service, PLUGIN_FILE).is_ok()
    }

    /// The apps to look at for the home screen: those named with `--dev`,
    /// and the ones clpsi knows to have a client side. (The chain keeps no
    /// list of apps with a terminal view yet: each candidate's site is
    /// asked for the file.)
    pub fn candidates(&self) -> Vec<String> {
        candidates_with(self.dev.keys())
    }

    // Pinned runs compile from the checked bytes, never from cached native code.
    fn compiled_cache(&self) -> Option<PathBuf> {
        (!crate::light::active() && !crate::wasm_pins::active()).then(|| self.home.path("cache"))
    }

    pub fn plugin(&self, service: &str) -> Result<Code> {
        // Before anything is fetched for a name: it must be an account's.
        if !psibase_broker::valid_app(service) {
            anyhow::bail!("{service:?} is not an account's name");
        }
        let bytes = self
            .started(service, PLUGIN_FILE)
            .with_context(|| format!("{service} has no client plugin"))?;
        Code::load(
            &self.engine,
            service,
            &bytes,
            self.compiled_cache().as_deref(),
        )
    }

    pub fn view(&self, service: &str) -> Result<Code> {
        // Before anything is fetched for a name: it must be an account's.
        if !psibase_broker::valid_app(service) {
            anyhow::bail!("{service:?} is not an account's name");
        }
        let bytes = self
            .started(service, VIEW_FILE)
            .with_context(|| format!("{service} has no terminal view"))?;
        Code::load(
            &self.engine,
            &format!("{service}/view"),
            &bytes,
            self.compiled_cache().as_deref(),
        )
    }
}

/// [`Apps::candidates`], of the names given with `--dev`.
fn candidates_with<'a>(dev: impl Iterator<Item = &'a String>) -> Vec<String> {
    let mut names: Vec<String> = [
        "www", "tokens", "bridge", "profiles", "vserver", "nft", "sites", "contacts", "ipfs",
        "invite",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    // (By name: `dev` is a map, whose own order is another in every
    // process, and the list is shown and numbered.)
    let mut dev: Vec<&String> = dev.collect();
    dev.sort();
    for name in dev {
        if !names.contains(name) {
            names.push(name.clone());
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_apps_named_with_dev_are_listed_in_one_order_whatever_order_the_map_has() {
        let one = ["shop", "future", "www", "zeta", "alpha"].map(String::from);
        let other = ["alpha", "zeta", "www", "future", "shop"].map(String::from);
        let listed = candidates_with(one.iter());
        assert_eq!(listed, candidates_with(other.iter()));
        assert_eq!(
            listed[listed.len() - 4..],
            ["alpha", "future", "shop", "zeta"]
        );
        assert_eq!(listed.iter().filter(|name| *name == "www").count(), 1);
    }
}

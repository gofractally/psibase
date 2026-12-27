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
    /// The session's token: the holder itself, not a copy of what it held
    /// when these were made ([`crate::node::Held`]).
    pub token: crate::node::Held,
}

impl NodeArgs {
    /// A client of its own for that node, WITH THE SAME HOLDER: what it
    /// sends is the token the session holds when it sends.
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
        if let Some(dir) = self.dev.get(service) {
            let path = dir.join(file);
            let bytes =
                std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
            if !bytes.starts_with(b"\0asm") {
                anyhow::bail!("{} is not a wasm module", path.display());
            }
            return Ok(Some((bytes, None)));
        }
        let (args, service, path) = (self.node.clone(), service.to_string(), format!("/{file}"));
        let fetched = std::thread::spawn(move || -> Result<Option<(Vec<u8>, Option<String>)>> {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            runtime.block_on(async {
                args.node()?
                    .fetch_if_changed(&service, &path, etag.as_deref())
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
        let hash: String = Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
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
            Some(&self.home.path("cache")),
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
            Some(&self.home.path("cache")),
        )
    }
}

/// [`Apps::candidates`], of the names given with `--dev`.
///
/// THE FIXED NAMES ARE ACCOUNTS THAT PACKAGES OF THIS TREE MAKE, and no
/// other. A name that stands here is asked for its files at every open
/// with a home screen, with the session's token, and is listed among the
/// person's apps where its site answers a view: a name no package makes
/// would give that standing to whoever came to hold it.
fn candidates_with<'a>(dev: impl Iterator<Item = &'a String>) -> Vec<String> {
    let mut names: Vec<String> = [
        "tokens", "bridge", "profiles", "vserver", "nft", "sites", "ipfs",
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

    /// (`tokens` stands among the fixed names and is given with `--dev`
    /// too: it is listed once.)
    #[test]
    fn the_apps_named_with_dev_are_listed_in_one_order_whatever_order_the_map_has() {
        let one = ["shop", "future", "tokens", "zeta", "alpha"].map(String::from);
        let other = ["alpha", "zeta", "tokens", "future", "shop"].map(String::from);
        let listed = candidates_with(one.iter());
        assert_eq!(listed, candidates_with(other.iter()));
        assert_eq!(listed.iter().filter(|name| *name == "tokens").count(), 1);
        assert_eq!(
            listed[listed.len() - 4..],
            ["alpha", "future", "shop", "zeta"]
        );
    }

    /// NO NAME HAS A STANDING THAT NO PACKAGE OF THIS TREE GIVES IT. The
    /// names `www`, `contacts` and `invite` are accounts no package here
    /// makes: none of the three is looked at unasked. Given with `--dev`,
    /// a name is the person's own word and is listed, after the fixed
    /// ones. THE FAULT: one of them back among the fixed names.
    #[test]
    fn a_name_no_package_makes_is_looked_at_only_where_the_person_names_it() {
        let nobodys = ["www", "contacts", "invite"];
        let none: [String; 0] = [];
        let unasked = candidates_with(none.iter());
        let found: Vec<&str> = nobodys
            .into_iter()
            .filter(|name| unasked.iter().any(|listed| listed == name))
            .collect();
        let named = ["www".to_string()];
        let asked = candidates_with(named.iter());
        assert_eq!(
            (found, asked.last().map(String::as_str), asked.len()),
            (vec![], Some("www"), unasked.len() + 1)
        );
    }
}

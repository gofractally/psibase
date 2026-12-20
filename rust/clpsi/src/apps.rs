//! Where an app's modules come from: its site on the node
//! (`https://<service>.<root>/client/client-plugin.wasm`, `/cli/cli.wasm`), or a
//! directory on disk named with `--dev <service>=<dir>`.
//!
//! A module is fetched at every start (so a start always runs what the
//! chain has now), and what is fetched is kept under `cache/<sha256>.wasm`,
//! which only shows what ran. A client plugin that runs is asked for again
//! only when a view is opened or entered and the node may have another
//! file for it ([`Apps::plugin_again`], `Driver::entered`): the site's
//! ETag makes that a request with no body when nothing changed
//! (`If-None-Match`, 304); what is compared in the end is the SHA-256 of
//! the bytes. Nothing is asked on a clock.

use crate::config::{write_private, Home};
use crate::node::Node;
use crate::wasm::Code;
use anyhow::{anyhow, Context, Result};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use wasmtime::Engine;

/// A client plugin that was started: the hash of its bytes, the tag its
/// site gave them (none for a file on disk, or a site that gives none),
/// and the block that answer is known to be of (0: not known).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Running {
    pub hash: [u8; 32],
    pub etag: Option<String>,
    pub as_of: u32,
}

/// What an app's site answered when it was asked for a file.
pub struct Answered {
    /// The file, and the tag its site gives it. None: it is still what
    /// the tag that was sent names (the node's 304).
    pub file: Option<(Vec<u8>, Option<String>)>,
    /// The block the answer says it is of; 0: it says none (a 304 never
    /// does).
    pub block: u32,
}

/// Who answers for the apps' sites: the node. (A trait, so that a test
/// stands in for the node with what it has for the apps' files.)
pub trait Site: Send + Sync {
    /// `path` of `service`'s site. `etag`: not if the file is still what
    /// that names. `at_least`: of that block or a later one (0: of
    /// whichever). `Node::fetch_if_changed`.
    fn ask(&self, service: &str, path: &str, etag: Option<&str>, at_least: u32)
        -> Result<Answered>;
}

/// What asking for an app's client plugin AGAIN came to
/// ([`Apps::plugin_again`]).
pub enum Again {
    /// Still the file that runs. The tag its site gives it NOW: the one
    /// that was sent, where the node said "not modified"; the answer's,
    /// where the same bytes came under another tag. And the block the
    /// answer says it is of (0: it says none).
    Same { etag: Option<String>, block: u32 },
    /// Another file: its bytes, and what is to be remembered of them once
    /// a plugin was started from them ([`Apps::runs`]).
    Other { bytes: Vec<u8>, running: Running },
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

impl Site for NodeArgs {
    /// Without waiting on the caller's runtime: the request runs on a
    /// thread of its own, with a connection of its own.
    fn ask(
        &self,
        service: &str,
        path: &str,
        etag: Option<&str>,
        at_least: u32,
    ) -> Result<Answered> {
        let (args, service, path) = (self.clone(), service.to_string(), path.to_string());
        let etag = etag.map(str::to_string);
        std::thread::spawn(move || -> Result<Answered> {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            runtime.block_on(async {
                args.node()?
                    .fetch_if_changed(&service, &path, etag.as_deref(), at_least)
                    .await
            })
        })
        .join()
        .map_err(|_| anyhow!("the fetch failed"))?
    }
}

#[derive(Clone)]
pub struct Apps {
    pub engine: Engine,
    pub dev: HashMap<String, PathBuf>,
    /// Who answers for the apps' sites: `node`, as a [`Site`].
    pub site: Arc<dyn Site>,
    pub node: NodeArgs,
    pub home: Home,
    /// The client plugins that were started, by service: shared by every
    /// copy.
    pub running: Arc<Mutex<HashMap<String, Running>>>,
}

impl Apps {
    /// The bytes of `file` of `service`.
    fn bytes(&self, service: &str, file: &str) -> Result<Vec<u8>> {
        Ok(self.whole(service, file)?.0)
    }

    /// `file` of `service` with its tag and the block the answer is of,
    /// asked for with no condition.
    fn whole(&self, service: &str, file: &str) -> Result<(Vec<u8>, Option<String>, u32)> {
        let answered = self.fetch(service, file, None, 0)?;
        let (bytes, etag) = answered.file.ok_or_else(|| {
            anyhow!("{service}: its site says /{file} is unchanged, and nothing was held of it")
        })?;
        Ok((bytes, etag, answered.block))
    }

    /// `file` of `service`: from the `--dev` directory named for it (a
    /// file on disk has no tag and is of no block), or else from its site
    /// ([`Site::ask`]).
    fn fetch(
        &self,
        service: &str,
        file: &str,
        etag: Option<&str>,
        at_least: u32,
    ) -> Result<Answered> {
        if let Some(dir) = self.dev.get(service) {
            let path = dir.join(file);
            let bytes =
                std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
            if !bytes.starts_with(b"\0asm") {
                anyhow::bail!("{} is not a wasm module", path.display());
            }
            return Ok(Answered {
                file: Some((bytes, None)),
                block: 0,
            });
        }
        let answered = self
            .site
            .ask(service, &format!("/{file}"), etag, at_least)?;
        let Some((bytes, _)) = &answered.file else {
            return Ok(answered);
        };
        // A site that is a single-page app answers a path with no file
        // with its index page and 200: what arrived must be a wasm module.
        if !bytes.starts_with(b"\0asm") {
            anyhow::bail!("the app's site has no /{file} (what it answered is not a wasm module)");
        }
        let hash: String = Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let cached = self.home.path(format!("cache/{hash}.wasm"));
        if !cached.exists() {
            let _ = write_private(&cached, bytes);
        }
        Ok(answered)
    }

    /// What a client plugin of `service` was started from; none: none was.
    pub fn running(&self, service: &str) -> Option<Running> {
        self.running.lock().unwrap().get(service).cloned()
    }

    /// The apps a client plugin was started of, by name.
    pub fn with_plugin(&self) -> Vec<String> {
        let mut apps: Vec<String> = self.running.lock().unwrap().keys().cloned().collect();
        apps.sort();
        apps
    }

    /// ASKS FOR `service`'S CLIENT PLUGIN AGAIN: not if it is still the
    /// file of the tag that runs, and of block `at_least` or a later one.
    /// Whether it is another file is said by the SHA-256 of what came (a
    /// file on disk, and a site that answers with the whole file, have no
    /// other way to say). Nothing is started and nothing is remembered
    /// here. It waits for the network: call it from a thread of its own.
    pub fn plugin_again(&self, service: &str, at_least: u32) -> Result<Again> {
        let was = self
            .running(service)
            .ok_or_else(|| anyhow!("{service}: no client plugin of it was started"))?;
        let answered = self.fetch(service, PLUGIN_FILE, was.etag.as_deref(), at_least)?;
        let block = answered.block;
        let Some((bytes, etag)) = answered.file else {
            let etag = was.etag;
            return Ok(Again::Same { etag, block });
        };
        let hash: [u8; 32] = Sha256::digest(&bytes).into();
        if hash == was.hash {
            return Ok(Again::Same { etag, block });
        }
        let running = Running {
            hash,
            etag,
            as_of: block,
        };
        Ok(Again::Other { bytes, running })
    }

    /// `service`'s client plugin runs from the file `running` describes
    /// from now on ([`Again::Other`], started).
    pub fn runs(&self, service: &str, running: Running) {
        let mut all = self.running.lock().unwrap();
        all.insert(service.to_string(), running);
    }

    /// The file `service`'s client plugin runs from is still the app's as
    /// of `block`, and its site gives it the tag `etag` now (an answer
    /// said "the same": [`Again::Same`]). THE TAG HELD IS REPLACED: where
    /// the site was stored again with the bytes it had, the next ask sends
    /// the new tag, and the node can say "not modified" again. With the
    /// old one it would send the whole file at every ask from then on.
    pub fn same_as_of(&self, service: &str, etag: Option<String>, block: u32) {
        if let Some(running) = self.running.lock().unwrap().get_mut(service) {
            running.etag = etag;
            running.as_of = running.as_of.max(block);
        }
    }

    /// The chain switched forks: the block each file was known to be of
    /// was of the branch that is gone.
    pub fn forget_blocks(&self) {
        for running in self.running.lock().unwrap().values_mut() {
            running.as_of = 0;
        }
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
        // (What it is started from is remembered: it is what is asked
        // about when the file is asked for again.)
        let (bytes, etag, as_of) = self
            .whole(service, PLUGIN_FILE)
            .with_context(|| format!("{service} has no client plugin"))?;
        let running = Running {
            hash: Sha256::digest(&bytes).into(),
            etag,
            as_of,
        };
        self.runs(service, running);
        self.plugin_of(service, &bytes)
    }

    /// `service`'s client plugin, from `bytes`.
    pub fn plugin_of(&self, service: &str, bytes: &[u8]) -> Result<Code> {
        Code::load(&self.engine, service, bytes, Some(&self.home.path("cache")))
    }

    pub fn view(&self, service: &str) -> Result<Code> {
        // Before anything is fetched for a name: it must be an account's.
        if !psibase_broker::valid_app(service) {
            anyhow::bail!("{service:?} is not an account's name");
        }
        let bytes = self
            .bytes(service, VIEW_FILE)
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
pub(crate) mod tests {
    use super::*;
    use crate::wasm::tests::module;

    /// One request an app's site was asked: (service, path, tag, at least).
    pub(crate) type Ask = (String, String, Option<String>, u32);

    /// That `service`'s client plugin file was asked for.
    pub(crate) fn plugin_asked(service: &str, etag: Option<&str>, at_least: u32) -> Ask {
        let path = format!("/{PLUGIN_FILE}");
        (
            service.to_string(),
            path,
            etag.map(str::to_string),
            at_least,
        )
    }

    #[derive(Default)]
    pub(crate) struct SitesState {
        /// (service, path): the file and its tag.
        files: HashMap<(String, String), (Vec<u8>, Option<String>)>,
        /// The block an answer with a file says it is of.
        block: u32,
        /// It cannot be reached.
        down: bool,
        asked: Vec<Ask>,
    }

    /// THE NODE, FOR A TEST, as far as the apps' sites go ([`Site`]): what
    /// it has for their files, and every request that was made of it.
    /// (Every copy is the same one.)
    #[derive(Clone, Default)]
    pub(crate) struct Sites(Arc<Mutex<SitesState>>);

    impl Sites {
        /// `service`'s site has `bytes` at `path` from now on, under `etag`.
        pub(crate) fn has(&self, service: &str, path: &str, bytes: &[u8], etag: Option<&str>) {
            let file = (bytes.to_vec(), etag.map(str::to_string));
            let key = (service.to_string(), path.to_string());
            self.0.lock().unwrap().files.insert(key, file);
        }

        /// The block its answers are of from now on.
        pub(crate) fn at(&self, block: u32) {
            self.0.lock().unwrap().block = block;
        }

        /// Whether it can be reached from now on.
        pub(crate) fn down(&self, down: bool) {
            self.0.lock().unwrap().down = down;
        }

        /// What was asked since this was last called.
        pub(crate) fn asked(&self) -> Vec<Ask> {
            std::mem::take(&mut self.0.lock().unwrap().asked)
        }
    }

    impl Site for Sites {
        fn ask(
            &self,
            service: &str,
            path: &str,
            etag: Option<&str>,
            at_least: u32,
        ) -> Result<Answered> {
            let mut state = self.0.lock().unwrap();
            let etag = etag.map(str::to_string);
            let key = (service.to_string(), path.to_string());
            let ask = (key.0.clone(), key.1.clone(), etag.clone(), at_least);
            state.asked.push(ask);
            if state.down {
                anyhow::bail!("the node cannot be reached");
            }
            let Some((bytes, tag)) = state.files.get(&key) else {
                anyhow::bail!("{service}{path}: 404 Not Found");
            };
            // As the node: for the file the tag names, a 304, which has
            // no body and says no block.
            let file = match etag.is_some() && etag == *tag {
                true => None,
                false => Some((bytes.clone(), tag.clone())),
            };
            let block = file.as_ref().map_or(0, |_| state.block);
            Ok(Answered { file, block })
        }
    }

    /// A loader whose node is `sites`, with a home of its own in `dir`.
    pub(crate) fn loader(dir: &std::path::Path, sites: &Sites) -> Apps {
        Apps {
            engine: crate::wasm::engine().unwrap(),
            dev: HashMap::new(),
            site: Arc::new(sites.clone()),
            node: NodeArgs {
                api: "http://psibase.localhost:1/".to_string(),
                proxy: None,
                ca: None,
                local: false,
                token: None,
            },
            home: Home(dir.to_path_buf()),
            running: Default::default(),
        }
    }

    /// A PLUGIN IS ASKED FOR AGAIN WITH THE TAG OF THE FILE THAT RUNS AND
    /// THE BLOCK THE ANSWER IS TO BE OF, and only a file of other bytes is
    /// another file. Asking remembers nothing: what runs is said by who
    /// started it.
    #[test]
    fn a_plugin_is_asked_for_again_with_its_tag_and_a_block_and_only_other_bytes_are_another_file()
    {
        let dir = std::env::temp_dir().join(format!("clpsi-apps-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let _home = crate::driver::tests::OwnHome(dir.clone());
        let sites = Sites::default();
        let (one, two) = (module(Some(1)), module(Some(2)));
        sites.has("shop", "/client/client-plugin.wasm", &one, Some("v1"));
        sites.at(40);
        let apps = loader(&dir, &sites);

        // Nothing of it was started: there is nothing to ask again for.
        assert!(apps.plugin_again("shop", 0).is_err());
        assert_eq!(sites.asked(), []);
        apps.plugin("shop").unwrap();
        assert_eq!(sites.asked(), [plugin_asked("shop", None, 0)]);
        let started = apps.running("shop").unwrap();
        assert_eq!((started.etag.as_deref(), started.as_of), (Some("v1"), 40));

        // Still that file: the node says so with no body and no block.
        sites.at(60);
        let Ok(Again::Same { etag, block: 0 }) = apps.plugin_again("shop", 57) else {
            panic!("the same file, of no block");
        };
        assert_eq!(etag.as_deref(), Some("v1"));
        assert_eq!(sites.asked(), [plugin_asked("shop", Some("v1"), 57)]);
        assert_eq!(apps.running("shop"), Some(started.clone()));

        // The same bytes under another tag (the site was stored again):
        // the whole file comes, it is still the file that runs, and the
        // answer names the tag it has now.
        sites.has("shop", "/client/client-plugin.wasm", &one, Some("v1b"));
        let Ok(Again::Same { etag, block: 60 }) = apps.plugin_again("shop", 0) else {
            panic!("the same file, of block 60");
        };
        assert_eq!(etag.as_deref(), Some("v1b"));
        assert_eq!(sites.asked(), [plugin_asked("shop", Some("v1"), 0)]);
        assert_eq!(apps.running("shop"), Some(started.clone()));
        // Whoever is told "the same" says so: the tag held is replaced
        // and the block only grows. The next ask sends the new tag, and
        // the node says "not modified" to it.
        apps.same_as_of("shop", etag, 60);
        apps.same_as_of("shop", Some("v1b".to_string()), 44);
        let started = Running {
            etag: Some("v1b".to_string()),
            as_of: 60,
            ..started
        };
        assert_eq!(apps.running("shop"), Some(started.clone()));
        let Ok(Again::Same { etag, block: 0 }) = apps.plugin_again("shop", 0) else {
            panic!("the same file, of no block");
        };
        assert_eq!(etag.as_deref(), Some("v1b"));
        assert_eq!(sites.asked(), [plugin_asked("shop", Some("v1b"), 0)]);

        // Other bytes: another file, with what is to be remembered of it
        // once it runs.
        sites.has("shop", "/client/client-plugin.wasm", &two, Some("v2"));
        let Ok(Again::Other { bytes, running }) = apps.plugin_again("shop", 58) else {
            panic!("another file");
        };
        let is = Running {
            hash: Sha256::digest(&two).into(),
            etag: Some("v2".to_string()),
            as_of: 60,
        };
        assert_eq!((&bytes, &running), (&two, &is));
        assert_eq!(apps.running("shop"), Some(started));
        apps.runs("shop", running);
        assert_eq!(apps.running("shop"), Some(is));
        let again = apps.plugin_again("shop", 0);
        assert!(matches!(again, Ok(Again::Same { block: 0, .. })));
        assert_eq!(sites.asked().len(), 2);

        // A node that cannot be reached is no answer.
        sites.down(true);
        assert!(apps.plugin_again("shop", 0).is_err());
    }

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

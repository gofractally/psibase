//! Where an app's modules come from: its site on the node
//! (`https://<service>.<root>/client/client-plugin.wasm`, `/cli/cli.wasm`), or a
//! directory on disk named with `--dev <service>=<dir>`.
//!
//! A module is fetched at every start (so a start always runs what the
//! chain has now), and what is fetched is kept under `cache/<sha256>.wasm`,
//! which only shows what ran. While it runs, psicl asks from time to time
//! whether the file is still the one it started ([`Apps::changed`]): the
//! site's ETag makes that a request with no body when nothing changed
//! (`If-None-Match`, 304); what is compared in the end is the SHA-256 of
//! the bytes.
//!
//! A file its site refuses FOR THE SIGN-IN goes the road of a refused read
//! where a driver asks for it (`driver/renewal.rs`): the sign-in is
//! renewed, once, and the file asked for once more.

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
    /// NOBODY IS SIGNED IN where these apps' files are asked for: a file
    /// that came with the node's sign is then the asker's
    /// ([`Node::asked_by_nobody`]). Not so until the driver the apps are
    /// for says it ([`Apps::asked_by_nobody`]): said ONCE, and the same
    /// for every copy, so for every road a file is asked for by.
    nobody: bool,
    /// What was started, by (service, file): shared by every copy.
    pub running: Arc<Mutex<HashMap<(String, String), Running>>>,
}

impl Apps {
    /// The apps of the node `node` reaches, with the `--dev` directories
    /// and the home given; nothing is started. WHO ASKS FOR THEIR FILES IS
    /// NOT SAID HERE: a driver says it of its user when it is made
    /// ([`Apps::asked_by_nobody`]).
    pub fn at(engine: Engine, dev: HashMap<String, PathBuf>, node: NodeArgs, home: Home) -> Apps {
        Apps {
            engine,
            dev,
            node,
            home,
            nobody: false,
            running: Default::default(),
        }
    }

    /// THESE APPS, ASKED BY NOBODY: nobody is signed in where their files
    /// are asked for, and a file that came with the node's sign is the
    /// asker's ([`Node::asked_by_nobody`]). Said by a driver that has no
    /// user, when it is made; every copy made after keeps it: the one a
    /// fetch is made with ([`Apps::with`]), the broker's loader's, and the
    /// one that looks at what runs ([`Apps::changed`]).
    pub fn asked_by_nobody(mut self) -> Apps {
        self.nobody = true;
        self
    }

    /// These apps WITH `token` IN A HOLDER OF ITS OWN: for one fetch that
    /// has to be known afterwards by the token it went with (a file its
    /// site refuses for the sign-in: `driver/renewal.rs`). Who asks is as
    /// the driver said ([`Apps::asked_by_nobody`]). What was started is
    /// still every copy's.
    pub fn with(&self, token: Option<String>) -> Apps {
        let mut apps = self.clone();
        apps.node.token = crate::node::Held::of(token);
        apps
    }

    /// The bytes of `file` of `service`, without waiting on this thread's
    /// runtime: the fetch runs on a thread of its own.
    pub fn bytes(&self, service: &str, file: &str) -> Result<Vec<u8>> {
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
        let nobody = self.nobody;
        let fetched = std::thread::spawn(move || -> Result<Option<(Vec<u8>, Option<String>)>> {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            runtime.block_on(async {
                args.node()?
                    .asked_by_nobody(nobody)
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

    /// The apps to look at for the home screen: those named with `--dev`,
    /// and the ones psicl knows to have a client side. (The chain keeps no
    /// list of apps with a terminal view yet: each candidate's site is
    /// asked for the file, [`crate::driver::Driver::has`].)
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
/// THE FIXED NAMES each have a terminal view in this tree, and stand in
/// the order apps are shown in. The reason the list is kept to these: a
/// name in this list is told who opens a terminal, each time one opens.
fn candidates_with<'a>(dev: impl Iterator<Item = &'a String>) -> Vec<String> {
    let mut names: Vec<String> = ["tokens", "ipfs", "vserver", "accounts", "auth-sig"]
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

    /// SEVEN NAMES THE BASE GIVES NO STANDING ARE NOT LOOKED AT UNASKED:
    /// `www`, `contacts`, `invite`, `nft`, `sites`, `bridge`, `profiles`.
    /// None is given where the person names none. Given with `--dev`, a
    /// name is the person's own word and is listed, after the fixed ones.
    /// THE FAULT: one of the seven back among the fixed names.
    #[test]
    fn a_name_the_base_gives_no_standing_is_looked_at_only_where_the_person_names_it() {
        let without_standing = [
            "www", "contacts", "invite", "nft", "sites", "bridge", "profiles",
        ];
        let none: [String; 0] = [];
        let unasked = candidates_with(none.iter());
        let found: Vec<&str> = without_standing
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

    /// EVERY NAME GIVEN UNASKED HAS A TERMINAL VIEW IN THIS TREE: one of
    /// the tree's lock files names a crate `<name>-cli-view`, which is what
    /// the build calls an app's view. A name with no view would be asked
    /// for its files at every open, and told who opens, for nothing.
    ///
    /// WHAT THIS DOES NOT HOLD: which packages make the account, on which
    /// chain; and that a name which should stand is in the list. THE
    /// FAULT: `nft`, which has no view, back among the fixed names.
    #[test]
    fn every_name_given_unasked_has_a_terminal_view_in_this_tree() {
        // (The two workspaces that hold a view's crate: the packages', and
        // that of vserver's view, which is one of its own.)
        let locks = [
            include_str!("../../../packages/user/Cargo.lock"),
            include_str!("../../../packages/system/VirtualServer/cli-view/Cargo.lock"),
        ];
        let none: [String; 0] = [];
        let without_a_view: Vec<String> = candidates_with(none.iter())
            .into_iter()
            .filter(|name| {
                let crate_line = format!("name = \"{name}-cli-view\"");
                !locks
                    .iter()
                    .any(|lock| lock.lines().any(|line| line == crate_line))
            })
            .collect();
        assert_eq!(without_a_view, Vec::<String>::new());
    }

    /// THE FIXED NAMES STAND IN THE ORDER APPS ARE SHOWN IN, which one
    /// function makes (`psibase_client_plugin::apps::in_order`): `psicl
    /// apps` prints them as the list has them. THE FAULT: two of them the
    /// other way round.
    #[test]
    fn the_fixed_names_stand_in_the_order_apps_are_shown_in() {
        let none: [String; 0] = [];
        let fixed = candidates_with(none.iter());
        assert_eq!(
            fixed,
            psibase_client_plugin::apps::in_order(fixed.clone(), |name| name.as_str())
        );
    }
}

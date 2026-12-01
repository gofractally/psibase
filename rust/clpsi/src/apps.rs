//! Where an app's modules come from: its site on the node
//! (`https://<service>.<root>/client-plugin.wasm`, `/cli.view.wasm`), or a
//! directory on disk named with `--dev <service>=<dir>`.
//!
//! PROTOTYPE: what is fetched is kept under `cache/<sha256>.wasm`, but the
//! node has no hash to ask for yet (as `sites/plugin-hashes` is for legacy
//! plugins), so the file is fetched each start and the cache only shows
//! what ran.

use crate::config::{write_private, Home};
use crate::node::Node;
use crate::wasm::Code;
use anyhow::{Context, Result};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::PathBuf;
use wasmtime::Engine;

pub const PLUGIN_FILE: &str = "client-plugin.wasm";
pub const VIEW_FILE: &str = "cli.view.wasm";

/// What a node is reached with, to make another connection to it from
/// another thread.
#[derive(Clone)]
pub struct NodeArgs {
    pub api: String,
    pub proxy: Option<String>,
    pub cacert: Option<String>,
    pub local: bool,
    pub token: Option<String>,
}

impl NodeArgs {
    pub fn node(&self) -> Result<Node> {
        let mut node = Node::new(&self.api, self.proxy.as_deref(), self.cacert.as_deref(), self.local)?;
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
}

impl Apps {
    /// The bytes of `file` of `service`, without waiting on this thread's
    /// runtime: the fetch runs on a thread of its own.
    fn bytes(&self, service: &str, file: &str) -> Result<Vec<u8>> {
        if let Some(dir) = self.dev.get(service) {
            let path = dir.join(file);
            return std::fs::read(&path).with_context(|| format!("reading {}", path.display()));
        }
        let (args, service, path) = (self.node.clone(), service.to_string(), format!("/{file}"));
        let bytes = std::thread::spawn(move || -> Result<Vec<u8>> {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
            runtime.block_on(async { args.node()?.fetch(&service, &path).await })
        })
        .join()
        .map_err(|_| anyhow::anyhow!("the fetch failed"))??;
        let hash: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        let cached = self.home.path(format!("cache/{hash}.wasm"));
        if !cached.exists() {
            let _ = write_private(&cached, &bytes);
        }
        Ok(bytes)
    }

    pub fn plugin(&self, service: &str) -> Result<Code> {
        let bytes = self.bytes(service, PLUGIN_FILE).with_context(|| format!("{service} has no client plugin"))?;
        Code::load(&self.engine, service, &bytes, Some(&self.home.path("cache")))
    }

    pub fn view(&self, service: &str) -> Result<Code> {
        let bytes = self.bytes(service, VIEW_FILE).with_context(|| format!("{service} has no terminal view"))?;
        Code::load(&self.engine, &format!("{service}/view"), &bytes, Some(&self.home.path("cache")))
    }
}

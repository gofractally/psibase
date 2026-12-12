//! Light mode: the window without a node (`LIGHT.md`).
//!
//! Nothing is synced and nothing is executed. The network is followed
//! from its chain id by its producers' signatures; an app's pages, scripts
//! and plugins are fetched from a provider (a node named with `--peer`),
//! checked against what the chain published, kept, and served to the
//! window from here; what an app asks of the network is passed to the
//! provider and comes back on the provider's word. The checks are the
//! crate `psibrowser-light` (`light/`), which has no window and no node
//! in it; this file starts it where the node would have been started.

use crate::node::NodeConfig;
use psibrowser_light::provider::Provider;
use psibrowser_light::serve::{self, Config, Light, Status};
use std::net::TcpListener;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// How often the follower asks for what is new.
const FOLLOW_EVERY: Duration = Duration::from_secs(30);

/// What only light mode is started with.
#[derive(Debug, Clone, Default)]
pub struct LightOptions {
    /// The network's chain id (`--chain`): needed the first time, kept after.
    pub chain: Option<[u8; 32]>,
    /// `--show-unverified`.
    pub show_unverified: bool,
}

/// Starts light mode: follows the network, and listens where the node
/// would have (plain HTTP on `config.port`, HTTPS on `config.tls_port`
/// with the certificate of the data directory).
pub fn start(config: &NodeConfig, options: &LightOptions) -> Result<Arc<Light>, String> {
    let place = config.database.parent().unwrap_or(Path::new("."));
    let mut names = vec![config.host.to_ascii_lowercase()];
    if let Some(name) = &config.name {
        names.insert(0, name.to_ascii_lowercase());
    }
    if config.peers.is_empty() && !place.join("light").join("anchor.json").exists() {
        return Err("light mode needs a provider: --peer http://<a node of the network>".to_string());
    }
    let providers = config
        .peers
        .iter()
        .map(|peer| Provider::of_peer(peer, &names[0]).ok_or(format!("--peer {peer}: light mode asks a provider over plain HTTP (http://host:port)")))
        .collect::<Result<Vec<_>, _>>()?;
    let light = Light::start(Config { directory: place.join("light"), names: names.clone(), show_unverified: options.show_unverified }, providers, options.chain, Vec::new())?;
    // Bound before anything is said to be served.
    let plain = TcpListener::bind(("127.0.0.1", config.port)).map_err(|e| format!("127.0.0.1:{}: {e}", config.port))?;
    serve::listen(light.clone(), plain, None).map_err(|e| e.to_string())?;
    if let Some(port) = config.tls_port {
        let identity = crate::tls::identity(place, &names[0])?;
        let tls = serve::tls_config(&identity.certificate_file, &identity.key_file)?;
        let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|e| format!("127.0.0.1:{port}: {e}"))?;
        serve::listen(light.clone(), listener, Some(tls)).map_err(|e| e.to_string())?;
    }
    light.follow(FOLLOW_EVERY);
    Ok(light)
}

/// What a status line says of where the network was followed to.
pub fn status_line(status: &Status) -> String {
    // WHOSE WORD FINALITY IS. On a crash-tolerant network a block is
    // final by ONE producer's signed header (`LIGHT.md`, "A crash-tolerant
    // chain"): this program knows that a producer of the set vouched for
    // it, and no more.
    let producers = if status.crash_tolerant {
        format!("crash-tolerant network: final by one producer's signature; {} change(s) of producers followed", status.changes)
    } else {
        format!("final by more than two thirds of the producers; {} change(s) of producers followed", status.changes)
    };
    match status.proven {
        Some((block, ago)) => format!("light: block {block} proven final {ago} s ago; {producers}; {} app(s) verified", status.sites),
        None => format!("light: no block proven final in this run; {producers}; {} app(s) verified", status.sites),
    }
}

/// What the window's title says of the page at `host`: whether what it is
/// made of was checked.
pub fn title(light: &Light, host: &str, page_title: &str) -> String {
    let state = match (light.verified_host(host), light.status().crash_tolerant) {
        (true, false) => "light: files verified",
        // (A crash-tolerant network: the files are the ones ONE producer signed for.)
        (true, true) => "light: files verified, on one producer's signature",
        (false, _) => "light: UNVERIFIED, on the provider's word",
    };
    let page: String = page_title.chars().filter(|c| !c.is_control()).take(60).collect();
    if page.is_empty() {
        format!("{host} · {state}")
    } else {
        format!("{host} · {state} — {page}")
    }
}

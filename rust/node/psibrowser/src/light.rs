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
    // ONE NAME. What the window asks is passed to a provider under the
    // window's own address (serve.rs, "the network's address is this
    // program's"), and a node answers only to the names it was given. So a
    // provider named by another name than the window's is refused here,
    // rather than found out page by page.
    if let Some(other) = providers.iter().find(|provider| !names.iter().any(|name| name == provider.name())) {
        return Err(format!(
            "the provider {} is named {}, and the window would show the network as {}. A node answers only to its own names: give --{} {}, or name the provider by a number (http://127.0.0.1:<port>) if it does answer to {}",
            other.address,
            other.name(),
            names[0],
            if config.name.is_some() { "name" } else { "host" },
            other.name(),
            names[0]
        ));
    }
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

/// WHAT WAS CHECKED, for the title. `verified`: the page's own host is
/// shown from a folder this program proved. `let_through`: whose pages or
/// code this run let through on a provider's word (`--show-unverified`, or
/// the button of the refusal page). `not_shown`: whose were refused for
/// want of anything to check them against. A verified host's page may
/// still have loaded some of the first, or be missing some of the second
/// (the shared library under `/common/`, the supervisor's frame), so they
/// are NAMED: not hidden behind "verified", and not blown up to a blanket
/// "UNVERIFIED" either.
pub fn title_state(verified: bool, crash_tolerant: bool, let_through: &[String], not_shown: &[String]) -> String {
    if !verified {
        return "light: UNVERIFIED, on the provider's word".to_string();
    }
    // (A crash-tolerant network: the files are the ones ONE producer signed for.)
    let mut state = if crash_tolerant { "light: files verified, on one producer's signature" } else { "light: files verified" }.to_string();
    if !let_through.is_empty() {
        state.push_str(&format!("; UNVERIFIED, on the provider's word: {}", let_through.join(", ")));
    }
    if !not_shown.is_empty() {
        state.push_str(&format!("; NOT SHOWN, nothing to check against: {}", not_shown.join(", ")));
    }
    state
}

/// What the window's title says of the page at `host`: whether what it is
/// made of was checked.
pub fn title(light: &Light, host: &str, page_title: &str) -> String {
    // The page in the window is this program's refusal: nothing of the
    // host's is shown.
    if light.refused_host(host) && !light.verified_host(host) {
        return format!("{host} · light: NOT SHOWN, the network publishes nothing to check it against");
    }
    // What was refused before unverified pages were turned on is shown
    // since (on the next load), and is then named as let through.
    let not_shown = if light.shows_unverified() { Vec::new() } else { light.not_shown() };
    let state = title_state(light.verified_host(host), light.status().crash_tolerant, &light.on_the_providers_word(), &not_shown);
    let page: String = page_title.chars().filter(|c| !c.is_control()).take(60).collect();
    if page.is_empty() {
        format!("{host} · {state}")
    } else {
        format!("{host} · {state} — {page}")
    }
}

#[cfg(test)]
mod tests {
    use super::title_state;

    #[test]
    fn the_title_names_what_was_let_through() {
        assert_eq!(title_state(true, false, &[], &[]), "light: files verified");
        assert_eq!(title_state(true, true, &[], &[]), "light: files verified, on one producer's signature");
        assert_eq!(title_state(true, true, &["common-api".to_string(), "supervisor".to_string()], &[]), "light: files verified, on one producer's signature; UNVERIFIED, on the provider's word: common-api, supervisor");
        assert_eq!(title_state(true, false, &[], &["common-api".to_string(), "supervisor".to_string()]), "light: files verified; NOT SHOWN, nothing to check against: common-api, supervisor");
        assert_eq!(title_state(false, true, &["common-api".to_string()], &["x".to_string()]), "light: UNVERIFIED, on the provider's word");
    }
}

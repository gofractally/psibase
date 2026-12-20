//! More than one network in one home (gofractally/psibase#2449).
//!
//! `session.json` stays what it was: the home's own network and who is
//! signed in there (what `clpsi` alone opens, what the broker process
//! serves). A person's accounts on OTHER networks are kept beside it:
//!
//! ```text
//! networks/<address>.json     a session on another network: the same record as session.json (0600)
//! networks/sent-to.json       the networks the person said yes to sending to, by the network sent from
//! ```
//!
//! A network is named by its ADDRESS, as a person types it after the `@`
//! of `bob@closed.localhost`: the host, and the port where it is not 443
//! (`closed.localhost:8843`). Its node is `https://<address>`.
//!
//! The keys are the vault's, as before: one vault for the home, each
//! session names its key. Nothing new is kept at rest.

use crate::config::{write_private, Home, Session};
use anyhow::{anyhow, bail, Result};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A session of this home: the home's own, or one beside it.
#[derive(Debug, Clone)]
pub struct Place {
    /// The network's address: `open.localhost:8841`.
    pub address: String,
    pub session: Session,
    /// The home's own session (`session.json`).
    pub home: bool,
}

impl Place {
    pub fn user(&self) -> &str {
        self.session.user.as_deref().unwrap_or_default()
    }
}

/// Why `address` is not a network's address, if it is not: a domain name
/// in lower case with an optional port, as the list of outside hosts
/// takes one.
pub fn fault(address: &str) -> Option<&'static str> {
    crate::outside::host_fault(address).map(|_| "a network is named by its address: a domain name in lower case, with a port where it has one (closed.localhost:8843)")
}

/// The address of the network a node's URL is of: its host, and its port
/// where the URL names one.
pub fn address_of(api: &str) -> String {
    match url::Url::parse(api) {
        Ok(url) => match (url.domain(), url.port()) {
            (Some(host), Some(port)) => format!("{host}:{port}"),
            (Some(host), None) => host.to_string(),
            _ => String::new(),
        },
        Err(_) => String::new(),
    }
}

/// The node of a network named by its address.
pub fn api_of(address: &str) -> String {
    format!("https://{address}")
}

/// `name@network`, as a person writes who receives: the account and the
/// network's address (lower case).
pub fn name_at(text: &str) -> Result<(String, String)> {
    let (name, network) = text
        .trim()
        .split_once('@')
        .ok_or_else(|| anyhow!("write it as name@network, as in bob@closed.localhost"))?;
    let (name, network) = (name.trim().to_string(), network.trim().to_lowercase());
    if psibase::AccountNumber::from_exact(&name).is_err() || name.is_empty() {
        bail!("`{name}` is not an account name");
    }
    if let Some(why) = fault(&network) {
        bail!("`{network}`: {why}");
    }
    Ok((name, network))
}

fn file(home: &Home, address: &str) -> PathBuf {
    // (A colon is not a character for a file's name everywhere.)
    home.path("networks")
        .join(format!("{}.json", address.replace(':', "_")))
}

/// A SIDE SESSION WHOSE USER IS NOT AN ACCOUNT'S NAME IS NOT USED, as the
/// home's own is not ([`Session::read`]): its file `path` is removed, as
/// `clpsi logout --network` removes it. What is to be said of that; it is
/// said once, since the file is gone. None: the session is one to use.
fn dropped(path: &Path, session: &Session) -> Option<String> {
    if !session.names_no_account() {
        return None;
    }
    let _ = std::fs::remove_file(path);
    Some(format!(
        "signed out of {}: {}",
        session.api.as_deref().map(address_of).unwrap_or_default(),
        crate::config::NAMED_BY_NUMBER
    ))
}

/// The session beside the home's own for the network at `address`.
pub fn side(home: &Home, address: &str) -> Option<Session> {
    let path = file(home, address);
    let session: Session = serde_json::from_slice(&std::fs::read(&path).ok()?).ok()?;
    if session.api.as_deref().map(address_of).as_deref() != Some(address) {
        return None;
    }
    if let Some(said) = dropped(&path, &session) {
        eprintln!("{said}");
        return None;
    }
    Some(session)
}

pub fn save_side(home: &Home, address: &str, session: &Session) -> Result<()> {
    write_private(&file(home, address), &serde_json::to_vec_pretty(session)?)
}

/// Forgets the session beside the home's own for `address`: what it was.
pub fn remove_side(home: &Home, address: &str) -> Option<Session> {
    let session = side(home, address)?;
    std::fs::remove_file(file(home, address)).ok()?;
    Some(session)
}

/// Every session of this home somebody is signed in to: the home's own
/// first, then the others by address.
pub fn signed_in(home: &Home) -> Vec<Place> {
    let mut places = Vec::new();
    let own = Session::load(home);
    if let (Some(api), Some(_)) = (&own.api, &own.user) {
        places.push(Place {
            address: address_of(api),
            session: own,
            home: true,
        });
    }
    let mut sides = Vec::new();
    if let Ok(entries) = std::fs::read_dir(home.path("networks")) {
        for entry in entries.flatten() {
            let Ok(bytes) = std::fs::read(entry.path()) else {
                continue;
            };
            let Ok(session) = serde_json::from_slice::<Session>(&bytes) else {
                continue;
            };
            let (Some(api), Some(_)) = (&session.api, &session.user) else {
                continue;
            };
            let address = address_of(api);
            // (The file is the address's own: a copy under another name is nobody's.)
            if entry.path() == file(home, &address)
                && !places.iter().any(|place: &Place| place.address == address)
            {
                if let Some(said) = dropped(&entry.path(), &session) {
                    eprintln!("{said}");
                    continue;
                }
                sides.push(Place {
                    address,
                    session,
                    home: false,
                });
            }
        }
    }
    sides.sort_by(|a, b| a.address.cmp(&b.address));
    places.extend(sides);
    places
}

/// The session signed in on the network at `address`, if there is one.
pub fn on(home: &Home, address: &str) -> Option<Place> {
    signed_in(home)
        .into_iter()
        .find(|place| place.address == address)
}

/// `clpsi whoami`: one line for each network, the home's own first.
pub fn whoami(home: &Home) -> Vec<String> {
    let own = Session::load(home);
    let places = signed_in(home);
    let mut lines = Vec::new();
    match (&own.user, &own.api) {
        (Some(user), Some(api)) => lines.push(format!("{user} on {api}")),
        (None, Some(api)) => lines.push(format!("nobody on {api}")),
        _ if places.is_empty() => lines.push("not signed in anywhere".to_string()),
        _ => {}
    }
    for place in places.iter().filter(|place| !place.home) {
        lines.push(format!(
            "{} on {}",
            place.user(),
            place.session.api.as_deref().unwrap_or_default()
        ));
    }
    lines
}

/// What to say where nobody is signed in on `address`: the two commands
/// that sign in there, and the networks this terminal is signed in on.
pub fn how_to_sign_in(home: &Home, address: &str) -> String {
    let known: Vec<String> = signed_in(home)
        .iter()
        .map(|place| format!("{} on {}", place.user(), place.address))
        .collect();
    let known = match known.is_empty() {
        true => "This terminal is signed in nowhere.".to_string(),
        false => format!("This terminal is signed in as {}.", known.join(", ")),
    };
    format!(
        "{known}\nTo sign in on {address} with your account there:\n  clpsi key import <your key file> --name <key name>\n  clpsi login <account> --network {address} --key <key name>"
    )
}

/// `login --network` with a key's name the vault does not have.
pub fn no_key_here(account: &str, key: &str, network: &str) -> String {
    format!(
        "this terminal holds no key named `{key}`. An account made in the browser signs in with a passkey, which a terminal cannot use: \
         the terminal needs a key of the account's.\n  clpsi key import <your key file> --name {key}\n  clpsi login {account} --network {network} --key {key}"
    )
}

/// `login --network` with a key the network does not take for the account.
pub fn key_not_the_accounts(account: &str, key: &str, network: &str) -> String {
    format!(
        "{network} does not take the key `{key}` for {account}. An account made in the browser signs in with a passkey, which a terminal cannot use: \
         the terminal needs a key of the account's.\n  clpsi key import <the account's key file> --name <key name>\n  clpsi login {account} --network {network} --key <key name>"
    )
}

/// The networks the person said yes to sending to, for each network sent
/// from: clpsi's own record of its own question, asked once for each.
pub struct SentTo(PathBuf);

impl SentTo {
    pub fn of(home: &Home) -> SentTo {
        SentTo(home.path("networks/sent-to.json"))
    }
    fn read(&self) -> BTreeMap<String, Vec<String>> {
        std::fs::read(&self.0)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }
    pub fn has(&self, from: &str, to: &str) -> bool {
        self.read()
            .get(from)
            .is_some_and(|list| list.iter().any(|address| address == to))
    }
    pub fn add(&self, from: &str, to: &str) -> Result<()> {
        let mut all = self.read();
        let list = all.entry(from.to_string()).or_default();
        if !list.iter().any(|address| address == to) {
            list.push(to.to_string());
        }
        write_private(&self.0, &serde_json::to_vec_pretty(&all)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(name: &str) -> Home {
        let dir =
            std::env::temp_dir().join(format!("clpsi-networks-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Home(dir)
    }

    fn session(api: &str, user: &str) -> Session {
        Session {
            api: Some(api.to_string()),
            user: Some(user.to_string()),
            key: Some(user.to_string()),
            ..Session::default()
        }
    }

    #[test]
    fn a_network_is_named_by_its_address() {
        assert_eq!(
            address_of("https://closed.localhost:8843"),
            "closed.localhost:8843"
        );
        assert_eq!(address_of("https://psibase.example/"), "psibase.example");
        assert_eq!(
            api_of("closed.localhost:8843"),
            "https://closed.localhost:8843"
        );
        assert_eq!(
            name_at(" bob@Closed.localhost:8843 ").unwrap(),
            ("bob".to_string(), "closed.localhost:8843".to_string())
        );
        assert!(name_at("bob").is_err());
        assert!(name_at("Bob Smith@closed.localhost").is_err());
        assert!(name_at("bob@closed").is_err());
        assert!(name_at("bob@10.0.0.1").is_err());
        assert!(name_at("bob@closed.localhost/x").is_err());
    }

    #[test]
    fn a_side_session_that_names_its_account_by_number_is_removed_and_one_by_name_stays() {
        // tkbznonku's number's text, as `clpsi login '#lahl5g6q6hxia' --key k1 --network ...` kept it.
        let home = home("side-by-number");
        let (by_number, by_name) = ("closed.localhost:8843", "third.example");
        save_side(
            &home,
            by_number,
            &session("https://closed.localhost:8843", "#lahl5g6q6hxia"),
        )
        .unwrap();
        save_side(
            &home,
            by_name,
            &session("https://third.example", "tkbznonku"),
        )
        .unwrap();
        // What is said of each, when it is met:
        let kept = |address: &str| {
            let path = file(&home, address);
            serde_json::from_slice::<Session>(&std::fs::read(&path).unwrap()).unwrap()
        };
        assert_eq!(dropped(&file(&home, by_name), &kept(by_name)), None);
        assert!(file(&home, by_name).exists());
        assert_eq!(
            dropped(&file(&home, by_number), &kept(by_number)).as_deref(),
            Some("signed out of closed.localhost:8843: the kept session named its account by number; sign in with the account's name")
        );
        assert!(!file(&home, by_number).exists(), "the file is still there");
        // And met by the two readers themselves:
        save_side(
            &home,
            by_number,
            &session("https://closed.localhost:8843", "#lahl5g6q6hxia"),
        )
        .unwrap();
        let places = signed_in(&home);
        let named: Vec<(&str, &str)> = places
            .iter()
            .map(|place| (place.address.as_str(), place.user()))
            .collect();
        assert_eq!(named, [("third.example", "tkbznonku")]);
        assert!(!file(&home, by_number).exists(), "the file is still there");
        save_side(
            &home,
            by_number,
            &session("https://closed.localhost:8843", "#lahl5g6q6hxia"),
        )
        .unwrap();
        assert!(side(&home, by_number).is_none());
        assert!(!file(&home, by_number).exists(), "the file is still there");
        assert_eq!(
            side(&home, by_name)
                .and_then(|session| session.user)
                .as_deref(),
            Some("tkbznonku")
        );
        let _ = std::fs::remove_dir_all(&home.0);
    }

    #[test]
    fn sessions_are_kept_side_by_side_and_the_homes_own_is_untouched() {
        let home = home("side");
        session("https://open.localhost:8841", "alice")
            .save(&home)
            .unwrap();
        save_side(
            &home,
            "closed.localhost:8843",
            &session("https://closed.localhost:8843", "alicia"),
        )
        .unwrap();
        save_side(
            &home,
            "third.example",
            &session("https://third.example", "al"),
        )
        .unwrap();
        let places = signed_in(&home);
        let named: Vec<(&str, &str, bool)> = places
            .iter()
            .map(|place| (place.address.as_str(), place.user(), place.home))
            .collect();
        assert_eq!(
            named,
            [
                ("open.localhost:8841", "alice", true),
                ("closed.localhost:8843", "alicia", false),
                ("third.example", "al", false)
            ]
        );
        assert_eq!(
            whoami(&home),
            [
                "alice on https://open.localhost:8841",
                "alicia on https://closed.localhost:8843",
                "al on https://third.example"
            ]
        );
        assert_eq!(on(&home, "closed.localhost:8843").unwrap().user(), "alicia");
        // (The address is exact: the port is part of it.)
        assert!(on(&home, "closed.localhost").is_none());
        assert_eq!(Session::load(&home).user.as_deref(), Some("alice"));
        // Signed out there: the home's own stays.
        assert_eq!(
            remove_side(&home, "closed.localhost:8843")
                .unwrap()
                .user
                .as_deref(),
            Some("alicia")
        );
        assert!(
            on(&home, "closed.localhost:8843").is_none()
                && remove_side(&home, "closed.localhost:8843").is_none()
        );
        assert_eq!(signed_in(&home).len(), 2);
        // A file that names another network than its own name says is nobody's session.
        std::fs::copy(
            home.path("networks/third.example.json"),
            home.path("networks/evil.example.json"),
        )
        .unwrap();
        assert_eq!(signed_in(&home).len(), 2);
        assert!(side(&home, "evil.example").is_none());
        let said = how_to_sign_in(&home, "closed.localhost:8843");
        assert!(
            said.contains("alice on open.localhost:8841")
                && said.contains("clpsi login <account> --network closed.localhost:8843"),
            "{said}"
        );
        let _ = std::fs::remove_dir_all(&home.0);
    }

    #[test]
    fn nobody_signed_in_on_the_home_and_somebody_beside_it() {
        let home = home("nobody");
        assert_eq!(whoami(&home), ["not signed in anywhere"]);
        Session {
            api: Some("https://open.localhost:8841".into()),
            ..Session::default()
        }
        .save(&home)
        .unwrap();
        save_side(
            &home,
            "closed.localhost:8843",
            &session("https://closed.localhost:8843", "bob"),
        )
        .unwrap();
        assert_eq!(
            whoami(&home),
            [
                "nobody on https://open.localhost:8841",
                "bob on https://closed.localhost:8843"
            ]
        );
        assert_eq!(signed_in(&home).len(), 1);
        let _ = std::fs::remove_dir_all(&home.0);
    }

    #[test]
    fn a_yes_is_for_one_network_sent_from_one_network() {
        let home = home("yes");
        let yes = SentTo::of(&home);
        assert!(!yes.has("open.localhost", "closed.localhost"));
        yes.add("open.localhost", "closed.localhost").unwrap();
        yes.add("open.localhost", "closed.localhost").unwrap();
        assert!(yes.has("open.localhost", "closed.localhost"));
        assert!(
            !yes.has("closed.localhost", "open.localhost")
                && !yes.has("open.localhost", "third.example")
        );
        let _ = std::fs::remove_dir_all(&home.0);
    }
}

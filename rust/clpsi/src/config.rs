//! What clpsi keeps on this device, under `~/.clpsi` (or `$CLPSI_HOME`):
//!
//! ```text
//! session.json                          which node, which network, who is signed in, the token
//! keys/<name>.key                       the vault's keys, each encrypted under the passphrase (0600)
//! passphrases/<name>                    the passphrase clpsi made for a key, where no Keychain keeps it (0600 in 0700; `keep.rs`)
//! cache/<sha256>.wasm                   modules fetched from apps' sites
//! <chain id>/<user>/<service>/tables    a client plugin's kept tables, of both buckets (0600)
//! ```

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Home(pub PathBuf);

impl Home {
    pub fn locate() -> Result<Home> {
        let dir = match std::env::var_os("CLPSI_HOME") {
            Some(dir) => PathBuf::from(dir),
            None => PathBuf::from(std::env::var_os("HOME").context("no $HOME")?).join(".clpsi"),
        };
        Ok(Home(dir))
    }

    pub fn path(&self, relative: impl AsRef<Path>) -> PathBuf {
        self.0.join(relative)
    }

    /// A user's directory on this home, for a network: their plugins'
    /// tables, their lock, their broker process's socket.
    pub fn user_dir(&self, chain: &str, user: &str) -> PathBuf {
        let user = if user.is_empty() { "-" } else { user };
        self.0.join(chain.to_ascii_lowercase()).join(user)
    }

    /// Where a client plugin's kept tables are, of both buckets (`local`
    /// and `shared`): one file, where they were before tables said one.
    pub fn tables(&self, chain: &str, user: &str, service: &str) -> PathBuf {
        let user = if user.is_empty() { "-" } else { user };
        self.0
            .join(chain.to_ascii_lowercase())
            .join(user)
            .join(service)
            .join("tables")
    }
}

/// Writes a file only its owner can read, whole or not at all.
pub fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().context("a file has a directory")?;
    fs::create_dir_all(dir)?;
    let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
    let temp = path.with_extension("tmp");
    {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    fs::rename(&temp, path)?;
    Ok(())
}

/// Which node, and who is signed in there. One session at a time: signing in
/// as somebody else, or to another network, replaces it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Session {
    /// The node's address: `https://psibase.example`.
    pub api: Option<String>,
    /// `unix:/path/to/socket`, to reach the node through a local socket.
    pub proxy: Option<String>,
    /// A certificate authority to trust besides the system's (a development chain's): the directory that holds
    /// its `ca.pem`, or a PEM file, as `--ca` was given.
    pub ca: Option<String>,
    /// The network: its chain id, in hex.
    pub chain: Option<String>,
    pub user: Option<String>,
    /// The bearer token the node gave at sign-in.
    pub token: Option<String>,
    /// The name of the user's key in the vault.
    pub key: Option<String>,
}

impl Session {
    /// The home's kept session.
    ///
    /// A SESSION WHOSE USER IS NOT AN ACCOUNT'S NAME IS NOBODY'S. A sign-in
    /// takes an account's name and nothing else, and this file is one
    /// anybody can write by hand: a user that is the text of an account's
    /// number (`#...`) would make that one account two users on this
    /// terminal, the name's and the number's. Such a session is read as
    /// not signed in: no user, no token, no key; its network and its chain
    /// as they are written. The file is left as it is, and nothing is said.
    pub fn load(home: &Home) -> Session {
        let mut session: Session = fs::read(home.path("session.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        if session.names_no_account() {
            session.user = None;
            session.token = None;
            session.key = None;
        }
        session
    }

    /// Whether somebody is signed in under a text that is no account's name.
    pub fn names_no_account(&self) -> bool {
        self.user
            .as_deref()
            .is_some_and(|user| user.parse::<psibase::AccountName>().is_err())
    }

    /// Writes the home's session, AND TELLS THE HOME'S BROKER PROCESSES
    /// THAT IT WAS WRITTEN ([`crate::brokerd::session_written`]). Every
    /// writer of the file goes through here (`clpsi login`, `logout`, a
    /// terminal's own process after a sign-in or a sign-out), so none
    /// forgets to: the terminals of a broker process show a change made
    /// elsewhere at once, and nobody reads this file on a clock.
    pub fn save(&self, home: &Home) -> Result<()> {
        write_private(
            &home.path("session.json"),
            &serde_json::to_vec_pretty(self)?,
        )?;
        crate::brokerd::session_written(home);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(name: &str) -> Home {
        let dir =
            std::env::temp_dir().join(format!("clpsi-config-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Home(dir)
    }

    /// A session.json as it is after a sign-in as `user`: what was loaded from it.
    fn kept(home: &Home, user: &str) -> Session {
        let bytes = format!(
            r#"{{"api":"https://localhost:1","proxy":null,"ca":null,"chain":"c0ffee","user":"{user}","token":"a-token","key":"k1"}}"#
        );
        fs::write(home.path("session.json"), bytes).unwrap();
        Session::load(home)
    }

    #[test]
    fn a_kept_session_whose_user_is_no_accounts_name_is_read_as_not_signed_in() {
        let home = home("by-number");
        // By name: loaded as it is.
        let session = kept(&home, "tkbznonku");
        assert_eq!(
            (
                session.user.as_deref(),
                session.token.as_deref(),
                session.key.as_deref()
            ),
            (Some("tkbznonku"), Some("a-token"), Some("k1"))
        );
        // By the text of tkbznonku's number, written by hand: nobody, with
        // no token and no key; the network and the chain as written.
        let session = kept(&home, "#lahl5g6q6hxia");
        assert_eq!(
            (session.user, session.token, session.key),
            (None, None, None)
        );
        assert_eq!(
            (session.api.as_deref(), session.chain.as_deref()),
            (Some("https://localhost:1"), Some("c0ffee"))
        );
        let _ = fs::remove_dir_all(&home.0);
    }
}

//! What clpsi keeps on this device, under `~/.clpsi` (or `$CLPSI_HOME`):
//!
//! ```text
//! session.json                          which node, which network, who is signed in, the token
//! keys/<name>.key                       the vault's keys, each encrypted under the passphrase (0600)
//! passphrases/<name>                    the passphrase clpsi made for a key, where no Keychain keeps it (0600 in 0700; `keep.rs`)
//! cache/<sha256>.wasm                   modules fetched from apps' sites
//! <chain id>/<user>/<service>/tables    a client plugin's persistent tables (0600)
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

    /// Where a client plugin's persistent tables are kept.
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

/// Why a kept session was dropped ([`Session::load`]).
pub const NAMED_BY_NUMBER: &str =
    "the kept session named its account by number; sign in with the account's name";

impl Session {
    /// The home's kept session. Says, on the error stream, what
    /// [`Session::read`] has to say.
    pub fn load(home: &Home) -> Session {
        let (session, said) = Session::read(home);
        if let Some(said) = said {
            eprintln!("{said}");
        }
        session
    }

    /// The home's kept session, and what is to be said of it.
    ///
    /// A SESSION WHOSE USER IS NOT AN ACCOUNT'S NAME IS NOT USED. An
    /// earlier clpsi took the text of an account's number at `clpsi login`
    /// (`#...`) and kept that text as the user, so that one account was
    /// two users on this terminal: the name's and the number's. Such a
    /// session is dropped as a sign-out drops one (the user, the token and
    /// the key's name go; the home's network and chain stay), and the file
    /// is written back so: that is why it is said ONCE, by whichever
    /// command meets the file first. The name is not guessed, and nothing
    /// of the one user is moved over to the other.
    pub(crate) fn read(home: &Home) -> (Session, Option<String>) {
        let mut session: Session = fs::read(home.path("session.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        if !session.names_no_account() {
            return (session, None);
        }
        session.user = None;
        session.token = None;
        session.key = None;
        // (A home that cannot be written: dropped all the same, and said
        // again by the next command.)
        let _ = session.save(home);
        (session, Some(format!("signed out: {NAMED_BY_NUMBER}")))
    }

    /// Whether somebody is signed in under a text that is no account's name.
    pub fn names_no_account(&self) -> bool {
        self.user
            .as_deref()
            .is_some_and(|user| user.parse::<psibase::AccountName>().is_err())
    }

    pub fn save(&self, home: &Home) -> Result<()> {
        write_private(
            &home.path("session.json"),
            &serde_json::to_vec_pretty(self)?,
        )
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

    /// A session.json as a clpsi wrote it after a sign-in as `user`.
    fn kept(home: &Home, user: &str) -> Vec<u8> {
        let bytes = format!(
            r#"{{"api":"https://localhost:1","proxy":null,"ca":null,"chain":"c0ffee","user":"{user}","token":"a-token","key":"k1"}}"#
        )
        .into_bytes();
        fs::write(home.path("session.json"), &bytes).unwrap();
        bytes
    }

    #[test]
    fn a_kept_session_that_names_its_account_by_number_is_dropped_and_that_is_said_once() {
        // tkbznonku's number's text, as `clpsi login '#lahl5g6q6hxia' --key k1` kept it.
        let home = home("by-number");
        kept(&home, "#lahl5g6q6hxia");
        let (session, said) = Session::read(&home);
        assert_eq!(
            said.as_deref(),
            Some("signed out: the kept session named its account by number; sign in with the account's name")
        );
        // Signed out as after `clpsi logout`: nobody, no token, no key; the network and the chain stay.
        assert_eq!(
            (session.user, session.token, session.key),
            (None, None, None)
        );
        assert_eq!(
            (session.api.as_deref(), session.chain.as_deref()),
            (Some("https://localhost:1"), Some("c0ffee"))
        );
        // The file says so too, and so the next command has nothing to say.
        let (again, said) = Session::read(&home);
        assert_eq!(said, None, "said a second time");
        assert_eq!(
            (again.user, again.token, again.key, again.api.as_deref()),
            (None, None, None, Some("https://localhost:1"))
        );
        assert_eq!(Session::load(&home).user, None);
        let _ = fs::remove_dir_all(&home.0);
    }

    #[test]
    fn a_kept_session_that_names_its_account_by_name_is_loaded_as_it_is() {
        let home = home("by-name");
        let written = kept(&home, "tkbznonku");
        let (session, said) = Session::read(&home);
        assert_eq!(said, None);
        assert_eq!(
            (
                session.user.as_deref(),
                session.token.as_deref(),
                session.key.as_deref()
            ),
            (Some("tkbznonku"), Some("a-token"), Some("k1"))
        );
        assert_eq!(
            fs::read(home.path("session.json")).unwrap(),
            written,
            "the file was written"
        );
        let _ = fs::remove_dir_all(&home.0);
    }
}

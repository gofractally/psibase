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

/// What a test is told when it reaches for the person's own home or their
/// Keychain ([`Home::locate`], `keep::Keep::locate`).
#[cfg(test)]
pub const NO_HOME_IN_A_TEST: &str = "a test reached for the person's own clpsi home or Keychain: a test takes its home explicitly, Home(<a scratch directory>), and its passphrase store with Keep::with";

#[derive(Debug, Clone)]
pub struct Home(pub PathBuf);

impl Home {
    /// The person's own home: `$CLPSI_HOME`, or `~/.clpsi`.
    ///
    /// NEVER IN A TEST. A test takes its home explicitly, `Home(<a scratch
    /// directory>)`: built for tests, this panics instead of answering,
    /// so that a test (or code a test reaches) that forgot its home fails
    /// loudly and can never read or write the person's real one. The
    /// environment is no way round it: `$CLPSI_HOME` is not looked at.
    #[cfg(test)]
    pub fn locate() -> Result<Home> {
        panic!("{}", NO_HOME_IN_A_TEST)
    }

    #[cfg(not(test))]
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
    /// A certificate authority to trust besides the system's (a development chain's).
    pub cacert: Option<String>,
    /// The network: its chain id, in hex.
    pub chain: Option<String>,
    pub user: Option<String>,
    /// The bearer token the node gave at sign-in.
    pub token: Option<String>,
    /// The name of the user's key in the vault.
    pub key: Option<String>,
}

impl Session {
    pub fn load(home: &Home) -> Session {
        fs::read(home.path("session.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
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

    // FAULT CAUGHT: A TEST THAT FORGETS ITS HOME reading or writing the
    // person's own (`~/.clpsi`, or whatever `$CLPSI_HOME` names where the
    // suite happens to be run): built for tests, `Home::locate` answers
    // nobody. This is the test that forgets; it must be stopped, loudly.
    // Shown failing: with the test build's `locate` answering a directory.
    #[test]
    #[should_panic(expected = "a test takes its home explicitly")]
    fn a_test_that_forgets_its_home_is_stopped() {
        let _ = Home::locate();
    }
}

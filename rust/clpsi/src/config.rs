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

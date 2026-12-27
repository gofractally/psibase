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
    /// THE NUMBER OF THE SIGN-IN A PERSON MADE on this home: each one has
    /// the number after the last ([`Session::next_sign_in`]). It tells a
    /// person's sign-in from a token the host got again by itself (a quiet
    /// renewal, `driver/renewal.rs`): that changes the token and leaves
    /// the number. A sign-out leaves it too, so that the next sign-in is
    /// not taken for the one before. A file of before the number has none.
    pub sign_in: Option<u64>,
}

/// WHICH SIGN-IN a session is: on which network (the node's address and
/// the chain's id), as which account, with which key, and the number of
/// the sign-in a person made ([`Session::sign_in`]). NOT THE TOKEN: the
/// same sign-in may come to have another, and is the same session then.
/// Whoever asks "is this still the session I began with" compares this
/// and nothing else (a terminal's look at the home's file, what a renewal
/// may write to it, what a broker process takes a terminal by).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WhichSignIn {
    pub api: Option<String>,
    pub chain: Option<String>,
    pub user: Option<String>,
    pub key: Option<String>,
    pub number: Option<u64>,
}

impl std::fmt::Display for WhichSignIn {
    /// For a broker process's settings: every part, and nothing secret.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let part = |part: &Option<String>| part.clone().unwrap_or_else(|| "-".to_string());
        write!(
            f,
            "{} with the key {} on {} ({}), sign-in {}",
            part(&self.user),
            part(&self.key),
            part(&self.chain),
            part(&self.api),
            self.number
                .map_or_else(|| "-".to_string(), |number| number.to_string())
        )
    }
}

impl Session {
    /// Which sign-in this session is ([`WhichSignIn`]).
    pub fn which_sign_in(&self) -> WhichSignIn {
        WhichSignIn {
            api: self.api.clone(),
            chain: self.chain.clone(),
            user: self.user.clone(),
            key: self.key.clone(),
            number: self.sign_in,
        }
    }

    /// The number a person's sign-in on `home` takes NOW: the one after
    /// the number the home's file holds (a file with none: 1).
    pub fn next_sign_in(home: &Home) -> u64 {
        Session::load(home).sign_in.unwrap_or(0) + 1
    }

    /// A PERSON SIGNED IN: this session is that sign-in's from now on (the
    /// network `chain`, the account, the token the node gave, the key it
    /// was signed with), and it has THE NEXT NUMBER of `home`
    /// ([`Session::next_sign_in`]). The one place a sign-in is given its
    /// number: a renewal of the token never comes here. Nothing is
    /// written: whoever keeps the session saves it.
    pub fn signed_in(&mut self, home: &Home, chain: &str, account: &str, token: &str, key: &str) {
        self.chain = Some(chain.to_string());
        self.user = Some(account.to_string());
        self.token = Some(token.to_string());
        self.key = Some(key.to_string());
        self.sign_in = Some(Session::next_sign_in(home));
    }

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
    ///
    /// THE NUMBER OF THE SIGN-IN NEVER GOES BACK ([`Session::sign_in`]):
    /// what is written is the higher of this session's and the file's. A
    /// writer that knows no number (a sign-out, a session made for another
    /// network) leaves the file's as it is, and only a person's sign-in,
    /// which takes the next one ([`Session::next_sign_in`]), raises it.
    pub fn save(&self, home: &Home) -> Result<()> {
        let written = Session {
            sign_in: self.sign_in.max(Session::load(home).sign_in),
            ..self.clone()
        };
        write_private(
            &home.path("session.json"),
            &serde_json::to_vec_pretty(&written)?,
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

    /// A PERSON'S SIGN-IN HAS THE NEXT NUMBER, AND THE NUMBER OF THE
    /// HOME'S SIGN-INS NEVER GOES BACK, WHOEVER WRITES THE FILE. A person's
    /// sign-in on a home whose file has no number is the first. A sign-out
    /// written by a process that knows no number (a session it made for
    /// another network; a file it read before the number was there) leaves
    /// the file's number as it was, so the next person's sign-in has the
    /// number after it, and no terminal that still holds the first takes
    /// the second for the same. THE FAULTS: a sign-in that takes no
    /// number; a writer without the number that wipes it, so that the next
    /// sign-in is 1 again.
    #[test]
    fn the_number_of_a_persons_sign_in_is_kept_by_every_writer_and_the_next_is_above_it() {
        let home = home("sign-in-number");
        let mut session = kept(&home, "alice");
        session.signed_in(&home, "c0ffee", "alice", "a-token", "k1");
        session.save(&home).unwrap();
        let first = Session::load(&home).sign_in;
        Session {
            api: session.api.clone(),
            ..Session::default()
        }
        .save(&home)
        .unwrap();
        let signed_out = Session::load(&home);
        let mut again = Session::default();
        again.signed_in(&home, "c0ffee", "alice", "another-token", "k1");
        let _ = fs::remove_dir_all(&home.0);
        assert_eq!(
            (first, signed_out.user, signed_out.sign_in, again.sign_in),
            (Some(1), None, Some(1), Some(2))
        );
    }
}

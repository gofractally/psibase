//! Signing in: the client's own screen.
//!
//! Signing in belongs to the host, as the supervisor's sign-in pages do on
//! the web: no app's view draws it, and no module sees a key, a key file's
//! path or a passphrase. A view only asks for it (`term::client().sign_in`).
//! The screen is drawn in the view's region, under clpsi's frame.
//!
//! The ways in, in the order shown:
//! 1. **Sign in with your browser** (accounts made with a passkey): the
//!    hand-off of the account's key from the browser. NOT BUILT HERE: it
//!    is the one function [`SignIn::browser`], which says so.
//! 2. **An account whose key is in this terminal's vault**: its passphrase
//!    if the key is locked, then the node is asked.
//! 3. **I have a key file**: the account's name, the file (a PEM file, or
//!    a file holding a secp256k1 key in WIF) and a passphrase to keep it
//!    under.
//!
//! Whether a key is the account's is the node's to say: clpsi asks it for
//! a token for a sign-in that key signs ([`crate::driver::Driver::try_sign_in`])
//! and puts its refusal in plain words ([`plainly`]). A key taken in from
//! a file that turns out not to be the account's is put aside again.

use crate::vaultd::VaultClient;
use psibase_client_plugin::term::{self, Key};
use std::sync::Mutex;

/// The app to open in the session that follows a sign-in.
static THEN: Mutex<Option<String>> = Mutex::new(None);

pub fn take_then() -> Option<String> {
    THEN.lock().unwrap().take()
}

/// A sign-in to try: the terminal's loop asks the node (it waits for the
/// network) and says how it went ([`SignIn::failed`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    pub account: String,
    /// The key's name in the vault. It is unlocked.
    pub key: String,
    /// The key was taken in from a file for this attempt.
    pub imported: bool,
}

enum Stage {
    Menu,
    Passphrase { account: String, typed: String },
    /// Account, file, passphrase; and which is typed into.
    KeyFile { fields: [String; 3], focus: usize },
    Working(Attempt),
}

pub struct SignIn {
    accounts: Vec<String>,
    user: String,
    then: String,
    stage: Stage,
    selected: usize,
    message: String,
    pub attempt: Option<Attempt>,
}

/// What a key came to.
pub enum Step {
    Stay,
    /// Back to where the user was.
    Leave,
}

const BROWSER: &str = "Sign in with your browser   (accounts made with a passkey)";
const KEY_FILE: &str = "I have a key file";

impl SignIn {
    pub fn new(user: &str, accounts: Vec<String>, then: &str) -> SignIn {
        SignIn {
            accounts: accounts.into_iter().filter(|a| a != user).collect(),
            user: user.to_string(),
            then: then.to_string(),
            stage: Stage::Menu,
            selected: 0,
            message: String::new(),
            attempt: None,
        }
    }

    fn entries(&self) -> Vec<String> {
        let mut entries = vec![BROWSER.to_string()];
        entries.extend(self.accounts.iter().map(|a| format!("{a:<14} its key is in this terminal's vault")));
        entries.push(KEY_FILE.to_string());
        entries
    }

    /// THE BROWSER HAND-OFF GOES HERE. The account's key comes from the
    /// browser where the account was made with a passkey (the design
    /// page: "Signing in to the terminal client through the browser").
    /// Whatever it does, it ends as the other ways do: with the key in
    /// the vault, unlocked, and [`SignIn::attempt`] set.
    fn browser(&mut self, _vault: &VaultClient) {
        self.message =
            "Signing in through the browser is not built yet. Meanwhile: export the account's key in the browser and use \"I have a key file\".".to_string();
    }

    fn try_with(&mut self, attempt: Attempt) {
        self.message = format!("Asking the network whether this key is {}'s…", attempt.account);
        self.attempt = Some(attempt.clone());
        self.stage = Stage::Working(attempt);
    }

    /// The node took the sign-in: the session ends and the next is that
    /// account's.
    pub fn succeeded(&mut self) {
        if !self.then.is_empty() {
            *THEN.lock().unwrap() = Some(self.then.clone());
        }
    }

    /// The node refused (or could not be asked): said, and back to the list.
    pub fn failed(&mut self, error: String, vault: &VaultClient) {
        if let Stage::Working(attempt) = &self.stage {
            if attempt.imported {
                // Not that account's key: it does not stay under its name.
                let _ = vault.put_aside(&attempt.key);
                self.accounts.retain(|a| *a != attempt.key);
            }
        }
        self.message = error;
        self.stage = Stage::Menu;
    }

    pub fn key(&mut self, key: &Key, vault: &VaultClient) -> Step {
        let code = key.code.as_str();
        let typed = |text: &mut String| match code {
            "Backspace" => {
                text.pop();
            }
            c if c.chars().count() == 1 && !key.ctrl => text.push_str(c),
            _ => {}
        };
        match &mut self.stage {
            Stage::Working(_) => {}
            Stage::Menu => {
                let entries = self.entries();
                match code {
                    "Esc" | "q" => return Step::Leave,
                    "Up" | "k" => self.selected = self.selected.saturating_sub(1),
                    "Down" | "j" => self.selected = (self.selected + 1).min(entries.len() - 1),
                    "Enter" => {
                        self.message.clear();
                        if self.selected == 0 {
                            self.browser(vault);
                        } else if self.selected == entries.len() - 1 {
                            self.stage = Stage::KeyFile { fields: Default::default(), focus: 0 };
                        } else {
                            let account = self.accounts[self.selected - 1].clone();
                            if vault.is_unlocked(&account) {
                                self.try_with(Attempt { account: account.clone(), key: account, imported: false });
                            } else {
                                self.stage = Stage::Passphrase { account, typed: String::new() };
                            }
                        }
                    }
                    _ => {}
                }
            }
            Stage::Passphrase { account, typed: text } => match code {
                "Esc" => self.stage = Stage::Menu,
                "Enter" => {
                    let account = account.clone();
                    match vault.unlock(&account, text) {
                        Ok(()) => self.try_with(Attempt { account: account.clone(), key: account, imported: false }),
                        Err(error) => {
                            self.message = format!("{error:#}. Try again, or Esc.");
                            self.stage = Stage::Passphrase { account, typed: String::new() };
                        }
                    }
                }
                _ => typed(text),
            },
            Stage::KeyFile { fields, focus } => match code {
                "Esc" => self.stage = Stage::Menu,
                "Tab" | "Down" => *focus = (*focus + 1) % 3,
                "BackTab" | "Up" => *focus = (*focus + 2) % 3,
                "Enter" if *focus < 2 => *focus += 1,
                "Enter" => {
                    let [account, path, passphrase] = fields.clone();
                    let (account, path) = (account.trim().to_string(), path.trim().to_string());
                    match take_in(vault, &account, &path, &passphrase) {
                        Ok(()) => {
                            self.accounts.push(account.clone());
                            self.try_with(Attempt { account: account.clone(), key: account, imported: true });
                        }
                        Err(error) => self.message = format!("{error:#}"),
                    }
                }
                _ => typed(&mut fields[*focus]),
            },
        }
        Step::Stay
    }

    pub fn hint(&self) -> &'static str {
        match self.stage {
            Stage::Menu => "↑↓ and Enter: choose   Esc back",
            Stage::Passphrase { .. } => "Enter: unlock and sign in   Esc back",
            Stage::KeyFile { .. } => "Tab next field   Enter next, and on the last: sign in   Esc back",
            Stage::Working(_) => "asking the network…",
        }
    }

    /// The screen, as a frame for the view's region.
    pub fn frame(&self, cols: u16, rows: u16) -> term::Frame {
        let mut runs = Vec::new();
        let mut cursor = None;
        let mut line = |y: u16, text: String, fg: term::Color, style: u16| runs.push(term::Run { x: 2, y, text, fg, bg: 0, style });
        line(1, "Sign in".to_string(), 15, term::style::BOLD);
        let who = match self.user.is_empty() {
            true => "Nobody is signed in at this terminal.".to_string(),
            false => format!("{} is signed in at this terminal; signing in as another account ends that session.", self.user),
        };
        line(2, who, 9, 0);
        let mut y = 4;
        match &self.stage {
            Stage::Menu | Stage::Working(_) => {
                for (i, entry) in self.entries().into_iter().enumerate() {
                    let mark = if i == self.selected { "▸" } else { " " };
                    line(y, format!("{mark} {entry}"), 0, if i == self.selected { term::style::BOLD } else { 0 });
                    y += 1;
                }
                y += 1;
                line(y, "A key never leaves this terminal's vault; no app sees it, or your passphrase.".to_string(), 9, 0);
            }
            Stage::Passphrase { account, typed } => {
                line(y, format!("The passphrase of the key `{account}` in this terminal's vault:"), 0, 0);
                let stars = "•".repeat(typed.chars().count());
                cursor = Some((4 + stars.chars().count() as u16, y + 1));
                line(y + 1, format!("  {stars}"), 0, 0);
                y += 2;
            }
            Stage::KeyFile { fields, focus } => {
                line(y, "A key file: a PEM file, or a file holding a secp256k1 key in WIF.".to_string(), 0, 0);
                let labels = ["Account   ", "Key file  ", "Passphrase"];
                for (i, label) in labels.iter().enumerate() {
                    let shown = if i == 2 { "•".repeat(fields[i].chars().count()) } else { fields[i].clone() };
                    if i == *focus {
                        cursor = Some((2 + 12 + shown.chars().count() as u16, y + 2 + i as u16));
                    }
                    line(y + 2 + i as u16, format!("{label}  {shown}"), 0, if i == *focus { term::style::BOLD } else { 0 });
                }
                line(y + 6, "The passphrase is a new one: the key is kept in the vault under it.".to_string(), 9, 0);
                y += 7;
            }
        }
        if !self.message.is_empty() {
            line(y + 2, self.message.clone(), 11, 0);
        }
        term::Frame { cols, rows, runs, cursor }
    }
}

/// Takes a key file into the vault under the account's name.
fn take_in(vault: &VaultClient, account: &str, path: &str, passphrase: &str) -> anyhow::Result<()> {
    use anyhow::{anyhow, Context};
    if psibase::AccountNumber::from_exact(account).is_err() || account.is_empty() {
        return Err(anyhow!("`{account}` is not an account name"));
    }
    if vault.names().unwrap_or_default().iter().any(|name| name == account) {
        return Err(anyhow!("A key named `{account}` is in the vault already: choose it in the list (Esc)."));
    }
    if passphrase.is_empty() {
        return Err(anyhow!("A passphrase to keep the key under is needed."));
    }
    let file = match path.strip_prefix("~/") {
        Some(rest) => std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(rest),
        None => std::path::PathBuf::from(path),
    };
    let text = std::fs::read_to_string(&file).with_context(|| format!("{} cannot be read", file.display()))?;
    vault.import(account, &text, passphrase).map(|_| ())
}

/// The node's refusal of a sign-in, as a person is told it.
pub fn plainly(account: &str, error: &str) -> anyhow::Error {
    let lower = error.to_lowercase();
    let text = if lower.contains("unknown account") || lower.contains("does not exist") || lower.contains("not found") || lower.contains("invalid account") {
        format!("There is no account `{account}` on this network.")
    } else if lower.contains("sign-in refused") {
        format!("This key is not {account}'s key on this network. Nothing was signed in.")
    } else {
        format!("The network could not be asked: {error}")
    };
    anyhow::anyhow!("{text}")
}

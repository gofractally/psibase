//! Signing in: the client's own screen.
//!
//! Signing in belongs to the host, as the supervisor's sign-in pages do on
//! the web: no app's view draws it, and no module sees a key, a key file's
//! path or a passphrase. A view only asks for it (`term::client().sign_in`).
//! The screen is drawn in the view's region, under clpsi's frame.
//!
//! The ways in, in the order shown:
//! 1. **Sign in with your browser** (accounts made with a passkey): the
//!    hand-off of the account's key from the browser ([`crate::handoff`];
//!    the design page: "Signing in to the terminal client through the
//!    browser"). A link, a code that is its checksum, a listener on
//!    127.0.0.1 for the page's POST; and, only where that did not
//!    happen, a text to paste here.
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

use crate::handoff::{self, Listener, Offer};
use crate::vaultd::VaultClient;
use psibase_client_plugin::term::{self, Key};
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};

/// One hand-off from the browser: the one-time key, and the listener
/// while it listens.
struct Handoff {
    offer: Offer,
    listener: Option<Listener>,
    link: String,
    started: Instant,
    deadline: Instant,
    /// What the key will be kept under in the vault.
    passphrase: String,
}

fn seconds(name: &str, default: u64) -> Duration {
    Duration::from_secs(std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(default))
}

fn now_seconds() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Has the system open the link in the user's browser, if it can: the
/// link is on the screen either way. Not where nobody is at the screen
/// (`--no-browser`, the headless mode).
fn open_in_browser(link: &str) {
    if std::env::var_os("CLPSI_NO_BROWSER").is_some() {
        return;
    }
    let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let _ = std::process::Command::new(opener)
        .arg(link)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

/// The app to open in the session that follows a sign-in.
static THEN: Mutex<Option<String>> = Mutex::new(None);

pub fn take_then() -> Option<String> {
    THEN.lock().unwrap().take()
}

/// For a terminal attached to a broker process: the app its sign-in
/// screen (which ran there) said to open afterwards.
pub fn set_then(app: String) {
    *THEN.lock().unwrap() = Some(app);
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
    /// The passphrase a key from the browser will be kept under.
    Keep { typed: String },
    /// The link and the code are shown; the listener waits for the page.
    Waiting(Box<Handoff>),
    /// The page could not reach this terminal: its text is pasted here.
    Paste { handoff: Box<Handoff>, typed: String },
    Working(Attempt),
}

pub struct SignIn {
    accounts: Vec<String>,
    user: String,
    then: String,
    stage: Stage,
    selected: usize,
    message: String,
    /// The passphrase given beforehand (`$CLPSI_PASSPHRASE` of the process
    /// at the terminal): the one a key from the browser is kept under.
    given: Option<String>,
    pub attempt: Option<Attempt>,
    /// Shown because the signed-in account's key was replaced: the screen
    /// says so, and signing in again as the SAME account is what it is for.
    again: bool,
    /// The network as the frame names it, and its id.
    network: String,
    /// The root the sign-in page's link names: the network's host, with
    /// the node's port where its address has one.
    root: String,
    chain: String,
    /// The browser's tab that waits to be told how its delivery went.
    verdict: Option<mpsc::Sender<std::result::Result<(String, String), String>>>,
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
    /// The screen as it is shown when the account's key was replaced.
    pub fn again(mut self) -> SignIn {
        self.again = true;
        self
    }

    pub fn new(user: &str, accounts: Vec<String>, then: &str) -> SignIn {
        SignIn {
            accounts: accounts.into_iter().filter(|a| a != user).collect(),
            user: user.to_string(),
            then: then.to_string(),
            stage: Stage::Menu,
            selected: 0,
            message: String::new(),
            given: None,
            attempt: None,
            again: false,
            network: String::new(),
            root: String::new(),
            chain: String::new(),
            verdict: None,
        }
    }

    /// Which network this terminal is connected to: its name, and its id.
    /// `root`: the network's root as a browser names it (with the port,
    /// where the node's address has one): what the sign-in page's link is
    /// built on.
    /// The passphrase the terminal's process was given beforehand, if any.
    pub fn given(mut self, passphrase: Option<String>) -> SignIn {
        self.given = passphrase;
        self
    }

    pub fn at(mut self, root: &str) -> SignIn {
        self.root = root.to_string();
        self
    }

    pub fn on(mut self, network: &str, chain: &str) -> SignIn {
        self.network = network.to_string();
        if self.root.is_empty() {
            self.root = network.to_string();
        }
        self.chain = chain.to_string();
        self
    }

    fn entries(&self) -> Vec<String> {
        let mut entries = vec![BROWSER.to_string()];
        entries.extend(self.accounts.iter().map(|a| format!("{a:<14} its key is in this terminal's vault")));
        entries.push(KEY_FILE.to_string());
        entries
    }

    /// The browser hand-off: first the passphrase the key will be kept
    /// under (it is this terminal's, not the account's), then the link.
    fn browser(&mut self, _vault: &VaultClient) {
        match self.given.clone() {
            Some(passphrase) => self.offer(passphrase),
            None => self.stage = Stage::Keep { typed: String::new() },
        }
    }

    /// Makes the one-time key, listens on 127.0.0.1 and shows the link.
    /// Where it cannot listen, the text to paste is the way.
    fn offer(&mut self, passphrase: String) {
        let port = std::env::var("CLPSI_SIGNIN_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(0);
        let started = Instant::now();
        let deadline = started + seconds("CLPSI_SIGNIN_TIMEOUT_S", 300);
        // The nonce is made first: the listener checks it.
        let made = Offer::new(0).and_then(|mut offer| {
            // For tests only (as `clpsi sign-in --test-key`): a GIVEN
            // one-time key and nonce, so that a response can be made
            // beforehand. Refused unless the test switch is on.
            if std::env::var("CLPSI_TEST_SIGN_IN").as_deref() == Ok("1") {
                if let Ok(hex) = std::env::var("CLPSI_SIGNIN_TEST_KEY") {
                    let bytes: Vec<u8> = (0..hex.len() / 2).filter_map(|i| u8::from_str_radix(hex.get(2 * i..2 * i + 2)?, 16).ok()).collect();
                    offer.secret = p256::SecretKey::from_slice(&bytes).map_err(|_| anyhow::anyhow!("CLPSI_SIGNIN_TEST_KEY is not a P-256 key"))?;
                }
                if let Ok(nonce) = std::env::var("CLPSI_SIGNIN_TEST_NONCE") {
                    offer.nonce = handoff::unb64(&nonce)?;
                }
            }
            let listener = Listener::start(port, &offer.nonce);
            offer.port = listener.as_ref().map_or(port, |l| l.port);
            Ok((offer, listener))
        });
        let (offer, listener) = match made {
            Ok(made) => made,
            Err(error) => {
                self.message = format!("{error:#}");
                return;
            }
        };
        let link = offer.link(&self.root);
        if let Ok(path) = std::env::var("CLPSI_SIGNIN_LINK_FILE") {
            // For whoever cannot read the screen (a test's stand-in page).
            let _ = std::fs::write(&path, format!("{link}\n{}\n", offer.code()));
        }
        match listener {
            Ok(listener) => {
                open_in_browser(&link);
                self.stage = Stage::Waiting(Box::new(Handoff { offer, listener: Some(listener), link, started, deadline, passphrase }));
            }
            Err(error) => {
                // Nothing can be delivered here: the page will show its text.
                self.message = format!("{error:#} Open the address in your browser and paste the response it shows.");
                self.stage = Stage::Paste { handoff: Box::new(Handoff { offer, listener: None, link, started, deadline, passphrase }), typed: String::new() };
            }
        }
    }

    /// What time and the browser brought: a delivery to the listener, or
    /// the end of the wait. Called from the terminal's loop. `true`: the
    /// screen changed.
    pub fn poll(&mut self, vault: &VaultClient) -> bool {
        let delivery = match &self.stage {
            Stage::Waiting(handoff) | Stage::Paste { handoff, .. } => handoff.listener.as_ref().and_then(|l| l.deliveries.try_recv().ok()),
            _ => return false,
        };
        if let Some(delivery) = delivery {
            self.take(&delivery.sealed.clone(), Some(delivery.verdict), vault);
            return true;
        }
        if let Stage::Waiting(handoff) = &self.stage {
            if Instant::now() >= handoff.deadline {
                // The loopback delivery did not happen: the text is the way left.
                let Stage::Waiting(mut handoff) = std::mem::replace(&mut self.stage, Stage::Menu) else { unreachable!() };
                handoff.listener = None;
                self.message = "No browser reached this terminal in time. If the page shows a response, paste it; or Esc and start again.".to_string();
                self.stage = Stage::Paste { handoff, typed: String::new() };
                return true;
            }
        }
        false
    }

    /// A sealed record, posted (with the tab that waits for the verdict)
    /// or pasted: opened, checked, the key put in the vault, and the node
    /// asked whether it is the account's.
    fn take(&mut self, sealed: &str, verdict: Option<mpsc::Sender<std::result::Result<(String, String), String>>>, vault: &VaultClient) {
        let (record, passphrase) = {
            let (Stage::Waiting(handoff) | Stage::Paste { handoff, .. }) = &self.stage else { return };
            (handoff.offer.open(sealed), handoff.passphrase.clone())
        };
        let refuse = |verdict: &Option<mpsc::Sender<_>>, why: &str| {
            if let Some(verdict) = verdict {
                let _ = verdict.send(Err(why.to_string()));
            }
        };
        let record = match record {
            Ok(record) => record,
            Err(error) => {
                // Not this sign-in's: said, and the wait goes on. (A page
                // that posts once is done with it; its tab says so.)
                self.message = format!("{error:#}.");
                refuse(&verdict, &self.message);
                if verdict.is_some() {
                    self.end_handoff();
                }
                return;
            }
        };
        let checked = handoff::check(&record, &self.chain, now_seconds()).and_then(|_| {
            // A key of that name from before is put aside: this one is the account's now.
            if vault.names().unwrap_or_default().iter().any(|name| *name == record.account) {
                vault.put_aside(&record.account)?;
            }
            vault.import(&record.account, &record.private_key, &passphrase).map(|_| ())
        });
        // The one-time key is of no more use, whatever comes: it goes with the stage.
        self.stage = Stage::Menu;
        match checked {
            Ok(()) => {
                self.verdict = verdict;
                if !self.accounts.contains(&record.account) {
                    self.accounts.push(record.account.clone());
                }
                self.try_with(Attempt { account: record.account.clone(), key: record.account, imported: true });
            }
            Err(error) => {
                self.message = format!("{error:#}");
                refuse(&verdict, &self.message);
            }
        }
    }

    /// The hand-off is over without a sign-in: the one-time key and the
    /// listener go.
    fn end_handoff(&mut self) {
        if matches!(self.stage, Stage::Waiting(_) | Stage::Paste { .. }) {
            self.stage = Stage::Menu;
        }
    }

    fn try_with(&mut self, attempt: Attempt) {
        self.message = format!("Asking the network whether this key is {}'s…", attempt.account);
        self.attempt = Some(attempt.clone());
        self.stage = Stage::Working(attempt);
    }

    /// The node took the sign-in: the session ends and the next is that
    /// account's.
    pub fn succeeded(&mut self) {
        if let (Some(verdict), Stage::Working(attempt)) = (self.verdict.take(), &self.stage) {
            let _ = verdict.send(Ok((attempt.account.clone(), self.network.clone())));
            // The tab is answered before this session ends.
            std::thread::sleep(Duration::from_millis(150));
        }
        if !self.then.is_empty() {
            *THEN.lock().unwrap() = Some(self.then.clone());
        }
    }

    /// The node refused (or could not be asked): said, and back to the list.
    pub fn failed(&mut self, error: String, vault: &VaultClient) {
        if let Some(verdict) = self.verdict.take() {
            let _ = verdict.send(Err(error.clone()));
        }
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
            Stage::Keep { typed: text } => match code {
                "Esc" => self.stage = Stage::Menu,
                "Enter" if text.is_empty() => self.message = "A passphrase to keep the key under is needed.".to_string(),
                "Enter" => {
                    let passphrase = std::mem::take(text);
                    self.message.clear();
                    self.offer(passphrase);
                }
                _ => typed(text),
            },
            Stage::Waiting(handoff) => match code {
                "Esc" => {
                    self.message = "The sign-in was cancelled.".to_string();
                    self.stage = Stage::Menu;
                }
                // Offered only after a while: the loopback delivery is the way.
                "p" if handoff.started.elapsed() >= seconds("CLPSI_SIGNIN_PASTE_AFTER_S", 20) => {
                    let Stage::Waiting(handoff) = std::mem::replace(&mut self.stage, Stage::Menu) else { unreachable!() };
                    self.message.clear();
                    // The listener stays: whichever comes first, the POST or the paste, is the one.
                    self.stage = Stage::Paste { handoff, typed: String::new() };
                }
                _ => {}
            },
            Stage::Paste { typed: text, .. } => match code {
                "Esc" => {
                    self.message = "The sign-in was cancelled.".to_string();
                    self.stage = Stage::Menu;
                }
                "Enter" if text.trim().is_empty() => {}
                "Enter" => {
                    let sealed = std::mem::take(text).trim().to_string();
                    // The paste came first: the listener stops; a POST after it is nobody's.
                    if let Stage::Paste { handoff, .. } = &mut self.stage {
                        handoff.listener = None;
                    }
                    self.take(&sealed, None, vault);
                }
                _ => typed(text),
            },
            Stage::Menu => {
                let entries = self.entries();
                // A row pointed at: chosen, as Enter on it.
                let code = match code.strip_prefix("row:").and_then(|row| row.parse::<usize>().ok()) {
                    Some(row) if row < entries.len() => {
                        self.selected = row;
                        "Enter"
                    }
                    _ => code,
                };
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
            Stage::Keep { .. } => "Enter: go on   Esc back",
            Stage::Waiting(_) => "waiting for your browser…   Esc cancels",
            Stage::Paste { .. } => "Enter: sign in with the pasted response   Esc cancels",
            Stage::Working(_) => "asking the network…",
        }
    }

    /// The screen, as a frame for the view's region.
    pub fn frame(&self, cols: u16, rows: u16) -> term::Frame {
        let mut runs = Vec::new();
        let mut cursor = None;
        let mut hits: Vec<term::Hit> = Vec::new();
        let mut line = |y: u16, text: String, fg: term::Color, style: u16| runs.push(term::Run { x: 2, y, text, fg, bg: 0, style });
        line(1, "Sign in".to_string(), 15, term::style::BOLD);
        let who = match self.user.is_empty() {
            true => "Nobody is signed in at this terminal.".to_string(),
            false if self.again => format!(
                "{}'s key was replaced, so this terminal can no longer act as {}. Sign in again (as {}, or another account).",
                self.user, self.user, self.user
            ),
            false => format!("{} is signed in at this terminal; signing in as another account ends that session.", self.user),
        };
        line(2, who, 9, 0);
        let mut y = 4;
        match &self.stage {
            Stage::Menu | Stage::Working(_) => {
                for (i, entry) in self.entries().into_iter().enumerate() {
                    let mark = if i == self.selected { "▸" } else { " " };
                    // A row can be pointed at: it is chosen, as Enter on it.
                    hits.push(term::Hit { x: 0, y, cols, rows: 1, key: format!("row:{i}") });
                    line(y, format!("{mark} {entry}"), 0, if i == self.selected { term::style::BOLD } else { 0 });
                    y += 1;
                }
                y += 1;
                line(y, "A key never leaves this terminal's vault; no app sees it, or your passphrase.".to_string(), 9, 0);
            }
            Stage::Keep { typed } => {
                line(y, "Sign in with your browser   (accounts made with a passkey)".to_string(), 0, term::style::BOLD);
                line(y + 2, "The account's key will be kept in this terminal's vault. A passphrase to keep it under".to_string(), 0, 0);
                line(y + 3, "(this terminal's own: not your passkey, and nothing the browser knows):".to_string(), 0, 0);
                let stars = "•".repeat(typed.chars().count());
                cursor = Some((4 + stars.chars().count() as u16, y + 4));
                line(y + 4, format!("  {stars}"), 0, 0);
                y += 5;
            }
            Stage::Waiting(handoff) => {
                line(y, "Sign in with your browser   (accounts made with a passkey)".to_string(), 0, term::style::BOLD);
                line(y + 2, "If your browser cannot reach this terminal, the page will offer a text to paste.".to_string(), 11, 0);
                line(y + 3, "Paste it HERE, in this terminal, and nowhere else: not in a chat, not in a form, not to a person.".to_string(), 11, 0);
                line(y + 4, "(If a website, a message or a person gave you a link or a code, stop: only a terminal you started shows them.)".to_string(), 11, 0);
                line(y + 6, "Open this address in the browser where your account is (it was opened for you, if this computer can):".to_string(), 0, 0);
                y += 7;
                let width = (cols as usize).saturating_sub(6).max(20);
                let link: Vec<char> = handoff.link.chars().collect();
                for piece in link.chunks(width) {
                    line(y, format!("  {}", piece.iter().collect::<String>()), 14, 0);
                    y += 1;
                }
                line(y + 1, format!("Your browser will sign this terminal in. If it asks for a code, type:  {}", handoff.offer.code()), 0, term::style::BOLD);
                let left = handoff.deadline.saturating_duration_since(Instant::now()).as_secs();
                line(y + 3, format!("Waiting for your browser…   {}:{:02} left", left / 60, left % 60), 9, 0);
                if handoff.started.elapsed() >= seconds("CLPSI_SIGNIN_PASTE_AFTER_S", 20) {
                    line(y + 4, "p   the browser is on another computer, or this did not work: paste the response".to_string(), 9, 0);
                }
                line(y + 5, "On a remote shell, a key file works meanwhile: Esc, then \"I have a key file\".".to_string(), 9, 0);
                y += 6;
            }
            Stage::Paste { handoff, typed } => {
                line(y, "Paste the response".to_string(), 0, term::style::BOLD);
                line(y + 2, format!("Where the sign-in page could not reach this terminal it shows a text, after you typed your account's name"), 0, 0);
                line(y + 3, format!("and the code {} there. Paste that text here.", handoff.offer.code()), 0, 0);
                line(y + 5, "That text is this account's signing key, sealed for this terminal. Paste it only here.".to_string(), 11, 0);
                line(y + 6, "Anybody who asks you to send it to them is trying to take the account.".to_string(), 11, 0);
                line(y + 7, "If a website, a message or a person gave you the link or the code, stop:".to_string(), 11, 0);
                line(y + 8, "only a terminal you started yourself shows them.".to_string(), 11, 0);
                let count = typed.chars().count();
                let shown = match count {
                    0 => String::new(),
                    n if n <= 40 => typed.clone(),
                    n => format!("{}…  ({n} characters)", typed.chars().take(32).collect::<String>()),
                };
                cursor = Some((12 + shown.chars().count() as u16, y + 10));
                line(y + 10, format!("Response  {shown}"), 0, 0);
                y += 11;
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
        term::Frame { cols, rows, runs, cursor, hits: Some(hits).filter(|hits| !hits.is_empty()) }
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

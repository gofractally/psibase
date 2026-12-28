//! Signing in: the client's own screen.
//!
//! Signing in belongs to the host, as the supervisor's sign-in pages do on
//! the web: no app's view draws it, and no module sees a key, a key file's
//! path or a passphrase. A view only asks for it (`term::client().sign_in`).
//! The screen is drawn in the view's region, under psicl's frame.
//!
//! The ways in, in the order shown:
//! 1. **Sign in with your browser** (accounts made with a passkey): the
//!    hand-off of the account's key from the browser ([`crate::handoff`];
//!    the design page: "Signing in to the terminal client through the
//!    browser"). A link, a code that is its checksum, a listener on
//!    127.0.0.1 for the page's POST; and, only where that did not
//!    happen, a text to paste here. The link is shown AT ONCE: nobody is
//!    asked for a passphrase to keep the key under. psicl makes one
//!    itself and keeps it where the next psicl finds it ([`crate::keep`]),
//!    and a key for an account whose key it keeps one for already goes
//!    under THAT one, the store not written again; a passphrase given
//!    beforehand (`$PSICL_PASSPHRASE`) is used instead, and then nothing
//!    is made or kept.
//! 2. **An account whose key is in this terminal's vault**: if the key is
//!    locked, the passphrase psicl keeps for it, or (where it keeps none,
//!    or that one does not open the key) the passphrase is asked for;
//!    then the node is asked.
//! 3. **I have a key file**: the account's name, the file (a PEM file, or
//!    a file holding a secp256k1 key in WIF) and a passphrase to keep it
//!    under.
//!
//! Whether a key is the account's is the node's to say: psicl asks it for
//! a token for a sign-in that key signs ([`crate::driver::Driver::try_sign_in`])
//! and puts its refusal in plain words ([`plainly`]). A key taken in from
//! a file that turns out not to be the account's is put aside again.

use crate::handoff::{self, Delivery, Listener, Offer};
use crate::keep::{Kept, Place, Wrote};
use crate::vaultd::VaultClient;
use psibase_client_plugin::term::{self, Key};
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};

/// One hand-off from the browser: the one-time key, and the listener
/// while it listens. (It holds the passphrase the key will be under:
/// never `Debug`, as [`SignIn`], which holds it, never is.)
struct Handoff {
    /// Which hand-off of this process this is. What its listener hands
    /// over says so ([`Hand`]), and the screen takes no other's.
    id: u64,
    offer: Offer,
    listener: Option<Listener>,
    link: String,
    started: Instant,
    deadline: Instant,
    /// What the key will be kept under in the vault, where psicl keeps
    /// no passphrase for the account's key already (`SignIn::take`).
    /// Never shown.
    passphrase: String,
    /// psicl made it (nobody gave one): it is kept for the next psicl.
    made: bool,
    /// It will rest in a file: the screen says so.
    in_file: bool,
}

/// WHERE A SIGN-IN SCREEN'S LISTENER HANDS WHAT THE BROWSER DELIVERED: the
/// number of the hand-off it listened for, and the delivery. It is called
/// on the listener's thread and passes both to the terminal's loop, on the
/// channel that loop waits on ([`crate::driver::Driver::hand_over`]); the
/// loop gives them to the screen ([`SignIn::delivered`]). `false`: nobody
/// takes it.
pub type Hand = std::sync::Arc<dyn Fn(u64, Delivery) -> bool + Send + Sync>;

/// The browser's tab that waits for an attempt's verdict, as the screen
/// holds it: where the verdict goes, and where the listener's thread says
/// that the tab was answered.
type Tab = (mpsc::Sender<handoff::Verdict>, mpsc::Receiver<()>);

/// How long a broker process waits for its terminal's answer to `want`
/// before the user is asked for the passphrase.
const ASK_WAIT: Duration = Duration::from_secs(3);

fn seconds(name: &str, default: u64) -> Duration {
    Duration::from_secs(
        std::env::var(name)
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(default),
    )
}

fn now_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Has the system open the link in the user's browser, if it can: the
/// link is on the screen either way. (Whether it is called at all is the
/// terminal's: `SignIn::opens_browser`.)
fn open_in_browser(link: &str) {
    #[cfg(test)]
    {
        // (No test opens a browser: what would have been opened is kept.)
        OPENED.with(|opened| opened.borrow_mut().push(link.to_string()));
        return;
    }
    #[cfg_attr(test, allow(unreachable_code))]
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(opener)
        .arg(link)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

#[cfg(test)]
thread_local! {
    /// What this test's sign-in screens would have opened in a browser.
    pub static OPENED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// What a sign-in came to, for the process that sits at the terminal it
/// was made on. ONE terminal's: a broker process sends it to that
/// terminal with the end of its session (`brokerd::Ended`), and keeps it
/// in no variable of its own, which every terminal would share.
#[derive(Default)]
pub struct Signed {
    /// The app to open in the session that follows.
    pub then: Option<String>,
    /// The key was put under the passphrase the terminal LENT its broker
    /// process: the terminal keeps that passphrase now, for that key.
    pub lent_used: bool,
    /// The passphrase of the key rests in a file.
    pub in_file: bool,
}

impl Signed {
    /// This process sits at the terminal: it acts on it itself, once the
    /// session is over (`take_then`, `take_lent_used`, `take_in_file`).
    pub fn for_this_process(self) {
        if let Some(then) = self.then {
            set_then(then);
        }
        if self.lent_used {
            set_lent_used();
        }
        if self.in_file {
            set_in_file();
        }
    }
}

/// The app to open in the session that follows a sign-in.
static THEN: Mutex<Option<String>> = Mutex::new(None);

/// What the terminal's own process has to do, or to say, once the session
/// a sign-in ended is over (the screen is the shell's again by then).
#[derive(Default)]
struct After {
    /// A key was put under the passphrase the terminal LENT its broker
    /// process: the terminal keeps that passphrase now, for that key.
    lent_used: bool,
    /// The passphrase of the key that was signed in with rests in a file.
    in_file: bool,
    /// The keys whose passphrase the terminal was told to keep during the
    /// session (`brokerd`'s `keep`) and could not, each with why.
    unkept: Vec<(String, String)>,
}

static AFTER: Mutex<After> = Mutex::new(After {
    lent_used: false,
    in_file: false,
    unkept: Vec::new(),
});

/// For a terminal attached to a broker process: a key was put under the
/// passphrase this terminal lent it.
pub fn set_lent_used() {
    AFTER.lock().unwrap().lent_used = true;
}

pub fn take_lent_used() -> bool {
    std::mem::take(&mut AFTER.lock().unwrap().lent_used)
}

pub fn set_in_file() {
    AFTER.lock().unwrap().in_file = true;
}

pub fn take_in_file() -> bool {
    std::mem::take(&mut AFTER.lock().unwrap().in_file)
}

/// For a terminal attached to a broker process: it was told to keep the
/// passphrase it lent for the key `name`, and its store could not be
/// written (`why`). Said once the session is over: never silent.
pub fn set_unkept(name: &str, why: String) {
    AFTER.lock().unwrap().unkept.push((name.to_string(), why));
}

pub fn take_unkept() -> Vec<(String, String)> {
    std::mem::take(&mut AFTER.lock().unwrap().unkept)
}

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
    Passphrase {
        account: String,
        typed: String,
    },
    /// A broker process: the key of the account that was chosen is
    /// locked, and the terminal is asked for what it keeps for it (`told`:
    /// it has been asked). Its answer ([`SignIn::lent`]) opens the key, or
    /// the passphrase is asked for.
    Asking {
        account: String,
        since: Instant,
        told: bool,
    },
    /// Account, file, passphrase; and which is typed into.
    KeyFile {
        fields: [String; 3],
        focus: usize,
    },
    /// The browser sign-in: WHICH ACCOUNT, typed here before any link is
    /// shown. The code this terminal then shows is of that account too.
    Account {
        typed: String,
    },
    /// The vault is locked (or has no password yet, `first`: the new one
    /// typed once) and a person is here: its password, before any link.
    Vault {
        account: String,
        typed: String,
        new: bool,
        first: Option<String>,
    },
    /// The link and the code are shown; the listener waits for the page.
    Waiting(Box<Handoff>),
    /// The page could not reach this terminal: its text is pasted here.
    Paste {
        handoff: Box<Handoff>,
        typed: String,
    },
    Working(Attempt),
}

/// The sign-in screen. NEVER `Debug`: it holds passphrases (the given
/// one, the kept ones, a hand-off's): `crate::keep::never_debug`.
pub struct SignIn {
    accounts: Vec<String>,
    user: String,
    then: String,
    stage: Stage,
    selected: usize,
    message: String,
    /// The passphrase given beforehand (`$PSICL_PASSPHRASE` of the process
    /// at the terminal): the one a key from the browser is kept under.
    given: Option<String>,
    /// What this process knows of the passphrases psicl keeps, and
    /// whether it can keep one.
    kept: Kept,
    /// The key of the attempt in work was put under a passphrase psicl
    /// made, and who wrote that passphrase down.
    wrote: Option<Wrote>,
    /// A broker process: the account whose key the locked vault took in
    /// under the passphrase the terminal lent. That terminal is told so
    /// once ([`SignIn::keeps`]) and keeps the passphrase for that key.
    to_keep: Option<String>,
    pub attempt: Option<Attempt>,
    /// Shown because the signed-in account can no longer act from this
    /// terminal, and why ([`Again`]): the screen says so, and signing in
    /// again as the SAME account is what it is for. None: a screen the
    /// person asked for.
    again: Option<Again>,
    /// The network as the frame names it, and its id.
    network: String,
    /// The root the sign-in page's link names: the network's host, with
    /// the node's port where its address has one.
    root: String,
    chain: String,
    /// The browser's tab that waits to be told how its delivery went.
    tab: Option<Tab>,
    /// Whether the link is also opened in a browser from here. THIS
    /// terminal's own word (in a broker process: its hello's). None: what
    /// this process's environment says (`$PSICL_NO_BROWSER`), for a
    /// session in the process that sits at the terminal.
    opens: Option<bool>,
    /// Where this screen's listener hands a delivery ([`Hand`]). None: a
    /// screen nobody's loop waits for; its listener is told that nobody
    /// takes what it has.
    hand: Option<Hand>,
}

/// What a key came to.
pub enum Step {
    Stay,
    /// Back to where the user was.
    Leave,
}

const BROWSER: &str = "Sign in with your browser   (accounts made with a passkey)";
const KEY_FILE: &str = "I have a key file";

/// Why the sign-in screen came up of itself for the account that is
/// signed in: each has its own sentence on the screen.
enum Again {
    /// The account's key was replaced: the network takes this terminal's
    /// key for it no more.
    KeyReplaced,
    /// The network no longer takes the sign-in (its token), and it could
    /// not be renewed here: the account's key is locked, or the node does
    /// not take the token it gave at a renewal. No key was replaced, and
    /// nothing says so.
    NotTaken,
}

impl SignIn {
    /// The screen as it is shown when the account's key was replaced.
    pub fn again(mut self) -> SignIn {
        self.again = Some(Again::KeyReplaced);
        self
    }

    /// The screen as it is shown when the network no longer takes the
    /// account's sign-in and this terminal could not renew it.
    pub fn not_taken(mut self) -> SignIn {
        self.again = Some(Again::NotTaken);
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
            kept: Kept::Nothing,
            wrote: None,
            to_keep: None,
            attempt: None,
            again: None,
            network: String::new(),
            root: String::new(),
            chain: String::new(),
            tab: None,
            opens: None,
            hand: None,
        }
    }

    /// Where this screen's listener hands what the browser delivered.
    pub fn delivering(mut self, hand: Hand) -> SignIn {
        self.hand = Some(hand);
        self
    }

    /// For tests: a screen that shows the link and waits for the browser
    /// until `deadline`, as after `offer`, with a listener that listens
    /// nowhere (no port is opened). With it: its hand-off's number.
    #[cfg(test)]
    pub(crate) fn waiting_for_a_test(deadline: Instant) -> (SignIn, u64) {
        let mut screen = SignIn::new("", Vec::new(), "");
        screen.stage = Stage::Waiting(Box::new(Handoff {
            id: 7,
            offer: Offer::new(0, "alice").unwrap(),
            listener: Some(Listener::of_a_test()),
            link: "https://psibase.example/common/cli-login".to_string(),
            started: Instant::now(),
            deadline,
            passphrase: "a passphrase".to_string(),
            made: false,
            in_file: false,
        }));
        (screen, 7)
    }

    /// For tests: a screen as it is when a locked vault has just taken in
    /// the key of `account` under the passphrase the terminal lent: it
    /// has that key to tell its terminal ([`SignIn::keeps`]).
    #[cfg(test)]
    pub(crate) fn with_a_key_to_keep_for_a_test(account: &str) -> SignIn {
        let mut screen = SignIn::new("", Vec::new(), "");
        screen.to_keep = Some(account.to_string());
        screen
    }

    /// Whether this terminal's sign-in opens a browser (see `opens`).
    pub fn opening(mut self, opens: Option<bool>) -> SignIn {
        self.opens = opens;
        self
    }

    /// Whether the link is opened in a browser from here: not where
    /// nobody is at the screen (`--no-browser`, the headless mode).
    fn opens_browser(&self) -> bool {
        self.opens
            .unwrap_or_else(|| std::env::var_os("PSICL_NO_BROWSER").is_none())
    }

    /// The link is shown and the browser is waited for.
    #[cfg(test)]
    pub fn waits_for_the_browser(&self) -> bool {
        matches!(self.stage, Stage::Waiting(_))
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

    /// What this process knows of kept passphrases ([`crate::keep`]).
    pub fn keeping(mut self, kept: Kept) -> SignIn {
        self.kept = kept;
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
        entries.extend(
            self.accounts
                .iter()
                .map(|a| format!("{a:<14} its key is in this terminal's vault")),
        );
        entries.push(KEY_FILE.to_string());
        entries
    }

    /// The browser hand-off: the link, at once. The passphrase the key
    /// will be kept under is this terminal's, not the account's, and
    /// nobody is asked for it: the one given beforehand; else the one
    /// psicl keeps for the account's key already (looked for when the key
    /// arrives); else one psicl makes now and keeps when the key arrives.
    fn browser(&mut self, _vault: &VaultClient, account: String) {
        if let Some(passphrase) = self.given.clone() {
            return self.offer(passphrase, false, false, account);
        }
        match self.kept.fresh() {
            Ok(Some((passphrase, in_file))) => self.offer(passphrase, true, in_file, account),
            // A broker process whose terminal lent it none (the channel
            // between them is not the user's alone, so no passphrase
            // crosses it).
            Ok(None) => {
                self.message = "This terminal cannot keep a key from the browser through its broker process (the channel to it is not yours alone). Leave, and run `psicl --private`.".to_string()
            }
            Err(error) => self.message = format!("{error:#}"),
        }
    }

    /// Makes the one-time key, listens on 127.0.0.1 and shows the link.
    /// Where it cannot listen, the text to paste is the way.
    fn offer(&mut self, passphrase: String, psicl_made: bool, in_file: bool, account: String) {
        // This process is about to hold the account's keys in its memory: it writes no core file from here on.
        if let Err(error) = handoff::no_core_file() {
            self.message = format!("{error:#}. Nothing was started.");
            return;
        }
        let port = std::env::var("PSICL_SIGNIN_PORT")
            .ok()
            .and_then(|p| p.parse().ok())
            .unwrap_or(0);
        let started = Instant::now();
        let deadline = started + seconds("PSICL_SIGNIN_TIMEOUT_S", 300);
        // Which hand-off this is, and where its listener hands what the
        // browser delivers: to the terminal's loop, with that number.
        static HANDOFFS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let id = HANDOFFS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let hand = self.hand.clone();
        let hand = move |delivery| hand.as_ref().is_some_and(|hand| hand(id, delivery));
        // The nonce is made first: the listener checks it.
        let made = Offer::new(0, &account).and_then(|mut offer| {
            // For tests only (as `psicl sign-in --test-key`): a GIVEN
            // one-time key and nonce, so that a response can be made
            // beforehand. Refused unless the test switch is on.
            if std::env::var("PSICL_TEST_SIGN_IN").as_deref() == Ok("1") {
                if let Ok(hex) = std::env::var("PSICL_SIGNIN_TEST_KEY") {
                    let bytes: Vec<u8> = (0..hex.len() / 2)
                        .filter_map(|i| u8::from_str_radix(hex.get(2 * i..2 * i + 2)?, 16).ok())
                        .collect();
                    offer.secret = p256::SecretKey::from_slice(&bytes)
                        .map_err(|_| anyhow::anyhow!("PSICL_SIGNIN_TEST_KEY is not a P-256 key"))?;
                }
                if let Ok(nonce) = std::env::var("PSICL_SIGNIN_TEST_NONCE") {
                    offer.nonce = handoff::unb64(&nonce)?;
                }
                if let Ok(machine) = std::env::var("PSICL_SIGNIN_TEST_MACHINE") {
                    offer.machine = handoff::machine_name(machine.as_bytes());
                }
            }
            let listener = Listener::start(port, &offer.nonce, hand);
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
        if let Ok(path) = std::env::var("PSICL_SIGNIN_LINK_FILE") {
            // For whoever cannot read the screen (a test's stand-in page).
            let _ = std::fs::write(&path, format!("{link}\n{}\n", offer.code()));
        }
        match listener {
            Ok(listener) => {
                if self.opens_browser() {
                    open_in_browser(&link);
                }
                self.stage = Stage::Waiting(Box::new(Handoff {
                    id,
                    offer,
                    listener: Some(listener),
                    link,
                    started,
                    deadline,
                    passphrase,
                    made: psicl_made,
                    in_file,
                }));
            }
            Err(error) => {
                // Nothing can be delivered here: the page will show its text.
                self.message = format!(
                    "{error:#} Open the address in your browser and paste the response it shows."
                );
                self.stage = Stage::Paste {
                    handoff: Box::new(Handoff {
                        id,
                        offer,
                        listener: None,
                        link,
                        started,
                        deadline,
                        passphrase,
                        made: psicl_made,
                        in_file,
                    }),
                    typed: String::new(),
                };
            }
        }
    }

    /// THE BROWSER DELIVERED, to the listener of the hand-off `id`. It is
    /// taken (`take`) where that is the hand-off this screen waits for and
    /// its listener is still there. Any other (a hand-off that is over; a
    /// paste that came first) is dropped here, and its tab is told that
    /// nobody was signed in. `true`: the screen changed.
    ///
    /// It comes from the terminal's loop, which waited for it ([`Hand`]):
    /// this screen looks for no delivery on a clock.
    pub fn delivered(&mut self, id: u64, delivery: Delivery, vault: &VaultClient) -> bool {
        let waited_for = match &self.stage {
            Stage::Waiting(handoff) | Stage::Paste { handoff, .. } => {
                handoff.id == id && handoff.listener.is_some()
            }
            _ => false,
        };
        if waited_for {
            let tab = (delivery.verdict, delivery.answered);
            self.take(&delivery.sealed, Some(tab), vault);
        }
        waited_for
    }

    /// IN HOW MANY MILLISECONDS THE SCREEN NEXT CHANGES BY TIME ALONE: the
    /// countdown of the wait for the browser shows another second (or is
    /// over), or the wait for the terminal's answer about a kept
    /// passphrase is over. None: nothing on it changes with time. The
    /// terminal's loop has ONE wake pending for that moment while the
    /// screen is up, and none otherwise (`App::signin_wake`).
    pub fn wake_ms(&self) -> Option<u32> {
        self.wake_ms_at(Instant::now())
    }

    fn wake_ms_at(&self, now: Instant) -> Option<u32> {
        let left = match &self.stage {
            // (The countdown shows whole seconds: it changes when the time left passes one. The offer to
            // paste comes at a whole second of it too.)
            Stage::Waiting(handoff) => {
                let left = handoff.deadline.saturating_duration_since(now);
                Duration::from_nanos(left.subsec_nanos() as u64)
            }
            Stage::Asking {
                since, told: true, ..
            } => (*since + ASK_WAIT).saturating_duration_since(now),
            _ => return None,
        };
        Some(left.as_millis() as u32 + 1)
    }

    /// WHAT TIME DID TO THE SCREEN: the wait for the browser is over, or
    /// the wait for a terminal's answer. Looked at when the terminal's
    /// loop turned (the screen's own wake makes it turn when one of the
    /// two is due: [`SignIn::wake_ms`]). `true`: the screen changed.
    pub fn time_passed(&mut self) -> bool {
        self.time_passed_at(Instant::now())
    }

    fn time_passed_at(&mut self, now: Instant) -> bool {
        if let Stage::Asking {
            account,
            since,
            told: true,
        } = &self.stage
        {
            // The terminal did not answer (an older psicl): the user is asked.
            if now.saturating_duration_since(*since) >= ASK_WAIT {
                self.stage = Stage::Passphrase {
                    account: account.clone(),
                    typed: String::new(),
                };
                return true;
            }
            return false;
        }
        if let Stage::Waiting(handoff) = &self.stage {
            if now >= handoff.deadline {
                // The loopback delivery did not happen: the text is the way left.
                let Stage::Waiting(mut handoff) = std::mem::replace(&mut self.stage, Stage::Menu)
                else {
                    unreachable!()
                };
                handoff.listener = None;
                self.message = "No browser reached this terminal in time. If the page shows a response, paste it; or Esc and start again.".to_string();
                self.stage = Stage::Paste {
                    handoff,
                    typed: String::new(),
                };
                return true;
            }
        }
        false
    }

    /// A sealed record, posted (with the tab that waits for the verdict)
    /// or pasted: opened, checked, the key put in the vault, and the node
    /// asked whether it is the account's.
    fn take(&mut self, sealed: &str, tab: Option<Tab>, vault: &VaultClient) {
        let (record, passphrase, made, in_file, asked) = {
            let (Stage::Waiting(handoff) | Stage::Paste { handoff, .. }) = &self.stage else {
                return;
            };
            (
                handoff.offer.open(sealed),
                handoff.passphrase.clone(),
                handoff.made,
                handoff.in_file,
                handoff.offer.account.clone(),
            )
        };
        let refuse = |tab: &Option<Tab>, why: &str| {
            if let Some((verdict, _)) = tab {
                let _ = verdict.send(Err(why.to_string()));
            }
        };
        let record = match record {
            Ok(record) => record,
            Err(error) => {
                // Not this sign-in's: said, and the wait goes on. (A page
                // that posts once is done with it; its tab says so.)
                self.message = format!("{error:#}.");
                refuse(&tab, &self.message);
                if tab.is_some() {
                    self.end_handoff();
                }
                return;
            }
        };
        let checked = handoff::check(&record, &self.chain, now_seconds(), &asked).and_then(|_| {
            // THE RECORD'S ROOTS ARE READ BEFORE ANYTHING IS KEPT: a record
            // that is none changes nothing here.
            let roots = record.roots_for_the_vault()?;
            // THE KEY'S FILE AND THE PASSPHRASE KEPT FOR IT ARE TWO RECORDS,
            // and a hand-off changes ONE of them wherever it can. Where
            // this process already has a passphrase psicl made for the
            // account's key (its own store; in a broker process what its
            // terminal lent for the session's key), the key goes under
            // THAT one: nothing is written to the store, and a take-in
            // that fails leaves it as it was.
            let standing = match made {
                true => self.kept.of(&record.account).into_iter().next(),
                false => None,
            };
            // Only where there is none is the new one used, and it is kept
            // BEFORE the key is put under it: there is no moment in which
            // the key is under a passphrase nobody has. (In a broker
            // process the terminal keeps it, when it is told:
            // `Wrote::Terminal`.) A given passphrase is not kept, and what
            // was kept for a key of that name before is of no use any more.
            let (passphrase, wrote, kept_now) = match (made, standing) {
                (false, _) => {
                    self.kept.forget(&record.account);
                    (passphrase, None, false)
                }
                // (Kept already. This process's own store has it where the
                // screen said with the link; a terminal that lent it keeps
                // it and is told nothing.)
                (true, Some(kept)) => {
                    let place = match in_file {
                        true => Place::File,
                        false => Place::System,
                    };
                    let here = matches!(self.kept, Kept::Own(_));
                    (kept, here.then_some(Wrote::Here(place)), false)
                }
                (true, None) => {
                    let wrote = self.kept.keep(&record.account, &passphrase)?;
                    (passphrase, Some(wrote), true)
                }
            };
            // ONE operation of the vault takes both: the signing key to
            // its file (a key of that name from before is put aside: this
            // one is the account's now), and the account's key roots,
            // which every record has, into the vault process's memory and
            // nowhere else. It is the one thing a LOCKED vault takes, and
            // then only where it replaces nothing.
            match vault.take_in(
                &record.account,
                &record.private_key,
                &passphrase,
                roots.as_str(),
            ) {
                Ok(usable) => Ok((wrote, usable)),
                Err(error) => {
                    // (What THIS take kept is removed; never what stood.)
                    if kept_now && matches!(wrote, Some(Wrote::Here(_))) {
                        self.kept.forget(&record.account);
                    }
                    Err(error)
                }
            }
        });
        // The one-time key is of no more use, whatever comes: it goes with the stage.
        self.stage = Stage::Menu;
        match checked {
            // THE VAULT IS LOCKED: the keys are taken in and nothing more.
            // This terminal goes on acting as whoever it acted as; the
            // node is not asked (nothing can sign); the person who unlocks
            // the vault is shown that this account was taken in.
            Ok((wrote, false)) => {
                // IN A BROKER PROCESS THE KEY IS NOW UNDER THE PASSPHRASE
                // ITS TERMINAL LENT, AND IT STAYS THERE: the node is not
                // asked, and no session ends for it. So the terminal is
                // told NOW that it keeps that passphrase for this key
                // ([`SignIn::keeps`]); told only when a session ends, it
                // would never be, and the key would be asked for under a
                // passphrase nobody has.
                if matches!(wrote, Some(Wrote::Terminal)) {
                    self.to_keep = Some(record.account.clone());
                }
                if !self.accounts.contains(&record.account) {
                    self.accounts.push(record.account.clone());
                }
                self.message = format!(
                    "The keys of {} were taken in, and this terminal does NOT act as {} yet: its vault is locked. Run `psicl vault unlock` in a terminal, then choose {} here.",
                    record.account, record.account, record.account
                );
                refuse(&tab, &self.message);
            }
            Ok((wrote, true)) => {
                self.wrote = wrote;
                self.tab = tab;
                if !self.accounts.contains(&record.account) {
                    self.accounts.push(record.account.clone());
                }
                self.try_with(Attempt {
                    account: record.account.clone(),
                    key: record.account.clone(),
                    imported: true,
                });
            }
            Err(error) => {
                self.message = format!("{error:#}");
                refuse(&tab, &self.message);
            }
        }
    }

    /// For a broker process: the key a locked vault took in under the
    /// passphrase its terminal lent. The terminal is to be told now,
    /// once, and keeps that passphrase for that key.
    pub fn keeps(&mut self) -> Option<String> {
        self.to_keep.take()
    }

    /// For a broker process: the key whose kept passphrase its terminal
    /// is to be asked for now, once ([`Stage::Asking`]).
    pub fn wanted(&mut self) -> Option<String> {
        match &mut self.stage {
            Stage::Asking {
                account,
                since,
                told,
            } if !*told => {
                *told = true;
                *since = Instant::now();
                Some(account.clone())
            }
            _ => None,
        }
    }

    /// The terminal's answer: what it keeps for the key `name`. Tried on
    /// the key at once and held nowhere; where it opens the key the
    /// sign-in goes on, else the passphrase is asked for.
    pub fn lent(&mut self, name: &str, passphrases: &[String], vault: &VaultClient) {
        let Stage::Asking { account, .. } = &self.stage else {
            return;
        };
        if account != name {
            return;
        }
        let account = account.clone();
        match crate::keep::unlock_with(vault, &account, passphrases) {
            true => self.try_with(Attempt {
                account: account.clone(),
                key: account,
                imported: false,
            }),
            false => {
                self.stage = Stage::Passphrase {
                    account,
                    typed: String::new(),
                }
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
        self.message = format!(
            "Asking the network whether this key is {}'s…",
            attempt.account
        );
        self.attempt = Some(attempt.clone());
        self.stage = Stage::Working(attempt);
    }

    /// The node took the sign-in: the session ends and the next is that
    /// account's. What it came to, for the terminal's own process.
    pub fn succeeded(&mut self) -> Signed {
        self.succeeded_within(handoff::ANSWERED_WAIT)
    }

    /// `succeeded`, with how long the browser's tab is waited for at most.
    fn succeeded_within(&mut self, limit: Duration) -> Signed {
        if let (Some((verdict, answered)), Stage::Working(attempt)) = (self.tab.take(), &self.stage)
        {
            let _ = verdict.send(Ok((attempt.account.clone(), self.network.clone())));
            // THE TAB IS ANSWERED BEFORE THIS SESSION ENDS: the listener's
            // thread writes the tab's page and says so, and THAT is waited
            // for here, not a time in which it probably did. The limit is
            // for a thread that never says so: the session ends then too.
            handoff::answered_within(&answered, limit);
        }
        let wrote = self.wrote.take();
        Signed {
            then: (!self.then.is_empty()).then(|| self.then.clone()),
            lent_used: matches!(wrote, Some(Wrote::Terminal)),
            in_file: matches!(wrote, Some(Wrote::Here(Place::File))),
        }
    }

    /// The node refused (or could not be asked): said, and back to the list.
    pub fn failed(&mut self, error: String, vault: &VaultClient) {
        if let Some((verdict, _)) = self.tab.take() {
            let _ = verdict.send(Err(error.clone()));
        }
        if let Stage::Working(attempt) = &self.stage {
            if attempt.imported {
                // Not that account's key: it does not stay under its name,
                // and neither does a passphrase psicl kept for it.
                let _ = vault.put_aside(&attempt.key);
                if matches!(self.wrote, Some(Wrote::Here(_))) {
                    self.kept.forget(&attempt.key);
                }
                self.accounts.retain(|a| *a != attempt.key);
            }
        }
        self.wrote = None;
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
            Stage::Asking { .. } => {
                if code == "Esc" {
                    self.stage = Stage::Menu;
                }
            }
            Stage::Account { typed: text } => match code {
                "Esc" => self.stage = Stage::Menu,
                "Enter" => {
                    let account = text.trim().to_string();
                    // (A NAME: the page makes the code of the name typed there, never of a number's text.)
                    if account.parse::<psibase::AccountName>().is_err() {
                        self.message = "That is not an account's name. Type the account this terminal is to act as, or Esc.".to_string();
                    } else {
                        self.message.clear();
                        self.stage = Stage::Menu;
                        // A PERSON HERE UNLOCKS THE VAULT BEFORE ANY LINK IS SHOWN: only the password tells
                        // their lock from one put in its place. Where nobody is at the screen the keys are
                        // taken in locked, and used only after somebody unlocked it.
                        match vault.status() {
                            Ok(status) if status.locked && self.opens_browser() => {
                                self.stage = Stage::Vault {
                                    account,
                                    typed: String::new(),
                                    new: !status.password_set,
                                    first: None,
                                }
                            }
                            // (A vault that cannot be asked says so when the keys arrive.)
                            _ => self.browser(vault, account),
                        }
                    }
                }
                _ => typed(text),
            },
            Stage::Vault {
                account,
                typed: text,
                new,
                first,
            } => match code {
                "Esc" => self.stage = Stage::Menu,
                "Enter" => {
                    let (account, password, new, first) =
                        (account.clone(), std::mem::take(text), *new, first.take());
                    let again = |message: String, this: &mut SignIn| {
                        this.message = message;
                        this.stage = Stage::Vault {
                            account: account.clone(),
                            typed: String::new(),
                            new,
                            first: None,
                        };
                    };
                    match (new, first) {
                        (true, None) if password.chars().count() < crate::lock::MIN_PASSWORD => {
                            again(
                                format!(
                                    "A vault password is at least {} characters.",
                                    crate::lock::MIN_PASSWORD
                                ),
                                self,
                            )
                        }
                        (true, None) => {
                            self.message.clear();
                            self.stage = Stage::Vault {
                                account,
                                typed: String::new(),
                                new,
                                first: Some(password),
                            };
                        }
                        (true, Some(first)) if first != password => again(
                            "The two were not the same. Type the new password again.".to_string(),
                            self,
                        ),
                        (true, Some(_)) => match vault.set_password("", &password) {
                            Ok(()) => {
                                self.message.clear();
                                self.stage = Stage::Menu;
                                self.browser(vault, account);
                            }
                            Err(error) => again(format!("{error:#}"), self),
                        },
                        (false, _) => match vault.unlock_vault(&password) {
                            Ok(status) => {
                                self.message.clear();
                                self.stage = Stage::Menu;
                                self.browser(vault, account);
                                // What was taken in while it was locked is SHOWN to whoever unlocked it.
                                if !status.taken.is_empty() && self.message.is_empty() {
                                    let names: Vec<&str> = status
                                        .taken
                                        .iter()
                                        .map(|taken| taken.account.as_str())
                                        .collect();
                                    self.message = format!("While the vault was locked, keys were taken in for: {}. If that was not you, sign that account out and replace its key.", names.join(", "));
                                }
                                if !status.dropped.is_empty() && self.message.is_empty() {
                                    self.message = format!("The key roots held for {} could not be opened and were dropped: sign in to it again through the browser.", status.dropped.join(", "));
                                }
                            }
                            Err(error) => again(format!("{error:#}. Try again, or Esc."), self),
                        },
                    }
                }
                _ => typed(text),
            },
            Stage::Waiting(handoff) => match code {
                "Esc" => {
                    self.message = "The sign-in was cancelled.".to_string();
                    self.stage = Stage::Menu;
                }
                // Offered only after a while: the loopback delivery is the way.
                "p" if handoff.started.elapsed() >= seconds("PSICL_SIGNIN_PASTE_AFTER_S", 20) => {
                    let Stage::Waiting(handoff) = std::mem::replace(&mut self.stage, Stage::Menu)
                    else {
                        unreachable!()
                    };
                    self.message.clear();
                    // The listener stays: whichever comes first, the POST or the paste, is the one.
                    self.stage = Stage::Paste {
                        handoff,
                        typed: String::new(),
                    };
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
                let code = match code
                    .strip_prefix("row:")
                    .and_then(|row| row.parse::<usize>().ok())
                {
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
                            // Which account, first: the code that binds the browser's approval to this
                            // terminal is of the account too. (Signing in again after a replaced key, or a
                            // sign-in the network no longer takes: the same one.)
                            self.stage = Stage::Account {
                                typed: if self.again.is_some() {
                                    self.user.clone()
                                } else {
                                    String::new()
                                },
                            };
                        } else if self.selected == entries.len() - 1 {
                            self.stage = Stage::KeyFile {
                                fields: Default::default(),
                                focus: 0,
                            };
                        } else {
                            let account = self.accounts[self.selected - 1].clone();
                            // Locked: the passphrase psicl keeps for it is
                            // tried, silently; only where there is none, or
                            // it does not open the key, is one asked for.
                            if vault.is_unlocked(&account)
                                || crate::keep::unlock_with(
                                    vault,
                                    &account,
                                    &self.kept.of(&account),
                                )
                            {
                                self.try_with(Attempt {
                                    account: account.clone(),
                                    key: account,
                                    imported: false,
                                });
                            } else if self.kept.asks(&account) {
                                // A broker process was lent the passphrase
                                // of its session's key only: for this key
                                // it asks its terminal, now.
                                self.stage = Stage::Asking {
                                    account,
                                    since: Instant::now(),
                                    told: false,
                                };
                            } else {
                                self.stage = Stage::Passphrase {
                                    account,
                                    typed: String::new(),
                                };
                            }
                        }
                    }
                    _ => {}
                }
            }
            Stage::Passphrase {
                account,
                typed: text,
            } => match code {
                "Esc" => self.stage = Stage::Menu,
                "Enter" => {
                    let account = account.clone();
                    match vault.unlock(&account, text) {
                        Ok(()) => self.try_with(Attempt {
                            account: account.clone(),
                            key: account,
                            imported: false,
                        }),
                        Err(error) => {
                            self.message = format!("{error:#}. Try again, or Esc.");
                            self.stage = Stage::Passphrase {
                                account,
                                typed: String::new(),
                            };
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
                            self.try_with(Attempt {
                                account: account.clone(),
                                key: account,
                                imported: true,
                            });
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
            Stage::KeyFile { .. } => {
                "Tab next field   Enter next, and on the last: sign in   Esc back"
            }
            Stage::Account { .. } => "Enter: show the link and the code   Esc back",
            Stage::Vault { .. } => "Enter: unlock the vault   Esc back",
            Stage::Waiting(_) => "waiting for your browser…   Esc cancels",
            Stage::Paste { .. } => "Enter: sign in with the pasted response   Esc cancels",
            Stage::Working(_) => "asking the network…",
            Stage::Asking { .. } => "opening the key…   Esc back",
        }
    }

    /// The screen, as a frame for the view's region.
    pub fn frame(&self, cols: u16, rows: u16) -> term::Frame {
        let mut runs = Vec::new();
        let mut cursor = None;
        let mut hits: Vec<term::Hit> = Vec::new();
        let mut line = |y: u16, text: String, fg: term::Color, style: u16| {
            runs.push(term::Run {
                x: 2,
                y,
                text,
                fg,
                bg: 0,
                style,
            })
        };
        // A sentence in rows of the screen's width, from row `$y` on, which it moves past them: nothing a person is
        // to read is cut off at the right edge, however narrow the terminal.
        let fits = (cols as usize).saturating_sub(4).max(20);
        macro_rules! para {
            ($y:ident, $text:expr, $fg:expr, $style:expr) => {
                for row in wrapped(&$text, fits) {
                    line($y, row, $fg, $style);
                    $y += 1;
                }
            };
        }
        line(1, "Sign in".to_string(), 15, term::style::BOLD);
        let who = match (self.user.is_empty(), &self.again) {
            (true, _) => "Nobody is signed in at this terminal.".to_string(),
            (false, Some(Again::KeyReplaced)) => format!(
                "{}'s key was replaced, so this terminal can no longer act as {}. Sign in again (as {}, or another account).",
                self.user, self.user, self.user
            ),
            (false, Some(Again::NotTaken)) => format!(
                "The network no longer takes {}'s sign-in on this terminal. Sign in again (as {}, or another account).",
                self.user, self.user
            ),
            (false, None) => format!("{} is signed in at this terminal; signing in as another account ends that session.", self.user),
        };
        let mut y = 2;
        para!(y, who, 9, 0);
        y += 1;
        match &self.stage {
            Stage::Menu | Stage::Working(_) | Stage::Asking { .. } => {
                for (i, entry) in self.entries().into_iter().enumerate() {
                    let mark = if i == self.selected { "▸" } else { " " };
                    // A row can be pointed at: it is chosen, as Enter on it.
                    hits.push(term::Hit {
                        x: 0,
                        y,
                        cols,
                        rows: 1,
                        key: format!("row:{i}"),
                    });
                    line(
                        y,
                        format!("{mark} {entry}"),
                        0,
                        if i == self.selected {
                            term::style::BOLD
                        } else {
                            0
                        },
                    );
                    y += 1;
                }
                y += 1;
                line(
                    y,
                    "A key never leaves this terminal's vault; no app sees it, or your passphrase."
                        .to_string(),
                    9,
                    0,
                );
            }
            Stage::Waiting(handoff) => {
                line(
                    y,
                    "Sign in with your browser   (accounts made with a passkey)".to_string(),
                    0,
                    term::style::BOLD,
                );
                y += 2;
                para!(y, "If your browser cannot reach this terminal, the page will offer a text to paste.", 11, 0);
                para!(y, "Paste it HERE, in this terminal, and nowhere else: not in a chat, not in a form, not to a person.", 11, 0);
                para!(y, "(If a website, a message or a person gave you a link or a code, stop: only a terminal you started shows them.)", 11, 0);
                y += 1;
                para!(y, "Open this address in the browser where your account is (it was opened for you, if this computer can):", 0, 0);
                let width = (cols as usize).saturating_sub(6).max(20);
                let link: Vec<char> = handoff.link.chars().collect();
                for piece in link.chunks(width) {
                    line(y, format!("  {}", piece.iter().collect::<String>()), 14, 0);
                    y += 1;
                }
                y += 1;
                // (The code after its sentence where both fit on a row; else on a row of its own, whole.)
                let ask = format!(
                    "The page asks for this terminal's code for {}. Type it there:",
                    handoff.offer.account
                );
                let code = handoff.offer.code();
                if ask.chars().count() + 2 + code.chars().count() <= fits {
                    line(y, format!("{ask}  {code}"), 0, term::style::BOLD);
                    y += 1;
                } else {
                    para!(y, ask, 0, term::style::BOLD);
                    line(y, format!("  {code}"), 0, term::style::BOLD);
                    y += 1;
                }
                para!(y, format!("(This terminal tells the page it is on \"{}\". A page that takes another code is not this sign-in's.)", handoff.offer.machine), 9, 0);
                y += 1;
                let left = handoff
                    .deadline
                    .saturating_duration_since(Instant::now())
                    .as_secs();
                line(
                    y,
                    format!(
                        "Waiting for your browser…   {}:{:02} left",
                        left / 60,
                        left % 60
                    ),
                    9,
                    0,
                );
                y += 1;
                if handoff.started.elapsed() >= seconds("PSICL_SIGNIN_PASTE_AFTER_S", 20) {
                    let offer = "p   the browser is on another computer, or this did not work: paste the response";
                    if offer.chars().count() <= fits {
                        line(y, offer.to_string(), 9, 0);
                        y += 1;
                    } else {
                        para!(y, offer, 9, 0);
                    }
                } else {
                    y += 1;
                }
                para!(y, "On a remote shell, a key file works meanwhile: Esc, then \"I have a key file\".", 9, 0);
                if handoff.made && handoff.in_file {
                    // Where the passphrase psicl makes will rest: said, plainly.
                    y += 1;
                    para!(y, crate::keep::FILE_NOTICE, 11, 0);
                }
            }
            Stage::Paste { handoff, typed } => {
                line(y, "Paste the response".to_string(), 0, term::style::BOLD);
                y += 2;
                para!(
                    y,
                    format!(
                        "Where the sign-in page could not reach this terminal it shows a text, after you typed {} and this terminal's code {} there. Paste that text here.",
                        handoff.offer.account,
                        handoff.offer.code()
                    ),
                    0,
                    0
                );
                y += 1;
                para!(y, "That text is this account's signing key and what reads everything sealed to it, sealed for this terminal. Paste it only here.", 11, 0);
                para!(
                    y,
                    "Anybody who asks you to send it to them is trying to take the account.",
                    11,
                    0
                );
                para!(
                    y,
                    "If a website, a message or a person gave you the link or the code, stop:",
                    11,
                    0
                );
                para!(y, "only a terminal you started yourself shows them.", 11, 0);
                y += 1;
                let count = typed.chars().count();
                let shown = match count {
                    0 => String::new(),
                    n if n <= 40 => typed.clone(),
                    n => format!(
                        "{}…  ({n} characters)",
                        typed.chars().take(32).collect::<String>()
                    ),
                };
                cursor = Some((12 + shown.chars().count() as u16, y));
                line(y, format!("Response  {shown}"), 0, 0);
                y += 1;
            }
            Stage::Account { typed } => {
                line(
                    y,
                    "Sign in with your browser   (accounts made with a passkey)".to_string(),
                    0,
                    term::style::BOLD,
                );
                line(
                    y + 2,
                    "Which account is this terminal to act as?".to_string(),
                    0,
                    0,
                );
                cursor = Some((2 + 9 + typed.chars().count() as u16, y + 4));
                line(y + 4, format!("Account  {typed}"), 0, term::style::BOLD);
                y += 6;
                para!(y, "The link and a code are shown next. The code is this terminal's, for this account: the page in your browser hands nothing over until you type it there.", 9, 0);
            }
            Stage::Vault {
                typed, new, first, ..
            } => {
                line(
                    y,
                    "This terminal's vault is locked".to_string(),
                    0,
                    term::style::BOLD,
                );
                let ask = match (new, first) {
                    (true, None) => format!("It has no password yet. Choose one (at least {} characters): it unlocks the vault after you were away.", crate::lock::MIN_PASSWORD),
                    (true, Some(_)) => "Once more, the same password:".to_string(),
                    (false, _) => "The vault's password, before the link is shown:".to_string(),
                };
                y += 2;
                para!(y, ask, 0, 0);
                let stars = "•".repeat(typed.chars().count());
                cursor = Some((4 + stars.chars().count() as u16, y));
                line(y, format!("  {stars}"), 0, 0);
                y += 2;
                para!(y, "psicl keeps this password nowhere. The vault locks again when nothing was asked of it for a while.", 9, 0);
                para!(y, crate::lock::WHILE_UNLOCKED, 11, 0);
            }
            Stage::Passphrase { account, typed } => {
                line(
                    y,
                    format!("The passphrase of the key `{account}` in this terminal's vault:"),
                    0,
                    0,
                );
                let stars = "•".repeat(typed.chars().count());
                cursor = Some((4 + stars.chars().count() as u16, y + 1));
                line(y + 1, format!("  {stars}"), 0, 0);
                y += 2;
            }
            Stage::KeyFile { fields, focus } => {
                line(
                    y,
                    "A key file: a PEM file, or a file holding a secp256k1 key in WIF.".to_string(),
                    0,
                    0,
                );
                let labels = ["Account   ", "Key file  ", "Passphrase"];
                for (i, label) in labels.iter().enumerate() {
                    let shown = if i == 2 {
                        "•".repeat(fields[i].chars().count())
                    } else {
                        fields[i].clone()
                    };
                    if i == *focus {
                        cursor = Some((2 + 12 + shown.chars().count() as u16, y + 2 + i as u16));
                    }
                    line(
                        y + 2 + i as u16,
                        format!("{label}  {shown}"),
                        0,
                        if i == *focus { term::style::BOLD } else { 0 },
                    );
                }
                line(
                    y + 6,
                    "The passphrase is a new one: the key is kept in the vault under it."
                        .to_string(),
                    9,
                    0,
                );
                y += 7;
            }
        }
        if !self.message.is_empty() {
            // (In rows of the screen's width: a refusal's last sentence says what to do, and must not be cut off.)
            y += 2;
            para!(y, self.message, 11, 0);
        }
        term::Frame {
            cols,
            rows,
            runs,
            cursor,
            hits: Some(hits).filter(|hits| !hits.is_empty()),
        }
    }
}

/// A sentence in rows of at most `width` characters, broken between words.
fn wrapped(text: &str, width: usize) -> Vec<String> {
    let mut rows: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match rows.last_mut() {
            Some(row) if row.chars().count() + 1 + word.chars().count() <= width => {
                row.push(' ');
                row.push_str(word);
            }
            _ => rows.push(word.to_string()),
        }
    }
    rows
}

/// Takes a key file into the vault under the account's name.
fn take_in(vault: &VaultClient, account: &str, path: &str, passphrase: &str) -> anyhow::Result<()> {
    use anyhow::{anyhow, Context};
    if account.parse::<psibase::AccountName>().is_err() {
        return Err(anyhow!("`{account}` is not an account name"));
    }
    if vault
        .names()
        .unwrap_or_default()
        .iter()
        .any(|name| name == account)
    {
        return Err(anyhow!(
            "A key named `{account}` is in the vault already: choose it in the list (Esc)."
        ));
    }
    if passphrase.is_empty() {
        return Err(anyhow!("A passphrase to keep the key under is needed."));
    }
    let file = match path.strip_prefix("~/") {
        Some(rest) => {
            std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(rest)
        }
        None => std::path::PathBuf::from(path),
    };
    let text = std::fs::read_to_string(&file)
        .with_context(|| format!("{} cannot be read", file.display()))?;
    vault.import(account, &text, passphrase).map(|_| ())
}

/// The node's refusal of a sign-in, as a person is told it.
pub fn plainly(account: &str, error: &str) -> anyhow::Error {
    let lower = error.to_lowercase();
    let text = if lower.contains("unknown account")
        || lower.contains("does not exist")
        || lower.contains("not found")
        || lower.contains("invalid account")
    {
        format!("There is no account `{account}` on this network.")
    } else if lower.contains(crate::node::KEY_REFUSED) {
        format!("This key is not {account}'s key on this network. Nothing was signed in.")
    } else {
        // (Any other refusal: the network's own words.)
        format!("The network could not be asked: {error}")
    };
    anyhow::anyhow!("{text}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Home;
    use crate::driver::tests::OwnHome;
    use crate::keep::Keep;

    /// A vault of the test's own, in a folder that goes with the test.
    fn a_vault(name: &str) -> (VaultClient, OwnHome) {
        let dir =
            std::env::temp_dir().join(format!("psicl-signin-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        (VaultClient::of_a_test(&Home(dir.clone())), OwnHome(dir))
    }

    fn press(screen: &mut SignIn, vault: &VaultClient, codes: &[&str]) {
        for code in codes {
            let key = Key {
                code: code.to_string(),
                ..Key::default()
            };
            screen.key(&key, vault);
        }
    }

    fn write(screen: &mut SignIn, vault: &VaultClient, text: &str) {
        for letter in text.chars() {
            press(screen, vault, &[letter.to_string().as_str()]);
        }
    }

    // The account typed for the browser sign-in is a NAME: the code this
    // terminal shows is made of the text typed here, and the page makes
    // it of the name typed there, which is never the text of a number.
    // For `#...` no link is shown and the person is told that a name is
    // wanted; the hashed name itself gets its link.
    #[test]
    fn the_browser_sign_in_is_started_for_a_name_and_not_for_a_numbers_text() {
        let (vault, _home) = a_vault("browser");
        let mut screen = SignIn::new("alice", Vec::new(), "")
            .given(Some("a passphrase".to_string()))
            .opening(Some(false))
            .on("net", "c0ffee");
        // "Sign in with your browser", then which account.
        press(&mut screen, &vault, &["Enter"]);
        write(&mut screen, &vault, "#lahl5g6q6hxia");
        press(&mut screen, &vault, &["Enter"]);
        assert!(
            !screen.waits_for_the_browser(),
            "a link is shown for a number's text"
        );
        assert_eq!(
            screen.message,
            "That is not an account's name. Type the account this terminal is to act as, or Esc."
        );
        // The same account, by its name.
        press(&mut screen, &vault, &["Esc", "Enter"]);
        write(&mut screen, &vault, "tkbznonku");
        press(&mut screen, &vault, &["Enter"]);
        assert!(screen.waits_for_the_browser(), "{}", screen.message);
    }

    // WHAT THE BROWSER DELIVERED IS TAKEN BY THE HAND-OFF WHOSE LISTENER IT
    // CAME TO, AND BY NO OTHER SCREEN OR HAND-OFF. (The loop gives the
    // screen whatever was handed over for its terminal: a hand-off that
    // is over may still have had a delivery on its way.)
    //
    // FAULTS CAUGHT: any hand-off's delivery taken; one taken after the
    // listener is gone (a paste came first).
    #[test]
    fn a_delivery_is_taken_by_the_hand_off_whose_listener_it_came_to_and_by_no_other() {
        use mpsc::TryRecvError::Disconnected;
        let (vault, _home) = a_vault("delivered");
        let far = Instant::now() + Duration::from_secs(300);
        // (No record sealed to this terminal: said on the screen and to the tab when it is taken.)
        let delivery = || {
            let (delivery, answer, _said) = Delivery::of_a_test("bm90IGEgcmVjb3Jk");
            (delivery, answer)
        };
        let (mut screen, id) = SignIn::waiting_for_a_test(far);
        // ANOTHER HAND-OFF'S: dropped. The screen waits on, and that tab's verdict is nobody's.
        let (other, answer) = delivery();
        assert!(!screen.delivered(id + 1, other, &vault));
        assert!(screen.waits_for_the_browser() && screen.message.is_empty());
        assert_eq!(answer.try_recv(), Err(Disconnected));
        // THIS HAND-OFF'S: taken. It does not open, which the screen and the tab say, and the hand-off
        // is over, as with any delivery that does not open.
        let (this, answer) = delivery();
        assert!(screen.delivered(id, this, &vault));
        assert!(!screen.waits_for_the_browser() && !screen.message.is_empty());
        assert_eq!(answer.try_recv(), Ok(Err(screen.message.clone())));
        // A screen that waits for no browser takes none.
        let (late, answer) = delivery();
        assert!(!screen.delivered(id, late, &vault));
        assert_eq!(answer.try_recv(), Err(Disconnected));
        // THE LISTENER IS GONE (a paste came first): what it still had on its way is not taken.
        let (mut screen, id) = SignIn::waiting_for_a_test(far);
        if let Stage::Waiting(handoff) = &mut screen.stage {
            handoff.listener = None;
        }
        let (late, answer) = delivery();
        assert!(!screen.delivered(id, late, &vault));
        assert!(screen.waits_for_the_browser() && screen.message.is_empty());
        assert_eq!(answer.try_recv(), Err(Disconnected));
    }

    // A SIGN-IN THAT CAME FROM THE BROWSER ENDS ITS SESSION WHEN THE TAB IS
    // ANSWERED, AND NOT BEFORE: `succeeded` returns when the listener's
    // thread has written the tab's page and said so, or when the limit of
    // the wait for that is over. (The tab is no socket, and it is answered
    // by the code a listener's thread answers with: no port is opened.)
    //
    // FAULTS CAUGHT: the session ends before the answer is written (no
    // wait at all; the pause of 150 ms that was here before); a thread
    // that says so before it wrote; a thread that never says so holds
    // the session, or the wait for it is over before its limit.
    #[test]
    fn a_sign_in_from_the_browser_ends_its_session_when_the_tab_is_answered_and_not_before() {
        // The screen as it is while the node is asked about a key that a tab delivered.
        let working = |delivery: Delivery| {
            let mut screen = SignIn::new("", Vec::new(), "").on("psibase.example", "c0ffee");
            screen.stage = Stage::Working(Attempt {
                account: "alice".to_string(),
                key: "alice".to_string(),
                imported: true,
            });
            screen.tab = Some((delivery.verdict, delivery.answered));
            screen
        };

        // THE TAB'S PAGE TAKES ITS TIME TO BE WRITTEN: the tab takes nothing before it is let through,
        // which is 300 ms after the node's yes, or when the session has ended.
        let (tab, written, let_through) = handoff::HeldTab::new();
        let mut screen = working(Delivery::with_a_tab(tab));
        let (ended, end) = mpsc::channel::<()>();
        let beside = std::thread::spawn(move || {
            let _ = end.recv_timeout(Duration::from_millis(300));
            let _ = let_through.send(());
        });
        screen.succeeded_within(Duration::from_secs(10));
        // What the tab had when the session ended: its whole page.
        let page = String::from_utf8(written.lock().unwrap().clone()).unwrap();
        let _ = ended.send(());
        beside.join().unwrap();
        assert!(
            page.ends_with("</html>"),
            "the session ended and the tab's page was not written: {page:?}"
        );
        assert!(
            page.contains("The terminal is signed in as alice on psibase.example."),
            "{page}"
        );

        // A THREAD THAT NEVER SAYS SO does not hold the session: it ends when the limit of the wait is
        // over, a second, and not before. The verdict was given all the same. (The screen is on a
        // thread of its own: a wait with no end is seen here, and hangs nothing.)
        let (delivery, answer, silent) = Delivery::of_a_test("");
        let mut screen = working(delivery);
        let (tx, session) = mpsc::channel();
        std::thread::spawn(move || {
            let started = Instant::now();
            screen.succeeded();
            let _ = tx.send(started.elapsed() >= handoff::ANSWERED_WAIT);
        });
        assert_eq!(
            session.recv_timeout(Duration::from_secs(10)),
            Ok(true),
            "whether the session ended, and whether the limit of the wait was over by then"
        );
        let signed_in: handoff::Verdict = Ok(("alice".to_string(), "psibase.example".to_string()));
        assert_eq!(answer.try_recv(), Ok(signed_in));
        drop(silent);
    }

    // THE SCREEN SAYS WHEN IT NEXT CHANGES BY TIME ALONE, AND SAYS SO ONLY
    // WHILE IT SHOWS SOMETHING THAT DOES: the countdown, to its next whole
    // second; the wait for a terminal's answer, to its end. (Times are
    // given: nothing here waits.)
    //
    // FAULTS CAUGHT: no wake for the countdown; a wake a second whatever
    // the countdown shows; a wake for a screen that shows no time; the
    // end of the wait for the browser not acted on.
    #[test]
    fn the_screen_says_when_its_countdown_next_changes_and_nothing_when_it_shows_none() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        // The list: nothing on it changes with time.
        let screen = SignIn::new("alice", Vec::new(), "");
        assert_eq!(screen.wake_ms_at(at(0)), None);
        // THE WAIT FOR THE BROWSER, 300 s: the countdown shows whole seconds.
        let (mut screen, _) = SignIn::waiting_for_a_test(at(300_000));
        assert_eq!(screen.wake_ms_at(at(0)), Some(1));
        assert_eq!(screen.wake_ms_at(at(250)), Some(751));
        assert_eq!(screen.wake_ms_at(at(299_999)), Some(2));
        assert!(!screen.time_passed_at(at(299_999)) && screen.waits_for_the_browser());
        // It is over: the text to paste is the way left, and nothing changes with time any more.
        assert!(screen.time_passed_at(at(300_000)));
        assert!(matches!(screen.stage, Stage::Paste { .. }));
        assert_eq!(
            screen.message,
            "No browser reached this terminal in time. If the page shows a response, paste it; or Esc and start again."
        );
        assert_eq!(screen.wake_ms_at(at(300_000)), None);
        assert!(!screen.time_passed_at(at(400_000)));
        // THE WAIT FOR A TERMINAL'S ANSWER (a broker process): 3 s from when the terminal was asked.
        let asking = |told: bool| Stage::Asking {
            account: "bob".to_string(),
            since: at(1000),
            told,
        };
        screen.stage = asking(false);
        assert_eq!(screen.wake_ms_at(at(1500)), None);
        screen.stage = asking(true);
        assert_eq!(screen.wake_ms_at(at(1500)), Some(2501));
        assert!(!screen.time_passed_at(at(3999)));
        assert!(screen.time_passed_at(at(4000)));
        assert!(matches!(screen.stage, Stage::Passphrase { .. }));
        assert_eq!(screen.wake_ms_at(at(4000)), None);
    }

    // A key file is taken in under an account's NAME. For the text of a
    // number the person is told so, in the words for a name that is none,
    // and not what a key's file may be called; the hashed name itself is
    // taken, and is the one key the vault then has.
    #[test]
    fn a_key_file_is_taken_in_under_a_name_and_not_under_a_numbers_text() {
        use p256::pkcs8::EncodePrivateKey;
        let (vault, home) = a_vault("keyfile");
        let file = home.0.join("a-key.pem");
        let key = p256::SecretKey::from_slice(&[7; 32])
            .unwrap()
            .to_pkcs8_pem(p256::pkcs8::LineEnding::LF)
            .unwrap();
        std::fs::write(&file, key.as_bytes()).unwrap();
        let path = file.to_str().unwrap();
        let refused = take_in(&vault, "#lahl5g6q6hxia", path, "a passphrase").unwrap_err();
        assert_eq!(
            refused.to_string(),
            "`#lahl5g6q6hxia` is not an account name"
        );
        take_in(&vault, "tkbznonku", path, "a passphrase").unwrap();
        assert_eq!(vault.names().unwrap(), ["tkbznonku"]);
    }

    // -----------------------------------------------------------------
    // THE KEY'S FILE AND THE PASSPHRASE PSICL KEEPS FOR IT
    //
    // Two records with two writers: the key's file in the vault, under a
    // passphrase; and that passphrase, kept where the next psicl finds
    // it. The rows below read BOTH after a hand-off from the browser,
    // whatever it came to: what the terminal's store holds for alice's
    // key (`Keep::kept`), and whether that opens the file that stands
    // under her name in the vault (`VaultClient::opens`, the vault
    // unlocked for the question). Nothing here reads a source text.

    /// The first password of a test's vault (`VaultClient::of_a_test`).
    const PASSWORD: &str = "a test's own password";

    /// A signing key as the browser hands one over (a PKCS #8 PEM document).
    fn signing_key(seed: u8) -> String {
        use p256::pkcs8::EncodePrivateKey;
        p256::SecretKey::from_slice(&[seed; 32])
            .unwrap()
            .to_pkcs8_pem(p256::pkcs8::LineEnding::LF)
            .unwrap()
            .to_string()
    }

    /// A vault secret as a passkey gives one: 32 bytes, hex.
    fn a_secret() -> String {
        "01".repeat(32)
    }

    /// The kept passphrases of a terminal on a test's home: the file, as
    /// a home has it where the system's store is not used.
    fn a_store(home: &OwnHome) -> std::sync::Arc<Keep> {
        std::sync::Arc::new(Keep::with(None, home.0.join("passphrases")))
    }

    /// A screen that waits for the browser's record for alice, in a
    /// process that knows `kept` of kept passphrases. The key to come
    /// goes under a passphrase psicl made, chosen as `browser` chooses it.
    fn waiting(kept: Kept) -> (SignIn, u64) {
        let (screen, id) = SignIn::waiting_for_a_test(Instant::now() + Duration::from_secs(300));
        let mut screen = screen.keeping(kept);
        let (passphrase, in_file) = screen
            .kept
            .fresh()
            .unwrap()
            .expect("a process with a passphrase for a key to come");
        if let Stage::Waiting(handoff) = &mut screen.stage {
            handoff.passphrase = passphrase;
            handoff.made = true;
            handoff.in_file = in_file;
        }
        (screen, id)
    }

    /// What the sign-in page posts to that screen: alice's record with
    /// the signing key of `seed` and the vault secret `secret`, sealed to
    /// the screen's one-time key. With it: where the tab's verdict comes
    /// out. (No listener's thread answers this tab: the end that would
    /// say so is dropped here, and nothing waits for it.)
    fn posted(
        screen: &SignIn,
        seed: u8,
        secret: &str,
    ) -> (Delivery, mpsc::Receiver<handoff::Verdict>) {
        let Stage::Waiting(handoff) = &screen.stage else {
            panic!("the screen waits for no browser");
        };
        let record = handoff::Record {
            v: handoff::VERSION,
            chain: "c4".repeat(32),
            account: "alice".to_string(),
            // (Nothing on this road reads the type's word.)
            key_type: "p256".to_string(),
            private_key: signing_key(seed),
            expires: now_seconds() + 300,
            secret: secret.to_string(),
        };
        let sealed = handoff::seal(
            &handoff.offer.secret.public_key(),
            &handoff.offer.info(),
            &serde_json::to_vec(&record).unwrap(),
            &p256::SecretKey::from_slice(&[0x22; 32]).unwrap(),
        )
        .unwrap();
        let (delivery, answer, _) = Delivery::of_a_test(&handoff::b64(&sealed));
        (delivery, answer)
    }

    /// THE ROWS' TWO SIDES: whether what the terminal's store keeps for
    /// alice's key opens the file that stands under her name in the vault.
    fn kept_opens(vault: &VaultClient, store: &Keep) -> bool {
        store
            .kept("alice")
            .iter()
            .any(|kept| vault.opens("alice", kept))
    }

    /// ALICE SIGNED IN HERE THROUGH THE BROWSER BEFORE, in the process
    /// that sits at the terminal, the vault unlocked: her key (of seed 7)
    /// is on file under a passphrase psicl made, and the terminal's store
    /// keeps that passphrase. Looked at before a row goes on: what is
    /// kept opens the file.
    fn alice_signed_in_before(vault: &VaultClient, store: &std::sync::Arc<Keep>) {
        let (mut screen, id) = waiting(Kept::Own(store.clone()));
        let (delivery, _answer) = posted(&screen, 7, &a_secret());
        assert!(screen.delivered(id, delivery, vault));
        assert!(screen.attempt.is_some(), "{}", screen.message);
        assert!(
            kept_opens(vault, store),
            "before the road: what is kept does not open alice's key"
        );
    }

    /// THE TERMINAL'S PART on road 1: where the screen of its broker
    /// process has a key to tell it ([`SignIn::keeps`], sent as the
    /// record `keep`), the terminal keeps for that key the NEW passphrase
    /// it lent, in place of what it kept (as `main`'s keeper does).
    fn the_terminal_keeps_what_it_is_told(screen: &mut SignIn, store: &Keep, new: &str) {
        if let Some(name) = screen.keeps() {
            store.keep(&name, new).unwrap();
        }
    }

    // ROAD 1, THE SAME KEY STOOD. A terminal that is signed in as alice is
    // attached to her broker process and lent it what it keeps for her
    // key, with a new passphrase for a key to come. The vault is locked
    // when the browser's record for alice arrives (she signs in again:
    // the key is the one on file). The vault takes it in. THEN: what the
    // terminal keeps for alice's key opens her key's file.
    //
    // FAULTS CAUGHT: the file written anew under the lent new passphrase
    // where the terminal keeps one for that key already; and, the key
    // under the one it keeps, the terminal told to keep the new one all
    // the same. Each way what it keeps opens nothing, and the person is
    // asked for a passphrase nobody was shown.
    #[test]
    fn a_locked_hand_off_in_a_broker_process_leaves_the_key_that_stood_under_what_is_kept() {
        let (vault, home) = a_vault("road-1-same");
        let store = a_store(&home);
        alice_signed_in_before(&vault, &store);
        let lent = crate::keep::lend(&store, Some("alice"));
        let new = lent.fresh.clone().expect("a new passphrase is lent");
        vault.lock_now().unwrap();
        let (mut screen, id) = waiting(Kept::Lent(lent));
        let (delivery, answer) = posted(&screen, 7, &a_secret());
        assert!(screen.delivered(id, delivery, &vault));
        // (The road: taken in, and the terminal acts as nobody new.)
        assert!(
            screen.message.contains("its vault is locked") && screen.attempt.is_none(),
            "{}",
            screen.message
        );
        assert_eq!(answer.try_recv(), Ok(Err(screen.message.clone())));
        the_terminal_keeps_what_it_is_told(&mut screen, &store, &new);
        vault.unlock_vault(PASSWORD).unwrap();
        assert!(
            kept_opens(&vault, &store),
            "after a locked hand-off of the key that stood, what the terminal keeps for alice's key does not open her key's file"
        );
    }

    // ROAD 1, NOTHING STOOD. The terminal is signed in as bob and attached
    // to his broker process; alice signs in on it through the browser
    // while the vault is locked. The vault takes her keys in, and the
    // terminal does what it is told. THEN: what the terminal keeps for
    // alice's key opens her key's file.
    //
    // FAULT CAUGHT: the key put under the lent passphrase and the
    // terminal never told: nothing is kept for a key that is on file.
    #[test]
    fn a_locked_hand_off_in_a_broker_process_leaves_a_new_key_under_what_is_kept() {
        let (vault, home) = a_vault("road-1-new");
        let store = a_store(&home);
        store.keep("bob", "kept-for-bobs-key").unwrap();
        let lent = crate::keep::lend(&store, Some("bob"));
        let new = lent.fresh.clone().expect("a new passphrase is lent");
        vault.lock_now().unwrap();
        let (mut screen, id) = waiting(Kept::Lent(lent));
        let (delivery, answer) = posted(&screen, 7, &a_secret());
        assert!(screen.delivered(id, delivery, &vault));
        // (The road: taken in, and the terminal acts as nobody new.)
        assert!(
            screen.message.contains("its vault is locked") && screen.attempt.is_none(),
            "{}",
            screen.message
        );
        assert_eq!(answer.try_recv(), Ok(Err(screen.message.clone())));
        the_terminal_keeps_what_it_is_told(&mut screen, &store, &new);
        vault.unlock_vault(PASSWORD).unwrap();
        assert_eq!(vault.names().unwrap(), ["alice"]);
        assert!(
            kept_opens(&vault, &store),
            "after a locked hand-off of a new key, what the terminal keeps for alice's key does not open her key's file"
        );
    }

    // ROAD 1, ANOTHER ACCOUNT'S SAME KEY STOOD. alice signed in on this
    // terminal before; it is signed in as bob now and attached to his
    // broker process, which it lent what it keeps for BOB's key and no
    // other. The vault is locked when the browser's record for alice
    // arrives, with the key that is on file. The vault takes it in, and
    // the terminal does what it is told. THEN: what the terminal keeps
    // for alice's key opens her key's file.
    //
    // FAULT CAUGHT: the file written anew under the lent passphrase and
    // the terminal never told: what it keeps for alice's key is the one
    // from before, which opens nothing now.
    #[test]
    fn a_locked_hand_off_in_another_accounts_broker_process_leaves_the_key_that_stood_under_what_is_kept(
    ) {
        let (vault, home) = a_vault("road-1-other");
        let store = a_store(&home);
        alice_signed_in_before(&vault, &store);
        store.keep("bob", "kept-for-bobs-key").unwrap();
        let lent = crate::keep::lend(&store, Some("bob"));
        let new = lent.fresh.clone().expect("a new passphrase is lent");
        vault.lock_now().unwrap();
        let (mut screen, id) = waiting(Kept::Lent(lent));
        let (delivery, answer) = posted(&screen, 7, &a_secret());
        assert!(screen.delivered(id, delivery, &vault));
        // (The road: taken in, and the terminal acts as nobody new.)
        assert!(
            screen.message.contains("its vault is locked") && screen.attempt.is_none(),
            "{}",
            screen.message
        );
        assert_eq!(answer.try_recv(), Ok(Err(screen.message.clone())));
        the_terminal_keeps_what_it_is_told(&mut screen, &store, &new);
        vault.unlock_vault(PASSWORD).unwrap();
        assert!(
            kept_opens(&vault, &store),
            "after a locked hand-off of the key that stood, in another account's broker process, what the terminal keeps for alice's key does not open her key's file"
        );
    }

    // ROAD 2, THE VAULT REFUSES. In the process that sits at the terminal:
    // alice's key is on file and its passphrase kept; the vault is locked
    // when a record with ANOTHER signing key for alice arrives. The vault
    // refuses it and changes nothing. THEN: what the terminal keeps for
    // alice's key opens her key's file, as before.
    //
    // FAULT CAUGHT: the new passphrase kept in place of the old one before
    // the vault is asked, and removed when it refuses: nothing is kept
    // for the key that stands.
    #[test]
    fn a_hand_off_the_vault_refuses_leaves_what_is_kept_for_the_key_that_stands() {
        let (vault, home) = a_vault("road-2-refused");
        let store = a_store(&home);
        alice_signed_in_before(&vault, &store);
        let file = || std::fs::read(home.0.join("keys").join("alice.key")).unwrap();
        let stood = file();
        vault.lock_now().unwrap();
        let (mut screen, id) = waiting(Kept::Own(store.clone()));
        let (delivery, answer) = posted(&screen, 8, &a_secret());
        assert!(screen.delivered(id, delivery, &vault));
        // (The road: refused, in the vault's words, and the file is the one that stood.)
        assert!(
            screen.message.contains("Nothing was taken in") && screen.attempt.is_none(),
            "{}",
            screen.message
        );
        assert_eq!(answer.try_recv(), Ok(Err(screen.message.clone())));
        assert_eq!(file(), stood);
        vault.unlock_vault(PASSWORD).unwrap();
        assert!(
            kept_opens(&vault, &store),
            "after a hand-off the vault refused, what the terminal keeps for alice's key does not open her key's file"
        );
    }

    // ROAD 2, THE RECORD HAS NO VAULT SECRET. In the process that sits at
    // the terminal, the vault unlocked: alice's key is on file under a
    // passphrase of her own (taken in from a key file: psicl keeps none
    // for it); a record for alice arrives whose vault secret is not one.
    // Nobody is signed in and the vault is not asked. THEN: psicl keeps
    // nothing for alice's key that does not open her key's file.
    //
    // FAULT CAUGHT: a new passphrase kept before the record's secret is
    // read, and left there: it opens nothing.
    #[test]
    fn a_hand_off_with_no_vault_secret_keeps_nothing_that_does_not_open_the_key_that_stands() {
        let (vault, home) = a_vault("road-2-secret");
        let store = a_store(&home);
        let file = home.0.join("a-key.pem");
        std::fs::write(&file, signing_key(7)).unwrap();
        take_in(&vault, "alice", file.to_str().unwrap(), "her own").unwrap();
        assert!(store.kept("alice").is_empty() && vault.opens("alice", "her own"));
        let (mut screen, id) = waiting(Kept::Own(store.clone()));
        let (delivery, answer) = posted(&screen, 7, "no vault secret");
        assert!(screen.delivered(id, delivery, &vault));
        // (The road: nobody is signed in, said on the screen and to the tab.)
        assert_eq!(
            screen.message,
            "The response's vault secret is not one. Nothing was signed in."
        );
        assert_eq!(answer.try_recv(), Ok(Err(screen.message.clone())));
        let kept = store.kept("alice");
        assert!(
            kept.iter().all(|kept| vault.opens("alice", kept)),
            "after a hand-off with no vault secret, psicl keeps for alice's key what does not open her key's file ({} kept)",
            kept.len()
        );
    }

    // SIGNING IN AGAIN THROUGH A BROKER PROCESS, the vault unlocked. The
    // terminal is signed in as alice and lent its broker process what it
    // keeps for her key, with a new passphrase for a key to come; her
    // record arrives with the key that is on file, and the node takes the
    // sign-in. The terminal then does what the screen's word tells it, as
    // `main` does when the session ends: where `Signed::lent_used` says
    // so, it keeps the new passphrase it lent. THEN: what the terminal
    // keeps for alice's key opens her key's file.
    //
    // FAULT CAUGHT: the terminal told to keep the new passphrase it lent
    // where the key went under the one it keeps already: what it keeps
    // then opens nothing.
    #[test]
    fn signing_in_again_through_a_broker_process_leaves_the_key_under_what_the_terminal_keeps() {
        let (vault, home) = a_vault("again-lent");
        let store = a_store(&home);
        alice_signed_in_before(&vault, &store);
        let lent = crate::keep::lend(&store, Some("alice"));
        let new = lent.fresh.clone().expect("a new passphrase is lent");
        let (mut screen, id) = waiting(Kept::Lent(lent));
        let (delivery, _answer) = posted(&screen, 7, &a_secret());
        assert!(screen.delivered(id, delivery, &vault));
        assert!(screen.attempt.take().is_some(), "{}", screen.message);
        // (The node said yes; then the terminal's part.)
        if screen.succeeded().lent_used {
            store.keep("alice", &new).unwrap();
        }
        assert!(
            kept_opens(&vault, &store),
            "after signing in again through a broker process, what the terminal keeps for alice's key does not open her key's file"
        );
    }

    // SIGNING IN AGAIN IN THE PROCESS THAT SITS AT THE TERMINAL, whose
    // passphrases rest in a file: the key goes under the passphrase that
    // is kept already, and the screen's word still says where that one
    // rests (`Signed::in_file`: `main` prints the file's notice for it,
    // as after the first sign-in).
    //
    // FAULT CAUGHT: nothing said of the file where no new passphrase was
    // kept.
    #[test]
    fn signing_in_again_at_the_terminal_still_says_that_the_passphrase_rests_in_a_file() {
        let (vault, home) = a_vault("again-own");
        let store = a_store(&home);
        alice_signed_in_before(&vault, &store);
        let (mut screen, id) = waiting(Kept::Own(store.clone()));
        let (delivery, _answer) = posted(&screen, 7, &a_secret());
        assert!(screen.delivered(id, delivery, &vault));
        assert!(screen.attempt.take().is_some(), "{}", screen.message);
        assert!(
            screen.succeeded().in_file,
            "after signing in again at the terminal, the screen does not say that the passphrase rests in a file"
        );
    }
}

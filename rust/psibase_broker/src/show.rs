//! A CHAIN OF REQUESTS THAT ONLY READS, and the one table of what it is
//! refused.
//!
//! A view's request at the root of a chain can be marked ([`OnlyReads`]):
//! nobody pressed anything to have something done, so nothing is done
//! from it. Every host call a module makes in a chain under such a root
//! is looked up HERE, once, by the broker, before any host is handed it,
//! whichever plugin makes it: the plugin the view asked and every plugin
//! that one calls. So every host refuses the same call in the same words.
//!
//! There are two marks, and the table says for each call under which it
//! is refused ([`refused`]). Its cases are with the broker's, where the
//! look-up is: each call of the table is made there under each mark.

/// Why the chain under a root only reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnlyReads {
    /// The dock asked an app's plugin for itself, with no press of the
    /// person behind it.
    Dock,
    /// The call shows a stored action: the owning app's own page or view
    /// asked its plugin what the action is.
    Show,
}

impl OnlyReads {
    /// The words a module is refused in, after the name of the host call
    /// it made and a colon.
    pub fn words(self) -> &'static str {
        match self {
            OnlyReads::Dock => {
                "this call may only read: the dock asked for itself, with no press of the person behind it"
            }
            OnlyReads::Show => {
                "this call may only read: it shows a stored action, and nothing is done from it"
            }
        }
    }
}

/// WHAT IS REFUSED UNDER EITHER MARK.
///   - a transaction, every call of one (nothing is signed, and none is
///     opened, added to, proved for or dropped);
///   - the person's keys: a secret opened, a signature, a key queued to be
///     published, a sealed module run, the vault's own keys and phrases,
///     and the vault's answer to an ask;
///   - a host outside the network;
///   - anybody shown or asked anything: a view put before the person, a
///     question, the question whether an app may send in the background,
///     a show of stored actions, and the file chooser with the four calls
///     that read and write by a chosen file.
const UNDER_EITHER: [&str; 32] = [
    "submit",
    "submit_with",
    "submit_under",
    "tx_open",
    "tx_callers",
    "tx_add",
    "tx_add_allowed",
    "tx_prove",
    "tx_submit",
    "tx_drop",
    "app_decap",
    "app_sign",
    "app_publish",
    "sealed_run",
    "sealed_run_shared",
    "vault_status",
    "vault_xpub",
    "vault_sign",
    "vault_names",
    "vault_ticket",
    "key_answer",
    "outside",
    "present",
    "ask",
    "background_ask",
    "show",
    "pick_files",
    "file_info",
    "read_file",
    "save_file",
    "write_file",
    "finish_file",
];

/// WHAT A CALL THAT SHOWS A STORED ACTION IS REFUSED BESIDE: the plugin
/// library's sentence for such a call is what a plugin's author reads, and
/// the table refuses what that sentence names. Nothing is done from a
/// show, so no presentation is ended from it either; a wake is how a
/// plugin does something later; and sealing and opening an app's data
/// uses the person's key. (The dock's own read is let through all five,
/// as it was before this table.)
const UNDER_A_SHOW: [&str; 5] = ["dismiss", "dismiss_to", "wake_at", "app_seal", "app_open"];

/// Whether the host call `method` is refused to a module in a chain whose
/// root is marked `mark`. What is not refused: a read (`query`, `read`,
/// `read_at`, `subscribe`), the module's tables and events, a call to
/// another plugin, the app's public keys, the names of accounts, which
/// code checks a key, a pause, whether sending in the background is
/// switched on, and the making and the opening of an ask.
pub fn refused(mark: OnlyReads, method: &str) -> bool {
    UNDER_EITHER.contains(&method) || (mark == OnlyReads::Show && UNDER_A_SHOW.contains(&method))
}

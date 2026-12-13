//! The Hosts registry, for an app's client plugin and for the Hosts page.
//!
//! WHAT IT ANSWERS IS THE CHAIN'S WORD, read through the person's own node
//! (the plugin's query of the service `hosts`): never anything a host said
//! about itself. A row here is a CLAIM by an account ("I serve from this
//! domain, and my nodes sign with this key"). It is believed only when the
//! node at the domain signs a fresh challenge with that key
//! (`packages/local/XFiles/XFILES.md`, "The two-way binding"): the asking
//! plugin makes that check, with the key it got HERE.
//!
//! Reading asks nobody anything and may be done by any app's plugin for a
//! signed-in account. Changing (a listing, a review, an account's own list
//! of hosts) is for the Hosts app's own page, or the person's own
//! terminal.

use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "hosts";

/// The most hosts an account lists (the service's `MAX_MY_HOSTS`).
pub const MAX_MY_HOSTS: usize = 5;

/// What the registry says of a host account.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Host {
    pub account: String,
    pub name: String,
    pub pitch: String,
    pub props: Vec<String>,
    pub about: String,
    /// "files", "mailbox", "relay": what it says it offers.
    pub services: Vec<String>,
    /// ISO 3166-1 alpha-2, as the host states them. Nobody checks them.
    pub countries: Vec<String>,
    /// The domains the account CLAIMS.
    pub domains: Vec<String>,
    /// The key its nodes sign with: 33 bytes, or empty (it has published
    /// none: it cannot be verified, and nothing is sent to it).
    pub key: Vec<u8>,
    /// Prices in the smallest unit of the network's token, as digits.
    /// Storage: for one GB for thirty days. Traffic: for one GB.
    /// Processing: for one second.
    pub storage_price: String,
    pub net_price: String,
    pub cpu_price: String,
    pub credit_limit: String,
    /// When it registered (seconds).
    pub since: u32,
    pub reviews: u64,
    /// The average of its reviews in tenths of a star (46: 4.6); 0 with none.
    pub tenths: u32,
    /// How many of 5, 4, 3, 2, 1 stars.
    pub bars: Vec<u32>,
    /// Accounts whose first host it is, and accounts that list it. Counts
    /// of ACCOUNTS, not of people.
    pub primary: u32,
    pub listed: u32,
    /// It is one of the network's block producers now.
    pub producer: bool,
}

interface! {
    pub trait Api = "hosts" {
        fn login(user: String, service: String, chain: String);

        // ---- for any app's plugin, and the page: reads ----
        /// One host. None: the account is not a registered host.
        fn host(account: String) -> Option<Host>;
        /// The accounts that claim `domain` (at most 20). More than one
        /// may: the one whose key the node at the domain signs with is it.
        fn claimants(domain: String) -> Vec<String>;
        /// An account's public, ordered list of hosts (`account` empty:
        /// the signed-in account's). The first is its first choice.
        fn hosts_of(account: String) -> Vec<String>;
        /// The host `account` takes its inbox at (the one of its list it
        /// named, or the first):
        /// where somebody who writes to it posts. Told to any signed-in
        /// account unless `account` hid it (`hide_inbox`). None: it has
        /// no host, or it is not told; the two are answered alike.
        fn inbox_of(account: String) -> Option<String>;
    }
}

interface! {
    /// WHAT AN ACCOUNT PAID A HOST IN ADVANCE (`DESIGN.md`, "Paid in
    /// advance"): the actions of the service `hosts`, each one
    /// transaction the person is shown and signs. FOR THE HOSTS APP'S OWN
    /// PAGE, and nobody else. Each answers the transaction's id.
    ///
    /// PAYING IN is not here: it is the account's own transfer in the
    /// token ledger to its deposit's address (the query `deposit` gives
    /// it), which the wallet makes.
    pub trait Deposits = "hosts.deposits" {
        /// The signed-in account tells `host` it will take back what it
        /// paid in: the host's notice time starts now.
        fn give_notice(host: String) -> String;
        /// The notice is withdrawn: the deposit stays.
        fn cancel_notice(host: String) -> String;
        /// The notice time over, what is left of the deposit with `host`
        /// returns to the signed-in account.
        fn take_back(host: String) -> String;
        /// The signed-in account, a host, says how long its notice time
        /// is (seconds, at most ninety days), for notices given from now.
        fn set_notice(seconds: u32) -> String;
        /// The signed-in account, a host, draws `amount` (digits, the
        /// token's smallest unit) from what `account` paid it in, naming
        /// the app and month (year * 100 + month) it is for and the
        /// digest of the statement it signed (32 bytes). Never more than
        /// is there.
        fn claim(account: String, app: String, period: u32, amount: String, statement: Vec<u8>) -> String;
    }
}

interface! {
    /// WHAT THE SIGNED-IN ACCOUNT SAYS IN THE REGISTRY: its own list of
    /// hosts and its review of a host. Each is one transaction the person
    /// is shown and signs. FOR THE HOSTS APP'S OWN PAGE, OR THE PERSON'S OWN
    /// TERMINAL (`clpsi call` counts as the app's page), and nobody else.
    /// Each answers the transaction's id.
    pub trait Own = "hosts.own" {
        /// Replaces the account's list of hosts, in this order (at most
        /// `MAX_MY_HOSTS`, none twice; empty: no list). The list is told
        /// to the account alone until it shows some of it (`show_hosts`).
        fn set_my_hosts(hosts: Vec<String>) -> String;
        /// Which hosts of the account's list anybody may see it lists
        /// (each of the list, none twice; empty: none). Replaces the choice.
        fn show_hosts(hosts: Vec<String>) -> String;
        /// Which host of the account's list it takes its inbox at (empty:
        /// the first of the list).
        fn set_inbox(host: String) -> String;
        /// Whether the host the account takes its inbox at is hidden from
        /// other signed-in accounts (it is not, until this says so).
        /// Hidden: somebody not in contact with the account cannot write
        /// to it while it is offline; nothing goes to the chain instead.
        fn hide_inbox(hidden: bool) -> String;
        /// The account's one review of `host` (1 to 5 stars); sending
        /// again replaces it.
        fn post_review(host: String, stars: u8, text: String) -> String;
        /// Takes the account's review of `host` away.
        fn remove_review(host: String) -> String;
    }
}

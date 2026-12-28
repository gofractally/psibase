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

/// THE SIGNED-IN ACCOUNT'S CAP FOR ONE HOST: the most that host may draw
/// from what the account paid it in advance, in one calendar month.
/// Amounts are digits, in the token's smallest unit.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Cap {
    /// "0": no cap is set, and the host draws nothing.
    pub cap: String,
    /// A lower cap that holds from the month `lower_from` (year * 100 +
    /// month); `lower_from` 0: none is waiting.
    pub lower: String,
    pub lower_from: u32,
    /// This month (year * 100 + month), and what the host drew in it.
    pub month: u32,
    pub drawn: String,
}

interface! {
    pub trait Api = "hosts" {
        fn login(user: String, service: String, chain: String);

        // ---- for any app's plugin, and the page: reads (but `my_cap`) ----
        /// One host. None: the account is not a registered host.
        fn host(account: String) -> Option<Host>;
        /// The accounts that claim `domain` (at most 20). More than one
        /// may: the one whose key the node at the domain signs with is it.
        fn claimants(domain: String) -> Vec<String>;
        /// An account's published, ordered list of hosts (`account`
        /// empty: the signed-in account's): the whole list, to any
        /// signed-in account. The first is its first choice. These hosts
        /// hold its inbox and outbox: one who writes to it while it is
        /// offline tries them in this order.
        fn hosts_of(account: String) -> Vec<String>;
        /// The signed-in account's own cap for `host` (the chain tells it
        /// to the account and to that host only). ANSWERED TO THE HOSTS
        /// APP'S OWN PAGE ONLY: no other app's plugin, the dock's no more
        /// than another, is told what the person lets a host draw, nor
        /// what it drew.
        fn my_cap(host: String) -> Cap;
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
    /// it), which the wallet makes. A DEPOSIT COUNTS ONLY WITH A CAP
    /// (`set_cap`): without one the host can neither draw it nor count it.
    pub trait Deposits = "hosts.deposits" {
        /// THE CAP: the most `host` may draw from the signed-in account's
        /// deposit in one calendar month (digits, the token's smallest
        /// unit). Raised at once; lowered from the next month ("0": from
        /// then the host draws nothing). The first cap is more than
        /// nothing.
        fn set_cap(host: String, cap: String) -> String;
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
    /// TERMINAL (`psicl call` counts as the app's page), and nobody else.
    /// Each answers the transaction's id.
    pub trait Own = "hosts.own" {
        /// Replaces the account's list of hosts, in this order (at most
        /// `MAX_MY_HOSTS`, none twice; empty: no list). The list is
        /// PUBLISHED: any signed-in account is told all of it.
        fn set_my_hosts(hosts: Vec<String>) -> String;
        /// The account's one review of `host` (1 to 5 stars); sending
        /// again replaces it.
        fn post_review(host: String, stars: u8, text: String) -> String;
        /// Takes the account's review of `host` away.
        fn remove_review(host: String) -> String;
    }
}

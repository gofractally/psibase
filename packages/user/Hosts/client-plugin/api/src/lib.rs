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
//! of hosts) is for the Hosts app's own page.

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
    }
}

interface! {
    /// WHAT THE SIGNED-IN ACCOUNT SAYS IN THE REGISTRY: its own list of
    /// hosts and its review of a host. Each is one transaction the person
    /// is shown and signs. FOR THE HOSTS APP'S OWN PAGE, and nobody else.
    /// Each answers the transaction's id.
    pub trait Own = "hosts.own" {
        /// Replaces the account's public list of hosts, in this order (at
        /// most `MAX_MY_HOSTS`, none twice; empty: no list).
        fn set_my_hosts(hosts: Vec<String>) -> String;
        /// The account's one review of `host` (1 to 5 stars); sending
        /// again replaces it.
        fn post_review(host: String, stars: u8, text: String) -> String;
        /// Takes the account's review of `host` away.
        fn remove_review(host: String) -> String;
    }
}

//! HOSTS: the registry and the listings of the network's hosts
//! (gofractally/psibase#2331, where this service was called `provider`).
//!
//! A host is an account that runs one or more nodes. It states, on chain:
//! the domains it serves from, addresses for when DNS does not work, its
//! prices and the most it lets an account run up before it asks for
//! payment (all as #2331 has them), the key its nodes sign with, and its
//! LISTING: a name, a line, what sets it apart, the services it offers
//! and the countries its nodes are in. Other accounts review it.
//!
//! A DOMAIN IS A CLAIM, NOT A TITLE: any number of accounts may claim the
//! same domain. A page believes a claim only when the node at that domain
//! names the same account (`GET x-files.<domain>/whoami`) and signs a
//! fresh challenge with the key of the account's row here. Only then is a
//! host shown as verified. So a claim cannot take a domain from the host
//! that serves it.
//!
//! PRICES. The same units for every host, so that prices compare; each is
//! an amount of the network's token in its smallest unit:
//!  - `cpu_price`: per second of elapsed time handling a request
//!  - `net_price`: per gigabyte sent or received
//!  - `storage_price`: per gigabyte stored for thirty days ("GB·month")
//!
//! THE COUNTRIES ARE THE HOST'S OWN STATEMENT. Nothing checks them.
//!
//! EACH ACCOUNT HAS ONE PUBLIC LIST OF HOSTS, in the order it prefers
//! them (`setMyHosts`). A host is counted once for every account that
//! lists it (`listed`) and once for every account whose first it is
//! (`primary`). The counts are per ACCOUNT, and an account is not
//! expensive to make: they say how many accounts chose a host, not how
//! many people.
//!
//! PRODUCING. A host may ask to become a producer; each producer votes;
//! this service COUNTS (`admission`). It never changes the consensus set.

#![allow(non_snake_case)]

pub mod admission;
pub mod reviews;

pub use reviews::*;

pub const MAX_DOMAINS: usize = 8;
pub const MAX_ADDRESSES: usize = 8;
pub const MAX_COUNTRIES: usize = 8;
pub const MAX_DOMAIN_LEN: usize = 253;
/// The most bytes of a listing's name, line, each of its points, and its text.
pub const MAX_NAME: usize = 40;
pub const MAX_PITCH: usize = 100;
pub const MAX_PROPS: usize = 6;
pub const MAX_PROP: usize = 80;
pub const MAX_ABOUT: usize = 4000;
/// The most hosts an account lists.
pub const MAX_MY_HOSTS: usize = 5;
/// A host key: a compressed P-256 public key (a key of the host node's vault).
pub const HOST_KEY_LEN: usize = 33;

/// What a host offers (`Host::services` is a sum of these).
pub mod offers {
    /// Keeps people's files (`x-files`).
    pub const FILES: u8 = 1;
    /// Keeps messages for an account that is away.
    pub const MAILBOX: u8 = 2;
    /// Introduces and relays between accounts that are online.
    pub const RELAY: u8 = 4;
    pub const ALL: u8 = FILES | MAILBOX | RELAY;
    pub const NAMES: [(u8, &str); 3] = [(FILES, "files"), (MAILBOX, "mailbox"), (RELAY, "relay")];
}

/// A host name as a browser would send it: lowercase letters, digits and
/// hyphens in labels of 1 to 63, at least two labels, no port, no trailing dot.
pub fn valid_domain(d: &str) -> bool {
    if d.is_empty() || d.len() > MAX_DOMAIN_LEN {
        return false;
    }
    let mut labels = 0;
    for label in d.split('.') {
        let b = label.as_bytes();
        if b.is_empty() || b.len() > 63 || b[0] == b'-' || b[b.len() - 1] == b'-' {
            return false;
        }
        if !b
            .iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
        {
            return false;
        }
        labels += 1;
    }
    labels >= 2
}

/// An IPv4 or IPv6 address in text, with no port, zone or brackets.
pub fn valid_address(a: &str) -> bool {
    a.parse::<core::net::IpAddr>().is_ok()
}

/// A country as a row holds it: two capital letters (ISO 3166-1 alpha-2).
/// Whether the two letters are an assigned code is the view's to say: it
/// shows the country's name where it knows one, and the letters otherwise.
pub fn valid_country(c: &str) -> bool {
    c.len() == 2 && c.bytes().all(|b| b.is_ascii_uppercase())
}

/// One line of a listing as it may be kept, or why not: plain text of at
/// most `max` bytes, on one line, with no space at either end.
pub fn line_ok(text: &str, max: usize, what: &'static str) -> Result<(), String> {
    if text.len() > max {
        return Err(format!("{what} is at most {max} bytes"));
    }
    if text.chars().any(|c| c == '\n' || !review_char_ok(c)) || text != text.trim() {
        return Err(format!(
            "{what} is one line of plain text, with no space at either end"
        ));
    }
    Ok(())
}

/// A listing's text ("about"): plain text, several lines.
pub fn about_ok(text: &str) -> Result<(), String> {
    if text.len() > MAX_ABOUT {
        return Err(format!(
            "The text of a listing is at most {MAX_ABOUT} bytes"
        ));
    }
    if !text.chars().all(review_char_ok) || text != text.trim() {
        return Err("The text of a listing is plain text, with no space at either end".to_string());
    }
    Ok(())
}

/// A host key as a row may hold it: empty (none), or A COMPRESSED P-256
/// PUBLIC KEY: 33 bytes that begin 2 or 3 and ARE A POINT OF THE CURVE
/// (the x below the field's prime, with a y). Bytes that are no key
/// would make the host one nobody can verify, and say so to nobody.
pub fn host_key_ok(key: &[u8]) -> bool {
    key.is_empty()
        || (key.len() == HOST_KEY_LEN
            && (key[0] == 2 || key[0] == 3)
            && p256::PublicKey::from_sec1_bytes(key).is_ok())
}

#[psibase::service_tables]
pub mod tables {
    use crate::reviews::Bars;
    use psibase::AccountNumber;

    #[table(name = "HostTable", index = 0)]
    #[derive(
        Default,
        Debug,
        Clone,
        PartialEq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Host {
        #[primary_key]
        pub account: AccountNumber,
        pub cpu_price: u64,
        pub net_price: u64,
        /// Per gigabyte stored for thirty days.
        pub storage_price: u64,
        /// The most an account may run up with this host before it is asked to pay.
        pub credit_limit: u64,
        pub addresses: Vec<String>,
        /// The key this host's nodes sign with (`x-files`: `/challenge`,
        /// and its counter-signature of a root update): a compressed
        /// P-256 public key, or empty where the host has published none.
        pub host_key: Vec<u8>,
        /// What it offers: a sum of `crate::offers`.
        pub services: u8,
        /// Where its nodes are, as the host says: ISO 3166-1 alpha-2.
        pub countries: Vec<String>,
        /// The listing. The picture is the account's own (Profiles).
        pub name: String,
        pub pitch: String,
        pub props: Vec<String>,
        pub about: String,
        /// Seconds: when the account became a host.
        pub since: u32,
        /// Seconds an account waits, after giving notice, before it takes
        /// back what it paid this host in advance. A NEW HOST BEGINS WITH
        /// NONE, and `crate::deposits::DEFAULT_NOTICE` waiting for its
        /// eighth day (`notice_next`, `notice_from`: see `register`); it
        /// may set another (`setNotice`), nothing included.
        pub notice_secs: u32,
        /// A LONGER notice the host has said, and from when it holds
        /// (seconds; 0: none is waiting). Until then `notice_secs` holds:
        /// see `setNotice`.
        pub notice_next: u32,
        pub notice_from: u32,
    }
    impl Host {
        /// The notice an account that gives notice at `now` waits.
        pub fn notice_at(&self, now: u32) -> u32 {
            if self.notice_from != 0 && now >= self.notice_from {
                self.notice_next
            } else {
                self.notice_secs
            }
        }
    }

    #[table(name = "DomainTable", index = 1)]
    #[derive(
        Default,
        Debug,
        Clone,
        PartialEq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Domain {
        pub host: AccountNumber,
        pub domain: String,
    }

    impl Domain {
        #[primary_key]
        pub fn pk(&self) -> (AccountNumber, String) {
            (self.host, self.domain.clone())
        }

        #[secondary_key(1)]
        pub fn by_domain(&self) -> (String, AccountNumber) {
            (self.domain.clone(), self.host)
        }
    }

    /// How a host is rated: how many reviews gave it each number of stars.
    /// Gone when no review is left.
    #[table(name = "RatingTable", index = 2)]
    #[derive(
        Debug,
        Clone,
        Default,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Rating {
        #[primary_key]
        pub subject: AccountNumber,
        pub one: u32,
        pub two: u32,
        pub three: u32,
        pub four: u32,
        pub five: u32,
    }
    impl Rating {
        pub fn bars(&self) -> Bars {
            Bars([self.one, self.two, self.three, self.four, self.five])
        }
        pub fn of(subject: AccountNumber, bars: Bars) -> Self {
            let [one, two, three, four, five] = bars.0;
            Rating {
                subject,
                one,
                two,
                three,
                four,
                five,
            }
        }
    }

    /// `account`'s review of `subject`: one for each pair.
    #[table(name = "ReviewTable", index = 3)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Review {
        pub subject: AccountNumber,
        pub account: AccountNumber,
        /// 1 to 5.
        pub stars: u8,
        /// Seconds: when it was written, or last replaced.
        pub time: u32,
        /// Plain text (`crate::review_text_ok`); may be empty.
        pub text: String,
    }
    impl Review {
        #[primary_key]
        pub fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.subject, self.account)
        }
        #[secondary_key(1)]
        pub fn by_time(&self) -> (AccountNumber, u32, AccountNumber) {
            (self.subject, self.time, self.account)
        }
    }

    /// An account's hosts, the one it prefers first. PUBLISHED: the whole
    /// list, in its order, is answered to any signed-in account (the query
    /// service's `hostsOf`); these hosts hold the account's inbox and
    /// outbox, and one who writes to it tries them in this order.
    #[table(name = "MyHostsTable", index = 4)]
    #[derive(
        Debug,
        Clone,
        Default,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct MyHosts {
        #[primary_key]
        pub account: AccountNumber,
        pub hosts: Vec<AccountNumber>,
    }

    /// How many accounts chose `host`: `listed` anywhere in their list,
    /// `primary` as its first. Kept for a name whether or not it is a
    /// host now (the lists that name it are what is counted); gone when
    /// both are zero.
    #[table(name = "ChosenTable", index = 5)]
    #[derive(
        Debug,
        Clone,
        Default,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Chosen {
        #[primary_key]
        pub host: AccountNumber,
        pub primary: u32,
        pub listed: u32,
    }

    /// A host that asked to produce. `state`: see `crate::asking`.
    #[table(name = "CandidacyTable", index = 6)]
    #[derive(
        Debug,
        Clone,
        Default,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Candidacy {
        #[primary_key]
        pub host: AccountNumber,
        /// Seconds: when it asked. The producers vote until
        /// `asked + admission::VOTING_SECONDS`.
        pub asked: u32,
        pub state: u8,
        /// Seconds: when the host accepted; 0 before.
        pub accepted: u32,
    }

    /// One producer's vote on one host's asking.
    #[table(name = "VoteTable", index = 7)]
    #[derive(
        Debug,
        Clone,
        Default,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Vote {
        pub host: AccountNumber,
        pub producer: AccountNumber,
        pub admit: bool,
        pub time: u32,
    }
    impl Vote {
        #[primary_key]
        pub fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.host, self.producer)
        }
    }

    /// The token deposits are in: the network's. Set once by this
    /// service's own account.
    #[table(name = "ConfigTable", index = 8)]
    #[derive(
        Default,
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Config {
        pub token: u32,
    }
    impl Config {
        #[primary_key]
        fn pk(&self) {}
    }

    // (NO ROW IS KEPT OF A CLAIM. A claim cannot be taken back, so from the moment it is made it is a finished
    // record: the `claimed` event carries all of it.)

    /// All a host has ever drawn from one account. A host's node reads
    /// this row by itself: what the account still owes is what it used
    /// less this.
    #[table(name = "ClaimedTable", index = 9)]
    #[derive(
        Default,
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Claimed {
        pub host: AccountNumber,
        pub account: AccountNumber,
        pub total: u64,
    }
    impl Claimed {
        #[primary_key]
        pub fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.host, self.account)
        }
    }

    /// THE ACCOUNT'S CAP: the most one host may draw from one account's
    /// deposit IN ONE CALENDAR MONTH (the month of the block that takes
    /// the claim, whatever month of use the claim names), and what it has
    /// drawn in the month this row last saw. Only the account writes
    /// `cap` and `lower`; only a claim writes `period` and `drawn`. NO
    /// ROW, OR A CAP OF NOTHING: THE HOST DRAWS NOTHING, and its node
    /// counts nothing as paid in advance (`deposits::counted`).
    #[table(name = "CapTable", index = 11)]
    #[derive(
        Default,
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Cap {
        pub account: AccountNumber,
        pub host: AccountNumber,
        /// The cap that holds now (the token's smallest unit, a month).
        pub cap: u64,
        /// A LOWER cap the account asked for, which holds from the month
        /// `lower_from` (year * 100 + month) on; `lower_from` 0: none.
        pub lower: u64,
        pub lower_from: u32,
        /// The month `drawn` is of.
        pub period: u32,
        pub drawn: u64,
    }
    impl Cap {
        #[primary_key]
        pub fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.account, self.host)
        }
        /// The row as it stands in the month `now`: a lower cap whose
        /// month has come is the cap, and a new month has drawn nothing.
        pub fn at(mut self, now: u32) -> Self {
            if self.lower_from != 0 && now >= self.lower_from {
                self.cap = self.lower;
                self.lower = 0;
                self.lower_from = 0;
            }
            if self.period != now {
                self.period = now;
                self.drawn = 0;
            }
            self
        }
    }

    /// An account has said it will take back what it paid a host in
    /// advance: from `until` it may take back WHAT WAS THERE WHEN IT SAID
    /// SO (`amount`), less what the host draws meanwhile. What it pays in
    /// after the notice is not under the notice: it stays until a notice
    /// given after it has run out (`deposits::freed`).
    #[table(name = "NoticeTable", index = 10)]
    #[derive(
        Default,
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Notice {
        pub account: AccountNumber,
        pub host: AccountNumber,
        pub given: u32,
        pub until: u32,
        /// The deposit when notice was given.
        pub amount: u64,
        /// All the host had drawn from this account when notice was given.
        pub claimed: u64,
    }
    impl Notice {
        #[primary_key]
        pub fn pk(&self) -> (AccountNumber, AccountNumber) {
            (self.account, self.host)
        }
    }
}

/// PAID IN ADVANCE: what an account has deposited for a host, what the host
/// has drawn of it, and how the account gets the rest back. `DESIGN.md`,
/// part A.
///
/// THE BALANCE IS A ROW OF THE TOKEN LEDGER, not of this service: the
/// address `{trustee: hosts, beneficiary: <account>, kind: KIND_DEPOSIT,
/// tag: <host>}` in the network's token (`Config.token`), opened under this
/// service's standing offer on terms by which ONLY THE TRUSTEE TAKES OUT
/// and only the account itself (and the trustee) pays in. So:
/// - **depositing** is the account's own `tokens.transfer` from its balance
///   to that address: no action of this service, and nobody else can do it;
/// - **the host alone draws on it** (`claim`), never beyond what is there:
///   the ledger refuses more;
/// - **the account takes the rest back** only through `giveNotice` and,
///   after the host's published notice, `takeBack`.
pub mod deposits {
    use psibase::services::tokens::{Address, Kind, Terms};
    use psibase::AccountNumber;

    /// The kind of a deposit's address under this service as trustee.
    pub const KIND_DEPOSIT: Kind = Kind(16);
    /// Only the trustee (this service, on a host's `claim` or the
    /// account's `takeBack`) takes funds out; no third party pays in.
    pub const DEPOSIT_TERMS: Terms = Terms::TRUSTEE_WITHDRAWS;
    /// The notice a host has where it set none, FROM ITS EIGHTH DAY AS A
    /// HOST (a new row has none in force: `register`): seven days.
    pub const DEFAULT_NOTICE: u32 = 7 * 86_400;

    /// From when a LONGER notice, said at `now` by a host whose notice in
    /// force is `current`, holds: after the notice in force, and never
    /// sooner than seven days (a host with a notice of an hour, or none,
    /// does not lengthen it within the hour).
    pub fn lengthening_from(now: u32, current: u32) -> u32 {
        now.saturating_add(current.max(DEFAULT_NOTICE))
    }
    /// The longest notice a host may ask: ninety days.
    pub const MAX_NOTICE: u32 = 90 * 86_400;

    /// WHAT A NOTICE LETS THE ACCOUNT TAKE BACK when it has run out: what
    /// was deposited when it was given (`noticed`), less all the host has
    /// drawn since (`claimed_now - claimed_then`: the host draws from what
    /// is under notice first). Never what was paid in after the notice.
    pub fn freed(noticed: u64, claimed_then: u64, claimed_now: u64) -> u64 {
        noticed.saturating_sub(claimed_now.saturating_sub(claimed_then))
    }

    /// WHAT OF A DEPOSIT IS PAID IN ADVANCE AS FAR AS THE HOST CAN RELY ON
    /// IT: all of it where no notice is given; with a notice, only what the
    /// notice does not free. From the moment notice is given, what is
    /// under it is money that leaves: the host still draws what is owed
    /// from it until the notice runs out, and lets nothing new be used
    /// against it.
    pub fn relied_on(balance: u64, notice: Option<(u64, u64)>, claimed_now: u64) -> u64 {
        match notice {
            None => balance,
            Some((noticed, claimed_then)) => {
                balance.saturating_sub(freed(noticed, claimed_then, claimed_now))
            }
        }
    }

    /// THE MONTH A TIME IS IN (seconds since 1970, UTC): year * 100 + month.
    pub fn period_of(seconds: u32) -> u32 {
        // (Days to a date: the proleptic Gregorian calendar, from 0000-03-01.)
        let z = (seconds / 86_400) as i64 + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
        (year * 100 + month) as u32
    }

    /// The month after `period`.
    pub fn next_period(period: u32) -> u32 {
        if period % 100 >= 12 {
            (period / 100 + 1) * 100 + 1
        } else {
            period + 1
        }
    }

    /// NO CAP, NO DEPOSIT: what of an account's deposit a host may count
    /// as paid in advance (`relied`, from `relied_on`) is nothing where
    /// the account set no cap for it, since the host can draw none of it.
    pub fn counted(relied: u64, cap: Option<u64>) -> u64 {
        match cap {
            Some(cap) if cap > 0 => relied,
            _ => 0,
        }
    }

    /// WHAT HOME PROPOSES AS THE CAP when a person pays a host in advance:
    /// the host's posted price for keeping the person's whole quota for a
    /// month (`storage_price` is for a GB for thirty days), and a quarter
    /// more. Shown and editable there and in Settings; the chain knows
    /// only the figure the person sets.
    pub fn proposed_cap(storage_price: u64, quota_bytes: u64) -> u64 {
        let month = (storage_price as u128 * quota_bytes as u128).div_ceil(1_000_000_000);
        u64::try_from(month + month.div_ceil(4))
            .unwrap_or(u64::MAX)
            .max(1)
    }

    /// Where what `account` paid `host` in advance is.
    pub fn address(service: AccountNumber, account: AccountNumber, host: AccountNumber) -> Address {
        // The tag is the host's account number: one address for each
        // host an account pays, and no two hosts share a number.
        Address::tagged(service, account, KIND_DEPOSIT, host.value)
    }
}

/// `Candidacy::state`.
pub mod asking {
    /// The producers are voting (or the window closed: the count says).
    pub const ASKED: u8 = 0;
    /// The count admitted it and the host accepted the nomination. From
    /// here the producers add it to the set themselves.
    pub const ACCEPTED: u8 = 1;
}

/// The votes on `host` of accounts that are among `producers`: (yes, no).
pub fn votes_of(
    service: psibase::AccountNumber,
    host: psibase::AccountNumber,
    producers: &[psibase::AccountNumber],
) -> (u32, u32) {
    use psibase::Table;
    let mut yes = 0;
    let mut no = 0;
    for vote in tables::VoteTable::with_service(service)
        .get_index_pk()
        .range(
            (host, psibase::AccountNumber::new(0))..=(host, psibase::AccountNumber::new(u64::MAX)),
        )
    {
        if producers.contains(&vote.producer) {
            if vote.admit {
                yes += 1;
            } else {
                no += 1;
            }
        }
    }
    (yes, no)
}

#[psibase::service(name = "hosts", tables = "tables")]
pub mod service {
    use crate::admission::{self, Outcome};
    use crate::reviews::{review_text_ok, stars_ok, Bars};
    use crate::tables::*;
    use crate::{
        about_ok, asking, host_key_ok, line_ok, offers, valid_address, valid_country, valid_domain,
        votes_of, MAX_ADDRESSES, MAX_COUNTRIES, MAX_DOMAINS, MAX_MY_HOSTS, MAX_NAME, MAX_PITCH,
        MAX_PROP, MAX_PROPS,
    };
    use psibase::services::producers::Wrapper as Producers;
    use psibase::services::transact::Wrapper as Transact;
    use psibase::*;

    /// Prices apply from the block that carries this event.
    #[event(history)]
    pub fn prices(host: AccountNumber, cpu_price: u64, net_price: u64, storage_price: u64) {}

    #[event(history)]
    pub fn credit_limit(host: AccountNumber, credit_limit: u64) {}

    #[event(history)]
    pub fn unregistered(host: AccountNumber) {}

    /// `account` reviewed `host` with `stars`; `was`: the stars of the
    /// review this replaced, 0 if it is new.
    #[event(history)]
    pub fn reviewed(
        account: AccountNumber,
        host: AccountNumber,
        stars: u8,
        was: u8,
        time: u32,
        reviews: u64,
        sum: u64,
    ) {
    }

    #[event(history)]
    pub fn reviewRemoved(
        account: AccountNumber,
        host: AccountNumber,
        stars: u8,
        reviews: u64,
        sum: u64,
    ) {
    }

    /// A host asked to produce (`asked`), or accepted its admission.
    #[event(history)]
    pub fn candidacy(host: AccountNumber, state: u8, time: u32) {}

    /// `host` drew `amount` from what `account` paid it in advance, for
    /// `app`'s use in `period` (year * 100 + month), naming `statement`:
    /// the digest of the statement of that month its key signed. `total`:
    /// all it ever drew from this account. THIS EVENT IS THE WHOLE RECORD
    /// OF A CLAIM: no row is kept of one (a claim cannot be taken back, so
    /// it is finished when it is made). What was drawn against one month
    /// is the sum of its events. PRIVATE, as every event here: the chain's
    /// event reader answers it to this service and its query service
    /// only, and the query service tells it to the two of them (`drawn`).
    /// (A DEPOSIT has no event here: it is the account's own transfer in
    /// the token ledger, to the deposit's address.)
    #[event(history)]
    #[allow(clippy::too_many_arguments)]
    pub fn claimed(
        host: AccountNumber,
        account: AccountNumber,
        amount: u64,
        total: u64,
        time: u32,
        app: AccountNumber,
        period: u32,
        statement: psibase::Checksum256,
    ) {
    }

    /// `host` published the key its nodes sign with from now on (`key`:
    /// the 33 bytes; empty: it withdrew its key, or left the registry
    /// with one, and no client believes it). Every change of a host's key, in order: what a client that
    /// holds something signed under an earlier key, or an account that
    /// asks when its host changed keys, is answered from.
    #[event(history)]
    pub fn keySet(host: AccountNumber, key: Vec<u8>, time: u32) {}

    /// `account` gave `host` notice (it may take its deposit back from
    /// `until`), or took the notice back (`until` 0).
    #[event(history)]
    pub fn notice(account: AccountNumber, host: AccountNumber, until: u32, time: u32) {}

    /// `account` took back `amount`, all that was left of what it paid `host`.
    #[event(history)]
    pub fn tookBack(account: AccountNumber, host: AccountNumber, amount: u64, time: u32) {}

    fn check(condition: bool, message: &str) {
        if !condition {
            abort_message(message);
        }
    }

    /// The block's time, in seconds.
    fn now() -> u32 {
        let act = Transact::pack_from(get_service()).currentBlock();
        let header = call_or_abort(act.sender, act.service, act.method, &act.rawData, 0);
        use psibase::BlockHeaderPsszAccessors;
        let time = psio::PsszView::<BlockHeader>::trusted(&header).time();
        let micros = i64::from_le_bytes(time.bytes()[..8].try_into().unwrap());
        (micros / 1_000_000) as u32
    }

    fn registered(account: AccountNumber) -> Host {
        HostTable::read()
            .get_index_pk()
            .get(&account)
            .unwrap_or_else(|| abort_message("not a registered host"))
    }

    fn is_host(account: AccountNumber) -> bool {
        HostTable::read().get_index_pk().get(&account).is_some()
    }

    fn domains_of(account: AccountNumber) -> Vec<Domain> {
        DomainTable::read()
            .get_index_pk()
            .range((account, String::new())..)
            .take_while(|d| d.host == account)
            .collect()
    }

    /// The sender becomes a host, or replaces its prices and credit limit.
    #[action]
    fn register(cpu_price: u64, net_price: u64, storage_price: u64, credit_limit: u64) {
        let account = get_sender();
        let table = HostTable::new();
        let old = table.get_index_pk().get(&account);
        // A NEW ROW HAS NO NOTICE IN FORCE, and the seven days every host begins with WAITING, as any longer
        // notice waits (`setNotice`): from seven days after this. Nothing remembers a host that left, so a row
        // that began with seven days in force would let a host on a shorter notice leave, return in the same
        // transaction and hold the accounts that paid in under the shorter one to seven days at once.
        // Registering never lengthens a wait at once, for a host that returns or one that is new.
        let mut row = old.clone().unwrap_or_else(|| {
            let since = now();
            Host {
                account,
                since,
                notice_secs: 0,
                notice_next: crate::deposits::DEFAULT_NOTICE,
                notice_from: crate::deposits::lengthening_from(since, 0),
                ..Default::default()
            }
        });
        row.cpu_price = cpu_price;
        row.net_price = net_price;
        row.storage_price = storage_price;
        row.credit_limit = credit_limit;
        if old.as_ref() == Some(&row) {
            return;
        }
        table.put(&row).unwrap();
        if old.as_ref().map_or(true, |o| {
            (o.cpu_price, o.net_price, o.storage_price) != (cpu_price, net_price, storage_price)
        }) {
            Wrapper::emit()
                .history()
                .prices(account, cpu_price, net_price, storage_price);
        }
        if old
            .as_ref()
            .map_or(true, |o| o.credit_limit != credit_limit)
        {
            Wrapper::emit()
                .history()
                .credit_limit(account, credit_limit);
        }
    }

    /// The sender's listing, whole: its name (empty: the account's own
    /// name is shown), one line, up to 6 points that set it apart, a
    /// text, what it offers (`offers`), and the countries its nodes are
    /// in (ISO 3166-1 alpha-2, capitals; its own statement).
    #[action]
    fn setListing(
        name: String,
        pitch: String,
        props: Vec<String>,
        about: String,
        services: u8,
        countries: Vec<String>,
    ) {
        let mut row = registered(get_sender());
        let fault = line_ok(&name, MAX_NAME, "A host's name")
            .and_then(|_| line_ok(&pitch, MAX_PITCH, "A host's line"))
            .and_then(|_| {
                props.iter().try_for_each(|p| {
                    if p.is_empty() {
                        Err("A point is not empty".to_string())
                    } else {
                        line_ok(p, MAX_PROP, "A point")
                    }
                })
            })
            .and_then(|_| about_ok(&about));
        if let Err(why) = fault {
            abort_message(&why);
        }
        check(props.len() <= MAX_PROPS, "a listing has at most 6 points");
        check(services & !offers::ALL == 0, "not a service a host offers");
        check(
            countries.len() <= MAX_COUNTRIES,
            "a host lists at most 8 countries",
        );
        for (i, c) in countries.iter().enumerate() {
            check(
                valid_country(c),
                "a country is two capital letters (ISO 3166-1), as in DE",
            );
            check(!countries[..i].contains(c), "a country is listed twice");
        }
        let new = Host {
            name,
            pitch,
            props,
            about,
            services,
            countries,
            ..row.clone()
        };
        if new != row {
            row = new;
            HostTable::new().put(&row).unwrap();
        }
    }

    /// The key the sender's nodes sign with: 33 bytes (a compressed
    /// P-256 public key), or empty to publish none. A page shows the
    /// host as verified only when the node at its domain signs a fresh
    /// challenge with this key.
    #[action]
    fn setKey(key: Vec<u8>) {
        let mut row = registered(get_sender());
        check(
            host_key_ok(&key),
            "a host key is 33 bytes: a compressed P-256 public key",
        );
        if row.host_key != key {
            row.host_key = key.clone();
            HostTable::new().put(&row).unwrap();
            Wrapper::emit().history().keySet(row.account, key, now());
        }
    }

    /// The sender claims a domain it serves from.
    #[action]
    fn addDomain(domain: String) {
        let account = get_sender();
        registered(account);
        check(
            valid_domain(&domain),
            "not a host name: lowercase labels of letters, digits and hyphens, no port",
        );
        let existing = domains_of(account);
        if existing.iter().any(|d| d.domain == domain) {
            return;
        }
        check(
            existing.len() < MAX_DOMAINS,
            "a host registers at most 8 domains",
        );
        DomainTable::new()
            .put(&Domain {
                host: account,
                domain,
            })
            .unwrap();
    }

    #[action]
    fn removeDomain(domain: String) {
        DomainTable::new().erase(&(get_sender(), domain));
    }

    /// Replaces the host's addresses: where its nodes answer when DNS does not.
    #[action]
    fn setAddresses(addresses: Vec<String>) {
        let mut row = registered(get_sender());
        check(
            addresses.len() <= MAX_ADDRESSES,
            "a host registers at most 8 addresses",
        );
        for (i, a) in addresses.iter().enumerate() {
            check(valid_address(a), "not an IPv4 or IPv6 address");
            check(!addresses[..i].contains(a), "an address is listed twice");
        }
        if row.addresses == addresses {
            return;
        }
        row.addresses = addresses;
        HostTable::new().put(&row).unwrap();
    }

    /// The sender stops being a host. Its row, its domains and its asking
    /// to produce (with the votes on it) are deleted.
    ///
    /// What OTHER accounts wrote stays: their reviews (so that a host
    /// cannot shed them by registering again) and their lists. A list
    /// that names an account that is no host is shown without it, and
    /// the counts stay exact for the name: they count lists.
    #[action]
    fn unregister() {
        let account = get_sender();
        registered(account);
        let domains = DomainTable::new();
        for d in domains_of(account) {
            domains.erase(&d.pk());
        }
        drop_candidacy(account);
        // (A host that leaves has no key from then on: said as a withdrawal is, so that the last of its key
        // changes is never a key it no longer has.)
        let had_key = HostTable::new()
            .get_index_pk()
            .get(&account)
            .is_some_and(|row| !row.host_key.is_empty());
        HostTable::new().erase(&account);
        if had_key {
            Wrapper::emit().history().keySet(account, vec![], now());
        }
        Wrapper::emit().history().unregistered(account);
    }

    #[action]
    fn getHost(account: AccountNumber) -> Option<Host> {
        HostTable::read().get_index_pk().get(&account)
    }

    // ---- reviews ---------------------------------------------------------

    fn rate(host: AccountNumber, was: u8, stars: u8) -> Bars {
        let table = RatingTable::new();
        let mut bars = table
            .get_index_pk()
            .get(&host)
            .map(|row| row.bars())
            .unwrap_or_default();
        if was != 0 {
            if let Err(fault) = bars.discount(was) {
                abort_message(fault);
            }
        }
        if stars != 0 {
            bars.count(stars);
        }
        if bars.reviews() == 0 {
            table.erase(&host);
        } else {
            table.put(&Rating::of(host, bars)).unwrap();
        }
        bars
    }

    /// The sender rates `host`, `stars` from 1 to 5, with `text`: plain
    /// text of at most 1,000 characters, which may be empty. An account
    /// has one review of a host: sent again, this REPLACES it. A host
    /// does not review itself.
    #[action]
    fn review(host: AccountNumber, stars: u8, text: String) {
        let account = get_sender();
        if let Err(why) = stars_ok(stars).and_then(|_| review_text_ok(&text)) {
            abort_message(why);
        }
        check(is_host(host), "not a registered host");
        check(account != host, "A host does not review itself");
        let table = ReviewTable::new();
        let was = table
            .get_index_pk()
            .get(&(host, account))
            .map_or(0, |row| row.stars);
        let time = now();
        table
            .put(&Review {
                subject: host,
                account,
                stars,
                time,
                text,
            })
            .unwrap();
        let bars = rate(host, was, stars);
        Wrapper::emit().history().reviewed(
            account,
            host,
            stars,
            was,
            time,
            bars.reviews(),
            bars.sum(),
        );
    }

    /// The sender removes its own review of `host`. Nobody else can.
    #[action]
    fn removeReview(host: AccountNumber) {
        let account = get_sender();
        let table = ReviewTable::new();
        let Some(row) = table.get_index_pk().get(&(host, account)) else {
            abort_message("You have not reviewed this host")
        };
        table.erase(&(host, account));
        let bars = rate(host, row.stars, 0);
        Wrapper::emit().history().reviewRemoved(
            account,
            host,
            row.stars,
            bars.reviews(),
            bars.sum(),
        );
    }

    // ---- an account's hosts ----------------------------------------------

    fn chosen(host: AccountNumber, primary: i32, listed: i32) {
        let table = ChosenTable::new();
        let old = table.get_index_pk().get(&host);
        let mut row = old.clone().unwrap_or(Chosen {
            host,
            primary: 0,
            listed: 0,
        });
        let moved = |n: u32, by: i32| {
            n.checked_add_signed(by).unwrap_or_else(|| {
                abort_message("FAULT in hosts: a count would go below zero. Report this.")
            })
        };
        row.primary = moved(row.primary, primary);
        row.listed = moved(row.listed, listed);
        if row.primary != 0 || row.listed != 0 {
            table.put(&row).unwrap();
        } else if old.is_some() {
            table.erase(&host);
        }
    }

    /// The sender's hosts, the one it prefers first: at most 5, each a
    /// registered host, none twice. Empty: no list. The whole list is
    /// replaced, and every host's counts follow exactly.
    #[action]
    fn setMyHosts(hosts: Vec<AccountNumber>) {
        let account = get_sender();
        check(hosts.len() <= MAX_MY_HOSTS, "a list has at most 5 hosts");
        for (i, host) in hosts.iter().enumerate() {
            check(!hosts[..i].contains(host), "a host is listed once");
            check(is_host(*host), "not a registered host");
        }
        let table = MyHostsTable::new();
        let old = table
            .get_index_pk()
            .get(&account)
            .map(|row| row.hosts)
            .unwrap_or_default();
        if old == hosts {
            return;
        }
        // Only what changed is written: a host kept in its place costs nothing.
        for (i, host) in old.iter().enumerate() {
            let stays = hosts.contains(host);
            let was_first = i == 0;
            let is_first = hosts.first() == Some(host);
            let primary = is_first as i32 - was_first as i32;
            let listed = stays as i32 - 1;
            if primary != 0 || listed != 0 {
                chosen(*host, primary, listed);
            }
        }
        for (i, host) in hosts.iter().enumerate() {
            if !old.contains(host) {
                chosen(*host, (i == 0) as i32, 1);
            }
        }
        if hosts.is_empty() {
            table.erase(&account);
        } else {
            table.put(&MyHosts { account, hosts }).unwrap();
        }
    }

    // ---- a host asks to produce ------------------------------------------

    fn drop_candidacy(host: AccountNumber) {
        let votes = VoteTable::new();
        let all: Vec<Vote> = votes
            .get_index_pk()
            .range((host, AccountNumber::new(0))..=(host, AccountNumber::new(u64::MAX)))
            .collect();
        for vote in all {
            votes.erase(&vote.pk());
        }
        CandidacyTable::new().erase(&host);
    }

    fn producers() -> Vec<AccountNumber> {
        Producers::call().getProducers()
    }

    /// The sender, a host, asks to become a producer. The producers have
    /// seven days to vote. Asking again starts over: the votes go.
    #[action]
    fn askProduce() {
        let host = get_sender();
        registered(host);
        check(!producers().contains(&host), "already a producer");
        drop_candidacy(host);
        let time = now();
        CandidacyTable::new()
            .put(&Candidacy {
                host,
                asked: time,
                state: asking::ASKED,
                accepted: 0,
            })
            .unwrap();
        Wrapper::emit()
            .history()
            .candidacy(host, asking::ASKED, time);
    }

    /// The sender takes back its asking.
    #[action]
    fn withdraw() {
        let host = get_sender();
        check(
            CandidacyTable::read().get_index_pk().get(&host).is_some(),
            "this host has not asked to produce",
        );
        drop_candidacy(host);
    }

    /// The sender, a producer, votes on `host`'s asking; sent again, the
    /// vote is replaced. Only while the voting is open.
    #[action]
    fn voteHost(host: AccountNumber, admit: bool) {
        let producer = get_sender();
        check(
            producers().contains(&producer),
            "only a producer votes on a host",
        );
        let Some(asked) = CandidacyTable::read().get_index_pk().get(&host) else {
            abort_message("this host has not asked to produce")
        };
        let time = now();
        check(
            asked.state == asking::ASKED
                && time < asked.asked.saturating_add(admission::VOTING_SECONDS),
            "the voting on this host is over",
        );
        VoteTable::new()
            .put(&Vote {
                host,
                producer,
                admit,
                time,
            })
            .unwrap();
    }

    /// The sender, a host the count admits, accepts the nomination. From
    /// here it is for the producers to add it to the set
    /// (`producers.addProducer`): THIS SERVICE NEVER CHANGES THE SET.
    #[action]
    fn acceptNom() {
        let host = get_sender();
        let Some(mut row) = CandidacyTable::read().get_index_pk().get(&host) else {
            abort_message("this host has not asked to produce")
        };
        check(row.state == asking::ASKED, "already accepted");
        let set = producers();
        let (yes, no) = votes_of(get_service(), host, &set);
        let time = now();
        let closed = time >= row.asked.saturating_add(admission::VOTING_SECONDS);
        match admission::tally(set.len() as u32, yes, no, closed) {
            Outcome::Admitted => {}
            Outcome::Open => abort_message("the producers are still voting"),
            Outcome::Refused => abort_message("the producers did not admit this host"),
        }
        row.state = asking::ACCEPTED;
        row.accepted = time;
        CandidacyTable::new().put(&row).unwrap();
        Wrapper::emit()
            .history()
            .candidacy(host, asking::ACCEPTED, time);
    }

    // ---- paid in advance (`crate::deposits`) -----------------------------

    fn token() -> u32 {
        ConfigTable::read()
            .get_index_pk()
            .get(&())
            .map(|c| c.token)
            .unwrap_or_else(|| abort_message("deposits are not set up on this network"))
    }

    fn deposit_of(
        account: AccountNumber,
        host: AccountNumber,
    ) -> psibase::services::tokens::Address {
        crate::deposits::address(get_service(), account, host)
    }

    /// THE TOKEN DEPOSITS ARE IN, said once, by this service's own
    /// account: the network's token. It opens the standing offer under
    /// which an account's own transfer makes its deposit's address.
    #[action]
    fn setToken(token: u32) {
        check(
            get_sender() == get_service(),
            "only the hosts service's own account",
        );
        check(
            ConfigTable::read().get_index_pk().get(&()).is_none(),
            "the token is set, for good",
        );
        let tokens = psibase::services::tokens::Wrapper::call();
        check(tokens.getToken(token).is_some(), "no such token");
        // (A trustee offers escrows only in a token it has accepted.)
        tokens.accept(token);
        tokens.setOffer(
            token,
            crate::deposits::KIND_DEPOSIT,
            Some(crate::deposits::DEPOSIT_TERMS),
        );
        ConfigTable::new().put(&Config { token }).unwrap();
    }

    /// The sender, a host, says how long an account waits after giving
    /// notice before it takes its deposit back (at most ninety days).
    /// SHORTER, OR THE SAME: at once, for notices given from now on.
    /// LONGER: NOT YET. It holds from `deposits::lengthening_from`: the
    /// notice in force now, and never less than seven days, after this is
    /// said. Until then an account that paid in under the shorter notice
    /// gives notice and waits the shorter one: no account is caught by a
    /// longer wait than the one it could see when it paid. (As a cap that
    /// is lowered holds from the next month.) What is waiting is told
    /// with the notice in force (`deposit.noticeNext`, `noticeFrom`).
    /// Said again while one waits: the one that waits is dropped and this
    /// one judged anew, against the notice in force.
    #[action]
    fn setNotice(seconds: u32) {
        let mut row = registered(get_sender());
        check(
            seconds <= crate::deposits::MAX_NOTICE,
            "a notice is at most ninety days",
        );
        let time = now();
        let current = row.notice_at(time);
        row.notice_secs = current;
        row.notice_next = 0;
        row.notice_from = 0;
        if seconds <= current {
            row.notice_secs = seconds;
        } else {
            row.notice_next = seconds;
            row.notice_from = crate::deposits::lengthening_from(time, current);
        }
        HostTable::new().put(&row).unwrap();
    }

    /// THE SENDER, A HOST, DRAWS `amount` from what `account` paid it in
    /// advance, for `app`'s use in `period` (year * 100 + month), naming
    /// the digest of the statement it signed for that month.
    ///
    /// THE HOST ALONE DRAWS, ONLY WHAT IS THERE, AND NO MORE IN A MONTH
    /// THAN THE ACCOUNT'S CAP (`setCap`): all it draws from the account
    /// in the calendar month of this block, for whatever app and month of
    /// use, stays at or under the cap, and with no cap it draws nothing.
    /// The ledger refuses a claim over the deposit, and nothing here lets
    /// a host take from anywhere else. What a host lets an account use beyond its deposit
    /// (its credit limit) is the host's own risk. NOTHING ON CHAIN CHECKS
    /// THE AMOUNT AGAINST THE STATEMENT: the chain does not see the
    /// statement. The claim is recorded with the app, the month and the
    /// digest (the `claimed` event; told to the account and the host, and
    /// read by whoever runs a node), so the account (which holds the
    /// statement) and anyone it shows it to can compare; the account's
    /// remedy for a claim it disputes is that record, its review, and
    /// leaving.
    #[action]
    fn claim(
        account: AccountNumber,
        app: AccountNumber,
        period: u32,
        amount: u64,
        statement: Checksum256,
    ) {
        let host = get_sender();
        registered(host);
        check(amount > 0, "nothing to draw");
        check(
            (197_001..=999_912).contains(&period) && (1..=12).contains(&(period % 100)),
            "a period is year * 100 + month",
        );
        let token = token();
        let time = now();
        // (The cap is of the month the claim is MADE in: the month it names is the host's own word, and a cap
        // on that would be drawn once for every month a host cared to name.)
        let Some(cap) = CapTable::read().get_index_pk().get(&(account, host)) else {
            abort_message("this account set no cap for this host: nothing may be drawn")
        };
        let mut cap = cap.at(crate::deposits::period_of(time));
        check(
            cap.cap > 0,
            "this account set no cap for this host: nothing may be drawn",
        );
        check(
            cap.drawn
                .checked_add(amount)
                .is_some_and(|drawn| drawn <= cap.cap),
            "over the account's cap for this month",
        );
        cap.drawn += amount;
        CapTable::new().put(&cap).unwrap();
        psibase::services::tokens::Wrapper::call().transfer(
            token,
            deposit_of(account, host),
            psibase::services::tokens::Address::own(host),
            amount.into(),
            "host claim".into(),
            vec![],
            psibase::services::tokens::TransferFlags::NONE,
            psibase::services::tokens::Terms::NONE,
        );
        let totals = ClaimedTable::new();
        let mut all = totals
            .get_index_pk()
            .get(&(host, account))
            .unwrap_or(Claimed {
                host,
                account,
                total: 0,
            });
        all.total = all
            .total
            .checked_add(amount)
            .unwrap_or_else(|| abort_message("too much"));
        totals.put(&all).unwrap();
        Wrapper::emit().history().claimed(
            host, account, amount, all.total, time, app, period, statement,
        );
    }

    /// THE SENDER'S CAP FOR `host`: the most that host may draw from the
    /// sender's deposit in one calendar month (the token's smallest
    /// unit). REQUIRED BEFORE A HOST DRAWS ANYTHING: with no cap a deposit
    /// is the account's money sitting at an address, which the host can
    /// neither draw nor count. RAISED AT ONCE. LOWERED FROM THE NEXT
    /// MONTH: the host was promised this month's. Nothing (0) is a lower
    /// cap like any other: from next month the host draws nothing. The
    /// same figure again withdraws a lowering that has not begun.
    #[action]
    fn setCap(host: AccountNumber, cap: u64) {
        let account = get_sender();
        let month = crate::deposits::period_of(now());
        let table = CapTable::new();
        let row = match table.get_index_pk().get(&(account, host)) {
            None => {
                check(cap > 0, "a cap is more than nothing");
                Cap {
                    account,
                    host,
                    cap,
                    period: month,
                    ..Default::default()
                }
            }
            Some(row) => {
                let mut row = row.at(month);
                if cap >= row.cap {
                    row.cap = cap;
                    row.lower = 0;
                    row.lower_from = 0;
                } else {
                    row.lower = cap;
                    row.lower_from = crate::deposits::next_period(month);
                }
                row
            }
        };
        table.put(&row).unwrap();
    }

    /// The sender will take back what it has paid `host` in advance: it
    /// may from the end of the host's notice, counted from now. Until then
    /// the host still draws what the account owes it. THE NOTICE IS FOR
    /// WHAT IS DEPOSITED NOW: an account with nothing deposited gives
    /// none, and what it pays in afterwards is not freed by it.
    #[action]
    fn giveNotice(host: AccountNumber) {
        let account = get_sender();
        check(
            NoticeTable::read()
                .get_index_pk()
                .get(&(account, host))
                .is_none(),
            "notice is given already",
        );
        let amount = psibase::services::tokens::Wrapper::call()
            .getEscrow(token(), deposit_of(account, host))
            .amount
            .value;
        check(amount > 0, "nothing is deposited with this host");
        let claimed = ClaimedTable::read()
            .get_index_pk()
            .get(&(host, account))
            .map_or(0, |c| c.total);
        let time = now();
        // (An account that is no host any more keeps nobody waiting.)
        let wait = HostTable::read()
            .get_index_pk()
            .get(&host)
            .map_or(0, |row| row.notice_at(time));
        let until = time.saturating_add(wait);
        NoticeTable::new()
            .put(&Notice {
                account,
                host,
                given: time,
                until,
                amount,
                claimed,
            })
            .unwrap();
        Wrapper::emit().history().notice(account, host, until, time);
    }

    /// The sender takes its notice to `host` back: its deposit stays.
    #[action]
    fn cancelNotice(host: AccountNumber) {
        let account = get_sender();
        check(
            NoticeTable::read()
                .get_index_pk()
                .get(&(account, host))
                .is_some(),
            "no notice was given",
        );
        NoticeTable::new().erase(&(account, host));
        Wrapper::emit().history().notice(account, host, 0, now());
    }

    /// The sender takes back what its notice was for and the host has not
    /// drawn (`deposits::freed`), the notice having run out. What it paid
    /// in after the notice stays, until another notice has run out.
    #[action]
    fn takeBack(host: AccountNumber) {
        let account = get_sender();
        let Some(given) = NoticeTable::read().get_index_pk().get(&(account, host)) else {
            abort_message("give notice first")
        };
        let time = now();
        check(time >= given.until, "the notice has not run out");
        let tokens = psibase::services::tokens::Wrapper::call();
        let claimed = ClaimedTable::read()
            .get_index_pk()
            .get(&(host, account))
            .map_or(0, |c| c.total);
        let left = tokens
            .getEscrow(token(), deposit_of(account, host))
            .amount
            .value
            .min(crate::deposits::freed(given.amount, given.claimed, claimed));
        if left > 0 {
            tokens.transfer(
                token(),
                deposit_of(account, host),
                psibase::services::tokens::Address::own(account),
                left.into(),
                "deposit taken back".into(),
                vec![],
                psibase::services::tokens::TransferFlags::NONE,
                psibase::services::tokens::Terms::NONE,
            );
        }
        NoticeTable::new().erase(&(account, host));
        Wrapper::emit()
            .history()
            .tookBack(account, host, left, time);
    }
}

#[cfg(all(test, target_family = "wasm"))]
mod tests;

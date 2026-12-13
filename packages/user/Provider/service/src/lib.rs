//! The registry of the network's hosting providers (gofractally/psibase#2331).
//!
//! A provider is an account that runs one or more nodes. It states, on chain,
//! the domains it serves from, addresses for when DNS does not work, its
//! prices and the most it lets an account owe.
//!
//! A domain is a claim, not a title: any number of accounts may claim the same
//! domain, and a page believes a claim only when the node it was loaded from
//! names the same account. So a claim cannot be used to take a domain from
//! the provider that serves it.
//!
//! Units, the same for every provider so that prices compare. Each is an
//! amount of the network's token in its smallest unit:
//!  - `cpu_price`: per second of elapsed time handling a request
//!  - `net_price`: per gigabyte sent or received
//!  - `storage_price`: per gigabyte stored for thirty days

pub const MAX_DOMAINS: usize = 8;
pub const MAX_ADDRESSES: usize = 8;
pub const MAX_DOMAIN_LEN: usize = 253;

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

#[psibase::service_tables]
pub mod tables {
    use psibase::AccountNumber;

    #[table(name = "ProviderTable", index = 0)]
    #[derive(
        Default,
        async_graphql::SimpleObject,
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
    pub struct Provider {
        #[primary_key]
        pub account: AccountNumber,
        pub cpu_price: u64,
        pub net_price: u64,
        pub storage_price: u64,
        /// The most an account may owe this provider before it is asked to pay.
        pub credit_limit: u64,
        pub addresses: Vec<String>,
    }

    #[table(name = "DomainTable", index = 1)]
    #[derive(
        Default,
        async_graphql::SimpleObject,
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
        pub provider: AccountNumber,
        pub domain: String,
    }

    impl Domain {
        #[primary_key]
        pub fn pk(&self) -> (AccountNumber, String) {
            (self.provider, self.domain.clone())
        }

        #[secondary_key(1)]
        pub fn by_domain(&self) -> (String, AccountNumber) {
            (self.domain.clone(), self.provider)
        }
    }
}

#[psibase::service(name = "provider", tables = "tables")]
pub mod service {
    use crate::tables::{Domain, DomainTable, Provider, ProviderTable};
    use crate::{valid_address, valid_domain, MAX_ADDRESSES, MAX_DOMAINS};
    use psibase::*;

    /// Prices apply from the block that carries this event.
    #[event(history)]
    pub fn prices(provider: AccountNumber, cpu_price: u64, net_price: u64, storage_price: u64) {}

    #[event(history)]
    pub fn credit_limit(provider: AccountNumber, credit_limit: u64) {}

    #[event(history)]
    pub fn unregistered(provider: AccountNumber) {}

    fn check(condition: bool, message: &str) {
        if !condition {
            abort_message(message);
        }
    }

    fn registered(account: AccountNumber) -> Provider {
        ProviderTable::read()
            .get_index_pk()
            .get(&account)
            .unwrap_or_else(|| abort_message("not a registered provider"))
    }

    fn domains_of(account: AccountNumber) -> Vec<Domain> {
        DomainTable::read()
            .get_index_pk()
            .range((account, String::new())..)
            .take_while(|d| d.provider == account)
            .collect()
    }

    /// The sender becomes a provider, or replaces its prices and credit limit.
    #[action]
    fn register(cpu_price: u64, net_price: u64, storage_price: u64, credit_limit: u64) {
        let account = get_sender();
        let table = ProviderTable::new();
        let old = table.get_index_pk().get(&account);
        let row = Provider {
            account,
            cpu_price,
            net_price,
            storage_price,
            credit_limit,
            addresses: old
                .as_ref()
                .map(|o| o.addresses.clone())
                .unwrap_or_default(),
        };
        if old.as_ref() == Some(&row) {
            return;
        }
        table.put(&row).unwrap();
        let prices_changed = old.as_ref().map_or(true, |o| {
            (o.cpu_price, o.net_price, o.storage_price) != (cpu_price, net_price, storage_price)
        });
        if prices_changed {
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

    /// The sender claims a domain it serves from.
    #[action]
    #[allow(non_snake_case)]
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
            "a provider registers at most 8 domains",
        );
        DomainTable::new()
            .put(&Domain {
                provider: account,
                domain,
            })
            .unwrap();
    }

    #[action]
    #[allow(non_snake_case)]
    fn removeDomain(domain: String) {
        let account = get_sender();
        DomainTable::new().erase(&(account, domain));
    }

    /// Replaces the provider's addresses: where its nodes answer when DNS does not.
    #[action]
    #[allow(non_snake_case)]
    fn setAddresses(addresses: Vec<String>) {
        let account = get_sender();
        let mut row = registered(account);
        check(
            addresses.len() <= MAX_ADDRESSES,
            "a provider registers at most 8 addresses",
        );
        for (i, a) in addresses.iter().enumerate() {
            check(valid_address(a), "not an IPv4 or IPv6 address");
            check(!addresses[..i].contains(a), "an address is listed twice");
        }
        if row.addresses == addresses {
            return;
        }
        row.addresses = addresses;
        ProviderTable::new().put(&row).unwrap();
    }

    /// The sender stops being a provider. Its row and its domains are deleted.
    #[action]
    fn unregister() {
        let account = get_sender();
        registered(account);
        let domains = DomainTable::new();
        for d in domains_of(account) {
            domains.erase(&d.pk());
        }
        ProviderTable::new().erase(&account);
        Wrapper::emit().history().unregistered(account);
    }

    #[action]
    #[allow(non_snake_case)]
    fn getProvider(account: AccountNumber) -> Option<Provider> {
        ProviderTable::read().get_index_pk().get(&account)
    }
}

#[cfg(test)]
mod tests;

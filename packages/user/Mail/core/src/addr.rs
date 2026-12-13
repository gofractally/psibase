//! Addresses: `name` is an account of this network, `name@network` an
//! account of another. A network is named as its host is written
//! (`psinet.example`), lowercase.

/// The most bytes of an address.
pub const MAX_ADDR: usize = 96;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Address {
    pub name: String,
    /// None: this network.
    pub network: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddrError {
    Empty,
    TooLong,
    /// Not an account's name: 1 to 18 of `a-z 0-9 -`, a letter first.
    Name,
    /// Not a network's name: labels of `a-z 0-9 -` separated by dots, an optional `:port`.
    Network,
}

pub fn account_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 18
        && bytes[0].is_ascii_lowercase()
        && bytes.iter().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
}

fn network_name(network: &str) -> bool {
    let (host, port) = match network.rsplit_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (network, None),
    };
    if let Some(port) = port {
        if port.is_empty() || port.len() > 5 || !port.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
    }
    !host.is_empty()
        && host.len() <= 70
        && host.split('.').all(|label| {
            let b = label.as_bytes();
            !b.is_empty() && b[0] != b'-' && b[b.len() - 1] != b'-' && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
        })
}

impl Address {
    /// What a person typed: spaces around it and capitals are forgiven.
    pub fn parse(text: &str) -> Result<Address, AddrError> {
        let text = text.trim().to_ascii_lowercase();
        if text.is_empty() {
            return Err(AddrError::Empty);
        }
        if text.len() > MAX_ADDR {
            return Err(AddrError::TooLong);
        }
        let (name, network) = match text.split_once('@') {
            Some((name, network)) => (name, Some(network)),
            None => (text.as_str(), None),
        };
        if !account_name(name) {
            return Err(AddrError::Name);
        }
        if let Some(network) = network {
            if !network_name(network) {
                return Err(AddrError::Network);
            }
        }
        Ok(Address { name: name.to_string(), network: network.map(str::to_string) })
    }

    /// The address as it is written; `here`: this network's name, which is left out.
    pub fn local_to(mut self, here: &str) -> Address {
        if self.network.as_deref() == Some(here) {
            self.network = None;
        }
        self
    }

    pub fn is_local(&self) -> bool {
        self.network.is_none()
    }
}

impl core::fmt::Display for Address {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match &self.network {
            None => f.write_str(&self.name),
            Some(network) => write!(f, "{}@{}", self.name, network),
        }
    }
}

/// A line of addresses as typed in To: separated by commas, semicolons or
/// spaces. Each: the address, or the text that is none and why.
pub fn parse_list(text: &str) -> Vec<Result<Address, (String, AddrError)>> {
    text.split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .filter(|part| !part.trim().is_empty())
        .map(|part| Address::parse(part).map_err(|error| (part.trim().to_string(), error)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_local_and_a_name_at_a_network_is_not() {
        assert_eq!(Address::parse(" Alice ").unwrap(), Address { name: "alice".into(), network: None });
        let far = Address::parse("bob@psinet.example:8080").unwrap();
        assert_eq!((far.name.as_str(), far.network.as_deref()), ("bob", Some("psinet.example:8080")));
        assert_eq!(far.to_string(), "bob@psinet.example:8080");
        assert!(far.clone().local_to("psinet.example:8080").is_local());
        assert!(!far.local_to("other.example").is_local());
    }

    #[test]
    fn what_is_no_address_is_refused_with_why() {
        assert_eq!(Address::parse(""), Err(AddrError::Empty));
        assert_eq!(Address::parse("9lives"), Err(AddrError::Name));
        assert_eq!(Address::parse("a_b"), Err(AddrError::Name));
        assert_eq!(Address::parse("alice@"), Err(AddrError::Network));
        assert_eq!(Address::parse("alice@-x.y"), Err(AddrError::Network));
        assert_eq!(Address::parse("alice@x.y:port"), Err(AddrError::Network));
        assert_eq!(Address::parse(&"a".repeat(97)), Err(AddrError::TooLong));
    }

    #[test]
    fn a_line_of_addresses_is_split_on_commas_semicolons_and_spaces() {
        let list = parse_list("alice, bob;carol  dave@far.net , b@d!");
        assert_eq!(list.len(), 5);
        assert_eq!(list[3].as_ref().unwrap().to_string(), "dave@far.net");
        assert_eq!(list[4], Err(("b@d!".to_string(), AddrError::Network)));
    }
}

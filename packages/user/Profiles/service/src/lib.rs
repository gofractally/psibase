pub const MAX_AVATAR_SIZE: usize = 100 * 1024;

pub use psibase::image_content_type::{
    mime as content_type_mime, parse as parse_content_type, ImgContentType,
};

#[psibase::service_tables]
pub mod tables {
    use psibase::AccountNumber;

    #[table(name = "ProfileTable", index = 0)]
    #[derive(
        Default,
        psio::GraphqlObject,
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Profile {
        #[primary_key]
        pub account: AccountNumber,

        pub display_name: String,
        pub bio: String,
    }

    /// THE ACCOUNT'S PREFERRED PROVIDER: the origin of the node at which the
    /// account can be reached (`https://node.example`: the network's root
    /// origin as that node serves it). Public, as the profile is. A TABLE OF
    /// ITS OWN, so that the stored layout of `Profile` (deployed) is what it
    /// was: no row is migrated, and an account that has said none has no row.
    #[table(name = "ProviderTable", index = 1)]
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
    pub struct Provider {
        #[primary_key]
        pub account: AccountNumber,
        pub origin: String,
    }
}

/// The most bytes of a provider's origin.
pub const MAX_PROVIDER: usize = 128;

/// Whether `origin` is the origin of a node as it is stored: `http://` or
/// `https://`, a host in lower case (letters, digits, `.`, `-`; or an IPv6
/// address in brackets), an optional port, and NOTHING after it (no path,
/// not even `/`; no query; no name or password). At most [`MAX_PROVIDER`] bytes.
pub fn valid_provider(origin: &str) -> bool {
    if origin.len() > MAX_PROVIDER {
        return false;
    }
    let Some(rest) = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"))
    else {
        return false;
    };
    let (host, port) = match rest.strip_prefix('[') {
        Some(v6) => match v6.split_once(']') {
            Some((address, after))
                if !address.is_empty()
                    && address
                        .bytes()
                        .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase() || c == b':') =>
            {
                (
                    None,
                    match after.strip_prefix(':') {
                        Some(port) => Some(port),
                        None if after.is_empty() => None,
                        None => return false,
                    },
                )
            }
            _ => return false,
        },
        None => match rest.split_once(':') {
            Some((host, port)) => (Some(host), Some(port)),
            None => (Some(rest), None),
        },
    };
    if let Some(host) = host {
        let label = |l: &str| {
            !l.is_empty()
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        };
        if host.is_empty() || !host.split('.').all(label) {
            return false;
        }
    }
    match port {
        Some(port) => {
            !port.is_empty()
                && port.len() <= 5
                && !port.starts_with('0')
                && port.bytes().all(|c| c.is_ascii_digit())
                && port.parse::<u32>().is_ok_and(|p| p <= 65535)
        }
        None => true,
    }
}

#[psibase::service(name = "profiles", tables = "tables")]
pub mod service {
    use crate::tables::{Profile, ProfileTable, Provider, ProviderTable};
    use crate::{content_type_mime, ImgContentType, MAX_AVATAR_SIZE};
    use psibase::services::sites::Wrapper as Sites;
    use psibase::*;

    #[action]
    #[allow(non_snake_case)]
    fn setProfile(display_name: String, bio: String) {
        let table = ProfileTable::new();

        let caller = get_sender();
        let new_profile = Profile {
            account: caller,
            display_name: display_name.clone(),
            bio: bio.clone(),
        };

        table.put(&new_profile).unwrap();
    }

    #[action]
    #[allow(non_snake_case)]
    fn getProfile(account: AccountNumber) -> Option<Profile> {
        ProfileTable::read().get_index_pk().get(&account)
    }

    /// The sender's preferred provider: a node's origin (see
    /// [`crate::valid_provider`]). EMPTY: the sender names none any more
    /// (the row is removed). Nothing else of the profile is touched.
    #[action]
    #[allow(non_snake_case)]
    fn setProvider(origin: String) {
        let table = ProviderTable::new();
        let caller = get_sender();
        if origin.is_empty() {
            table.erase(&caller);
            return;
        }
        if !crate::valid_provider(&origin) {
            abort_message("not a node's origin");
        }
        table
            .put(&Provider {
                account: caller,
                origin,
            })
            .unwrap();
    }

    /// The account's preferred provider; EMPTY: it has named none.
    #[action]
    #[allow(non_snake_case)]
    fn getProvider(account: AccountNumber) -> String {
        ProviderTable::read()
            .get_index_pk()
            .get(&account)
            .map(|row| row.origin)
            .unwrap_or_default()
    }

    #[action]
    #[allow(non_snake_case)]
    fn uploadAvatar(image: Vec<u8>, contentType: ImgContentType) {
        assert!(
            image.len() <= MAX_AVATAR_SIZE,
            "Avatar exceeds max file size of {MAX_AVATAR_SIZE} bytes"
        );
        let Some(content_type) = content_type_mime(contentType) else {
            abort_message("Avatar content type not allowed");
        };

        let caller = get_sender();
        Sites::call().storeSys(
            format!("/avatar/{caller}").into(),
            content_type.to_string(),
            None,
            image,
        );
    }

    #[action]
    #[allow(non_snake_case)]
    fn removeAvatar() {
        let caller = get_sender();
        Sites::call().remove(format!("/avatar/{caller}").into());
    }
}

#[cfg(test)]
mod tests;

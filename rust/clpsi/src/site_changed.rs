//! WHAT THE TERMINAL ITSELF LISTENS FOR on its event socket, beside the
//! block event (issue 2717): THAT AN ACCOUNT'S SITE CHANGED,
//! as the two services that serve sites tell everybody. clpsi runs the
//! client plugin it fetched from an app's site; these events are how it
//! hears that the file there may be another. (This is the browser host's
//! `packages/user/Supervisor/ui/src/host/site-changed.ts`, for a terminal.)
//!
//! - `ipfs`, UI event index 1, "this account's site changed"
//!   (packages/user/Ipfs/service/src/store.rs `site_changed`): the
//!   account, 8 bytes little-endian, then the 32 bytes of its new site
//!   folder (all zeros: it has none). It does not say which file.
//! - `sites`, UI event bit 1, `SiteFileChanged { site, path, contentHash }`
//!   (packages/user/Sites/include/services/user/Sites.hpp): one file of a
//!   site was stored, replaced or removed. An EMPTY path: some file, whose
//!   path did not fit.
//!
//! An event says that a site changed, NOT that its client plugin did:
//! nothing here fetches, and what is read out of an event is the account
//! alone.
//!
//! NOT NARROWED AT THE NODE: a filter is a service and a mask of its
//! events (no account, no key), so a terminal that listens is told of
//! every such change on the network, whoever's site it is. Anybody can
//! cause one by writing to their own site. So what is done with one for an
//! app that does not run here must be nothing (`Driver::site_changed`).

use crate::events::{Listener, UiEventBody, KIND_UI};
use psibase::AccountNumber;
use psio::{PsszPack, PsszUnpack};

/// Where an app's client plugin is on its site.
pub const PLUGIN_PATH: &str = "/client/client-plugin.wasm";

/// `ipfs`' `UI_SITE_CHANGED`: its event of index 1.
const FILES: Listener = Listener {
    service: psibase::services::ipfs::SERVICE,
    bits: 1 << 1,
    kinds: KIND_UI,
};
/// `sites`' `SiteFileChanged::eventBit`.
const SITES: Listener = Listener {
    service: psibase::services::sites::SERVICE,
    bits: 1,
    kinds: KIND_UI,
};

/// What the terminal listens for: the two UI events above, and nothing
/// else of either service.
pub const LISTENERS: [Listener; 2] = [FILES, SITES];

/// The data of `ipfs`' event: the bytes themselves, with no header (a
/// record of fixed size).
#[derive(Debug, PsszPack, PsszUnpack)]
#[psio(definition_will_not_change)]
struct SiteChanged {
    account: AccountNumber,
    folder: [u8; 32],
}

/// The data of `sites`' event.
#[derive(Debug, PsszPack, PsszUnpack)]
struct SiteFileChanged {
    site: AccountNumber,
    path: String,
    content_hash: [u8; 32],
}

/// The account whose client plugin file MAY be another, if that is what
/// the event `body` says: its site changed (`ipfs`), or the file at the
/// plugin's path of its site did, or a file whose path the event could
/// not carry (`sites`). None: any other event, any other file, or bytes
/// that are neither.
pub fn plugin_may_have_changed(body: &[u8]) -> Option<AccountNumber> {
    let event = UiEventBody::of(body)?;
    let account = if FILES.hears(&event) {
        psio::from_pssz::<SiteChanged>(&event.data).ok()?.account
    } else if SITES.hears(&event) {
        let changed = psio::from_pssz::<SiteFileChanged>(&event.data).ok()?;
        if !changed.path.is_empty() && changed.path != PLUGIN_PATH {
            return None;
        }
        changed.site
    } else {
        return None;
    };
    (account.value != 0).then_some(account)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The kind bit of a UI event, in an event's type.
    const UI: u64 = 1 << 56;

    fn account(name: &str) -> AccountNumber {
        AccountNumber::from_exact(name).unwrap()
    }

    fn body(service: &str, r#type: u64, data: Vec<u8>) -> Vec<u8> {
        psio::to_pssz(&UiEventBody {
            service: account(service),
            r#type,
            data,
        })
    }

    /// `ipfs` tells that `app`'s site changed: the event as a subscriber has it.
    pub(crate) fn files_say(app: &str) -> Vec<u8> {
        let data = psio::to_pssz(&SiteChanged {
            account: account(app),
            folder: [7; 32],
        });
        body("ipfs", UI | 1 << 1, data)
    }

    fn sites_data(site: &str, path: &str) -> Vec<u8> {
        psio::to_pssz(&SiteFileChanged {
            site: account(site),
            path: path.to_string(),
            content_hash: [7; 32],
        })
    }

    /// `sites` tells that the file at `path` of `app`'s site changed.
    pub(crate) fn sites_say(app: &str, path: &str) -> Vec<u8> {
        body("sites", UI | 1, sites_data(app, path))
    }

    #[test]
    fn the_listeners_are_the_two_events_and_nothing_else_of_either_service() {
        let listeners: Vec<(String, u64, u8)> = LISTENERS
            .iter()
            .map(|listener| (listener.service.to_string(), listener.bits, listener.kinds))
            .collect();
        assert_eq!(
            listeners,
            [
                ("ipfs".to_string(), 0b10, 1),
                ("sites".to_string(), 0b01, 1)
            ]
        );
    }

    #[test]
    fn ipfs_says_whose_site_changed_in_the_bytes_the_service_writes() {
        // As packages/user/Ipfs/service/src/store.rs `site_changed` writes
        // them: the account's number, little-endian, then the folder's id.
        let mut data = account("profiles").value.to_le_bytes().to_vec();
        data.extend([9u8; 32]);
        assert_eq!(data.len(), 40);
        let said = |data: Vec<u8>| plugin_may_have_changed(&body("ipfs", UI | 1 << 1, data));
        assert_eq!(said(data.clone()), Some(account("profiles")));
        // (No folder any more: all zeros.)
        let mut removed = account("profiles").value.to_le_bytes().to_vec();
        removed.extend([0u8; 32]);
        assert_eq!(said(removed), Some(account("profiles")));
        assert_eq!(
            plugin_may_have_changed(&files_say("profiles")),
            Some(account("profiles"))
        );
        // Data that is no such record: too short, too long, nobody's.
        assert_eq!(said(data[..39].to_vec()), None);
        assert_eq!(said([&data[..], &[0u8][..]].concat()), None);
        assert_eq!(said(vec![0u8; 40]), None);
        // Another event of `ipfs` (index 0: an account's files), the same
        // bit of another kind, and another service's event of that bit.
        assert_eq!(
            plugin_may_have_changed(&body("ipfs", UI | 1, data.clone())),
            None
        );
        assert_eq!(
            plugin_may_have_changed(&body("ipfs", (2 << 56) | 1 << 1, data.clone())),
            None
        );
        assert_eq!(
            plugin_may_have_changed(&body("forum", UI | 1 << 1, data)),
            None
        );
    }

    #[test]
    fn sites_says_whose_plugin_file_changed_and_no_other_file_counts() {
        for path in [PLUGIN_PATH, ""] {
            assert_eq!(
                plugin_may_have_changed(&sites_say("profiles", path)),
                Some(account("profiles")),
                "{path:?}"
            );
        }
        // Another file of the site, and paths that only look like the plugin's.
        for path in [
            "/index.html",
            "/cli/cli.wasm",
            "/client/client-plugin.wasm/",
            "client/client-plugin.wasm",
            "/client/Client-Plugin.wasm",
        ] {
            assert_eq!(
                plugin_may_have_changed(&sites_say("profiles", path)),
                None,
                "{path:?}"
            );
        }
        // Another event of `sites`, the same bit of another kind, another
        // service's event of that bit, and data that is no such record.
        let data = sites_data("profiles", PLUGIN_PATH);
        assert_eq!(
            plugin_may_have_changed(&body("sites", UI | 2, data.clone())),
            None
        );
        assert_eq!(
            plugin_may_have_changed(&body("sites", (2 << 56) | 1, data.clone())),
            None
        );
        assert_eq!(
            plugin_may_have_changed(&body("forum", UI | 1, data.clone())),
            None
        );
        assert_eq!(
            plugin_may_have_changed(&body("sites", UI | 1, data[..data.len() - 1].to_vec())),
            None
        );
        assert_eq!(
            plugin_may_have_changed(&body("sites", UI | 1, b"no record".to_vec())),
            None
        );
        assert_eq!(plugin_may_have_changed(b"no event"), None);
    }
}

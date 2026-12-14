//! FILES AT A HOST (`x-files`), for the Files page: the page hands parts
//! and names to this plugin, and the plugin's own store verifies the host,
//! seals, signs and talks to it. The page contacts no host and is handed
//! no key and nothing signed.
//!
//! The interface and what answers it are the shared `xfiles-client-api`
//! and `xfiles-client` (`page_files`); here it is exported as
//! `ipfs.hosts`. THE ONE PLACE THAT SAYS what each method takes, checks
//! and asks the person is `packages/local/XFiles/XFILES.md`. In short:
//! only the Files app's own page may call; a file that stops being kept
//! and a file made public at the person's cost are asked of the person by
//! the client, never by the page.

pub use xfiles_client_api::{HostFile, HostUpload, Put};

xfiles_client_api::hosts_interface!("ipfs.hosts");

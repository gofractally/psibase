//! FILES AT A HOST (`x-files`), for the Files page: the page hands parts
//! and names to this plugin, and the plugin's own store verifies the host,
//! seals, signs and talks to it. The page contacts no host and is handed
//! no key and nothing signed.
//!
//! The interface and what answers it are the shared `xfiles-client-api`
//! and `xfiles-client` (`page_files`); here it is exported as
//! `ipfs.hosts`. THE ONE PLACE THAT SAYS what each method takes, checks
//! and asks the person is `packages/local/XFiles/XFILES.md`. In short:
//! only the Files app's own page may call. THE PLUGIN ASKS THE PERSON
//! NOTHING: a file that stops being kept, and a file made public at the
//! person's cost, are asked of the person by the Files page before it
//! calls (`ui/src/lib/host-files.ts`, the confirm sheet). So the question
//! rests on that page alone; no other app's page or plugin reaches these
//! calls.

pub use xfiles_client_api::{HostFile, HostUpload, Put};

xfiles_client_api::hosts_interface!("ipfs.hosts");

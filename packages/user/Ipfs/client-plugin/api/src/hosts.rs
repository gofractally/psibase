//! FILES AT A HOST (`x-files`): what the Files page cannot do itself.
//!
//! The interface and what answers it are the shared `xfiles-client-api`
//! and `xfiles-client`; here it is exported as `ipfs.hosts`. THE ONE PLACE
//! THAT SAYS what each method takes, checks, signs and asks the person is
//! `packages/local/XFiles/XFILES.md`, "What an app's page may ask of its
//! plugin". In short: only the Files app's own page may call; nothing a
//! caller passes is signed as given; a file that stops being kept, a file
//! made public at the person's cost and keys opened in bulk are asked of
//! the person by the client, never by the page.

pub use xfiles_client_api::{
    state, FileKey, Hello, HostFile, Opening, Put, Seen, Statement, TreeRoot, Upload, MAX_KEYS,
};

xfiles_client_api::hosts_interface!("ipfs.hosts", files);

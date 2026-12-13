//! FILES AT A HOST (`x-files`): what the Files page cannot do itself.
//!
//! The page moves bytes; it holds no key and decides nothing about who a
//! host is. This module does the four things that need the chain's word or
//! the person's key (`packages/local/XFiles/XFILES.md` is the contract with
//! the host; the records are `xfiles_wire`'s):
//!
//! 1. `host_hello` / `host_open`: IS THIS DOMAIN THE HOST IT CLAIMS TO BE,
//!    and if so, a session statement for it. The plugin makes the nonce,
//!    reads the host's row from the Hosts registry THROUGH THE PERSON'S OWN
//!    NODE (never from the host), checks that the registry lists the domain
//!    for that account and that the node's answer is signed by the key in
//!    that row, and only then signs the statement.
//! 2. `host_root` / `host_seen`: a signed root update, and the check of
//!    what the host answered (its countersignature, by the same key).
//! 3. `seal_keys`: fresh content keys, each with its box sealed to the
//!    person's own encryption key in this app.
//! 4. `open_keys`: the content keys of boxes, opened by the person's vault.
//! 5. `tree_seal` / `tree_open`: the list of the account's files at a host
//!    (a pssz record), sealed to the account and opened by its vault. The
//!    host stores it as one block it cannot read.
//!
//! 6. `permit_body`: the record that says who may read files, as bytes
//!    to post (no key is used). `host_statement`: a host's signed statement
//!    of a month, checked against the host's key on chain.
//!
//! WHO MAY CALL: THE FILES APP'S OWN PAGE, AND NOBODY ELSE. Another app's
//! plugin, another app's page, the host: refused, each method, before
//! anything is read or made (`own page only`).
//!
//! NO SIGNING ORACLE. Nothing a caller passes is signed as given. The
//! plugin signs exactly two records, each built here, each under its own
//! context label, by the person's signing key IN THIS APP (which signs
//! nothing on chain):
//!
//! - `xfiles_wire::Session` (`x-files.Session.v1`): host account and domain
//!   as VERIFIED in step 1 (the caller names only a domain it has just had
//!   verified), the signed-in account, this app, an expiry the plugin sets
//!   (30 minutes), the host's one-time nonce from its signed answer.
//! - `xfiles_wire::Root` (`x-files.Root.v1`): the same verified host and
//!   domain, the signed-in account, this app, the plugin's clock; from the
//!   caller: the root's content id (checked to be one), the byte and file
//!   counts, and the previous root as the host answered it (checked: both
//!   signatures), from which the sequence and the link are derived here.
//!
//! WHAT LEAVES THE PLUGIN, to the page: bytes to post (a challenge, a
//! signed statement, a signed update), verdicts, and CONTENT KEYS: one
//! random 32-byte key per file, used for that file's parts and nothing
//! else. No key of the person's leaves the vault, and none is in the
//! plugin. A page of another origin gets none of it: it cannot call.
//!
//! The interface and what answers it are the shared `xfiles-client-api`
//! and `xfiles-client` (any app opens a host session the same way, as
//! itself); here it is exported as `ipfs.hosts`, behind the own-page gate.

pub use xfiles_client_api::{state, FileKey, Hello, HostFile, Opening, Seen, Statement, MAX_KEYS};

xfiles_client_api::hosts_interface!("ipfs.hosts");

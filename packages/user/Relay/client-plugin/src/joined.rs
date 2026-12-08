//! EVIDENCE ON A TRANSACTION ANOTHER APP'S PLUGIN OPENED.
//!
//! `prove_into` joins the caller's transaction as the wallet's
//! `deposit_into` does, but what it adds is not an action: it is
//! evidence, a claim for relay's own verify service with its proof. The
//! host has no call for that yet (`host::tx_add` takes actions; evidence
//! goes only on a plugin's own `submit_with`). WHAT IS NEEDED OF THE
//! HOST is declared here, as the plugin calls it, until the plugin
//! library carries it:
//!
//! `tx_prove(handle: u64, evidence: Vec<Evidence>)` (the name the host's
//! builder gave it; `packages/user/Supervisor/EVIDENCE-QUESTIONS.md`,
//! section D): attaches
//! evidence to the shared transaction `handle`, attributed to the
//! calling plugin's app. The rule the host would keep: only while it is
//! serving a request the opener made (as `tx_add`); the verify service
//! of each piece is the calling plugin's own account or one installed by
//! ITS package (never the opener's say), and never a key verifier; the
//! bounds of `host::evidence_out_of_bounds` hold for the transaction as
//! a whole; the claims go after the signer's key claim in the order
//! attached, and each proof beside its claim.

use psibase_client_plugin::envelope::HOST;
use psibase_client_plugin::host::Evidence;
use psibase_client_plugin::{interface, Remote, Result};

interface! {
    pub trait Api = "host" {
        fn tx_prove(handle: u64, evidence: Vec<Evidence>);
    }
}

/// Attaches `evidence` to the transaction `handle`, which another app's
/// plugin opened and handed over.
pub async fn attach(handle: u64, evidence: Vec<Evidence>) -> Result<()> {
    api::Proxy(Remote::new(HOST)).tx_prove(handle, evidence).await
}

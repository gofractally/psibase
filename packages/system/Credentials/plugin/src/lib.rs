#[allow(warnings)]
mod bindings;
mod claim;

use bindings::*;
use exports::credentials::plugin::api::Guest as Api;
use host::crypto::keyvault as HostCrypto;
use host::http::api as Server;
use host::types::types::{Claim, Pem};
use transact::plugin::api as Transact;

struct Credentials;

/// THE ONE READ OF THE NODE'S LIST OF CHECKERS (`GET /common/checkers`):
/// which checker account holds which code now. It is read each time a claim
/// is made and never kept. The answer's bytes have one reader, the
/// library's (`psibase::Checkers::of_bytes`): it is called here, and
/// nothing else in this plugin reads them.
fn current_checkers() -> psibase::Checkers {
    let answer = Server::get_bytes("/common/checkers")
        .expect("the node's list of this chain's checkers could not be read");
    psibase::Checkers::of_bytes(&answer).unwrap_or_else(|why| {
        panic!("the node's list of this chain's checkers cannot be read: {why}")
    })
}

impl Api for Credentials {
    fn use_p256_credential(p256_priv: Pem) {
        let pubkey_pem = HostCrypto::import_key_transient(&p256_priv)
            .expect("host:crypto::import_key_transient failed");
        let pubkey_der = HostCrypto::to_der(&pubkey_pem).expect("host:crypto::to_der failed");

        // The claim names the code that checks the key by its whole hash,
        // as the chain lists it now for the key's type (`claim`): no hash,
        // no claim.
        let checker = claim::checker_of(&current_checkers(), &pubkey_der)
            .unwrap_or_else(|why| panic!("no claim can be made for the credential's key: {why}"));
        let claim = Claim {
            checker: checker.to_vec(),
            raw_data: pubkey_der,
        };
        Transact::add_signature(&claim).expect("transact::add_signature failed");
    }
}

bindings::export!(Credentials with_types_in bindings);

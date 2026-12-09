#[allow(warnings)]
mod bindings;
mod errors;
use errors::ErrorType::Unauthorized;

use bindings::exports::auth_any::plugin::session::Guest as Session;
use bindings::exports::transact_hook_user_auth::{Guest as HookUserAuth, *};
use bindings::host::client::api as Client;
use bindings::host::types::types::{self as CommonTypes, Pem};

struct AuthAny;

impl HookUserAuth for AuthAny {
    fn on_user_auth_claim(_: String) -> Result<Option<Claim>, CommonTypes::Error> {
        Ok(None)
    }

    fn on_user_auth_proof(_: String, _: Vec<u8>) -> Result<Option<Proof>, CommonTypes::Error> {
        Ok(None)
    }
}

impl Session for AuthAny {
    fn import_credential(
        _account_name: String,
        _private_key: Pem,
    ) -> Result<(), CommonTypes::Error> {
        if Client::get_sender() != "host" {
            return Err(Unauthorized("session::import_credential").into());
        }
        Ok(())
    }

    fn login_claim(_account_name: String) -> Result<Option<Claim>, CommonTypes::Error> {
        if Client::get_sender() != "host" {
            return Err(Unauthorized("session::login_claim").into());
        }
        Ok(None)
    }
}

bindings::export!(AuthAny with_types_in bindings);

//! The merkle service: a service's provable events
//! (gofractally/psibase#2447, `packages/user/Merkle`).

use crate as psibase;

#[crate::service(name = "merkle", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    use crate::{AccountNumber, MethodNumber};

    #[action]
    fn init() {
        unimplemented!()
    }

    /// Emits a merkle event of the calling service: `type` is the event's
    /// name, `data` its packed arguments, `parties` the accounts that may
    /// fetch its receipt (at most 16). Returns the event's number.
    #[action]
    fn emit(r#type: MethodNumber, data: Vec<u8>, parties: Vec<AccountNumber>) -> u64 {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}

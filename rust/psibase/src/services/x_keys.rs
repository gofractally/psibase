#[crate::service(name = "x-keys", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    use crate::{Action, Claim};

    /// Asks a service something as an account the caller holds the key of:
    /// calls `action` with `action.sender` as its sender and returns what
    /// the action returned (packed).
    ///
    /// This service holds no key. The caller is a service of the node;
    /// `claim` is the public key it holds in the node's vault and `proof`
    /// is that key's signature of the SHA-256 of "psibase x-keys askAs v1"
    /// followed by the packed action. The claim must authorize
    /// `action.sender` for the action, as it would in a transaction.
    #[action]
    fn askAs(action: Action, claim: Claim, proof: Vec<u8>) -> Vec<u8> {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}

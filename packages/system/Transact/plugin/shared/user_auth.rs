//! WHO SIGNS FOR A TRANSACTION'S SENDER, asked ONCE for a transaction.
//!
//! A transaction of a signed-in user needs two things of the user's auth
//! service's plugin: a claim, before the transaction is put together, and a
//! proof of it, over the transaction's hash. Which service that is, is read
//! from the chain (`accounts`); the claim is made of what the auth plugin
//! reads there (for auth-sig, the account's key record).
//!
//! Both were asked twice, the second time between the claim and the proof:
//! two requests of every push for nothing new. Here the auth service is
//! found once, when the claim is asked for, and kept with the claim for
//! the proof; and the claim is handed back to the auth plugin with the
//! proof's ask, so that it has no need to read again what it made the claim
//! of. Nothing is kept beyond the one transaction: a `UserAuth` is made in
//! it and dropped with it.
//!
//! The asks themselves are behind `Asks`, so that their number can be
//! counted in a test.

/// What is asked outside this plugin for the sender of a transaction.
pub trait Asks {
    type Claim;
    type Proof;
    type Error;

    /// The user's auth service, from the chain: a request.
    fn auth_service(&mut self, user: &str) -> Result<String, Self::Error>;

    /// The auth service's plugin's claim for the user.
    fn claim(&mut self, auth_service: &str, user: &str)
        -> Result<Option<Self::Claim>, Self::Error>;

    /// The same plugin's proof over a transaction, given its own claim back.
    fn proof(
        &mut self,
        auth_service: &str,
        user: &str,
        tx_hash: &[u8; 32],
        claim: Option<&Self::Claim>,
    ) -> Result<Option<Self::Proof>, Self::Error>;
}

/// The sender's auth service and its claim, for the one transaction.
pub struct UserAuth<C> {
    user: String,
    auth_service: String,
    claim: Option<C>,
}

impl<C> UserAuth<C> {
    /// The one ask for the user's auth service, and its plugin's claim.
    pub fn of<A: Asks<Claim = C>>(asks: &mut A, user: &str) -> Result<Self, A::Error> {
        let auth_service = asks.auth_service(user)?;
        let claim = asks.claim(&auth_service, user)?;
        Ok(UserAuth {
            user: user.to_string(),
            auth_service,
            claim,
        })
    }

    pub fn claim(&self) -> Option<&C> {
        self.claim.as_ref()
    }

    /// The proof of that claim, by the plugin that gave it.
    pub fn proof<A: Asks<Claim = C>>(
        &self,
        asks: &mut A,
        tx_hash: &[u8; 32],
    ) -> Result<Option<A::Proof>, A::Error> {
        asks.proof(&self.auth_service, &self.user, tx_hash, self.claim.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A chain and an auth plugin that count what they are asked.
    #[derive(Default)]
    struct Counting {
        accounts: Vec<String>,
        claims: Vec<(String, String)>,
        proofs: Vec<(String, String, Option<String>)>,
    }

    impl Asks for Counting {
        type Claim = String;
        type Proof = String;
        type Error = String;

        fn auth_service(&mut self, user: &str) -> Result<String, String> {
            self.accounts.push(user.to_string());
            Ok("auth-sig".to_string())
        }

        fn claim(&mut self, auth_service: &str, user: &str) -> Result<Option<String>, String> {
            self.claims
                .push((auth_service.to_string(), user.to_string()));
            Ok(Some(format!("the key of {user}")))
        }

        fn proof(
            &mut self,
            auth_service: &str,
            user: &str,
            _tx_hash: &[u8; 32],
            claim: Option<&String>,
        ) -> Result<Option<String>, String> {
            self.proofs
                .push((auth_service.to_string(), user.to_string(), claim.cloned()));
            Ok(Some("signed".to_string()))
        }
    }

    /// THE FAULT: the proof's step asking the chain for the sender's
    /// account a second time (as it did: one more request before every
    /// push, answering what the claim's step had just been told).
    #[test]
    fn one_transaction_asks_for_the_senders_account_once() {
        let mut asks = Counting::default();
        let auth = UserAuth::of(&mut asks, "alice").unwrap();
        assert_eq!(auth.claim(), Some(&"the key of alice".to_string()));
        let proof = auth.proof(&mut asks, &[7; 32]).unwrap();
        assert_eq!(proof, Some("signed".to_string()));

        assert_eq!(asks.accounts, ["alice"], "asks for the account");
        assert_eq!(asks.claims.len(), 1, "asks for a claim");
        assert_eq!(asks.proofs.len(), 1, "asks for a proof");
    }

    /// THE FAULT: the proof asked of another plugin than the one that gave
    /// the claim, or without the claim: the auth plugin would then read the
    /// key again (one more request), or sign for a claim that is not in the
    /// transaction.
    #[test]
    fn the_proof_is_asked_of_the_claims_plugin_with_the_claim_handed_back() {
        let mut asks = Counting::default();
        let auth = UserAuth::of(&mut asks, "alice").unwrap();
        auth.proof(&mut asks, &[7; 32]).unwrap();

        assert_eq!(asks.claims, [("auth-sig".to_string(), "alice".to_string())]);
        assert_eq!(
            asks.proofs,
            [(
                "auth-sig".to_string(),
                "alice".to_string(),
                Some("the key of alice".to_string())
            )]
        );
    }

    /// A chain on which each account has its own auth service.
    #[derive(Default)]
    struct Chain {
        claims: Vec<(String, String)>,
        proofs: Vec<(String, String, Option<String>)>,
    }

    impl Asks for Chain {
        type Claim = String;
        type Proof = String;
        type Error = String;

        fn auth_service(&mut self, user: &str) -> Result<String, String> {
            match user {
                "alice" => Ok("auth-sig".to_string()),
                "shop-2026" => Ok("auth-delg".to_string()),
                other => Err(format!("no account {other}")),
            }
        }

        fn claim(&mut self, auth_service: &str, user: &str) -> Result<Option<String>, String> {
            self.claims
                .push((auth_service.to_string(), user.to_string()));
            Ok(Some(format!("{auth_service}'s claim for {user}")))
        }

        fn proof(
            &mut self,
            auth_service: &str,
            user: &str,
            _tx_hash: &[u8; 32],
            claim: Option<&String>,
        ) -> Result<Option<String>, String> {
            self.proofs
                .push((auth_service.to_string(), user.to_string(), claim.cloned()));
            Ok(Some("signed".to_string()))
        }
    }

    /// THE FAULT: the claim or the proof of a transaction sent as an owned
    /// account asked of another service than THE SENDER'S OWN (the
    /// person's, say): the chain asks the sender's auth service whether
    /// the transaction's claims are enough, so the claim must be the one
    /// that service's plugin names for the sender.
    #[test]
    fn the_claim_and_the_proof_are_asked_of_the_senders_own_auth_service() {
        let mut chain = Chain::default();
        let auth = UserAuth::of(&mut chain, "shop-2026").unwrap();
        assert_eq!(
            auth.claim(),
            Some(&"auth-delg's claim for shop-2026".to_string())
        );
        auth.proof(&mut chain, &[7; 32]).unwrap();
        assert_eq!(
            chain.claims,
            [("auth-delg".to_string(), "shop-2026".to_string())]
        );
        assert_eq!(
            chain.proofs,
            [(
                "auth-delg".to_string(),
                "shop-2026".to_string(),
                Some("auth-delg's claim for shop-2026".to_string())
            )]
        );
    }

    /// THE FAULT: a failed read of the account passed over, and a claim or
    /// a proof asked of no service.
    #[test]
    fn a_failed_ask_for_the_account_is_the_transactions_failure() {
        struct Down;
        impl Asks for Down {
            type Claim = String;
            type Proof = String;
            type Error = String;
            fn auth_service(&mut self, _: &str) -> Result<String, String> {
                Err("the node did not answer".to_string())
            }
            fn claim(&mut self, _: &str, _: &str) -> Result<Option<String>, String> {
                panic!("a claim was asked for with no auth service known")
            }
            fn proof(
                &mut self,
                _: &str,
                _: &str,
                _: &[u8; 32],
                _: Option<&String>,
            ) -> Result<Option<String>, String> {
                panic!("a proof was asked for with no auth service known")
            }
        }
        assert_eq!(
            UserAuth::of(&mut Down, "alice").err(),
            Some("the node did not answer".to_string())
        );
    }
}

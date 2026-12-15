//! THE KEY A TRANSACTION IS SIGNED WITH, read ONCE for a transaction.
//!
//! The transact plugin asks this plugin twice for a transaction of an
//! account: for a claim (the account's key and the verifier stored with it)
//! and then for a proof of it (a signature by that key). Each ask read the
//! account's key record from the chain, with the same query: one request of
//! every push for an answer this plugin had just been given.
//!
//! The two asks are two calls into the plugin, and nothing of the first is
//! kept here for the second (a call is run again from its start while it
//! waits for a signature, and what is kept would be a cache). The transact
//! plugin hands the claim back with the proof's ask instead, and the key
//! signed with is the claim's.
//!
//! The reads are behind `Keys`, so that their number can be counted in a
//! test.

/// What this plugin reads and converts for a claim and its proof.
pub trait Keys {
    type Error;

    /// The account's active key (PEM) and the verifier stored with it, from
    /// the chain: a request.
    fn key_record(&mut self, account: &str) -> Result<(String, String), Self::Error>;

    /// The key's DER form, for the claim.
    fn claim_der(&mut self, key: String) -> Result<Vec<u8>, Self::Error>;

    /// The key's DER form, for a proof made with no claim handed back.
    fn proof_der(&mut self, key: String) -> Result<Vec<u8>, Self::Error>;
}

/// The claim for the account: the verifier it stored with its key (which
/// need not be the default for the key's type), and the key in DER.
pub fn claim_of<K: Keys>(keys: &mut K, account: &str) -> Result<(String, Vec<u8>), K::Error> {
    let (key, verifier) = keys.key_record(account)?;
    Ok((verifier, keys.claim_der(key)?))
}

/// The key to sign the proof with: the key of the claim handed back, which
/// is what `claim_of` answered for this transaction; read from the chain
/// only where no claim was handed back.
pub fn proof_key<K: Keys>(
    keys: &mut K,
    account: &str,
    claim_key: Option<Vec<u8>>,
) -> Result<Vec<u8>, K::Error> {
    match claim_key {
        Some(key) => Ok(key),
        None => {
            let (key, _) = keys.key_record(account)?;
            keys.proof_der(key)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A chain that counts the reads of a key record.
    #[derive(Default)]
    struct Counting {
        reads: Vec<String>,
    }

    impl Keys for Counting {
        type Error = String;

        fn key_record(&mut self, account: &str) -> Result<(String, String), String> {
            self.reads.push(account.to_string());
            Ok((format!("PEM of {account}"), "verify-k1".to_string()))
        }

        fn claim_der(&mut self, key: String) -> Result<Vec<u8>, String> {
            Ok(format!("DER of {key}").into_bytes())
        }

        fn proof_der(&mut self, key: String) -> Result<Vec<u8>, String> {
            Ok(format!("DER of {key}").into_bytes())
        }
    }

    /// THE FAULT: the proof's step reading the account's key record again
    /// though the claim was handed back (as it did: the same query a second
    /// time before every push).
    #[test]
    fn a_claim_and_its_proof_read_the_key_record_once() {
        let mut keys = Counting::default();
        let (verifier, key) = claim_of(&mut keys, "alice").unwrap();
        assert_eq!(verifier, "verify-k1");
        assert_eq!(key, b"DER of PEM of alice");
        assert_eq!(keys.reads, ["alice"]);

        let signs_with = proof_key(&mut keys, "alice", Some(key.clone())).unwrap();
        assert_eq!(keys.reads, ["alice"], "reads of the key record");
        assert_eq!(signs_with, key, "the proof is by the claim's key");
    }

    /// THE FAULT: a proof asked for with no claim handed back signed with
    /// no key, or refused: the key is then read, once, as it was before.
    #[test]
    fn with_no_claim_handed_back_the_key_is_read_for_the_proof() {
        let mut keys = Counting::default();
        let signs_with = proof_key(&mut keys, "alice", None).unwrap();
        assert_eq!(signs_with, b"DER of PEM of alice");
        assert_eq!(keys.reads, ["alice"]);
    }

    /// THE FAULT: a failed read of the key record answered with a claim.
    #[test]
    fn a_failed_read_is_the_claims_failure() {
        struct Down;
        impl Keys for Down {
            type Error = String;
            fn key_record(&mut self, _: &str) -> Result<(String, String), String> {
                Err("the node did not answer".to_string())
            }
            fn claim_der(&mut self, _: String) -> Result<Vec<u8>, String> {
                panic!("a key was converted that was never read")
            }
            fn proof_der(&mut self, _: String) -> Result<Vec<u8>, String> {
                panic!("a key was converted that was never read")
            }
        }
        assert_eq!(
            claim_of(&mut Down, "alice").err(),
            Some("the node did not answer".to_string())
        );
        assert_eq!(
            proof_key(&mut Down, "alice", None).err(),
            Some("the node did not answer".to_string())
        );
    }
}

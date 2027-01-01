//! THE KEY A TRANSACTION IS SIGNED WITH, read ONCE for a transaction.
//!
//! The transact plugin asks this plugin twice for a transaction of an
//! account: for a claim (the account's key and the hash of the code that
//! checks it, both as the account's record holds them) and then for a proof
//! of it (a signature by that key). Each ask read the
//! account's key record from the chain, with the same query: one request of
//! every push for an answer this plugin had just been given.
//!
//! The two asks are two calls into the plugin, and nothing of the first is
//! kept here for the second (a call is run again from its start while it
//! waits for a signature, and what is kept would be a cache). The transact
//! plugin hands the claim back with the proof's ask instead, and the key
//! signed with is the claim's.
//!
//! THE CLAIM'S CHECKER IS THE RECORD'S (doc/consensus/claims-build.md,
//! 3.4, the first row): the 32 bytes stored WITH the key. It is never worked
//! out from the key's type or from a checker account's name: the stored
//! hash may be of code that no checker account holds any more, and a claim
//! under any other hash does not count for the key.
//!
//! The reads are behind `Keys`, so that their number can be counted in a
//! test.

use psibase::Checksum256;

/// What this plugin reads and converts for a claim and its proof.
pub trait Keys {
    type Error;

    /// The account's active key (PEM) and the hash of its checker's code
    /// stored with it, from the chain: a request.
    fn key_record(&mut self, account: &str) -> Result<(String, Checksum256), Self::Error>;

    /// The key's DER form, for the claim.
    fn claim_der(&mut self, key: String) -> Result<Vec<u8>, Self::Error>;

    /// The key's DER form, for a proof made with no claim handed back.
    fn proof_der(&mut self, key: String) -> Result<Vec<u8>, Self::Error>;
}

/// The claim for the account: the hash stored with its key (which need not
/// be the hash of the code the default checker of the key's type holds now),
/// and the key in DER.
pub fn claim_of<K: Keys>(keys: &mut K, account: &str) -> Result<(Checksum256, Vec<u8>), K::Error> {
    let (key, checker) = keys.key_record(account)?;
    Ok((checker, keys.claim_der(key)?))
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

    /// The hash stored with the account's key in these tests: of code that
    /// is NOT what any checker account holds now (it is in no list of
    /// checkers), as the hash of a key stored before its checker's account
    /// was given other code.
    const STORED: Checksum256 = Checksum256([
        0x8f, 0x11, 0xc0, 0x00, 0xff, 0x01, 0x7a, 0x3d, 0x52, 0xe9, 0x06, 0xb4, 0x1c, 0x77, 0xd8,
        0x20, 0x93, 0x4a, 0x65, 0x0e, 0xf1, 0x38, 0xac, 0x5b, 0x07, 0xc2, 0x19, 0x6d, 0xe4, 0x80,
        0x3f, 0xb6,
    ]);

    /// A chain that counts the reads of a key record.
    #[derive(Default)]
    struct Counting {
        reads: Vec<String>,
    }

    impl Keys for Counting {
        type Error = String;

        fn key_record(&mut self, account: &str) -> Result<(String, Checksum256), String> {
            self.reads.push(account.to_string());
            Ok((format!("PEM of {account}"), STORED))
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
        let (checker, key) = claim_of(&mut keys, "alice").unwrap();
        assert_eq!(checker, STORED);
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

    /// THE FAULT: a claim that names another checker than the record's: the
    /// hash of the code the default checker of the key's type holds now, a
    /// constant, or a part of the record's 32 bytes. The key here is a real
    /// secp256k1 key, whose type's default checker is `verify-k1`; the
    /// record holds it with a hash that is not that account's code now, and
    /// the claim carries exactly the record's 32 bytes.
    #[test]
    fn the_claim_names_the_hash_the_record_holds_with_the_key() {
        // (A secp256k1 SubjectPublicKeyInfo: the type is read from these bytes.)
        let mut der = vec![
            0x30, 0x56, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06,
            0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a, 0x03, 0x42, 0x00, 0x04,
        ];
        der.extend([0x5a; 64]);
        let k1 = psibase::verifier_for(&der).expect("a key of a type that has a checker");
        assert_eq!(k1.to_string(), "verify-k1");

        struct Stored(Vec<u8>);
        impl Keys for Stored {
            type Error = String;
            fn key_record(&mut self, _: &str) -> Result<(String, Checksum256), String> {
                Ok(("the key".to_string(), STORED))
            }
            fn claim_der(&mut self, _: String) -> Result<Vec<u8>, String> {
                Ok(self.0.clone())
            }
            fn proof_der(&mut self, _: String) -> Result<Vec<u8>, String> {
                Ok(self.0.clone())
            }
        }
        let (checker, key) = claim_of(&mut Stored(der.clone()), "alice").unwrap();
        assert_eq!(checker, STORED, "the hash stored with the key");
        assert_eq!(key, der);
    }

    /// THE FAULT: a failed read of the key record answered with a claim.
    #[test]
    fn a_failed_read_is_the_claims_failure() {
        struct Down;
        impl Keys for Down {
            type Error = String;
            fn key_record(&mut self, _: &str) -> Result<(String, Checksum256), String> {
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

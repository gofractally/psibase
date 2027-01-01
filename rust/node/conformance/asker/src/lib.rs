//! A service that has claims checked (doc/consensus/claims-build.md, 3.5):
//! the stand-in, in the node's tests, for a service that checks a
//! signature for itself (a sign-in). It asks through the one function the
//! library has for that and returns the library's answer, so the tests
//! hold the library's reading of what a code answered.
//!
//! It takes the hash from whoever calls it, which a real service must
//! never do: a service asks the code the chain's record gives for the key
//! (3.5, "Where the id comes from").

#[allow(non_snake_case)]
#[psibase::service(name = "asker")]
pub mod service {
    use psibase::*;

    /// Whether the code of the hash `code` accepts `proof` for `key` and
    /// `hash`: the answer of `checker_accepts`.
    #[action]
    fn accepts(code: Checksum256, hash: Checksum256, key: Vec<u8>, proof: Vec<u8>) -> bool {
        checker_accepts(&code, &hash, &key, &proof)
    }

    /// Two questions in one action, the answers as they came: what a code
    /// answered the first time is no part of the second answer, and a
    /// refusal by the first does not end the action.
    #[action]
    fn acceptsTwice(
        first: Checksum256,
        second: Checksum256,
        hash: Checksum256,
        key: Vec<u8>,
        proof: Vec<u8>,
    ) -> (bool, bool) {
        (
            checker_accepts(&first, &hash, &key, &proof),
            checker_accepts(&second, &hash, &key, &proof),
        )
    }

    /// The run mode `verify` asked of the library's ordinary call, which
    /// every typed call of an action goes through: the library refuses.
    /// (The action is one by hash: `service` 0, and the hash as its data.)
    #[action]
    fn byCall(code: Checksum256) -> bool {
        let answer = call(
            get_service(),
            AccountNumber::default(),
            MethodNumber::from("verifySys"),
            &code[..],
            3,
        );
        answer == Ok(vec![1])
    }

    /// The same of the call into the caller's own buffer
    #[action]
    fn byCallInto(code: Checksum256) -> bool {
        let mut answer = [0u8; 8];
        let size = call_into(
            get_service(),
            AccountNumber::default(),
            MethodNumber::from("verifySys"),
            &code[..],
            3,
            &mut answer,
        );
        size == Ok(1) && answer[0] == 1
    }
}

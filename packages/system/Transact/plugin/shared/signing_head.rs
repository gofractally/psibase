//! THE NODE'S SIGNING HEAD, as a plugin of Transact takes it
//! (gofractally/psibase#3275, `doc/consensus/claims.md`).
//!
//! What is signed for a transaction depends on the block the transaction
//! names, and the budget for its proofs on the pair in force there. Both are
//! of one answer of the node: `GET /common/tapos/head`, asked for as bytes
//! (the packed `psibase::SigningHead`). There is no other source here: where
//! the node gives no such answer nothing is signed, and no pair is assumed.
//!
//! Nothing here calls the host: each plugin asks for the bytes itself.

use psibase::SigningHead;

/// Where the head is asked for (`host:http`'s `get-bytes`).
pub const ENDPOINT: &str = "/common/tapos/head";

/// The head the node's answer gives, or why it gives none. The bytes go as
/// they came to the library's one reader of them
/// (`psibase::SigningHead::of_packed`): the whole body is the record, and
/// the record names the block it says it names; nothing is signed for what
/// it refuses. The reason comes back in the library's words, for each
/// plugin to put into its own sentence.
pub fn head_of(packed: &[u8]) -> Result<SigningHead, String> {
    SigningHead::of_packed(packed).map_err(|why| why.to_string())
}

/// What is said where the chain's limit for a transaction's proofs does not
/// cover the checks of `claims` signatures. Such a transaction is not made:
/// it is never signed with a budget of 0 in the place of the one it needs.
pub fn limit_does_not_cover(claims: usize) -> String {
    match claims {
        1 => "the chain's limit for proofs does not cover one signature".to_string(),
        claims => format!("the chain's limit for proofs does not cover {claims} signatures"),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A vector file of `doc/consensus/vectors`: written by a generator
    /// that packs by itself and imports no node's code.
    pub fn vectors() -> serde_json::Value {
        let path = format!(
            "{}/../../../../../doc/consensus/vectors/signed-transaction.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    /// The bytes a vector file writes as lower-case hex.
    pub fn unhex(value: &serde_json::Value) -> Vec<u8> {
        let text = value
            .as_str()
            .unwrap_or_else(|| panic!("not text: {value}"));
        (0..text.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
            .collect()
    }

    /// The one case of `group` with that name.
    pub fn case(file: &serde_json::Value, group: &str, name: &str) -> serde_json::Value {
        file[group]
            .as_array()
            .unwrap_or_else(|| panic!("no group {group}"))
            .iter()
            .find(|case| case["name"] == name)
            .unwrap_or_else(|| panic!("no case {name:?} in {group}"))
            .clone()
    }

    /// The packed head of the vectors that names the newest final block:
    /// head 390 at 1,800,000,000, index 3 for block 387, the default pair.
    pub fn packed_head() -> Vec<u8> {
        unhex(&case(&vectors(), "signingHead", "the newest final block is named")["packed"])
    }

    /// That head under a pair for which the smallest budget that covers ONE
    /// check of a signature is the pattern 0x2000, and two checks 0x4000:
    /// the budgets the vectors' transactions state for one claim and for
    /// two. (Under the limit `TOP * k` the pattern 0x2000 is `8192 * k` gas
    /// and the one below it `8191 * k`; the setup makes one check need all
    /// of the first.)
    pub fn head_of_the_vectors_budgets() -> SigningHead {
        let check = psibase::claim_gas::SIGNATURE_CHECK;
        let k = check / 8192 + 1;
        SigningHead {
            claimGasLimit: psibase::claim_gas::TOP * k,
            claimGasSetup: 8192 * k - check,
            ..head_of(&packed_head()).unwrap()
        }
    }

    /// THE FAULT, at the one seam of ours between the node's bytes and the
    /// library's reader: the bytes read here by another reader (one that
    /// takes a head which does not name its block), or the library's
    /// reason lost before a plugin puts it into its sentence. Which bytes
    /// the reader refuses is held by the library's own tests; this holds
    /// that the plugins read through it and hand its words on.
    #[test]
    fn the_plugins_read_the_head_through_the_library_and_keep_its_reason() {
        let packed = packed_head();
        let honest = SigningHead::of_packed(&packed).unwrap();
        let longer = [&packed[..], &[0][..]].concat();
        let another = psio::to_pssz(&SigningHead {
            refBlockIndex: 4,
            ..honest
        });
        assert_eq!(
            [&packed, &longer, &another].map(|body| head_of(body).map(|head| head.refBlockNum)),
            [
                Ok(387),
                Err("its 68 bytes are not the record".to_string()),
                Err("with head 390 its index 4 does not name block 387, or the id is not that block's"
                    .to_string()),
            ]
        );
    }

    /// THE FAULT: the words for one signature said of several, or the
    /// other way round.
    #[test]
    fn the_limits_words_count_the_signatures() {
        assert_eq!(
            [1, 2, 3].map(limit_does_not_cover),
            [
                "the chain's limit for proofs does not cover one signature",
                "the chain's limit for proofs does not cover 2 signatures",
                "the chain's limit for proofs does not cover 3 signatures",
            ]
        );
    }
}

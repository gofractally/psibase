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

/// The head the node's answer gives, or why it gives none: the bytes are
/// not the record, or the record does not name the block it says it names
/// (`SigningHead::names_its_block`; nothing is signed for such a head).
pub fn head_of(packed: &[u8]) -> Result<SigningHead, String> {
    let head = psio::from_pssz::<SigningHead>(packed)
        .map_err(|_| format!("its {} bytes are not the record", packed.len()))?;
    if !head.names_its_block() {
        return Err(format!(
            "with head {} its index {} does not name block {}, or the id is not that block's",
            head.headNum, head.refBlockIndex, head.refBlockNum
        ));
    }
    Ok(head)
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

    /// THE FAULT: the head read as something else than the packed record
    /// of the vectors (as JSON, by hand, its members in another order): the
    /// block signed for, or the pair, would not be the node's.
    #[test]
    fn the_head_is_the_packed_record_of_the_vectors() {
        let file = vectors();
        let cases = file["signingHead"].as_array().unwrap();
        let read: Vec<_> = cases
            .iter()
            .map(|case| {
                let head = head_of(&unhex(&case["packed"])).unwrap();
                (
                    head.headNum as u64,
                    head.headTime.ticks().to_string(),
                    head.refBlockIndex as u64,
                    head.refBlockNum as u64,
                    head.refBlockId.to_vec(),
                    head.isFinal,
                    head.claimGasLimit.to_string(),
                    head.claimGasSetup.to_string(),
                )
            })
            .collect();
        let written: Vec<_> = cases
            .iter()
            .map(|case| {
                let text = |name: &str| case[name].as_str().unwrap().to_string();
                (
                    case["headNum"].as_u64().unwrap(),
                    text("headTime"),
                    case["refBlockIndex"].as_u64().unwrap(),
                    case["refBlockNum"].as_u64().unwrap(),
                    unhex(&case["refBlockId"]),
                    case["isFinal"].as_bool().unwrap(),
                    text("claimGasLimit"),
                    text("claimGasSetup"),
                )
            })
            .collect();
        assert_eq!((read.len(), read), (2, written));
    }

    /// THE FAULT: an answer that is not the record (a part of its bytes,
    /// nothing) taken for a head, with what is missing made up.
    #[test]
    fn what_is_not_the_record_gives_no_head() {
        let packed = packed_head();
        let not_the_record = [&packed[..packed.len() - 1], &packed[..8], &[][..]];
        assert_eq!(
            not_the_record
                .map(|bytes| head_of(bytes).map_err(|why| why.contains("not the record"))),
            [Err(true), Err(true), Err(true)]
        );
    }

    /// THE FAULT: a head believed whose index does not name the block whose
    /// id it gives: the header would name one block and the signature be
    /// for another.
    #[test]
    fn a_head_that_does_not_name_its_block_gives_no_head() {
        let honest = head_of(&packed_head()).unwrap();
        let another_index = SigningHead { refBlockIndex: 4, ..honest };
        let another_id = SigningHead { refBlockId: [7; 32], ..honest };
        assert_eq!(
            [another_index, another_id]
                .map(|head| head_of(&psio::to_pssz(&head)).map_err(|why| why.contains("does not name block 387"))),
            [Err(true), Err(true)]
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

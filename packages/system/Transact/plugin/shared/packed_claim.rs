//! A CLAIM, as a plugin of Transact takes it and packs it
//! (gofractally/psibase#3275, `doc/consensus/claims-build.md`, section 3.4).
//!
//! A claim says what checks its proof by the id of that CODE: 8 bytes, the
//! first 8 of the code's hash. Not by an account. The plugins' record
//! (`host:types/types.claim`) carries those bytes as `checker`, and whoever
//! made the record has read them: an auth service's plugin from the
//! account's record or from the chain's list of checkers, the host for a
//! proof an app attaches. Here they are taken as they come and packed as
//! they are.
//!
//! NOTHING HERE MAKES AN ID. No name is turned into one, and no id is read
//! or shown as an account's name: 8 bytes that happen to spell a name are
//! still 8 bytes.
//!
//! Nothing here calls the host.

use crate::bindings::host::types::types::Claim;

/// What is said of a claim whose `checker` is not an id. Each plugin puts
/// it into its own sentence.
pub fn not_an_id(length: usize) -> String {
    format!("the claim's checker is not the 8 bytes of its code's id (its length is {length})")
}

/// The packed claim of `claim`, or why there is none.
///
/// A `checker` that is not exactly 8 bytes is refused: it is not cut, not
/// filled up and not read as text. The key's bytes (`raw-data`) are not
/// looked at.
pub fn of(claim: Claim) -> Result<psibase::Claim, String> {
    let id: psibase::CodeId = claim
        .checker
        .as_slice()
        .try_into()
        .map_err(|_| not_an_id(claim.checker.len()))?;
    Ok(psibase::Claim {
        // THE 8 BYTES ENTER THE PACKED CLAIM HERE, as they are. The
        // library's record still calls its first member `service` and
        // types it as an account's number: 64 bits, packed least
        // significant byte first. Read as such a number the id's bytes are
        // packed in the order they came in. It is NOT an account: nothing
        // may parse it from a name or print it as one.
        service: psibase::AccountNumber::new(u64::from_le_bytes(id)),
        rawData: claim.raw_data,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A vector file of `doc/consensus/vectors`: written by a generator
    /// that packs by itself and imports no node's code.
    fn vectors(file: &str) -> serde_json::Value {
        let path = format!(
            "{}/../../../../../doc/consensus/vectors/{file}",
            env!("CARGO_MANIFEST_DIR")
        );
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path}: {e}"))
    }

    /// The bytes a vector file writes as lower-case hex.
    fn unhex(value: &serde_json::Value) -> Vec<u8> {
        let text = value
            .as_str()
            .unwrap_or_else(|| panic!("not text: {value}"));
        (0..text.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap())
            .collect()
    }

    /// The one case of `group` with that name.
    fn case(file: &serde_json::Value, group: &str, name: &str) -> serde_json::Value {
        file[group]
            .as_array()
            .unwrap_or_else(|| panic!("no group {group}"))
            .iter()
            .find(|case| case["name"] == name)
            .unwrap_or_else(|| panic!("no case {name:?} in {group}"))
            .clone()
    }

    fn handed(checker: &[u8], raw_data: &[u8]) -> Claim {
        Claim {
            checker: checker.to_vec(),
            raw_data: raw_data.to_vec(),
        }
    }

    /// THE FAULT: a checker of another length made to fit (cut to its
    /// first 8 bytes, or filled up with zeros) and packed: a claim would
    /// leave that names code nobody handed in.
    #[test]
    fn a_checker_that_is_not_8_bytes_is_refused_and_no_claim_is_made() {
        assert_eq!(
            [0, 7, 9, 32].map(|length| of(handed(&vec![0xc5; length], &[1, 2, 3]))),
            [0, 7, 9, 32].map(|length| Err(format!(
                "the claim's checker is not the 8 bytes of its code's id (its length is {length})"
            )))
        );
    }

    /// THE FAULT: the 8 bytes packed in another order (read as a number
    /// most significant byte first), or changed on the way: the claim
    /// would name other code, and the node would refuse the transaction.
    ///
    /// Held to `signed-transaction.json`, the transaction "two actions,
    /// two claims": its claims are made here from the ids of
    /// `code-id.json` as that file writes them, and the whole transaction
    /// must be the vector's bytes.
    #[test]
    fn the_8_bytes_leave_as_the_claims_first_member_as_the_vectors_write_it() {
        let written = case(
            &vectors("signed-transaction.json"),
            "transactions",
            "two actions, two claims",
        );
        let bytes = unhex(&written["transaction"]);
        let theirs = psio::from_pssz::<psibase::Transaction>(&bytes).unwrap();
        let ids = vectors("code-id.json");
        // (The ids are the other file's; the key and the second claim's
        // data are the vector's own.)
        let claims = [
            "the empty module",
            "not a module at all (the id is of the bytes, whatever they are)",
        ]
        .iter()
        .zip(&theirs.claims)
        .map(|(code, their)| {
            of(handed(
                &unhex(&case(&ids, "ids", code)["codeId"]),
                &their.rawData,
            ))
            .unwrap()
        })
        .collect();
        let made = psibase::Transaction { claims, ..theirs };
        assert_eq!(psio::to_pssz(&made), bytes);
    }

    /// THE FAULT: the key's bytes touched on the way into the claim (cut,
    /// put in another order, written in another form): the proof would be
    /// checked against another key.
    #[test]
    fn a_claims_key_bytes_are_untouched() {
        let key: Vec<u8> = (0..=255).collect();
        assert_eq!(
            [&key[..], &[]].map(|key| of(handed(&[0xc5; 8], key)).map(|claim| claim.rawData)),
            [Ok(key.clone()), Ok(vec![])]
        );
    }

    /// THE FAULT: the checker's bytes read as text where they are text (as
    /// the member was before gofractally/psibase#3275: an account's name):
    /// 8 bytes that spell a name would then leave as that ACCOUNT's
    /// number, not as they were handed in.
    ///
    /// (A packed claim is 12 as a u32, the 8 bytes, 12 as a u32, and the
    /// data: `claim` in the vectors' generator.)
    #[test]
    fn eight_bytes_that_spell_a_name_are_an_id_and_not_that_account() {
        let spelled = b"auth-sig";
        assert_eq!(
            of(handed(spelled, &[])).map(|claim| psio::to_pssz(&claim)),
            Ok([&[12, 0, 0, 0][..], spelled, &[12, 0, 0, 0]].concat())
        );
    }
}

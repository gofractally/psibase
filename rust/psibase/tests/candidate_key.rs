//! The digest a candidate's key signs to show that the account holds it
//! (gofractally/psibase#2484): `psibase::candidate_key_digest` against the
//! vector the Producers service's test reads. The node and the service
//! must agree on the encoded account and verifier in the signed bytes.

use psibase::{candidate_key_digest, candidate_key_preimage, AccountNumber, Claim};

const VECTOR: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../packages/system/Producers/test/candidate-key.json"
));

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

#[test]
fn the_digest_of_a_candidates_key_is_as_the_vector_says() {
    assert_eq!(
        VECTOR,
        include_str!("../../../doc/consensus/vectors/candidate-key.json"),
        "refresh the Producers fixture alongside the consensus vector"
    );
    let vector: serde_json::Value = serde_json::from_str(VECTOR).unwrap();
    let text = |name: &str| vector[name].as_str().unwrap().to_string();
    let account: AccountNumber = text("account").parse().unwrap();
    let claim = Claim {
        verifier: unhex(
            vector["claim"]["verifier"]
                .as_str()
                .expect("the vector's claim names its code by `verifier`, 64 hex digits"),
        )
        .try_into()
        .expect("a claim's `verifier` is the 32 bytes of a hash"),
        rawData: unhex(vector["claim"]["rawData"].as_str().unwrap()).into(),
    };

    assert_eq!(psibase::CANDIDATE_KEY_TAG, text("tag"));
    assert_eq!(
        account.value.to_le_bytes().to_vec(),
        unhex(&text("accountBytes"))
    );
    assert_eq!(psio::to_pssz(&claim), unhex(&text("claimPacked")));
    assert_eq!(
        candidate_key_preimage(account, &claim),
        unhex(&text("preimage"))
    );
    assert_eq!(
        candidate_key_digest(account, &claim).to_vec(),
        unhex(&text("digest"))
    );
}

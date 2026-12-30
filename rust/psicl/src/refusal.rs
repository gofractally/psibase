//! THE REFUSAL OF A PUSHED TRANSACTION, and of any failed run of a
//! service's `serve`, is read by the library's one reader
//! (`psibase::refusal`: what the object is, where it comes from, what a
//! person is shown). This file has psicl's names for it, and holds the
//! reader to the reply type psicl reads a push's answer into
//! ([`crate::node::PushReply`]), in JSON and packed.

pub use psibase::refusal::{failed_words, Refusal};

#[cfg(test)]
pub(crate) fn answer(cause: &str, action: &str, bytes: &str, text: &str) -> String {
    let id = "ab".repeat(32);
    format!(
        r#"{{"cause":"{cause}","error":{{"trxId":"{id}"{action},"bytes":"{bytes}"}},"text":"{text}"}}"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "insufficient balance"
    const WORDS_HEX: &str = "696e73756666696369656e742062616c616e6365";
    const REAL_ABORT: &str = r#"{"cause":"service","error":{"trxId":"f85d91a855ce6dc30c085e5393be4b433bc79981188eb61c3e912fa9476bc439","actionIndex":1,"service":"accounts","method":"newaccount","bytes":"6163636f756e7420616c726561647920657869737473"},"text":"account already exists"}"#;
    /// A failed trial (status 200); of its trace, which the report cut, only the end is here.
    const REAL_TRIAL: &str = r#"{"level":"speculative","outcome":"trial_failed","id":"f85d91a855ce6dc30c085e5393be4b433bc79981188eb61c3e912fa9476bc439","head":{"number":38,"id":"00000026d571afdcd6216b2cc17dc35a1eb0ee6eb53b5e62237f26717553f863"},"block":null,"trace":{"actionTraces":[],"error":"account already exists","cause":0},"error":"account already exists","refusal":{"cause":"service","error":{"trxId":"f85d91a855ce6dc30c085e5393be4b433bc79981188eb61c3e912fa9476bc439","actionIndex":1,"service":"accounts","method":"newaccount","bytes":"6163636f756e7420616c726561647920657869737473"},"text":"account already exists"}}"#;
    const REAL_DUPLICATE: &str = r#"{"level":"speculative","outcome":"trial_failed","id":"a0a1a2a3a4a5a6a7a8a9aaabacadaeafb0b1b2b3b4b5b6b7b8b9babbbcbdbebf","head":null,"block":null,"trace":null,"error":"duplicate transaction","refusal":{"cause":"service","error":{"trxId":"a0a1a2a3a4a5a6a7a8a9aaabacadaeafb0b1b2b3b4b5b6b7b8b9babbbcbdbebf","actionIndex":null,"service":null,"method":null,"bytes":"6475706c6963617465207472616e73616374696f6e"},"text":"duplicate transaction"}}"#;
    /// The reply of REAL_DUPLICATE packed, as the C++ RTransact's maker gave it (321 bytes).
    const REAL_DUPLICATE_PACKED: &str = "20000000200000002b00000037000000770000007700000077000000770000008d00000073706563756c6174697665747269616c5f6661696c656461306131613261336134613561366137613861396161616261636164616561666230623162326233623462356236623762386239626162626263626462656266016475706c6963617465207472616e73616374696f6e0c0000000c0000001300000097000000736572766963651400000014000000540000005400000055000000560000006130613161326133613461356136613761386139616161626163616461656166623062316232623362346235623662376238623962616262626362646265626600003634373537303663363936333631373436353230373437323631366537333631363337343639366636656475706c6963617465207472616e73616374696f6e";

    // THE BODIES RTRANSACT REALLY GAVE on the Rust tester (the C++ RTransact
    // of facceabd4c; its builder's report 0135, section 2), verbatim: the
    // library's tests read the same ones.

    #[test]
    fn four_a_failed_trials_reply_holds_the_same_object_in_json_and_packed() {
        let id = "ab".repeat(32);
        let object = format!(
            r#"{{"cause":"service","error":{{"trxId":"{id}","actionIndex":1,"service":"tokens","method":"transfer","bytes":"{WORDS_HEX}"}},"text":"insufficient balance"}}"#
        );
        let json = format!(
            r#"{{"level":"none","outcome":"trial_failed","id":"{id}","error":"insufficient balance","refusal":{object}}}"#
        );
        let reply: crate::node::PushReply = serde_json::from_str(&json).unwrap();
        assert_eq!(reply.error.as_deref(), Some("insufficient balance"));
        // The same reader as the 500's body, and the same refusal.
        let read = Refusal::of(reply.refusal.clone().unwrap()).unwrap();
        assert_eq!(read, Refusal::read(&object).unwrap());
        // Packed (this client's `Accept`): the trailing optional member.
        let packed: crate::node::PushReply = psio::from_pssz(&psio::to_pssz(&reply)).unwrap();
        assert_eq!(Refusal::of(packed.refusal.unwrap()).unwrap(), read);
        // The trial passed: the member is absent (or null).
        for rest in ["", r#","refusal":null"#] {
            let passed: crate::node::PushReply = serde_json::from_str(&format!(
                r#"{{"level":"block","outcome":"ok","id":"{id}"{rest}}}"#
            ))
            .unwrap();
            assert!(passed.refusal.is_none());
        }
    }

    #[test]
    fn the_real_replies_of_a_failed_trial_are_read_in_json_and_packed() {
        let trial: crate::node::PushReply = serde_json::from_str(REAL_TRIAL).unwrap();
        assert_eq!(
            Refusal::of(trial.refusal.unwrap()).unwrap(),
            Refusal::read(REAL_ABORT).unwrap()
        );
        let duplicate: crate::node::PushReply = serde_json::from_str(REAL_DUPLICATE).unwrap();
        assert!(duplicate.head.is_none() && duplicate.trace.is_none());
        let read = Refusal::of(duplicate.refusal.unwrap()).unwrap();
        assert_eq!(
            (read.words().as_str(), read.step(), read.trx_id[0]),
            ("duplicate transaction", None, 0xa0)
        );
        // The same reply packed, byte for byte what RTransact's maker wrote.
        let bytes: Vec<u8> = (0..REAL_DUPLICATE_PACKED.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&REAL_DUPLICATE_PACKED[at..at + 2], 16).unwrap())
            .collect();
        assert_eq!(bytes.len(), 321);
        let packed: crate::node::PushReply = psio::from_pssz(&bytes).unwrap();
        assert_eq!(
            (
                packed.level.as_str(),
                packed.outcome.as_str(),
                packed.error.as_deref()
            ),
            ("speculative", "trial_failed", Some("duplicate transaction"))
        );
        assert_eq!(Refusal::of(packed.refusal.unwrap()).unwrap(), read);
    }
}

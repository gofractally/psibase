//! THE REFUSAL OF A PUSHED TRANSACTION (doc/consensus/host-api.md,
//! section 16; packages/system/Transact/PUSH-LEVELS.md, "The refusal
//! object"): one object, written by RTransact,
//!
//! ```text
//! { cause: "service" | "node",
//!   error: { trxId, actionIndex, service, method, bytes },
//!   text }
//! ```
//!
//! It is the whole body of a push answered with status 500, and the
//! member `refusal` of a `PushReply` (status 200) whose trial failed: ONE
//! reader for both ([`Refusal::read`] for the body, [`Refusal::of`] for
//! the member).
//!
//! `cause`: a service refused (its own abort) or the node did (time,
//! stack, memory, a trap...). `error` is Transact's statement of what it
//! ran: the transaction's id and the TOP-LEVEL action that failed (all
//! three members absent for a failure outside an action: authorization,
//! expiry, a duplicate). `bytes`: the top-level service's abort bytes as
//! they are; for the node's cause FOUR bytes, the node's cause code as a
//! u32, low byte first. `method` is the lower-case text of the method's
//! number ("newaccount"): shown as given.
//! `text`: for a service the bytes as UTF-8 (plain text is the bare
//! words: no service name before them, no index byte); for the node its
//! text, or the cause's name.
//!
//! A RUN OF `serve` THAT FAILED (Transact's own refusals inside the push
//! request: an expiry, an authorization, a sender that does not exist) is
//! answered by the node, which knows no transaction: status 500 and, as
//! section 16 has it, the same object with `trxId` the EMPTY string (here
//! no bytes; absent and null are read the same). The Rust node sends that
//! (psinode-http, `serve_refusal`); a node or tester that does not build
//! it answers the words as text, and a body that is not JSON is read as
//! that refusal (cause service, no id, no action, the words): this reader
//! is tolerant of both on purpose. [`Refusal::read`] is the one place both are
//! taken.
//!
//! The bytes are hex in that JSON and nowhere else: this reader decodes
//! them, and `finish-tx` hands the supervisor bytes.

use serde::Deserialize;

/// The `code` of the host's error when a push was answered with status
/// 500: its `message` is then the answer's body, as the node sent it
/// (Supervisor plugin/plugin-host.ts, `REFUSED_PUSH`).
pub const REFUSED_PUSH: u32 = 500;

/// How much of a body that is words is shown.
pub const WORDS_SHOWN: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    Service,
    Node,
}

/// Why a transaction was refused: the one typed error of a push.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub cause: Cause,
    /// 32 bytes; none when the node knew no transaction.
    pub trx_id: Vec<u8>,
    /// The top-level action that failed; `None` outside an action.
    pub action_index: Option<u32>,
    pub service: Option<String>,
    pub method: Option<String>,
    /// The service's own words.
    pub text: String,
    pub bytes: Vec<u8>,
}

/// The object as it is on the wire.
#[derive(Deserialize)]
pub struct Answer {
    cause: String,
    error: AnswerError,
    text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AnswerError {
    /// "" when the node knew no transaction; absent and null alike.
    #[serde(default)]
    trx_id: Option<String>,
    #[serde(default)]
    action_index: Option<u32>,
    #[serde(default)]
    service: Option<String>,
    #[serde(default)]
    method: Option<String>,
    bytes: String,
}

fn from_hex(hex: &str, what: &str) -> Result<Vec<u8>, String> {
    let digits = hex.as_bytes();
    if digits.len() % 2 != 0 {
        return Err(format!("the {what} is not hex"));
    }
    let digit = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    digits
        .chunks(2)
        .map(|pair| Some(digit(pair[0])? << 4 | digit(pair[1])?))
        .collect::<Option<Vec<u8>>>()
        .ok_or_else(|| format!("the {what} is not hex"))
}

impl Refusal {
    /// Reads the body of a refused push (status 500). A body that is not
    /// JSON is the node's words for a failed `serve` run (see above): a
    /// service's refusal with no id and no action, whose text is the
    /// words, trimmed, at most `WORDS_SHOWN` characters of them. An empty
    /// body, and JSON that is not the answer, are an error saying what is
    /// wrong.
    pub fn read(body: &str) -> Result<Refusal, String> {
        let words = body.trim();
        if words.is_empty() {
            return Err("the answer is empty".to_string());
        }
        if serde_json::from_str::<serde::de::IgnoredAny>(words).is_err() {
            return Ok(Refusal {
                cause: Cause::Service,
                trx_id: Vec::new(),
                action_index: None,
                service: None,
                method: None,
                text: words.chars().take(WORDS_SHOWN).collect(),
                bytes: words.as_bytes().to_vec(),
            });
        }
        Refusal::of(serde_json::from_str(words).map_err(|e| e.to_string())?)
    }

    /// The same reader, for the object already taken out of its JSON: the
    /// `refusal` member of a `PushReply`.
    pub fn of(answer: Answer) -> Result<Refusal, String> {
        let cause = match answer.cause.as_str() {
            "service" => Cause::Service,
            "node" => Cause::Node,
            other => return Err(format!("unknown cause `{other}`")),
        };
        Ok(Refusal {
            cause,
            trx_id: from_hex(
                answer.error.trx_id.as_deref().unwrap_or(""),
                "transaction id",
            )?,
            action_index: answer.error.action_index,
            service: answer.error.service,
            method: answer.error.method,
            text: answer.text,
            bytes: from_hex(&answer.error.bytes, "bytes")?,
        })
    }

    /// What is said in the error's `message`. A service's refusal: its own
    /// words as they are. The node's: the text the node gave (the
    /// supervisor, which has the table of the node's causes, puts the
    /// sentence of the code in its place: common-lib refusal.ts).
    pub fn words(&self) -> String {
        if !self.text.is_empty() {
            return self.text.clone();
        }
        match (self.cause, &self.service, &self.method) {
            (Cause::Node, _, _) => "The node could not run the transaction.".to_string(),
            // A typed error that is not text: the service's schema says more.
            (Cause::Service, Some(service), Some(method)) => format!("{service} refused {method}."),
            (Cause::Service, _, _) => "The transaction was refused.".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "abababababababababababababababababababababababababababababababab";
    /// "insufficient balance"
    const WORDS_HEX: &str = "696e73756666696369656e742062616c616e6365";

    fn answer(cause: &str, action: &str, bytes: &str, text: &str) -> String {
        format!(
            r#"{{"cause":"{cause}","error":{{"trxId":"{ID}"{action},"bytes":"{bytes}"}},"text":"{text}"}}"#
        )
    }

    #[test]
    fn a_services_refusal_is_its_words_its_action_and_its_bytes() {
        let body = answer(
            "service",
            r#","actionIndex":1,"service":"tokens","method":"transfer""#,
            WORDS_HEX,
            "insufficient balance",
        );
        let refusal = Refusal::read(&body).unwrap();
        assert_eq!(refusal.cause, Cause::Service);
        assert_eq!(refusal.trx_id, vec![0xab; 32]);
        assert_eq!(
            (
                refusal.action_index,
                refusal.service.as_deref(),
                refusal.method.as_deref()
            ),
            (Some(1), Some("tokens"), Some("transfer"))
        );
        // Plain text is the bare words: no index byte before them.
        assert_eq!(refusal.bytes, b"insufficient balance");
        // The words are the service's, with no service name before them.
        assert_eq!(refusal.words(), "insufficient balance");
    }

    #[test]
    fn a_failure_outside_an_action_names_none() {
        for action in ["", r#","actionIndex":null,"service":null,"method":null"#] {
            let refusal =
                Refusal::read(&answer("service", action, "", "transaction has expired")).unwrap();
            assert_eq!(
                (refusal.action_index, refusal.service, refusal.method),
                (None, None, None)
            );
            assert_eq!(refusal.text, "transaction has expired");
        }
    }

    #[test]
    fn the_nodes_cause_carries_its_code() {
        let refusal = Refusal::read(&answer(
            "node",
            r#","actionIndex":0,"service":"trade","method":"take""#,
            "01000000",
            "timeout",
        ))
        .unwrap();
        assert_eq!(refusal.cause, Cause::Node);
        // The node's cause code: a u32, low byte first.
        assert_eq!(refusal.bytes, vec![1, 0, 0, 0]);
        assert_eq!(refusal.words(), "timeout");
    }

    #[test]
    fn a_failed_trials_reply_carries_the_same_object() {
        // Status 200, a PushReply, and its member `refusal`.
        let reply = format!(
            r#"{{"level":"none","outcome":"trial_failed","id":"{ID}","error":"insufficient balance","refusal":{}}}"#,
            answer(
                "service",
                r#","actionIndex":1,"service":"tokens","method":"transfer""#,
                WORDS_HEX,
                "insufficient balance"
            )
        );
        let reply: crate::helpers::PushReply = serde_json::from_str(&reply).unwrap();
        let refusal = Refusal::of(reply.refusal.unwrap()).unwrap();
        assert_eq!(
            (
                refusal.action_index,
                refusal.service.as_deref(),
                refusal.text.as_str()
            ),
            (Some(1), Some("tokens"), "insufficient balance")
        );
        // A reply without the member (the trial passed), or with it null.
        for rest in ["", r#","refusal":null"#] {
            let reply: crate::helpers::PushReply = serde_json::from_str(&format!(
                r#"{{"level":"block","outcome":"ok","id":"{ID}"{rest}}}"#
            ))
            .unwrap();
            assert!(reply.refusal.is_none());
        }
    }

    #[test]
    fn a_typed_error_without_text_says_who_refused_what() {
        let refusal = Refusal::read(&answer(
            "service",
            r#","actionIndex":0,"service":"tokens","method":"credit""#,
            "0203",
            "",
        ))
        .unwrap();
        assert_eq!(refusal.words(), "tokens refused credit.");
    }

    #[test]
    fn what_is_not_the_answer_is_not_read() {
        for body in [
            "",
            " \n",
            "null",
            "{}",
            r#"{"cause":"service","text":"x"}"#,
            &answer("other", "", "", "x"),
            &answer("service", "", "0g", "x"),
            &answer("service", "", "abc", "x"),
        ] {
            assert!(Refusal::read(body).is_err(), "{body}");
        }
    }

    // A FAILED `serve` RUN (section 16): today the words as text; as the
    // node is to send it, the object with `trxId` the empty string.
    #[test]
    fn a_body_that_is_not_json_is_a_services_refusal_in_its_words() {
        let refusal = Refusal::read("  transaction has expired\n").unwrap();
        assert_eq!(
            (
                refusal.cause,
                refusal.words().as_str(),
                refusal.trx_id.len(),
                refusal.action_index
            ),
            (Cause::Service, "transaction has expired", 0, None)
        );
        assert_eq!(
            (
                refusal.service.clone(),
                refusal.method.clone(),
                refusal.bytes.as_slice()
            ),
            (None, None, &b"transaction has expired"[..])
        );
        // As the node gives them, whatever stands before them.
        let prefixed = "service 'transact' aborted with message: sender does not exist";
        assert_eq!(Refusal::read(prefixed).unwrap().words(), prefixed);
        // At most 500 characters are shown; the bytes are whole.
        let long = Refusal::read(&"x".repeat(700)).unwrap();
        assert_eq!((long.text.len(), long.bytes.len()), (500, 700));
    }

    #[test]
    fn an_empty_id_absent_or_null_alike_is_no_transaction() {
        for id in [r#""trxId":"","#, r#""trxId":null,"#, ""] {
            let body = format!(
                r#"{{"cause":"service","error":{{{id}"actionIndex":null,"service":null,"method":null,"bytes":"6e6f"}},"text":"no"}}"#
            );
            let refusal = Refusal::read(&body).unwrap();
            assert_eq!(
                (
                    refusal.trx_id.len(),
                    refusal.words().as_str(),
                    refusal.bytes.as_slice()
                ),
                (0, "no", &b"no"[..])
            );
        }
    }

    // THE BODIES RTRANSACT REALLY GAVE on the Rust tester (the C++ RTransact
    // of facceabd4c; its builder's report 0135, section 2), verbatim. The
    // same fixtures are in common-lib's refusal.test.mjs.
    const REAL_ABORT: &str = r#"{"cause":"service","error":{"trxId":"f85d91a855ce6dc30c085e5393be4b433bc79981188eb61c3e912fa9476bc439","actionIndex":1,"service":"accounts","method":"newaccount","bytes":"6163636f756e7420616c726561647920657869737473"},"text":"account already exists"}"#;
    const REAL_NODE: &str = r#"{"cause":"node","error":{"trxId":"a53465ce787260e30eb5dddb7d6fd3a885abcb3167dc11a95d9c4e8879f54c1c","actionIndex":1,"service":"alice","method":"nop","bytes":"0a000000"},"text":"unknown service account: alice"}"#;
    const REAL_SEQUENCE: &str = r#"{"cause":"service","error":{"trxId":"cff91f2a6cddd6aeb1026305e5bf00cc44ca150edf593b1e83f504f96e59a22a","actionIndex":null,"service":null,"method":null,"bytes":"7472616e73616374696f6e2073657175656e6365203439206973206e6f742061626f766520746865206c617374206f6620616c6963652c2035393a2074686973206f722061206c61746572207472616e73616374696f6e206f6620746865206163636f756e7420776173206170706c696564"},"text":"transaction sequence 49 is not above the last of alice, 59: this or a later transaction of the account was applied"}"#;
    const REAL_PROOFS: &str = r#"{"cause":"service","error":{"trxId":"def61367323d408456c7e7cb34b9e3f3ee83fd8c344317d86f837e5ed6763391","actionIndex":null,"service":null,"method":null,"bytes":"70726f6f667320616e6420636c61696d73206d75737420686176652073616d652073697a65"},"text":"proofs and claims must have same size"}"#;
    /// A failed trial (status 200); of its trace, which the report cut, only the end is here.
    const REAL_TRIAL: &str = r#"{"level":"speculative","outcome":"trial_failed","id":"f85d91a855ce6dc30c085e5393be4b433bc79981188eb61c3e912fa9476bc439","head":{"number":38,"id":"00000026d571afdcd6216b2cc17dc35a1eb0ee6eb53b5e62237f26717553f863"},"block":null,"trace":{"actionTraces":[],"error":"account already exists","cause":0},"error":"account already exists","refusal":{"cause":"service","error":{"trxId":"f85d91a855ce6dc30c085e5393be4b433bc79981188eb61c3e912fa9476bc439","actionIndex":1,"service":"accounts","method":"newaccount","bytes":"6163636f756e7420616c726561647920657869737473"},"text":"account already exists"}}"#;
    const REAL_DUPLICATE: &str = r#"{"level":"speculative","outcome":"trial_failed","id":"a0a1a2a3a4a5a6a7a8a9aaabacadaeafb0b1b2b3b4b5b6b7b8b9babbbcbdbebf","head":null,"block":null,"trace":null,"error":"duplicate transaction","refusal":{"cause":"service","error":{"trxId":"a0a1a2a3a4a5a6a7a8a9aaabacadaeafb0b1b2b3b4b5b6b7b8b9babbbcbdbebf","actionIndex":null,"service":null,"method":null,"bytes":"6475706c6963617465207472616e73616374696f6e"},"text":"duplicate transaction"}}"#;

    #[test]
    fn the_real_bodies_of_a_status_500_are_read() {
        let abort = Refusal::read(REAL_ABORT).unwrap();
        assert_eq!(
            (
                abort.cause,
                abort.action_index,
                abort.service.as_deref(),
                abort.method.as_deref()
            ),
            (
                Cause::Service,
                Some(1),
                Some("accounts"),
                Some("newaccount")
            )
        );
        assert_eq!(
            (
                abort.words().as_str(),
                abort.bytes.as_slice(),
                abort.trx_id.len()
            ),
            ("account already exists", &b"account already exists"[..], 32)
        );
        // The node's code: a u32, low byte first. Its text is what this
        // plugin says; the supervisor puts the sentence of the code there.
        let node = Refusal::read(REAL_NODE).unwrap();
        assert_eq!(
            (node.cause, node.bytes.as_slice(), node.words().as_str()),
            (
                Cause::Node,
                &[10u8, 0, 0, 0][..],
                "unknown service account: alice"
            )
        );
        // RTransact's own: the members of the action are null.
        let sequence = Refusal::read(REAL_SEQUENCE).unwrap();
        assert_eq!(
            (
                sequence.action_index,
                sequence.service.clone(),
                sequence.method.clone()
            ),
            (None, None, None)
        );
        assert!(
            crate::replay::is_sequence_refusal(&sequence.text),
            "{}",
            sequence.text
        );
        assert_eq!(sequence.bytes, sequence.text.as_bytes());
        assert_eq!(
            Refusal::read(REAL_PROOFS).unwrap().words(),
            "proofs and claims must have same size"
        );
    }

    #[test]
    fn the_real_replies_of_a_failed_trial_are_read() {
        let trial: crate::helpers::PushReply = serde_json::from_str(REAL_TRIAL).unwrap();
        assert_eq!(
            Refusal::of(trial.refusal.unwrap()).unwrap(),
            Refusal::read(REAL_ABORT).unwrap()
        );
        let duplicate: crate::helpers::PushReply = serde_json::from_str(REAL_DUPLICATE).unwrap();
        assert!(duplicate.trace.is_none());
        let refusal = Refusal::of(duplicate.refusal.unwrap()).unwrap();
        assert_eq!(
            (
                refusal.words().as_str(),
                refusal.action_index,
                refusal.trx_id[0]
            ),
            ("duplicate transaction", None, 0xa0)
        );
    }
}

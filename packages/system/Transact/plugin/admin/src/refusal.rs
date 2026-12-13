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
//! they are; for the node's cause, ONE byte, the node's cause code.
//! `text`: for a service the bytes as UTF-8 (plain text is the bare
//! words: no service name before them, no index byte); for the node its
//! text, or the cause's name.
//!
//! The bytes are hex in that JSON and nowhere else: this reader decodes
//! them, and `finish-tx` hands the supervisor bytes.

use serde::Deserialize;

/// The `code` of the host's error when a push was answered with status
/// 500: its `message` is then the answer's body, as the node sent it
/// (Supervisor plugin/plugin-host.ts, `REFUSED_PUSH`).
pub const REFUSED_PUSH: u32 = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    Service,
    Node,
}

/// Why a transaction was refused: the one typed error of a push.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub cause: Cause,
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
    trx_id: String,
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
    /// Reads the body of a refused push. There is no other form of it:
    /// what is not this answer is an error saying what is wrong.
    pub fn read(body: &str) -> Result<Refusal, String> {
        Refusal::of(serde_json::from_str(body).map_err(|e| e.to_string())?)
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
            trx_id: from_hex(&answer.error.trx_id, "transaction id")?,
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
    /// sentence of the code in its place: common-lib push-refusal.ts).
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
        format!(r#"{{"cause":"{cause}","error":{{"trxId":"{ID}"{action},"bytes":"{bytes}"}},"text":"{text}"}}"#)
    }

    #[test]
    fn a_services_refusal_is_its_words_its_action_and_its_bytes() {
        let body = answer("service", r#","actionIndex":1,"service":"tokens","method":"transfer""#, WORDS_HEX, "insufficient balance");
        let refusal = Refusal::read(&body).unwrap();
        assert_eq!(refusal.cause, Cause::Service);
        assert_eq!(refusal.trx_id, vec![0xab; 32]);
        assert_eq!((refusal.action_index, refusal.service.as_deref(), refusal.method.as_deref()), (Some(1), Some("tokens"), Some("transfer")));
        // Plain text is the bare words: no index byte before them.
        assert_eq!(refusal.bytes, b"insufficient balance");
        // The words are the service's, with no service name before them.
        assert_eq!(refusal.words(), "insufficient balance");
    }

    #[test]
    fn a_failure_outside_an_action_names_none() {
        for action in ["", r#","actionIndex":null,"service":null,"method":null"#] {
            let refusal = Refusal::read(&answer("service", action, "", "transaction has expired")).unwrap();
            assert_eq!((refusal.action_index, refusal.service, refusal.method), (None, None, None));
            assert_eq!(refusal.text, "transaction has expired");
        }
    }

    #[test]
    fn the_nodes_cause_carries_its_code() {
        let refusal = Refusal::read(&answer("node", r#","actionIndex":0,"service":"trade","method":"take""#, "01", "timeout")).unwrap();
        assert_eq!(refusal.cause, Cause::Node);
        // One byte: the node's cause code.
        assert_eq!(refusal.bytes, vec![1]);
        assert_eq!(refusal.words(), "timeout");
    }

    #[test]
    fn a_failed_trials_reply_carries_the_same_object() {
        // Status 200, a PushReply, and its member `refusal`.
        let reply = format!(
            r#"{{"level":"none","outcome":"trial_failed","id":"{ID}","error":"insufficient balance","refusal":{}}}"#,
            answer("service", r#","actionIndex":1,"service":"tokens","method":"transfer""#, WORDS_HEX, "insufficient balance")
        );
        let reply: crate::helpers::PushReply = serde_json::from_str(&reply).unwrap();
        let refusal = Refusal::of(reply.refusal.unwrap()).unwrap();
        assert_eq!((refusal.action_index, refusal.service.as_deref(), refusal.text.as_str()), (Some(1), Some("tokens"), "insufficient balance"));
        // A reply without the member (the trial passed), or with it null.
        for rest in ["", r#","refusal":null"#] {
            let reply: crate::helpers::PushReply = serde_json::from_str(&format!(r#"{{"level":"block","outcome":"ok","id":"{ID}"{rest}}}"#)).unwrap();
            assert!(reply.refusal.is_none());
        }
    }

    #[test]
    fn a_typed_error_without_text_says_who_refused_what() {
        let refusal = Refusal::read(&answer("service", r#","actionIndex":0,"service":"tokens","method":"credit""#, "0203", "")).unwrap();
        assert_eq!(refusal.words(), "tokens refused credit.");
    }

    #[test]
    fn what_is_not_the_answer_is_not_read() {
        for body in [
            "service 'tokens' aborted with message: insufficient balance",
            "{}",
            r#"{"cause":"service","text":"x"}"#,
            &answer("other", "", "", "x"),
            &answer("service", "", "0g", "x"),
            &answer("service", "", "abc", "x"),
        ] {
            assert!(Refusal::read(body).is_err(), "{body}");
        }
    }
}

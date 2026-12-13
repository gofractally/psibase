//! THE NODE'S ANSWER TO A PUSH IT REFUSED (doc/consensus/host-api.md,
//! section 4): status 500 and the JSON
//!
//! ```text
//! { cause: "service" | "node",
//!   error: { trxId, actionIndex, service, method, bytes },
//!   text }
//! ```
//!
//! `cause`: a service refused (its own abort) or the node did (time,
//! stack, memory, a trap...). `error` is Transact's statement of what it
//! ran: the transaction's id and the TOP-LEVEL action that failed (none
//! for a failure outside an action: authorization, expiry, a duplicate).
//! `bytes`: the failing action's abort bytes, typed by its service's
//! schema; for the node's cause, the node's fixed code (a u32, low byte
//! first). `text`: the service's plain words, with no service name before
//! them.
//!
//! The bytes are hex in that JSON and nowhere else: [`Refusal::read`]
//! decodes them, and `finish-tx` hands the supervisor bytes.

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

#[derive(Deserialize)]
struct Answer {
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
        let answer: Answer = serde_json::from_str(body).map_err(|e| e.to_string())?;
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

    fn answer(cause: &str, action: &str, bytes: &str, text: &str) -> String {
        format!(r#"{{"cause":"{cause}","error":{{"trxId":"{ID}"{action},"bytes":"{bytes}"}},"text":"{text}"}}"#)
    }

    #[test]
    fn a_services_refusal_is_its_words_its_action_and_its_bytes() {
        let body = answer("service", r#","actionIndex":1,"service":"tokens","method":"credit""#, "00696e73", "insufficient balance");
        let refusal = Refusal::read(&body).unwrap();
        assert_eq!(refusal.cause, Cause::Service);
        assert_eq!(refusal.trx_id, vec![0xab; 32]);
        assert_eq!((refusal.action_index, refusal.service.as_deref(), refusal.method.as_deref()), (Some(1), Some("tokens"), Some("credit")));
        assert_eq!(refusal.bytes, vec![0x00, 0x69, 0x6e, 0x73]);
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
        let refusal = Refusal::read(&answer("node", r#","actionIndex":0,"service":"tokens","method":"credit""#, "01000000", "timeout")).unwrap();
        assert_eq!(refusal.cause, Cause::Node);
        assert_eq!(refusal.bytes, vec![1, 0, 0, 0]);
        assert_eq!(refusal.words(), "timeout");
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

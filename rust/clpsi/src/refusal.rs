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
//! them. The bytes are hex in that JSON and nowhere else.
//!
//! The twins: common-lib `push-refusal.ts` (the browser's hosts and
//! pages), the legacy `transact` plugin's `refusal.rs`.

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    Service,
    Node,
}

/// Why a transaction was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushRefusal {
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

/// The node's fixed causes (doc/consensus/host-api.json, `causes`), each
/// in a sentence for a person. The same sentences as common-lib's
/// `NODE_CAUSES`.
pub const NODE_CAUSES: [(u32, &str, &str); 12] = [
    (1, "timeout", "The transaction took too long to run."),
    (2, "stack", "The transaction's calls went too deep."),
    (3, "trap", "A service the transaction ran stopped on a fault of its own code."),
    (4, "memory", "A service the transaction ran needed more memory than a service is given."),
    (5, "storage", "The network has no room to store what the transaction writes."),
    (6, "gas", "An index service ran out of gas."),
    (7, "refused", "A service the transaction ran did something it is not allowed to do there."),
    (8, "argument", "A service the transaction ran asked the node for something with an argument the node refuses."),
    (9, "alloc", "A service the transaction ran could not take the bytes it was given."),
    (10, "code", "The transaction calls a service that has no code, or an entry its code does not have."),
    (11, "limit", "The transaction went over a limit of the network."),
    (12, "node", "This node failed while it ran the transaction. Another node may apply it: try again."),
];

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

impl PushRefusal {
    /// Reads the body of a refused push. There is no other form of it:
    /// what is not this answer is an error saying what is wrong.
    pub fn read(body: &str) -> Result<PushRefusal, String> {
        let answer: Answer = serde_json::from_str(body).map_err(|e| e.to_string())?;
        let cause = match answer.cause.as_str() {
            "service" => Cause::Service,
            "node" => Cause::Node,
            other => return Err(format!("unknown cause `{other}`")),
        };
        Ok(PushRefusal {
            cause,
            trx_id: from_hex(&answer.error.trx_id, "transaction id")?,
            action_index: answer.error.action_index,
            service: answer.error.service,
            method: answer.error.method,
            text: answer.text,
            bytes: from_hex(&answer.error.bytes, "bytes")?,
        })
    }

    /// The node's code, for a refusal whose cause is the node.
    pub fn node_cause(&self) -> Option<u32> {
        match (self.cause, <[u8; 4]>::try_from(self.bytes.as_slice())) {
            (Cause::Node, Ok(code)) => Some(u32::from_le_bytes(code)),
            _ => None,
        }
    }

    /// What a person is shown. A service's refusal: its own words, as they
    /// are. The node's: the sentence of its code; for a code not known
    /// here, the text the node gave.
    pub fn words(&self) -> String {
        if let Some(code) = self.node_cause() {
            if let Some((_, _, words)) = NODE_CAUSES.iter().find(|(known, _, _)| *known == code) {
                return words.to_string();
            }
        }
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

    /// Which step failed, for whoever wants to say: `action 2 (tokens::credit)`.
    pub fn step(&self) -> Option<String> {
        let index = self.action_index?;
        Some(match (&self.service, &self.method) {
            (Some(service), Some(method)) => format!("action {} ({service}::{method})", index + 1),
            _ => format!("action {}", index + 1),
        })
    }
}

#[cfg(test)]
pub(crate) fn answer(cause: &str, action: &str, bytes: &str, text: &str) -> String {
    let id = "ab".repeat(32);
    format!(r#"{{"cause":"{cause}","error":{{"trxId":"{id}"{action},"bytes":"{bytes}"}},"text":"{text}"}}"#)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CREDIT: &str = r#","actionIndex":1,"service":"tokens","method":"credit""#;

    #[test]
    fn a_services_refusal_is_its_words_its_action_and_its_bytes() {
        let refusal = PushRefusal::read(&answer("service", CREDIT, "00696e73", "insufficient balance")).unwrap();
        assert_eq!(refusal.cause, Cause::Service);
        assert_eq!(refusal.trx_id, vec![0xab; 32]);
        assert_eq!(refusal.bytes, vec![0x00, 0x69, 0x6e, 0x73]);
        assert_eq!(refusal.step().as_deref(), Some("action 2 (tokens::credit)"));
        // The service's words, with no service name before them.
        assert_eq!(refusal.words(), "insufficient balance");
        assert_eq!(refusal.node_cause(), None);
    }

    #[test]
    fn a_failure_outside_an_action_names_none() {
        for action in ["", r#","actionIndex":null,"service":null,"method":null"#] {
            let refusal = PushRefusal::read(&answer("service", action, "", "transaction has expired")).unwrap();
            assert_eq!(refusal.step(), None);
            assert_eq!(refusal.words(), "transaction has expired");
        }
    }

    #[test]
    fn the_nodes_cause_is_the_sentence_of_its_code() {
        let timeout = PushRefusal::read(&answer("node", CREDIT, "01000000", "timeout")).unwrap();
        assert_eq!(timeout.node_cause(), Some(1));
        assert_eq!(timeout.words(), "The transaction took too long to run.");
        // A code this build does not know: the node's text.
        let new = PushRefusal::read(&answer("node", CREDIT, "e7030000", "something new")).unwrap();
        assert_eq!(new.node_cause(), Some(999));
        assert_eq!(new.words(), "something new");
        // Every code of the table, in order.
        assert!(NODE_CAUSES.iter().enumerate().all(|(at, (code, _, words))| *code == at as u32 + 1 && !words.is_empty()));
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
            assert!(PushRefusal::read(body).is_err(), "{body}");
        }
    }
}

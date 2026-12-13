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
//! It is the whole body of a push answered with status 500 (JSON), and
//! the trailing optional member `refusal` of a `PushReply` (status 200,
//! JSON or packed) whose trial failed. ONE reader for both:
//! [`PushRefusal::read`] for the body, [`PushRefusal::of`] for the member.
//!
//! `cause`: a service refused (its own abort) or the node did (time,
//! stack, memory, a trap...). `error` is Transact's statement of what it
//! ran: the transaction's id and the TOP-LEVEL action that failed (all
//! three members absent for a failure outside an action: authorization,
//! expiry, a duplicate). `bytes`: the top-level service's abort bytes as
//! they are; for the node's cause ONE byte, the node's cause code.
//! `text`: for a service the bytes as UTF-8 (plain text is the bare
//! words: no service name before them, no index byte); for the node its
//! text, or the cause's name. The bytes are hex in this object and
//! nowhere else.
//!
//! THE PACKED FORM IS NOT STATED by section 16 ("the same object"). Read
//! here as the object member for member, in the JSON's order, every text
//! a string and both hex members hex strings: [`Wire`]. If RTransact
//! packs it otherwise (bytes as bytes, names as numbers), `Wire` is the
//! one place to change.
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

/// The object as it is on the wire, in JSON and packed.
#[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, Deserialize)]
pub struct Wire {
    pub cause: String,
    pub error: WireError,
    pub text: String,
}

#[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WireError {
    /// 64 hex digits.
    pub trx_id: String,
    #[serde(default)]
    pub action_index: Option<u32>,
    #[serde(default)]
    pub service: Option<String>,
    #[serde(default)]
    pub method: Option<String>,
    /// Hex.
    pub bytes: String,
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
        PushRefusal::of(serde_json::from_str(body).map_err(|e| e.to_string())?)
    }

    /// The same reader, for the object already taken off the wire: the
    /// `refusal` member of a `PushReply`.
    pub fn of(answer: Wire) -> Result<PushRefusal, String> {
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

    /// The node's code, for a refusal whose cause is the node: its ONE
    /// byte (section 16). (Up to four are read, low byte first: the
    /// table, host-api.json, calls the code a u32.)
    pub fn node_cause(&self) -> Option<u32> {
        match (self.cause, self.bytes.len()) {
            (Cause::Node, 1..=4) => Some(self.bytes.iter().rev().fold(0, |code, byte| code << 8 | *byte as u32)),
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
    /// "insufficient balance"
    const WORDS_HEX: &str = "696e73756666696369656e742062616c616e6365";

    // THE FOUR ANSWERS of doc/consensus/host-api.md, section 16, as
    // RTransact is to send them.

    #[test]
    fn one_a_services_abort_in_the_second_action() {
        let id = "ab".repeat(32);
        let body = format!(r#"{{"cause":"service","error":{{"trxId":"{id}","actionIndex":1,"service":"tokens","method":"transfer","bytes":"{WORDS_HEX}"}},"text":"insufficient balance"}}"#);
        let refusal = PushRefusal::read(&body).unwrap();
        assert_eq!((refusal.cause, refusal.action_index, refusal.service.as_deref(), refusal.method.as_deref()), (Cause::Service, Some(1), Some("tokens"), Some("transfer")));
        // Plain text is the bare words: no index byte, no service name.
        assert_eq!(refusal.bytes, b"insufficient balance");
        assert_eq!(refusal.words(), "insufficient balance");
        assert_eq!(refusal.step().as_deref(), Some("action 2 (tokens::transfer)"));
    }

    #[test]
    fn two_a_node_cause_is_one_byte_and_may_name_no_action() {
        let id = "ab".repeat(32);
        let body = format!(r#"{{"cause":"node","error":{{"trxId":"{id}","actionIndex":0,"service":"trade","method":"take","bytes":"01"}},"text":"timeout"}}"#);
        let refusal = PushRefusal::read(&body).unwrap();
        assert_eq!((refusal.cause, refusal.node_cause(), refusal.bytes.as_slice()), (Cause::Node, Some(1), &[1u8][..]));
        assert_eq!(refusal.words(), "The transaction took too long to run.");
        assert_eq!(refusal.step().as_deref(), Some("action 1 (trade::take)"));
        // Outside an action: the three members are absent.
        let outside = PushRefusal::read(&format!(r#"{{"cause":"node","error":{{"trxId":"{id}","bytes":"0c"}},"text":"node"}}"#)).unwrap();
        assert_eq!((outside.node_cause(), outside.step()), (Some(12), None));
    }

    #[test]
    fn three_rtransacts_own_refusal_has_the_id_and_the_bytes_only() {
        let id = "ab".repeat(32);
        // "duplicate transaction"
        let body = format!(r#"{{"cause":"service","error":{{"trxId":"{id}","bytes":"6475706c6963617465207472616e73616374696f6e"}},"text":"duplicate transaction"}}"#);
        let refusal = PushRefusal::read(&body).unwrap();
        assert_eq!((refusal.cause, refusal.action_index, refusal.service.clone(), refusal.method.clone()), (Cause::Service, None, None, None));
        assert_eq!(refusal.bytes, b"duplicate transaction");
        assert_eq!((refusal.words().as_str(), refusal.step()), ("duplicate transaction", None));
    }

    #[test]
    fn four_a_failed_trials_reply_holds_the_same_object_in_json_and_packed() {
        let id = "ab".repeat(32);
        let object = format!(r#"{{"cause":"service","error":{{"trxId":"{id}","actionIndex":1,"service":"tokens","method":"transfer","bytes":"{WORDS_HEX}"}},"text":"insufficient balance"}}"#);
        let json = format!(r#"{{"level":"none","outcome":"trial_failed","id":"{id}","error":"insufficient balance","refusal":{object}}}"#);
        let reply: crate::node::PushReply = serde_json::from_str(&json).unwrap();
        assert_eq!(reply.error.as_deref(), Some("insufficient balance"));
        // The same reader as the 500's body, and the same refusal.
        let read = PushRefusal::of(reply.refusal.clone().unwrap()).unwrap();
        assert_eq!(read, PushRefusal::read(&object).unwrap());
        // Packed (this client's `Accept`): the trailing optional member.
        let packed: crate::node::PushReply = psio::from_pssz(&psio::to_pssz(&reply)).unwrap();
        assert_eq!(PushRefusal::of(packed.refusal.unwrap()).unwrap(), read);
        // The trial passed: the member is absent (or null).
        for rest in ["", r#","refusal":null"#] {
            let passed: crate::node::PushReply = serde_json::from_str(&format!(r#"{{"level":"block","outcome":"ok","id":"{id}"{rest}}}"#)).unwrap();
            assert!(passed.refusal.is_none());
        }
    }

    #[test]
    fn a_services_refusal_is_its_words_its_action_and_its_bytes() {
        let refusal = PushRefusal::read(&answer("service", CREDIT, WORDS_HEX, "insufficient balance")).unwrap();
        assert_eq!(refusal.cause, Cause::Service);
        assert_eq!(refusal.trx_id, vec![0xab; 32]);
        assert_eq!(refusal.bytes, b"insufficient balance");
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
        let timeout = PushRefusal::read(&answer("node", CREDIT, "01", "timeout")).unwrap();
        assert_eq!(timeout.node_cause(), Some(1));
        assert_eq!(timeout.words(), "The transaction took too long to run.");
        // A code this build does not know: the node's text.
        let new = PushRefusal::read(&answer("node", CREDIT, "e7", "something new")).unwrap();
        assert_eq!(new.node_cause(), Some(231));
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

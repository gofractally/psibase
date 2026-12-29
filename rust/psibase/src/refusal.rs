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
//! JSON or packed) whose trial failed. ONE reader for both, and for every
//! client in Rust (psicl, the `transact` plugin of the Supervisor's old
//! path): [`Refusal::read`] for the body, [`Refusal::of`] for the member,
//! [`Refusal::of_value`] for the member still as JSON.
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
//! text, or the cause's name. The bytes are hex in this object and
//! nowhere else.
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
//! EVERY QUERY IS SUCH A RUN: the node answers a failed run of any
//! service's `serve` (GraphQL, pql, REST, `/login`, `/guest-login`) with
//! the same status 500 and object. [`failed_words`] gives the plain words
//! of a failed answer of any status, for whatever shows or matches them;
//! a service's own error (its own status and body) is given as it is.
//!
//! THE TYPE ON THE WIRE, one for JSON and for the packed reply, is
//! section 16's: [`PushRefusal`] and [`PushRefusalError`]. [`Refusal`] is
//! what a client uses: the bytes as bytes, the cause as one of two.
//!
//! The twin: common-lib `refusal.ts` (the browser's hosts and pages).

use serde::{Deserialize, Serialize};

/// The answer to a refused push (doc/consensus/host-api.md, section 16):
/// the body of a status 500, and `PushReply::refusal`. Every member is
/// text, as the reply's own are.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, Serialize, Deserialize)]
pub struct PushRefusal {
    /// `"service"` or `"node"`.
    pub cause: String,
    pub error: PushRefusalError,
    pub text: String,
}

impl PushRefusal {
    /// The node's cause code (`causes` of doc/consensus/host-api.json)
    /// where the cause is the node's: `error.bytes`, a u32, low byte
    /// first. None for a service's cause, and none where the bytes are
    /// not that.
    pub fn node_cause(&self) -> Option<u32> {
        if self.cause != "node" {
            return None;
        }
        let code = psio::from_hex_array::<4>(&self.error.bytes).ok()?;
        Some(u32::from_le_bytes(code))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PushRefusalError {
    /// The transaction id, 64 lower-case hex digits.
    pub trx_id: String,
    /// The top-level action that failed; none of the three when the
    /// failure is outside an action.
    #[serde(default)]
    pub action_index: Option<u32>,
    #[serde(default)]
    pub service: Option<String>,
    #[serde(default)]
    pub method: Option<String>,
    /// Lower-case hex: a service's bytes as they are, or the node's cause
    /// code as a u32, low byte first.
    pub bytes: String,
}

/// How much of a body that is words is shown.
pub const WORDS_SHOWN: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    Service,
    Node,
}

/// Why a transaction was refused.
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
        let Ok(said) = serde_json::from_str::<serde_json::Value>(words) else {
            return Ok(Refusal {
                cause: Cause::Service,
                trx_id: Vec::new(),
                action_index: None,
                service: None,
                method: None,
                text: words.chars().take(WORDS_SHOWN).collect(),
                bytes: words.as_bytes().to_vec(),
            });
        };
        Refusal::of_value(said)
    }

    /// The same reader, for the object as JSON that was already parsed:
    /// the `refusal` member of a `PushReply` a client reads by itself.
    pub fn of_value(mut said: serde_json::Value) -> Result<Refusal, String> {
        // No transaction: `trxId` is "" on the wire; absent and null are taken alike.
        if let Some(error) = said
            .get_mut("error")
            .and_then(|error| error.as_object_mut())
        {
            if error.get("trxId").map_or(true, |id| id.is_null()) {
                error.insert("trxId".to_string(), "".into());
            }
        }
        Refusal::of(serde_json::from_value(said).map_err(|e| e.to_string())?)
    }

    /// The same reader, for the object already taken off the wire: the
    /// `refusal` member of a `PushReply`.
    pub fn of(answer: PushRefusal) -> Result<Refusal, String> {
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

    /// The node's code, for a refusal whose cause is the node: a u32,
    /// low byte first (section 16).
    pub fn node_cause(&self) -> Option<u32> {
        match (self.cause, <[u8; 4]>::try_from(self.bytes.as_slice())) {
            (Cause::Node, Ok(code)) => Some(u32::from_le_bytes(code)),
            _ => None,
        }
    }

    /// What a person is shown (as common-lib's `refusalWords`). A
    /// service's refusal: its own words, as they are. The node's: the
    /// node's own words where it gave any; else the sentence of its code.
    /// The bare name of the cause ("timeout": what section 16 has the
    /// node write where it kept no words) is not words of its own: the
    /// sentence is shown for it.
    pub fn words(&self) -> String {
        if self.cause == Cause::Node {
            let known = self
                .node_cause()
                .and_then(|code| NODE_CAUSES.iter().find(|(known, _, _)| *known == code));
            let said = self.text.trim();
            if !said.is_empty() && known.map_or(true, |(_, name, _)| *name != said) {
                return self.text.clone();
            }
            if let Some((_, _, words)) = known {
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

/// A FAILED ANSWER'S WORDS, for every caller that shows or matches them
/// (as common-lib's `failedAnswer`). Status 500 and the refusal (the
/// object, or words that are not JSON): [`Refusal::words`] of it.
/// Anything else (another status: a service's own error; a 500 whose body
/// is empty or is JSON of another form): the body as it is, trimmed.
pub fn failed_words(status: u16, body: &str) -> String {
    if status == 500 {
        if let Ok(refusal) = Refusal::read(body) {
            return refusal.words();
        }
    }
    body.trim().to_string()
}

#[cfg(test)]
fn answer(cause: &str, action: &str, bytes: &str, text: &str) -> String {
    let id = "ab".repeat(32);
    format!(
        r#"{{"cause":"{cause}","error":{{"trxId":"{id}"{action},"bytes":"{bytes}"}},"text":"{text}"}}"#
    )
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
        let body = format!(
            r#"{{"cause":"service","error":{{"trxId":"{id}","actionIndex":1,"service":"tokens","method":"transfer","bytes":"{WORDS_HEX}"}},"text":"insufficient balance"}}"#
        );
        let refusal = Refusal::read(&body).unwrap();
        assert_eq!(
            (
                refusal.cause,
                refusal.action_index,
                refusal.service.as_deref(),
                refusal.method.as_deref()
            ),
            (Cause::Service, Some(1), Some("tokens"), Some("transfer"))
        );
        // Plain text is the bare words: no index byte, no service name.
        assert_eq!(refusal.bytes, b"insufficient balance");
        assert_eq!(refusal.words(), "insufficient balance");
        assert_eq!(
            refusal.step().as_deref(),
            Some("action 2 (tokens::transfer)")
        );
    }

    #[test]
    fn two_a_node_cause_is_a_u32_and_may_name_no_action() {
        let id = "ab".repeat(32);
        let body = format!(
            r#"{{"cause":"node","error":{{"trxId":"{id}","actionIndex":0,"service":"trade","method":"take","bytes":"01000000"}},"text":"timeout"}}"#
        );
        let refusal = Refusal::read(&body).unwrap();
        assert_eq!(
            (
                refusal.cause,
                refusal.node_cause(),
                refusal.bytes.as_slice()
            ),
            (Cause::Node, Some(1), &[1u8, 0, 0, 0][..])
        );
        assert_eq!(refusal.words(), "The transaction took too long to run.");
        assert_eq!(refusal.step().as_deref(), Some("action 1 (trade::take)"));
        // Outside an action: the three members are absent.
        let outside = Refusal::read(&format!(
            r#"{{"cause":"node","error":{{"trxId":"{id}","bytes":"0c000000"}},"text":"node"}}"#
        ))
        .unwrap();
        assert_eq!((outside.node_cause(), outside.step()), (Some(12), None));
    }

    #[test]
    fn three_rtransacts_own_refusal_has_the_id_and_the_bytes_only() {
        let id = "ab".repeat(32);
        // "duplicate transaction"
        let body = format!(
            r#"{{"cause":"service","error":{{"trxId":"{id}","bytes":"6475706c6963617465207472616e73616374696f6e"}},"text":"duplicate transaction"}}"#
        );
        let refusal = Refusal::read(&body).unwrap();
        assert_eq!(
            (
                refusal.cause,
                refusal.action_index,
                refusal.service.clone(),
                refusal.method.clone()
            ),
            (Cause::Service, None, None, None)
        );
        assert_eq!(refusal.bytes, b"duplicate transaction");
        assert_eq!(
            (refusal.words().as_str(), refusal.step()),
            ("duplicate transaction", None)
        );
    }

    #[test]
    fn four_a_failed_trials_reply_holds_the_same_object_in_json_and_packed() {
        let id = "ab".repeat(32);
        let object = format!(
            r#"{{"cause":"service","error":{{"trxId":"{id}","actionIndex":1,"service":"tokens","method":"transfer","bytes":"{WORDS_HEX}"}},"text":"insufficient balance"}}"#
        );
        let json = format!(
            r#"{{"level":"none","outcome":"trial_failed","id":"{id}","error":"insufficient balance","refusal":{object}}}"#
        );
        let reply: crate::PushReply = serde_json::from_str(&json).unwrap();
        assert_eq!(reply.error.as_deref(), Some("insufficient balance"));
        // The same reader as the 500's body, and the same refusal.
        let read = Refusal::of(reply.refusal.clone().unwrap()).unwrap();
        assert_eq!(read, Refusal::read(&object).unwrap());
        // Packed (this client's `Accept`): the trailing optional member.
        let packed: crate::PushReply = psio::from_pssz(&psio::to_pssz(&reply)).unwrap();
        assert_eq!(Refusal::of(packed.refusal.unwrap()).unwrap(), read);
        // The trial passed: the member is absent (or null).
        for rest in ["", r#","refusal":null"#] {
            let passed: crate::PushReply = serde_json::from_str(&format!(
                r#"{{"level":"block","outcome":"ok","id":"{id}"{rest}}}"#
            ))
            .unwrap();
            assert!(passed.refusal.is_none());
        }
    }

    #[test]
    fn a_services_refusal_is_its_words_its_action_and_its_bytes() {
        let refusal = Refusal::read(&answer(
            "service",
            CREDIT,
            WORDS_HEX,
            "insufficient balance",
        ))
        .unwrap();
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
            let refusal =
                Refusal::read(&answer("service", action, "", "transaction has expired")).unwrap();
            assert_eq!(refusal.step(), None);
            assert_eq!(refusal.words(), "transaction has expired");
        }
    }

    #[test]
    fn the_nodes_cause_is_the_nodes_words_and_with_none_the_sentence_of_its_code() {
        let timeout =
            Refusal::read(&answer("node", CREDIT, "01000000", "transaction timed out")).unwrap();
        assert_eq!(timeout.node_cause(), Some(1));
        assert_eq!(timeout.words(), "transaction timed out");
        // No words (empty, blank, or the cause's bare name): the sentence.
        for none in ["", " ", "timeout"] {
            assert_eq!(
                Refusal::read(&answer("node", CREDIT, "01000000", none))
                    .unwrap()
                    .words(),
                "The transaction took too long to run."
            );
        }
        assert_eq!(
            Refusal::read(&answer("node", CREDIT, "e7000000", ""))
                .unwrap()
                .words(),
            "The node could not run the transaction."
        );
        // A code this build does not know: the node's text.
        let new = Refusal::read(&answer("node", CREDIT, "e7000000", "something new")).unwrap();
        assert_eq!(new.node_cause(), Some(231));
        assert_eq!(new.words(), "something new");
        // Every code of the table, in order.
        assert!(NODE_CAUSES
            .iter()
            .enumerate()
            .all(|(at, (code, _, words))| *code == at as u32 + 1 && !words.is_empty()));
    }

    /// A service's typed error that is not text: who refused what, by the
    /// names the refusal has; with none, that it was refused.
    #[test]
    fn a_typed_error_without_text_says_who_refused_what() {
        assert_eq!(
            Refusal::read(&answer("service", CREDIT, "0203", ""))
                .unwrap()
                .words(),
            "tokens refused credit."
        );
        assert_eq!(
            Refusal::read(&answer("service", "", "0203", ""))
                .unwrap()
                .words(),
            "The transaction was refused."
        );
    }

    /// The member of a reply still as JSON is read as the body is: the
    /// same refusal, an id that is absent or null alike.
    #[test]
    fn the_member_as_json_is_read_as_the_body_is() {
        let body = answer("service", CREDIT, WORDS_HEX, "insufficient balance");
        let value: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(Refusal::of_value(value), Refusal::read(&body));
        let no_id = serde_json::json!({
            "cause": "service",
            "error": { "trxId": null, "bytes": "6e6f" },
            "text": "no"
        });
        assert_eq!(Refusal::of_value(no_id).unwrap().trx_id.len(), 0);
        assert!(Refusal::of_value(serde_json::json!({ "cause": "service" })).is_err());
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

    // A QUERY WHOSE RUN FAILED: the node's bodies (psinode-http
    // `serve_refusal`; the second is its tests' own, verbatim).
    const QUERY_ABORT: &str = r#"{"cause":"service","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"4c6f67696e206661696c6564"},"text":"Login failed"}"#;
    const QUERY_TIMED_OUT: &str = r#"{"cause":"node","error":{"trxId":"","actionIndex":null,"service":null,"method":null,"bytes":"01000000"},"text":"transaction timed out"}"#;

    #[test]
    fn a_failed_answers_words_are_the_refusals_plain_words_or_the_services_own_body() {
        // (a) a service's abort, (b) the node's cause with its words
        assert_eq!(failed_words(500, QUERY_ABORT), "Login failed");
        assert_eq!(failed_words(500, QUERY_TIMED_OUT), "transaction timed out");
        assert_eq!(
            failed_words(500, &QUERY_TIMED_OUT.replace("transaction timed out", "")),
            "The transaction took too long to run."
        );
        // (c) an older node: the words as text
        assert_eq!(failed_words(500, "Login failed\n"), "Login failed");
        // (d) a service's own error: its body as it is, whatever its status
        assert_eq!(failed_words(401, "sign-in required\n"), "sign-in required");
        assert_eq!(
            failed_words(404, r#"{"error":"no such thing"}"#),
            r#"{"error":"no such thing"}"#
        );
        assert_eq!(failed_words(400, QUERY_ABORT), QUERY_ABORT);
        assert_eq!(
            failed_words(500, r#"{"errors":[{"message":"x"}]}"#),
            r#"{"errors":[{"message":"x"}]}"#
        );
        assert_eq!(failed_words(500, ""), "");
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
                refusal.step()
            ),
            (Cause::Service, "transaction has expired", 0, None)
        );
        assert_eq!(refusal.bytes, b"transaction has expired");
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
                    refusal.step()
                ),
                (0, "no", None)
            );
        }
        // Packed, the id is the empty string: the type is unchanged.
        let wire: PushRefusal = serde_json::from_str(
            r#"{"cause":"service","error":{"trxId":"","bytes":"6e6f"},"text":"no"}"#,
        )
        .unwrap();
        let packed: PushRefusal = psio::from_pssz(&psio::to_pssz(&wire)).unwrap();
        assert_eq!(Refusal::of(packed).unwrap().trx_id.len(), 0);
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
    /// The reply of REAL_DUPLICATE packed, as the C++ RTransact's maker gave it (321 bytes).
    const REAL_DUPLICATE_PACKED: &str = "20000000200000002b00000037000000770000007700000077000000770000008d00000073706563756c6174697665747269616c5f6661696c656461306131613261336134613561366137613861396161616261636164616561666230623162326233623462356236623762386239626162626263626462656266016475706c6963617465207472616e73616374696f6e0c0000000c0000001300000097000000736572766963651400000014000000540000005400000055000000560000006130613161326133613461356136613761386139616161626163616461656166623062316232623362346235623662376238623962616262626362646265626600003634373537303663363936333631373436353230373437323631366537333631363337343639366636656475706c6963617465207472616e73616374696f6e";

    #[test]
    fn the_real_bodies_of_a_status_500_are_read() {
        let abort = Refusal::read(REAL_ABORT).unwrap();
        assert_eq!(
            (
                abort.words().as_str(),
                abort.step().as_deref(),
                abort.trx_id.len()
            ),
            (
                "account already exists",
                Some("action 2 (accounts::newaccount)"),
                32
            )
        );
        assert_eq!(abort.bytes, b"account already exists");
        // The node's code: a u32, low byte first.
        let node = Refusal::read(REAL_NODE).unwrap();
        assert_eq!(
            (node.bytes.as_slice(), node.node_cause(), node.text.as_str()),
            (
                &[10u8, 0, 0, 0][..],
                Some(10),
                "unknown service account: alice"
            )
        );
        assert_eq!(node.words(), "unknown service account: alice");
        assert_eq!(node.step().as_deref(), Some("action 2 (alice::nop)"));
        // RTransact's own: the members of the action are null.
        let sequence = Refusal::read(REAL_SEQUENCE).unwrap();
        assert_eq!((sequence.cause, sequence.step()), (Cause::Service, None));
        assert_eq!(sequence.words(), "transaction sequence 49 is not above the last of alice, 59: this or a later transaction of the account was applied");
        assert_eq!(sequence.bytes, sequence.text.as_bytes());
        assert_eq!(
            Refusal::read(REAL_PROOFS).unwrap().words(),
            "proofs and claims must have same size"
        );
    }

    #[test]
    fn the_real_replies_of_a_failed_trial_are_read_in_json_and_packed() {
        let trial: crate::PushReply = serde_json::from_str(REAL_TRIAL).unwrap();
        assert_eq!(
            Refusal::of(trial.refusal.unwrap()).unwrap(),
            Refusal::read(REAL_ABORT).unwrap()
        );
        let duplicate: crate::PushReply = serde_json::from_str(REAL_DUPLICATE).unwrap();
        assert!(duplicate.head.is_none() && duplicate.trace.is_none());
        let read = Refusal::of(duplicate.refusal.unwrap()).unwrap();
        assert_eq!(
            (read.words().as_str(), read.step(), read.trx_id[0]),
            ("duplicate transaction", None, 0xa0)
        );
        // The same reply packed, byte for byte what RTransact's maker wrote.
        let bytes = from_hex(REAL_DUPLICATE_PACKED, "fixture").unwrap();
        assert_eq!(bytes.len(), 321);
        let packed: crate::PushReply = psio::from_pssz(&bytes).unwrap();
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

//! THE MOSTS OF WHAT A MODULE SENDS, asked by every host at its `send`.
//!
//! A module hands its host one packed envelope at a time (the import
//! `send`), and the host copies it out of the module's memory before the
//! broker reads it. Two figures bound what a host copies:
//!   - ONE ENVELOPE, [`MAX_ENVELOPE`]: a table call's most and 1 MiB. The
//!     largest thing a module sends is a table call's arguments (32 MiB:
//!     `table_bounds`' own figure, which this one is made from), and an
//!     envelope adds only its own fields (two addresses, its method's
//!     name, its numbers, the accounts it lends), so 1 MiB over that holds
//!     every envelope a module may send;
//!   - THE ENVELOPES ONE DELIVERY LEAVES, TOGETHER, [`MAX_DELIVERY`]: two
//!     envelopes of the most, so two table calls at their most go out in
//!     one delivery, each in its envelope. The first figure bounds each
//!     envelope and not how many one delivery sends; this one bounds them
//!     together.
//!
//! BOTH ARE ASKED BEFORE THE COPY, by lengths alone ([`refusal`]): a
//! host's `send` asks with the length it is handed and the bytes this
//! delivery has left so far, and refuses where words come back. Nothing of
//! a refused envelope is copied. The refused `send` fails the delivery, and
//! the broker ends the instance as it does after every failed delivery:
//! each call the module was to answer ends in words, and the log says
//! which most. (The module is ended and not one call of it: an envelope
//! that is not read does not say which call it is.)
//!
//! No module is relied on to hold them: a module need not be built on the
//! library, so the broker's check is the check.
//!
//! WHO ASKS. `psicl`'s `send` names this function. The browser's `send` is
//! TypeScript and has one declaration of the two figures
//! (wasm-module.ts), held to this module's by the cases of
//! `tests/data/send-mosts.json`, which this module's test writes and that
//! host's test reads. `supervisor.wasm` asks the first figure once more
//! where its host hands it an envelope (`wasm::sent`).
//!
//! WHAT THEY DO NOT BOUND: a host's own answer to a module's call. It does
//! not come by `send`; the host hands it to the broker by its reply roads
//! (`host_reply`, `host_applied`, `table_reply`).

/// The most bytes of one packed envelope a host takes from a module: a
/// table call's most and 1 MiB (33 MiB).
pub const MAX_ENVELOPE: usize = crate::table_bounds::MAX_CALL + (1 << 20);
/// The most bytes of the envelopes one delivery leaves, together: two
/// envelopes of the most (66 MiB).
pub const MAX_DELIVERY: usize = 2 * MAX_ENVELOPE;

/// WHY A HOST'S `send` DOES NOT TAKE AN ENVELOPE OF `len` BYTES in a
/// delivery that has left `left` bytes of envelopes so far. `None`: it is
/// taken. The words name the most and its figure, and nothing the module
/// passed. Asked before anything is copied.
pub fn refusal(len: usize, left: usize) -> Option<String> {
    if len > MAX_ENVELOPE {
        return Some(format!("an envelope is at most {MAX_ENVELOPE} bytes"));
    }
    if left.saturating_add(len) > MAX_DELIVERY {
        return Some(format!(
            "the envelopes of one delivery are together at most {MAX_DELIVERY} bytes"
        ));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table_bounds::MAX_CALL;
    use psibase_client_plugin::envelope::{Envelope, HOST};

    fn quoted(text: &str) -> String {
        format!("\"{text}\"")
    }

    /// THE BYTES OF THE ENVELOPE A MODULE SENDS A TABLE CALL AT ITS MOST
    /// IN: the call's arguments are exactly [`MAX_CALL`] bytes, and the
    /// envelope's other members are what such a call has (the host's
    /// address, the longest of the three calls' names, numbers that are
    /// there and as wide as they get).
    fn a_table_call_at_its_most() -> usize {
        psio::to_pssz(&Envelope {
            instance: u64::MAX,
            request: u64::MAX,
            to: HOST.to_string(),
            method: "table_apply".to_string(),
            body: vec![0; MAX_CALL],
            on_behalf_of: Some(u64::MAX),
            ..Envelope::default()
        })
        .len()
    }

    /// A `send` the vector file states: an envelope's length, and the bytes
    /// its delivery has left before it.
    fn cases() -> Vec<(&'static str, usize, usize)> {
        let call = a_table_call_at_its_most();
        vec![
            ("an-envelope-of-exactly-the-most", MAX_ENVELOPE, 0),
            ("an-envelope-one-byte-over", MAX_ENVELOPE + 1, 0),
            (
                "the-second-of-two-table-calls-of-the-most",
                MAX_CALL,
                MAX_CALL,
            ),
            (
                "the-second-of-two-table-calls-at-their-most-each-in-its-envelope",
                call,
                call,
            ),
            ("a-delivery-one-byte-over", 1, MAX_DELIVERY),
            (
                "the-second-of-two-envelopes-of-the-most",
                MAX_ENVELOPE,
                MAX_ENVELOPE,
            ),
            (
                "the-second-of-two-envelopes-of-the-most-after-one-byte",
                MAX_ENVELOPE,
                MAX_ENVELOPE + 1,
            ),
            ("no-bytes-in-a-delivery-at-its-most", 0, MAX_DELIVERY),
            // (Which most is said where an envelope is over both.)
            (
                "an-envelope-over-in-a-delivery-at-its-most",
                MAX_ENVELOPE + 1,
                MAX_DELIVERY,
            ),
        ]
    }

    const ABOUT: &str = "The mosts of what a module sends, as every host's send holds them before it copies (rust/psibase_broker/src/send_bounds.rs). A number is text. maxEnvelope: the most bytes of one packed envelope. maxDelivery: the most bytes of the envelopes one delivery leaves, together. cases: an envelope of length bytes handed to send in a delivery that has left left bytes of envelopes so far; refused: the words it is refused in, or null where it is taken. WRITTEN BY the tests of rust/psibase_broker/src/send_bounds.rs (UPDATE_VECTORS=1), which hold this file to the figures and the words there; read by the browser's host.";

    /// The whole file, as this module makes it.
    fn file() -> String {
        let cases: Vec<String> = cases()
            .iter()
            .map(|(name, len, left)| {
                format!(
                    "  {{\"name\": {}, \"length\": \"{len}\", \"left\": \"{left}\", \"refused\": {}}}",
                    quoted(name),
                    refusal(*len, *left).map_or("null".to_string(), |words| quoted(&words))
                )
            })
            .collect();
        format!(
            "{{\n \"about\": {},\n \"maxEnvelope\": \"{MAX_ENVELOPE}\",\n \"maxDelivery\": \"{MAX_DELIVERY}\",\n \"cases\": [\n{}\n ]\n}}\n",
            quoted(ABOUT),
            cases.join(",\n")
        )
    }

    const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/send-mosts.json");

    /// THE FILE IS WHAT THIS MODULE SAYS, WHOLE: a change to a figure or to
    /// the words changes these bytes and fails here until the file is
    /// written again on purpose, and the browser host's test then reads
    /// the new ones.
    #[test]
    fn the_mosts_and_the_words_a_host_reads_are_these_bytes() {
        let now = file();
        if std::env::var("UPDATE_VECTORS").is_ok() {
            std::fs::write(PATH, &now).unwrap();
        }
        assert_eq!(
            std::fs::read_to_string(PATH).unwrap_or_default(),
            now,
            "run once with UPDATE_VECTORS=1 if the change is meant"
        );
    }

    #[test]
    fn an_envelope_of_the_most_is_taken_and_one_byte_over_is_refused_whatever_the_delivery_left() {
        let envelope = Some("an envelope is at most 34603008 bytes".to_string());
        assert_eq!(
            (
                MAX_ENVELOPE,
                refusal(MAX_ENVELOPE, 0),
                refusal(MAX_ENVELOPE + 1, 0),
                // (Over both: the envelope's own most is the one said.)
                refusal(MAX_ENVELOPE + 1, MAX_DELIVERY),
                refusal(usize::MAX, usize::MAX),
            ),
            (
                34_603_008,
                None,
                envelope.clone(),
                envelope.clone(),
                envelope
            )
        );
    }

    #[test]
    fn the_envelopes_of_one_delivery_are_taken_up_to_the_most_together_and_the_one_that_would_pass_it_is_refused(
    ) {
        let delivery = Some(format!(
            "the envelopes of one delivery are together at most {MAX_DELIVERY} bytes"
        ));
        assert_eq!(
            (
                // The most together is two envelopes of the most.
                MAX_DELIVERY / MAX_ENVELOPE,
                MAX_DELIVERY % MAX_ENVELOPE,
                // Two envelopes of the most: both are taken.
                refusal(MAX_ENVELOPE, 0),
                refusal(MAX_ENVELOPE, MAX_ENVELOPE),
                // One byte more is not, whichever came first; an envelope
                // of no bytes still is.
                refusal(1, MAX_DELIVERY),
                refusal(MAX_ENVELOPE, MAX_ENVELOPE + 1),
                refusal(0, MAX_DELIVERY),
                // (A count of bytes left that no delivery reaches.)
                refusal(1, usize::MAX),
            ),
            (
                2,
                0,
                None,
                None,
                delivery.clone(),
                delivery.clone(),
                None,
                delivery
            )
        );
    }

    /// TWO TABLE CALLS WHOSE ARGUMENTS ARE EACH EXACTLY AT THEIR MOST GO OUT
    /// IN ONE DELIVERY. An envelope is longer than the arguments it
    /// carries, so the most of a delivery is counted in envelopes of the
    /// most and not in table calls: counted in table calls, the second of
    /// two such calls would be refused for its envelope's own few bytes.
    /// And the most of an envelope holds such a call with room: it is made
    /// from the table call's own figure.
    #[test]
    fn two_table_calls_whose_arguments_are_at_their_most_are_taken_in_one_delivery_each_in_its_envelope(
    ) {
        let call = a_table_call_at_its_most();
        assert_eq!(
            (
                // Its envelope is more than its arguments, by its own few
                // fields; an envelope's most is a MiB over the arguments'.
                call > MAX_CALL,
                call - MAX_CALL < 128,
                MAX_ENVELOPE - MAX_CALL,
                // The first, and the second after it: both taken.
                refusal(call, 0),
                refusal(call, call),
                // One byte more of envelopes together, and the second of
                // two envelopes of the most is refused.
                refusal(MAX_ENVELOPE, MAX_ENVELOPE + 1),
            ),
            (
                true,
                true,
                1 << 20,
                None,
                None,
                Some(format!(
                    "the envelopes of one delivery are together at most {MAX_DELIVERY} bytes"
                )),
            )
        );
    }
}

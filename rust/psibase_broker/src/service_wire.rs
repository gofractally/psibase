//! Browser service boundary. Only the broker can create Submit, including
//! the attribution used by the host's approval and answer filtering rules.
//! Keep the layouts in sync with Supervisor's service-wire.ts.
use crate::broker::{Submit, SUBMIT};
use psibase_client_plugin::{
    host::{api::args, Applied, Update},
    stamp::Stamped,
};
use psio::validate_pssz;

pub fn is_service(method: &str) -> bool {
    matches!(method, "query" | "read" | "read_at" | "subscribe" | SUBMIT)
}

/// Borrow the frame for validation. The original allocation then moves to
/// the caller, without visiting a JSON codec or rebuilding byte vectors.
pub fn request(method: &str, body: Vec<u8>) -> Option<Vec<u8>> {
    match method {
        "query" => validate_pssz::<args::query>(&body).ok()?,
        "subscribe" => validate_pssz::<args::subscribe>(&body).ok()?,
        "read" => validate_pssz::<args::read>(&body).ok()?,
        "read_at" => validate_pssz::<args::read_at>(&body).ok()?,
        SUBMIT => validate_pssz::<Submit>(&body).ok()?,
        _ => return None,
    }
    Some(body)
}
pub fn reply(method: &str, body: Vec<u8>) -> Option<Vec<u8>> {
    match method {
        "query" => validate_pssz::<Vec<u8>>(&body).ok()?,
        "subscribe" => validate_pssz::<Update>(&body).ok()?,
        "read" | "read_at" => validate_pssz::<Stamped>(&body).ok()?,
        SUBMIT => validate_pssz::<Applied>(&body).ok()?,
        _ => return None,
    }
    Some(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::broker::TxAction;
    use psibase_client_plugin::{
        host::{Evidence, Query, PQL},
        stamp::Stamp,
    };
    use psio::to_pssz;
    #[test]
    fn service_frames_are_checked_in_place_with_the_pending_methods_actual_types() {
        let bytes: Vec<u8> = (0..=255).cycle().take(65537).collect();
        let q = Query {
            content_type: PQL.into(),
            body: bytes.clone(),
        };
        let block = Some(Stamp {
            number: 33,
            id: "ff".repeat(32),
        });
        let stamped = Stamped {
            body: bytes.clone(),
            block: block.clone(),
        };
        let tx = Submit {
            actions: vec![TxAction {
                service: "chat".into(),
                method: "say".into(),
                data: bytes.clone(),
            }],
            evidence: Some(vec![Evidence {
                verify_service: "proof".into(),
                claim: vec![0; 32],
                proof: vec![1, 0, 255],
            }]),
            evidence_by: Some(vec!["chat".into()]),
            own: Some(vec![0]),
        };
        let applied = Applied {
            id: "123".into(),
            block,
            answers: Some(vec![bytes.clone()]),
        };
        for (method, args, answer) in [
            ("query", to_pssz(&(q.clone(),)), to_pssz(&bytes)),
            (
                "subscribe",
                to_pssz(&(q.clone(),)),
                to_pssz(&Update {
                    block: 81,
                    answer: Some(bytes.clone()),
                    events: vec![vec![0, 255]],
                    time: Some(30),
                }),
            ),
            ("read", to_pssz(&(q.clone(),)), to_pssz(&stamped)),
            ("read_at", to_pssz(&(q, 34u32)), to_pssz(&stamped)),
            (SUBMIT, to_pssz(&tx), to_pssz(&applied)),
        ] {
            assert!(is_service(method));
            let (a, b) = (args.as_ptr(), answer.as_ptr());
            let accepted = request(method, args).unwrap();
            let result = reply(method, answer).unwrap();
            assert_eq!(accepted.as_ptr(), a);
            assert_eq!(result.as_ptr(), b);
            assert!(request(method, vec![255]).is_none());
            // A query result is an unframed byte sequence. Every byte is valid.
            assert_eq!(reply(method, vec![255]).is_some(), method == "query");
        }
        for method in ["other", "table_get", "login", "tx_submit", "present"] {
            assert!(!is_service(method));
            assert!(request(method, to_pssz(&tx)).is_none());
            assert!(reply(method, to_pssz(&applied)).is_none());
        }
    }
}

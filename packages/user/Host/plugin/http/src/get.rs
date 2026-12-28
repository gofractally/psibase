//! A plugin's GET through this relay: ONE request, whatever type of body is
//! asked for.
//!
//! WHAT IS ASKED: `get-json` and `get-bytes` differ in the `Accept` they
//! send and in the type of body they hand back, and in nothing else. Where
//! the request goes (the plugin's own app's address and the endpoint under
//! it), its method and the visitor's token are made here, once, for both:
//! no host, origin or path is reached by one that the other does not reach.
//!
//! WHAT IS TAKEN FOR AN ANSWER, by both: the body of an answer whose status
//! is 2xx. An answer of any other status is a failure in words, the same
//! words for both ([`Get::json_of`], [`Get::bytes_of`], [`not_answered`]).
//! The supervisor hands an answer of any status but 500 on as it came, body
//! and all, so the status has to be looked at here.
//!
//! THE LOOK AT THE STATUS IS ONE FUNCTION ([`answered`]), AND IT IS THE
//! RELAY'S FOR EVERY ANSWER, not for a GET alone: what `post`,
//! `post-graphql-get-json` and `post-pql` hand back goes through it too
//! (lib.rs), in the same words.

use crate::bindings::supervisor::bridge::types::BodyTypes;
use crate::helpers::normalize_endpoint;

/// The type of body a plugin's GET asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Get {
    Json,
    Bytes,
}

/// What either says of an answer whose body is not of the type asked for.
pub const WRONG_BODY: &str = "Http response body absent or wrong type";

/// The most characters of the node's words that a failure quotes.
pub const MOST_WORDS: usize = 300;

/// What is said of an answer whose status is not 2xx: the status, and the
/// node's words where it sent any (cut at [`MOST_WORDS`] characters). Bytes
/// are not words and are not shown as any: their count is said.
pub fn not_answered(status: u32, body: Option<&BodyTypes>) -> String {
    let words = match body {
        Some(BodyTypes::Text(words) | BodyTypes::Json(words) | BodyTypes::Graphql(words)) => {
            words.trim()
        }
        Some(BodyTypes::Bytes(bytes)) => {
            return format!(
                "the node answered {status}, with {} bytes that are not words",
                bytes.len()
            )
        }
        None => "",
    };
    match words.is_empty() {
        true => format!("the node answered {status} and said nothing"),
        false => format!(
            "the node answered {status}: {}",
            words.chars().take(MOST_WORDS).collect::<String>()
        ),
    }
}

/// THE ONE LOOK AT THE STATUS, for every answer this relay hands a plugin:
/// the body of an answer whose status is 2xx, as it came (none: it had
/// none).
///
/// AN ANSWER THAT IS NOT 2xx IS NO ANSWER TO WHAT WAS ASKED, whatever its
/// body is. A node refuses in JSON too (`{"error": ...}` under a 404), and
/// in bytes, and a refusal that parses is read on as if it were the thing:
/// the root domain a person signs in with, a manifest, a list of entries
/// of one fixed width, the `data` of a query. It is a failure, in words,
/// with the status and what the node said ([`not_answered`]): the same
/// words whichever call asked.
pub fn answered(status: u32, body: Option<BodyTypes>) -> Result<Option<BodyTypes>, String> {
    if !(200..300).contains(&status) {
        return Err(not_answered(status, body.as_ref()));
    }
    Ok(body)
}

impl Get {
    fn accept(self) -> &'static str {
        match self {
            Get::Json => "application/json",
            Get::Bytes => "application/octet-stream",
        }
    }

    /// Where the request goes, and its headers: `endpoint` as the plugin
    /// gave it, under `app_url` (its own app's address), with the visitor's
    /// `token` for that app if there is one.
    pub fn request(
        self,
        app_url: &str,
        endpoint: String,
        token: Option<&str>,
    ) -> (String, Vec<(&'static str, String)>) {
        let mut headers = vec![("Accept", self.accept().to_string())];
        if let Some(token) = token {
            headers.push(("Authorization", format!("Bearer {token}")));
        }
        (
            format!("{}/{}", app_url, normalize_endpoint(endpoint)),
            headers,
        )
    }

    /// The body of the answer, if it is JSON.
    pub fn json(body: Option<BodyTypes>) -> Result<String, &'static str> {
        match body {
            Some(BodyTypes::Json(body)) => Ok(body),
            _ => Err(WRONG_BODY),
        }
    }

    /// The body of the answer, if it is bytes.
    pub fn bytes(body: Option<BodyTypes>) -> Result<Vec<u8>, &'static str> {
        match body {
            Some(BodyTypes::Bytes(body)) => Ok(body),
            _ => Err(WRONG_BODY),
        }
    }

    /// WHAT `get-json` HANDS BACK: the JSON text of an answer of status 2xx
    /// ([`answered`]). What a plugin reads through this goes on: the root
    /// domain goes into the transaction a person signs in with, a package's
    /// manifest decides what is installed.
    pub fn json_of(status: u32, body: Option<BodyTypes>) -> Result<String, String> {
        Self::json(answered(status, body)?).map_err(str::to_string)
    }

    /// WHAT `get-bytes` HANDS BACK: the bytes of an answer of status 2xx
    /// ([`answered`]). Bytes that came under a 404 are the node's refusal
    /// and not the thing asked for: a reader of entries of one fixed width
    /// would read any such body whose size is a multiple of that width as
    /// a list.
    pub fn bytes_of(status: u32, body: Option<BodyTypes>) -> Result<Vec<u8>, String> {
        Self::bytes(answered(status, body)?).map_err(str::to_string)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = "https://app.example";

    /// THE FAULT: bytes asked for by a way of their own (the endpoint taken
    /// as written where JSON's loses its leading slash, the token left out,
    /// another address): `get-bytes` would then reach what `get-json` does
    /// not, or go without what `get-json` carries.
    #[test]
    fn bytes_are_asked_for_where_json_is_and_as_json_is() {
        let but_accept = |(uri, headers): (String, Vec<(&'static str, String)>)| {
            let rest: Vec<_> = headers
                .into_iter()
                .filter(|(name, _)| *name != "Accept")
                .collect();
            (uri, rest)
        };
        for endpoint in [
            "/common/tapos/head",
            "common/tapos/head",
            "api/thing?x=1",
            "//other.example/x",
            "a/../b",
            "",
        ] {
            for token in [None, Some("the-token")] {
                assert_eq!(
                    but_accept(Get::Bytes.request(APP, endpoint.to_string(), token)),
                    but_accept(Get::Json.request(APP, endpoint.to_string(), token)),
                    "{endpoint:?}, token {token:?}"
                );
            }
        }
    }

    /// THE FAULT: bytes asked for with JSON's `Accept` (the node answers
    /// `/common/tapos/head` with JSON then, which `get-bytes` refuses), or
    /// JSON's request changed by the addition of the other.
    #[test]
    fn only_the_accept_says_which_body_is_asked_for() {
        assert_eq!(
            [Get::Json, Get::Bytes].map(|get| get.request(APP, "x/y".to_string(), None)),
            [
                (
                    format!("{APP}/x/y"),
                    vec![("Accept", "application/json".to_string())]
                ),
                (
                    format!("{APP}/x/y"),
                    vec![("Accept", "application/octet-stream".to_string())]
                ),
            ]
        );
    }

    fn bodies() -> [Option<BodyTypes>; 5] {
        [
            None,
            Some(BodyTypes::Json("{}".to_string())),
            Some(BodyTypes::Bytes(vec![1, 2])),
            Some(BodyTypes::Text("text".to_string())),
            Some(BodyTypes::Graphql("{ a }".to_string())),
        ]
    }

    /// THE FAULT: a body of another type handed over as the one asked for
    /// (JSON's text as bytes, bytes as text), or refused in other words by
    /// one than by the other.
    #[test]
    fn each_hands_back_only_the_body_it_asked_for() {
        assert_eq!(
            bodies().map(Get::bytes),
            [
                Err(WRONG_BODY),
                Err(WRONG_BODY),
                Ok(vec![1, 2]),
                Err(WRONG_BODY),
                Err(WRONG_BODY)
            ]
        );
        assert_eq!(
            bodies().map(Get::json),
            [
                Err(WRONG_BODY),
                Ok("{}".to_string()),
                Err(WRONG_BODY),
                Err(WRONG_BODY),
                Err(WRONG_BODY)
            ]
        );
    }

    /// THE FAULT: the bytes of an answer that is not 2xx handed back as
    /// what was asked for (`get-bytes` did not look at the status: the
    /// supervisor passes a 404 on with its body). Bytes under a 404 are
    /// not what was asked for, and a reader of fixed-width entries (the
    /// reader of the node's list of checkers is one) reads any body of a
    /// fitting size as a list. An answer that is not 2xx is a failure in
    /// words, with the status and the node's own words where it sent any;
    /// a 2xx is taken as before.
    #[test]
    fn bytes_are_handed_back_only_from_an_answer_of_status_2xx() {
        let entries = vec![0xab; 32];
        for status in [200, 201, 204, 299] {
            assert_eq!(
                Get::bytes_of(status, Some(BodyTypes::Bytes(entries.clone()))),
                Ok(entries.clone()),
                "{status}"
            );
        }
        for status in [0, 199, 300, 304, 400, 401, 403, 404, 500, 503] {
            assert_eq!(
                Get::bytes_of(status, Some(BodyTypes::Bytes(entries.clone()))),
                Err(format!(
                    "the node answered {status}, with 32 bytes that are not words"
                )),
                "{status}"
            );
        }
        assert_eq!(
            Get::bytes_of(
                404,
                Some(BodyTypes::Text("  no such endpoint\n".to_string()))
            ),
            Err("the node answered 404: no such endpoint".to_string())
        );
        assert_eq!(
            Get::bytes_of(
                403,
                Some(BodyTypes::Json(r#"{"error":"not yours"}"#.to_string()))
            ),
            Err(r#"the node answered 403: {"error":"not yours"}"#.to_string())
        );
        assert_eq!(
            Get::bytes_of(503, None),
            Err("the node answered 503 and said nothing".to_string())
        );
        assert_eq!(
            Get::bytes_of(503, Some(BodyTypes::Text("  ".to_string()))),
            Err("the node answered 503 and said nothing".to_string())
        );
        // A page of words is cut, at a character and not inside one.
        let long = "é".repeat(MOST_WORDS + 50);
        assert_eq!(
            Get::bytes_of(404, Some(BodyTypes::Text(long))),
            Err(format!("the node answered 404: {}", "é".repeat(MOST_WORDS)))
        );
        // A 2xx whose body is not bytes is refused as it was.
        assert_eq!(
            Get::bytes_of(200, Some(BodyTypes::Json("{}".to_string()))),
            Err(WRONG_BODY.to_string())
        );
        assert_eq!(Get::bytes_of(200, None), Err(WRONG_BODY.to_string()));
    }

    /// THE FAULT: the JSON of an answer that is not 2xx handed back as what
    /// was asked for (`get-json` did not look at the status either). A
    /// node's refusal is JSON as well, so it parses: a plugin that reads
    /// the root domain or a manifest through this would go on with the
    /// node's error as if it were the thing. An answer that is not 2xx is
    /// a failure in the words `get-bytes` uses; a 2xx is taken as before.
    #[test]
    fn json_is_handed_back_only_from_an_answer_of_status_2xx() {
        let text = r#""psibase.example""#.to_string();
        for status in [200, 201, 204, 299] {
            assert_eq!(
                Get::json_of(status, Some(BodyTypes::Json(text.clone()))),
                Ok(text.clone()),
                "{status}"
            );
        }
        for status in [0, 199, 300, 304, 400, 401, 403, 404, 500, 503] {
            assert_eq!(
                Get::json_of(status, Some(BodyTypes::Json(text.clone()))),
                Err(format!("the node answered {status}: {text}")),
                "{status}"
            );
        }
        // The same words as `get-bytes`, whatever the body is.
        for body in bodies() {
            assert_eq!(
                Get::json_of(404, body.clone()),
                Get::bytes_of(404, body.clone()).map(|_| String::new()),
                "{body:?}"
            );
            assert_eq!(
                Get::json_of(404, body.clone()),
                Err(not_answered(404, body.as_ref())),
                "{body:?}"
            );
        }
        // A 2xx whose body is not JSON is refused as it was.
        assert_eq!(
            Get::json_of(200, Some(BodyTypes::Bytes(vec![1, 2]))),
            Err(WRONG_BODY.to_string())
        );
        assert_eq!(Get::json_of(200, None), Err(WRONG_BODY.to_string()));
    }
}

//! A plugin's GET through this relay: ONE request, whatever type of body is
//! asked for.
//!
//! `get-json` and `get-bytes` differ in the `Accept` they send and in the
//! type of body they hand back, and in nothing else. Where the request goes
//! (the plugin's own app's address and the endpoint under it), its method
//! and the visitor's token are made here, once, for both: no host, origin or
//! path is reached by one that the other does not reach.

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
}

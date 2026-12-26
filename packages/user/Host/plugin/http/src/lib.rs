use psibase_plugin_workspace_hack as _;

#[allow(warnings)]
mod bindings;
use bindings::*;

mod helpers;
use helpers::*;

mod endpoint;

mod get;
use get::Get;

mod types;

use bindings::host::auth::api as HostAuth;
use exports::host::http::api::Guest as Api;
use helpers::make_error;
use host::client::api as CallContext;
use host::types::types::{BodyTypes, Error, PostRequest};
use psibase::AccountNumber;
use supervisor::bridge::types::{self as BridgeTypes, HttpRequest};

struct HostHttp;

fn get_auth_token() -> Option<String> {
    let current_user = host::accounts::api::get_current_user();
    if current_user.is_some() {
        HostAuth::get_active_query_token(&CallContext::get_active_app(), &current_user.unwrap())
    } else {
        None
    }
}

fn do_post(
    app: String,
    endpoint: String,
    content: BodyTypes,
) -> Result<BridgeTypes::HttpResponse, Error> {
    let (ty, content) = content.get_content();

    let auth_token = get_auth_token();
    let headers = if auth_token.is_none() {
        make_headers(&[("Content-Type", &ty)])
    } else {
        make_headers(&[
            ("Content-Type", &ty),
            ("Authorization", &format!("Bearer {}", auth_token.unwrap())),
        ])
    };
    Ok(HttpRequest {
        uri: format!("{}/{}", CallContext::get_app_url(&app), endpoint),
        method: "POST".to_string(),
        headers,
        body: Some(content),
    }
    .send()?)
}

/// A GET of `endpoint`, as the plugin gave it, under `app`'s address. The
/// ONE way out for `get-json` and `get-bytes`: what they ask for (`get`)
/// changes the `Accept` and nothing else (get.rs).
fn do_get(app: String, endpoint: String, get: Get) -> Result<BridgeTypes::HttpResponse, Error> {
    let auth_token = get_auth_token();
    let (uri, headers) = get.request(
        &CallContext::get_app_url(&app),
        endpoint,
        auth_token.as_deref(),
    );
    let headers: Vec<(&str, &str)> = headers
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    Ok(HttpRequest {
        uri,
        method: "GET".to_string(),
        headers: make_headers(&headers),
        body: None,
    }
    .send()?)
}

/// WHAT `get-json` ANSWERS, from what its one request came back with: the
/// JSON text of an answer of status 2xx. A request that failed is that
/// failure; an answer that is not 2xx is a failure in words, with the
/// status and what the node said (get.rs, `Get::json_of`). All that
/// `get-json` does after `do_get` is here, so that it is under a test.
fn json_answer(sent: Result<BridgeTypes::HttpResponse, Error>) -> Result<String, Error> {
    let res = sent?;
    Get::json_of(res.status, res.body).map_err(|why| make_error(&why))
}

/// WHAT `get-bytes` ANSWERS, from what its one request came back with: the
/// same as [`json_answer`], for bytes (get.rs, `Get::bytes_of`).
fn bytes_answer(sent: Result<BridgeTypes::HttpResponse, Error>) -> Result<Vec<u8>, Error> {
    let res = sent?;
    Get::bytes_of(res.status, res.body).map_err(|why| make_error(&why))
}

fn assert_active_app_caller(context: &str) -> String {
    let sender = CallContext::get_sender();
    let active_app = CallContext::get_active_app();
    assert!(
        sender == active_app,
        "[{}] Unauthorized caller: {}",
        context,
        sender
    );
    active_app
}

impl Api for HostHttp {
    fn post_graphql_get_json(graphql: String) -> Result<String, Error> {
        let res = do_post(
            CallContext::get_sender(),
            "graphql".to_string(),
            BodyTypes::Graphql(graphql),
        )?;

        if let Some(BridgeTypes::BodyTypes::Json(body)) = res.body {
            let json: serde_json::Value =
                serde_json::from_str(&body).map_err(|e| make_error(&e.to_string()))?;

            if json["errors"].is_null() {
                return Ok(body);
            } else {
                return Err(make_error(&format!(
                    "Graphql query error: {}",
                    &json["errors"].to_string()
                )));
            }
        }

        Err(make_error("Invalid graphql response: 'body' must be JSON"))
    }

    fn post(request: PostRequest) -> Result<BodyTypes, Error> {
        let endpoint = normalize_endpoint(request.endpoint);
        // (endpoint.rs: the node's cookie-setting routes believe the
        // supervisor's origin, which is where this request goes out from.)
        if endpoint::refused_post(&endpoint) {
            return Err(make_error(
                "A plugin does not post to this endpoint: the node's common routes are the supervisor's",
            ));
        }
        let res = do_post(CallContext::get_sender(), endpoint, request.body)?;

        // TODO: post should return Option<BodyTypes> because not all posts return a body
        match res.body {
            Some(body) => Ok(body.into()),
            None => Err(make_error("Http response body absent")),
        }
    }

    // (Both look at the status: an answer that is not 2xx is a failure in words.)
    fn get_json(endpoint: String) -> Result<String, Error> {
        json_answer(do_get(CallContext::get_sender(), endpoint, Get::Json))
    }

    fn get_bytes(endpoint: String) -> Result<Vec<u8>, Error> {
        bytes_answer(do_get(CallContext::get_sender(), endpoint, Get::Bytes))
    }

    fn get_ws_ticket(service: String, path: String) -> Result<String, Error> {
        let app = assert_active_app_caller("get-ws-ticket@host:http/api");

        AccountNumber::from_exact(&service)
            .map_err(|_| make_error(&format!("Invalid service: {}", service)))?;
        if path.is_empty() || !path.starts_with('/') {
            return Err(make_error("path must be a non-empty absolute path"));
        }

        let Some(token) = get_auth_token() else {
            return Err(make_error("No authenticated user"));
        };

        let body = serde_json::json!({ "app": app, "service": service, "path": path }).to_string();
        let res = do_post(
            "wsauth".to_string(),
            "ws-ticket".to_string(),
            BodyTypes::Json(body),
        )?;

        let Some(BridgeTypes::BodyTypes::Json(body)) = res.body else {
            return Err(make_error(
                "Invalid ws-ticket response: 'body' must be JSON",
            ));
        };
        let json: serde_json::Value =
            serde_json::from_str(&body).map_err(|e| make_error(&e.to_string()))?;
        let ticket = json["ticket"]
            .as_str()
            .ok_or_else(|| make_error("Invalid ws-ticket response: missing 'ticket'"))?;
        if ticket.contains(&token) {
            return Err(make_error(
                "Invalid ws-ticket response: ticket contains session token",
            ));
        }
        Ok(ticket.to_string())
    }
}

bindings::export!(HostHttp with_types_in bindings);

#[cfg(test)]
mod tests {
    use super::*;
    use BridgeTypes::BodyTypes as Body;

    fn came(status: u32, body: Option<Body>) -> Result<BridgeTypes::HttpResponse, Error> {
        Ok(BridgeTypes::HttpResponse {
            status,
            headers: Vec::new(),
            body,
        })
    }

    fn words<T>(answer: Result<T, Error>) -> Result<T, String> {
        answer.map_err(|error| {
            assert_eq!(
                (
                    error.producer.service.as_str(),
                    error.producer.plugin.as_str()
                ),
                ("host", "http")
            );
            error.message
        })
    }

    /// THE FAULT: what `get-json` or `get-bytes` answers is taken from the
    /// body alone, whatever status it came under (both did so: the
    /// supervisor passes a 404 on with its body). The node's refusal, which
    /// is JSON, would be handed to the plugin as the root domain or a
    /// manifest; 32 bytes under a 404 would be read as two entries of the
    /// node's list of checkers. This is all that either does after its one
    /// request: an answer that is not 2xx is a failure in words, the same
    /// words in both.
    #[test]
    fn neither_get_hands_back_the_body_of_an_answer_that_is_not_2xx() {
        let refusal = r#"{"error":"no such endpoint"}"#;
        let entries = vec![0xab; 32];
        for status in [301, 400, 401, 403, 404, 503] {
            assert_eq!(
                words(json_answer(came(
                    status,
                    Some(Body::Json(refusal.to_string()))
                ))),
                Err(format!("the node answered {status}: {refusal}")),
                "{status}"
            );
            assert_eq!(
                words(bytes_answer(came(
                    status,
                    Some(Body::Bytes(entries.clone()))
                ))),
                Err(format!(
                    "the node answered {status}, with 32 bytes that are not words"
                )),
                "{status}"
            );
            // The same words from both, for the same answer.
            assert_eq!(
                words(json_answer(came(
                    status,
                    Some(Body::Text("gone".to_string()))
                ))),
                words(bytes_answer(came(
                    status,
                    Some(Body::Text("gone".to_string()))
                )))
                .map(|_| String::new()),
                "{status}"
            );
        }
        // A 2xx is the answer, as before.
        assert_eq!(
            words(json_answer(came(
                200,
                Some(Body::Json(refusal.to_string()))
            ))),
            Ok(refusal.to_string())
        );
        assert_eq!(
            words(bytes_answer(came(200, Some(Body::Bytes(entries.clone()))))),
            Ok(entries)
        );
        // A 2xx with a body of another type is refused as it was.
        assert_eq!(
            words(json_answer(came(200, Some(Body::Bytes(vec![1]))))),
            Err(get::WRONG_BODY.to_string())
        );
        assert_eq!(
            words(bytes_answer(came(200, Some(Body::Json("{}".to_string()))))),
            Err(get::WRONG_BODY.to_string())
        );
    }

    /// THE FAULT: a request that failed (the supervisor's own failure)
    /// said in other words, or answered as if something had come.
    #[test]
    fn a_request_that_failed_is_that_failure() {
        let failed = || Err(make_error("the supervisor could not send it"));
        assert_eq!(
            words(json_answer(failed())),
            Err("the supervisor could not send it".to_string())
        );
        assert_eq!(
            words(bytes_answer(failed())),
            Err("the supervisor could not send it".to_string())
        );
    }
}

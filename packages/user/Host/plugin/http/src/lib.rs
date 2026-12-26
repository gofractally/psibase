use psibase_plugin_workspace_hack as _;

#[allow(warnings)]
mod bindings;
use bindings::*;

mod helpers;
use helpers::*;

mod endpoint;

mod get;
use get::Get;

mod pql;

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

/// A POST of a prepared query's bytes under `app`'s address. The ONE way out
/// for `post-pql`: where it goes and what it says its body is are made in
/// pql.rs (`pql::request`), and neither is the plugin's to give. The token
/// is the one every POST of this relay carries (`do_post`).
fn do_post_pql(app: String, request: Vec<u8>) -> Result<BridgeTypes::HttpResponse, Error> {
    let auth_token = get_auth_token();
    let (uri, headers) = pql::request(&CallContext::get_app_url(&app), auth_token.as_deref());
    let headers: Vec<(&str, &str)> = headers
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    Ok(HttpRequest {
        uri,
        method: "POST".to_string(),
        headers: make_headers(&headers),
        body: Some(BridgeTypes::BodyTypes::Bytes(request)),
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

/// THE BODY OF WHAT A POST CAME BACK WITH, where the answer's status is 2xx
/// (get.rs, `answered`: the one look at the status, the same as for the two
/// gets and in the same words). A request that failed is that failure AS IT
/// CAME, its code with it: the `transact` plugin tells a refused push by
/// the code of the host's error.
fn posted(
    sent: Result<BridgeTypes::HttpResponse, Error>,
) -> Result<Option<BridgeTypes::BodyTypes>, Error> {
    let res = sent?;
    get::answered(res.status, res.body).map_err(|why| make_error(&why))
}

/// WHAT `post` ANSWERS, from what its one request came back with: the body
/// of an answer of status 2xx, whatever its type. All that `post` does
/// after `do_post` is here, so that it is under a test.
fn post_answer(sent: Result<BridgeTypes::HttpResponse, Error>) -> Result<BodyTypes, Error> {
    // TODO: post should return Option<BodyTypes> because not all posts return a body
    match posted(sent)? {
        Some(body) => Ok(body.into()),
        None => Err(make_error("Http response body absent")),
    }
}

/// WHAT `post-graphql-get-json` ANSWERS, from what its one request came
/// back with: the JSON text of an answer of status 2xx that has no
/// `errors`. An answer with `errors` is a failure that says them; an
/// answer that is not 2xx is a failure in the words of the status, and its
/// body is not read as an answer to the query, with `errors` or without.
fn graphql_answer(sent: Result<BridgeTypes::HttpResponse, Error>) -> Result<String, Error> {
    let Some(BridgeTypes::BodyTypes::Json(body)) = posted(sent)? else {
        return Err(make_error("Invalid graphql response: 'body' must be JSON"));
    };
    let json: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| make_error(&e.to_string()))?;
    if json["errors"].is_null() {
        Ok(body)
    } else {
        Err(make_error(&format!(
            "Graphql query error: {}",
            &json["errors"].to_string()
        )))
    }
}

/// WHAT `post-pql` ANSWERS, from what its one request came back with: the
/// bytes of an answer of status 2xx whose body CAME AS BYTES. An answer of
/// no bytes is zero bytes (the supervisor hands a 2xx that says bytes and
/// has none as an empty body of bytes). A body of any other type, or none,
/// is refused in the words of the two gets (`get::WRONG_BODY`): words are
/// not handed on as the bytes of an answer. An answer that is not 2xx is a
/// failure in the words of the status, whatever its body is; a request that
/// failed is that failure AS IT CAME, its code with it. All that `post-pql`
/// does after `do_post_pql` is here, so that it is under a test.
fn pql_answer(sent: Result<BridgeTypes::HttpResponse, Error>) -> Result<Vec<u8>, Error> {
    Get::bytes(posted(sent)?).map_err(make_error)
}

/// WHAT `get-ws-ticket` ANSWERS, from what its one request came back with:
/// the `ticket` of an answer of status 2xx, which is JSON. `token`: the
/// visitor's session token, which a ticket must not hold.
fn ticket_answer(
    sent: Result<BridgeTypes::HttpResponse, Error>,
    token: &str,
) -> Result<String, Error> {
    let Some(BridgeTypes::BodyTypes::Json(body)) = posted(sent)? else {
        return Err(make_error(
            "Invalid ws-ticket response: 'body' must be JSON",
        ));
    };
    let json: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| make_error(&e.to_string()))?;
    let ticket = json["ticket"]
        .as_str()
        .ok_or_else(|| make_error("Invalid ws-ticket response: missing 'ticket'"))?;
    if ticket.contains(token) {
        return Err(make_error(
            "Invalid ws-ticket response: ticket contains session token",
        ));
    }
    Ok(ticket.to_string())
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
    // (Every answer handed back here is of status 2xx: the one look at the
    // status is `get::answered`, and all six go through it.)
    fn post_graphql_get_json(graphql: String) -> Result<String, Error> {
        graphql_answer(do_post(
            CallContext::get_sender(),
            "graphql".to_string(),
            BodyTypes::Graphql(graphql),
        ))
    }

    fn post_pql(request: Vec<u8>) -> Result<Vec<u8>, Error> {
        pql_answer(do_post_pql(CallContext::get_sender(), request))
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
        post_answer(do_post(CallContext::get_sender(), endpoint, request.body))
    }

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
        ticket_answer(
            do_post(
                "wsauth".to_string(),
                "ws-ticket".to_string(),
                BodyTypes::Json(body),
            ),
            &token,
        )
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

    /// What a POST handed back, as text a test can hold: its type and its
    /// content.
    fn posted_body(answer: Result<BodyTypes, Error>) -> Result<String, String> {
        words(answer).map(|body| match body {
            BodyTypes::Json(text) => format!("json {text}"),
            BodyTypes::Text(text) => format!("text {text}"),
            BodyTypes::Graphql(text) => format!("graphql {text}"),
            BodyTypes::Bytes(bytes) => format!("bytes {bytes:?}"),
        })
    }

    /// THE FAULT: what `post-graphql-get-json` or `post` answers is taken
    /// from the body alone, whatever status it came under (both did so).
    /// Every read of a query service by a plugin goes through the first: a
    /// node's refusal under a 404 is JSON and has no `errors`, so it was
    /// handed back as the answer to the query, and a plugin read its
    /// missing `data` as "nothing there". An answer that is not 2xx is a
    /// failure in words, the same words the two gets use, and its body is
    /// not read as an answer: not for `errors` either.
    #[test]
    fn neither_post_hands_back_the_body_of_an_answer_that_is_not_2xx() {
        let refusal = r#"{"error":"no such endpoint"}"#;
        let with_errors = r#"{"errors":[{"message":"not for you"}]}"#;
        let data = r#"{"data":{"record":null}}"#;
        for status in [301, 400, 401, 403, 404, 502, 503] {
            for body in [refusal, with_errors, data] {
                let said = Err(format!("the node answered {status}: {body}"));
                assert_eq!(
                    words(graphql_answer(came(
                        status,
                        Some(Body::Json(body.to_string()))
                    ))),
                    said,
                    "{status} {body}"
                );
                assert_eq!(
                    posted_body(post_answer(came(
                        status,
                        Some(Body::Json(body.to_string()))
                    ))),
                    said,
                    "{status} {body}"
                );
                // The same words as a get, for the same answer.
                assert_eq!(
                    words(json_answer(came(
                        status,
                        Some(Body::Json(body.to_string()))
                    ))),
                    said,
                    "{status} {body}"
                );
            }
            assert_eq!(
                posted_body(post_answer(came(status, Some(Body::Bytes(vec![7; 5]))))),
                Err(format!(
                    "the node answered {status}, with 5 bytes that are not words"
                )),
                "{status}"
            );
            assert_eq!(
                posted_body(post_answer(came(status, None))),
                Err(format!("the node answered {status} and said nothing")),
                "{status}"
            );
            assert_eq!(
                words(graphql_answer(came(status, None))),
                Err(format!("the node answered {status} and said nothing")),
                "{status}"
            );
        }

        // A 2xx is the answer, as before: a body of any type from `post`...
        for (body, said) in [
            (Body::Json(data.to_string()), format!("json {data}")),
            (Body::Text("done".to_string()), "text done".to_string()),
            (Body::Bytes(vec![1, 2]), "bytes [1, 2]".to_string()),
        ] {
            assert_eq!(posted_body(post_answer(came(200, Some(body)))), Ok(said));
        }
        assert_eq!(
            posted_body(post_answer(came(204, None))),
            Err("Http response body absent".to_string())
        );
        // ...and from the query the JSON that has no `errors`.
        assert_eq!(
            words(graphql_answer(came(
                200,
                Some(Body::Json(data.to_string()))
            ))),
            Ok(data.to_string())
        );
        assert_eq!(
            words(graphql_answer(came(
                200,
                Some(Body::Json(with_errors.to_string()))
            ))),
            Err(r#"Graphql query error: [{"message":"not for you"}]"#.to_string())
        );
        assert_eq!(
            words(graphql_answer(came(200, Some(Body::Text("x".to_string()))))),
            Err("Invalid graphql response: 'body' must be JSON".to_string())
        );
        assert_eq!(
            words(graphql_answer(came(200, None))),
            Err("Invalid graphql response: 'body' must be JSON".to_string())
        );
    }

    /// THE FAULT: what `post-pql` answers is taken from the body alone,
    /// whatever status it came under. A service refuses in bytes too, and a
    /// node answers a 404 with a body: the bytes of a refusal, handed back
    /// as the answer to the query, would be unpacked by the plugin as the
    /// record it asked for. An answer that is not 2xx is a failure in the
    /// words the other calls use, and its body is not handed back.
    #[test]
    fn a_prepared_query_is_answered_only_from_an_answer_of_status_2xx() {
        let record = vec![0x10, 0, 0, 0, 7];
        let refusal = r#"{"error":"no such endpoint"}"#;
        for status in [301, 400, 401, 403, 404, 415, 502, 503] {
            assert_eq!(
                words(pql_answer(came(status, Some(Body::Bytes(record.clone()))))),
                Err(format!(
                    "the node answered {status}, with 5 bytes that are not words"
                )),
                "{status}"
            );
            assert_eq!(
                words(pql_answer(came(
                    status,
                    Some(Body::Json(refusal.to_string()))
                ))),
                Err(format!("the node answered {status}: {refusal}")),
                "{status}"
            );
            assert_eq!(
                words(pql_answer(came(status, None))),
                Err(format!("the node answered {status} and said nothing")),
                "{status}"
            );
            // The same words as a get of bytes, for the same answer.
            assert_eq!(
                words(pql_answer(came(status, Some(Body::Bytes(record.clone()))))),
                words(bytes_answer(came(
                    status,
                    Some(Body::Bytes(record.clone()))
                ))),
                "{status}"
            );
        }
        // A 2xx is the answer: its bytes, as they came.
        for status in [200, 201, 299] {
            assert_eq!(
                words(pql_answer(came(status, Some(Body::Bytes(record.clone()))))),
                Ok(record.clone()),
                "{status}"
            );
        }
    }

    /// THE FAULT: a body that did not come as bytes handed back as the
    /// bytes of the answer (the words of a page, JSON's text): the plugin
    /// would unpack text as a record. Only bytes that came as bytes are an
    /// answer to a prepared query; none of them is an answer too (a packed
    /// list with no entry is no bytes at all), and no body is not.
    #[test]
    fn only_a_body_that_came_as_bytes_answers_a_prepared_query() {
        for body in [
            Some(Body::Text("\u{10}\0\0\0\u{7}".to_string())),
            Some(Body::Json("{}".to_string())),
            Some(Body::Graphql("{ a }".to_string())),
            None,
        ] {
            assert_eq!(
                words(pql_answer(came(200, body.clone()))),
                Err(get::WRONG_BODY.to_string()),
                "{body:?}"
            );
        }
        assert_eq!(
            words(pql_answer(came(200, Some(Body::Bytes(Vec::new()))))),
            Ok(Vec::new())
        );
    }

    /// THE FAULT: a ticket taken from an answer that is not 2xx (the node's
    /// refusal, if it parses and has a `ticket`), or a ticket that holds
    /// the visitor's session token handed on.
    #[test]
    fn a_ticket_is_taken_only_from_an_answer_of_status_2xx() {
        let ticket = r#"{"ticket":"t-17"}"#;
        assert_eq!(
            words(ticket_answer(
                came(200, Some(Body::Json(ticket.to_string()))),
                "session"
            )),
            Ok("t-17".to_string())
        );
        for status in [401, 403, 404, 503] {
            assert_eq!(
                words(ticket_answer(
                    came(status, Some(Body::Json(ticket.to_string()))),
                    "session"
                )),
                Err(format!("the node answered {status}: {ticket}")),
                "{status}"
            );
        }
        assert_eq!(
            words(ticket_answer(
                came(
                    200,
                    Some(Body::Json(r#"{"ticket":"a-session-b"}"#.to_string()))
                ),
                "session"
            )),
            Err("Invalid ws-ticket response: ticket contains session token".to_string())
        );
        assert_eq!(
            words(ticket_answer(
                came(200, Some(Body::Json("{}".to_string()))),
                "session"
            )),
            Err("Invalid ws-ticket response: missing 'ticket'".to_string())
        );
        assert_eq!(
            words(ticket_answer(
                came(200, Some(Body::Bytes(vec![1]))),
                "session"
            )),
            Err("Invalid ws-ticket response: 'body' must be JSON".to_string())
        );
    }

    /// THE FAULT: the failure of a POST's request said as this relay's own
    /// (its code lost, its producer replaced). The `transact` plugin tells
    /// a push the node refused by the CODE of the host's error (500, with
    /// the node's answer as its message): that error is handed on as it
    /// came, by every one of the four.
    #[test]
    fn a_post_that_failed_is_that_failure_with_its_code() {
        let failed = || {
            Err(Error {
                code: 500,
                producer: host::types::types::PluginId {
                    service: "supervisor".to_string(),
                    plugin: "bridge".to_string(),
                },
                message: "the node's answer to the push".to_string(),
            })
        };
        let whole = |error: Error| {
            (
                error.code,
                error.producer.service,
                error.producer.plugin,
                error.message,
            )
        };
        let as_it_came = (
            500,
            "supervisor".to_string(),
            "bridge".to_string(),
            "the node's answer to the push".to_string(),
        );
        assert_eq!(
            post_answer(failed()).map(|_| ()).map_err(whole),
            Err(as_it_came.clone())
        );
        assert_eq!(
            graphql_answer(failed()).map_err(whole),
            Err(as_it_came.clone())
        );
        assert_eq!(pql_answer(failed()).map_err(whole), Err(as_it_came.clone()));
        assert_eq!(
            ticket_answer(failed(), "session").map_err(whole),
            Err(as_it_came)
        );
    }
}

#[allow(warnings)]
mod bindings;
use bindings::*;

mod helpers;
use helpers::*;

mod types;

use bindings::host::auth::api as HostAuth;
use exports::host::http::api::Guest as Api;
use helpers::make_error;
use host::client::api as CallContext;
use host::types::types::{BodyTypes, Error, PostRequest};
use psibase::AccountNumber;
use supervisor::bridge::types::{self as BridgeTypes, HttpRequest};

struct HostHttp;

// A plugin's query goes to its own service and carries the token made for
// that service: the node accepts a token only at the service it names.
fn current_user() -> Option<String> {
    host::accounts::api::get_current_user()
}

fn get_auth_token(service: &str) -> Option<String> {
    HostAuth::get_service_query_token(service, &current_user()?)
}

// Sends a request of `app`'s plugin to `app`'s own service. It carries the
// user's token made for that service: the node accepts a token only at the
// service it names. A token the node refuses is dropped, so that the next
// request makes a new one.
fn send(
    app: &str,
    method: &str,
    endpoint: String,
    first_header: (&str, &str),
    body: Option<BridgeTypes::BodyTypes>,
) -> Result<BridgeTypes::HttpResponse, Error> {
    let auth_token = get_auth_token(app);
    let bearer = auth_token.as_ref().map(|t| format!("Bearer {}", t));
    let headers = match &bearer {
        None => make_headers(&[first_header]),
        Some(bearer) => make_headers(&[first_header, ("Authorization", bearer)]),
    };
    let res = HttpRequest {
        uri: format!("{}/{}", CallContext::get_app_url(app), endpoint),
        method: method.to_string(),
        headers,
        body,
    }
    .send();
    let refused = match &res {
        Ok(res) => res.status == 401,
        Err(e) => e.message.contains("401"),
    };
    if refused && auth_token.is_some() {
        if let Some(user) = current_user() {
            HostAuth::drop_service_query_token(app, &user);
        }
    }
    Ok(res?)
}

fn do_post(
    app: String,
    endpoint: String,
    content: BodyTypes,
) -> Result<BridgeTypes::HttpResponse, Error> {
    let (ty, content) = content.get_content();
    send(&app, "POST", endpoint, ("Content-Type", &ty), Some(content))
}

fn do_get(app: String, endpoint: String) -> Result<BridgeTypes::HttpResponse, Error> {
    send(&app, "GET", endpoint, ("Accept", "application/json"), None)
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
        let res = do_post(CallContext::get_sender(), endpoint, request.body)?;

        // TODO: post should return Option<BodyTypes> because not all posts return a body
        match res.body {
            Some(body) => Ok(body.into()),
            None => Err(make_error("Http response body absent")),
        }
    }

    fn get_json(endpoint: String) -> Result<String, Error> {
        let endpoint = normalize_endpoint(endpoint);
        let res = do_get(CallContext::get_sender(), endpoint)?;

        match res.body {
            Some(BridgeTypes::BodyTypes::Json(body)) => Ok(body),
            _ => Err(make_error("Http response body absent or wrong type")),
        }
    }

    fn get_ws_ticket(service: String, path: String) -> Result<String, Error> {
        let app = assert_active_app_caller("get-ws-ticket@host:http/api");

        AccountNumber::from_exact(&service)
            .map_err(|_| make_error(&format!("Invalid service: {}", service)))?;
        if path.is_empty() || !path.starts_with('/') {
            return Err(make_error("path must be a non-empty absolute path"));
        }

        let Some(token) = get_auth_token("wsauth") else {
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

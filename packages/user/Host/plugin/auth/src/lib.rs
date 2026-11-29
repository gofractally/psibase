#[allow(warnings)]
mod bindings;
use bindings::*;

mod helpers;
use helpers::*;

use exports::host::auth::api::Guest as Api;

use crate::bindings::{
    host::{
        client::api as CallContext,
        db::store::{Bucket, Database, DbMode, StorageDuration},
        types::types::Error,
    },
    supervisor::bridge::{
        intf as Supervisor,
        types::{BodyTypes, Header, HttpRequest},
    },
    transact::plugin::auth as Transact,
};

struct HostAuth;

thread_local! {
    /// True while a service's query token is being made.
    static MAKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

const DB: Database = Database {
    mode: DbMode::NonTransactional,
    duration: StorageDuration::Persistent,
};

fn bucket_id(user: &str) -> String {
    format!("query_tokens-{}", user)
}

fn service_bucket_id(user: &str) -> String {
    format!("service_tokens-{}", user)
}

fn post_to_app(app: &str, endpoint: &str, body: String) -> HttpRequest {
    HttpRequest {
        uri: format!(
            "{}/{}",
            CallContext::get_app_url(app),
            endpoint.trim_start_matches('/')
        ),
        method: "POST".to_string(),
        headers: vec![Header {
            key: "Content-Type".to_string(),
            value: "application/json".to_string(),
        }],
        body: Some(BodyTypes::Json(body)),
    }
}

const COOKIE_MAX_AGE: u64 = 30 * 24 * 60 * 60;
const SET_HOST_COOKIE_PATH: &str = "/common/set-host-cookie";

fn session_cookie_body(value: &str, max_age: u64) -> String {
    format!(
        r#"{{"name": "SESSION", "value": "{}", "maxAge": {}, "httpOnly": true}}"#,
        value, max_age
    )
}

fn set_active_query_token(query_token: &str, app: &str, user: &str) {
    let req = post_to_app(
        app,
        SET_HOST_COOKIE_PATH,
        session_cookie_body(query_token, COOKIE_MAX_AGE),
    );
    Supervisor::send_request(&req, true).unwrap();

    Bucket::new(DB, &bucket_id(user)).set(&app, &psio::to_pssz(&query_token.to_string()));
}

/// Asks the node to retire `token` (gofractally/psibase#2328): from then on
/// it is refused wherever it is presented, so a tab that still holds it
/// stops acting as `user` at once instead of when the token expires. The
/// token is its own authority for this. If the node cannot be reached the
/// token is forgotten here all the same and lives until it expires.
fn retire_token(token: &str) {
    let req = HttpRequest {
        uri: format!("{}/logout", CallContext::get_app_url("transact")),
        method: "POST".to_string(),
        headers: vec![Header {
            key: "Authorization".to_string(),
            value: format!("Bearer {}", token),
        }],
        body: None,
    };
    let _ = Supervisor::send_request(&req, false);
}

fn remove_active_query_token(app: &str, user: &str) {
    // The token this app held for the user is given up, not only dropped.
    if let Some(token) = Bucket::new(DB, &bucket_id(user))
        .get(&app)
        .map(|t| psio::from_pssz::<String>(&t).unwrap())
    {
        retire_token(&token);
    }

    let req = post_to_app(
        app,
        SET_HOST_COOKIE_PATH,
        session_cookie_body("", 0),
    );
    Supervisor::send_request(&req, true).unwrap();

    Bucket::new(DB, &bucket_id(user)).delete(&&app);
}

impl Api for HostAuth {
    fn set_logged_in_user(user: String, app: String) -> Result<(), Error> {
        check_caller(&["host"], "set-logged-in-user@host:auth/api");

        let stored_token = Bucket::new(DB, &bucket_id(&user))
            .get(&app)
            .map(|t| psio::from_pssz::<String>(&t).unwrap());
        let query_token = match stored_token {
            Some(token) => token,
            None => Transact::get_query_token(&app, &user)?,
        };

        set_active_query_token(&query_token, &app, &user);

        Ok(())
    }

    fn log_out_user(user: String, app: String) {
        check_caller(&["host"], "log_out_user@host:auth/api");
        remove_active_query_token(&app, &user);
    }

    fn retire_user_token(user: String, app: String) {
        check_caller(&["host"], "retire-user-token@host:auth/api");
        let bucket = Bucket::new(DB, &bucket_id(&user));
        if let Some(token) = bucket
            .get(&app)
            .map(|t| psio::from_pssz::<String>(&t).unwrap())
        {
            retire_token(&token);
            bucket.delete(&&app);
        }
    }

    fn get_active_query_token(app: String, user: String) -> Option<String> {
        check_caller(
            &["host", "supervisor"],
            "get-active-query-token@host:auth/api",
        );

        Bucket::new(DB, &bucket_id(&user))
            .get(&app)
            .map(|t| psio::from_pssz::<String>(&t).unwrap())
    }

    fn get_service_query_token(service: String, user: String) -> Option<String> {
        check_caller(
            &["host", "supervisor"],
            "get-service-query-token@host:auth/api",
        );

        // Kept apart from the apps the user signed in to: a token made
        // because some plugin queried its service does not make that
        // service an app the user is signed in to.
        let bucket = Bucket::new(DB, &service_bucket_id(&user));
        if let Some(kept) = bucket
            .get(&service)
            .or_else(|| Bucket::new(DB, &bucket_id(&user)).get(&service))
        {
            return Some(psio::from_pssz::<String>(&kept).unwrap());
        }
        // Making a token itself asks the node things (the root domain, the
        // login), through the same path that asks for a token. Those
        // requests need none and go out without one.
        if MAKING.with(|m| m.replace(true)) {
            return None;
        }
        let made = Transact::get_query_token(&service, &user).ok();
        MAKING.with(|m| m.set(false));
        let token = made?;
        bucket.set(&service, &psio::to_pssz(&token));
        Some(token)
    }
}

bindings::export!(HostAuth with_types_in bindings);

#[allow(warnings)]
mod bindings;
use bindings::*;

mod helpers;
use helpers::*;

mod query_token;

use exports::host::auth::api::Guest as Api;

use chrono::Utc;

use crate::bindings::{
    host::{
        client::api as CallContext,
        db::store::{Bucket, Database, DbMode, StorageDuration},
    },
    supervisor::bridge::{
        intf as Supervisor,
        types::{BodyTypes, Header, HttpRequest},
    },
};

struct HostAuth;

const DB: Database = Database {
    mode: DbMode::NonTransactional,
    duration: StorageDuration::Persistent,
};

// The bucket's name, its key (the app) and its value (`psio::to_pssz` of the token's
// String: its UTF-8 bytes) are mirrored by the read-only reader in
// packages/user/Supervisor/ui/src/host/token-reader.ts: change both or neither.
fn bucket_id(user: &str) -> String {
    format!("query_tokens-{}", user)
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

const SET_HOST_COOKIE_PATH: &str = "/common/set-host-cookie";

fn session_cookie_body(value: &str, max_age: i32) -> String {
    format!(
        r#"{{"name": "SESSION", "value": "{}", "maxAge": {}, "httpOnly": true}}"#,
        value, max_age
    )
}

fn remaining_lifetime_now(token: &str) -> i64 {
    query_token::remaining_lifetime(token, Utc::now().timestamp())
        .unwrap_or_else(|e| panic!("Malformed query token: {}", e))
}

fn set_active_query_token(token: &str, app: &str, user: &str) {
    let req = post_to_app(
        app,
        SET_HOST_COOKIE_PATH,
        session_cookie_body(
            token,
            query_token::cookie_max_age(remaining_lifetime_now(token)),
        ),
    );
    Supervisor::send_request(&req, true).unwrap();

    let bucket = Bucket::new(DB, &bucket_id(user));
    let replaced = stored_token(&bucket, app);
    bucket.set(&app, &psio::to_pssz(&token.to_string()));
    if let Some(replaced) = replaced.filter(|replaced| replaced != token) {
        retire_token(&replaced);
    }
}

fn stored_token(bucket: &Bucket, app: &str) -> Option<String> {
    bucket
        .get(app)
        .map(|t| psio::from_pssz::<String>(&t).unwrap())
}

fn live_token(user: &str, app: &str) -> Option<String> {
    let bucket = Bucket::new(DB, &bucket_id(user));
    let token = stored_token(&bucket, app)?;
    if !query_token::remaining_lifetime(&token, Utc::now().timestamp()).is_ok_and(|r| r > 0) {
        bucket.delete(&app);
        return None;
    }
    Some(token)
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

    let req = post_to_app(app, SET_HOST_COOKIE_PATH, session_cookie_body("", 0));
    Supervisor::send_request(&req, true).unwrap();

    Bucket::new(DB, &bucket_id(user)).delete(&&app);
}

impl Api for HostAuth {
    fn set_session(user: String, app: String, token: String) {
        check_caller(&["host"], "set-session@host:auth/api");
        set_active_query_token(&token, &app, &user);
    }

    fn clear_session(user: String, app: String) {
        check_caller(&["host"], "clear-session@host:auth/api");
        remove_active_query_token(&app, &user);
    }

    fn retire_user_token(user: String, app: String) {
        check_caller(&["host"], "retire-user-token@host:auth/api");
        let bucket = Bucket::new(DB, &bucket_id(&user));
        if let Some(token) = stored_token(&bucket, &app) {
            retire_token(&token);
            bucket.delete(&&app);
        }
    }

    fn get_active_query_token(app: String, user: String) -> Option<String> {
        check_caller(
            &["host", "supervisor"],
            "get-active-query-token@host:auth/api",
        );
        live_token(&user, &app)
    }

    fn get_recent_query_token(app: String, user: String) -> Option<String> {
        check_caller(&["host"], "get-recent-query-token@host:auth/api");
        live_token(&user, &app)
            .filter(|token| query_token::is_recent(token, Utc::now().timestamp()) == Ok(true))
    }
}

bindings::export!(HostAuth with_types_in bindings);

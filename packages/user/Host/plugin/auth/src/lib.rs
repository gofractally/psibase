#[allow(warnings)]
mod bindings;
use bindings::*;

mod helpers;
use helpers::*;

mod query_token;

use exports::host::auth::api::Guest as Api;

use chrono::Utc;
use psibase::fracpack::{Pack, Unpack};

use crate::bindings::{
    host::{
        accounts::admin as HostAccounts,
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

fn query_tokens_table(user: &str) -> Bucket {
    Bucket::new(DB, &format!("query_tokens-{}", user))
}

fn get_query_token(user: &str, app: &str) -> Option<String> {
    query_tokens_table(user)
        .get(app)
        .map(|t| String::unpacked(&t).unwrap())
}

fn remaining_lifetime_now(token: &str) -> i64 {
    query_token::remaining_lifetime(token, Utc::now().timestamp())
        .unwrap_or_else(|e| panic!("Malformed query token: {}", e))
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

fn set_auth_cookie(token: &str, app: &str) {
    let req = post_to_app(
        app,
        SET_HOST_COOKIE_PATH,
        session_cookie_body(
            token,
            query_token::cookie_max_age(remaining_lifetime_now(token)),
        ),
    );
    Supervisor::send_request(&req, true).unwrap();
}

fn remove_auth_cookie(app: &str) {
    let req = post_to_app(app, SET_HOST_COOKIE_PATH, session_cookie_body("", 0));
    Supervisor::send_request(&req, true).unwrap();
}

/// Browser-session credentials: query tokens and auth cookies.
/// Host-only (+ supervisor for `get-active-query-token`).
impl Api for HostAuth {
    fn set_session(user: String, app: String, token: String) {
        check_caller(&["host"], "set-session@host:auth/api");
        set_auth_cookie(&token, &app);
        query_tokens_table(&user).set(&app, &token.packed());
    }

    fn forget_token(user: String, app: String) {
        check_caller(&["host"], "forget-token@host:auth/api");
        if HostAccounts::get_current_user(&app).as_ref() == Some(&user) {
            remove_auth_cookie(&app);
        }
        query_tokens_table(&user).delete(&app);
    }

    fn clear_cookie(app: String) {
        check_caller(&["host"], "clear-cookie@host:auth/api");
        remove_auth_cookie(&app);
    }

    fn get_active_query_token(app: String, user: String) -> Option<String> {
        check_caller(
            &["host", "supervisor"],
            "get-active-query-token@host:auth/api",
        );
        let token = get_query_token(&user, &app)?;

        if !query_token::remaining_lifetime(&token, Utc::now().timestamp()).is_ok_and(|r| r > 0) {
            query_tokens_table(&user).delete(&app);
            return None;
        }
        Some(token)
    }
}

bindings::export!(HostAuth with_types_in bindings);

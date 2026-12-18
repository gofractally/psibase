#[allow(warnings)]
mod bindings;
use bindings::*;

mod helpers;
use helpers::*;

mod query_token;
mod session;

use exports::host::auth::api::Guest as Api;

use chrono::Utc;

use crate::bindings::{
    host::{
        client::api as CallContext,
        db::store::{Bucket, Database, DbMode, StorageDuration},
        types::types::{Error, PluginId},
    },
    supervisor::bridge::{
        intf as Supervisor,
        types::{BodyTypes, Header, HttpRequest},
    },
    transact::plugin::auth as Transact,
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

fn make_error(message: &str) -> Error {
    Error {
        code: 0,
        producer: PluginId {
            service: "host".to_string(),
            plugin: "auth".to_string(),
        },
        message: message.to_string(),
    }
}

/// The token stored for `user` in `app`, whatever its state. Only for
/// retiring it: a token that is handed out is read by `usable_token`.
fn stored_token(bucket: &Bucket, app: &str) -> Option<String> {
    bucket
        .get(app)
        .map(|t| psio::from_pssz::<String>(&t).unwrap())
}

/// The token stored for `user` in `app`, if it can still be used. One that
/// has expired is forgotten here (session.rs `read_stored`).
fn usable_token(app: &str, user: &str) -> Option<String> {
    let bucket = Bucket::new(DB, &bucket_id(user));
    session::read_stored(stored_token(&bucket, app), Utc::now().timestamp(), || {
        bucket.delete(app)
    })
}

fn set_active_query_token(planted: &session::Planted, app: &str, user: &str) {
    let req = post_to_app(
        app,
        SET_HOST_COOKIE_PATH,
        session_cookie_body(&planted.token, planted.max_age),
    );
    Supervisor::send_request(&req, true).unwrap();

    Bucket::new(DB, &bucket_id(user)).set(app, &psio::to_pssz(&planted.token));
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
    if let Some(token) = stored_token(&Bucket::new(DB, &bucket_id(user)), app) {
        retire_token(&token);
    }

    let req = post_to_app(app, SET_HOST_COOKIE_PATH, session_cookie_body("", 0));
    Supervisor::send_request(&req, true).unwrap();

    Bucket::new(DB, &bucket_id(user)).delete(&&app);
}

impl Api for HostAuth {
    fn set_logged_in_user(user: String, app: String) -> Result<(), Error> {
        check_caller(&["host"], "set-logged-in-user@host:auth/api");

        // A stored token that has expired is forgotten and a new one is
        // minted: it is never planted again (session.rs `for_sign_in`).
        let bucket = Bucket::new(DB, &bucket_id(&user));
        let planted = session::for_sign_in(
            stored_token(&bucket, &app),
            Utc::now().timestamp(),
            || bucket.delete(&app),
            || Transact::get_query_token(&app, &user),
        )
        .map_err(|e| match e {
            session::SignInError::Mint(e) => e,
            session::SignInError::Unusable => {
                make_error("The session the node gave has already expired")
            }
        })?;

        set_active_query_token(&planted, &app, &user);

        Ok(())
    }

    fn log_out_user(user: String, app: String) {
        check_caller(&["host"], "log_out_user@host:auth/api");
        remove_active_query_token(&app, &user);
    }

    fn retire_user_token(user: String, app: String) {
        check_caller(&["host"], "retire-user-token@host:auth/api");
        let bucket = Bucket::new(DB, &bucket_id(&user));
        if let Some(token) = stored_token(&bucket, &app) {
            retire_token(&token);
            bucket.delete(&app);
        }
    }

    fn get_active_query_token(app: String, user: String) -> Option<String> {
        check_caller(
            &["host", "supervisor"],
            "get-active-query-token@host:auth/api",
        );

        usable_token(&app, &user)
    }
}

bindings::export!(HostAuth with_types_in bindings);

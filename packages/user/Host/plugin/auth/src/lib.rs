use psibase_plugin_workspace_hack as _;

#[allow(warnings)]
mod bindings;
use bindings::*;

mod cookie;
mod helpers;
use helpers::*;

use exports::host::auth::api::Guest as Api;

use crate::bindings::{
    host::{
        client::api as CallContext,
        db::store::{Bucket, Database, DbMode, StorageDuration},
        types::types::{Error, PluginId},
    },
    supervisor::bridge::{
        intf as Supervisor,
        types::{BodyTypes, Error as BridgeError, Header, HttpRequest, HttpResponse},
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

/// A POST of `json` to `uri` with the browser's credentials, as the
/// supervisor answers it.
fn post_json(uri: &str, json: &str) -> Result<HttpResponse, BridgeError> {
    let req = HttpRequest {
        uri: uri.to_string(),
        method: "POST".to_string(),
        headers: vec![Header {
            key: "Content-Type".to_string(),
            value: "application/json".to_string(),
        }],
        body: Some(BodyTypes::Json(json.to_string())),
    };
    Supervisor::send_request(&req, true)
}

/// This plugin's own failures: the code is the place in this list.
const COOKIE_NOT_SET: u32 = 0;
const COOKIE_NOT_CLEARED: u32 = 1;

/// A failure of this plugin's own, with its code and its words.
fn own_error(code: u32, message: String) -> Error {
    Error {
        code,
        producer: PluginId {
            service: "host".to_string(),
            plugin: "auth".to_string(),
        },
        message,
    }
}

/// The supervisor and this plugin's store, as `cookie` asks for them.
struct Bridge;

impl cookie::Node for Bridge {
    type Failed = Error;

    fn app_url(&mut self, app: &str) -> String {
        CallContext::get_app_url(app)
    }

    fn post(&mut self, uri: &str, json: &str) -> Result<u32, Error> {
        post_json(uri, json)
            .map(|answer| answer.status)
            .map_err(|failed| Error {
                code: failed.code,
                producer: PluginId {
                    service: failed.producer.service,
                    plugin: failed.producer.plugin,
                },
                message: failed.message,
            })
    }

    fn kept(&mut self, user: &str, app: &str) -> Option<String> {
        Bucket::new(DB, &bucket_id(user))
            .get(app)
            .map(|t| psio::from_pssz::<String>(&t).unwrap())
    }

    fn keep(&mut self, user: &str, app: &str, token: &str) {
        Bucket::new(DB, &bucket_id(user)).set(app, &psio::to_pssz(&token.to_string()));
    }

    fn forget(&mut self, user: &str, app: &str) {
        Bucket::new(DB, &bucket_id(user)).delete(app);
    }

    fn not_set(&mut self, words: String) -> Error {
        own_error(COOKIE_NOT_SET, words)
    }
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

impl cookie::Clearing for Bridge {
    fn retire(&mut self, token: &str) {
        retire_token(token);
    }

    fn not_cleared(&mut self, words: String) -> Error {
        own_error(COOKIE_NOT_CLEARED, words)
    }
}

impl Api for HostAuth {
    fn set_session(user: String, app: String, token: String) -> Result<bool, Error> {
        check_caller(&["host"], "set-session@host:auth/api");
        cookie::set_session(&mut Bridge, &user, &app, &token)
    }

    fn clear_session(user: String, app: String) -> Result<(), Error> {
        check_caller(&["host"], "clear-session@host:auth/api");
        cookie::clear_session(&mut Bridge, &user, &app)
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

    fn forget_passed_over(user: String, app: String, token: String) -> bool {
        check_caller(&["host"], "forget-passed-over@host:auth/api");
        cookie::give_up(&mut Bridge, &user, &app, &token)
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
}

bindings::export!(HostAuth with_types_in bindings);

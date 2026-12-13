//! `made_me(id)`: whether an invite made THE SIGNED-IN ACCOUNT, against the
//! plugin itself with the host played here. No browser, no node, no chain.
//!
//! The host answers the query as the invite service does
//! (packages/user/Invite/query-service, `made`): `true` only where the
//! account the query names is the one whose session the host asks with (who
//! is signed in) and the invite made it; `false` to everything else.
#![cfg(not(target_arch = "wasm32"))]

use invite_client_plugin::__dispatcher as plugin;
use psibase_client_plugin::envelope::{Envelope, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::{self, testing as broker};

/// The invite 7 made `newcomer`.
const MADE: (u32, &str) = (7, "newcomer");

struct Host {
    /// Whose session the host's queries carry: who is signed in ("": nobody).
    session: String,
    /// The queries the plugin had the host make of its service.
    queries: Vec<String>,
    next: u64,
}

impl Host {
    fn start(user: &str) -> Host {
        broker::reset();
        let mut host = Host {
            session: user.to_string(),
            queries: Vec::new(),
            next: 10,
        };
        broker::login(plugin, user, "invite", "c0ffee");
        host.serve(None);
        host
    }

    /// The invite service's answer to `query`, asked with `self.session`.
    fn answer_query(&mut self, query: &str) -> String {
        self.queries.push(query.to_string());
        let (id, account) = MADE;
        let asked = format!(r#"made(id: {id}, account: "{account}")"#);
        let made = query.contains(&asked) && self.session == account;
        format!(r#"{{"data":{{"made":{made}}}}}"#)
    }

    fn serve(&mut self, request: Option<u64>) -> Option<Envelope> {
        let mut reply = None;
        for _ in 0..2000 {
            let out = broker::sent();
            if out.is_empty() {
                return reply;
            }
            for envelope in out {
                if request.is_some() && envelope.in_reply_to == request {
                    reply = Some(envelope);
                    continue;
                }
                if envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                // Nothing is asked of another app's plugin, and of the host only a query
                // (which the host makes of the invite service with the signed-in account's session).
                assert_eq!(
                    envelope.to, HOST,
                    "the plugin sent a request to {}",
                    envelope.to
                );
                assert_eq!(
                    envelope.method, "query",
                    "the plugin asked the host for {}",
                    envelope.method
                );
                let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                let query = String::from_utf8(a.request.body).unwrap();
                let answer = self.answer_query(&query).into_bytes();
                broker::reply(plugin, envelope.request, OK, psio::to_pssz(&answer));
            }
        }
        panic!("the plugin never came to rest");
    }

    /// `made_me(id)` called from `from`, for a page of `origin`.
    fn made_me(&mut self, origin: &str, from: &str, id: u32) -> Result<bool, String> {
        self.next += 1;
        let request = self.next;
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                request,
                from: from.to_string(),
                origin: Some(origin.to_string()),
                method: "made_me".to_string(),
                body: psio::to_pssz(&(id,)),
                ..Envelope::default()
            },
            plugin,
        );
        let reply = self.serve(Some(request)).expect("an answer");
        if reply.method == OK {
            Ok(psio::from_pssz(&reply.body).unwrap())
        } else {
            Err(psio::from_pssz::<String>(&reply.body).unwrap())
        }
    }
}

/// Fault caught: the method is kept to the invite app's own view, or does
/// not read the service's answer, so no welcome is ever told `true`.
#[test]
fn made_me_is_true_for_the_account_the_invite_made() {
    let mut host = Host::start("newcomer");
    // Asked by the dock as the invite app's view, and by another app's plugin for its page.
    assert_eq!(host.made_me("invite", "invite/view", 7), Ok(true));
    assert_eq!(host.made_me("profiles", "profiles", 7), Ok(true));
    // Another invite did not make it.
    assert_eq!(host.made_me("profiles", "profiles", 8), Ok(false));
}

/// Fault caught: the account asked about is taken from somewhere other than
/// who is signed in (an argument, a fixed or remembered name), so an account
/// is answered about another.
#[test]
fn made_me_asks_about_the_signed_in_account_and_no_other() {
    let mut host = Host::start("somebody");
    assert_eq!(host.made_me("profiles", "profiles", 7), Ok(false));
    // The one query made names the signed-in account, by the id asked for.
    assert_eq!(
        host.queries,
        [r#"query { made(id: 7, account: "somebody") }"#]
    );
    // (And the interface takes an id and nothing else: a second value is no account to ask about.)
    let mut host = Host::start("somebody");
    host.next += 1;
    let request = host.next;
    rt::deliver(
        Envelope {
            instance: rt::instance(),
            request,
            from: "profiles".to_string(),
            origin: Some("profiles".to_string()),
            method: "made_me".to_string(),
            body: psio::to_pssz(&(7u32, "newcomer".to_string())),
            ..Envelope::default()
        },
        plugin,
    );
    let _ = host.serve(Some(request));
    assert!(
        host.queries.iter().all(|query| !query.contains("newcomer")),
        "{:?}",
        host.queries
    );
}

/// Fault caught: nobody signed in is asked about all the same (with an empty
/// or made-up name), or the answer is a failure instead of `false`.
#[test]
fn made_me_is_false_signed_out_and_asks_nothing() {
    let mut host = Host::start("");
    assert_eq!(host.made_me("profiles", "profiles", 7), Ok(false));
    assert!(host.queries.is_empty(), "{:?}", host.queries);
}

//! AN INVITE'S FAVOR AS THE PLUGIN HANDS IT ON, against the plugin itself
//! with the host played here: the query it has the host make of the
//! invite service, and what it gives its view of the answer. No browser,
//! no node, no chain.
//!
//! What is held: the favor is THE BARE NUMBER OF STEPS the invite's record
//! holds, in digits as the query says them, and NOTHING where that number
//! is 0. It is not written as an amount: no decimal point, no unit's
//! letters. The unit, its places, its letters and how a person reads an
//! amount of it are the `favor` service's own; this plugin holds no rule
//! of it and asks the query for none of it.
//!
//! The host answers as a query service does: only the members the query
//! asks for, and it has no other member to give. A plugin that asks for a
//! decimal of the favor or for a unit's letters asks for what is not there.
#![cfg(not(target_arch = "wasm32"))]

use invite_client_plugin::__dispatcher as plugin;
use invite_client_plugin::api::Invite;
use psibase_client_plugin::envelope::{Envelope, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::store::Store;

/// The inviter signed in: under a readable name and under a hashed one.
const INVITERS: [&str; 2] = ["alice", "abcdefghijklmnopqrstuvwx"];

/// A used invite's favor as the invite service's query gives it:
/// `favorUnits`, the bare number of steps its record holds, in digits.
#[derive(Clone, Copy)]
struct Favor {
    id: u32,
    units: &'static str,
}

const fn favor(id: u32, units: &'static str) -> Favor {
    Favor { id, units }
}

struct Host {
    store: Store,
    rows: Vec<Favor>,
    next: u64,
}

impl Host {
    fn start(user: &str, rows: &[Favor]) -> Host {
        broker::reset();
        let mut host = Host {
            store: Store::default(),
            rows: rows.to_vec(),
            next: 10,
        };
        broker::login(plugin, user, "invite", "c0ffee");
        host.serve(None);
        host
    }

    /// The invite service's answer to `giftInvites`: of every row, the
    /// members the query names and no other. Each invite gave 100 of fuel
    /// and 100 as a gift, whatever favor came of it.
    fn answer_query(&self, query: &str) -> String {
        let asked = query
            .split_once(") {")
            .and_then(|(_, members)| members.split_once('}'))
            .map(|(members, _)| members.split_whitespace().collect::<Vec<_>>())
            .unwrap_or_else(|| panic!("not a query of the invites: {query}"));
        let rows: Vec<serde_json::Value> = self
            .rows
            .iter()
            .map(|row| {
                let all = serde_json::json!({
                    "id": row.id,
                    "address": format!("a{}", row.id),
                    "fuel": "100.0000",
                    "fuelUnits": "1000000",
                    "gift": "100.0000",
                    "giftUnits": "1000000",
                    "label": "psi",
                    "favorUnits": row.units,
                    "state": "used",
                    "account": "bob",
                    "expires": 1_797_000_000 + row.id,
                    "reclaimable": false,
                });
                let mut answered = serde_json::Map::new();
                for member in &asked {
                    let value = all
                        .get(*member)
                        .unwrap_or_else(|| panic!("the query has no member {member}"));
                    answered.insert(member.to_string(), value.clone());
                }
                serde_json::Value::Object(answered)
            })
            .collect();
        serde_json::json!({ "data": { "giftInvites": rows } }).to_string()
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
                assert_eq!(envelope.to, HOST, "a request to {}", envelope.to);
                let body = match envelope.method.as_str() {
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.get(&a.table, &a.key))
                    }
                    "table_range" => {
                        let a: args::table_range = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.range(&a.table, &a.page).unwrap())
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.apply(&a.writes))
                    }
                    "query" => {
                        let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                        let query = String::from_utf8(a.request.body).unwrap();
                        psio::to_pssz(&self.answer_query(&query).into_bytes())
                    }
                    other => panic!("the plugin asked the host for {other}"),
                };
                broker::reply(plugin, envelope.request, OK, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    /// The list as the invite app's own view is given it.
    fn invites(&mut self) -> Result<Vec<Invite>, String> {
        self.next += 1;
        let request = self.next;
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                request,
                from: "invite/view".to_string(),
                origin: Some("invite".to_string()),
                method: "invites".to_string(),
                body: psio::to_pssz(&()),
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

    /// The favor of the invite `id`, as the view is given it.
    fn said(&mut self, id: u32) -> String {
        self.invites()
            .unwrap()
            .into_iter()
            .find(|invite| invite.id == id)
            .expect("the invite is listed")
            .favor
    }
}

/// 100 psi of fuel and 100 psi as a gift, of which the record holds a
/// favor of 2,000,000 steps: the view is given those digits and no more.
/// An invite whose record holds no favor (a host's sign-up; any invite of
/// a network with no `favor` service) gives the view NOTHING, so that
/// nothing is said of favor.
/// (The faults: the steps written as a decimal of any places, "200.0000"
/// or "200.00"; a unit's letters put to them; the steps taken from what
/// the invite gave and not from its favor, so that an invite with no
/// favor reads as one of 2000000; no favor handed on as "0", which a view
/// would have to know to leave out.)
#[test]
fn an_invites_favor_is_handed_on_as_the_bare_steps_of_its_record() {
    for inviter in INVITERS {
        let mut host = Host::start(
            inviter,
            &[
                favor(1, "2000000"),
                favor(2, "12345"),
                favor(3, "15000"),
                // No favor on record.
                favor(4, "0"),
            ],
        );
        assert_eq!(host.said(1), "2000000", "{inviter}");
        assert_eq!(host.said(2), "12345", "{inviter}");
        // No digit is cut and none is added.
        assert_eq!(host.said(3), "15000", "{inviter}");
        assert_eq!(host.said(4), "", "{inviter}");
    }
}

/// An answer that is no number of steps is a failure, in words, and no
/// guess.
/// (The faults: steps that are no number taken for none, or handed on as
/// they are.)
#[test]
fn a_favor_that_is_no_number_is_a_failure_and_no_guess() {
    for units in ["200.0000", "", "-1", "2000000 PSI"] {
        let mut host = Host::start("alice", &[favor(1, units)]);
        assert_eq!(
            host.invites(),
            Err("the invite service's answer: a favor that is not a number".to_string()),
            "{units:?}"
        );
    }
}

//! AN INVITE'S FAVOR AS A PERSON READS IT, against the plugin itself with
//! the host played here: the query it has the host make of the invite
//! service, and what it gives its view of the answer. No browser, no node,
//! no chain.
//!
//! What is held: the favor is written by Favor's one rule (favor-core's
//! `written`: at least two decimal places where the unit has two or more,
//! and no trailing zeros beyond), from the whole number of steps and the
//! unit's letters the query says; it is not the query's decimal handed on,
//! and not that decimal with its zeros cut, which is how a token amount is
//! said. The unit is the one the query names, whatever it is: the plugin
//! names none.
//!
//! The host answers as a query service does: only the members the query
//! asks for. A plugin that does not ask for the steps has none to write.
#![cfg(not(target_arch = "wasm32"))]

use invite_client_plugin::__dispatcher as plugin;
use invite_client_plugin::api::Invite;
use psibase_client_plugin::envelope::{Envelope, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::store::Store;

/// The inviter signed in: under a readable name and under a hashed one.
const INVITERS: [&str; 2] = ["alice", "abcdefghijklmnopqrstuvwx"];

/// A used invite's favor as the invite service's query gives it: `favor`
/// (the decimal with all of the unit's places), `favorUnits` (the whole
/// number of the unit's smallest steps) and `favorSymbol` (its letters).
#[derive(Clone, Copy)]
struct Favor {
    id: u32,
    decimal: &'static str,
    units: &'static str,
    letters: &'static str,
}

const fn favor(
    id: u32,
    decimal: &'static str,
    units: &'static str,
    letters: &'static str,
) -> Favor {
    Favor {
        id,
        decimal,
        units,
        letters,
    }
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
                    "favor": row.decimal,
                    "favorUnits": row.units,
                    "favorSymbol": row.letters,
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
                    "table_scan" => {
                        let a: args::table_scan = psio::from_pssz(&envelope.body).unwrap();
                        self.store.scan_packed(&a.table, &a.page).unwrap()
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

    /// (favor, favor_symbol) of the invite `id`, as the view is given them.
    fn said(&mut self, id: u32) -> (String, String) {
        let invite = self
            .invites()
            .unwrap()
            .into_iter()
            .find(|invite| invite.id == id)
            .expect("the invite is listed");
        (invite.favor, invite.favor_symbol)
    }
}

fn is(favor: &str, letters: &str) -> (String, String) {
    (favor.to_string(), letters.to_string())
}

/// 100 PSI of fuel and 100 PSI as a gift: a favor of 2,000,000 steps of
/// `PSI`, which the query writes with all four places and a person reads
/// with two.
/// (The faults: the query's decimal handed on as it is, "200.0000"; that
/// decimal with its zeros cut as a token amount's are, "200"; the steps
/// taken from what the invite gave and not from its favor, so that a host's
/// invite reads as a favor of 200; nothing written as anything but the
/// rule's "0.00".)
#[test]
fn an_invites_favor_is_written_by_favors_one_rule() {
    for inviter in INVITERS {
        let mut host = Host::start(
            inviter,
            &[
                favor(1, "200.0000", "2000000", "PSI"),
                favor(2, "1.2345", "12345", "PSI"),
                favor(3, "1.5000", "15000", "PSI"),
                // A host's sign-up: no favor came of it.
                favor(4, "0.0000", "0", "PSI"),
            ],
        );
        assert_eq!(host.said(1), is("200.00", "PSI"), "{inviter}");
        // Every digit that is no trailing zero is kept.
        assert_eq!(host.said(2), is("1.2345", "PSI"), "{inviter}");
        // No zeros beyond the two places.
        assert_eq!(host.said(3), is("1.50", "PSI"), "{inviter}");
        assert_eq!(host.said(4), is("0.00", "PSI"), "{inviter}");
    }
}

/// The unit is the one the query names: its places and its letters are its
/// row's in Favor's table, found by the letters. The same path with units
/// of other places than `PSI`'s 4: 8 (`BTC`), 2 (`USD`) and none (`JPY`).
/// (The faults: the unit named in the plugin, `PSI` or its 4 places, so
/// that 100,000 steps of `BTC` read "10.00" and 7 yen "0.0007"; the letters
/// written by the plugin and not taken from the answer.)
#[test]
fn the_favor_is_written_in_the_unit_the_query_names() {
    for inviter in INVITERS {
        let mut host = Host::start(
            inviter,
            &[
                favor(1, "0.00100000", "100000", "BTC"),
                favor(2, "19.50", "1950", "USD"),
                favor(3, "7", "7", "JPY"),
            ],
        );
        assert_eq!(host.said(1), is("0.001", "BTC"), "{inviter}");
        assert_eq!(host.said(2), is("19.50", "USD"), "{inviter}");
        assert_eq!(host.said(3), is("7", "JPY"), "{inviter}");
    }
}

/// An answer the rule cannot write is a failure, in words, and no guess:
/// letters that are no unit of Favor's, and steps that are no number.
/// (The faults: a unit that is not known taken for `PSI`, or its decimal
/// handed on; steps that are no number taken for none.)
#[test]
fn a_favor_that_cannot_be_written_is_a_failure_and_no_guess() {
    let mut host = Host::start("alice", &[favor(1, "200.0000", "2000000", "XYZ")]);
    assert_eq!(
        host.invites(),
        Err("the invite service's answer: a favor in a unit that is none of Favor's".to_string())
    );

    let mut host = Host::start("alice", &[favor(1, "200.0000", "200.0000", "PSI")]);
    assert_eq!(
        host.invites(),
        Err("the invite service's answer: a favor that is not a number".to_string())
    );
}

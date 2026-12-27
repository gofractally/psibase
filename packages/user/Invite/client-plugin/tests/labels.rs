//! WHO AN INVITE IS FOR, and "Add to contacts", against the plugin itself
//! with the host played here: the tables it keeps on the device, the
//! queries it has the host make, and what it asks of the Contacts app's
//! plugin. No browser, no node, no chain.
//!
//! What is held: a label is in the device's table and in nothing that is
//! sent; it follows its invite (shown while the invite is open, used or
//! ran out; gone when the invite is cancelled or gone); the contact is
//! added by Contacts, for the account THE CHAIN says the invite made, and
//! this plugin remembers only Contacts' word.
#![cfg(not(target_arch = "wasm32"))]

use invite_client_plugin::__dispatcher as plugin;
use invite_client_plugin::api::Invite;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::store::Store;

const VIEW: &str = "invite/view";

/// An invite as the invite service's query gives it: (id, state, the account it made).
type Row = (u32, &'static str, &'static str);

struct Host {
    store: Store,
    rows: Vec<Row>,
    /// The queries the plugin had the host make of its service.
    queries: Vec<String>,
    /// What Contacts' plugin was asked: (account, nickname, back).
    suggested: Vec<(String, String, String)>,
    /// What Contacts' plugin answers: true, or a failure in its words.
    contacts: Result<bool, String>,
    /// Every body the plugin sent anywhere but to the device's tables, as text where it is one.
    sent: Vec<String>,
    next: u64,
}

impl Host {
    fn start(user: &str, store: Store, rows: Vec<Row>) -> Host {
        broker::reset();
        let mut host = Host {
            store,
            rows,
            queries: Vec::new(),
            suggested: Vec::new(),
            contacts: Ok(true),
            sent: Vec::new(),
            next: 10,
        };
        broker::login(plugin, user, "invite", "c0ffee");
        host.serve(None);
        host
    }

    fn answer_query(&mut self, query: &str) -> String {
        self.queries.push(query.to_string());
        let rows: Vec<String> = self
            .rows
            .iter()
            .map(|(id, state, account)| {
                format!(
                    r#"{{"id":{id},"address":"a{id}","fuel":"100.0000","gift":"100.0000","label":"psi","favor":"200.0000","favorUnits":"2000000","favorSymbol":"PSI","state":"{state}","account":"{account}","expires":{},"reclaimable":false}}"#,
                    1_797_000_000 + id
                )
            })
            .collect();
        format!(r#"{{"data":{{"giftInvites":[{}]}}}}"#, rows.join(","))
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
                if envelope.to == "contacts" {
                    assert_eq!(envelope.method, "suggest");
                    self.sent
                        .push(String::from_utf8_lossy(&envelope.body).into_owned());
                    let (account, nickname, back) =
                        psio::from_pssz::<(String, String, String)>(&envelope.body).unwrap();
                    self.suggested.push((account, nickname, back));
                    match &self.contacts {
                        Ok(added) => {
                            broker::reply(plugin, envelope.request, OK, psio::to_pssz(added))
                        }
                        Err(failure) => {
                            broker::reply(plugin, envelope.request, ERROR, psio::to_pssz(failure))
                        }
                    }
                    continue;
                }
                assert_eq!(
                    envelope.to, HOST,
                    "the plugin sent a request to {}",
                    envelope.to
                );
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
                        self.sent.push(query.clone());
                        psio::to_pssz(&self.answer_query(&query).into_bytes())
                    }
                    other => panic!("the plugin asked the host for {other}"),
                };
                broker::reply(plugin, envelope.request, OK, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    fn call_on(
        &mut self,
        origin: &str,
        from: &str,
        method: &str,
        body: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        self.next += 1;
        let request = self.next;
        let envelope = Envelope {
            instance: rt::instance(),
            request,
            from: from.to_string(),
            origin: Some(origin.to_string()),
            method: method.to_string(),
            body,
            ..Envelope::default()
        };
        rt::deliver(envelope, plugin);
        let reply = self.serve(Some(request)).expect("an answer");
        if reply.method == OK {
            Ok(reply.body)
        } else {
            Err(psio::from_pssz::<String>(&reply.body).unwrap())
        }
    }

    fn view(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.call_on("invite", VIEW, method, body)
    }

    fn label(&mut self, id: u32, whom: &str) -> Result<(), String> {
        self.view("label", psio::to_pssz(&(id, whom.to_string())))
            .map(|_| ())
    }

    fn invites(&mut self) -> Vec<Invite> {
        psio::from_pssz(&self.view("invites", psio::to_pssz(&())).unwrap()).unwrap()
    }

    /// (whom, in_contacts) of the invite `id`, as the list has it.
    fn noted(&mut self, id: u32) -> (String, bool) {
        let invite = self
            .invites()
            .into_iter()
            .find(|invite| invite.id == id)
            .expect("the invite is listed");
        (invite.whom, invite.in_contacts)
    }

    fn add_contact(&mut self, id: u32) -> Result<bool, String> {
        self.view("add_contact", psio::to_pssz(&(id, "/".to_string())))
            .map(|body| psio::from_pssz(&body).unwrap())
    }
}

#[test]
fn a_label_is_kept_on_the_device_changed_and_removed_and_is_in_nothing_that_is_sent() {
    let mut host = Host::start(
        "alice",
        Store::default(),
        vec![(1, "open", ""), (2, "open", "")],
    );
    assert_eq!(host.noted(1), (String::new(), false));
    host.label(1, "  Mom ").unwrap();
    assert_eq!(host.noted(1), ("Mom".to_string(), false));
    assert_eq!(
        host.noted(2),
        (String::new(), false),
        "another invite has no label"
    );
    assert_eq!(host.store.len("Label"), 1);
    // Changed, refused where it cannot be kept (and then unchanged), removed.
    host.label(1, "Sam from work").unwrap();
    assert_eq!(host.noted(1).0, "Sam from work");
    assert!(host
        .label(1, &"a".repeat(41))
        .unwrap_err()
        .contains("at most 40"));
    assert!(host
        .label(1, "two\nlines")
        .unwrap_err()
        .contains("one line"));
    assert_eq!(host.noted(1).0, "Sam from work");
    host.label(1, "").unwrap();
    assert_eq!(host.noted(1).0, "");
    assert_eq!(host.store.len("Label"), 0, "no label, no row");
    // Only this app's own view sets one.
    assert!(host
        .call_on(
            "shop",
            "shop",
            "label",
            psio::to_pssz(&(1u32, "x".to_string()))
        )
        .is_err());
    assert!(host
        .call_on(
            "shop",
            "shop/view",
            "label",
            psio::to_pssz(&(1u32, "x".to_string()))
        )
        .is_err());
    // NOTHING THAT LEFT THE PLUGIN (its queries of the node) ever carried a label.
    host.label(2, "Zebedee").unwrap();
    host.invites();
    assert!(!host.sent.is_empty());
    assert!(
        host.sent.iter().all(|sent| !sent.contains("Zebedee")
            && !sent.contains("Sam")
            && !sent.contains("Mom")),
        "{:?}",
        host.sent
    );
}

#[test]
fn another_account_on_the_device_and_another_device_have_no_label() {
    let mut host = Host::start("alice", Store::default(), vec![(1, "open", "")]);
    host.label(1, "Mom").unwrap();
    // (The host keeps a plugin's tables per network, account and app: another account's are another store.
    // Supervisor `host/tables.ts`, clpsi `config.rs`. Here: the same invite read over an empty store.)
    let mut other = Host::start("alice", Store::default(), vec![(1, "open", "")]);
    assert_eq!(other.noted(1), (String::new(), false));
}

#[test]
fn a_label_follows_its_invite() {
    let mut host = Host::start(
        "alice",
        Store::default(),
        vec![
            (1, "open", ""),
            (2, "open", ""),
            (3, "open", ""),
            (4, "open", ""),
        ],
    );
    for (id, whom) in [(1, "Mom"), (2, "Sam"), (3, "Ada"), (4, "Lou")] {
        host.label(id, whom).unwrap();
    }
    // Used and ran out: the label is still shown. Cancelled: removed with the invite. Gone from the chain: not kept.
    host.rows = vec![
        (1, "used", "carol"),
        (2, "expired", ""),
        (3, "cancelled", ""),
    ];
    assert_eq!(host.noted(1), ("Mom".to_string(), false));
    assert_eq!(host.noted(2), ("Sam".to_string(), false));
    assert_eq!(host.noted(3), (String::new(), false));
    assert_eq!(host.store.len("Label"), 2);
}

#[test]
fn the_contact_is_added_by_contacts_for_the_account_the_chain_says_and_only_its_word_is_kept() {
    let mut host = Host::start(
        "alice",
        Store::default(),
        vec![(1, "used", "carol"), (2, "open", ""), (3, "used", "dave")],
    );
    host.label(1, "Mom").unwrap();
    // An invite nobody used has nobody to add, and no invite at all has none either.
    assert_eq!(
        host.add_contact(2).unwrap_err(),
        "This invite has not made an account yet."
    );
    assert!(host.add_contact(9).unwrap_err().contains("no such invite"));
    assert!(host.suggested.is_empty());
    // Only this app's own view asks.
    assert!(host
        .call_on(
            "shop",
            "shop",
            "add_contact",
            psio::to_pssz(&(1u32, "/".to_string()))
        )
        .is_err());

    // The person has not decided (on a page of its own): Contacts' refusal goes to the view as it is.
    host.contacts = Err("needs-user: contacts invite-add-1: adding carol to your contacts is yours to decide, in contacts".to_string());
    assert!(host
        .add_contact(1)
        .unwrap_err()
        .starts_with("needs-user: contacts invite-add-1: "));
    assert_eq!(
        host.suggested,
        [("carol".to_string(), "Mom".to_string(), "/".to_string())],
        "the account of the chain, the label as the nickname offered"
    );
    assert_eq!(host.noted(1), ("Mom".to_string(), false));
    // They said no: nothing is known, and it can be asked again.
    host.contacts = Err("declined: you did not add carol to your contacts".to_string());
    assert_eq!(
        host.add_contact(1).unwrap_err(),
        "declined: Nothing was added to your contacts."
    );
    assert_eq!(host.noted(1), ("Mom".to_string(), false));
    // They added it: that word is kept, with the label.
    host.contacts = Ok(true);
    assert_eq!(host.add_contact(1), Ok(true));
    assert_eq!(host.noted(1), ("Mom".to_string(), true));
    // An invite with no label: offered with no nickname, and known as a contact all the same.
    assert_eq!(host.add_contact(3), Ok(true));
    assert_eq!(
        host.suggested.last().unwrap(),
        &("dave".to_string(), String::new(), "/".to_string())
    );
    assert_eq!(host.noted(3), (String::new(), true));
    // The label is changed or removed afterwards: what Contacts said stays known.
    host.label(1, "").unwrap();
    assert_eq!(host.noted(1), (String::new(), true));
    // It is the account the chain names that is known as a contact, not the invite's number.
    host.rows = vec![(1, "used", "erin")];
    assert_eq!(host.noted(1), (String::new(), false));
    // The label went to Contacts' plugin on this device when the person pressed, and to no query.
    assert!(
        host.queries.iter().all(|q| !q.contains("Mom")),
        "{:?}",
        host.queries
    );
}

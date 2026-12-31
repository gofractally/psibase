//! The client plugin with no browser, no terminal and no chain.
//!
//! A HOST IS PLAYED HERE: it delivers requests to the plugin as its own
//! view would, or as another app's plugin would, and answers what the
//! plugin asks of it (a query, a transaction) from a list in memory. So
//! these tests show exactly what the plugin lets each caller do, and what
//! it sends to the chain for each command.

use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::Applied;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::{method, Connection, MethodNumber, Page};
use todo_client_plugin::__dispatcher as plugin;
use todo_client_plugin::api::Item;

/// The account the app is deployed on in these tests. Deliberately not
/// "todo": the plugin must not care what its account is called.
const APP: &str = "my-tasks";

struct Host {
    /// The list the "query service" holds for alice.
    items: Vec<Item>,
    /// The queries the plugin sent.
    queries: Vec<String>,
    /// The actions the plugin had submitted as transactions of its own.
    submitted: Vec<MethodNumber>,
    /// The transaction the app that asks has open, as the host knows it by
    /// who asked; None: it opened none.
    asker_opened: Option<u64>,
    /// The actions it added to a transaction another app opened: (handle, method).
    joined: Vec<(u64, MethodNumber)>,
    /// The events it sent to its views.
    events: Vec<String>,
    next: u64,
}

impl Host {
    /// A host with `user` signed in ("" for nobody).
    fn start(user: &str) -> Host {
        broker::reset();
        let mut host = Host {
            items: Vec::new(),
            queries: Vec::new(),
            submitted: Vec::new(),
            asker_opened: None,
            joined: Vec::new(),
            events: Vec::new(),
            next: 10,
        };
        broker::login(plugin, user, APP, "c0ffee");
        host.serve(None);
        host
    }

    /// Answers what the plugin asks until it asks nothing more. Returns
    /// the plugin's reply to `request`, if it came.
    fn serve(&mut self, request: Option<u64>) -> Option<Envelope> {
        let mut reply = None;
        for _ in 0..200 {
            let sent = broker::sent();
            if sent.is_empty() {
                return reply;
            }
            for envelope in sent {
                if request.is_some() && envelope.in_reply_to == request {
                    reply = Some(envelope);
                    continue;
                }
                // An event: a message to the views that expects no answer.
                if envelope.to != HOST {
                    self.events.push(envelope.method.clone());
                    continue;
                }
                if envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                let body = match envelope.method.as_str() {
                    "query" => {
                        let asked: args::query = psio::from_pssz(&envelope.body).unwrap();
                        self.queries
                            .push(String::from_utf8(asked.request.body).unwrap());
                        let edges: Vec<String> = self
                            .items
                            .iter()
                            .map(|item| format!(r#"{{"node":{{"id":{},"text":"{}","done":{}}},"cursor":"C{}"}}"#, item.id, item.text, item.done, item.id))
                            .collect();
                        let answer = format!(
                            r#"{{"data":{{"items":{{"edges":[{}],"pageInfo":{{"hasNextPage":false,"hasPreviousPage":false}}}}}}}}"#,
                            edges.join(",")
                        );
                        psio::to_pssz(&answer.into_bytes())
                    }
                    "submit" => {
                        let asked: args::submit = psio::from_pssz(&envelope.body).unwrap();
                        self.submitted
                            .extend(asked.actions.into_iter().map(|action| action.method));
                        psio::to_pssz(&Applied {
                            id: Some([0xab; 32]),
                            block: None,
                            answers: None,
                        })
                    }
                    "tx_callers" => psio::to_pssz(&self.asker_opened),
                    "tx_add" => {
                        let asked: args::tx_add = psio::from_pssz(&envelope.body).unwrap();
                        self.joined.extend(
                            asked
                                .actions
                                .into_iter()
                                .map(|action| (asked.handle, action.method)),
                        );
                        Vec::new()
                    }
                    other => panic!("the plugin asked the host for {other}"),
                };
                broker::reply(plugin, envelope.request, OK, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    /// One request, stamped as the host stamps it: who sent it (`from`)
    /// and whose view started it (`origin`). The plugin's answer, or its
    /// refusal in words.
    fn request(
        &mut self,
        from: &str,
        origin: &str,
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
        match reply.method.as_str() {
            OK => Ok(reply.body),
            ERROR => Err(psio::from_pssz::<String>(&reply.body)
                .unwrap_or_else(|_| String::from_utf8_lossy(&reply.body).to_string())),
            other => panic!("answered with {other}"),
        }
    }

    /// A request of the app's OWN view.
    fn view(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.request(&format!("{APP}/view"), APP, method, body)
    }

    /// A request of ANOTHER app's plugin, started by that app's view.
    fn other_app(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.request("shop", "shop", method, body)
    }
}

fn first_page() -> Vec<u8> {
    psio::to_pssz(&(Page::first(20),))
}

fn said(answer: Result<Vec<u8>, String>) -> String {
    psio::from_pssz(&answer.unwrap()).unwrap()
}

#[test]
fn the_apps_own_view_reads_the_signed_in_persons_list() {
    let mut host = Host::start("alice");
    host.items = vec![
        Item {
            id: 1,
            text: "Buy milk".into(),
            done: false,
        },
        Item {
            id: 2,
            text: "Call mum".into(),
            done: true,
        },
    ];

    let page: Connection<Item> =
        psio::from_pssz(&host.view("items", first_page()).unwrap()).unwrap();
    assert_eq!(page.nodes().cloned().collect::<Vec<_>>(), host.items);
    // The query names the signed-in account as the owner, and nobody else:
    // a view has no argument to ask for another account's list with.
    assert_eq!(host.queries.len(), 1);
    assert!(
        host.queries[0].contains(r#"items(owner: "alice", first: 20)"#),
        "{}",
        host.queries[0]
    );
}

#[test]
fn another_app_cannot_read_or_change_the_list() {
    let mut host = Host::start("alice");
    host.items = vec![Item {
        id: 1,
        text: "Buy milk".into(),
        done: false,
    }];

    for (method, body) in [
        ("items", first_page()),
        ("add", psio::to_pssz(&("Buy a yacht".to_string(),))),
        ("done", psio::to_pssz(&(1u32,))),
        ("remove", psio::to_pssz(&(1u32,))),
        ("cmd_list", psio::to_pssz(&())),
    ] {
        let refused = host.other_app(method, body).unwrap_err();
        assert!(
            refused.contains("to-do app's own view"),
            "{method}: {refused}"
        );
    }
    assert!(host.queries.is_empty(), "nothing was read for another app");
    assert!(
        host.submitted.is_empty() && host.joined.is_empty(),
        "nothing was sent for another app"
    );
}

#[test]
fn each_command_sends_one_action_says_what_it_did_and_tells_the_views() {
    let mut host = Host::start("alice");

    assert_eq!(
        said(host.view("add", psio::to_pssz(&("Buy milk".to_string(),)))),
        "Added \"Buy milk\" to your to-do list"
    );
    assert_eq!(
        said(host.view("done", psio::to_pssz(&(1u32,)))),
        "Marked item 1 as done"
    );
    assert_eq!(
        said(host.view("remove", psio::to_pssz(&(1u32,)))),
        "Removed item 1 from your to-do list"
    );

    assert_eq!(
        host.submitted,
        [method!("add"), method!("done"), method!("remove")]
    );
    assert_eq!(host.events, ["changed", "changed", "changed"]);
}

#[test]
fn a_text_that_cannot_be_an_item_is_refused_before_anything_is_sent() {
    let mut host = Host::start("alice");
    let refused = host
        .view("add", psio::to_pssz(&("   ".to_string(),)))
        .unwrap_err();
    assert!(refused.contains("Write what is to be done"), "{refused}");
    assert!(host.submitted.is_empty());
    assert!(host.events.is_empty());
}

#[test]
fn nobody_signed_in_sees_an_empty_list_and_cannot_add() {
    let mut host = Host::start("");
    let page: Connection<Item> =
        psio::from_pssz(&host.view("items", first_page()).unwrap()).unwrap();
    assert!(page.edges.is_empty());
    assert!(
        host.queries.is_empty(),
        "nothing is asked of the node for nobody"
    );

    let refused = host
        .view("add", psio::to_pssz(&("Buy milk".to_string(),)))
        .unwrap_err();
    assert!(refused.contains("sign in first"), "{refused}");
    assert!(host.submitted.is_empty());
}

#[test]
fn another_app_adds_an_item_only_into_its_own_transaction_and_is_told_what_it_added() {
    let mut host = Host::start("alice");

    // The other app's plugin asks with no transaction open: nothing to add to.
    let refused = host
        .other_app(
            "add_to",
            psio::to_pssz(&("Collect the parcel".to_string(),)),
        )
        .unwrap_err();
    assert!(refused.contains("has no transaction open"), "{refused}");
    assert!(host.joined.is_empty());

    // It opened one (7) and asks. It passes no handle: the host knows which
    // transaction this plugin was asked into by who asked.
    host.asker_opened = Some(7);
    let says = said(host.other_app(
        "add_to",
        psio::to_pssz(&("Collect the parcel".to_string(),)),
    ));
    assert_eq!(says, "Add \"Collect the parcel\" to your to-do list");
    assert_eq!(host.joined, [(7, method!("add"))]);
    // Nothing was sent by this plugin: the other app submits, and the host
    // asks the person before it signs.
    assert!(host.submitted.is_empty());

    // A view cannot use the door that is for other apps.
    let refused = host
        .view("add_to", psio::to_pssz(&("x".to_string(),)))
        .unwrap_err();
    assert!(refused.contains("called by that app's plugin"), "{refused}");
}

#[test]
fn the_one_line_commands_print_the_list_and_what_was_done() {
    use psibase_client_plugin::command::Progress;
    let mut host = Host::start("alice");
    host.items = vec![
        Item {
            id: 1,
            text: "Buy milk".into(),
            done: false,
        },
        Item {
            id: 2,
            text: "Call mum".into(),
            done: true,
        },
    ];

    let list: Progress =
        psio::from_pssz(&host.view("cmd_list", psio::to_pssz(&())).unwrap()).unwrap();
    assert_eq!(list.lines, ["  1  [ ] Buy milk", "  2  [x] Call mum"]);
    assert!(list.done);

    let added: Progress = psio::from_pssz(
        &host
            .view("cmd_add", psio::to_pssz(&("Water the plants".to_string(),)))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        added.lines,
        ["Added \"Water the plants\" to your to-do list"]
    );
    assert_eq!(host.submitted, [method!("add")]);

    // The help names the account the app is deployed on, whatever it is.
    let help: Progress =
        psio::from_pssz(&host.view("cmd_help", psio::to_pssz(&())).unwrap()).unwrap();
    assert!(
        help.lines
            .iter()
            .all(|line| line.starts_with("psicl my-tasks")),
        "{:?}",
        help.lines
    );
}

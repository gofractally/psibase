//! The landing page's plugin against a played host: which of the network's
//! apps it says are installed (gofractally/psibase#2438). No node and no
//! broker: the host here answers the one query the plugin makes (of its
//! own service, `www`) from a list of the sites there are.

use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::store::Store;
use psibase_client_plugin::{Connection, Page};
use www_client_plugin::__dispatcher as plugin;
use www_client_plugin::api::{NetworkApp, CANDIDATES};

const VIEW: &str = "www/view";

struct Host {
    store: Store,
    /// The accounts whose site has a front page.
    sites: Vec<String>,
    /// The node refuses queries.
    refuses: bool,
    /// The queries the plugin had the host make.
    queries: Vec<String>,
    next: u64,
}

impl Host {
    fn start(user: &str, sites: &[&str]) -> Host {
        broker::reset();
        let mut host = Host {
            store: Store::default(),
            sites: sites.iter().map(|s| s.to_string()).collect(),
            refuses: false,
            queries: Vec::new(),
            next: 10,
        };
        broker::login(plugin, user, "www", "c0ffee");
        host.serve(None);
        host
    }

    /// `{ a0: installed(account: "ipfs") … }` answered as the service does.
    fn answer(&mut self, query: &str) -> String {
        self.queries.push(query.to_string());
        if self.refuses {
            return r#"{"errors":[{"message":"no"}]}"#.to_string();
        }
        let mut fields = Vec::new();
        for (i, part) in query.split("installed(account: \"").skip(1).enumerate() {
            let account = part.split('"').next().unwrap();
            fields.push(format!(
                r#""a{i}":{}"#,
                self.sites.iter().any(|site| site == account)
            ));
        }
        format!("{{\"data\":{{{}}}}}", fields.join(","))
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
                if envelope.in_reply_to.is_some() || envelope.request == 0 || envelope.to != HOST {
                    continue;
                }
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
                        psio::to_pssz(&self.answer(&query).into_bytes())
                    }
                    // The head's subscription and the like: left open, as a
                    // host that has nothing to say yet leaves them.
                    _ => continue,
                };
                broker::reply(plugin, envelope.request, OK, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    fn call(
        &mut self,
        origin: &str,
        from: &str,
        method: &str,
        body: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        self.next += 1;
        let request = self.next;
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                request,
                from: from.to_string(),
                origin: Some(origin.to_string()),
                method: method.to_string(),
                body,
                ..Envelope::default()
            },
            plugin,
        );
        let reply = self.serve(Some(request)).expect("an answer");
        match reply.method.as_str() {
            OK => Ok(reply.body),
            ERROR => Err(psio::from_pssz::<String>(&reply.body).unwrap()),
            other => panic!("answered with {other}"),
        }
    }

    /// `apps`, as the landing page's own view asks: the accounts, in order.
    fn apps(&mut self) -> Vec<NetworkApp> {
        let body = self
            .call("www", VIEW, "apps", psio::to_pssz(&(Page::first(50),)))
            .unwrap();
        let page: Connection<NetworkApp> = psio::from_pssz(&body).unwrap();
        page.edges.into_iter().map(|edge| edge.node).collect()
    }

    fn names(&mut self) -> Vec<String> {
        self.apps().into_iter().map(|app| app.app).collect()
    }
}

#[test]
fn every_candidate_installed_is_listed_in_order_with_its_name_and_line() {
    let mut host = Host::start(
        "alice",
        &[
            "ipfs", "favor", "contacts", "profiles", "vserver", "cli", "tokens",
        ],
    );
    let apps = host.apps();
    assert_eq!(
        apps.iter().map(|a| a.app.as_str()).collect::<Vec<_>>(),
        ["ipfs", "favor", "contacts", "profiles", "vserver", "cli"]
    );
    assert_eq!(
        apps.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
        [
            "Files",
            "Favor",
            "Contacts",
            "Profile",
            "Resources",
            "Terminal"
        ]
    );
    for app in &apps {
        assert!(
            !app.about.is_empty() && !app.about.contains('\n'),
            "{}: one line saying what it is",
            app.app
        );
    }
    // Nothing in an answer is an address: the page makes it from its own host.
    for app in &apps {
        for text in [&app.app, &app.name, &app.about] {
            assert!(
                !text.contains("://") && !text.contains(".me") && !text.contains("localhost"),
                "{text}"
            );
        }
    }
}

#[test]
fn an_app_that_is_not_installed_is_not_listed() {
    let mut host = Host::start("alice", &["ipfs", "contacts", "profiles"]);
    assert_eq!(host.names(), ["ipfs", "contacts", "profiles"]);
}

// (A test is a thread of its own, as a session is a start of its own: the
// plugin asks once in each.)
#[test]
fn one_app_installed_one_listed() {
    let mut host = Host::start("alice", &["profiles"]);
    assert_eq!(host.names(), ["profiles"]);
}

#[test]
fn none_installed_none_listed() {
    let mut host = Host::start("alice", &[]);
    assert!(host.names().is_empty());
    assert_eq!(host.queries.len(), 1);
}

#[test]
fn only_the_candidates_are_asked_about_in_one_query_once_a_session() {
    let mut host = Host::start("alice", &["ipfs", "tokens", "evil"]);
    assert_eq!(host.names(), ["ipfs"]);
    assert_eq!(host.names(), ["ipfs"]);
    assert_eq!(host.queries.len(), 1, "asked once: {:?}", host.queries);
    let asked: Vec<&str> = host.queries[0]
        .split("account: \"")
        .skip(1)
        .map(|part| part.split('"').next().unwrap())
        .collect();
    assert_eq!(asked, CANDIDATES.to_vec());
}

#[test]
fn nobody_signed_in_none_and_the_network_is_not_asked() {
    let mut host = Host::start("", &["ipfs", "favor", "contacts", "profiles"]);
    assert!(host.apps().is_empty());
    assert!(host.queries.is_empty());
}

#[test]
fn a_refused_query_is_a_failure_and_is_asked_again() {
    let mut host = Host::start("alice", &["ipfs"]);
    host.refuses = true;
    let failed = host.call("www", VIEW, "apps", psio::to_pssz(&(Page::first(50),)));
    assert!(failed.is_err());
    host.refuses = false;
    assert_eq!(host.names(), ["ipfs"]);
    assert_eq!(host.queries.len(), 2);
}

#[test]
fn another_apps_plugin_is_not_answered() {
    let mut host = Host::start("alice", &["ipfs"]);
    let refused = host.call("shop", "shop", "apps", psio::to_pssz(&(Page::first(50),)));
    assert!(refused.unwrap_err().contains("own view"));
    assert!(host.queries.is_empty());
}

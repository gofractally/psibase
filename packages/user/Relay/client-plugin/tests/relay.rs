//! The relay plugin against a played host: no node and no broker. The
//! host here answers the queries the plugin makes of its own service
//! (`relay+1`), and would record a transaction or a request to anything
//! else: the plugin makes neither.

use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::rt::{self, testing as broker};
use relay_client_plugin::__dispatcher as plugin;
use relay_client_plugin::api::{state, Carried};

fn chain(byte: u8) -> String {
    format!("{:02x}", byte).repeat(32)
}
fn here() -> String {
    chain(0xaa)
}
fn there() -> String {
    chain(0xbb)
}
fn third() -> String {
    chain(0xcc)
}

/// A channel this chain holds: (channel, chain, endorsed, endpoints).
type Row = (String, String, bool, Vec<&'static str>);

struct Host {
    channels: Vec<Row>,
    /// (channel, seq) delivered here.
    delivered: Vec<(String, u64)>,
    /// Messages this chain has sent, by chain.
    sent: Vec<(String, u64)>,
    queries: Vec<String>,
    /// Everything the plugin asked the host for besides a query.
    other: Vec<String>,
    next: u64,
}

impl Host {
    fn start(user: &str) -> Host {
        broker::reset();
        let mut host = Host { channels: vec![(chain(0x01), there(), false, vec!["https://there.example/"])], delivered: Vec::new(), sent: Vec::new(), queries: Vec::new(), other: Vec::new(), next: 10 };
        broker::login(plugin, user, "relay", &here());
        host.serve(None);
        host
    }

    /// `relay+1`, played: the fields the plugin asks.
    fn answer_query(&mut self, query: &str) -> String {
        self.queries.push(query.to_string());
        let quoted = |text: &str, name: &str| -> String { text.split_once(name).unwrap().1.split('"').next().unwrap().to_string() };
        let mut fields = Vec::new();
        if query.contains("chainId") {
            fields.push(format!(r#""chainId":"{}""#, here()));
        }
        if query.contains("chains {") {
            let rows: Vec<String> = self
                .channels
                .iter()
                .map(|(channel, chain, endorsed, endpoints)| {
                    format!(r#"{{"channel":"{channel}","chain":"{chain}","endorsed":{endorsed},"endpoints":[{}]}}"#, endpoints.iter().map(|e| format!("\"{e}\"")).collect::<Vec<_>>().join(","))
                })
                .collect();
            fields.push(format!(r#""chains":[{}]"#, rows.join(",")));
        }
        if query.contains("delivered(channel: \"") {
            let (channel, seq) = (quoted(query, "delivered(channel: \""), quoted(query, "seq: \"").parse::<u64>().unwrap());
            fields.push(format!(r#""delivered":{}"#, self.delivered.contains(&(channel, seq))));
        }
        if query.contains("sent(toChain: \"") {
            let to = quoted(query, "sent(toChain: \"");
            fields.push(format!(r#""sent":"{}""#, self.sent.iter().find(|(chain, _)| *chain == to).map_or(0, |(_, count)| *count)));
        }
        assert!(!fields.is_empty(), "a query the played service does not know: {query}");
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
                if envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                let (method, body) = match (envelope.to.as_str(), envelope.method.as_str()) {
                    (HOST, "query") => {
                        let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                        let query = String::from_utf8(a.request.body).unwrap();
                        (OK, psio::to_pssz(&self.answer_query(&query).into_bytes()))
                    }
                    (to, method) => {
                        // Nothing else is this plugin's to ask: no
                        // transaction, no other plugin, no other chain.
                        self.other.push(format!("{to}.{method}"));
                        (ERROR, psio::to_pssz(&"not played".to_string()))
                    }
                };
                broker::reply(plugin, envelope.request, method, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    /// A request of another app's plugin (the bridge's), started at that
    /// app's view.
    fn call(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.next += 1;
        let request = self.next;
        let envelope = Envelope { instance: rt::instance(), request, from: "bridge".to_string(), origin: Some("bridge".to_string()), method: method.to_string(), body, ..Envelope::default() };
        rt::deliver(envelope, plugin);
        let reply = self.serve(Some(request)).expect("an answer");
        if reply.method == OK {
            Ok(reply.body)
        } else {
            Err(psio::from_pssz::<String>(&reply.body).unwrap())
        }
    }

    fn carried(&mut self, from: &str, to: &str, seq: u64) -> Result<Carried, String> {
        self.call("carried", psio::to_pssz(&(from.to_string(), to.to_string(), seq))).map(|bytes| psio::from_pssz(&bytes).unwrap())
    }

    fn carry(&mut self, from: &str, seq: u64) -> Result<(), String> {
        self.call("carry", psio::to_pssz(&(from.to_string(), seq))).map(|_| ())
    }
}

fn said(state: &str) -> Carried {
    Carried { state: state.to_string(), ready_at_block: 0, from_service: String::new(), payload: Vec::new() }
}

/// ON THE RECEIVING CHAIN the plugin says received or not received, by
/// the channel this chain accepts that chain on, and nothing it cannot
/// know: no sender, no payload, no block; never `waiting` or `ready`.
#[test]
fn on_the_receiving_chain_it_says_received_or_not() {
    let mut host = Host::start("alice");
    assert_eq!(host.carried(&there(), &here(), 0), Ok(said(state::NOT_RECEIVED)));
    host.delivered.push((chain(0x01), 0));
    assert_eq!(host.carried(&there(), &here(), 0), Ok(said(state::RECEIVED)));
    assert_eq!(host.carried(&there(), &here(), 1), Ok(said(state::NOT_RECEIVED)));
    // Upper case is the same chain.
    assert_eq!(host.carried(&there().to_uppercase(), &here(), 0), Ok(said(state::RECEIVED)));

    // A second channel of that chain, endorsed: it is the one asked of.
    host.channels.push((chain(0x02), there(), true, vec![]));
    assert_eq!(host.carried(&there(), &here(), 0), Ok(said(state::NOT_RECEIVED)), "delivered on the other channel only");
    host.delivered.push((chain(0x02), 0));
    assert_eq!(host.carried(&there(), &here(), 0), Ok(said(state::RECEIVED)));
    // Two channels and none endorsed: there is none a page can choose.
    host.channels[1].2 = false;
    assert!(host.carried(&there(), &here(), 0).unwrap_err().contains("several channels"));
    // A chain this chain has not registered.
    assert!(host.carried(&third(), &here(), 0).unwrap_err().contains("no channel for that chain"));
    assert_eq!(host.other, Vec::<String>::new(), "the plugin asked only its own service");
}

/// ON THE SENDING CHAIN it says sent or not sent, and not whether the
/// message arrived.
#[test]
fn on_the_sending_chain_it_says_sent_or_not() {
    let mut host = Host::start("alice");
    assert_eq!(host.carried(&here(), &there(), 0), Ok(said(state::NOT_SENT)));
    host.sent.push((there(), 2));
    assert_eq!(host.carried(&here(), &there(), 0), Ok(said(state::SENT)));
    assert_eq!(host.carried(&here(), &there(), 1), Ok(said(state::SENT)));
    assert_eq!(host.carried(&here(), &there(), 2), Ok(said(state::NOT_SENT)));
    // Sending needs no channel: a chain this chain never registered.
    assert_eq!(host.carried(&here(), &third(), 0), Ok(said(state::NOT_SENT)));

    // What it will not answer.
    assert!(host.carried(&there(), &third(), 0).unwrap_err().contains("neither of those chains is this one"));
    assert!(host.carried(&here(), &here(), 0).unwrap_err().contains("from one chain to another"));
    assert!(host.carried("abc", &here(), 0).unwrap_err().contains("64 hex digits"));
    assert_eq!(host.other, Vec::<String>::new());
}

/// `carry` DOES NOT CARRY: it submits nothing and asks nothing but its
/// own service. A message already delivered is not an error. Otherwise
/// it says so in words, with the carrier program's command for the
/// channel: a node of the sending chain as registered, the account, the
/// channel.
#[test]
fn carry_says_what_carries() {
    let mut host = Host::start("alice");
    let why = host.carry(&there(), 3).unwrap_err();
    assert!(why.contains("This page cannot carry a message yet"), "{why}");
    assert!(why.contains(&format!("carry https://there.example/ <the address of this network> --as alice --channel {} --once", chain(0x01))), "{why}");
    host.delivered.push((chain(0x01), 3));
    assert_eq!(host.carry(&there(), 3), Ok(()));
    // A channel with no address stored: the command says what is missing.
    host.channels[0].3.clear();
    assert!(host.carry(&there(), 4).unwrap_err().contains("carry <the address of a node of the sending chain> "));
    assert!(host.carry(&third(), 0).unwrap_err().contains("no channel for that chain"));
    assert_eq!(host.other, Vec::<String>::new(), "no transaction, no other plugin");
    assert!(host.queries.iter().all(|query| query.starts_with("query {")));

    // Nobody signed in: the command leaves the account to the reader.
    let mut host = Host::start("");
    assert!(host.carry(&there(), 0).unwrap_err().contains("--as <your account> "));
}

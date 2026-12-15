//! The plugin with its host, its query service and the wallet's plugin
//! played here: what it asks of the node and when, and a purchase. The
//! payment is ASKED of the wallet (`request_payment`), never built or
//! added by this plugin; one transaction carries the wallet's transfer and
//! the market's one action; while the person has not decided, nothing is
//! added and the wallet's `needs-user` goes up as it said it.

use name_market::ui::NameMarketUi;
use namemarket_client_plugin::__dispatcher as plugin;
use namemarket_client_plugin::api::{offer, Done, Offer};
use namemarket_client_plugin::picture::{self, Held};
use namemarket_client_plugin::queries::{self, Quote, Quoted};
use namemarket_client_plugin::words;
use psibase::UiEvents;
use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::host::{api::args, Applied, Update, PQL};
use psibase_client_plugin::rt::{self, testing as broker};
use tokens_client_api::{Address, Limits, TokenInfo};

/// What the wallet answers a `request_payment`.
#[derive(Clone)]
enum Wallet {
    Pays,
    Declines,
    NeedsUser,
}

/// One `request_payment` as the wallet's plugin received it.
#[derive(Debug, Clone, PartialEq)]
struct Asked {
    tx: u64,
    token: u32,
    amount: String,
    from: Address,
    to: Address,
    memo: String,
    standing: bool,
    back: String,
}

const NEEDS: &str =
    "needs-user: tokens 0123456789abcdef0123456789abcdef: approve this payment in your wallet";

/// The market on the played node: token 3 (PSI, two decimal places), five
/// characters at 25.00. `bob` and `bob1` are accounts.
fn node() -> Held {
    let mut held = Held::default();
    held.apply(NameMarketUi::SaleToken {
        token_id: 3,
        precision: 2,
    });
    held.apply(NameMarketUi::Listed {
        length: 5,
        price: 2500,
        nft_id: 41,
    });
    held.taken("bob");
    held.taken("bob1");
    held
}

/// An answer of the query service's: 0, the data's length, the data, and
/// no field errors.
fn answered<T: psio::pssz::PsszPack<psio::Pssz>>(data: &T) -> Vec<u8> {
    let data = psio::to_pssz(data);
    let mut out = vec![0u8];
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out.extend_from_slice(&psio::to_pssz(&Vec::<String>::new()));
    out
}

struct Host {
    wallet: Wallet,
    node: Held,
    /// The plugin's subscription: its request.
    subscription: Option<u64>,
    subscriptions: u32,
    block: u32,
    /// The compiled queries the plugin sent to the node, in order.
    reads: Vec<Vec<u8>>,
    /// The chain's refusal of the next transaction, once.
    refuse: Option<&'static str>,
    next: u64,
    open: std::collections::BTreeMap<u64, Vec<(String, String, Vec<u8>)>>,
    asked: Vec<Asked>,
    /// Every transaction that was submitted: (service, method, data) of each action.
    submitted: Vec<Vec<(String, String, Vec<u8>)>>,
    dropped: u32,
}

impl Host {
    fn new(user: &str, wallet: Wallet) -> Host {
        broker::reset();
        namemarket_client_plugin::as_new();
        let mut host = Host {
            wallet,
            node: node(),
            subscription: None,
            subscriptions: 0,
            block: 10,
            reads: Vec::new(),
            refuse: None,
            next: 100,
            open: Default::default(),
            asked: Vec::new(),
            submitted: Vec::new(),
            dropped: 0,
        };
        broker::login(plugin, user, "namemarket", "c0ffee");
        host.serve(None);
        host
    }

    /// What the played query service answers a compiled query: the
    /// market's own state as the node has it; of a name, whether it is one
    /// of the node's accounts and what follows.
    fn service(&self, body: &[u8]) -> Vec<u8> {
        if let Some(answer) = picture::answer(&self.node, body, self.block) {
            return answer;
        }
        for name in ["carol", "dave1", "abcdef"] {
            if body == queries::compile(&queries::quote(name)).unwrap() {
                let for_sale = name == "carol";
                return answered(&Quoted {
                    quote: Quote {
                        free: name == "dave1",
                        taken: false,
                        for_sale,
                        problem: if name == "abcdef" {
                            "Free names have at least 4 characters and a digit. Names like this one are sold, and none of this length are on sale now.".to_string()
                        } else {
                            String::new()
                        },
                        price: if for_sale {
                            "25.00".to_string()
                        } else {
                            String::new()
                        },
                        price_units: if for_sale {
                            self.node.lengths[&5].price
                        } else {
                            0
                        },
                        token_id: 3,
                    },
                });
            }
        }
        panic!("the node was asked a query this test does not play");
    }

    /// Answers what the plugin posted until it rests. Returns the reply to
    /// `request`, if it came.
    fn serve(&mut self, request: Option<u64>) -> Option<Result<Vec<u8>, String>> {
        for _ in 0..200 {
            let sent = broker::sent();
            if sent.is_empty() {
                return None;
            }
            for envelope in sent {
                if request.is_some() && envelope.in_reply_to == request {
                    return Some(if envelope.method == OK {
                        Ok(envelope.body)
                    } else {
                        Err(psio::from_pssz::<String>(&envelope.body).unwrap())
                    });
                }
                if envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                let (how, body) = match (envelope.to.as_str(), envelope.method.as_str()) {
                    (HOST, "subscribe") => {
                        let a: args::subscribe = psio::from_pssz(&envelope.body).unwrap();
                        // A compiled query, never text.
                        assert_eq!(a.request.content_type, PQL);
                        self.subscription = Some(envelope.request);
                        self.subscriptions += 1;
                        let update = Update {
                            block: self.block,
                            answer: Some(self.service(&a.request.body)),
                            events: Vec::new(),
                        };
                        (NEXT, psio::to_pssz(&update))
                    }
                    (HOST, "query") => {
                        let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                        assert_eq!(a.request.content_type, PQL);
                        self.reads.push(a.request.body.clone());
                        (OK, psio::to_pssz(&self.service(&a.request.body)))
                    }
                    (HOST, "tx_open") => {
                        self.next += 1;
                        self.open.insert(self.next, Vec::new());
                        (OK, psio::to_pssz(&self.next))
                    }
                    (HOST, "tx_add") => {
                        // The broker's rule: a plugin adds its own service's actions.
                        let a: args::tx_add = psio::from_pssz(&envelope.body).unwrap();
                        self.open.get_mut(&a.handle).expect("an open transaction").extend(
                            a.actions
                                .into_iter()
                                .map(|action| ("namemarket".to_string(), action.method, action.data)),
                        );
                        (OK, Vec::new())
                    }
                    (HOST, "tx_add_allowed") => panic!("the market's plugin said the person allowed an action: it joins nobody's transaction"),
                    (HOST, "tx_submit") => {
                        let a: args::tx_submit = psio::from_pssz(&envelope.body).unwrap();
                        let actions = self.open.remove(&a.handle).expect("an open transaction");
                        match self.refuse.take() {
                            Some(why) => (ERROR, psio::to_pssz(&format!("chain: {why}"))),
                            None => {
                                self.submitted.push(actions);
                                (
                                    OK,
                                    psio::to_pssz(&Applied {
                                        id: "ab12".to_string(),
                                        block: None,
                                    }),
                                )
                            }
                        }
                    }
                    (HOST, "tx_drop") => {
                        let a: args::tx_drop = psio::from_pssz(&envelope.body).unwrap();
                        self.open.remove(&a.handle).expect("an open transaction is dropped");
                        self.dropped += 1;
                        (OK, Vec::new())
                    }
                    ("tokens", "request_payment") => {
                        let (tx, token, amount, from, to, memo, standing, back): (u64, u32, String, Address, Address, String, Option<Limits>, String) =
                            psio::from_pssz(&envelope.body).unwrap();
                        self.asked.push(Asked { tx, token, amount, from, to, memo, standing: standing.is_some(), back });
                        match self.wallet.clone() {
                            Wallet::Pays => {
                                // The wallet's own transfer, added by the wallet.
                                self.open.get_mut(&tx).expect("the transaction this plugin opened").push(("tokens".to_string(), "transfer".to_string(), Vec::new()));
                                (OK, psio::to_pssz(&true))
                            }
                            Wallet::Declines => (OK, psio::to_pssz(&false)),
                            Wallet::NeedsUser => (ERROR, psio::to_pssz(&NEEDS.to_string())),
                        }
                    }
                    ("tokens", "token") => {
                        let (id,): (u32,) = psio::from_pssz(&envelope.body).unwrap();
                        let info = TokenInfo {
                            id,
                            symbol: "psi".to_string(),
                            ..TokenInfo::default()
                        };
                        (OK, psio::to_pssz(&Some(info)))
                    }
                    (to, method) => panic!("the plugin asked {to} for {method}"),
                };
                broker::reply(plugin, envelope.request, how, body);
            }
        }
        panic!("the plugin never rested");
    }

    /// A block with these events of the market's, to the plugin.
    fn block(&mut self, events: Vec<NameMarketUi>) {
        self.block += 1;
        let events = events
            .into_iter()
            .map(|event| {
                // What the service did, done to the node too.
                self.node.apply(event.clone());
                let index = event.ui_event_bit();
                let packed =
                    event_wire::pack(&event_wire::Audience::Public, index, &event.into_data());
                event_wire::unpack(&packed).unwrap().1.to_vec()
            })
            .collect();
        let update = Update {
            block: self.block,
            answer: None,
            events,
        };
        broker::reply(
            plugin,
            self.subscription.expect("a subscription"),
            NEXT,
            psio::to_pssz(&update),
        );
        self.serve(None);
    }

    /// The subscription ends: the connection dropped.
    fn lose(&mut self) {
        broker::reply(
            plugin,
            self.subscription.expect("a subscription"),
            ERROR,
            psio::to_pssz(&"lost: the connection dropped".to_string()),
        );
        self.serve(None);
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
        self.serve(Some(request))
            .expect("the plugin never answered")
    }

    fn view(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.call("namemarket", "namemarket/view", method, body)
    }

    fn offer(&mut self, name: &str) -> Offer {
        let body = self
            .view("offer", psio::to_pssz(&(name.to_string(),)))
            .unwrap();
        psio::from_pssz(&body).unwrap()
    }

    fn buy(&mut self, name: &str, most: u64) -> Result<Done, String> {
        self.view(
            "buy",
            psio::to_pssz(&(name.to_string(), most, "/?resume=1".to_string())),
        )
        .map(|body| psio::from_pssz(&body).unwrap())
    }
}

#[test]
fn one_subscription_of_a_compiled_query_fills_the_picture() {
    let mut host = Host::new("alice", Wallet::Pays);
    assert_eq!(host.subscriptions, 1);
    // The market's state, and selections of it: nothing asked of the node.
    for text in [
        queries::MARKET,
        "query { saleToken }",
        "query { lengths { price } }",
    ] {
        let body = queries::compile(text).unwrap();
        let answer: Vec<u8> =
            psio::from_pssz(&host.view("pql", psio::to_pssz(&(body.clone(),))).unwrap()).unwrap();
        assert_eq!(answer, host.service(&body), "{text}");
    }
    assert!(host.reads.is_empty(), "{:?}", host.reads);
    assert_eq!(host.subscriptions, 1);
}

#[test]
fn an_offer_says_what_the_market_says_and_a_taken_name_is_asked_of_the_node_once() {
    let mut host = Host::new("alice", Wallet::Pays);
    // For sale: the price as the service wrote it, in the token as the WALLET calls it.
    let carol = host.offer(" Carol ");
    assert_eq!(
        (
            carol.name.as_str(),
            carol.state.as_str(),
            carol.says.as_str()
        ),
        (
            "carol",
            offer::FOR_SALE,
            "This name is for sale for 25.00 PSI."
        )
    );
    assert_eq!((carol.price.as_str(), carol.price_units), ("25.00", 2500));
    assert_eq!((carol.paid_in.id, carol.paid_in.label.as_str()), (3, "PSI"));
    // The sentence never carries the name: a view draws it as an account's.
    assert!(!carol.says.contains("carol"));
    assert_eq!(host.reads.len(), 1);
    // Whether somebody has taken it since is the accounts service's to
    // know, and no event says: asked again.
    host.offer("carol");
    assert_eq!(host.reads.len(), 2);

    assert_eq!(host.offer("dave1").state, offer::FREE);
    let unsold = host.offer("abcdef");
    assert_eq!(unsold.state, offer::NOT_SOLD);
    assert!(unsold.says.contains("none of this length are on sale"));
    assert_eq!(host.reads.len(), 4);

    // TAKEN is for good (an account is never unregistered): asked of the
    // node once, and known from then on.
    let bob = host.offer("bob");
    assert_eq!(
        (bob.state.as_str(), bob.says.as_str()),
        (offer::TAKEN, words::TAKEN)
    );
    assert_eq!(host.reads.len(), 5);
    assert_eq!(host.offer("bob"), bob);
    assert_eq!(host.reads.len(), 5);

    // Text that cannot be a name: said here, nothing asked.
    let not = host.offer("no spaces");
    assert_eq!(
        (not.state.as_str(), not.says.as_str()),
        (offer::NOT_A_NAME, words::NOT_A_NAME)
    );
    assert_eq!(host.reads.len(), 5);
}

#[test]
fn a_purchase_is_one_transaction_of_the_wallets_transfer_and_the_markets_action() {
    let mut host = Host::new("alice", Wallet::Pays);
    let done = host.buy("Carol", 2500).unwrap();
    // Asked once, of the wallet: the most to pay as a decimal of the sale
    // token, from her balance (no source named) into what the market holds
    // for HER, no standing permission, and where she returns.
    assert_eq!(host.asked.len(), 1);
    let asked = &host.asked[0];
    assert_eq!((asked.token, asked.amount.as_str()), (3, "25.00"));
    assert_eq!(asked.from, Address::default());
    assert_eq!(asked.to, Address::held("namemarket", "alice", 16));
    assert!(!asked.standing);
    assert_eq!(asked.back, "/?resume=1");
    // (The memo names no account.)
    assert_eq!(asked.memo, "account name");
    // ONE transaction: the wallet's transfer first, then the market's one
    // action, which sells the name and registers it: its packed arguments
    // are the name and the most to pay.
    assert_eq!(host.submitted.len(), 1);
    let actions: Vec<(&str, &str)> = host.submitted[0]
        .iter()
        .map(|(service, method, _)| (service.as_str(), method.as_str()))
        .collect();
    assert_eq!(
        actions,
        [("tokens", "transfer"), ("namemarket", "buyaccount")]
    );
    let (name, most): (String, psibase::services::token_types::Quantity) =
        psio::from_pssz(&host.submitted[0][1].2).unwrap();
    assert_eq!((name.as_str(), most.value), ("carol", 2500));
    assert_eq!(
        (done.name.as_str(), done.text.as_str()),
        ("carol", words::BOUGHT)
    );
    // NOTHING WAS ASKED OF THE NODE: what is on sale and at what price is
    // the picture's, and whether the name is still free is the chain's to
    // say when the transaction runs.
    assert!(host.reads.is_empty(), "{:?}", host.reads);
}

#[test]
fn while_the_person_has_not_decided_nothing_is_added_and_the_wallets_refusal_goes_up_as_it_is() {
    let mut host = Host::new("alice", Wallet::NeedsUser);
    assert_eq!(host.buy("carol", 2500), Err(NEEDS.to_string()));
    assert!(host.submitted.is_empty() && host.open.is_empty());
    assert_eq!(host.dropped, 1);
    // Back from the wallet: the same request, asked again, goes through.
    host.wallet = Wallet::Pays;
    host.buy("carol", 2500).unwrap();
    assert_eq!(host.asked[0], host.asked[1].clone_with_tx(host.asked[0].tx));
    assert_eq!(host.submitted.len(), 1);
}

impl Asked {
    /// The same request in another transaction.
    fn clone_with_tx(&self, tx: u64) -> Asked {
        Asked { tx, ..self.clone() }
    }
}

#[test]
fn a_declined_payment_buys_nothing_and_says_so() {
    let mut host = Host::new("alice", Wallet::Declines);
    assert_eq!(
        host.buy("carol", 2500),
        Err(format!("declined: {}", words::DECLINED))
    );
    assert!(host.submitted.is_empty() && host.open.is_empty());
    assert_eq!(host.dropped, 1);
}

#[test]
fn a_price_that_rose_is_said_before_the_wallet_is_asked() {
    let mut host = Host::new("alice", Wallet::Pays);
    // Somebody bought a five-character name: the event says what one costs now.
    host.block(vec![NameMarketUi::Price {
        length: 5,
        price: 2625,
    }]);
    assert_eq!(
        host.buy("carol", 2500),
        Err(words::price_rose("26.25", "PSI"))
    );
    assert!(host.asked.is_empty() && host.submitted.is_empty());
    // At the new price it is bought, and still nothing was read.
    host.buy("carol", 2625).unwrap();
    assert_eq!(host.asked[0].amount, "26.25");
    assert!(host.reads.is_empty());
}

#[test]
fn what_cannot_be_bought_is_refused_before_anything_is_opened() {
    let mut host = Host::new("alice", Wallet::Pays);
    for (name, why) in [
        ("dave1", words::FREE.to_string()),
        ("x-abc", "Names beginning with x- are reserved.".to_string()),
        ("no name", words::NOT_A_NAME.to_string()),
        ("abcdef", words::not_sold_at(6)),
    ] {
        assert_eq!(host.buy(name, 1_000_000), Err(why), "{name}");
    }
    assert!(host.asked.is_empty() && host.submitted.is_empty() && host.reads.is_empty());
    // Taken off sale since: the event says so, and so does the plugin.
    host.block(vec![NameMarketUi::Delisted { length: 5 }]);
    assert_eq!(host.buy("carol", 2500), Err(words::not_sold_at(5)));
    assert!(host.asked.is_empty());
}

#[test]
fn the_chains_refusal_is_said_as_a_person_reads_it() {
    let mut host = Host::new("alice", Wallet::Pays);
    host.refuse = Some("that name is taken");
    assert_eq!(
        host.buy("carol", 2500),
        Err(format!("chain: {}", words::TAKEN))
    );
    assert!(host.submitted.is_empty());
}

#[test]
fn buying_is_for_the_markets_own_view_and_for_somebody_signed_in() {
    let mut host = Host::new("alice", Wallet::Pays);
    let body = psio::to_pssz(&("carol".to_string(), 2500u64, String::new()));
    // Another app's plugin, and this app's view on a request another app started.
    for (origin, from) in [("exchange", "exchange"), ("exchange", "namemarket/view")] {
        let refused = host.call(origin, from, "buy", body.clone()).unwrap_err();
        assert!(refused.contains("own view"), "{refused}");
    }
    assert!(host.asked.is_empty() && host.open.is_empty());
    let mut host = Host::new("", Wallet::Pays);
    let refused = host.buy("carol", 2500).unwrap_err();
    assert_eq!(refused, format!("not-signed-in: {}", words::SIGN_IN));
}

#[test]
fn after_a_break_nothing_is_answered_from_memory_and_nothing_subscribes_again() {
    let mut host = Host::new("alice", Wallet::Pays);
    host.lose();
    // The picture is let go of: the market's state is the node's to answer.
    let body = queries::compile(queries::MARKET).unwrap();
    let answer: Vec<u8> =
        psio::from_pssz(&host.view("pql", psio::to_pssz(&(body.clone(),))).unwrap()).unwrap();
    assert_eq!(answer, host.service(&body));
    assert_eq!(host.reads, [body]);
    // A break is the host's to answer with a fresh instance: no repair here.
    assert_eq!(host.subscriptions, 1);
}

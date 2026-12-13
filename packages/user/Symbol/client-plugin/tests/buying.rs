//! A purchase, with the host and the wallet's plugin played here: the
//! payment is ASKED of the wallet (`request_payment`), never built or
//! added by this plugin; one transaction carries the wallet's transfer and
//! this service's action; while the person has not decided, nothing is
//! added and the wallet's `needs-user` goes up as it said it.

use psibase_client_plugin::envelope::{Envelope, ERROR, HOST, OK};
use psibase_client_plugin::host::{api::args, Applied};
use psibase_client_plugin::rt::{self, testing as broker};
use symbol_client_plugin::__dispatcher as plugin;
use symbol_client_plugin::api::{offer, Done, Offer, TokenChoice};
use symbol_client_plugin::words;
use tokens_client_api::{Address, Limits, TokenInfo};

/// The wallet's record of a token, as its plugin answers `token(id)` here:
/// token 1 is PSI, token 9 has the symbol OAK, the others have none.
fn wallets(id: u32) -> TokenInfo {
    let symbol = match id {
        1 => "psi",
        9 => "oak",
        _ => "",
    };
    // (The issuer's name of the token, as the wallet's record carries it.)
    TokenInfo {
        id,
        symbol: symbol.to_string(),
        issuer_name: format!("issuer{id}.T{id}"),
        ..TokenInfo::default()
    }
}

/// HOW A TOKEN IS CALLED in what this plugin says: the wallet's own label
/// of it, whatever the wallet's rule is on this tree. Every expected
/// sentence below is made with it, never with a name written here.
fn called(id: u32) -> String {
    wallets(id).label()
}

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
    standing: bool,
    back: String,
}

struct Host {
    wallet: Wallet,
    /// The node: `gold` free at 1250 units of token 1 (precision 2, PSI);
    /// token 7 is alice's and has no symbol; token 8 is bob's.
    taken: bool,
    price: u64,
    free: Option<&'static str>,
    /// The chain's refusal of the next own transaction, once.
    refuse: Option<&'static str>,
    next: u64,
    open: std::collections::BTreeMap<u64, Vec<(String, String)>>,
    asked: Vec<Asked>,
    /// The person's read grant to this app, as the wallet has it: "none",
    /// "granted", "refused"; `on_ask`: what `request_read` answers ("" :
    /// the person has not decided: needs-user).
    grant: &'static str,
    on_ask: &'static str,
    /// Every read and request the wallet's plugin was sent about the grant.
    reads: Vec<String>,
    /// Every transaction that was submitted: (service, method) of each action.
    submitted: Vec<Vec<(String, String)>>,
    dropped: u32,
    to_nft: Vec<String>,
}

const NEEDS: &str =
    "needs-user: tokens 0123456789abcdef0123456789abcdef: approve this payment in your wallet";

impl Host {
    fn new(user: &str, wallet: Wallet) -> Host {
        broker::reset();
        broker::login(plugin, user, "symbol", "c0ffee");
        Host {
            wallet,
            taken: false,
            price: 1250,
            free: None,
            refuse: None,
            next: 100,
            open: Default::default(),
            asked: Vec::new(),
            grant: "none",
            on_ask: "",
            reads: Vec::new(),
            submitted: Vec::new(),
            dropped: 0,
            to_nft: Vec::new(),
        }
    }

    fn node(&self, query: &str) -> String {
        if query.contains("quote(") {
            return format!(
                r#"{{"data":{{"quote":{{"taken":{},"onSale":true,"price":"{}","token":1,"open":true}}}}}}"#,
                self.taken, self.price
            );
        }
        if query.contains("token(id: 1)") {
            return r#"{"data":{"token":{"precision":2,"issuer":"symbol","symbol":"psi"}}}"#
                .to_string();
        }
        if query.contains("token(id: 7)") {
            return r#"{"data":{"token":{"precision":4,"issuer":"alice","symbol":""}}}"#
                .to_string();
        }
        if query.contains("token(id: 8)") {
            return r#"{"data":{"token":{"precision":4,"issuer":"bob","symbol":""}}}"#.to_string();
        }
        if query.contains("token(id: 9)") {
            return r#"{"data":{"token":{"precision":4,"issuer":"alice","symbol":"oak"}}}"#
                .to_string();
        }
        if query.contains("token(") {
            return r#"{"data":{"token":null}}"#.to_string();
        }
        if query.contains("freeSymbol(") {
            return match self.free {
                Some(row) => format!(r#"{{"data":{{"freeSymbol":{row}}}}}"#),
                None => r#"{"data":{"freeSymbol":null}}"#.to_string(),
            };
        }
        panic!("the node was asked {query}");
    }

    fn applied() -> Vec<u8> {
        psio::to_pssz(&Applied {
            id: "ab12".to_string(),
            block: None,
        })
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
        for _ in 0..200 {
            for envelope in broker::sent() {
                if envelope.in_reply_to == Some(request) {
                    return if envelope.method == OK {
                        Ok(envelope.body)
                    } else {
                        Err(psio::from_pssz::<String>(&envelope.body).unwrap())
                    };
                }
                if envelope.in_reply_to.is_some() || envelope.request == 0 {
                    continue;
                }
                let (how, body) = match (envelope.to.as_str(), envelope.method.as_str()) {
                    (HOST, "query") => {
                        let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                        (OK, psio::to_pssz(&self.node(&String::from_utf8(a.request.body).unwrap()).into_bytes()))
                    }
                    (HOST, "tx_open") => {
                        self.next += 1;
                        self.open.insert(self.next, Vec::new());
                        (OK, psio::to_pssz(&self.next))
                    }
                    (HOST, "tx_add") => {
                        // The broker's rule: a plugin adds its own service's actions.
                        let a: args::tx_add = psio::from_pssz(&envelope.body).unwrap();
                        self.open.get_mut(&a.handle).expect("an open transaction").extend(a.actions.into_iter().map(|action| ("symbol".to_string(), action.method)));
                        (OK, Vec::new())
                    }
                    (HOST, "tx_add_allowed") => panic!("the symbol plugin said the person allowed an action: it joins nobody's transaction with that word"),
                    (HOST, "tx_submit") => {
                        let a: args::tx_submit = psio::from_pssz(&envelope.body).unwrap();
                        self.submitted.push(self.open.remove(&a.handle).expect("an open transaction"));
                        (OK, Host::applied())
                    }
                    (HOST, "tx_drop") => {
                        let a: args::tx_drop = psio::from_pssz(&envelope.body).unwrap();
                        self.open.remove(&a.handle).expect("an open transaction is dropped");
                        self.dropped += 1;
                        (OK, Vec::new())
                    }
                    (HOST, "submit") => {
                        let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                        match self.refuse.take() {
                            Some(why) => (ERROR, psio::to_pssz(&format!("chain: {why}"))),
                            None => {
                                self.submitted.push(a.actions.into_iter().map(|action| ("symbol".to_string(), action.method)).collect());
                                (OK, Host::applied())
                            }
                        }
                    }
                    ("tokens", "request_payment") => {
                        let (tx, token, amount, from, to, _memo, standing, back): (u64, u32, String, Address, Address, String, Option<Limits>, String) = psio::from_pssz(&envelope.body).unwrap();
                        self.asked.push(Asked { tx, token, amount, from, to, standing: standing.is_some(), back });
                        match self.wallet.clone() {
                            Wallet::Pays => {
                                // The wallet's own transfer, added by the wallet.
                                self.open.get_mut(&tx).expect("the transaction this plugin opened").push(("tokens".to_string(), "transfer".to_string()));
                                (OK, psio::to_pssz(&true))
                            }
                            Wallet::Declines => (OK, psio::to_pssz(&false)),
                            Wallet::NeedsUser => (ERROR, psio::to_pssz(&NEEDS.to_string())),
                        }
                    }
                    ("tokens", "token") => {
                        let (id,): (u32,) = psio::from_pssz(&envelope.body).unwrap();
                        (OK, psio::to_pssz(&Some(wallets(id))))
                    }
                    ("tokens", "issued_by_user") => {
                        self.reads.push("issued_by_user".to_string());
                        if self.grant != "granted" {
                            (ERROR, psio::to_pssz(&"not-granted: you have not let symbol read your balances and accepted tokens: it asks with request_read".to_string()))
                        } else {
                            // What alice created: 7 (no symbol, named), 9 (OAK), 12 (no symbol, no name yet).
                            let named = |id: u32, name: &str| TokenInfo { name: name.to_string(), ..wallets(id) };
                            let rows = vec![named(7, "GOLD"), named(9, "TREE"), named(12, "")];
                            let edges = rows.into_iter().map(|node| psibase_client_plugin::Edge { cursor: node.id.to_string(), node }).collect();
                            (OK, psio::to_pssz(&psibase_client_plugin::Connection { edges, page_info: Default::default(), block: 0 }))
                        }
                    }
                    ("tokens", "request_read") => {
                        self.reads.push("request_read".to_string());
                        match self.on_ask {
                            "" => (ERROR, psio::to_pssz(&NEEDS.to_string())),
                            answer => {
                                self.grant = answer;
                                (OK, psio::to_pssz(&answer.to_string()))
                            }
                        }
                    }
                    ("tokens", other) => panic!("the wallet's plugin was asked for {other}: a payment is asked with request_payment"),
                    ("nft", method) => {
                        self.to_nft.push(method.to_string());
                        (OK, Vec::new())
                    }
                    (to, method) => panic!("the plugin asked {to} for {method}"),
                };
                broker::reply(plugin, envelope.request, how, body);
            }
        }
        panic!("the plugin never answered");
    }

    fn view(&mut self, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.call("symbol", "symbol/view", method, body)
    }

    fn buy(&mut self, token: u32, name: &str, most: &str) -> Result<Done, String> {
        self.view(
            "buy",
            psio::to_pssz(&(
                token,
                name.to_string(),
                most.to_string(),
                "/?name=gold".to_string(),
            )),
        )
        .map(|body| psio::from_pssz(&body).unwrap())
    }
}

fn pair(service: &str, method: &str) -> (String, String) {
    (service.to_string(), method.to_string())
}

#[test]
fn a_purchase_is_one_transaction_of_the_wallets_transfer_and_this_services_action() {
    let mut host = Host::new("alice", Wallet::Pays);
    let done = host.buy(7, "Gold", "1250").unwrap();
    // Asked once, of the wallet: the price as a decimal of the token it is
    // paid in, from her balance (no source named) into what the symbol
    // service holds for HER, no standing permission, and where she returns.
    assert_eq!(host.asked.len(), 1);
    let asked = &host.asked[0];
    assert_eq!((asked.token, asked.amount.as_str()), (1, "12.5"));
    assert_eq!(asked.from, Address::default());
    assert_eq!(asked.to, Address::held("symbol", "alice", 16));
    assert!(!asked.standing);
    assert_eq!(asked.back, "/?name=gold");
    // ONE transaction: the wallet's transfer first, then this plugin's own action.
    assert_eq!(
        host.submitted,
        [vec![pair("tokens", "transfer"), pair("symbol", "buyfor")]]
    );
    assert_eq!(
        done.text,
        format!("GOLD is yours. {} is now called GOLD.", called(7))
    );
}

#[test]
fn while_the_person_has_not_decided_nothing_is_added_and_the_wallets_refusal_goes_up_as_it_is() {
    let mut host = Host::new("alice", Wallet::NeedsUser);
    assert_eq!(host.buy(7, "gold", "1250"), Err(NEEDS.to_string()));
    assert!(
        host.submitted.is_empty() && host.open.is_empty(),
        "{:?} {:?}",
        host.submitted,
        host.open
    );
    assert_eq!(host.dropped, 1);
    // Asked again, the same, once she has decided: the same request.
    host.wallet = Wallet::Pays;
    host.buy(7, "gold", "1250").unwrap();
    assert_eq!(
        (
            &host.asked[0].amount,
            &host.asked[0].to,
            &host.asked[0].back
        ),
        (
            &host.asked[1].amount,
            &host.asked[1].to,
            &host.asked[1].back
        )
    );
    assert_eq!(host.submitted.len(), 1);
}

#[test]
fn a_decline_is_taken_as_no_and_nothing_is_sent() {
    let mut host = Host::new("alice", Wallet::Declines);
    let refused = host.buy(7, "gold", "1250").unwrap_err();
    assert_eq!(refused, format!("declined: {}", words::DECLINED));
    assert!(host.submitted.is_empty());
    assert_eq!(
        (host.asked.len(), host.dropped),
        (1, 1),
        "asked once, not again in a loop"
    );
}

#[test]
fn a_symbol_bought_for_later_is_the_same_one_transaction() {
    let mut host = Host::new("alice", Wallet::Pays);
    let done = host.buy(0, "gold", "1250").unwrap();
    assert_eq!(
        host.submitted,
        [vec![pair("tokens", "transfer"), pair("symbol", "create")]]
    );
    assert_eq!(
        done.text,
        "GOLD is yours. Put it on one of your tokens whenever you like."
    );
}

#[test]
fn what_cannot_be_bought_is_said_before_the_wallet_is_asked() {
    // Somebody else's token; a token with a symbol; no token; a taken
    // name; a price above what she saw.
    for (token, taken, most, says) in [
        (8, false, "1250", words::NOT_YOURS),
        (
            9,
            false,
            "1250",
            "That token has a symbol already. Take it off first.",
        ),
        (55, false, "1250", "There is no such token."),
        (7, true, "1250", "GOLD is taken. Try another name."),
        (
            7,
            false,
            "1249",
            "The price went up to 12.5 PSI while you were deciding. Look at it again.",
        ),
    ] {
        let says = says.replace("PSI", &called(1));
        let mut host = Host::new("alice", Wallet::Pays);
        host.taken = taken;
        assert_eq!(host.buy(token, "gold", most), Err(says.clone()));
        assert!(
            host.asked.is_empty() && host.submitted.is_empty(),
            "{says}: the wallet was asked"
        );
    }
    // Signed out.
    let mut host = Host::new("", Wallet::Pays);
    assert!(host.buy(7, "gold", "1250").unwrap_err().contains("sign in"));
    assert!(host.asked.is_empty());
}

#[test]
fn the_commands_are_this_apps_own_views_only() {
    let mut host = Host::new("alice", Wallet::Pays);
    for (origin, from) in [
        ("shop", "shop"),
        ("symbol", "shop"),
        ("tokens", "tokens"),
        ("tokens", "tokens/view"),
        ("", HOST),
    ] {
        for (method, body) in [
            (
                "buy",
                psio::to_pssz(&(7u32, "gold".to_string(), "1250".to_string(), String::new())),
            ),
            ("put_on", psio::to_pssz(&(7u32, "gold".to_string()))),
            ("take_off", psio::to_pssz(&(9u32,))),
            ("token", psio::to_pssz(&(7u32,))),
        ] {
            let refused = host.call(origin, from, method, body).unwrap_err();
            assert!(
                refused.contains("the symbol app's own view"),
                "{origin} {from} {method}: {refused}"
            );
        }
    }
    assert!(host.asked.is_empty() && host.submitted.is_empty() && host.to_nft.is_empty());
}

#[test]
fn a_symbol_still_on_offer_from_the_service_goes_on_a_token_by_this_services_action_alone() {
    let mut host = Host::new("alice", Wallet::Pays);
    host.free = Some(r#"{"symbol":"gold","nft":3,"offered":true}"#);
    let done: Done = psio::from_pssz(
        &host
            .view("put_on", psio::to_pssz(&(7u32, "GOLD".to_string())))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(host.submitted, [vec![pair("symbol", "assign")]]);
    assert!(host.to_nft.is_empty() && host.asked.is_empty());
    assert_eq!(done.text, format!("{} is now called GOLD.", called(7)));
}

#[test]
fn a_symbol_somebody_else_offers_or_she_took_goes_through_the_nft_apps_plugin() {
    // Offered by somebody else: the service refuses its action alone, and
    // the NFT is accepted and offered on by the nft app's plugin.
    let mut host = Host::new("alice", Wallet::Pays);
    host.free = Some(r#"{"symbol":"gold","nft":3,"offered":true}"#);
    host.refuse = Some("the symbol's NFT is not on offer from the token's owner");
    host.view("put_on", psio::to_pssz(&(7u32, "gold".to_string())))
        .unwrap();
    assert_eq!(host.to_nft, ["accept", "offer"]);
    assert_eq!(host.submitted, [vec![pair("symbol", "assign")]]);
    // One she took: offered on, not accepted again.
    let mut host = Host::new("alice", Wallet::Pays);
    host.free = Some(r#"{"symbol":"gold","nft":3,"offered":false}"#);
    host.view("put_on", psio::to_pssz(&(7u32, "gold".to_string())))
        .unwrap();
    assert_eq!(host.to_nft, ["offer"]);
}

#[test]
fn taking_a_symbol_off_is_this_services_action_alone() {
    let mut host = Host::new("alice", Wallet::Pays);
    let done: Done =
        psio::from_pssz(&host.view("take_off", psio::to_pssz(&(9u32,))).unwrap()).unwrap();
    assert_eq!(host.submitted, [vec![pair("symbol", "unassign")]]);
    assert!(host.to_nft.is_empty());
    assert_eq!(
        done.text,
        "OAK is off its token. It is still yours, to put on a token again."
    );
    assert_eq!(
        host.view("take_off", psio::to_pssz(&(7u32,))).unwrap_err(),
        "That token has no symbol."
    );
    assert_eq!(
        host.view("take_off", psio::to_pssz(&(8u32,))).unwrap_err(),
        words::NOT_YOURS
    );
}

#[test]
fn what_a_view_shows_of_a_name_and_of_a_token() {
    let mut host = Host::new("alice", Wallet::Pays);
    let shown = |host: &mut Host, name: &str| -> Offer {
        psio::from_pssz(
            &host
                .view("offer", psio::to_pssz(&(name.to_string(),)))
                .unwrap(),
        )
        .unwrap()
    };
    let gold = shown(&mut host, " Gold ");
    assert_eq!(
        (gold.symbol.as_str(), gold.state.as_str(), gold.says),
        (
            "GOLD",
            offer::FOR_SALE,
            format!("GOLD is available for 12.5 {}.", called(1))
        )
    );
    assert_eq!(
        (gold.price.as_str(), gold.price_units.as_str()),
        ("12.5", "1250")
    );
    // The token it is paid in is called as the WALLET calls it: its plugin's label, asked of the wallet.
    assert_eq!(gold.paid_in.label, called(1));
    // And what stands beside it on request is the wallet's too.
    assert_eq!(gold.paid_in.note, wallets(1).label_note());
    host.taken = true;
    assert_eq!(shown(&mut host, "gold").state, offer::TAKEN);
    // Not a name: said without asking the node (which would panic here on a query it does not know).
    for (text, says) in [
        ("", "A symbol is a short name for a token: 3 to 7 letters."),
        ("ab", "A symbol is 3 to 7 letters."),
        ("toolongname", "A symbol is 3 to 7 letters."),
        (
            "go1d",
            "A symbol has letters only: no digits, spaces or signs.",
        ),
    ] {
        let not = shown(&mut host, text);
        assert_eq!(
            (not.state.as_str(), not.says.as_str()),
            (offer::NOT_A_NAME, says)
        );
    }
    let token = |host: &mut Host, id: u32| -> TokenChoice {
        psio::from_pssz(&host.view("token", psio::to_pssz(&(id,))).unwrap()).unwrap()
    };
    let hers = token(&mut host, 7);
    assert_eq!(
        (hers.token.label, hers.yours, hers.problem.as_str()),
        (called(7), true, "")
    );
    assert_eq!(token(&mut host, 8).problem, words::NOT_YOURS);
    let named = token(&mut host, 9);
    assert_eq!(
        (named.token.label, named.symbol.as_str()),
        (called(9), "OAK")
    );
    assert!(named.problem.contains("called OAK already"));
}

#[test]
fn amounts_in_words() {
    assert_eq!(words::decimal(1250, 2), "12.5");
    assert_eq!(words::decimal(5, 4), "0.0005");
    assert_eq!(words::decimal(300, 2), "3");
    assert_eq!(words::decimal(7, 0), "7");
}

#[test]
fn a_token_is_called_what_the_wallet_calls_it_whatever_that_is() {
    // The wallet's plugin is asked for each token shown, and what it answers is shown as it is.
    let mut host = Host::new("alice", Wallet::Pays);
    let hers: TokenChoice =
        psio::from_pssz(&host.view("token", psio::to_pssz(&(7u32,))).unwrap()).unwrap();
    assert_eq!(hers.token.label, wallets(7).label());
    let source = include_str!("../src/lib.rs");
    // Nothing in this plugin composes an issuer's name of a token.
    assert!(
        !source.contains(r#"{issuer}.#"#) && !source.contains(r#"{issuer}.{name}"#),
        "the plugin works a token's name out itself"
    );
    assert!(source.contains("info.label()"));
}

#[test]
fn the_persons_own_tokens_are_the_wallets_list_under_their_grant_and_nobody_is_asked_unasked() {
    use symbol_client_plugin::api::{mine, MyTokens};
    let mine_of = |host: &mut Host, ask: bool| -> Result<MyTokens, String> {
        host.view("my_tokens", psio::to_pssz(&(ask,)))
            .map(|body| psio::from_pssz(&body).unwrap())
    };
    // No grant, and the page only looked: the wallet's refusal is the state "ask"; the person was asked nothing.
    let mut host = Host::new("alice", Wallet::Pays);
    let quiet = mine_of(&mut host, false).unwrap();
    assert_eq!((quiet.state.as_str(), quiet.tokens.len()), (mine::ASK, 0));
    assert_eq!(
        host.reads,
        ["issued_by_user"],
        "request_read was sent without the person pressing for it"
    );
    // She presses: the wallet is asked, and until she decided its needs-user goes up as it is.
    assert_eq!(mine_of(&mut host, true), Err(NEEDS.to_string()));
    // She allowed it: the wallet's list, each token as the WALLET calls it.
    host.on_ask = "granted";
    let shown = mine_of(&mut host, true).unwrap();
    assert_eq!(shown.state, mine::SHOWN);
    assert_eq!(
        shown
            .tokens
            .iter()
            .map(|t| (t.token.id, t.token.label.clone()))
            .collect::<Vec<_>>(),
        [(7, called(7)), (9, called(9)), (12, called(12))]
    );
    assert!(shown.tokens.iter().all(|t| t.yours));
    // One with a symbol cannot take another, said in words; one its issuer has not named is marked.
    assert_eq!(
        (shown.tokens[0].problem.as_str(), shown.tokens[0].unnamed),
        ("", false)
    );
    assert_eq!(
        (
            shown.tokens[1].problem.as_str(),
            shown.tokens[1].symbol.as_str()
        ),
        (
            "It is called OAK already. Take that off to give it another.",
            "OAK"
        )
    );
    assert!(shown.tokens[2].unnamed && shown.tokens[2].problem.is_empty());
    // From then on a look shows them with nothing asked.
    host.reads.clear();
    assert_eq!(mine_of(&mut host, false).unwrap().state, mine::SHOWN);
    assert_eq!(host.reads, ["issued_by_user"]);
    // She said no: the state says so, and the number stays the way.
    let mut host = Host::new("alice", Wallet::Pays);
    host.on_ask = "refused";
    assert_eq!(mine_of(&mut host, true).unwrap().state, mine::REFUSED);
    // Another app's plugin, and nobody signed in, are not answered.
    assert!(host
        .call("shop", "shop", "my_tokens", psio::to_pssz(&(false,)))
        .unwrap_err()
        .contains("the symbol app's own view"));
    assert!(mine_of(&mut Host::new("", Wallet::Pays), false).is_err());
}

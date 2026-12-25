//! The host the nft plugin's tests play: a node that has NFTs and answers
//! what the plugin asks of the nft service's queries, the subscription to
//! the service's events, transactions, what the host says about names, and
//! what the plugin answered its views. No node and no broker.
//!
//! The node here is moved BY THE SERVICE'S OWN DECLARATION: what a
//! subscriber is sent is `nft_core::ui::NftUi`, packed by its own packing
//! (`psibase::UiEvents`). What the plugin's answer is compared with is
//! [`View`], a fold of those events written here, apart from the plugin's:
//! the one the service's own test holds the service to
//! (`packages/user/Nft/service/src/tests.rs`, `View::apply`).
//!
//! AN ACCOUNT IS ITS NUMBER. The node says an account as the text of its
//! number, as the service's queries do; for an account whose name is
//! hashed that is `#...`, and its name is the host's to say
//! (`psibase_client_plugin::names::testing::Played`: every host's rule).
#![allow(dead_code)]

use nft_client_plugin::__dispatcher as plugin;
use nft_core::ui::NftUi;
use psibase::{AccountNumber, UiEvents};
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK, VIEWS};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{Action, Applied, Question, Update};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::names::testing::Played;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use psio::pssz::BoundedString;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub const VIEW: &str = "nft/view";

/// The names of gofractally/psibase#2718's rule: one that is hashed, one
/// that reads back; and another account whose name is hashed.
pub const HASHED: &str = "tkbznonku";
pub const READABLE: &str = "tkaghnhqw";
pub const OTHER_HASHED: &str = "mhcfhrdpw";
/// A name of 24 characters: every long name is hashed.
pub const LONGEST: &str = "abcdefghijklmnopqrstuvwx";

/// THE ACCOUNTS THERE ARE: the node has a row for each, so the host knows
/// each by its name. Any other name is nobody's.
pub const ACCOUNTS: &[&str] = &[
    "alice",
    "bob",
    "carol",
    "dave",
    "shop",
    HASHED,
    READABLE,
    OTHER_HASHED,
    LONGEST,
];

/// An account, from its name.
pub fn account(name: &str) -> AccountNumber {
    AccountNumber::from_exact(name).unwrap()
}

/// An account's number.
pub fn number(name: &str) -> u64 {
    account(name).value
}

/// An account as the nft service's queries write it: the text of its
/// number (`#...` for an account whose name is hashed).
pub fn written(account: AccountNumber) -> String {
    account.to_string()
}

/// An account's NAME, as a person reads it: the spelling it is registered
/// under ([`ACCOUNTS`]); an account that is not there, as the text of its
/// number.
pub fn name(account: AccountNumber) -> String {
    ACCOUNTS
        .iter()
        .find(|name| number(name) == account.value)
        .map_or_else(|| written(account), |name| name.to_string())
}

/// What the tests take of the three names of the rule, asked of the names
/// coder (this is about the tests' own names, and says nothing of the plugin).
pub fn the_names_are_what_the_tests_take_them_for() {
    for name in [HASHED, OTHER_HASHED, LONGEST] {
        assert!(account(name).is_hashed(), "{name} is to be hashed");
        let text = written(account(name));
        assert!(
            text.starts_with('#') && text != name,
            "{name} is written {text}"
        );
    }
    assert!(!account(READABLE).is_hashed(), "{READABLE} is to read back");
    assert_eq!(written(account(READABLE)), READABLE);
}

/// Plays each case on a thread of its own (an instance of the plugin of
/// its own), under the test's name.
pub fn each_case<T: Send + 'static>(cases: impl IntoIterator<Item = T>, play: fn(T)) {
    let test = std::thread::current()
        .name()
        .unwrap_or("a case")
        .to_string();
    for case in cases {
        let played = std::thread::Builder::new()
            .name(test.clone())
            .spawn(move || play(case))
            .expect("a thread")
            .join();
        assert!(played.is_ok(), "a case of {test} failed");
    }
}

/// One event of `service`, as the node sends it to a subscriber: the
/// event's number and its data as the declaration packs them
/// (`UiEvents::ui_event_bit`, `into_data`), in the body the node writes
/// (the emitting service, and the kind in the top byte of the type: a UI
/// event).
pub fn sent_by(service: &str, event: &NftUi) -> Vec<u8> {
    let bit = event.ui_event_bit();
    let mut body = Vec::new();
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(&number(service).to_le_bytes());
    body.extend_from_slice(&((1u64 << 56) | (1u64 << bit)).to_le_bytes());
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(&event.clone().into_data());
    body
}

/// The same, of the nft service.
pub fn sent(event: &NftUi) -> Vec<u8> {
    sent_by("nft", event)
}

fn memo(text: &str) -> BoundedString<{ nft_core::MAX_MEMO_BYTES }> {
    BoundedString(text.to_string())
}

/// ONE ACCOUNT'S PICTURE of the nft service, as the service means it: what
/// the account owns, the offers it is either side of, and the issuers
/// whose NFTs it accepts at once. Started by a read and kept current by
/// applying the events, and by nothing else. THE FOLD THE PLUGIN'S IS HELD
/// TO: written here as the service's own test writes it, and sharing no
/// code with the plugin.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct View {
    pub me: AccountNumber,
    /// The NFTs the account owns, including ones it has on offer: each
    /// with its issuer.
    pub owned: BTreeMap<u32, AccountNumber>,
    /// Offers the account is either side of: NFT to (issuer, creditor,
    /// debitor).
    pub offers: BTreeMap<u32, (AccountNumber, AccountNumber, AccountNumber)>,
    /// The issuers whose NFTs the account accepts at once.
    pub auto: BTreeSet<AccountNumber>,
}

impl View {
    pub fn apply(&mut self, event: &NftUi) {
        let me = self.me;
        match event {
            NftUi::Minted { nft, issuer } => {
                if *issuer == me {
                    self.owned.insert(*nft, *issuer);
                }
            }
            NftUi::Burned { nft, owner, .. } => {
                if *owner == me {
                    self.owned.remove(nft);
                }
            }
            NftUi::Offered {
                nft,
                issuer,
                creditor,
                debitor,
                ..
            } => {
                if *creditor == me || *debitor == me {
                    self.offers.insert(*nft, (*issuer, *creditor, *debitor));
                }
            }
            NftUi::Accepted {
                nft,
                issuer,
                creditor,
                debitor,
                ..
            } => {
                if *creditor == me {
                    self.offers.remove(nft);
                    self.owned.remove(nft);
                }
                if *debitor == me {
                    self.offers.remove(nft);
                    self.owned.insert(*nft, *issuer);
                }
            }
            NftUi::TakenBack {
                nft,
                creditor,
                debitor,
                ..
            } => {
                if *creditor == me || *debitor == me {
                    self.offers.remove(nft);
                }
            }
            NftUi::AutoDebitSet {
                account,
                issuer,
                autodebit,
            } => {
                if *account == me {
                    if *autodebit {
                        self.auto.insert(*issuer);
                    } else {
                        self.auto.remove(issuer);
                    }
                }
            }
        }
    }
}

/// What the node has now: the nft service's rows.
#[derive(Default, Clone)]
pub struct Node {
    pub block: u32,
    /// NFT -> (issuer, owner).
    pub nfts: BTreeMap<u32, (AccountNumber, AccountNumber)>,
    /// NFT -> (creditor, debitor).
    pub offers: BTreeMap<u32, (AccountNumber, AccountNumber)>,
    /// (account, issuer): the account accepts that issuer's NFTs at once.
    /// A row is there only while that is on.
    pub auto: BTreeSet<(AccountNumber, AccountNumber)>,
    /// The service refuses `accountView` (as it does for anybody but the
    /// account itself).
    pub refuses: bool,
    /// The most rows `accountView` gives of each list (the service's 1000).
    pub most: usize,
}

impl Node {
    /// The service's `mint`, by `issuer`: the event it emits.
    pub fn mint(&mut self, nft: u32, issuer: &str) -> NftUi {
        self.nfts.insert(nft, (account(issuer), account(issuer)));
        NftUi::Minted {
            nft,
            issuer: account(issuer),
        }
    }

    /// The service's `burn`, by the owner.
    pub fn burn(&mut self, nft: u32) -> NftUi {
        let (issuer, owner) = self.nfts.remove(&nft).expect("an NFT");
        NftUi::Burned { nft, issuer, owner }
    }

    /// The service's `credit`: the owner offers it to `to`.
    pub fn credit(&mut self, nft: u32, to: &str) -> NftUi {
        let (issuer, creditor) = self.nfts[&nft];
        self.offers.insert(nft, (creditor, account(to)));
        NftUi::Offered {
            nft,
            issuer,
            creditor,
            debitor: account(to),
            memo: memo("for you"),
        }
    }

    /// The service's `debit`: whoever it is on offer to accepts it.
    pub fn debit(&mut self, nft: u32) -> NftUi {
        let (creditor, debitor) = self.offers.remove(&nft).expect("an offer");
        let row = self.nfts.get_mut(&nft).unwrap();
        row.1 = debitor;
        NftUi::Accepted {
            nft,
            issuer: row.0,
            creditor,
            debitor,
            memo: memo(""),
        }
    }

    /// The service's `transfer`: the owner offers it to `to`, and it is
    /// accepted in the same action if `to` accepts its issuer's NFTs at
    /// once. One event, or the two in that order.
    pub fn transfer(&mut self, nft: u32, to: &str) -> Vec<NftUi> {
        let mut events = vec![self.credit(nft, to)];
        if self.auto.contains(&(account(to), self.nfts[&nft].0)) {
            events.push(self.debit(nft));
        }
        events
    }

    /// The service's `uncredit`: the owner takes the offer back.
    pub fn uncredit(&mut self, nft: u32) -> NftUi {
        let (creditor, debitor) = self.offers.remove(&nft).expect("an offer");
        NftUi::TakenBack {
            nft,
            issuer: self.nfts[&nft].0,
            creditor,
            debitor,
            memo: memo("no"),
        }
    }

    /// The service's `setAutoDebit`, by `who`: its event, or none where
    /// nothing changed (the service says nothing then).
    pub fn set_auto(&mut self, who: &str, issuer: &str, on: bool) -> Vec<NftUi> {
        let row = (account(who), account(issuer));
        let changed = if on {
            self.auto.insert(row)
        } else {
            self.auto.remove(&row)
        };
        if !changed {
            return vec![];
        }
        vec![NftUi::AutoDebitSet {
            account: row.0,
            issuer: row.1,
            autodebit: on,
        }]
    }

    /// WHAT THE SERVICE HAS OF `user`, whole: what a read of it would say
    /// where no list is cut.
    pub fn view(&self, user: &str) -> View {
        let me = account(user);
        View {
            me,
            owned: self
                .nfts
                .iter()
                .filter(|(_, (_, owner))| *owner == me)
                .map(|(nft, (issuer, _))| (*nft, *issuer))
                .collect(),
            offers: self
                .offers
                .iter()
                .filter(|(_, (creditor, debitor))| *creditor == me || *debitor == me)
                .map(|(nft, (creditor, debitor))| (*nft, (self.nfts[nft].0, *creditor, *debitor)))
                .collect(),
            auto: self
                .auto
                .iter()
                .filter(|(who, _)| *who == me)
                .map(|(_, issuer)| *issuer)
                .collect(),
        }
    }

    /// The service's `accountView(user)`, as its query service answers it:
    /// each list in the order of the service's index of it and cut at
    /// `most`, `more` where one was cut, and every account as the text of
    /// its number.
    fn account_view(&self, user: &str) -> Value {
        let me = account(user);
        let most = self.most;
        // (By issuer, then id.)
        let mut owned: Vec<(AccountNumber, u32)> = self
            .nfts
            .iter()
            .filter(|(_, (_, owner))| *owner == me)
            .map(|(nft, (issuer, _))| (*issuer, *nft))
            .collect();
        owned.sort();
        let offer = |(nft, (creditor, debitor)): (&u32, &(AccountNumber, AccountNumber))| {
            json!({
                "nftId": nft,
                "issuer": written(self.nfts[nft].0),
                "creditor": written(*creditor),
                "debitor": written(*debitor),
            })
        };
        let made: Vec<Value> = self
            .offers
            .iter()
            .filter(|(_, o)| o.0 == me)
            .map(offer)
            .collect();
        let received: Vec<Value> = self
            .offers
            .iter()
            .filter(|(_, o)| o.1 == me)
            .map(offer)
            .collect();
        // (Ascending by the issuer's number: the order of the table's key.)
        let auto: Vec<AccountNumber> = self
            .auto
            .iter()
            .filter(|(who, _)| *who == me)
            .map(|(_, issuer)| *issuer)
            .collect();
        let more =
            owned.len() > most || made.len() > most || received.len() > most || auto.len() > most;
        json!({
            "owned": owned
                .iter()
                .take(most)
                .map(|(issuer, nft)| json!({"nftId": nft, "issuer": written(*issuer)}))
                .collect::<Vec<_>>(),
            "offers": made
                .into_iter()
                .take(most)
                .chain(received.into_iter().take(most))
                .collect::<Vec<_>>(),
            "autoAccept": auto.iter().take(most).map(|issuer| written(*issuer)).collect::<Vec<_>>(),
            "more": more,
        })
    }

    /// The answer to one query of the plugin's (GraphQL text), as JSON.
    /// THE PLUGIN ASKS TWO THINGS OF THE SERVICE AND NO OTHER: the start
    /// (`accountView`), and, for another app's plugin that offers an NFT,
    /// who made it (`nftDetails`). Anything else fails the test that asks.
    fn answer(&self, query: &str) -> String {
        let quoted = |after: &str| -> Option<String> {
            let rest = &query[query.find(after)? + after.len()..];
            Some(rest[..rest.find('"')?].to_string())
        };
        if query.contains("accountView(") {
            if self.refuses {
                return json!({"data": {"accountView": null}, "errors": [{"message": "permission denied"}]})
                    .to_string();
            }
            let user = quoted("accountView(user: \"").expect("a user");
            return json!({"data": {"accountView": self.account_view(&user)}}).to_string();
        }
        if query.contains("nftDetails(") {
            let at = query.find("nftDetails(nftId: ").expect("an NFT") + 18;
            let nft: u32 = query[at..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
                .parse()
                .unwrap();
            let details = match self.nfts.get(&nft) {
                Some((issuer, owner)) => json!({
                    "issuer": {"account": written(*issuer)},
                    "owner": {"account": written(*owner)},
                }),
                None => Value::Null,
            };
            return json!({"data": {"nftDetails": details}}).to_string();
        }
        panic!("the plugin asked {query}");
    }
}

#[derive(Default)]
pub struct Host {
    pub node: Node,
    /// The queries the plugin had the host read of the node (a
    /// subscription's query is not among them: see `subscribed`).
    pub reads: Vec<String>,
    /// Reads of the node are not answered until `answer_reads`.
    pub hold_reads: bool,
    /// The client cannot say the block of anything: it has no `read`, only
    /// the plain `query`, and an applied transaction comes without its block.
    pub no_stamps: bool,
    held_reads: Vec<(u64, String, bool)>,
    /// Every transaction the plugin had the host submit (answered or held).
    pub submitted: Vec<Vec<Action>>,
    /// Transactions are not answered until `applied` or `refused`.
    pub hold_transactions: bool,
    held: Vec<u64>,
    /// What the plugin told its views (an event of the plugin's), by name:
    /// it has none, and nothing is ever here.
    pub events: Vec<String>,
    /// What the plugin added to a transaction another plugin opened: the
    /// transaction's handle and the actions.
    pub added: Vec<(u64, Vec<Action>)>,
    /// The questions the client asked the user for the plugin (`ask`); the
    /// user takes the choice `choice` of each.
    pub questions: Vec<Question>,
    pub choice: u32,
    /// THE HOST'S ANSWERS ABOUT NAMES (`account_names`, `account_of`), as
    /// every host gives them: the node has a row for each of [`ACCOUNTS`].
    pub names: Played,
    /// Every `account_names` the plugin asked the host: the numbers, in order.
    pub name_calls: Vec<Vec<u64>>,
    /// Every `account_of` the plugin asked the host: the spelling.
    pub typed: Vec<String>,
    /// The host fails `account_names` and `account_of` with these words (a
    /// host without the calls).
    pub names_fail: Option<String>,
    /// Every other request to the host, by method.
    pub other: Vec<String>,
    /// How often the plugin asked the host for a pause.
    pub pauses: usize,
    /// Every subscription the plugin made, by request, in order.
    pub subscriptions: Vec<u64>,
    /// The query of each.
    pub subscribed: Vec<String>,
    /// A subscription is not answered when it is made: the test says how
    /// it goes (`answer_subscription`, `block`, `end_subscription`).
    /// Otherwise the node answers it at once and its next block follows:
    /// the plugin is sent the service's events from then on.
    pub hold_subscriptions: bool,
    /// The replies that came, by the request they answer.
    replies: BTreeMap<u64, Envelope>,
    /// The items of the streams that are open, by request.
    items: BTreeMap<u64, Vec<Live>>,
    next: u64,
}

impl Host {
    pub fn start() -> Host {
        Host::start_as("alice")
    }

    pub fn start_as(user: &str) -> Host {
        broker::reset();
        let mut host = Host {
            node: Node {
                block: 40,
                most: 1000,
                ..Node::default()
            },
            next: 10,
            ..Host::default()
        };
        for name in ACCOUNTS {
            host.names.register(name);
        }
        broker::login(plugin, user, "nft", "c0ffee");
        host.serve();
        host
    }

    fn stamp(&self) -> Option<Stamp> {
        if self.no_stamps {
            return None;
        }
        Some(Stamp {
            number: self.node.block,
            id: "ab".repeat(32),
        })
    }

    /// The reply to a read of `query`: with the block it was read at
    /// (`read`), or without (`query`).
    fn read(&mut self, query: String, stamped: bool) -> Vec<u8> {
        let answer = self.node.answer(&query).into_bytes();
        self.reads.push(query);
        if stamped {
            psio::to_pssz(&Stamped {
                body: answer,
                block: self.stamp(),
            })
        } else {
            psio::to_pssz(&answer)
        }
    }

    /// Answers what the plugin asks of the host until nothing more comes.
    pub fn serve(&mut self) {
        for _ in 0..500 {
            let out = broker::sent();
            if out.is_empty() {
                return;
            }
            for envelope in out {
                if let Some(request) = envelope.in_reply_to {
                    if envelope.method == NEXT {
                        self.items
                            .entry(request)
                            .or_default()
                            .push(psio::from_pssz(&envelope.body).unwrap());
                    } else {
                        self.replies.insert(request, envelope);
                    }
                    continue;
                }
                if envelope.to == VIEWS {
                    self.events.push(envelope.method.clone());
                }
                if envelope.to != HOST || envelope.request == 0 {
                    continue;
                }
                let body = match envelope.method.as_str() {
                    "read" | "query" => {
                        let stamped = envelope.method == "read";
                        let request = if stamped {
                            psio::from_pssz::<args::read>(&envelope.body)
                                .unwrap()
                                .request
                        } else {
                            psio::from_pssz::<args::query>(&envelope.body)
                                .unwrap()
                                .request
                        };
                        let query = String::from_utf8(request.body).unwrap();
                        if stamped && self.no_stamps {
                            broker::reply(
                                plugin,
                                envelope.request,
                                ERROR,
                                psio::to_pssz(&"no such method: read".to_string()),
                            );
                            continue;
                        }
                        if self.hold_reads {
                            self.held_reads.push((envelope.request, query, stamped));
                            continue;
                        }
                        self.read(query, stamped)
                    }
                    "submit" => {
                        let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                        self.submitted.push(a.actions);
                        self.held.push(envelope.request);
                        if self.hold_transactions {
                            continue;
                        }
                        self.node.block += 1;
                        self.applied();
                        continue;
                    }
                    "sleep" => {
                        self.pauses += 1;
                        continue;
                    }
                    "subscribe" => {
                        let a: args::subscribe = psio::from_pssz(&envelope.body).unwrap();
                        self.subscriptions.push(envelope.request);
                        self.subscribed
                            .push(String::from_utf8(a.request.body).unwrap());
                        if !self.hold_subscriptions {
                            self.follow_begins();
                        }
                        continue;
                    }
                    "tx_add" => {
                        let a: args::tx_add = psio::from_pssz(&envelope.body).unwrap();
                        self.added.push((a.handle, a.actions));
                        Vec::new()
                    }
                    "ask" => {
                        let a: args::ask = psio::from_pssz(&envelope.body).unwrap();
                        self.questions.push(a.question);
                        psio::to_pssz(&self.choice)
                    }
                    "account_names" | "account_of" => {
                        if envelope.method == "account_names" {
                            let a: args::account_names = psio::from_pssz(&envelope.body).unwrap();
                            self.name_calls.push(a.numbers);
                        } else {
                            let a: args::account_of = psio::from_pssz(&envelope.body).unwrap();
                            self.typed.push(a.spelling);
                        }
                        let answer = match &self.names_fail {
                            Some(why) => Err(psibase_client_plugin::failure(
                                psibase_client_plugin::kind::HOST,
                                why,
                            )),
                            None => self
                                .names
                                .host_call("nft", &envelope.method, &envelope.body)
                                .unwrap(),
                        };
                        match answer {
                            Ok(body) => body,
                            Err(why) => {
                                broker::reply(plugin, envelope.request, ERROR, psio::to_pssz(&why));
                                continue;
                            }
                        }
                    }
                    other => {
                        self.other.push(other.to_string());
                        Vec::new()
                    }
                };
                broker::reply(plugin, envelope.request, OK, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    /// The reads that were held are answered, with what the node has now.
    pub fn answer_reads(&mut self) {
        for (request, query, stamped) in std::mem::take(&mut self.held_reads) {
            let body = self.read(query, stamped);
            broker::reply(plugin, request, OK, body);
        }
        self.serve();
    }

    /// The reads that were held fail: the node could not be asked.
    pub fn fail_reads(&mut self) {
        for (request, _, _) in std::mem::take(&mut self.held_reads) {
            broker::reply(
                plugin,
                request,
                ERROR,
                psio::to_pssz(&"host: the node could not be reached".to_string()),
            );
        }
        self.serve();
    }

    /// The transactions that were held are applied, in the node's block.
    pub fn applied(&mut self) {
        for request in std::mem::take(&mut self.held) {
            let body = psio::to_pssz(&Applied {
                id: "cd".repeat(32),
                block: self.stamp(),
            });
            broker::reply(plugin, request, OK, body);
        }
        self.serve();
    }

    /// The transactions that were held are refused.
    pub fn refused(&mut self, why: &str) {
        for request in std::mem::take(&mut self.held) {
            broker::reply(plugin, request, ERROR, psio::to_pssz(&why.to_string()));
        }
        self.serve();
    }

    /// The node's next message on the plugin's newest subscription.
    pub fn update(&mut self, update: Update) {
        let request = *self.subscriptions.last().expect("a subscription");
        broker::reply(plugin, request, NEXT, psio::to_pssz(&update));
        self.serve();
    }

    /// The newest subscription's query is answered, at the node's block.
    pub fn answer_subscription(&mut self) {
        let query = self.subscribed.last().expect("a subscription").clone();
        self.update(Update {
            block: self.node.block,
            answer: Some(self.node.answer(&query).into_bytes()),
            events: vec![],
        });
    }

    /// The node's block, with these events of the service in it (or these
    /// of them: a block's events may come in more than one message), as a
    /// subscriber is sent them.
    pub fn block(&mut self, events: Vec<Vec<u8>>) {
        self.update(Update {
            block: self.node.block,
            answer: None,
            events,
        });
    }

    /// The newest subscription is answered and the node's next block
    /// follows it: the plugin is sent the service's events from now on.
    pub fn follow_begins(&mut self) {
        self.answer_subscription();
        self.node.block += 1;
        self.block(vec![]);
    }

    /// THE CHAIN MOVES ON by one block in which the service does `acts`:
    /// the plugin is sent the events of it. What the service emitted.
    pub fn chain(&mut self, acts: impl FnOnce(&mut Node) -> Vec<NftUi>) -> Vec<NftUi> {
        self.node.block += 1;
        let events = acts(&mut self.node);
        self.block(events.iter().map(sent).collect());
        events
    }

    /// The newest subscription ends, as the host says an end of `kind`.
    pub fn end_subscription(&mut self, kind: &str) {
        let request = *self.subscriptions.last().expect("a subscription");
        broker::reply(
            plugin,
            request,
            ERROR,
            psio::to_pssz(&psibase_client_plugin::failure(kind, "as the host says it")),
        );
        self.serve();
    }

    /// Delivers a request of `from` on a chain of requests that `origin`'s
    /// view started. Its number.
    pub fn send(&mut self, origin: &str, from: &str, method: &str, body: Vec<u8>) -> u64 {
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
        self.serve();
        request
    }

    /// The reply to `request`, if it has come.
    pub fn reply(&mut self, request: u64) -> Option<Envelope> {
        self.replies.remove(&request)
    }

    /// A request and its reply, as a result: the answer's bytes, or the
    /// failure's words.
    pub fn call_on(
        &mut self,
        origin: &str,
        from: &str,
        method: &str,
        body: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        let request = self.send(origin, from, method, body);
        let reply = self.reply(request).expect("an answer");
        if reply.method == OK {
            Ok(reply.body)
        } else {
            Err(psio::from_pssz::<String>(&reply.body).unwrap())
        }
    }

    /// A request of the nft app's own view. Its number.
    pub fn view(&mut self, method: &str, body: Vec<u8>) -> u64 {
        self.send("nft", VIEW, method, body)
    }

    /// Opens a live query. Its number: see `items`, `ended`, `withdraw`.
    pub fn open(&mut self, origin: &str, from: &str, query: Vec<u8>) -> u64 {
        self.send(origin, from, "live", psio::to_pssz(&(query,)))
    }

    /// The items the live query `request` was answered with since last asked.
    pub fn items(&mut self, request: u64) -> Vec<Live> {
        self.serve();
        self.items.remove(&request).unwrap_or_default()
    }

    /// The one item that came since last asked.
    pub fn item(&mut self, request: u64) -> Live {
        let mut items = self.items(request);
        assert_eq!(items.len(), 1, "one answer: {items:?}");
        items.remove(0)
    }

    /// The last of the items that came since last asked.
    pub fn last(&mut self, request: u64) -> Live {
        self.items(request).pop().expect("an answer")
    }

    /// Why the live query ended, if it has.
    pub fn ended(&mut self, request: u64) -> Option<String> {
        self.replies
            .get(&request)
            .map(|reply| psio::from_pssz::<String>(&reply.body).unwrap_or_default())
    }

    /// The asker lets go of the live query.
    pub fn withdraw(&mut self, request: u64) {
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                from: HOST.to_string(),
                method: CANCEL.to_string(),
                body: psio::to_pssz(&request),
                ..Envelope::default()
            },
            plugin,
        );
        self.serve();
    }
}

/// The node has: alice's own 3 and 5 (5 on offer to bob), 8 that carol
/// made and alice owns, 9 that bob made and offers to alice, 2 that is
/// carol's alone; alice accepts carol's NFTs at once, and nobody else's.
pub fn some_nfts(host: &mut Host) {
    let node = &mut host.node;
    node.mint(3, "alice");
    node.mint(5, "alice");
    node.credit(5, "bob");
    node.mint(8, "carol");
    node.credit(8, "alice");
    node.debit(8);
    node.mint(9, "bob");
    node.credit(9, "alice");
    node.mint(2, "carol");
    node.set_auto("alice", "carol", true);
}

/// All of what the nft app's own view may select.
pub const MINE: &str = "{ mine { account owned { id issuer offeredTo } incoming { id issuer from to } outgoing { id issuer from to } autoAccept more } }";

/// WHAT THE SERVICE SAYS `user` HAS, as the plugin's `mine` words it: the
/// service's picture of the account (`view`: what its `accountView` said,
/// with the fold of the events after it), every account BY ITS NAME, and
/// whether the service cut a list (`more`).
pub fn mine(user: &str, view: &View, more: bool) -> Value {
    type Offer = (AccountNumber, AccountNumber, AccountNumber);
    let offer = |(nft, (issuer, creditor, debitor)): (&u32, &Offer)| json!({"id": nft, "issuer": name(*issuer), "from": name(*creditor), "to": name(*debitor)});
    let owned: Vec<Value> = view
        .owned
        .iter()
        .map(|(nft, issuer)| {
            let to = view.offers.get(nft).filter(|offer| offer.1 == view.me);
            json!({"id": nft, "issuer": name(*issuer), "offeredTo": to.map(|offer| name(offer.2)).unwrap_or_default()})
        })
        .collect();
    let incoming: Vec<Value> = view
        .offers
        .iter()
        .filter(|(_, offer)| offer.2 == view.me)
        .map(offer)
        .collect();
    let outgoing: Vec<Value> = view
        .offers
        .iter()
        .filter(|(_, offer)| offer.1 == view.me)
        .map(offer)
        .collect();
    // (Ascending by the issuers' numbers.)
    let auto: Vec<String> = view.auto.iter().map(|issuer| name(*issuer)).collect();
    json!({
        "account": user,
        "owned": owned,
        "incoming": incoming,
        "outgoing": outgoing,
        "autoAccept": auto,
        "more": more,
    })
}

/// A query prepared against the schema the plugin publishes, as a view
/// has it when it is built; here, with the compiler at hand.
pub struct Prepared {
    schema: psio::graphql::GqlSchema,
    query: psio::graphql::Query,
}

impl Prepared {
    pub fn new(text: &str) -> Prepared {
        let schema = psio::graphql::GqlSchema::from_bytes(nft_client_plugin::api::live::SCHEMA)
            .expect("the published schema");
        let query = psio::graphql::Query::prepare(
            &schema,
            text,
            None,
            &psio::graphql::Variables::new(),
            None,
        )
        .unwrap_or_else(|e| panic!("{text}: {e:?}"));
        Prepared { schema, query }
    }

    /// The request's bytes (the query has no parameters).
    pub fn request(&self) -> Vec<u8> {
        let values = psio::graphql::variables_from_json("{}").unwrap();
        self.query.request(&self.schema, &values, None).unwrap()
    }

    /// What an answer says, as the GraphQL response it is.
    pub fn read(&self, answer: &[u8]) -> Value {
        serde_json::from_str(
            &self
                .query
                .response_json(&self.schema, None, answer)
                .unwrap(),
        )
        .unwrap()
    }
}

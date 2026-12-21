//! The host the auth-multi plugin's live tests play: a node that holds
//! shared accounts as the service records them, answers the one query the
//! plugin fills its picture with, and says the service's events; the
//! subscription; transactions. No node and no broker.
//!
//! THE NODE HERE IS A RESTATEMENT of what the service does to its rows
//! and which events it says for it (packages/system/MultiAuth/service):
//! what the tests hold the plugin to is that putting those events into
//! what it holds gives what a fresh read of these rows gives. That the
//! service itself says exactly these events is for a chain to show.
#![allow(dead_code)]

use auth_multi_client_plugin::__dispatcher as plugin;
use auth_multi_core::ui::{AuthMultiUi, MemberLevel, Method};
use psibase::{AccountNumber, MethodNumber, UiEvents};
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK, VIEWS};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::host::{Action, Applied, Update};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::{Stamp, Stamped};
use std::collections::BTreeMap;

pub const APP: &str = "auth-multi";
pub const VIEW: &str = "auth-multi/view";

fn n(name: &str) -> AccountNumber {
    AccountNumber::from_exact(name).unwrap()
}

/// An account as `auth-multi+1` says one in an answer: THE TEXT OF ITS
/// NUMBER. That is the name where the number gives it back, and `#` and 13
/// characters where it does not (a hashed name; gofractally/psibase#2608).
pub fn said(name: &str) -> String {
    n(name).to_string()
}

/// An event's body as a subscriber is sent it: the emitting service, which
/// of its events it is, and the event's data.
pub fn body_of(service: &str, index: u8, data: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(&n(service).value.to_le_bytes());
    body.extend_from_slice(&((1u64 << 56) | (1u64 << index)).to_le_bytes());
    body.extend_from_slice(&18u16.to_le_bytes());
    body.extend_from_slice(data);
    assert_eq!(
        event_wire::unpack_body(&body).map(|(service, index, _)| (service, index)),
        Some((n(service).value, index))
    );
    body
}

fn body(index: u8, data: &[u8]) -> Vec<u8> {
    body_of(APP, index, data)
}

/// The service's events 1 to 5: the proposal's number, its account, who acted.
fn acted(index: u8, id: u64, account: &str, actor: &str, closed: Option<bool>) -> Vec<u8> {
    let mut w = event_wire::bytes::Writer::new();
    w.u64(id)
        .u64(n(account).value)
        .u64(if actor.is_empty() { 0 } else { n(actor).value });
    if let Some(closed) = closed {
        w.u8(closed as u8);
    }
    body(index, &w.0)
}

fn carried(event: AuthMultiUi) -> Vec<u8> {
    let bit = event.ui_event_bit();
    body(bit as u8, &event.into_data())
}

#[derive(Debug, Clone, Default)]
pub struct Proposal {
    pub id: u64,
    pub proposer: String,
    pub reason: String,
    pub expires: u32,
    pub control: bool,
    pub approved: Vec<String>,
    pub rejected: Vec<String>,
    pub methods: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default)]
pub struct Account {
    /// (account, level): 1 view, 2 propose, 3 approve.
    pub members: Vec<(String, u32)>,
    pub keys: u32,
    pub needed: u32,
    pub control: u32,
    pub public: bool,
    pub proposals: Vec<Proposal>,
    /// Invites made and not accepted: (person, level, by).
    pub invites: Vec<(String, u32, String)>,
    /// What it was asked to need once enough have accepted: (send, control).
    pub wanted: Option<(u32, u32)>,
}

impl Account {
    fn approvers(&self) -> Vec<String> {
        self.members
            .iter()
            .filter(|(_, level)| *level == 3)
            .map(|(member, _)| member.clone())
            .collect()
    }
}

/// What the node has now.
#[derive(Debug, Clone, Default)]
pub struct Node {
    pub accounts: BTreeMap<String, Account>,
    pub block: u32,
    next_id: u64,
    /// Whose subscription the events are for: the node sends a subscriber
    /// the events it is among the readers of. Empty: alice.
    pub reader: String,
    /// Names the Accounts service has no row for: the host has no spelling
    /// for their numbers. (Every other name of the node is registered.)
    pub unregistered: Vec<String>,
}

impl Node {
    fn reader(&self) -> AccountNumber {
        n(if self.reader.is_empty() {
            "alice"
        } else {
            &self.reader
        })
    }

    /// Every account the node names, each once.
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for (name, record) in &self.accounts {
            names.push(name.clone());
            names.extend(record.members.iter().map(|(member, _)| member.clone()));
            for (person, _, by) in &record.invites {
                names.extend([person.clone(), by.clone()]);
            }
            for proposal in &record.proposals {
                names.push(proposal.proposer.clone());
                names.extend(proposal.approved.iter().cloned());
                names.extend(proposal.rejected.iter().cloned());
                names.extend(proposal.methods.iter().map(|(service, _)| service.clone()));
            }
        }
        names.sort();
        names.dedup();
        names
    }

    fn member_numbers(&self, account: &str) -> Vec<AccountNumber> {
        self.accounts[account]
            .members
            .iter()
            .map(|(member, _)| n(member))
            .collect()
    }

    /// The invite of `account` to `person` as its event says it now.
    fn invited(&self, account: &str, person: &str) -> Vec<u8> {
        let record = &self.accounts[account];
        let (_, level, by) = record.invites.iter().find(|(p, _, _)| p == person).unwrap();
        carried(AuthMultiUi::Invited {
            account: n(account),
            person: n(person),
            by: n(by),
            level: *level as u8,
            needed: record.needed as u8,
            wanted: record
                .wanted
                .map_or(record.needed, |(needed, _)| needed.max(record.needed))
                as u8,
            members: psio::pssz::BoundedList(
                record
                    .members
                    .iter()
                    .map(|(member, level)| MemberLevel {
                        account: n(member),
                        level: *level as u8,
                    })
                    .collect(),
            ),
        })
    }

    /// The members were told again (the service's `publish`): what the
    /// subscriber is sent of it. `before`: the members before.
    fn published(&self, account: &str, before: &[AccountNumber]) -> Vec<Vec<u8>> {
        let after = self.member_numbers(account);
        let (told, gone) = auth_multi_core::told_of_a_record_change(n(account), before, &after);
        let reader = self.reader();
        let mut events = Vec::new();
        if gone.contains(&reader) {
            events.push(carried(AuthMultiUi::Removed {
                account: n(account),
            }));
        }
        if told.contains(&reader) {
            events.push(self.record_changed(account));
        }
        // (Whoever is invited is told the members again, alone.)
        for (person, _, _) in &self.accounts[account].invites {
            if n(person) == reader {
                events.push(self.invited(account, person));
            }
        }
        if before.contains(&reader) || after.contains(&reader) {
            let mut w = event_wire::bytes::Writer::new();
            w.u64(n(account).value).u8(0).u8(0).u8(0);
            events.push(body(6, &w.0));
        }
        events
    }

    /// `inviteMembers`, in the node's next block: one invite for each of
    /// `people` (person, level), each told to its person, the members and
    /// the account; nobody is told another's.
    pub fn invite_members(
        &mut self,
        account: &str,
        people: &[(&str, u32)],
        by: &str,
    ) -> Vec<Vec<u8>> {
        self.block += 1;
        let members = &self.accounts[account].members;
        for (i, (person, _)) in people.iter().enumerate() {
            assert!(
                !members.iter().any(|(member, _)| member == person),
                "already a member"
            );
            assert!(
                !people[..i].iter().any(|(other, _)| other == person),
                "a member is named twice"
            );
        }
        let mut events = Vec::new();
        for (person, level) in people {
            events.extend(self.invite_one(account, person, *level, by));
        }
        events
    }

    /// One invite (of `inviteMembers`, of `newAccount`): the person, the
    /// members and the account are told.
    fn invite_one(&mut self, account: &str, person: &str, level: u32, by: &str) -> Vec<Vec<u8>> {
        let record = self.accounts.get_mut(account).unwrap();
        record.invites.retain(|(p, _, _)| p != person);
        record
            .invites
            .push((person.to_string(), level, by.to_string()));
        record.invites.sort();
        let told = auth_multi_core::told_of_an_invite(
            n(account),
            n(person),
            &self.member_numbers(account),
        );
        if told.contains(&self.reader()) {
            vec![self.invited(account, person)]
        } else {
            vec![]
        }
    }

    /// `newAccount`: the maker is its only member; the others are invited. What it needs now is what one approver allows.
    pub fn new_account(
        &mut self,
        name: &str,
        maker: &str,
        needed: u32,
        control: u32,
        invited: &[(&str, u32)],
    ) -> Vec<Vec<u8>> {
        self.block += 1;
        let (now, now_control) = auth_multi_core::numbers_in_force(needed as u8, control as u8, 1);
        self.accounts.insert(
            name.to_string(),
            Account {
                members: vec![(maker.to_string(), 3)],
                needed: now as u32,
                control: now_control as u32,
                wanted: Some((needed, control)),
                ..Account::default()
            },
        );
        let mut events = self.published(name, &[]);
        for (person, level) in invited {
            events.extend(self.invite_one(name, person, *level, maker));
        }
        events
    }

    fn close_invite(&mut self, account: &str, person: &str, how: u8) -> Vec<Vec<u8>> {
        let told = auth_multi_core::told_of_an_invite(
            n(account),
            n(person),
            &self.member_numbers(account),
        );
        let record = self.accounts.get_mut(account).unwrap();
        let before = record.invites.len();
        record.invites.retain(|(p, _, _)| p != person);
        assert_ne!(before, record.invites.len(), "no such invite");
        if told.contains(&self.reader()) {
            vec![carried(AuthMultiUi::InviteClosed {
                account: n(account),
                person: n(person),
                how,
            })]
        } else {
            vec![]
        }
    }

    /// `declineInvite` (2) or `withdrawInvite` (3).
    pub fn end_invite(&mut self, account: &str, person: &str, how: u8) -> Vec<Vec<u8>> {
        self.block += 1;
        self.close_invite(account, person, how)
    }

    /// `acceptInvite`: the invite ends, the person is a member at the level
    /// invited, the numbers are raised toward what was asked, and the
    /// members are told again.
    pub fn accept_invite(&mut self, account: &str, person: &str) -> Vec<Vec<u8>> {
        self.block += 1;
        let before = self.member_numbers(account);
        let level = self.accounts[account]
            .invites
            .iter()
            .find(|(p, _, _)| p == person)
            .expect("the invite")
            .1;
        let mut events = self.close_invite(account, person, auth_multi_core::INVITE_ACCEPTED);
        let record = self.accounts.get_mut(account).unwrap();
        record.members.push((person.to_string(), level));
        if let Some((needed, control)) = record.wanted {
            let (now, now_control) = auth_multi_core::numbers_in_force(
                needed as u8,
                control as u8,
                record.approvers().len(),
            );
            record.needed = now as u32;
            record.control = now_control as u32;
        }
        events.extend(self.published(account, &before));
        events
    }

    fn record_changed(&self, account: &str) -> Vec<u8> {
        let record = &self.accounts[account];
        carried(AuthMultiUi::RecordChanged {
            account: n(account),
            members: psio::pssz::BoundedList(
                record
                    .members
                    .iter()
                    .map(|(member, level)| MemberLevel {
                        account: n(member),
                        level: *level as u8,
                    })
                    .collect(),
            ),
            keys: record.keys as u8,
            needed: record.needed as u8,
            control: record.control as u8,
            public: record.public,
        })
    }

    /// `setRecord`, in the node's next block: the votes of whoever no
    /// longer approves are dropped; the members now and the account are
    /// told the record whole (7), a member that was removed is told that
    /// (9) and not the record, and all of them that its members changed (6).
    /// What comes back is what the subscriber (`reader`) is sent.
    ///
    /// IT ADDS NO ACCOUNT, as the service: every member named is one of
    /// the account already (`auth_multi_core::named_but_no_member`), or it
    /// is refused. (An account the node does not have yet is put there
    /// with these members: where a test starts from.)
    pub fn set_record(
        &mut self,
        account: &str,
        members: &[(&str, u32)],
        needed: u32,
        control: u32,
    ) -> Vec<Vec<u8>> {
        if self.accounts.contains_key(account) {
            let named: Vec<AccountNumber> = members.iter().map(|(member, _)| n(member)).collect();
            if let Some(name) =
                auth_multi_core::named_but_no_member(&self.member_numbers(account), &named)
            {
                panic!("{}", auth_multi_core::not_a_member_text(name));
            }
        }
        self.block += 1;
        let record = self.accounts.entry(account.to_string()).or_default();
        let before: Vec<AccountNumber> =
            record.members.iter().map(|(member, _)| n(member)).collect();
        record.members = members
            .iter()
            .map(|(member, level)| (member.to_string(), *level))
            .collect();
        record.needed = needed;
        record.control = control;
        let approvers = record.approvers();
        for proposal in &mut record.proposals {
            proposal.approved.retain(|m| approvers.contains(m));
            proposal.rejected.retain(|m| approvers.contains(m));
        }
        record.wanted = None;
        self.published(account, &before)
    }

    /// `propose`: the proposer's own approval is on it if they approve.
    pub fn propose(
        &mut self,
        account: &str,
        proposer: &str,
        reason: &str,
        methods: &[(&str, &str)],
    ) -> (u64, Vec<Vec<u8>>) {
        self.block += 1;
        self.next_id += 1;
        let id = 30 + self.next_id;
        let record = self.accounts.get_mut(account).unwrap();
        let approved = record.approvers().contains(&proposer.to_string());
        let control = methods.iter().any(|(_, method)| *method == "setRecord");
        let expires = 1_800_000_000 + id as u32;
        record.proposals.push(Proposal {
            id,
            proposer: proposer.to_string(),
            reason: reason.to_string(),
            expires,
            control,
            approved: if approved {
                vec![proposer.to_string()]
            } else {
                vec![]
            },
            rejected: vec![],
            // (The service keeps a method as its number, and the query
            // service says that number's name: capitals are not in it.)
            methods: methods
                .iter()
                .map(|(service, method)| {
                    (service.to_string(), MethodNumber::from(*method).to_string())
                })
                .collect(),
        });
        let made = carried(AuthMultiUi::ProposalMade {
            id,
            account: n(account),
            proposer: n(proposer),
            reason: psio::pssz::BoundedString(reason.to_string()),
            expires,
            control,
            approved,
            methods: psio::pssz::BoundedList(
                methods
                    .iter()
                    .map(|(service, method)| Method {
                        service: n(service),
                        method: MethodNumber::from(*method),
                    })
                    .collect(),
            ),
        });
        (id, vec![acted(0, id, account, proposer, None), made])
    }

    fn find(&mut self, id: u64) -> (String, &mut Account) {
        let (name, record) = self
            .accounts
            .iter_mut()
            .find(|(_, record)| record.proposals.iter().any(|p| p.id == id))
            .expect("the proposal");
        (name.clone(), record)
    }

    /// `approve`: the approval is added, the member's rejection dropped.
    pub fn approve(&mut self, id: u64, member: &str) -> Vec<Vec<u8>> {
        self.block += 1;
        let (account, record) = self.find(id);
        let proposal = record.proposals.iter_mut().find(|p| p.id == id).unwrap();
        assert!(
            !proposal.approved.iter().any(|m| m == member),
            "already approved"
        );
        proposal.approved.push(member.to_string());
        proposal.rejected.retain(|m| m != member);
        vec![acted(1, id, &account, member, None)]
    }

    /// `reject`: the rejection is added, the member's approval dropped; it
    /// is closed when it can no longer pass.
    pub fn reject(&mut self, id: u64, member: &str) -> Vec<Vec<u8>> {
        self.block += 1;
        let (account, record) = self.find(id);
        let approvers = record.approvers().len() as u32;
        let (needed, control) = (record.needed, record.control);
        let proposal = record.proposals.iter_mut().find(|p| p.id == id).unwrap();
        proposal.rejected.push(member.to_string());
        proposal.approved.retain(|m| m != member);
        let needs = if proposal.control { control } else { needed };
        let closed = proposal.rejected.len() as u32 + needs > approvers;
        if closed {
            record.proposals.retain(|p| p.id != id);
        }
        vec![acted(3, id, &account, member, Some(closed))]
    }

    /// The proposal is gone: sent (2), withdrawn (4) or expired (5).
    pub fn close(&mut self, id: u64, index: u8, actor: &str) -> Vec<Vec<u8>> {
        self.block += 1;
        let (account, record) = self.find(id);
        record.proposals.retain(|p| p.id != id);
        vec![acted(index, id, &account, actor, None)]
    }

    /// `sharedOf(person)`, as `auth-multi+1` answers it: every account is
    /// said as the text of its number ([`said`]), and the person asked
    /// about is found by number (the service takes a name or that text).
    pub fn shared_of(&self, person: &str) -> String {
        let person = n(person);
        let texts = |names: &[String]| names.iter().map(|name| said(name)).collect::<Vec<_>>();
        // (A table lists its accounts by number, which is not the alphabet.)
        let mut by_number: Vec<(&String, &Account)> = self.accounts.iter().collect();
        by_number.sort_by_key(|(name, _)| n(name).value);
        let invites: Vec<serde_json::Value> = by_number
            .iter()
            .filter_map(|(name, record)| {
                let (_, level, by) = record.invites.iter().find(|(p, _, _)| n(p) == person)?;
                Some(serde_json::json!({
                    "account": said(name),
                    "by": said(by),
                    "level": level,
                    "members": record.members.iter().map(|(account, level)| serde_json::json!({"account": said(account), "level": level})).collect::<Vec<_>>(),
                    "needed": record.needed,
                    "wanted": record.wanted.map_or(record.needed, |(needed, _)| needed.max(record.needed)),
                }))
            })
            .collect();
        let rows: Vec<serde_json::Value> = by_number
            .iter()
            .filter(|(_, record)| record.members.iter().any(|(member, _)| n(member) == person))
            .map(|(name, record)| {
                serde_json::json!({
                    "account": said(name),
                    "members": record.members.iter().map(|(account, level)| serde_json::json!({"account": said(account), "level": level})).collect::<Vec<_>>(),
                    "keys": record.keys,
                    "needed": record.needed,
                    "control": record.control,
                    "public": record.public,
                    "proposals": record.proposals.iter().map(|p| serde_json::json!({
                        "id": p.id.to_string(),
                        "proposer": said(&p.proposer),
                        "reason": p.reason,
                        "expires": p.expires,
                        "control": p.control,
                        "approved": texts(&p.approved),
                        "rejected": texts(&p.rejected),
                        "methods": p.methods.iter().map(|(service, method)| serde_json::json!({"service": said(service), "method": method})).collect::<Vec<_>>(),
                    })).collect::<Vec<_>>(),
                    "invites": record.invites.iter().map(|(person, level, by)| serde_json::json!({"person": said(person), "level": level, "by": said(by)})).collect::<Vec<_>>(),
                })
            })
            .collect();
        serde_json::json!({ "data": { "sharedOf": rows, "invitesTo": invites } }).to_string()
    }
}

/// larimerllc: alice, bob and carol approve, 2 of 3 (3 for a change of
/// control); dave may view. One proposal of bob's is open.
pub fn sample() -> Node {
    let mut node = Node {
        block: 40,
        ..Node::default()
    };
    node.set_record(
        "larimerllc",
        &[("alice", 3), ("bob", 3), ("carol", 3), ("dave", 1)],
        2,
        3,
    );
    node.propose("larimerllc", "bob", "rent for May", &[("tokens", "credit")]);
    node
}

#[derive(Default)]
pub struct Host {
    pub node: Node,
    pub user: String,
    /// The queries the plugin had the host read (`read`, `read_at`).
    pub reads: Vec<String>,
    /// The plain queries the plugin had the host make (`query`).
    pub queries: Vec<String>,
    /// What the node answers a plain query that holds the text: (text, the
    /// answer's JSON), the first that fits. A query none fits is refused as
    /// one the person may not see.
    pub answers: Vec<(String, String)>,
    /// Every transaction the plugin had the host submit (answered or held).
    pub submitted: Vec<Vec<Action>>,
    /// Transactions are not answered until `applied` or `refused`.
    pub hold_transactions: bool,
    held: Vec<u64>,
    /// The events the plugin told its views, by name.
    pub events: Vec<String>,
    /// The same with what each said: (name, packed arguments), in order.
    pub told_whole: Vec<(String, Vec<u8>)>,
    /// THE HOST'S ANSWERS ABOUT NAMES (`account_names`, `account_of`), as
    /// every host gives them: the node's rows are the node's names
    /// (`Node::names`, less `Node::unregistered`).
    pub names: psibase_client_plugin::names::testing::Played,
    /// Every `account_names` the plugin asked the host: the numbers, in order.
    pub name_calls: Vec<Vec<u64>>,
    /// The host fails `account_names` with these words (a host without the call).
    pub names_fail: Option<String>,
    /// How often the plugin asked the host for a pause.
    pub pauses: usize,
    /// Every subscription the plugin made: (request, query), in order.
    pub subscriptions: Vec<(u64, String)>,
    /// A subscription is not answered when it is made: the test says how
    /// it goes (`answer_subscription`, `block`, `end_subscription`).
    /// Otherwise the node answers it at once and its next block follows.
    pub hold_subscriptions: bool,
    replies: BTreeMap<u64, Envelope>,
    items: BTreeMap<u64, Vec<Live>>,
    next: u64,
}

impl Host {
    /// alice is signed in, with the node as given.
    pub fn start(node: Node) -> Host {
        Host::start_with(node, "alice", false)
    }

    pub fn start_with(node: Node, user: &str, hold_subscriptions: bool) -> Host {
        broker::reset();
        let mut host = Host {
            node,
            user: user.to_string(),
            hold_subscriptions,
            next: 10,
            ..Host::default()
        };
        broker::login(plugin, user, APP, "c0ffee");
        host.serve();
        host
    }

    fn stamp(&self) -> Option<Stamp> {
        Some(Stamp {
            number: self.node.block,
            id: "ab".repeat(32),
        })
    }

    fn answer(&self, query: &str) -> String {
        let at = query
            .find("sharedOf(person: \"")
            .expect("the picture's query");
        let rest = &query[at + "sharedOf(person: \"".len()..];
        self.node.shared_of(&rest[..rest.find('"').unwrap()])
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
                    self.told_whole
                        .push((envelope.method.clone(), envelope.body.clone()));
                }
                if envelope.to != HOST || envelope.request == 0 {
                    continue;
                }
                let body = match envelope.method.as_str() {
                    "read" | "read_at" => {
                        let request = if envelope.method == "read" {
                            psio::from_pssz::<args::read>(&envelope.body)
                                .unwrap()
                                .request
                        } else {
                            psio::from_pssz::<args::read_at>(&envelope.body)
                                .unwrap()
                                .request
                        };
                        let query = String::from_utf8(request.body).unwrap();
                        let answer = self.answer(&query);
                        self.reads.push(query);
                        psio::to_pssz(&Stamped {
                            body: answer.into_bytes(),
                            block: self.stamp(),
                        })
                    }
                    // (What `approve` answers with: asked of the node after the fact.)
                    "query" => {
                        let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                        let query = String::from_utf8(a.request.body).unwrap();
                        let answer = self
                            .answers
                            .iter()
                            .find(|(part, _)| query.contains(part.as_str()))
                            .map(|(_, answer)| answer.clone().into_bytes())
                            .unwrap_or_else(|| {
                                br#"{"errors":[{"message":"only a member of the account may see it"}]}"#
                                    .to_vec()
                            });
                        self.queries.push(query);
                        psio::to_pssz(&answer)
                    }
                    "submit" => {
                        let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                        self.submitted.push(a.actions);
                        if self.hold_transactions {
                            self.held.push(envelope.request);
                            continue;
                        }
                        self.node.block += 1;
                        psio::to_pssz(&Applied {
                            id: "cd".repeat(32),
                            block: self.stamp(),
                        })
                    }
                    "sleep" => {
                        self.pauses += 1;
                        continue;
                    }
                    // (A page of the app is shown: the approval page of a send that waits.)
                    "present" => psio::to_pssz(&()),
                    "subscribe" => {
                        let a: args::subscribe = psio::from_pssz(&envelope.body).unwrap();
                        let query = String::from_utf8(a.request.body).unwrap();
                        self.subscriptions.push((envelope.request, query.clone()));
                        if !self.hold_subscriptions {
                            let block = self.node.block;
                            for update in [
                                Update {
                                    block,
                                    answer: Some(self.answer(&query).into_bytes()),
                                    events: vec![],
                                    time: None,
                                },
                                Update {
                                    block: block + 1,
                                    answer: None,
                                    events: vec![],
                                    time: None,
                                },
                            ] {
                                broker::reply(
                                    plugin,
                                    envelope.request,
                                    NEXT,
                                    psio::to_pssz(&update),
                                );
                            }
                            self.node.block += 1;
                        }
                        continue;
                    }
                    "account_names" | "account_of" => {
                        if envelope.method == "account_names" {
                            let a: args::account_names = psio::from_pssz(&envelope.body).unwrap();
                            self.name_calls.push(a.numbers);
                        }
                        let answer = match &self.names_fail {
                            Some(why) => Err(psibase_client_plugin::failure(
                                psibase_client_plugin::kind::HOST,
                                why,
                            )),
                            None => {
                                for name in self.node.names() {
                                    if !self.node.unregistered.contains(&name) {
                                        self.names.register(&name);
                                    }
                                }
                                self.names
                                    .host_call(APP, &envelope.method, &envelope.body)
                                    .unwrap()
                            }
                        };
                        match answer {
                            Ok(body) => body,
                            Err(why) => {
                                broker::reply(plugin, envelope.request, ERROR, psio::to_pssz(&why));
                                continue;
                            }
                        }
                    }
                    other => panic!("the plugin asked the host for {other}"),
                };
                broker::reply(plugin, envelope.request, OK, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    /// The transactions that were held are applied, in the node's next block.
    pub fn applied(&mut self) {
        for request in std::mem::take(&mut self.held) {
            self.node.block += 1;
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
        let request = self.subscriptions.last().expect("a subscription").0;
        broker::reply(plugin, request, NEXT, psio::to_pssz(&update));
        self.serve();
    }

    /// The newest subscription's query is answered, at the node's block.
    pub fn answer_subscription(&mut self) {
        let query = self.subscriptions.last().expect("a subscription").1.clone();
        self.update(Update {
            block: self.node.block,
            answer: Some(self.answer(&query).into_bytes()),
            events: vec![],
            time: None,
        });
    }

    /// The node's block as it is now, with these events of the service in
    /// it, as a subscriber is sent it.
    pub fn block(&mut self, events: Vec<Vec<u8>>) {
        self.update(Update {
            block: self.node.block,
            answer: None,
            events,
            time: None,
        });
    }

    /// The newest subscription's query is answered at the node's block,
    /// which the host knows as the head: the update says that block's
    /// time (its header's, seconds).
    pub fn answer_subscription_at(&mut self, time: u32) {
        let query = self.subscriptions.last().expect("a subscription").1.clone();
        self.update(Update {
            block: self.node.block,
            answer: Some(self.answer(&query).into_bytes()),
            events: vec![],
            time: Some(time),
        });
    }

    /// The node's NEXT block, whose time is `time`, with these events of
    /// the service in it (often none: the host says every block).
    pub fn block_at(&mut self, time: u32, events: Vec<Vec<u8>>) {
        self.node.block += 1;
        self.update(Update {
            block: self.node.block,
            answer: None,
            events,
            time: Some(time),
        });
    }

    /// The newest subscription ends, as the host says an end of `kind`.
    pub fn end_subscription(&mut self, kind: &str) {
        let request = self.subscriptions.last().expect("a subscription").0;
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

    /// The reply to `request`, if it has come: the answer's bytes, or the
    /// failure's words.
    pub fn reply(&mut self, request: u64) -> Option<Result<Vec<u8>, String>> {
        self.replies.remove(&request).map(|reply| {
            if reply.method == OK {
                Ok(reply.body)
            } else {
                Err(psio::from_pssz::<String>(&reply.body).unwrap_or_default())
            }
        })
    }

    /// The app's own view opens a live query. Its number.
    pub fn open(&mut self, query: Vec<u8>) -> u64 {
        self.send(APP, VIEW, "live", psio::to_pssz(&(query,)))
    }

    /// The app's own view has the person accept (or decline) the invite of `account`.
    pub fn answer_invite(&mut self, account: &str, accept: bool) -> u64 {
        self.send(
            APP,
            VIEW,
            if accept {
                "accept_invite"
            } else {
                "decline_invite"
            },
            psio::to_pssz(&(account.to_string(),)),
        )
    }

    /// The app's own view has the person make a shared account.
    pub fn create(&mut self, name: &str, needed: u8, control: u8, invited: &[(&str, &str)]) -> u64 {
        let invited: Vec<auth_multi_client_plugin::api::Invite> = invited
            .iter()
            .map(|(person, level)| auth_multi_client_plugin::api::Invite {
                person: person.to_string(),
                level: level.to_string(),
            })
            .collect();
        self.send(
            APP,
            VIEW,
            "create",
            psio::to_pssz(&(name.to_string(), needed, control, invited)),
        )
    }

    /// The app's own view has the person approve `id`. The request's number.
    pub fn approve(&mut self, id: u64) -> u64 {
        self.send(APP, VIEW, "approve", psio::to_pssz(&(id,)))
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

    /// How often the views were told `event` since last asked.
    pub fn told(&mut self, event: &str) -> usize {
        let count = self.events.iter().filter(|e| *e == event).count();
        self.events.retain(|e| e != event);
        count
    }
}

/// A query prepared against the schema the plugin publishes, as a view
/// has it when it is built; here, with the compiler at hand.
pub struct Prepared {
    schema: psio::graphql::GqlSchema,
    query: psio::graphql::Query,
}

impl Prepared {
    pub fn new(text: &str) -> Prepared {
        let schema =
            psio::graphql::GqlSchema::from_bytes(auth_multi_client_plugin::api::live::SCHEMA)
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

    /// The request's bytes.
    pub fn request(&self) -> Vec<u8> {
        let values = psio::graphql::variables_from_json("{}").unwrap();
        self.query.request(&self.schema, &values, None).unwrap()
    }

    /// What an answer says, as the GraphQL response it is.
    pub fn read(&self, answer: &[u8]) -> serde_json::Value {
        serde_json::from_str(
            &self
                .query
                .response_json(&self.schema, None, answer)
                .unwrap(),
        )
        .unwrap()
    }
}

/// Everything the page of shared accounts watches.
pub const SHARED: &str = "{ creating invites { account by level people { account level } needed wanted accepting declining } shared { account people { account level } keys needed control public invited { account level by } waiting { id proposer reason expires control approved rejected needed yours pending sends { service method } ready sendable } } }";

/// What a plugin that starts now, with the node as it is, answers
/// [`SHARED`] with for `user`: a fresh read, in an instance of its own.
pub fn fresh(node: &Node, user: &str) -> serde_json::Value {
    fresh_all(node, user)["shared"].clone()
}

/// The same, with the invites to `user`: `{ shared, invites, creating }`.
pub fn fresh_all(node: &Node, user: &str) -> serde_json::Value {
    let (node, user) = (node.clone(), user.to_string());
    std::thread::spawn(move || {
        let mut host = Host::start_with(node, &user, false);
        let shared = Prepared::new(SHARED);
        let page = host.open(shared.request());
        let item = host.item(page);
        assert_eq!(host.subscriptions.len() + host.reads.len(), 1);
        let data = shared.read(&item.answer)["data"].clone();
        serde_json::json!({ "shared": data["shared"], "invites": data["invites"], "creating": data["creating"] })
    })
    .join()
    .unwrap()
}

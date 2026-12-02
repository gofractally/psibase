//! The broker: carries every message between views, client plugins and the
//! host's services, and enforces who may talk to whom.
//!
//! This is the policy, with no I/O in it: modules are behind [`ModuleIo`]
//! and the host's services are calls handed to whoever drives the broker
//! ([`Broker::pump`] returns them; [`Broker::host_reply`] answers them). It
//! is what a browser's supervisor would implement the same way.
//!
//! The rules:
//! - **One user per broker.** Every instance is told the same user at its
//!   start; there is no way to tell one anything else later.
//! - **`login` first.** An instance's first message is
//!   `login(user, service, chain)`, once.
//! - **`from` is the broker's.** Whatever a module writes there is replaced.
//! - **A view talks only to its own app's plugin** (and to the screen).
//! - **Instances and requests.** Every request gets a number of the
//!   broker's; a reply is delivered only while that request is open and its
//!   requester is the same instance that asked. A reply that comes after a
//!   timeout, or for an instance that has ended, is dropped.
//! - **Origin.** Each request records the app whose view started the chain
//!   it belongs to; the callee is told.
//! - **Timeouts.** A request between modules that is not answered in time
//!   is answered by the broker with a failure.
//! - **A plugin names actions of its own service only.** An action a plugin
//!   adds to a transaction has a method and arguments; the service is the
//!   plugin's, written by the broker.
//! - **One transaction across plugins.** A plugin opens a transaction and
//!   may pass its handle, in a message, to another app's plugin, which adds
//!   actions of its own service. Only a plugin that is serving a request
//!   that descends from the opener's can add; only the opener submits; the
//!   transaction ends with the request the opener was serving.
//! - **When the user is asked.** Not for a transaction the signed-in user's
//!   own view started at its own app's plugin with actions of that app's
//!   service only: being signed in is the approval. For everything that
//!   crosses apps the driver is told to ask ([`HostCall::confirm`]).

use anyhow::Result;
use psibase_client_plugin::envelope::{self, Envelope, ERROR, HOST, LOGIN, NEXT, OK, VIEWS};
use psibase_client_plugin::host::api::args;
use psio::{JsonText, PsszPack, PsszUnpack};
use std::collections::{HashMap, VecDeque};

/// How long a module may take to answer another.
pub const REQUEST_TIMEOUT_MS: u64 = 120_000;

/// The most actions of one transaction.
pub const MAX_ACTIONS: usize = 64;

/// The host service the broker hands the driver for a transaction: its
/// body is a packed [`Submit`].
pub const SUBMIT: &str = "submit";

/// An action of a transaction, with the service the broker wrote: the app
/// of the plugin that added it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, JsonText)]
pub struct TxAction {
    pub service: String,
    pub method: String,
    pub data: Vec<u8>,
}

/// One transaction for the driver to sign and push, as the signed-in user.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, JsonText)]
pub struct Submit {
    pub actions: Vec<TxAction>,
}

/// A transaction that is open: actions are being added.
struct Tx {
    opener: String,
    opener_instance: u64,
    /// The request the opener was serving when it opened it: the
    /// transaction ends with it. None: opened by a task of the plugin's own.
    request: Option<u64>,
    actions: Vec<TxAction>,
}

/// A loaded module: one envelope in, the envelopes it sent out.
pub trait ModuleIo {
    fn deliver(&mut self, envelope: &Envelope) -> Result<Vec<Envelope>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plugin,
    View,
}

struct Member {
    app: String,
    kind: Kind,
    instance: u64,
    module: Box<dyn ModuleIo>,
    /// Stopped (it trapped): nothing more is delivered to this start of it.
    dead: bool,
}

/// An open request.
#[derive(Debug, Clone)]
struct Pending {
    /// Who asked: a member's address, or an outside caller's.
    requester: String,
    requester_instance: u64,
    /// The number the requester gave it.
    local: u64,
    /// Who is to answer.
    callee: String,
    origin: String,
    /// 0: no limit (the host answers in its own time).
    deadline: u64,
    /// The request the requester was serving when it made this one.
    parent: Option<u64>,
}

/// A request to one of the host's own services, for the driver to perform.
#[derive(Debug, Clone)]
pub struct HostCall {
    /// What to answer it by.
    pub id: u64,
    /// The asking module's address and what it is.
    pub from: String,
    pub app: String,
    pub kind: Kind,
    pub origin: String,
    pub method: String,
    pub body: Vec<u8>,
    /// A notification: there is nobody to answer.
    pub notification: bool,
    /// For [`SUBMIT`]: the user is to be asked before it is signed (it
    /// crosses apps). False: the signed-in user's own view asked its own
    /// app's plugin for actions of that app's service; nothing is asked.
    pub confirm: bool,
}

/// What reached somebody who is not a module: a reply to a request made
/// from outside ([`Broker::request_as`]), or an event for an app's views
/// when the listener stands in for one.
#[derive(Debug, Clone)]
pub struct Outside {
    pub to: String,
    pub from: String,
    /// The outside request this answers, if it is a reply.
    pub in_reply_to: Option<u64>,
    pub method: String,
    pub body: Vec<u8>,
}

/// Loads an app's client plugin when something first addresses it.
pub type Loader = Box<dyn FnMut(&str) -> Result<Box<dyn ModuleIo>>>;

#[derive(Default)]
pub struct Counters {
    /// Replies dropped because nobody was waiting any more.
    pub stale_replies: u64,
    /// Messages dropped because they were not the sender's to send.
    pub refused: u64,
}

pub struct Broker {
    user: String,
    chain: String,
    members: HashMap<String, Member>,
    pending: HashMap<u64, Pending>,
    txs: HashMap<u64, Tx>,
    next_id: u64,
    next_instance: u64,
    /// (sender's address, what it sent)
    queue: VecDeque<(String, Envelope)>,
    host_calls: Vec<HostCall>,
    outside: Vec<Outside>,
    /// Apps for which events to views also go outside (`clpsi call` is the view).
    listening: Vec<String>,
    loader: Option<Loader>,
    pub counters: Counters,
    now: u64,
    pub log: Vec<String>,
}

impl Broker {
    /// A broker is for one user (empty: nobody is signed in) on one network.
    pub fn new(user: &str, chain: &str) -> Broker {
        Broker {
            user: user.to_string(),
            chain: chain.to_string(),
            members: HashMap::new(),
            pending: HashMap::new(),
            txs: HashMap::new(),
            next_id: 0,
            next_instance: 0,
            queue: VecDeque::new(),
            host_calls: Vec::new(),
            outside: Vec::new(),
            listening: Vec::new(),
            loader: None,
            counters: Counters::default(),
            now: 0,
            log: Vec::new(),
        }
    }

    pub fn user(&self) -> &str {
        &self.user
    }

    pub fn set_loader(&mut self, loader: Loader) {
        self.loader = Some(loader);
    }

    pub fn set_now(&mut self, now_ms: u64) {
        self.now = now_ms;
    }

    pub fn has(&self, address: &str) -> bool {
        self.members.get(address).map_or(false, |m| !m.dead)
    }

    pub fn instance_of(&self, address: &str) -> Option<u64> {
        self.members.get(address).map(|m| m.instance)
    }

    /// Events an app's plugin emits to its views are also handed outside.
    pub fn listen(&mut self, app: &str) {
        self.listening.push(app.to_string());
    }

    /// Starts an app's client plugin: a new instance, and its `login`.
    pub fn add_plugin(&mut self, app: &str, module: Box<dyn ModuleIo>) {
        self.add(app.to_string(), app, Kind::Plugin, module);
    }

    /// Starts an app's view.
    pub fn add_view(&mut self, app: &str, module: Box<dyn ModuleIo>) {
        self.add(envelope::view_address(app), app, Kind::View, module);
    }

    fn add(&mut self, address: String, app: &str, kind: Kind, module: Box<dyn ModuleIo>) {
        self.end_instance(&address, "the module was started again");
        self.next_instance += 1;
        let instance = self.next_instance;
        self.members
            .insert(address.clone(), Member { app: app.to_string(), kind, instance, module, dead: false });
        let login = Envelope {
            instance,
            from: HOST.to_string(),
            to: address.clone(),
            method: LOGIN.to_string(),
            body: psio::to_pssz(&(self.user.clone(), app.to_string(), self.chain.clone())),
            ..Envelope::default()
        };
        self.hand(&address, login);
    }

    /// What ends with an instance: the requests it made are forgotten (their
    /// replies will be dropped) and the requests it was to answer fail.
    fn end_instance(&mut self, address: &str, why: &str) {
        let Some(member) = self.members.get(address) else { return };
        let instance = member.instance;
        let mut failed = Vec::new();
        self.pending.retain(|id, p| {
            if p.requester == address && p.requester_instance == instance {
                return false;
            }
            if p.callee == address {
                failed.push(*id);
            }
            true
        });
        for id in failed {
            self.fail(id, why);
        }
    }

    /// Delivers to a member and queues what it sends in turn.
    fn hand(&mut self, address: &str, envelope: Envelope) {
        let Some(member) = self.members.get_mut(address) else { return };
        if member.dead || member.instance != envelope.instance {
            return;
        }
        match member.module.deliver(&envelope) {
            Ok(sent) => {
                for out in sent {
                    self.queue.push_back((address.to_string(), out));
                }
            }
            Err(error) => {
                member.dead = true;
                self.log.push(format!("{address} stopped: {error:#}"));
                self.end_instance(address, "the module stopped");
            }
        }
    }

    /// A message to a view or a plugin from the host itself (a key, a
    /// resize): a notification, from `host`.
    pub fn notify(&mut self, address: &str, method: &str, body: Vec<u8>) {
        let Some(instance) = self.instance_of(address) else { return };
        let envelope = Envelope {
            instance,
            from: HOST.to_string(),
            to: address.to_string(),
            method: method.to_string(),
            body,
            ..Envelope::default()
        };
        self.hand(address, envelope);
    }

    /// A request made from outside any module, as `from` (`clpsi call` asks
    /// as the app's own view). Its reply comes out of [`Broker::take_outside`]
    /// with `in_reply_to` the number returned here.
    pub fn request_as(&mut self, from: &str, to: &str, method: &str, body: Vec<u8>) -> u64 {
        self.next_id += 1;
        let local = self.next_id;
        let envelope = Envelope {
            request: local,
            to: to.to_string(),
            method: method.to_string(),
            body,
            ..Envelope::default()
        };
        self.route_request(from, envelope::app_of(from).to_string(), Kind::View, 0, envelope);
        local
    }

    /// Answers a host call: `method` is `ok`, `error` or `next` (more follow).
    pub fn host_reply(&mut self, id: u64, method: &str, body: Vec<u8>) {
        self.reply(HOST, id, method, body);
    }

    pub fn host_fail(&mut self, id: u64, why: &str) {
        self.reply(HOST, id, ERROR, psio::to_pssz(&why.to_string()));
    }

    /// Whether a host call is still wanted (its asker has not ended).
    pub fn is_open(&self, id: u64) -> bool {
        self.pending.contains_key(&id)
    }

    fn fail(&mut self, id: u64, why: &str) {
        let Some(callee) = self.pending.get(&id).map(|p| p.callee.clone()) else { return };
        self.reply(&callee, id, ERROR, psio::to_pssz(&why.to_string()));
    }

    /// A reply from `from` to the open request `id`.
    fn reply(&mut self, from: &str, id: u64, method: &str, body: Vec<u8>) {
        let Some(pending) = self.pending.get(&id) else {
            self.counters.stale_replies += 1;
            return;
        };
        if pending.callee != from {
            // Not the one that was asked.
            self.counters.refused += 1;
            return;
        }
        let pending = if method == NEXT { pending.clone() } else { self.pending.remove(&id).unwrap() };
        match self.members.get(&pending.requester) {
            Some(member) => {
                if member.instance != pending.requester_instance {
                    self.pending.remove(&id);
                    self.counters.stale_replies += 1;
                    return;
                }
                let envelope = Envelope {
                    instance: member.instance,
                    in_reply_to: Some(pending.local),
                    from: from.to_string(),
                    to: pending.requester.clone(),
                    method: method.to_string(),
                    body,
                    ..Envelope::default()
                };
                self.hand(&pending.requester, envelope);
            }
            None => self.outside.push(Outside {
                to: pending.requester,
                from: from.to_string(),
                in_reply_to: Some(pending.local),
                method: method.to_string(),
                body,
            }),
        }
    }

    fn refuse(&mut self, sender: &str, instance: u64, envelope: &Envelope, why: &str) {
        self.counters.refused += 1;
        if envelope.request == 0 {
            self.log.push(format!("{sender}: {} to {} refused: {why}", envelope.method, envelope.to));
            return;
        }
        let reply = Outside {
            to: sender.to_string(),
            from: HOST.to_string(),
            in_reply_to: Some(envelope.request),
            method: ERROR.to_string(),
            body: psio::to_pssz(&why.to_string()),
        };
        if self.members.contains_key(sender) {
            let envelope = Envelope {
                instance,
                in_reply_to: reply.in_reply_to,
                from: reply.from,
                to: reply.to,
                method: reply.method,
                body: reply.body,
                ..Envelope::default()
            };
            self.hand(sender, envelope);
        } else {
            self.outside.push(reply);
        }
    }

    /// Routes a request or notification from `sender`.
    fn route_request(&mut self, sender: &str, app: String, kind: Kind, instance: u64, envelope: Envelope) {
        // On whose behalf: a view's requests are its own app's; a plugin's
        // are whoever's the request it is serving was.
        let origin = match kind {
            Kind::View => app.clone(),
            Kind::Plugin => envelope
                .on_behalf_of
                .and_then(|id| self.pending.get(&id))
                .filter(|p| p.callee == sender)
                .map(|p| p.origin.clone())
                .unwrap_or_else(|| app.clone()),
        };
        // The request the sender is serving, if it says one that is its own.
        let serving = envelope.on_behalf_of.filter(|id| self.pending.get(id).map_or(false, |p| p.callee == sender));
        let to = envelope.to.clone();
        if to == HOST {
            let notification = envelope.request == 0;
            let mut id = 0;
            if !notification {
                self.next_id += 1;
                id = self.next_id;
                self.pending.insert(
                    id,
                    Pending {
                        requester: sender.to_string(),
                        requester_instance: instance,
                        local: envelope.request,
                        callee: HOST.to_string(),
                        origin: origin.clone(),
                        deadline: 0,
                        parent: serving,
                    },
                );
            }
            let call = HostCall {
                id,
                from: sender.to_string(),
                app,
                kind,
                origin,
                method: envelope.method,
                body: envelope.body,
                notification,
                confirm: false,
            };
            // Transactions are the broker's own: who may add what is policy.
            if kind == Kind::Plugin && matches!(call.method.as_str(), "submit" | "tx_open" | "tx_add" | "tx_submit" | "tx_drop") {
                return self.transaction(call, instance, serving);
            }
            self.host_calls.push(call);
            return;
        }
        if to == VIEWS {
            // An event: from a plugin to its own app's views, nobody else's.
            if kind != Kind::Plugin || envelope.request != 0 {
                return self.refuse(sender, instance, &envelope, "only a plugin's events go to views");
            }
            let view = envelope::view_address(&app);
            if self.listening.contains(&app) {
                self.outside.push(Outside {
                    to: view.clone(),
                    from: sender.to_string(),
                    in_reply_to: None,
                    method: envelope.method.clone(),
                    body: envelope.body.clone(),
                });
            }
            if let Some(view_instance) = self.instance_of(&view) {
                let event = Envelope {
                    instance: view_instance,
                    from: sender.to_string(),
                    to: view.clone(),
                    method: envelope.method,
                    body: envelope.body,
                    ..Envelope::default()
                };
                self.hand(&view, event);
            }
            return;
        }
        // To an app's plugin.
        if envelope::is_view(&to) || to.is_empty() {
            return self.refuse(sender, instance, &envelope, "a view is not called; its plugin emits events to it");
        }
        if kind == Kind::View && to != app {
            return self.refuse(sender, instance, &envelope, "a view talks only to its own app's plugin");
        }
        if !self.has(&to) {
            // Loaded when first addressed.
            let loaded = match self.loader.as_mut() {
                Some(loader) => loader(&to),
                None => Err(anyhow::anyhow!("no client plugin {to}")),
            };
            match loaded {
                Ok(module) => self.add_plugin(&to, module),
                Err(error) => return self.refuse(sender, instance, &envelope, &format!("{error:#}")),
            }
        }
        let Some(target_instance) = self.instance_of(&to) else { return };
        let mut id = 0;
        if envelope.request != 0 {
            self.next_id += 1;
            id = self.next_id;
            self.pending.insert(
                id,
                Pending {
                    requester: sender.to_string(),
                    requester_instance: instance,
                    local: envelope.request,
                    callee: to.clone(),
                    origin: origin.clone(),
                    deadline: self.now + REQUEST_TIMEOUT_MS,
                    parent: serving,
                },
            );
        }
        let delivered = Envelope {
            instance: target_instance,
            request: id,
            in_reply_to: None,
            from: sender.to_string(),
            to: to.clone(),
            method: envelope.method,
            body: envelope.body,
            on_behalf_of: None,
            origin: Some(origin),
        };
        self.hand(&to, delivered);
    }

    /// Whether the request `id` is `ancestor` or was made, however
    /// indirectly, while serving it.
    fn descends(&self, id: Option<u64>, ancestor: u64) -> bool {
        let mut at = id;
        for _ in 0..32 {
            match at {
                Some(id) if id == ancestor => return true,
                Some(id) => at = self.pending.get(&id).and_then(|p| p.parent),
                None => return false,
            }
        }
        false
    }

    /// A transaction ends with the request its opener was serving, and with
    /// the opener.
    fn sweep_transactions(&mut self) {
        let (pending, members) = (&self.pending, &self.members);
        self.txs.retain(|_, tx| {
            tx.request.map_or(true, |r| pending.contains_key(&r))
                && members.get(&tx.opener).map_or(false, |m| !m.dead && m.instance == tx.opener_instance)
        });
    }

    /// The transaction services: `submit` (one plugin's actions, at once),
    /// and `tx_open`, `tx_add`, `tx_submit`, `tx_drop` (one transaction
    /// that several plugins add to).
    fn transaction(&mut self, call: HostCall, instance: u64, serving: Option<u64>) {
        self.sweep_transactions();
        let id = call.id;
        let result = self.transaction_step(call, instance, serving);
        if id == 0 {
            return;
        }
        match result {
            Ok(Some(body)) => self.reply(HOST, id, OK, body),
            // Handed to the driver: it answers.
            Ok(None) => {}
            Err(why) => self.reply(HOST, id, ERROR, psio::to_pssz(&why)),
        }
    }

    fn transaction_step(&mut self, call: HostCall, instance: u64, serving: Option<u64>) -> std::result::Result<Option<Vec<u8>>, String> {
        let bad = |e: psio::pssz::PsszError| format!("{}: bad arguments: {e}", call.method);
        let stamp = |service: &str, actions: Vec<psibase_client_plugin::host::Action>| -> Vec<TxAction> {
            actions.into_iter().map(|a| TxAction { service: service.to_string(), method: a.method, data: a.data }).collect()
        };
        const GONE: &str = "no such transaction (it ends with the request it was opened for)";
        match call.method.as_str() {
            "submit" => {
                let a: args::submit = psio::from_pssz(&call.body).map_err(bad)?;
                let actions = stamp(&call.app, a.actions);
                self.hand_to_driver(call, actions)
            }
            "tx_open" => {
                self.next_id += 1;
                let handle = self.next_id;
                self.txs.insert(
                    handle,
                    Tx { opener: call.from.clone(), opener_instance: instance, request: serving, actions: Vec::new() },
                );
                Ok(Some(psio::to_pssz(&handle)))
            }
            "tx_add" => {
                let a: args::tx_add = psio::from_pssz(&call.body).map_err(bad)?;
                let allowed = match self.txs.get(&a.handle) {
                    None => return Err(GONE.to_string()),
                    Some(tx) if tx.opener == call.from => tx.opener_instance == instance,
                    // Another plugin: only while it serves a request that
                    // the opener made, directly or not, for this transaction's.
                    Some(tx) => tx.request.map_or(false, |root| serving.is_some() && self.descends(serving, root)),
                };
                if !allowed {
                    self.counters.refused += 1;
                    return Err("this transaction is not yours to add to: its opener did not ask you".to_string());
                }
                let tx = self.txs.get_mut(&a.handle).unwrap();
                if tx.actions.len() + a.actions.len() > MAX_ACTIONS {
                    return Err(format!("a transaction has at most {MAX_ACTIONS} actions"));
                }
                tx.actions.extend(stamp(&call.app, a.actions));
                Ok(Some(Vec::new()))
            }
            "tx_submit" | "tx_drop" => {
                let a: args::tx_drop = psio::from_pssz(&call.body).map_err(bad)?;
                match self.txs.get(&a.handle) {
                    None => return Err(GONE.to_string()),
                    Some(tx) if tx.opener != call.from || tx.opener_instance != instance => {
                        self.counters.refused += 1;
                        return Err("only the plugin that opened a transaction submits or drops it".to_string());
                    }
                    Some(_) => {}
                }
                let tx = self.txs.remove(&a.handle).unwrap();
                if call.method == "tx_drop" {
                    return Ok(Some(Vec::new()));
                }
                self.hand_to_driver(call, tx.actions)
            }
            other => Err(format!("the host has no service `{other}`")),
        }
    }

    fn hand_to_driver(&mut self, mut call: HostCall, actions: Vec<TxAction>) -> std::result::Result<Option<Vec<u8>>, String> {
        if call.notification {
            return Err("a transaction is a request: its result is awaited".to_string());
        }
        if self.user.is_empty() {
            return Err("sign in first".to_string());
        }
        if actions.is_empty() {
            return Err("a transaction has actions".to_string());
        }
        if actions.len() > MAX_ACTIONS {
            return Err(format!("a transaction has at most {MAX_ACTIONS} actions"));
        }
        call.confirm = must_confirm(&call.origin, &call.app, &actions);
        call.method = SUBMIT.to_string();
        call.body = psio::to_pssz(&Submit { actions });
        self.host_calls.push(call);
        Ok(None)
    }

    /// Carries messages until every module waits. Returns the calls to the
    /// host's services that came up.
    pub fn pump(&mut self) -> Vec<HostCall> {
        while let Some((sender, envelope)) = self.queue.pop_front() {
            let Some(member) = self.members.get(&sender) else { continue };
            let (app, kind, instance) = (member.app.clone(), member.kind, member.instance);
            // Only what the current start of the module says counts.
            if member.dead || envelope.instance != instance {
                self.counters.refused += 1;
                continue;
            }
            match envelope.in_reply_to {
                Some(id) => self.reply(&sender, id, &envelope.method.clone(), envelope.body),
                None => self.route_request(&sender, app, kind, instance, envelope),
            }
        }
        self.sweep_transactions();
        std::mem::take(&mut self.host_calls)
    }

    /// Transactions that are open (for tests and for the curious).
    pub fn open_transactions(&self) -> usize {
        self.txs.len()
    }

    /// Fails the requests whose time is up. A module that is waited on by a
    /// person is not timed: `paused_ms` is how long a question was open
    /// since the last call, and every deadline moves by it.
    pub fn expire(&mut self, now_ms: u64, paused_ms: u64) {
        self.now = now_ms;
        let mut late = Vec::new();
        for (id, pending) in self.pending.iter_mut() {
            if pending.deadline == 0 {
                continue;
            }
            pending.deadline += paused_ms;
            if now_ms >= pending.deadline {
                late.push(*id);
            }
        }
        late.sort_unstable();
        for id in late {
            self.fail(id, "timed out");
        }
    }

    /// When the next request times out, if any is timed.
    pub fn next_deadline(&self) -> Option<u64> {
        self.pending.values().filter(|p| p.deadline != 0).map(|p| p.deadline).min()
    }

    pub fn take_outside(&mut self) -> Vec<Outside> {
        std::mem::take(&mut self.outside)
    }

    pub fn open_requests(&self) -> usize {
        self.pending.len()
    }
}

/// Whether the user is asked before a transaction is signed. Not when the
/// signed-in user's own view of an app asked that app's plugin, and every
/// action is of that app's service: being signed in is the approval.
/// Whatever crosses apps is asked: another app's view started it, or
/// another app's plugin added to it.
pub fn must_confirm(origin: &str, opener_app: &str, actions: &[TxAction]) -> bool {
    origin != opener_app || actions.iter().any(|a| a.service != opener_app)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A module that records what it is delivered and sends what the test
    /// has lined up for it.
    #[derive(Default)]
    struct Script {
        seen: Vec<Envelope>,
        /// Sent after the next delivery.
        to_send: Vec<Envelope>,
        /// Answers every request with its own body.
        echo: bool,
        trap: bool,
    }

    #[derive(Clone, Default)]
    struct Fake(Rc<RefCell<Script>>);

    impl ModuleIo for Fake {
        fn deliver(&mut self, envelope: &Envelope) -> Result<Vec<Envelope>> {
            let mut script = self.0.borrow_mut();
            if script.trap {
                anyhow::bail!("unreachable executed");
            }
            script.seen.push(envelope.clone());
            let mut out: Vec<Envelope> = script.to_send.drain(..).collect();
            for e in &mut out {
                if e.instance == 0 {
                    e.instance = envelope.instance;
                }
            }
            if script.echo && envelope.request != 0 && envelope.in_reply_to.is_none() {
                out.push(Envelope {
                    instance: envelope.instance,
                    in_reply_to: Some(envelope.request),
                    // A lie the broker must not carry.
                    from: "host".to_string(),
                    method: "ok".to_string(),
                    body: envelope.body.clone(),
                    ..Envelope::default()
                });
            }
            Ok(out)
        }
    }

    impl Fake {
        fn seen(&self) -> Vec<Envelope> {
            self.0.borrow().seen.clone()
        }
        fn last(&self) -> Envelope {
            self.0.borrow().seen.last().cloned().expect("a delivery")
        }
        fn send_next(&self, envelope: Envelope) {
            self.0.borrow_mut().to_send.push(envelope);
        }
        fn echo() -> Fake {
            let fake = Fake::default();
            fake.0.borrow_mut().echo = true;
            fake
        }
    }

    fn request(to: &str, method: &str, request: u64) -> Envelope {
        Envelope { to: to.into(), method: method.into(), request, body: vec![7], ..Envelope::default() }
    }

    #[test]
    fn login_is_the_first_message_and_says_user_service_chain() {
        let mut broker = Broker::new("alice", "c0ffee");
        let plugin = Fake::default();
        broker.add_plugin("tokens2", Box::new(plugin.clone()));
        let first = &plugin.seen()[0];
        assert_eq!((first.from.as_str(), first.method.as_str()), ("host", "login"));
        assert_eq!(
            psio::from_pssz::<(String, String, String)>(&first.body).unwrap(),
            ("alice".to_string(), "tokens2".to_string(), "c0ffee".to_string())
        );
        assert_eq!(first.instance, broker.instance_of("tokens2").unwrap());
        assert_eq!(plugin.seen().len(), 1);
    }

    #[test]
    fn a_request_is_stamped_with_its_sender_and_its_reply_finds_the_way_back() {
        let mut broker = Broker::new("alice", "c");
        let (view, plugin) = (Fake::default(), Fake::echo());
        broker.add_plugin("tokens2", Box::new(plugin.clone()));
        // The view claims to be somebody else.
        view.send_next(Envelope { from: "symbol".into(), ..request("tokens2", "summary", 5) });
        broker.add_view("tokens2", Box::new(view.clone()));
        assert!(broker.pump().is_empty());
        let got = plugin.last();
        assert_eq!((got.from.as_str(), got.method.as_str()), ("tokens2/view", "summary"));
        assert_eq!(got.origin.as_deref(), Some("tokens2"));
        // The reply reaches the view under the number the view chose, from
        // the plugin (not from "host", as the plugin wrote).
        let reply = view.last();
        assert_eq!((reply.in_reply_to, reply.from.as_str(), reply.body.as_slice()), (Some(5), "tokens2", &[7u8][..]));
        assert_eq!(broker.open_requests(), 0);
    }

    #[test]
    fn a_view_talks_only_to_its_own_apps_plugin() {
        let mut broker = Broker::new("alice", "c");
        let (view, symbol) = (Fake::default(), Fake::echo());
        broker.add_plugin("symbol", Box::new(symbol.clone()));
        view.send_next(request("symbol", "price", 1));
        broker.add_view("tokens2", Box::new(view.clone()));
        broker.pump();
        assert_eq!(symbol.seen().len(), 1, "only its login");
        let reply = view.last();
        assert_eq!((reply.in_reply_to, reply.method.as_str()), (Some(1), "error"));
        assert!(psio::from_pssz::<String>(&reply.body).unwrap().contains("only to its own app"));
        // Nor may a view send an event, or call another view.
        view.send_next(Envelope { to: "view".into(), method: "balance_changed".into(), ..Envelope::default() });
        broker.notify("tokens2/view", "key", vec![]);
        broker.pump();
        assert_eq!(broker.counters.refused, 2);
    }

    #[test]
    fn a_plugin_reaches_another_and_the_origin_is_the_view_that_started_it() {
        let mut broker = Broker::new("alice", "c");
        let (view, tokens, symbol) = (Fake::default(), Fake::default(), Fake::echo());
        broker.add_plugin("tokens2", Box::new(tokens.clone()));
        broker.add_plugin("symbol", Box::new(symbol.clone()));
        view.send_next(request("tokens2", "buy_symbol", 1));
        broker.add_view("tokens2", Box::new(view.clone()));
        broker.pump();
        let incoming = tokens.last();
        // tokens2 asks symbol while serving the view's request...
        tokens.send_next(Envelope { on_behalf_of: Some(incoming.request), ..request("symbol", "price", 9) });
        broker.notify("tokens2", "poke", vec![]);
        broker.pump();
        let at_symbol = symbol.seen()[1].clone();
        assert_eq!((at_symbol.from.as_str(), at_symbol.origin.as_deref()), ("tokens2", Some("tokens2")));
        // ...and on its own account when it names no request (or one that
        // is not its to serve).
        tokens.send_next(Envelope { on_behalf_of: Some(9999), ..request("symbol", "price", 10) });
        broker.notify("tokens2", "poke", vec![]);
        broker.pump();
        assert_eq!(symbol.last().origin.as_deref(), Some("tokens2"));

        // A different app's view starts a chain through its own plugin.
        let (shop_view, shop) = (Fake::default(), Fake::default());
        broker.add_plugin("shop", Box::new(shop.clone()));
        shop_view.send_next(request("shop", "checkout", 1));
        broker.add_view("shop", Box::new(shop_view.clone()));
        broker.pump();
        shop.send_next(Envelope { on_behalf_of: Some(shop.last().request), ..request("symbol", "price", 3) });
        broker.notify("shop", "poke", vec![]);
        broker.pump();
        let got = symbol.last();
        assert_eq!((got.from.as_str(), got.origin.as_deref()), ("shop", Some("shop")));
    }

    #[test]
    fn a_plugins_event_goes_to_its_own_views_only() {
        let mut broker = Broker::new("alice", "c");
        let (tokens, tokens_view, shop_view) = (Fake::default(), Fake::default(), Fake::default());
        broker.add_plugin("tokens2", Box::new(tokens.clone()));
        broker.add_view("tokens2", Box::new(tokens_view.clone()));
        broker.add_view("shop", Box::new(shop_view.clone()));
        tokens.send_next(Envelope { to: "view".into(), method: "synced".into(), ..Envelope::default() });
        broker.notify("tokens2", "poke", vec![]);
        broker.pump();
        assert_eq!((tokens_view.last().from.as_str(), tokens_view.last().method.as_str()), ("tokens2", "synced"));
        assert_eq!(shop_view.seen().len(), 1);
    }

    #[test]
    fn a_request_times_out_and_the_late_reply_is_dropped() {
        let mut broker = Broker::new("alice", "c");
        let (view, plugin) = (Fake::default(), Fake::default());
        broker.add_plugin("tokens2", Box::new(plugin.clone()));
        view.send_next(request("tokens2", "history", 4));
        broker.add_view("tokens2", Box::new(view.clone()));
        broker.pump();
        let asked = plugin.last();
        broker.expire(REQUEST_TIMEOUT_MS - 1, 0);
        assert_eq!(view.seen().len(), 1);
        // A question was open for 10 s of that: the request has 10 s more.
        broker.expire(REQUEST_TIMEOUT_MS + 5_000, 10_000);
        assert_eq!(view.seen().len(), 1);
        broker.expire(REQUEST_TIMEOUT_MS + 10_000, 0);
        let reply = view.last();
        assert_eq!((reply.in_reply_to, reply.method.as_str()), (Some(4), "error"));
        assert_eq!(psio::from_pssz::<String>(&reply.body).unwrap(), "timed out");
        // The plugin answers after all.
        plugin.send_next(Envelope { in_reply_to: Some(asked.request), method: "ok".into(), ..Envelope::default() });
        broker.notify("tokens2", "poke", vec![]);
        broker.pump();
        assert_eq!(view.seen().len(), 2);
        assert_eq!(broker.counters.stale_replies, 1);
    }

    #[test]
    fn what_an_ended_instance_asked_is_never_answered_to_its_successor() {
        let mut broker = Broker::new("alice", "c");
        let (view, plugin) = (Fake::default(), Fake::default());
        broker.add_plugin("tokens2", Box::new(plugin.clone()));
        view.send_next(request("tokens2", "history", 4));
        broker.add_view("tokens2", Box::new(view.clone()));
        broker.pump();
        let asked = plugin.last();
        // The view is started again (an upgrade): a new instance.
        let view2 = Fake::default();
        broker.add_view("tokens2", Box::new(view2.clone()));
        plugin.send_next(Envelope { in_reply_to: Some(asked.request), method: "ok".into(), ..Envelope::default() });
        broker.notify("tokens2", "poke", vec![]);
        broker.pump();
        assert_eq!(view2.seen().len(), 1, "only its login");
        assert_eq!(broker.counters.stale_replies, 1);
        // And a message that names an old instance is not carried.
        view2.send_next(Envelope { instance: 1, ..request("tokens2", "summary", 1) });
        broker.notify("tokens2/view", "key", vec![]);
        broker.pump();
        assert_eq!(broker.counters.refused, 1);
    }

    #[test]
    fn a_module_that_traps_fails_the_requests_it_was_to_answer() {
        let mut broker = Broker::new("alice", "c");
        let (view, plugin) = (Fake::default(), Fake::default());
        broker.add_plugin("tokens2", Box::new(plugin.clone()));
        plugin.0.borrow_mut().trap = true;
        view.send_next(request("tokens2", "summary", 2));
        broker.add_view("tokens2", Box::new(view.clone()));
        broker.pump();
        let reply = view.last();
        assert_eq!((reply.in_reply_to, reply.method.as_str()), (Some(2), "error"));
        assert!(!broker.has("tokens2"));
    }

    #[test]
    fn host_calls_come_out_and_their_answers_go_back_also_as_a_stream() {
        let mut broker = Broker::new("alice", "c");
        let plugin = Fake::default();
        plugin.send_next(request("host", "subscribe", 3));
        broker.add_plugin("tokens2", Box::new(plugin.clone()));
        let calls = broker.pump();
        assert_eq!(calls.len(), 1);
        assert_eq!((calls[0].from.as_str(), calls[0].method.as_str(), calls[0].kind), ("tokens2", "subscribe", Kind::Plugin));
        broker.host_reply(calls[0].id, "next", vec![1]);
        broker.host_reply(calls[0].id, "next", vec![2]);
        assert_eq!(plugin.seen().len(), 3);
        assert!(broker.is_open(calls[0].id));
        broker.host_fail(calls[0].id, "the connection dropped");
        assert_eq!((plugin.last().in_reply_to, plugin.last().method.as_str()), (Some(3), "error"));
        assert!(!broker.is_open(calls[0].id));
        broker.host_reply(calls[0].id, "next", vec![3]);
        assert_eq!(broker.counters.stale_replies, 1);
    }

    #[test]
    fn a_plugin_is_loaded_when_first_addressed_and_an_outside_caller_is_answered() {
        let mut broker = Broker::new("alice", "c");
        let loaded = Rc::new(RefCell::new(Vec::new()));
        let log = loaded.clone();
        broker.set_loader(Box::new(move |service| {
            log.borrow_mut().push(service.to_string());
            if service == "tokens2" {
                Ok(Box::new(Fake::echo()) as Box<dyn ModuleIo>)
            } else {
                anyhow::bail!("{service} has no client plugin")
            }
        }));
        let id = broker.request_as("tokens2/view", "tokens2", "summary", vec![1]);
        broker.pump();
        let out = broker.take_outside();
        assert_eq!((out[0].in_reply_to, out[0].method.as_str(), out[0].body.as_slice()), (Some(id), "ok", &[1u8][..]));
        // As a view it reaches its own app only.
        let id = broker.request_as("tokens2/view", "nosuch", "x", vec![]);
        broker.pump();
        let out = broker.take_outside();
        assert_eq!((out[0].in_reply_to, out[0].method.as_str()), (Some(id), "error"));
        assert_eq!(*loaded.borrow(), ["tokens2"]);
    }

    // ---- transactions ----

    use psibase_client_plugin::host::Action;

    fn host_request(method: &str, request: u64, body: Vec<u8>, serving: u64) -> Envelope {
        Envelope { to: "host".into(), method: method.into(), request, body, on_behalf_of: Some(serving), ..Envelope::default() }
    }

    fn action(method: &str) -> Vec<Action> {
        vec![Action { method: method.into(), data: vec![1, 2] }]
    }

    /// Delivers something to `module` so that what the test lined up is sent.
    fn poke(broker: &mut Broker, address: &str) -> Vec<HostCall> {
        broker.notify(address, "poke", vec![]);
        broker.pump()
    }

    #[test]
    fn a_users_own_view_on_its_own_service_is_not_asked_and_the_service_is_the_brokers() {
        let mut broker = Broker::new("alice", "c");
        let (view, tokens) = (Fake::default(), Fake::default());
        broker.add_plugin("tokens2", Box::new(tokens.clone()));
        view.send_next(request("tokens2", "send", 1));
        broker.add_view("tokens2", Box::new(view.clone()));
        broker.pump();
        let serving = tokens.last().request;
        tokens.send_next(host_request("submit", 7, psio::to_pssz(&(action("credit"),)), serving));
        let calls = poke(&mut broker, "tokens2");
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].method, SUBMIT);
        assert!(!calls[0].confirm, "signed in is the approval");
        let submit: Submit = psio::from_pssz(&calls[0].body).unwrap();
        assert_eq!(submit.actions, [TxAction { service: "tokens2".into(), method: "credit".into(), data: vec![1, 2] }]);
    }

    #[test]
    fn what_another_apps_view_started_is_asked() {
        let mut broker = Broker::new("alice", "c");
        let (shop_view, shop, tokens) = (Fake::default(), Fake::default(), Fake::default());
        broker.add_plugin("shop", Box::new(shop.clone()));
        broker.add_plugin("tokens2", Box::new(tokens.clone()));
        shop_view.send_next(request("shop", "checkout", 1));
        broker.add_view("shop", Box::new(shop_view.clone()));
        broker.pump();
        shop.send_next(Envelope { on_behalf_of: Some(shop.last().request), ..request("tokens2", "pay", 2) });
        poke(&mut broker, "shop");
        let serving = tokens.last().request;
        assert_eq!(tokens.last().origin.as_deref(), Some("shop"));
        tokens.send_next(host_request("submit", 7, psio::to_pssz(&(action("credit"),)), serving));
        let calls = poke(&mut broker, "tokens2");
        assert!(calls[0].confirm, "it crosses apps");
        assert_eq!((calls[0].app.as_str(), calls[0].origin.as_str()), ("tokens2", "shop"));
        // Nobody signed in: no transaction at all.
        let mut nobody = Broker::new("", "c");
        let plugin = Fake::default();
        plugin.send_next(Envelope { to: "host".into(), method: "submit".into(), request: 1, body: psio::to_pssz(&(action("credit"),)), ..Envelope::default() });
        nobody.add_plugin("tokens2", Box::new(plugin.clone()));
        assert!(nobody.pump().is_empty());
        assert_eq!(psio::from_pssz::<String>(&plugin.last().body).unwrap(), "sign in first");
    }

    /// symbol's view asks symbol to buy a name; symbol opens a transaction,
    /// adds its action and hands the handle to tokens2 for the payment.
    struct Purchase {
        broker: Broker,
        view: Fake,
        symbol: Fake,
        tokens: Fake,
        handle: u64,
        /// The view's request as symbol sees it, and symbol's as tokens2 does.
        at_symbol: u64,
        at_tokens: u64,
    }

    fn purchase() -> Purchase {
        let mut broker = Broker::new("alice", "c");
        let (view, symbol, tokens) = (Fake::default(), Fake::default(), Fake::default());
        broker.add_plugin("symbol", Box::new(symbol.clone()));
        broker.add_plugin("tokens2", Box::new(tokens.clone()));
        view.send_next(request("symbol", "buy", 1));
        broker.add_view("symbol", Box::new(view.clone()));
        broker.pump();
        let at_symbol = symbol.last().request;
        symbol.send_next(host_request("tx_open", 1, vec![], at_symbol));
        poke(&mut broker, "symbol");
        let opened = symbol.seen().into_iter().find(|e| e.in_reply_to == Some(1)).expect("tx_open is answered");
        assert_eq!(opened.method, "ok");
        let handle: u64 = psio::from_pssz(&opened.body).unwrap();
        symbol.send_next(host_request("tx_add", 2, psio::to_pssz(&(handle, action("create"))), at_symbol));
        symbol.send_next(Envelope { on_behalf_of: Some(at_symbol), ..request("tokens2", "pay_into", 3) });
        poke(&mut broker, "symbol");
        let at_tokens = tokens.last().request;
        Purchase { broker, view, symbol, tokens, handle, at_symbol, at_tokens }
    }

    fn answer_to(module: &Fake, local: u64) -> Envelope {
        module.seen().into_iter().rev().find(|e| e.in_reply_to == Some(local)).expect("an answer")
    }

    #[test]
    fn one_transaction_across_plugins_each_adds_its_own_service_and_the_opener_submits() {
        let mut p = purchase();
        // tokens2, serving symbol's request, adds the payment.
        p.tokens.send_next(host_request("tx_add", 5, psio::to_pssz(&(p.handle, action("credit"))), p.at_tokens));
        // It cannot submit what it did not open.
        p.tokens.send_next(host_request("tx_submit", 6, psio::to_pssz(&(p.handle,)), p.at_tokens));
        assert!(poke(&mut p.broker, "tokens2").is_empty());
        assert_eq!(answer_to(&p.tokens, 5).method, "ok");
        let refused = answer_to(&p.tokens, 6);
        assert_eq!(refused.method, "error");
        assert!(psio::from_pssz::<String>(&refused.body).unwrap().contains("only the plugin that opened"));
        // The opener submits: one transaction, each action under the
        // service of the plugin that added it, and the user is asked.
        p.symbol.send_next(host_request("tx_submit", 9, psio::to_pssz(&(p.handle,)), p.at_symbol));
        let calls = poke(&mut p.broker, "symbol");
        assert_eq!(calls.len(), 1);
        let submit: Submit = psio::from_pssz(&calls[0].body).unwrap();
        let named: Vec<(&str, &str)> = submit.actions.iter().map(|a| (a.service.as_str(), a.method.as_str())).collect();
        assert_eq!(named, [("symbol", "create"), ("tokens2", "credit")]);
        assert!(calls[0].confirm, "another app's actions are in it");
        assert_eq!((calls[0].app.as_str(), calls[0].origin.as_str()), ("symbol", "symbol"));
        assert_eq!(p.broker.open_transactions(), 0);
        // The driver's answer reaches the opener.
        p.broker.host_reply(calls[0].id, "ok", vec![9]);
        assert_eq!(answer_to(&p.symbol, 9).body, [9]);
    }

    #[test]
    fn a_plugin_the_opener_did_not_ask_cannot_add_to_its_transaction() {
        let mut p = purchase();
        // A plugin that guessed the handle, serving nothing of the opener's.
        let (evil, evil_view) = (Fake::default(), Fake::default());
        p.broker.add_plugin("evil", Box::new(evil.clone()));
        evil_view.send_next(request("evil", "go", 1));
        p.broker.add_view("evil", Box::new(evil_view.clone()));
        p.broker.pump();
        let serving = evil.last().request;
        evil.send_next(host_request("tx_add", 4, psio::to_pssz(&(p.handle, action("drain"))), serving));
        // Nor by claiming to serve a request that is not its own.
        evil.send_next(host_request("tx_add", 5, psio::to_pssz(&(p.handle, action("drain"))), p.at_tokens));
        poke(&mut p.broker, "evil");
        for local in [4, 5] {
            let answer = answer_to(&evil, local);
            assert_eq!(answer.method, "error");
            assert!(psio::from_pssz::<String>(&answer.body).unwrap().contains("not yours to add to"));
        }
        // And tokens2 itself, once it has answered symbol, no longer can.
        p.tokens.send_next(Envelope { in_reply_to: Some(p.at_tokens), method: "ok".into(), ..Envelope::default() });
        poke(&mut p.broker, "tokens2");
        p.tokens.send_next(host_request("tx_add", 8, psio::to_pssz(&(p.handle, action("credit"))), p.at_tokens));
        poke(&mut p.broker, "tokens2");
        assert_eq!(answer_to(&p.tokens, 8).method, "error");
        p.symbol.send_next(host_request("tx_submit", 9, psio::to_pssz(&(p.handle,)), p.at_symbol));
        let calls = poke(&mut p.broker, "symbol");
        let submit: Submit = psio::from_pssz(&calls[0].body).unwrap();
        assert_eq!(submit.actions.len(), 1, "only the opener's own action");
        assert!(!calls[0].confirm, "symbol's own view, symbol's own actions");
    }

    #[test]
    fn a_transaction_ends_with_the_request_its_opener_was_serving() {
        let mut p = purchase();
        assert_eq!(p.broker.open_transactions(), 1);
        // symbol answers its view without submitting.
        p.symbol.send_next(Envelope { in_reply_to: Some(p.at_symbol), method: "ok".into(), ..Envelope::default() });
        poke(&mut p.broker, "symbol");
        assert_eq!(p.view.last().in_reply_to, Some(1));
        assert_eq!(p.broker.open_transactions(), 0);
        p.symbol.send_next(Envelope { to: "host".into(), method: "tx_submit".into(), request: 9, body: psio::to_pssz(&(p.handle,)), ..Envelope::default() });
        assert!(poke(&mut p.broker, "symbol").is_empty());
        assert!(psio::from_pssz::<String>(&answer_to(&p.symbol, 9).body).unwrap().contains("no such transaction"));

        // And with a timeout of that request.
        let mut p = purchase();
        p.broker.expire(REQUEST_TIMEOUT_MS + 1, 0);
        p.broker.pump();
        assert_eq!(p.broker.open_transactions(), 0);
    }

    #[test]
    fn a_reply_and_the_events_after_it_come_out_in_the_order_they_were_sent() {
        // One ordered channel to a view: what a plugin emits after it
        // answered a read arrives after that read's reply, and what it
        // emitted before, before.
        let mut broker = Broker::new("alice", "c");
        let plugin = Fake::default();
        broker.add_plugin("tokens2", Box::new(plugin.clone()));
        broker.listen("tokens2");
        let id = broker.request_as("tokens2/view", "tokens2", "balances", vec![]);
        broker.pump();
        let asked = plugin.last().request;
        let event = |name: &str| Envelope { to: "view".into(), method: name.into(), ..Envelope::default() };
        plugin.send_next(event("before"));
        plugin.send_next(Envelope { in_reply_to: Some(asked), method: "ok".into(), ..Envelope::default() });
        plugin.send_next(event("after"));
        poke(&mut broker, "tokens2");
        let out: Vec<(Option<u64>, String)> = broker.take_outside().into_iter().map(|m| (m.in_reply_to, m.method)).collect();
        assert_eq!(out, [(None, "before".to_string()), (Some(id), "ok".to_string()), (None, "after".to_string())]);
        // The same to a view that is a module.
        let view = Fake::default();
        view.send_next(request("tokens2", "balances", 5));
        broker.add_view("tokens2", Box::new(view.clone()));
        broker.pump();
        let asked = plugin.last().request;
        plugin.send_next(event("before"));
        plugin.send_next(Envelope { in_reply_to: Some(asked), method: "ok".into(), ..Envelope::default() });
        plugin.send_next(event("after"));
        poke(&mut broker, "tokens2");
        let got: Vec<String> = view.seen().into_iter().skip(1).map(|e| e.method).collect();
        assert_eq!(got, ["before", "ok", "after"]);
    }
}

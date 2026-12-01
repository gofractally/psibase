//! What the broker itself offers a client plugin: the network, the user and
//! the device, as typed async calls. This is the whole of a client plugin's
//! reach outside its own memory.

use crate::call::{Call, Remote, Stream, Streaming};
use crate::envelope::HOST;
use crate::page::{Connection, Page};
use crate::store::Write;
use crate::Result;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// One message of a subscription. The first carries the query's answer
/// (`answer` is its text; `block` the block it was read at). Each one after
/// is a block that followed, with the bodies of the service's events in it
/// that the user may read (often none: the block still moved on). A block's
/// events may come in more than one message.
///
/// The stream ends, with the reason as its error, when what the plugin
/// holds can no longer be kept current (the connection dropped, the chain
/// switched forks, the node could not keep up). The plugin tells its views
/// it is stale and subscribes again; the answer comes when the node is
/// reachable.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Update {
    pub block: u32,
    pub answer: Option<String>,
    pub events: Vec<Vec<u8>>,
}

/// An action of the plugin's own service, for a transaction: the method's
/// name and its packed arguments. The sender is the signed-in user and the
/// service is the plugin's; neither can be said otherwise.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Action {
    pub method: String,
    pub data: Vec<u8>,
}

/// What became of a transaction that was applied.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Applied {
    /// The transaction's id, in hex.
    pub id: String,
}

/// A question for the user, shown by the client and never by a view.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Question {
    pub title: String,
    pub text: String,
    /// What can be answered; the answer is the index of one.
    pub choices: Vec<String>,
}

crate::interface! {
    /// The broker's services.
    pub trait Api = "host" {
        /// A GraphQL query of the plugin's own service, as the signed-in
        /// user. The answer's text.
        fn query(text: String) -> String;
        /// The same query on the event socket: answered at a block, then
        /// followed by the service's events from the next block on. Use
        /// [`subscribe`].
        fn subscribe(query: String) -> Update;
        /// One transaction of these actions, shown to the user, signed and
        /// pushed. Replies when it was applied, or with why it was not.
        fn submit(actions: Vec<Action>) -> Applied;
        /// Asks the user. The index of the choice taken.
        fn ask(question: Question) -> u32;
        /// Replies after this long. For the pause before trying again what
        /// just failed; nothing is polled with it.
        fn sleep(ms: u32);
        fn table_get(table: String, key: Vec<u8>) -> Option<Vec<u8>>;
        fn table_range(table: String, page: Page) -> Connection<Vec<u8>>;
        fn table_apply(writes: Vec<Write>) -> bool;
    }
}

/// The host's services as a proxy: `host::proxy().query(text).await`.
pub fn proxy() -> api::Proxy<Remote> {
    api::Proxy(Remote::new(HOST))
}

/// A GraphQL query of the plugin's own service.
pub fn query(text: impl Into<String>) -> Call<String> {
    proxy().query(text.into())
}

/// The query's answer, then the service's events after it. See [`Update`].
pub fn subscribe(query: impl Into<String>) -> Stream<Update> {
    api::Proxy(Streaming::new(HOST)).subscribe(query.into())
}

/// Asks the user; a person takes as long as they take.
pub fn ask(question: Question) -> Call<u32> {
    api::Proxy(Remote::new(HOST).timeout(0)).ask(question)
}

/// A pause, before trying again what just failed.
pub fn sleep(ms: u32) -> Call<()> {
    proxy().sleep(ms)
}

/// One transaction. A plugin adds actions of its own service only.
#[derive(Debug, Default)]
pub struct Transaction {
    actions: Vec<Action>,
}

pub fn transaction() -> Transaction {
    Transaction::default()
}

impl Transaction {
    /// `method` is the action's name in the service; `data` its packed
    /// arguments.
    pub fn add(&mut self, method: impl Into<String>, data: Vec<u8>) -> &mut Self {
        self.actions.push(Action { method: method.into(), data });
        self
    }
    /// Shown to the user, signed, pushed. The user may take their time, so
    /// the wait has no limit of the plugin's; the host has its own for the
    /// network's part.
    pub async fn submit(self) -> Result<Applied> {
        api::Proxy(Remote::new(HOST).timeout(0)).submit(self.actions).await
    }
}

pub use crate::rt::{chain, origin, sender, service, user};

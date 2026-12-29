//! THE CLIENT PLUGIN'S INTERFACE: every question and every command the app
//! has, declared once.
//!
//! It is a crate of its own because two things are built from it: the
//! plugin, which ANSWERS these methods (../src/lib.rs), and the terminal
//! view, which CALLS them (../../cli). The page calls them too, by name,
//! as JSON (../../ui/src/todo.ts).
//!
//! `interface!` turns the declaration into both sides: a trait the plugin
//! implements (`ApiHandler`) and a proxy callers use
//! (`api::Proxy(...).add(text).await`). Nobody packs a message by hand.

use psibase_client_plugin::command::Progress;
use psibase_client_plugin::{interface, Connection, Page};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// One thing to do, as a view shows it.
///
/// Every type that crosses the boundary has these four derives: packed
/// bytes in and out, a schema, and JSON (which is how a page sees it:
/// `{ "id": 1, "text": "Buy milk", "done": false }`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Item {
    pub id: u32,
    pub text: String,
    pub done: bool,
}

interface! {
    // The text after `=` is the interface's name in the plugin's schema.
    // It is a label, not an account: the plugin is told which account it
    // runs for when it starts (`login`).
    pub trait Api = "todo" {
        /// Sent once by the host when the plugin starts: who is signed in,
        /// which app this is, which network. Every client plugin has it.
        fn login(user: String, service: String, chain: String);

        // ---- for the app's own views (the page, the terminal view) ----

        /// The signed-in person's items, a page at a time. Every list is
        /// asked for in pages; there is no "all of them".
        fn items(page: Page) -> Connection<Item>;

        /// Each of the three commands sends ONE transaction, and answers,
        /// once it is in a block, with a sentence saying what was done:
        /// `Added "Buy milk" to your to-do list`.
        fn add(text: String) -> String;
        fn done(id: u32) -> String;
        fn remove(id: u32) -> String;

        // ---- for another app's plugin ----

        /// Adds "add this item" to the transaction that the app whose
        /// plugin asks has open, and sends nothing. No handle is passed:
        /// the client knows which transaction it is by who asked. The other
        /// app sends the transaction; the person is asked before it is
        /// signed, because it changes something that is theirs in this app.
        ///
        /// The answer is the sentence that describes the action in plain
        /// words, so the asking app can say what it is about to do:
        /// `Add "Collect the parcel" to your to-do list`.
        fn add_to(text: String) -> String;

        // ---- one-line commands, for a terminal or a script ----
        // A method named `cmd_<word>` is a command of the app:
        // `psicl todo add "Buy milk"`. Each answers lines to print.

        fn cmd_list() -> Progress;
        fn cmd_add(text: String) -> Progress;
        fn cmd_done(id: u32) -> Progress;
        fn cmd_remove(id: u32) -> Progress;
        fn cmd_help() -> Progress;
    }
}

/// What the plugin tells its views without being asked.
pub mod events {
    use super::*;
    interface! {
        pub trait Api = "todo.events" {
            /// The list changed: a view reads it again.
            fn changed();
        }
    }
}

//! THE SERVICE: the part of the app that runs on the chain.
//!
//! What it is. A service is a small program stored under an account. Every
//! node of the network runs it, inside a transaction, and every node must
//! get the same result. It owns the app's tables, and its ACTIONS are the
//! only way those tables ever change.
//!
//! Why it exists. Something has to decide what is allowed. A page can be
//! changed by whoever opens it; this code cannot. "Only you may change your
//! own list" is true because it is checked HERE, and nowhere else matters.
//!
//! What this one does. Each account has a list of to-do items. The owner
//! can `add` one, mark one `done`, and `remove` one.
//!
//! What it does NOT do: answer questions. Reading the list is the query
//! service's work (../../query). Keeping the two apart keeps this one small,
//! which matters: it is loaded for every action anybody sends.
#![allow(non_snake_case)]

/// The longest text an item may have, in bytes.
///
/// Every input of an action has a stated limit. Without one, somebody can
/// send a megabyte of text and every node has to hold it.
pub const MAX_TEXT: usize = 120;

// ---------------------------------------------------------------------------
// THE TABLE
// ---------------------------------------------------------------------------

/// Tables are declared in a module of their own so that the query service
/// can use the same declaration to read them (it depends on this crate).
#[psibase::service_tables]
pub mod tables {
    use async_graphql::SimpleObject;
    use psibase::AccountNumber;

    /// One thing to do.
    ///
    /// `index = 0` is the table's number in this service's storage. Never
    /// change it, and never change the key, once the service is in use: the
    /// rows already stored would no longer be found.
    ///
    /// The `psio::` derives are how a row becomes bytes and comes back.
    /// `SimpleObject` lets the query service return a row as it is.
    #[table(name = "ItemTable", index = 0)]
    #[derive(
        Debug,
        Clone,
        Default,
        PartialEq,
        SimpleObject,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Item {
        /// Whose item it is.
        pub owner: AccountNumber,
        /// Its number in the owner's list. Numbers start at 1.
        pub id: u32,
        /// What is to be done.
        pub text: String,
        /// Whether it has been done.
        pub done: bool,
    }

    impl Item {
        /// THE KEY: owner first, then the item's number.
        ///
        /// Rows are stored in the order of their key, so all of one owner's
        /// items lie together and can be read without looking at anybody
        /// else's. That is what makes "list MY items" one short walk and
        /// not a search through everybody's.
        #[primary_key]
        fn pk(&self) -> (AccountNumber, u32) {
            (self.owner, self.id)
        }
    }
}

// ---------------------------------------------------------------------------
// THE ACTIONS AND THE EVENTS
// ---------------------------------------------------------------------------

/// `name` is the account this service runs as. `./build.sh` writes it from
/// `psibase.json`: change it there, not here.
#[psibase::service(name = "todo", tables = "tables")] // ACCOUNT
pub mod service {
    use crate::tables::{Item, ItemTable};
    use crate::MAX_TEXT;
    use psibase::*;

    /// Stops with `message` unless `condition` holds.
    ///
    /// When an action stops, the WHOLE transaction is undone: nothing it
    /// wrote remains, and the sender is told `message`. So an action checks
    /// first and writes afterwards, and never has to clean up.
    fn require(condition: bool, message: &str) {
        if !condition {
            abort_message(message);
        }
    }

    /// The item `id` of the account that sent the action, or the
    /// transaction fails.
    ///
    /// THE RULE OF THE WHOLE APP IS IN THIS FUNCTION. The key that is looked
    /// up always begins with `get_sender()`: the account that signed the
    /// transaction. Nobody can name another account's item, because there is
    /// no argument to name it with. Had `done` and `remove` taken an `owner`
    /// argument and trusted it, anyone could finish or delete anyone's items.
    fn my_item(table: &ItemTable, id: u32) -> Item {
        match table.get_index_pk().get(&(get_sender(), id)) {
            Some(item) => item,
            // An item of somebody else gets the same answer as an item that
            // does not exist: an error must not tell a stranger what is in
            // another account's list.
            None => abort_message("you have no such item"),
        }
    }

    /// Adds an item to the sender's list. Returns its number.
    #[action]
    fn add(text: String) -> u32 {
        // Check the input before doing anything with it.
        require(!text.trim().is_empty(), "say what is to be done");
        require(text.len() <= MAX_TEXT, "that is too long");

        let owner = get_sender();
        let table = ItemTable::new();

        // The new item's number: one more than the owner's last item.
        // `range` walks only this owner's rows (see the key), and
        // `next_back` takes the last one, so this reads ONE row however long
        // the list is. Never read a whole table to count it: the time an
        // action takes must not grow with the data.
        let last = table
            .get_index_pk()
            .range((owner, 0)..=(owner, u32::MAX))
            .next_back();
        let id = last.map_or(1, |item| item.id + 1);

        table
            .put(&Item {
                owner,
                id,
                text,
                done: false,
            })
            .unwrap();

        Wrapper::emit()
            .history()
            .added(Audience::of(&[owner]), owner, id);
        id
    }

    /// Marks one of the sender's items as done. It stays in the list, shown
    /// as done, until it is removed.
    #[action]
    fn done(id: u32) {
        let table = ItemTable::new();
        let mut item = my_item(&table, id);
        require(!item.done, "that is done already");
        item.done = true;
        table.put(&item).unwrap();

        Wrapper::emit()
            .history()
            .finished(Audience::of(&[item.owner]), item.owner, id);
    }

    /// Removes one of the sender's items.
    ///
    /// THE ROW IS DELETED, not marked as removed. The chain's state should
    /// hold only what some action will read again, and no action will ever
    /// read a removed item: every row kept is kept by every node, for good,
    /// and is paid for by its owner. What remains of the item is the event
    /// below, which says that it was removed.
    #[action]
    fn remove(id: u32) {
        let table = ItemTable::new();
        let item = my_item(&table, id);
        table.erase(&(item.owner, id));

        Wrapper::emit()
            .history()
            .removed(Audience::of(&[item.owner]), item.owner, id);
    }

    // EVENTS. An event is a note that something happened. It is not state:
    // no action can read one. A node keeps events apart from the tables and
    // may drop old ones.
    //
    // The first argument, `audience`, says who is told: here, the owner
    // alone. An event with no audience is never "for everyone" by accident.
    //
    // None of them carries the item's TEXT. The list is private, and the one
    // place that decides who reads it is the query service. A copy of the
    // text in an event would be a second place to guard.

    /// `owner` added the item `id`.
    #[event(history)]
    pub fn added(audience: Audience, owner: AccountNumber, id: u32) {}

    /// `owner` marked the item `id` as done.
    #[event(history)]
    pub fn finished(audience: Audience, owner: AccountNumber, id: u32) {}

    /// `owner` removed the item `id`: its row no longer exists.
    #[event(history)]
    pub fn removed(audience: Audience, owner: AccountNumber, id: u32) {}
}

#[cfg(test)]
mod tests;

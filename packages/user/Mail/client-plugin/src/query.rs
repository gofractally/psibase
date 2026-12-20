//! The plugin's live schema (`mail_client_api::live`), answered from what
//! the plugin holds and from nothing else: a resolver never waits and
//! asks nobody. (Whoever runs the query has it read first.)

use crate::api::live::{self, Inbox, Letter, Row, Sent};
use crate::api::Message;
use std::cell::Cell;
use std::rc::Rc;

/// A folder as it was read, and when (this device's clock, milliseconds since 1970).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read<T> {
    pub what: Rc<T>,
    pub read_ms: u64,
}

/// What a query is answered from.
#[derive(Debug, Clone)]
pub struct Root {
    /// The signed-in account; empty: nobody.
    pub user: String,
    /// The inbox as it was last read; None: not read yet. Err: why it could not be read.
    pub inbox: Result<Option<Read<crate::api::Inbox>>, String>,
    /// The letters the account wrote, as they were last read; None: not read yet. Err: why not.
    pub sent: Result<Option<Read<Vec<Message>>>, String>,
    /// The letters the account sent here that are not stored yet, the newest first.
    pub pending: Rc<Vec<Message>>,
    /// A resolver was asked for a folder that was not read yet: whoever runs
    /// the query reads it and runs the query again.
    missed_inbox: Cell<bool>,
    missed_sent: Cell<bool>,
    /// A resolver answered with a letter that is not stored yet.
    showed_pending: Cell<bool>,
}

pub fn row(letter: &Message, pending: bool) -> Row {
    Row {
        id: letter.id.clone(),
        from: letter.from.clone(),
        to: letter.to.clone(),
        subject: letter.subject.clone(),
        first_line: letter.first_line.clone(),
        time_ms: letter.time_ms,
        in_reply_to: letter.in_reply_to.clone(),
        unread: letter.unread,
        pending,
    }
}

impl Root {
    pub fn of(
        user: &str,
        inbox: Result<Option<Read<crate::api::Inbox>>, String>,
        sent: Result<Option<Read<Vec<Message>>>, String>,
        pending: Rc<Vec<Message>>,
    ) -> Root {
        Root {
            user: user.to_string(),
            inbox,
            sent,
            pending,
            missed_inbox: Cell::new(false),
            missed_sent: Cell::new(false),
            showed_pending: Cell::new(false),
        }
    }

    /// The folders the query asked for that were not read yet: (the inbox, the letters sent).
    pub fn missed(&self) -> (bool, bool) {
        (self.missed_inbox.get(), self.missed_sent.get())
    }

    /// Whether what the query was answered has a letter that is not stored yet.
    pub fn showed_pending(&self) -> bool {
        self.showed_pending.get()
    }

    fn signed_in(&self) -> Result<(), String> {
        match self.user.is_empty() {
            true => Err(live::NOT_SIGNED_IN.to_string()),
            false => Ok(()),
        }
    }
}

// THE `///` LINES OF THE RESOLVERS BELOW ARE PUBLISHED: each is its field's
// description for whoever reads this plugin's query schema.
#[psio::graphql_object(name = "Query")]
impl Root {
    /// The letters written to the signed-in account, opened by its vault;
    /// null where they were not read yet. As of the last read: nothing
    /// tells the plugin of a new letter. It fails with `not-signed-in` if
    /// nobody is signed in, with `vault-locked` if the vault cannot open
    /// a letter now, else with why the read failed.
    fn inbox(&self) -> Result<Option<Inbox>, String> {
        self.signed_in()?;
        self.missed_inbox.set(matches!(self.inbox, Ok(None)));
        Ok(self.inbox.clone()?.map(|read| Inbox {
            letters: read
                .what
                .letters
                .iter()
                .map(|letter| row(letter, false))
                .collect(),
            unopened: read.what.unopened,
            read_ms: read.read_ms,
        }))
    }

    /// The letters the signed-in account wrote, from its own files, with
    /// those it sent here that are not stored yet before them; null where
    /// they were not read yet. It fails as `inbox` does.
    fn sent(&self) -> Result<Option<Sent>, String> {
        self.signed_in()?;
        self.missed_sent.set(matches!(self.sent, Ok(None)));
        Ok(self.sent.clone()?.map(|read| {
            self.showed_pending.set(!self.pending.is_empty());
            Sent {
                letters: self
                    .pending
                    .iter()
                    .map(|letter| row(letter, true))
                    .chain(read.what.iter().map(|letter| row(letter, false)))
                    .collect(),
                read_ms: read.read_ms,
            }
        }))
    }

    /// One letter with its text, by its id (32 hex digits): of the inbox,
    /// of the letters sent, or one not stored yet. null: no such letter
    /// is held, or nobody is signed in.
    fn letter(&self, id: String) -> Option<Letter> {
        if self.user.is_empty() {
            return None;
        }
        let whole = |letter: &Message, pending: bool| Letter {
            row: row(letter, pending),
            body: letter.body.clone(),
        };
        // (A letter's own place can be opened first: its text is in the inbox, which is then read.)
        if matches!(self.inbox, Ok(None)) {
            self.missed_inbox.set(true);
        }
        let inbox = self.inbox.as_ref().ok().and_then(Option::as_ref);
        let sent = self.sent.as_ref().ok().and_then(Option::as_ref);
        inbox
            .and_then(|read| read.what.letters.iter().find(|letter| letter.id == id))
            .map(|letter| whole(letter, false))
            .or_else(|| {
                self.pending
                    .iter()
                    .find(|letter| letter.id == id)
                    .map(|letter| {
                        self.showed_pending.set(true);
                        whole(letter, true)
                    })
            })
            .or_else(|| {
                sent.and_then(|read| read.what.iter().find(|letter| letter.id == id))
                    .map(|letter| whole(letter, false))
            })
    }
}

//! What a live query of Chat's plugin selects from (`live(query)`).
//!
//! The plugin publishes ONE schema ([`SCHEMA`], the file `schema.bin`
//! beside this crate's manifest). A view prepares its queries against it
//! when it is built (psio's `pql_query!`; a page: the build step
//! `psibase_page_queries`), sends the prepared bytes, and reads each answer
//! with the reader made for that query. Nothing is compiled when it runs.
//!
//! The schema's bytes carry no descriptions: what each type and field is
//! stands as text beside them, `schema.graphql`, written from the `///`
//! lines of the types of this crate and of the plugin's resolvers.
//!
//! ```graphql
//! type Query {
//!   status: Status
//!   conversations(first: Int, after: Place): ConvLineConnectionByPlace
//!   requests(first: Int, after: Place): ConvLineConnectionByPlace
//!   conversation(conv: String!): ConvInfo
//!   messages(conv: String!, last: Int, before: Int): MessageLineConnectionByInt
//!   knocks: [String!]
//! }
//! ```
//!
//! (A field that can fail is null where it failed, and its reason is
//! among the answer's errors: the two lists, `conversation` and
//! `messages`. `status` and `knocks` are always answered.)
//!
//! WHO MAY OPEN ONE: Chat's own view, for a signed-in account. A query
//! ASKS NOBODY AND DOES NOTHING: it is answered from what the plugin holds
//! in memory, and answered again when that changes.
//!
//! BEFORE THE SEED IS OPEN on the device (`unlock`), `status` is answered
//! and every other field fails with [`LOCKED`]; the open query is answered
//! again when the seed is opened. An account that is signed in to an
//! instance where another's seed was open is in that state: the seed is
//! dropped at its sign-in.
//!
//! THE TWO LISTS, `conversations` (those the person accepted or began) and
//! `requests` (those of somebody the person has not accepted), have the
//! one order: the conversation whose last line says the latest time first.
//! A page is `first` rows (at most [`MAX_PAGE`]; [`DEFAULT_PAGE`] where it
//! is not given) after the place `after`. A CURSOR IS A PLACE IN THE
//! ORDER, not a row, and it is typed ([`Place`]): the time and the
//! conversation of the row it came with, 24 bytes. A conversation that
//! moves (a new line puts it first) or goes does not make a cursor wrong:
//! what comes after the place is what stands after it now. What is not 24
//! bytes is no `Place`: a query that gives such an `after` is refused
//! where it is prepared, and the plugin is not asked.
//!
//! ONE CONVERSATION, `conversation(conv)`, is what the call of that name
//! answers, from what the plugin holds and from nothing else: a member's
//! name and picture are what Profiles last said of the account, however
//! long ago. The work the call starts (what is held for the other
//! account's first chat key looked at again, a direct channel wanted,
//! Profiles asked) is the view's to ask for, with the intent
//! `opened(conv)`; what that brings is said by the open queries.
//!
//! ITS LINES, `messages(conv, last, before)`: the `last` lines (at most
//! [`MAX_PAGE`]; [`DEFAULT_PAGE`] where it is not given) before the line
//! numbered `before`, the oldest first. A cursor is a line's number in its
//! conversation, typed (an unsigned 32-bit number); one past the newest
//! line is the end. The lines are in the device's store, not in memory:
//! each open query keeps the chunks it read, and reads them again only
//! when ITS conversation changed. A change in another conversation reads
//! nothing of them.
//!
//! EACH ITEM: `block` is 0 (a conversation is sealed mail and what devices
//! say to each other, and nothing of it is as of a block); `pending`: a
//! conversation among those selected holds a message of the person's own
//! that is on its way to the chain (`sending`); `followed`: the node sends
//! this plugin the service's events now, so what others send arrives by
//! itself.
//!
//! AN ANSWER THAT IS TOO LARGE. One item carries at most
//! `psibase_client_plugin::live::MAX_ITEM_BYTES` (8 MiB). Where a query's
//! answer would not fit, the field whose answer is the largest fails with
//! [`TOO_MUCH`], and then the next largest, until what is left fits. A
//! field is answered whole or it is that failure: nothing is ever cut,
//! the other fields are answered, and the query stays open. The two
//! lists, `conversation` and `messages` can fail so (a page is at most
//! [`MAX_PAGE`] rows, so it takes a query of many of them); `status` and
//! `knocks` cannot.

use psio::{PsszPack, PsszUnpack, ToPsszSchema};

/// The schema the plugin publishes: what queries are prepared against.
/// (Kept the plugin's own by a test of the plugin's crate.)
pub const SCHEMA: &[u8] = include_bytes!("../schema.bin");

/// The most rows of one page of a list.
pub const MAX_PAGE: usize = 100;
/// The rows of a page where `first` is not given.
pub const DEFAULT_PAGE: usize = 30;

/// How every field but `status` fails while the seed of the signed-in
/// account is not open on this device: the word the calls fail with.
pub const LOCKED: &str = crate::LOCKED;

/// How a field fails where the query's answer is more than one item
/// carries with it. The words are for a person.
pub const TOO_MUCH: &str = "too much to show";

/// How a query ENDS when the plugin cannot complete its answer: the answer
/// still lacked what the plugin had already read for it. It is a fault of
/// the plugin's, never of what the view asked, and it ends the query so
/// that the plugin does not read for ever. The words are for a person.
pub const STUCK: &str =
    "Chat could not complete this answer: what it read for it was not what it lacked";

/// A place in the order of the two lists: the time a conversation's last
/// line says (milliseconds, eight bytes, the most significant first) and
/// then the conversation's id (sixteen bytes). It is the cursor each row
/// of `conversations` and of `requests` comes with, and what `after`
/// takes. It names no list: a place of one list is a place of the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
#[psio(transparent)]
pub struct Place {
    bytes: [u8; 24],
}
psio::graphql_scalar!(
    Place,
    doc = "A place in the order of `conversations` and of `requests`, 24 bytes: the time a conversation's last line says (milliseconds, the most significant byte first), then the conversation's id (16 bytes). It names no list."
);

impl Place {
    /// The place of the conversation `conv` whose last line says `at_ms`.
    pub fn new(at_ms: u64, conv: [u8; 16]) -> Place {
        let mut bytes = [0; 24];
        bytes[..8].copy_from_slice(&at_ms.to_be_bytes());
        bytes[8..].copy_from_slice(&conv);
        Place { bytes }
    }

    /// The time it says, in milliseconds.
    pub fn at_ms(&self) -> u64 {
        let mut at = [0; 8];
        at.copy_from_slice(&self.bytes[..8]);
        u64::from_be_bytes(at)
    }

    /// The conversation it says.
    pub fn conv(&self) -> [u8; 16] {
        let mut conv = [0; 16];
        conv.copy_from_slice(&self.bytes[8..]);
        conv
    }
}

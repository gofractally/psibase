//! The interface of the `minewasm` service's client plugin (LuckyBlock's
//! `/client/client-plugin.wasm`).
//!
//! WHAT IS READ IS READ LIVE (`live`, the module [`live`]): one prepared
//! query, answered now and again whenever what it selects changes. What
//! mining runs by, the rounds a view names, and the signed-in account's
//! own: what it holds in rounds and what it has earned.
//!
//! WHAT IS DONE IS AN INTENT: one call, one transaction, its id. A try
//! is a number; an amount is a whole number of the token's smallest
//! unit. Nothing is text.
//!
//! THE MINING ITSELF IS NOT HERE. A view makes a round's program from
//! the round's seed, runs it, and sends the wins it finds (`submit`).
//! What a win is and what it weighs is the service's to say; this
//! plugin says what the service said.
//!
//! Every method is for LuckyBlock's own view and nobody else.

use psibase_client_plugin::interface;

pub mod live;

pub const SERVICE: &str = "minewasm";

/// The most rounds one `collect` credits: the oldest first.
pub const MAX_CREDITS: usize = 8;

/// A round is taken as closed this long after the chain could first say
/// so, by the device's clock: a `collect` sent while the chain still
/// reads the round as open would fail whole.
pub const CLOSED_MARGIN_SECONDS: u32 = 15;

/// Words of a refusal, said before anything is sent.
pub const NOT_YOURS: &str = "this is for LuckyBlock's own view";
pub const NO_WINS: &str = "1 to 16 wins at a time";
pub const NOTHING: &str = "there is nothing to collect yet";

interface! {
    pub trait Api = "minewasm" {
        fn login(user: String, service: String, chain: String);

        /// A LIVE QUERY (the module [`live`]): `query` is a prepared
        /// request against this plugin's published schema
        /// ([`live::SCHEMA`]); each item's `answer` is the pql answer to
        /// it. The first comes at once; the next whenever what the query
        /// selects changed. It asks the person nothing, ever.
        fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;

        /// OPENS THE ROUND OF THE CHAIN'S WINDOW NOW, if nobody has (the
        /// service's `open`): whoever sends it pays for making and
        /// installing the round's program. Where the round is open it
        /// changes nothing. The transaction's id.
        fn open() -> String;
        /// THE PERSON'S WINS IN THE ROUND OF `window`: 1 to 16 nonces,
        /// each above the one before it and above every nonce the person
        /// has won with in the round (the service's `submit(window,
        /// nonces)`, which runs the round's program for each and refuses
        /// all of them if one is no win). The transaction's id.
        fn submit(window: u32, nonces: Vec<u64>) -> String;
        /// WHAT THE PERSON HAS WON IS PAID TO THEM, in one transaction:
        /// their share of each round that can take no more wins (the
        /// service's `credit(window, account)`, the oldest
        /// [`MAX_CREDITS`] of them), then all they have earned (the
        /// service's `claim`). It fails with [`NOTHING`], and sends
        /// nothing, where no round of theirs is closed and nothing is
        /// earned. The transaction's id.
        fn collect() -> String;
    }
}

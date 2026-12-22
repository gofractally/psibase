//! The interface of the `pwp` service's client plugin (PowerPlay's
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
//! WINS THAT WAIT TO BE SENT ARE KEPT HERE (`keep`, `kept`): a view
//! holds a round's wins for up to a minute to send them in one
//! transaction, and has the plugin keep them on the device meanwhile,
//! in a table of the host's and not in the page's own storage. A page
//! loaded again asks for them and sends them. What a view counts for
//! the person to see (proofs sent, points) and whether they want the
//! machine silent are kept the same way (`count`, `mute`), a row an
//! account: for show only.
//!
//! Every method is for PowerPlay's own view and nobody else.

use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub mod live;

pub const SERVICE: &str = "pwp";

/// Words of a refusal, said before anything is sent.
pub const NOT_YOURS: &str = "this is for PoWer Play's own view";
pub const NO_WINS: &str = "1 to 16 wins at a time";
pub const NOTHING: &str = "there is nothing to collect yet";
pub const NOT_WINS: &str = "at most 16 wins, nonces ascending, each with its 32-byte digest";

/// A win as a view holds it until the chain has taken it: its nonce and
/// the digest it made (32 bytes).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Win {
    pub nonce: u64,
    pub digest: Vec<u8>,
}

/// WHAT A VIEW COUNTS FOR THE PERSON TO SEE, kept on this device for
/// the account: figures of the view's own, for show.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Counts {
    /// Proofs the chain took that were sent from this device.
    pub proofs: u32,
    /// Their shares, in ten-thousandths.
    pub shares: u64,
    /// The points of the view's own game, in ten-thousandths.
    pub points: u64,
    /// The tries a second the device last made; 0: none measured.
    pub rate: u32,
    /// The person wants the machine silent.
    pub muted: bool,
}

/// The person's wins of one round that wait to be sent.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Waiting {
    pub window: u32,
    /// When the first of them was found, as the view said it
    /// (milliseconds since 1970): the view's own figure for when to send
    /// them, and nothing else.
    pub since: u64,
    /// Nonces ascending.
    pub wins: Vec<Win>,
}

interface! {
    pub trait Api = "pwp" {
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
        /// WHAT THE PERSON HAS WON IS PAID TO THEM (the service's
        /// `collect()`): their share of each round of theirs that takes
        /// no more wins, the oldest eight at a time, then all they have
        /// earned. WHICH ROUNDS ARE CLOSED IS THE CHAIN'S TO SAY, at the
        /// time of its block: the plugin reads no clock, and this can be
        /// asked at any moment. Asked before a round of theirs has
        /// closed, with nothing earned, the service refuses in its own
        /// words and nothing is paid or lost. It fails with [`NOTHING`],
        /// and sends nothing, where the person holds a share in no round
        /// and has nothing earned. The transaction's id.
        fn collect() -> String;

        /// KEEPS THE PERSON'S WINS THAT WAIT TO BE SENT, on this device,
        /// in place of what was kept for them: the wins of ONE round, at
        /// most 16, nonces ascending. No wins: nothing waits of that
        /// round any more (what is kept of another round stays). Nothing
        /// is sent and nobody is asked. It fails with [`NOT_WINS`] for
        /// what is no such list.
        fn keep(window: u32, since: u64, wins: Vec<Win>);
        /// WHAT IS KEPT FOR THE PERSON AS WAITING. None: nothing, or
        /// what was kept is of a round the chain has since closed (a
        /// round two windows later was opened): that is dropped here and
        /// never handed back to be sent. A view sends what it is handed,
        /// less what the chain has taken already (`Stake.next`).
        fn kept() -> Option<Waiting>;
        /// ADDS TO WHAT THE PERSON'S VIEW COUNTS FOR THEM TO SEE, on this
        /// device, and says what is kept now. `proofs`, `shares` and
        /// `points` are added (each stops at the largest number it can
        /// hold); a `rate` other than 0 takes the place of the last. All
        /// four 0: nothing is written and the counts are only said. They
        /// are for show: nothing is sent, nobody is asked, and nothing
        /// that is paid depends on them.
        fn count(proofs: u32, shares: u64, points: u64, rate: u32) -> Counts;
        /// KEEPS WHETHER THE PERSON WANTS THE MACHINE SILENT, on this
        /// device, in the same row, and says what is kept now. A choice
        /// of how a view sounds: nothing is sent and nobody is asked.
        fn mute(muted: bool) -> Counts;
    }
}

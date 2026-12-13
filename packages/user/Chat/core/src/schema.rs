//! CHAT'S MESSAGE SCHEMA: every message Chat sends to Chat, on every
//! carrier, declared once (`psibase_client_plugin::messages!`). The chain's
//! mailbox (`chat::send`'s body), the peer introducer (`dock.peer`), a
//! signalling event (`chat::signal`'s data) and a frame of a direct channel
//! all carry the SAME thing: one envelope `{ app: "chat", type, version,
//! sealed, body, id? }` whose body is the pssz of the type named. The
//! published document ([`published`]) is the file `/message-schema` of
//! Chat's site (`../site-settings/message-schema`, which a test keeps equal
//! to what the types here say).
//!
//! CLEAR OR SEALED, truthfully:
//! - SEALED (`mail`, `intro`, and a call's `call-offer`, `call-answer`,
//!   `call`): the body is a [`Sealed`]: signed by the
//!   sender's key in Chat, its content sealed to each recipient's (the
//!   keys anybody derives from the roots an account published). What it
//!   opens to is a [`Message`] (the types `inside`).
//! - CLEAR and signed, readable by anybody who carries them, with no
//!   content beyond who and when: `knock`, `welcome` (for an account that
//!   cannot be sealed to yet), `hello`, `proof` (the handshake of a direct
//!   channel, which names the DTLS session); and `room-line`,
//!   a line of a PUBLIC room.
//! - CLEAR and unsigned, because they ride ONLY inside a direct channel
//!   that is already verified (DTLS between the two devices, its
//!   fingerprints signed by both accounts' keys in Chat in `hello`/`proof`):
//!   `part`, `typing`, `ack`, `summary`, `have`, `want`, `fetched`, `state`. The engine takes them
//!   from no other carrier ([`Carrier::takes`]): through the dock or the
//!   mailbox they would be readable by the node, so they are refused there.
//!   ONE EXCEPTION, which gives the node nothing to read: a `part` also
//!   rides the two introducers (the dock's and the chain's signal), where
//!   its bytes are a piece of an `intro`, which is sealed and signed as a
//!   whole. An introduction with many candidates is larger than either
//!   passes at once (4096 bytes, 1900 bytes), and is not dropped for that.
//!
//! CALLS (the optional pairing; a request may be answered by several
//! devices, and the app chooses): `knock` -> `welcome`, `call-offer` ->
//! `call-answer`, `summary` -> `have`, `want` -> `fetched`. A CALL'S OFFER
//! is answered when a person accepts, which may be most of a minute later,
//! so its answer is no reply the dock waits fifteen seconds for: both go as
//! plain envelopes (no `id`), and the pairing is the call's id inside them.
//! `call-offer -> call-answer` therefore documents what answers what and
//! is declared nowhere the dock would time it.

use crate::wire::{
    Ack, Fetched, Have, Knock, Message, Part, Proof, RoomLine, Sealed, SignedHello, StateEntries,
    Summary, Typing, Want, Welcome, WireError, MAX_CALL, MAX_FRAME, MAX_PART_BYTES, MAX_ROOM_NAME,
    MAX_ROOM_TEXT, MAX_SEALED,
};
pub use psibase_client_plugin::message::{MessageError, MessageSchema, Messages};

psibase_client_plugin::messages! {
    /// A message of Chat's, as any carrier has it.
    pub enum ChatWire: app = "chat", version = 4 {
        sealed Mail("mail") => Sealed, max = MAX_SEALED;
        sealed Intro("intro") => Sealed, max = MAX_SEALED;
        clear Knock("knock") => Knock, max = 128;
        clear Welcome("welcome") => Welcome, max = 128;
        clear RoomLine("room-line") => RoomLine, max = MAX_ROOM_NAME + MAX_ROOM_TEXT + 160;
        clear Hello("hello") => SignedHello, max = 192;
        clear Proof("proof") => Proof, max = 64;
        clear Part("part") => Part, max = MAX_PART_BYTES + 64;
        clear Typing("typing") => Typing, max = 32;
        clear Ack("ack") => Ack, max = MAX_FRAME;
        sealed Call("call") => Sealed, max = MAX_CALL;
        sealed CallOffer("call-offer") => Sealed, max = MAX_CALL;
        sealed CallAnswer("call-answer") => Sealed, max = MAX_CALL;
        clear Summary("summary") => Summary, max = 64;
        clear Have("have") => Have, max = MAX_FRAME;
        clear Want("want") => Want, max = MAX_FRAME;
        clear Fetched("fetched") => Fetched, max = 64;
        clear State("state") => StateEntries, max = MAX_FRAME;
    }
    inside {
        // What a `mail` opens to: `Message.body` says which (a text, a
        // reaction, a receipt, a group's operations, a group's picture, a
        // missed call, own-device state).
        "message" in "mail" => Message;
        // What an `intro` opens to: a `Message` whose body is `Intro`.
        "introduction" in "intro" => Message;
        // What the three envelopes of a call open to: a `Message` whose
        // body is `Call` (an offer, an answer, any other signal).
        "call-offering" in "call-offer" => Message;
        "call-answering" in "call-answer" => Message;
        "call-signal" in "call" => Message;
    }
    calls {
        "knock": "knock" => "welcome";
        "call": "call-offer" => "call-answer";
        "sync": "summary" => "have";
        "fetch": "want" => "fetched";
    }
}

/// What takes an envelope from one end to the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carrier {
    /// The chain's mailbox (`chat::send`): kept for a reader who is away.
    Mailbox,
    /// A signalling event of the chain (`chat::signal`).
    Signal,
    /// The peer introducer, through the dock (`dock.peer`).
    Peer,
    /// A direct channel, after its handshake verified.
    Channel,
    /// A direct channel before that: only the handshake.
    Handshake,
    /// What a verified channel's `part`s were put together to: mail only,
    /// as large as a `Sealed` may be.
    Parts,
    /// A public room's log.
    Room,
}

impl Carrier {
    /// Whether a message of this type may come by this carrier. THE ONE
    /// PLACE that says which clear type rides where: what is not sealed and
    /// not signed goes only where the channel itself is verified.
    pub fn takes(self, message: &ChatWire) -> bool {
        use ChatWire::*;
        match self {
            Carrier::Mailbox | Carrier::Parts => matches!(message, Mail(_)),
            Carrier::Signal => matches!(message, Intro(_) | Part(_)),
            // (A `part` here is a piece of an `intro` that is larger than the introducer passes at once: what the
            // pieces make is opened as an `intro`, sealed and signed, or it is nothing.)
            // (A call's signals are sealed and signed like an introduction: they come through the introducer too.)
            Carrier::Peer => matches!(
                message,
                Intro(_) | Knock(_) | Welcome(_) | Part(_) | Call(_) | CallOffer(_) | CallAnswer(_)
            ),
            Carrier::Handshake => matches!(message, Hello(_) | Proof(_)),
            Carrier::Channel => !matches!(message, Knock(_) | Welcome(_) | RoomLine(_) | Intro(_)),
            Carrier::Room => matches!(message, RoomLine(_)),
        }
    }

    /// The most bytes of an envelope on this carrier.
    pub fn max(self) -> usize {
        match self {
            Carrier::Mailbox => crate::wire::MAX_MAILBOX,
            Carrier::Signal => crate::wire::MAX_SIGNAL,
            Carrier::Peer => crate::wire::MAX_PEER,
            Carrier::Channel | Carrier::Handshake => MAX_FRAME,
            Carrier::Parts => MAX_SEALED + 64,
            Carrier::Room => MAX_ROOM_NAME + MAX_ROOM_TEXT + 256,
        }
    }

    /// Whether what it carries is kept for later: a call's half never goes
    /// there.
    pub fn stores(self) -> bool {
        matches!(self, Carrier::Mailbox | Carrier::Room)
    }
}

/// Why an envelope was not taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// More bytes than the carrier takes.
    TooLarge,
    /// Not an envelope of Chat's schema ([`MessageError`] says what).
    Message(MessageError),
    /// A type that does not come by this carrier.
    WrongCarrier(&'static str),
}

/// The bytes the app's site serves at `/message-schema`.
pub fn published() -> Vec<u8> {
    ChatWire::published()
}

/// The envelope of a message.
pub fn pack(message: &ChatWire) -> Result<Vec<u8>, WireError> {
    message.pack().map_err(|error| match error {
        MessageError::TooLarge(_) => WireError::TooLarge,
        _ => WireError::Malformed,
    })
}

/// Opens an envelope that came by `carrier`: its size, its header against
/// the schema (this app's, a type that exists, sealed exactly where
/// declared), that the type comes by this carrier, and (where the carrier
/// keeps things) that it is no call's half. Nothing of a refused one is
/// returned. The call's id, if it is one half of a call.
pub fn open(carrier: Carrier, bytes: &[u8]) -> Result<(ChatWire, Option<u64>), Refused> {
    if bytes.len() > carrier.max() {
        return Err(Refused::TooLarge);
    }
    let (message, id) = ChatWire::open_with_id(bytes).map_err(Refused::Message)?;
    if !carrier.takes(&message) {
        return Err(Refused::WrongCarrier(message.name()));
    }
    if id.is_some() && carrier.stores() {
        return Err(Refused::Message(MessageError::NotACall(
            message.name().to_string(),
        )));
    }
    Ok((message, id))
}

/// THE SCHEMA VERSION AN ENVELOPE'S HEADER NAMES (what its sender packed it
/// by): what says how a sealed type in it was defined (`seal::Kind::of`).
/// 0: not an envelope.
pub fn version_of(bytes: &[u8]) -> u32 {
    psibase_client_plugin::message::open_envelope(bytes).map_or(0, |envelope| envelope.version)
}

/// What the envelope adds to a `mail`'s `Sealed`.
pub fn mail_overhead() -> usize {
    psibase_client_plugin::message::overhead(ChatWire::APP, "mail")
}

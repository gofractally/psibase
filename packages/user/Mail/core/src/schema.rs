//! CHAINMAIL'S MESSAGE SCHEMA: every message the app sends to itself, on
//! every carrier, declared once. The mailbox (`mail::send`'s body), the
//! dock's peer introducer and a frame of a direct channel all carry one
//! envelope `{ app, type, version, sealed, body, id? }`. The published
//! document ([`published`]) is the file `/message-schema` of the app's
//! site (`../site-settings/message-schema`; a test keeps the two equal).
//!
//! VERSION 2: what is sealed is COMPRESSED FIRST (Brotli, `crate::pack`),
//! always; an attachment says whether its chunks are. Version 1 (never
//! outside a scratch chain) sealed the packed message as it was; nothing
//! reads it any more.
//!
//! - SEALED: `mail` (opens to a `message`: a [`Mail`]) and `intro` (opens
//!   to an `introduction`: an [`Intro`]).
//! - CLEAR, signed, no content: `knock`, `welcome`; `hello`, `proof` (the
//!   handshake of a direct channel).
//! - CLEAR and unsigned, ONLY inside a verified direct channel: `part`,
//!   `ack`, and between two devices of one account `summary`, `have`,
//!   `want`, `fetched`, `state`, `draft`. ([`Carrier::takes`] refuses them
//!   anywhere else. One exception that shows a node nothing: a `part` of
//!   an `intro` through the introducer.)

use crate::wire::{Ack, DraftRec, Fetched, Have, Hello, Intro, Knock, Mail, Part, Proof, SealedMail, StateEntries, Summary, Want, Welcome, MAX_FRAME, MAX_MAIL, MAX_MAILBOX, MAX_PEER, MAX_SEALED};
pub use psibase_client_plugin::message::{MessageError, MessageSchema, Messages};

psibase_client_plugin::messages! {
    /// A message of ChainMail's, as any carrier has it.
    pub enum MailWire: app = "mail", version = 3 {
        sealed Mail("mail") => SealedMail, max = MAX_SEALED;
        sealed Intro("intro") => SealedMail, max = MAX_SEALED;
        clear Knock("knock") => Knock, max = 256;
        clear Welcome("welcome") => Welcome, max = 256;
        clear Hello("hello") => Hello, max = 320;
        clear Proof("proof") => Proof, max = 128;
        clear Part("part") => Part, max = MAX_FRAME;
        clear Ack("ack") => Ack, max = MAX_FRAME;
        clear Summary("summary") => Summary, max = 64;
        clear Have("have") => Have, max = MAX_FRAME + 64;
        clear Want("want") => Want, max = MAX_FRAME + 64;
        clear Fetched("fetched") => Fetched, max = 64;
        clear State("state") => StateEntries, max = MAX_SEALED;
        clear Draft("draft") => DraftRec, max = MAX_MAIL + 128;
    }
    inside {
        "message" in "mail" => Mail;
        "introduction" in "intro" => Intro;
    }
    calls {
        "knock": "knock" => "welcome";
        "sync": "summary" => "have";
        "fetch": "want" => "fetched";
    }
}

/// What takes an envelope from one end to the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carrier {
    /// The mailbox: kept until taken or expired. `mail` only.
    Mailbox,
    /// The dock's peer introducer: live, nothing kept, a node reads what is clear.
    Peer,
    /// A verified data channel to another account's device.
    Channel,
    /// A verified data channel to another device of the same account.
    Own,
}

impl Carrier {
    pub fn takes(self, message: &MailWire) -> bool {
        use MailWire::*;
        match self {
            Carrier::Mailbox => matches!(message, Mail(_)),
            Carrier::Peer => matches!(message, Intro(_) | Knock(_) | Welcome(_) | Part(_)),
            Carrier::Channel => matches!(message, Hello(_) | Proof(_) | Mail(_) | Part(_) | Ack(_)),
            Carrier::Own => !matches!(message, Intro(_) | Knock(_) | Welcome(_)),
        }
    }

    /// The most bytes of one envelope it passes.
    pub fn max(self) -> usize {
        match self {
            Carrier::Mailbox => MAX_MAILBOX,
            Carrier::Peer => MAX_PEER,
            Carrier::Channel | Carrier::Own => MAX_FRAME + 128,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    TooLarge,
    Message(MessageError),
    WrongCarrier(&'static str),
}

/// The bytes the app's site serves at `/message-schema`.
pub fn published() -> Vec<u8> {
    MailWire::published()
}

pub fn pack(message: &MailWire) -> Result<Vec<u8>, MessageError> {
    message.pack()
}

/// Opens an envelope that came by `carrier`. Nothing of a refused one is
/// returned. With the call's id, if it is one half of a call. (A whole
/// that was put together from parts is opened with `whole`: its size is
/// then held to the type's own bound and not to one frame's.)
pub fn open(carrier: Carrier, bytes: &[u8], whole: bool) -> Result<(MailWire, Option<u64>), Refused> {
    if bytes.len() > if whole { MAX_SEALED } else { carrier.max() } {
        return Err(Refused::TooLarge);
    }
    let (message, id) = MailWire::open_with_id(bytes).map_err(Refused::Message)?;
    if !carrier.takes(&message) {
        return Err(Refused::WrongCarrier(message.name()));
    }
    if id.is_some() && carrier == Carrier::Mailbox {
        return Err(Refused::Message(MessageError::NotACall(message.name().to_string())));
    }
    Ok((message, id))
}

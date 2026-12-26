//! Every format of Chat that crosses a wire or is kept: pssz, by psio's
//! derives. Each variable-length field has a stated maximum which the
//! checked reader enforces, and each top-level record a maximum packed
//! size, checked by [`unpack`] before a byte is read.
//!
//! An enum is a pssz variant: one index byte in declaration order, then
//! the alternative. New alternatives are added at the end only.

use psio::pssz::{BoundedString, Pssz};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// An account, as its number: packs exactly as the chain's `AccountNumber`.
pub type Account = u64;
pub type Id = [u8; 16];

// ------------------------------------------------------------------ bounds

/// The only suite: P-256, HKDF-SHA-256, AES-256-GCM, ECDSA.
pub const SUITE_P256: u8 = 1;

/// The most bytes of a packed `Sealed` (the direct-channel limit).
pub const MAX_SEALED: usize = 256 * 1024;
/// The most bytes the chain's mailbox takes: an envelope
/// (`crate::schema`) with its `Sealed` in it.
pub const MAX_MAILBOX: usize = 16 * 1024;
/// Bytes (UTF-8) of a room's name: 3 to 32.
pub const MIN_ROOM_NAME: usize = 3;
pub const MAX_ROOM_NAME: usize = 32;
/// Bytes (UTF-8) of a line in a public room.
pub const MAX_ROOM_TEXT: usize = 2000;
/// Earlier messages a line of a public room names (`RoomLineSigned::after`).
pub const MAX_ROOM_AFTER: usize = 3;
/// A line or a note of a public room that arrives as it is written is taken
/// within this of the receiver's clock, either way; and however it arrives,
/// not if it is dated later than the clock by more (`crate::room`).
pub const ROOM_LIVE_WINDOW_MS: u64 = 120_000;
/// What one writer says in a room, as it is written: this many at once,
/// then one each `ROOM_RATE_EVERY_MS`.
pub const ROOM_RATE_BURST: u64 = 10;
pub const ROOM_RATE_EVERY_MS: u64 = 1000;
/// The ids an ask for a room's earlier messages names (`RoomAsk::wanted`).
pub const MAX_ROOM_WANTED: usize = 64;
/// The lines and the notes of one answer to such an ask, and the most
/// bytes of it packed: an answer goes whole in one frame of the room's
/// carrier, the envelope around it.
pub const MAX_ANSWER_LINES: usize = 64;
pub const MAX_ANSWER_NOTES: usize = 65;
pub const MAX_ROOM_ANSWER: usize = MAX_FRAME - 64;
/// The slots a device keeps of a room, and as many marks, unless its
/// caller says another number (`crate::held`).
pub const ROOM_KEEP: u32 = 2000;
/// The writers of a room a device keeps a rate for at once.
pub const ROOM_RATES: usize = 4096;
/// The peers whose answers a held room counts for one asking
/// (`crate::held`): for one request for what lies below its floor, and
/// for one round of asking for the notes made since. 64: who was counted
/// is a bit each of one number; and a device has at most 16 neighbours in
/// a room's mesh, so the bound holds no honest device back.
pub const ROOM_ASK_PEERS: u32 = 64;
/// The answers ONE peer is asked for in one round of asking for the notes
/// made since (`crate::held`): as many as give every note that a device
/// keeping `ROOM_KEEP` can hold, and no more. Such a device holds at most
/// `ROOM_KEEP` delete notes with its slots, `ROOM_KEEP` marks and the one
/// pin note, and an answer gives `MAX_ANSWER_NOTES` of them: 62 answers.
/// A peer that still gives a full answer after those is making work, and
/// is asked no more.
pub const ROOM_NOTE_PAGES: u32 =
    (2 * ROOM_KEEP + MAX_ANSWER_NOTES as u32) / MAX_ANSWER_NOTES as u32;
/// The most bytes of a packed `Frame`.
pub const MAX_FRAME: usize = 16 * 1024;
/// The most bytes of a signalling event's data (`chat::signal`).
pub const MAX_SIGNAL: usize = 1900;
/// The most slots of a `Sealed`: a full group, with room for the members
/// a membership message removes and adds at once.
pub const MAX_SLOTS: usize = 40;
/// The members of a group, its creator included.
pub const MAX_MEMBERS: usize = 32;
/// Bytes (UTF-8) of a message's text.
pub const MAX_TEXT: usize = 8000;
pub const MAX_ATTACHMENTS: usize = 8;
pub const MAX_ATTACHMENT_BYTES: usize = 250 * 1024;
pub const MAX_ATTACHMENT_NAME: usize = 255;
pub const MAX_MIME: usize = 127;
pub const MAX_EMOJI: usize = 32;
/// Ids of one list of a `Receipt` or of an `Ack`.
pub const MAX_RECEIPT_IDS: usize = 256;
/// Membership operations one message carries. A longer log is sent as
/// several messages, in order.
pub const MAX_OPS: usize = 128;
pub const MAX_GROUP_NAME: usize = 64;
/// The most bytes of a group's picture. It rides in the message that
/// brings its operation, which must fit the mailbox with a slot for each
/// of 32 members (about 2.2 KiB of the 16).
pub const MAX_PICTURE_BYTES: usize = 8 * 1024;
/// What a group's picture may be.
pub const PICTURE_MIMES: [&str; 3] = ["image/webp", "image/jpeg", "image/png"];
/// Bytes of an SDP.
pub const MAX_SDP: usize = 12_000;
/// State entries of one `Own` message.
pub const MAX_ENTRIES: usize = 256;
/// State entries of one `State` frame.
pub const MAX_FRAME_ENTRIES: usize = 64;
pub const MAX_STATE_KEY: usize = 128;
pub const MAX_STATE_VALUE: usize = 8192;
/// The most bytes of one part: a `Frame::Part` of this size is within `MAX_FRAME`.
pub const MAX_PART_BYTES: usize = 16_000;
/// The bytes of one part of an introduction sent through `chat::signal`:
/// a `Frame::Part` of this size is within `MAX_SIGNAL`.
pub const SIGNAL_PART_BYTES: usize = 1800;
/// The most bytes the peer introducer passes at once (`dock.peer`; the node's `maxIntroBlob`).
pub const MAX_PEER: usize = 4096;
/// The most bytes of one part of an introduction that goes through the peer
/// introducer: a `part` envelope of this size is within `MAX_PEER`.
pub const PEER_PART_BYTES: usize = 3900;
pub const MAX_PARTS: usize = 32;
/// Ids of one `Have` or `Want` frame.
pub const MAX_IDS_PER_FRAME: usize = 1000;
/// Ids of one whole list of a reconciliation: the newest.
pub const MAX_RECON_IDS: usize = 4096;

// ------------------------------------------------------------- the envelope

/// The content key, wrapped for one account: AES-256-GCM under
/// HKDF(ECDH(eph, the account's enc key)).
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[psio(definition_will_not_change)]
pub struct Slot {
    pub to: Account,
    /// The version of the key row of `to` it was wrapped for.
    pub version: u32,
    pub wrapped: [u8; 48],
}

/// A signed, sealed message: what every carrier carries.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Sealed {
    pub suite: u8,
    pub from: Account,
    pub from_version: u32,
    pub eph: [u8; 33],
    #[psio(max = 40)]
    pub slots: Vec<Slot>,
    pub nonce: [u8; 12],
    #[psio(max = 262144)]
    pub text: Vec<u8>,
    pub sig: [u8; 64],
}

/// The fields of a `Sealed` that the content's AEAD binds:
/// AAD = SHA-256(pssz(SealedHeader)).
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
pub struct SealedHeader {
    pub suite: u8,
    pub from: Account,
    pub from_version: u32,
    pub eph: [u8; 33],
    #[psio(max = 40)]
    pub slots: Vec<Slot>,
}

// -------------------------------------------------------------- the message

#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Message {
    pub id: Id,
    pub conv: Id,
    pub sent_ms: u64,
    pub body: Body,
}

#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub enum Body {
    Text(Text),
    React(React),
    Receipt(Receipt),
    /// Membership log entries of the group `Message.conv`.
    Group(GroupOps),
    /// A call that was not answered.
    Missed(Missed),
    /// A WebRTC introduction.
    Intro(Intro),
    /// Between the devices of one account only.
    Own(Own),
    /// A group's picture: the operation that names it, and its bytes.
    Picture(GroupPicture),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Text {
    #[psio(max = 8000)]
    pub text: String,
    pub reply_to: Option<Id>,
    #[psio(max = 8)]
    pub attachments: Vec<Attachment>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Attachment {
    #[psio(max = 255)]
    pub name: String,
    #[psio(max = 127)]
    pub mime: String,
    #[psio(max = 256000)]
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct React {
    pub target: Id,
    #[psio(max = 32)]
    pub emoji: String,
    pub on: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Receipt {
    #[psio(max = 256)]
    pub delivered: Vec<Id>,
    #[psio(max = 256)]
    pub read: Vec<Id>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct GroupOps {
    #[psio(max = 128)]
    pub ops: Vec<SignedOp>,
}

/// A group's `What::Picture` operation WITH THE BYTES IT NAMES: how a
/// picture reaches the members, sealed like any message. The bytes are
/// taken only where their SHA-256 and size are those in the signed
/// operation (`PictureRef::names`), and the operation only as any
/// operation of the group is (`Group::apply`). A member added later is
/// sent the current one after the log (the operation is then one it has).
///
/// (Not a member of `GroupOps`: a record's offsets are as wide as its
/// largest encoding needs, and 8 KiB more would have taken `GroupOps` over
/// 64 KiB and so changed how every `GroupOps` is packed.)
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct GroupPicture {
    pub op: SignedOp,
    #[psio(max = 8192)]
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[psio(definition_will_not_change)]
pub struct Missed {
    pub call: Id,
    pub video: bool,
}

/// How two devices get a data channel. Sealed to the other account, or to
/// oneself for one's own devices.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Intro {
    pub from_device: Id,
    /// None: to every device of the account.
    pub to_device: Option<Id>,
    /// The connection attempt an offer and its answer belong to.
    pub cid: [u8; 8],
    pub what: IntroWhat,
}

#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub enum IntroWhat {
    /// Presence: "this device is open".
    Hello,
    Offer(Sdp),
    Answer(Sdp),
    Bye,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Sdp {
    #[psio(max = 12000)]
    pub sdp: String,
}

/// State entries, from another device of the same account.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Own {
    #[psio(max = 256)]
    pub entries: Vec<Entry>,
}

/// One entry of the last-writer-wins state map. The stamp is
/// `(lamport, device)`; a deleted entry has an empty value.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Entry {
    #[psio(max = 128)]
    pub key: String,
    #[psio(max = 8192)]
    pub value: Vec<u8>,
    pub lamport: u64,
    pub device: Id,
    pub deleted: bool,
}

/// THE VALUE OF A `react/` ENTRY of the state map (`crate::state`): whether
/// the reaction is put or taken back, and when its author did so (the
/// author's clock, never later than when this account first heard of it).
/// The latest `at_ms` holds.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText,
)]
#[psio(definition_will_not_change)]
pub struct Reacted {
    pub at_ms: u64,
    pub on: bool,
}

// ------------------------------------------------------------------ groups

#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct SignedOp {
    pub op: Op,
    pub by: Account,
    pub by_version: u32,
    pub sig: [u8; 64],
}

impl Default for SignedOp {
    fn default() -> Self {
        SignedOp {
            op: Op::default(),
            by: 0,
            by_version: 0,
            sig: [0; 64],
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Op {
    pub group: Id,
    pub seq: u32,
    /// SHA-256(pssz(the previous SignedOp)); zero for the first.
    pub prev: [u8; 32],
    pub at_ms: u64,
    pub what: What,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub enum What {
    Create(Create),
    Add(Members),
    Remove(Members),
    #[default]
    Leave,
    Rename(Name),
    /// The group's picture is this one from now on (or none).
    Picture(PictureRef),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Create {
    #[psio(max = 64)]
    pub name: String,
    /// The other members: the creator is one without being listed.
    #[psio(max = 31)]
    pub members: Vec<Account>,
    /// The group's id is `conv::group(creator, salt)`.
    pub salt: [u8; 16],
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Members {
    #[psio(max = 32)]
    pub members: Vec<Account>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Name {
    #[psio(max = 64)]
    pub name: String,
}

/// A group's picture, as its signed log names it: the bytes travel sealed
/// beside the operation (`GroupPicture`) and are whatever has this
/// SHA-256. No picture: all of it zero and empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct PictureRef {
    pub hash: [u8; 32],
    #[psio(max = 127)]
    pub mime: String,
    pub size: u32,
}

impl PictureRef {
    /// The operation that takes the picture away.
    pub fn none() -> PictureRef {
        PictureRef::default()
    }
    pub fn is_none(&self) -> bool {
        self.size == 0
    }
    /// What names `bytes`.
    pub fn of(bytes: &[u8], mime: &str) -> PictureRef {
        PictureRef {
            hash: crate::keys::sha256(bytes),
            mime: mime.to_string(),
            size: bytes.len() as u32,
        }
    }
    /// Whether `bytes` are the picture this names.
    pub fn names(&self, bytes: &[u8]) -> bool {
        !self.is_none()
            && bytes.len() == self.size as usize
            && crate::keys::sha256(bytes) == self.hash
    }
}

// --------------------------------------------------- the direct channel

/// The first frame of each side of a new channel.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[psio(definition_will_not_change)]
pub struct Hello {
    pub account: Account,
    pub version: u32,
    pub device: Id,
    pub nonce: [u8; 32],
    /// SHA-256 DTLS fingerprint of the sender's own certificate, from the
    /// SDP it applied.
    pub fp_local: [u8; 32],
    /// And of the other side's.
    pub fp_remote: [u8; 32],
}

#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[psio(definition_will_not_change)]
pub struct SignedHello {
    pub hello: Hello,
    pub sig: [u8; 64],
}

/// What a `Proof` signs: the signer's `Hello` and the one it answers.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
#[psio(definition_will_not_change)]
pub struct Transcript {
    pub signer: Hello,
    pub peer: Hello,
}

#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[psio(definition_will_not_change)]
pub struct Proof {
    pub sig: [u8; 64],
}

#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Part {
    /// The first 16 bytes of the SHA-256 of the whole.
    pub id: Id,
    pub index: u16,
    pub count: u16,
    #[psio(max = 16000)]
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[psio(definition_will_not_change)]
pub struct Typing {
    pub conv: Id,
    pub on: bool,
}

/// Messages this device has stored.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Ack {
    #[psio(max = 256)]
    pub ids: Vec<Id>,
}

#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Call {
    pub call: Id,
    pub what: CallWhat,
}

/// What a call says one way. (Its offer and its answer are a pair of
/// their own: `CallOffer`, `CallAnswer`.)
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub enum CallWhat {
    Ring(Ring),
    Accept,
    Decline,
    Hangup,
    Busy,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct CallSdp {
    pub video: bool,
    #[psio(max = 12000)]
    pub sdp: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[psio(definition_will_not_change)]
pub struct Ring {
    /// The conversation the call belongs to.
    pub conv: Id,
    pub video: bool,
}

/// The media offer of a call: answered by a `CallAnswer` from each device
/// that takes it (the caller chooses one, and tells the others `Hangup`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct CallOffer {
    pub call: Id,
    /// The conversation the call belongs to.
    pub conv: Id,
    pub offer: CallSdp,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct CallAnswer {
    pub call: Id,
    pub answer: CallSdp,
}

/// Binds a call to the DTLS session that carries its media.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[psio(definition_will_not_change)]
pub struct CallBind {
    pub call: Id,
    pub fp_local: [u8; 32],
    pub fp_remote: [u8; 32],
    pub sig: [u8; 64],
}

/// What a `CallBind` signs.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
#[psio(definition_will_not_change)]
pub struct CallBindSigned {
    pub account: Account,
    pub version: u32,
    pub call: Id,
    pub fp_local: [u8; 32],
    pub fp_remote: [u8; 32],
}

// -------------------------------------------------------- reconciliation

pub const SPACE_MESSAGES: u8 = 0;
pub const SPACE_STATE: u8 = 1;
pub const SPACE_CONVS: u8 = 2;
pub const SPACE_GROUPS: u8 = 3;

/// A set of ids two devices of one account make equal:
/// - `SPACE_MESSAGES`: the messages of the conversation `conv`;
/// - `SPACE_STATE`: the digests of the state entries about the
///   conversation `conv` (zero: those about none);
/// - `SPACE_CONVS` (`conv` zero): the ids of the conversations a device
///   has, so that each learns which spaces to ask about;
/// - `SPACE_GROUPS` (`conv` zero): one id for each group, of the group and
///   the head of its log (asking for one is asking for that log).
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
)]
#[psio(definition_will_not_change)]
pub struct Space {
    pub kind: u8,
    pub conv: Id,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[psio(definition_will_not_change)]
pub struct Summary {
    pub space: Space,
    pub count: u32,
    /// The xor of the ids.
    pub xor: Id,
}

/// "The ids I hold in this space", newest first, in one or more frames.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Have {
    pub space: Space,
    /// Another frame of the same list follows.
    pub more: bool,
    #[psio(max = 1000)]
    pub ids: Vec<Id>,
}

/// "Send me these."
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Want {
    pub space: Space,
    #[psio(max = 1000)]
    pub ids: Vec<Id>,
}

/// State entries pushed between devices of one account.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct StateEntries {
    #[psio(max = 64)]
    pub entries: Vec<Entry>,
}

/// The answer to a `Want`: how many of the ids asked for were sent (each
/// as a message of its own, before this), and how many this device does
/// not hold.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[psio(definition_will_not_change)]
pub struct Fetched {
    pub space: Space,
    pub sent: u32,
    pub missing: u32,
}

// What a direct channel carries is no type of its own: every frame is an
// envelope of the app's message schema (`crate::schema::ChatWire`), as on
// every other carrier.

// ------------------------------------------- clear, signed, with no content

/// "I want to write to you": the ONLY thing sent to an account that cannot
/// be sealed to (it has published no key). Clear, signed by the sender's
/// chat signing key, and with NO CONTENT: the receiver learns who, and
/// nothing else. What the sender wrote waits on the sender's device.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[psio(definition_will_not_change)]
pub struct KnockSigned {
    pub from: Account,
    /// The version of `from`'s key row that signed.
    pub from_version: u32,
    pub to: Account,
    pub at_ms: u64,
    pub nonce: [u8; 16],
}

#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[psio(definition_will_not_change)]
pub struct Knock {
    pub knock: KnockSigned,
    pub sig: [u8; 64],
}

/// The answer to a `Knock`, from an account that has a key now: "seal to
/// version `from_version` of my key row". Clear and signed; the knocker
/// reads the row from the chain (never from here) and pins it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[psio(definition_will_not_change)]
pub struct WelcomeSigned {
    pub from: Account,
    pub from_version: u32,
    /// The account that knocked, and its knock's nonce.
    pub to: Account,
    pub nonce: [u8; 16],
    pub at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[psio(definition_will_not_change)]
pub struct Welcome {
    pub welcome: WelcomeSigned,
    pub sig: [u8; 64],
}

/// A ROOM'S NAME, and the one type for it. Every record that names a room,
/// the judge, the makers and what a device keeps of a room hold the name
/// as this type and as nothing else, so that what names a room can change
/// in this one place. Today it is the room's key on the chain as text, 3
/// to 32 bytes, and it packs as that text does.
///
/// A VALUE OF THIS TYPE IS NOT THEREBY A NAME. What comes off the wire is
/// held to 32 bytes by its packing and to nothing more.
/// [`RoomName::new`] makes only a name; [`RoomName::is_name`] asks, and a
/// line or a note whose room is none is malformed (`crate::clear`).
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
)]
#[psio(transparent)]
pub struct RoomName(pub BoundedString<MAX_ROOM_NAME>);

impl RoomName {
    /// The room's name `text`; none: it may not be one.
    pub fn new(text: &str) -> Option<RoomName> {
        Some(RoomName(BoundedString(text.to_string()))).filter(RoomName::is_name)
    }

    /// Whether it may be a room's name: 3 to 32 bytes.
    pub fn is_name(&self) -> bool {
        (MIN_ROOM_NAME..=MAX_ROOM_NAME).contains(&self.0.len())
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

/// What a `RoomLine` signs: all of it but the signature. It carries no id:
/// a line's id is computed from this record and its author
/// (`crate::clear::room_line_id`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct RoomLineSigned {
    pub room: RoomName,
    /// 16 random bytes of the writer, drawn afresh for each line. They
    /// name nothing and nothing compares them. With them inside what is
    /// signed, nobody who holds the id of a line that was taken back can
    /// try guesses of its text against the id. A writer that does not
    /// draw them afresh gives away only its own taken-back lines.
    pub salt: [u8; 16],
    pub author: Account,
    /// The version of `author`'s key row that signed.
    pub author_version: u32,
    pub at_ms: u64,
    /// The seconds after `at_ms` at which the line ends by its writer's
    /// own wish; 0: none of its own. The room's timer may end it sooner,
    /// and never later (`crate::room::line_end`).
    pub expire: u32,
    #[psio(max = 2000)]
    pub text: String,
    pub reply_to: Option<Id>,
    /// The newest messages of the room that the writer's device held when
    /// it wrote this one, at most `MAX_ROOM_AFTER`; none: it held none. A
    /// device that holds this line and not a message it names knows that
    /// one is missing (`crate::room::missing`).
    #[psio(max = 3)]
    pub after: Vec<Id>,
}

/// A line of a PUBLIC room: clear (anybody reads a public room), signed by
/// its author's chat signing key.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct RoomLine {
    pub line: RoomLineSigned,
    pub sig: [u8; 64],
}

/// The line a `RoomNote` takes back.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct RoomDelete {
    /// The line's id.
    pub id: Id,
    /// What the line's signature is over
    /// (`crate::clear::room_line_signed`), handed on by the line's own
    /// author when it takes the line back. With it anybody sees, holding
    /// nothing of the line, that the note's author wrote the line named:
    /// the id computed from that author and these bytes is `id`. They
    /// give away nothing of the line's text: they are a digest of the
    /// whole signed record, the writer's 16 random bytes in it. None:
    /// the note shows no such thing (a holder of the right to delete
    /// needs none).
    pub signed: Option<[u8; 32]>,
}

/// What a `RoomNote` says of a message of its room.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub enum RoomNoteWhat {
    /// "This line is taken back."
    Delete(RoomDelete),
    /// "This message is the room's pinned one"; with none: "nothing is
    /// pinned".
    Pin(Option<Id>),
}

/// What a `RoomNote` signs: all of it but the signature. It carries no id:
/// a note's is computed as a line's is (`crate::clear::room_note_id`), and
/// a device takes a note once and passes it on once by it. It has no salt:
/// what a note says is no secret, and a note is never taken back. (So two
/// notes of one author that say the same at the same millisecond are one
/// note.)
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct RoomNoteSigned {
    pub room: RoomName,
    pub author: Account,
    /// The version of `author`'s key row that signed.
    pub author_version: u32,
    pub at_ms: u64,
    pub what: RoomNoteWhat,
}

/// A note on a message of a PUBLIC room: that it is taken back, or that it
/// is the pinned one. Clear and signed by its author's chat signing key, as
/// a line is, and like a line never on chain. The signature says who wrote
/// the note, not that they may: that is `crate::room::judge_note`.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct RoomNote {
    pub note: RoomNoteSigned,
    pub sig: [u8; 64],
}

/// WHERE A MESSAGE STANDS IN ITS ROOM: by its time, and of two of one time
/// by its id. The order a room's lines are read in, and what an ask for
/// earlier messages names a stretch of the room by.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    PsszPack,
    PsszUnpack,
    ToPsszSchema,
    JsonText,
)]
pub struct RoomKey {
    pub at_ms: u64,
    pub id: Id,
}

impl RoomKey {
    /// Above every line's place.
    pub const LAST: RoomKey = RoomKey {
        at_ms: u64::MAX,
        id: [0xff; 16],
    };
}

/// A stretch of a room: what stands after `after` and before `before`,
/// neither of the two with it.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText,
)]
pub struct RoomRange {
    /// None: from the room's first message.
    pub after: Option<RoomKey>,
    pub before: RoomKey,
}

impl RoomRange {
    /// Every place: what a device asks that holds nothing of the room, a
    /// FIRST ASK.
    pub const ALL: RoomRange = RoomRange {
        after: None,
        before: RoomKey::LAST,
    };

    /// Whether a line at `key` stands inside.
    pub fn holds(&self, key: &RoomKey) -> bool {
        !self.after.is_some_and(|after| *key <= after) && *key < self.before
    }

    /// Whether a note dated `at_ms` is inside. A note has no place among
    /// the lines and goes by its time alone; the times of the two ends
    /// are inside.
    pub fn dated(&self, at_ms: u64) -> bool {
        !self.after.is_some_and(|after| at_ms < after.at_ms) && at_ms <= self.before.at_ms
    }

    /// Whether a note is inside, for AN ASK FOR NOTES ALONE
    /// (`RoomAsk::most` 0). Such an ask is given on, answer after answer,
    /// so its notes have a place of their own: a note's time, and of two
    /// of one time its id (`crate::clear::room_note_id`). Inside is from
    /// the time of `after` on, and under `before` by that place. So the
    /// ask that follows a full answer begins exactly under the last note
    /// that answer gave: no note is given twice, and of notes of one
    /// millisecond none is passed by.
    pub fn noted(&self, at_ms: u64, id: &Id) -> bool {
        !self.after.is_some_and(|after| at_ms < after.at_ms)
            && (at_ms, *id) < (self.before.at_ms, self.before.id)
    }
}

/// AN ASK FOR EARLIER MESSAGES OF A ROOM, from one device to another.
/// Clear and unsigned: nothing it says is believed, and what comes of it
/// is held to the same rule as everything else (see [`RoomAnswer`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct RoomAsk {
    pub room: RoomName,
    /// Messages wanted by their ids: those that lines the asker holds
    /// name and it does not hold. At most `MAX_ROOM_WANTED`.
    #[psio(max = 64)]
    pub wanted: Vec<Id>,
    /// And what stands in this stretch of the room; none: only the
    /// wanted.
    pub range: Option<RoomRange>,
    /// The most lines to give. 0, with a stretch: AN ASK FOR NOTES ALONE,
    /// by which a device that was away asks for the notes made since
    /// (`crate::held`). No line is asked for by the stretch, and the
    /// stretch is of the notes ([`RoomRange::noted`]).
    pub most: u32,
}

/// THE ANSWER TO A [`RoomAsk`]. Clear and unsigned, and nothing is
/// believed for the answer's sake: every line and every note in it is
/// signed by its own author and is judged by the asker as history
/// (`crate::room`), and the asker takes from it only what it asked for.
/// What it says beyond them is one peer's word and no more: a peer can
/// leave lines out, and can say `start` falsely.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct RoomAnswer {
    pub room: RoomName,
    /// Notes: the note that says which message is pinned; that a message
    /// asked for by its id was taken back, in the line's place; and the
    /// delete notes dated inside the stretch. At most `MAX_ANSWER_NOTES`.
    /// To an ask for notes alone: the notes inside its stretch, the
    /// newest first whatever they say; with `MAX_ANSWER_NOTES` of them
    /// the answerer may hold more under the last.
    #[psio(max = 65)]
    pub notes: Vec<RoomNote>,
    /// Lines: the pinned one, those asked for by their ids, then the
    /// stretch's, the newest first. At most `MAX_ANSWER_LINES`.
    #[psio(max = 64)]
    pub lines: Vec<RoomLine>,
    /// The answerer left out nothing it holds of what was asked.
    pub whole: bool,
    /// Nothing is earlier than what it gave: the room starts there. Said
    /// only of a stretch with no `after`.
    pub start: bool,
}

// ------------------------------------------------------------- local store

/// A sealed row of the local store.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
pub struct Row {
    pub nonce: [u8; 12],
    #[psio(max = 1048576)]
    pub sealed: Vec<u8>,
}

/// What a row's AEAD binds: where it is kept.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
pub struct RowAad {
    #[psio(max = 64)]
    pub table: String,
    #[psio(max = 1024)]
    pub key: Vec<u8>,
}

/// One row of what a device keeps of a public room (`crate::held`): row
/// `n` of the room. Row 0 is the room's head; every other is one slot or
/// one mark.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
pub struct RoomRow {
    pub room: RoomName,
    pub n: u32,
    pub what: RoomRowWhat,
}

#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
pub enum RoomRowWhat {
    Head(RoomHead),
    /// A line that is held.
    Line(RoomKept),
    /// A line that was held and taken back: its place, and the delete
    /// note that holds.
    Gone(RoomGone),
    /// A line that was held and has ended: its place.
    Ended(RoomKey),
    /// A delete of a line that was never held: by the note's time and
    /// the line's id, with the note.
    Mark(RoomGone),
}

/// What a device keeps of a room beside its slots and marks.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
pub struct RoomHead {
    /// The most slots, and the most marks.
    pub keep: u32,
    /// This device made the room.
    pub made_here: bool,
    /// The newest place the bound ever dropped; none: it dropped none.
    pub edge: Option<RoomKey>,
    /// The pin note that holds.
    pub pin: Option<RoomNote>,
    /// The highest row number in use.
    pub top: u32,
    /// The floor: the lowest place the device was filled down to in order
    /// (`crate::held`); none: it took nothing in order yet.
    pub floor: Option<RoomKey>,
    /// The ceiling: the notes dated up to this time were asked for and
    /// given (`crate::held`); none: no peer has given it a note it asked
    /// for yet.
    pub ceiling: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
pub struct RoomKept {
    pub key: RoomKey,
    pub line: RoomLine,
    /// The line's end, as said when it was taken.
    pub end: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema)]
pub struct RoomGone {
    pub key: RoomKey,
    /// The delete note's id.
    pub note_id: Id,
    pub note: RoomNote,
}

pub const MAX_ROW: usize = 1024 * 1024;
pub const MAX_ROW_TABLE: usize = 64;
pub const MAX_ROW_KEY: usize = 1024;

// --------------------------------------------------------- pack and unpack

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireError {
    /// More bytes than the record may have.
    TooLarge,
    /// Not an encoding of the record, or a field over its bound.
    Malformed,
}

/// A top-level record: something packed and unpacked on its own.
pub trait Wire: psio::pssz::PsszPack<Pssz> + psio::pssz::PsszUnpack<Pssz> + Sized {
    /// The most bytes of its encoding.
    const MAX_PACKED: usize;
}

macro_rules! wire {
    ($($ty:ty => $max:expr),* $(,)?) => { $(impl Wire for $ty { const MAX_PACKED: usize = $max; })* };
}

wire! {
    Sealed => MAX_SEALED,
    SealedHeader => MAX_SLOTS * 64 + 128,
    Message => MAX_SEALED,
    KnockSigned => 64,
    Knock => 128,
    WelcomeSigned => 64,
    Welcome => 128,
    RoomLineSigned => MAX_ROOM_NAME + MAX_ROOM_TEXT + 16 * MAX_ROOM_AFTER + 100,
    RoomLine => MAX_ROOM_NAME + MAX_ROOM_TEXT + 16 * MAX_ROOM_AFTER + 164,
    RoomNoteSigned => MAX_ROOM_NAME + 74,
    RoomNote => MAX_ROOM_NAME + 140,
    RoomAsk => MAX_ROOM_NAME + 16 * MAX_ROOM_WANTED + 65,
    RoomAnswer => MAX_ROOM_ANSWER,
    RoomRow => 2 * MAX_ROOM_NAME + MAX_ROOM_TEXT + 16 * MAX_ROOM_AFTER + 186,
    SignedOp => 1024,
    Op => 1024,
    Entry => MAX_STATE_KEY + MAX_STATE_VALUE + 64,
    Reacted => 16,
    Hello => 128,
    SignedHello => 192,
    Transcript => 256,
    Proof => 64,
    CallBind => 160,
    CallBindSigned => 128,
    Part => MAX_PART_BYTES + 64,
    Row => MAX_ROW + 64,
    RowAad => MAX_ROW_TABLE + MAX_ROW_KEY + 32,
}

/// Packs a record, refusing a field over its bound or a result over the
/// record's maximum.
pub fn pack<T: Wire>(value: &T) -> Result<Vec<u8>, WireError> {
    let bytes = psio::try_to_pssz(value).map_err(|_| WireError::Malformed)?;
    if bytes.len() > T::MAX_PACKED {
        return Err(WireError::TooLarge);
    }
    Ok(bytes)
}

/// Unpacks a record: the size is checked first, then every bound as the
/// bytes are read. Nothing of a refused input is returned.
pub fn unpack<T: Wire>(bytes: &[u8]) -> Result<T, WireError> {
    if bytes.len() > T::MAX_PACKED {
        return Err(WireError::TooLarge);
    }
    psio::from_pssz::<T>(bytes).map_err(|_| WireError::Malformed)
}

/// Whether a packed envelope goes in one frame of a direct channel
/// (otherwise it goes as `Part`s).
pub fn fits_frame(packed_envelope: usize) -> bool {
    packed_envelope <= MAX_FRAME
}

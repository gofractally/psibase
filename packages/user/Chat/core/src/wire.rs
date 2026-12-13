//! Every format of Chat that crosses a wire or is kept: pssz, by psio's
//! derives. Each variable-length field has a stated maximum which the
//! checked reader enforces, and each top-level record a maximum packed
//! size, checked by [`unpack`] before a byte is read.
//!
//! An enum is a pssz variant: one index byte in declaration order, then
//! the alternative. New alternatives are added at the end only.

use psio::pssz::Pssz;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

/// An account, as its number: packs exactly as the chain's `AccountNumber`.
pub type Account = u64;
pub type Id = [u8; 16];

// ------------------------------------------------------------------ bounds

/// The only suite: the account's keys in Chat from its published key roots
/// (secp256k1; `psibase_app_keys`: a KEM box a slot, ECDSA signatures bound
/// to their context), AES-256-GCM for the content. (1 was the stand-in
/// before the key roots, Chat's own stand-in keys on another curve: an envelope of that suite
/// is dropped.)
pub const SUITE_ROOTS: u8 = 2;
/// The bytes of a slot's box: the one-time key (33), the content key (32)
/// and its tag (16).
pub const SLOT_BOX: usize = 81;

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
/// of 32 members (about 3.1 KiB of the 16).
pub const MAX_PICTURE_BYTES: usize = 8 * 1024;
/// What a group's picture may be.
pub const PICTURE_MIMES: [&str; 3] = ["image/webp", "image/jpeg", "image/png"];
/// Bytes of an SDP.
pub const MAX_SDP: usize = 12_000;
/// The most bytes of a call's signal as its `Sealed` (an offer or an answer with its description): one frame of a
/// channel carries it whole, and through the introducer it goes in parts.
pub const MAX_CALL: usize = 15 * 1024;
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

/// The content key, sealed to one account's key in Chat
/// (`psibase_app_keys::seal_to`): a one-time public key, then the box. The
/// account's vault gives the box's secret for the one-time key.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[psio(definition_will_not_change)]
pub struct Slot {
    pub to: Account,
    /// The version of the roots of `to` whose key it was sealed to.
    pub version: u32,
    pub wrapped: [u8; 81],
}

/// A signed, sealed message: what every carrier carries.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Sealed {
    pub suite: u8,
    pub from: Account,
    /// The version of the roots of `from` whose key signed.
    pub from_version: u32,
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
    /// One signal of a call (only ever in a `call-offer`, `call-answer` or `call` envelope).
    Call(CallSignal),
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
            hash: crate::keys::digest(b"", bytes),
            mime: mime.to_string(),
            size: bytes.len() as u32,
        }
    }
    /// Whether `bytes` are the picture this names.
    pub fn names(&self, bytes: &[u8]) -> bool {
        !self.is_none()
            && bytes.len() == self.size as usize
            && crate::keys::digest(b"", bytes) == self.hash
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

// ------------------------------------------------------------------ calls

/// The most accounts in one call, the device itself included: a call of
/// more than two is a MESH (every pair has a connection of its own), so a
/// device sends its picture and sound `n - 1` times and decodes `n - 1`.
pub const MAX_CALL_PARTIES: usize = 4;

/// ONE SIGNAL OF A CALL: what a `Message` whose body is `Call` says. It is
/// sealed to the other account and signed by the sender's key in Chat, in
/// the envelope its `what` belongs in: `call-offer` (an `Offer`),
/// `call-answer` (an `Answer`), `call` (everything else).
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct CallSignal {
    pub call: Id,
    pub from_device: Id,
    /// None: every device of the account (it rings on each).
    pub to_device: Option<Id>,
    pub what: CallWhat,
}

/// (pssz index order is the wire format: new alternatives are appended.)
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub enum CallWhat {
    Offer(CallOffer),
    Answer(CallAnswer),
    /// This device rings.
    Ringing,
    /// The person declined, on this device.
    Decline,
    /// This device is in another call.
    Busy,
    /// The sender leaves the call, or takes its offer back (the devices
    /// that ring stop).
    Hangup(CallEnd),
    /// TO THE SENDER'S OWN ACCOUNT: the call was answered (or declined) on
    /// that device; the others stop ringing.
    Taken(CallTaken),
    /// What the sender sends now: its microphone, its camera.
    Media(CallMedia),
    /// Who the sender is connected to in this call: the receiver offers to
    /// each it has no connection with (a group call is a mesh).
    Roster(CallRoster),
}

/// THE MEDIA OFFER OF A CALL, from the device that makes the connection.
/// `fp` is the SHA-256 fingerprint of the DTLS certificate of that device's
/// connection, the one its `sdp` names: SIGNED with everything else here.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct CallOffer {
    /// The caller's camera is on from the start.
    pub video: bool,
    /// To a device that is IN the call already (another member of a group
    /// call): it is answered without ringing, or not at all.
    pub join: bool,
    pub fp: [u8; 32],
    #[psio(max = 12000)]
    pub sdp: String,
}

/// THE ANSWER, from the ONE device the person accepted on. `fp` is the
/// fingerprint of the answering device's certificate; `offer_fp` the one
/// of the offer it answers: both ends of the connection, signed.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct CallAnswer {
    pub video: bool,
    pub fp: [u8; 32],
    pub offer_fp: [u8; 32],
    #[psio(max = 12000)]
    pub sdp: String,
}

/// Why a `Hangup` (`call_end`).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[psio(definition_will_not_change)]
pub struct CallEnd {
    pub reason: u8,
}

/// The reasons of a [`CallEnd`].
pub mod call_end {
    /// The sender hung up.
    pub const LEFT: u8 = 0;
    /// The caller stopped before anybody answered.
    pub const CANCELLED: u8 = 1;
    /// Nobody answered in time.
    pub const TIMEOUT: u8 = 2;
    /// Another device of the account answered: this one is not needed.
    pub const ELSEWHERE: u8 = 3;
    /// The connection was not the one that was signed: refused.
    pub const UNVERIFIED: u8 = 4;
    /// No connection could be made, or it was lost.
    pub const FAILED: u8 = 5;
    /// The call asked to join is over (or is not on this device).
    pub const OVER: u8 = 6;
    /// Both called each other at once: this offer is withdrawn for the other's.
    pub const GLARE: u8 = 7;
    /// The callee is in another call.
    pub const BUSY: u8 = 8;
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[psio(definition_will_not_change)]
pub struct CallTaken {
    pub device: Id,
    /// False: it was declined there.
    pub accepted: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[psio(definition_will_not_change)]
pub struct CallMedia {
    pub audio: bool,
    pub video: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[psio(definition_will_not_change)]
pub struct CallParty {
    pub account: Account,
    pub device: Id,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct CallRoster {
    #[psio(max = 8)]
    pub parties: Vec<CallParty>,
}

/// WHAT BECAME OF A CALL, for the account that keeps it: the value of the
/// state entry `call/<conv>/<call>` (`crate::state::CALL`), from which the
/// call's line in the conversation is drawn on every device of the account.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
#[psio(definition_will_not_change)]
pub struct CallLog {
    /// Who called.
    pub from: Account,
    pub video: bool,
    /// `call_outcome`.
    pub outcome: u8,
    /// When it rang.
    pub at_ms: u64,
    /// How long it was talked for (an answered call).
    pub secs: u32,
    /// The other account of a conversation of two (0: a group's call): a
    /// device of the account that does not have the conversation yet makes it.
    pub peer: Account,
}

/// What became of a call, ascending: of two devices' words about one call
/// THE GREATER HOLDS (it was answered on one device and missed on another:
/// it was answered).
pub mod call_outcome {
    /// It rang here and was not answered.
    pub const MISSED: u8 = 1;
    /// The account's own call: nobody answered.
    pub const NO_ANSWER: u8 = 2;
    /// The account's own call, taken back before an answer.
    pub const CANCELLED: u8 = 3;
    /// The account's own call: the other was in a call.
    pub const BUSY: u8 = 4;
    /// Declined (by the one called).
    pub const DECLINED: u8 = 5;
    /// Talked: `secs` says for how long.
    pub const ANSWERED: u8 = 6;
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
/// be sealed to (it has published no key). Clear, signed with the sender's
/// key in Chat, and with NO CONTENT: the receiver learns who, and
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

/// What a `RoomLine` signs: all of it but the signature.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct RoomLineSigned {
    /// The room's name: its key on the chain.
    #[psio(max = 32)]
    pub room: String,
    pub id: Id,
    pub author: Account,
    /// The version of `author`'s key row that signed.
    pub author_version: u32,
    pub at_ms: u64,
    #[psio(max = 2000)]
    pub text: String,
    pub reply_to: Option<Id>,
}

/// A line of a PUBLIC room: clear (anybody reads a public room), signed by
/// its author's chat signing key.
#[derive(Debug, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct RoomLine {
    pub line: RoomLineSigned,
    pub sig: [u8; 64],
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
    SealedHeader => MAX_SLOTS * 96 + 128,
    Message => MAX_SEALED,
    KnockSigned => 64,
    Knock => 128,
    WelcomeSigned => 64,
    Welcome => 128,
    RoomLineSigned => MAX_ROOM_NAME + MAX_ROOM_TEXT + 96,
    RoomLine => MAX_ROOM_NAME + MAX_ROOM_TEXT + 160,
    SignedOp => 1024,
    Op => 1024,
    Entry => MAX_STATE_KEY + MAX_STATE_VALUE + 64,
    Reacted => 16,
    Hello => 128,
    SignedHello => 192,
    Transcript => 256,
    Proof => 64,
    CallLog => 32,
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

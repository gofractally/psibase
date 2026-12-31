#![allow(non_snake_case)]
//! The token service of gofractally/psibase#2404, `tokens`, as other Rust
//! code calls it. The service itself is `packages/user/Tokens`; this is
//! its declaration only, and `verify_schema` below fails if the two stop
//! agreeing.
//!
//! Every amount of a token is at one address `{trustee, beneficiary,
//! kind, tag}`, and one action, `transfer`, moves funds between
//! addresses. An account's own balance is the address with the account as
//! both parties, kind 0 and no tag ([`Address::own`]). Mint and burn are
//! that transfer from the issuer's unissued address and to its retired
//! address. The service knows no caller: a service that holds funds for
//! others does so in escrows of kinds of its own, from
//! [`Kind::FIRST_FREE`] up, on terms it offers ([`setOffer`](Actions)).
//!
//! THE BYTES OF THE INTERFACE HAVE NAMES: an address's type is a [`Kind`]
//! (the four the service owns are also [`KindName`]), a transfer's flags
//! [`TransferFlags`], a row's terms and orders [`Terms`] and [`Orders`], a
//! token's settings [`TokenSettings`] and what it routes to its issuer
//! [`Proxies`]. Each is one byte on the chain and a number in JSON; its
//! values and bits are documented on the type.
//!
//! Amounts are [`Quantity`](crate::services::token_types::Quantity), a token's
//! decimal places a [`Precision`](crate::services::token_types::Precision) (at
//! most 8) and a memo a [`Memo`](crate::Memo) (at most 80 bytes). There is
//! no token of the network's here: a service that takes payment names the
//! token it takes in its own settings.

use crate::services::token_types::TokenName;
use crate::AccountNumber;

/// Where funds are: `trustee.beneficiary[.kind[.tag]]`. The trustee holds
/// them for the beneficiary.
///
/// FIXED AND FINAL: two accounts, one byte and one 64-bit number, 25
/// bytes in PSSZ with nothing before or between them (trustee 8,
/// beneficiary 8, kind 1, tag 8, each little-endian), and no member is
/// ever added (`definition_will_not_change`). It is what actions take,
/// what events carry and what other services put in their own rows.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(definition_will_not_change)]
pub struct Address {
    /// The account that holds the funds.
    pub trustee: AccountNumber,
    /// The account the funds are held for; the same account as
    /// `trustee` for an account's own balance.
    pub beneficiary: AccountNumber,
    /// The address's type: one of the four the token service owns
    /// ([`Kind::NONE`], [`Kind::WAITING`], [`Kind::UNISSUED`],
    /// [`Kind::RETIRED`]), or from [`Kind::FIRST_FREE`] up whatever the
    /// trustee means by it.
    pub kind: Kind,
    /// Tells apart several addresses of one trustee, beneficiary and
    /// kind: [`Tag::NONE`] (0) for none, else the trustee's own number.
    pub tag: Tag,
}

impl Address {
    /// An account's own balance.
    pub fn own(account: AccountNumber) -> Address {
        Address {
            trustee: account,
            beneficiary: account,
            kind: Kind::NONE,
            tag: Tag::NONE,
        }
    }

    /// What `trustee` holds for `beneficiary` under `kind`, with no tag.
    /// (`kind`: a [`Kind`], or the byte a service declared its own as.)
    pub fn held(
        trustee: AccountNumber,
        beneficiary: AccountNumber,
        kind: impl Into<Kind>,
    ) -> Address {
        Address {
            trustee,
            beneficiary,
            kind: kind.into(),
            tag: Tag::NONE,
        }
    }

    /// What `trustee` holds for `beneficiary` under `kind` and `tag`.
    pub fn tagged(
        trustee: AccountNumber,
        beneficiary: AccountNumber,
        kind: impl Into<Kind>,
        tag: impl Into<Tag>,
    ) -> Address {
        Address {
            trustee,
            beneficiary,
            kind: kind.into(),
            tag: tag.into(),
        }
    }
}

// An address is also what a query names one by (the query service's
// `addresses`): in a query sent as pql its 25 bytes, in one written as
// text the object `{trustee: "alice", beneficiary: "bob", kind: 16,
// tag: "7"}`.
psio::graphql_scalar!(Address as "Address");

/// THE TAG OF AN ADDRESS (`Address::tag`): one 64-bit number that tells
/// apart several addresses of one trustee, beneficiary and kind. 0
/// ([`Tag::NONE`]) is "no tag", and there is no other "none". A tag
/// needs a kind other than 0.
///
/// The number is the trustee's to choose and the token service gives it
/// no meaning: a counter, an id of the trustee's own, the code of a name
/// ([`Tag::of_name`]: the wallet's named pockets), eight bytes of a hash.
/// The one tag the token service makes itself is that of a transfer that
/// waits (`Kind::WAITING`).
///
/// ITS FORMS. Binary (PSSZ, pql): 8 bytes, little-endian. In a key: 8
/// bytes, big-endian. As text (JSON, a GraphQL query or answer written
/// as text): its DECIMAL DIGITS IN A STRING, always (`"0"`,
/// `"17293822569102704647"`), as an amount is written: most tags are
/// above 2^53 (a name's code, a hash), which a JSON number does not hold
/// for every reader, and a reader is never given sometimes a number and
/// sometimes a string. Read from such a string (digits only, no sign, no
/// leading zero but `"0"` itself). Never hex, and never a name: a page
/// that shows a tag decides how. (A node that does not know this
/// scalar's text form writes the bare number, with every digit.)
#[derive(
    Debug,
    Default,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::Key,
    psio::Serde,
)]
#[psio(transparent, custom = "Tag")]
pub struct Tag(pub u64);

impl psio::json::TextForm for Tag {
    fn to_text(&self, out: &mut String) {
        out.push_str(&self.0.to_string());
    }
    fn from_text(text: &str) -> Option<Self> {
        plain_digits(text)
            .then(|| text.parse().ok())
            .flatten()
            .map(Tag)
    }
}
psio::json_text_form!(Tag);
psio::async_graphql_scalar!(Tag, "Tag", pql);

impl Tag {
    /// No tag.
    pub const NONE: Tag = Tag(0);

    /// The number.
    pub const fn value(self) -> u64 {
        self.0
    }
    /// Whether this is "no tag" (0).
    pub const fn is_none(self) -> bool {
        self.0 == 0
    }
    /// The tag that is the 64-bit code of a name: a text of at most 18
    /// characters `a`-`z`, `0`-`9` and `-`, a letter first, no two
    /// hyphens together (`psio::compress_name::name_to_number`, the coder
    /// of a token's name). `None`: the text is not such a name.
    pub const fn of_name(name: &str) -> Option<Tag> {
        match psio::compress_name::name_to_number(name) {
            0 => None,
            value => Some(Tag(value)),
        }
    }
    /// The name this tag is the code of. `None`: it is no name's code
    /// (0 among them): it is then shown as its number.
    pub fn name(self) -> Option<String> {
        let text = psio::compress_name::number_to_name(self.0);
        (self.0 != 0 && psio::compress_name::name_to_number(&text) == self.0).then_some(text)
    }
}

impl From<u64> for Tag {
    fn from(value: u64) -> Tag {
        Tag(value)
    }
}
impl From<Tag> for u64 {
    fn from(tag: Tag) -> u64 {
        tag.0
    }
}

/// A TRANSFER'S NUMBER (and every other log entry's): one value of the
/// chain's sequence (`psibase::get_sequence`), given to the transfer by
/// the token service. Unique for the life of the chain; a later entry has
/// a larger one. Its high 32 bits are the time of its block in whole
/// seconds since 1970 ([`Seq::seconds`]); give the low half no meaning.
/// Never 0 ([`Seq::NONE`] is "no number": what a transfer action answers
/// where the token's issuer's service did the transfer in the built-in's
/// place).
///
/// It is the transfer's id (`transfer`, `transfers`, `transfersOf` read a
/// transfer by it), the order of history and the cursor of every list of
/// history (`history`, `tokenHistory`, `transfersIn`). A transfer that
/// waits is kept at the address whose tag is its number ([`Seq::tag`]).
///
/// ITS FORMS. Binary (PSSZ, pql): 8 bytes, little-endian. In a key: 8
/// bytes, big-endian, so that keys are in the order things happened. As
/// text (JSON, a GraphQL query or answer written as text): its DECIMAL
/// DIGITS IN A STRING, always (every number is above 2^53), read from
/// such a string (digits only, no sign, no leading zero but `"0"`).
#[derive(
    Debug,
    Default,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::Key,
    psio::Serde,
)]
#[psio(transparent, custom = "Seq")]
pub struct Seq(pub u64);

impl psio::json::TextForm for Seq {
    fn to_text(&self, out: &mut String) {
        out.push_str(&self.0.to_string());
    }
    fn from_text(text: &str) -> Option<Self> {
        plain_digits(text)
            .then(|| text.parse().ok())
            .flatten()
            .map(Seq)
    }
}
psio::json_text_form!(Seq);
psio::async_graphql_scalar!(Seq, "Seq", pql);

impl Seq {
    /// No number.
    pub const NONE: Seq = Seq(0);

    /// The number.
    pub const fn value(self) -> u64 {
        self.0
    }
    /// Whether this is "no number" (0).
    pub const fn is_none(self) -> bool {
        self.0 == 0
    }
    /// The time of the block the entry was made in, in whole seconds
    /// since 1970: the number's high half.
    pub const fn seconds(self) -> u32 {
        (self.0 >> 32) as u32
    }
    /// The tag of the address a transfer of this number waits at
    /// (`{sender, receiver, Kind::WAITING, tag}`): the number itself.
    pub const fn tag(self) -> Tag {
        Tag(self.0)
    }
}

impl From<u64> for Seq {
    fn from(value: u64) -> Seq {
        Seq(value)
    }
}
impl From<Seq> for u64 {
    fn from(seq: Seq) -> u64 {
        seq.0
    }
}

/// A token, as `getToken` returns it.
#[derive(
    Debug,
    Clone,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct TokenRow {
    /// The token's number.
    pub id: u32,
    /// How many decimal places an amount of the token is shown with.
    pub precision: u8,
    /// The token's settings.
    pub flags: TokenSettings,
    /// The groups of actions the token routes to its issuer's service
    /// now, and those it may still come to route.
    pub proxies: Proxies,
    /// The groups of actions the token may still come to route to its
    /// issuer's service; `proxies` is always within it.
    pub may_proxy: Proxies,
    /// The token's issuer: the account that created it, for good.
    pub issuer: AccountNumber,
    /// Issued, retired (destroyed) and authorized. In circulation:
    /// `issued - retired`.
    pub issued: u64,
    /// Everything ever destroyed (burned), in the token's smallest unit.
    pub retired: u64,
    /// The most that may ever be issued, in the token's smallest unit.
    pub max_issued: u64,
    /// 0, or the issuance is cancelled and this is the time (seconds)
    /// from which anyone may sweep what is left of it.
    pub cancelled: u32,
}

/// What is at an address, as `getEscrow` answers it: the row.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Escrow {
    /// What is held at the address, in the token's smallest unit.
    pub amount: crate::services::token_types::Quantity,
    /// The row's terms and its orders.
    pub terms: Terms,
    /// The row's orders: what its trustee, its beneficiary and the
    /// token's issuer have set on it.
    pub orders: Orders,
    /// Whether a row is stored at the address at all.
    pub exists: bool,
}
#[cfg(not(psibase_sdk))]
/// WHAT A TOKEN IS CALLED, read from the token service by a service that
/// shows one (one call of `getName`): the rule is
/// [`label`](crate::services::token_types::label). `issuer` is the
/// token's issuer, which the caller has from `getToken`.
pub fn label_of(token: u32, issuer: AccountNumber) -> String {
    use crate::ServiceWrapper;
    let name = Wrapper::call().getName(token).map(|named| named.name);
    crate::services::token_types::label(issuer, name, token)
}

/// A token's whole name as `getName` answers it: its issuer, and the name
/// the issuer gave it. Shown as `issuer.name`, and as the name alone
/// where the name is the issuer's account name. Fixed and final: 16
/// bytes in PSSZ (the issuer's number, then the name's).
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(definition_will_not_change)]
pub struct IssuerName {
    /// The account that issues the token and gave it the name.
    pub issuer: AccountNumber,
    /// The name the issuer gave the token; unique for the issuer.
    pub name: TokenName,
}
// (What a query names a token by: `tokensByName`. In text the object
// `{issuer: "mybank", name: "usd-savings"}`.)
psio::graphql_scalar!(IssuerName as "IssuerName");

/// The key of an offer, as `sweep` takes it. Fixed and final: 9 bytes in
/// PSSZ (the trustee's number, then the kind).
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(definition_will_not_change)]
pub struct OfferKey {
    /// The account that offers to hold funds for others.
    pub trustee: AccountNumber,
    /// The address type the offer is for: [`Kind::NONE`], or a trustee's
    /// own ([`Kind::FIRST_FREE`] and up).
    pub kind: Kind,
}

/// Declares one of the token service's NAMED ONE-BYTE TYPES: a byte that
/// has a name in the service's schema and in the query schema. In every
/// binary format, and in a key, it is its one byte (`transparent`); in
/// JSON and in a GraphQL answer it is its number.
macro_rules! named_byte {
    ($(#[$doc:meta])* $name:ident, $text:literal) => {
        $(#[$doc])*
        #[derive(
            Debug,
            Default,
            Clone,
            Copy,
            PartialEq,
            Eq,
            PartialOrd,
            Ord,
            Hash,
            psio::PsszPack,
            psio::PsszUnpack,
            psio::PsszView,
            psio::ToPsszSchema,
            psio::Key,
            psio::JsonText,
            psio::Serde,
        )]
        #[psio(transparent)]
        pub struct $name(pub u8);

        impl From<u8> for $name {
            fn from(byte: u8) -> Self {
                $name(byte)
            }
        }
        impl From<$name> for u8 {
            fn from(value: $name) -> u8 {
                value.0
            }
        }
        // One scalar for both doors of a query service: its number.
        psio::async_graphql_scalar!($name, $text, pql);
    };
}

/// A [`named_byte`] whose value is a set of bits.
macro_rules! named_bits {
    ($(#[$doc:meta])* $name:ident, $text:literal) => {
        named_byte! { $(#[$doc])* $name, $text }

        impl $name {
            /// No bit.
            pub const NONE: $name = $name(0);
            /// The byte.
            pub const fn bits(self) -> u8 {
                self.0
            }
            /// Whether every bit of `bits` is set here.
            pub const fn has(self, bits: $name) -> bool {
                self.0 & bits.0 == bits.0
            }
            /// Whether any bit of `bits` is set here.
            pub const fn any(self, bits: $name) -> bool {
                self.0 & bits.0 != 0
            }
            /// These bits and those (usable in a constant).
            pub const fn with(self, bits: $name) -> $name {
                $name(self.0 | bits.0)
            }
            /// These bits less those.
            pub const fn without(self, bits: $name) -> $name {
                $name(self.0 & !bits.0)
            }
            /// Whether no bit is set.
            pub const fn is_empty(self) -> bool {
                self.0 == 0
            }
        }
        impl core::ops::BitOr for $name {
            type Output = $name;
            fn bitor(self, other: $name) -> $name {
                $name(self.0 | other.0)
            }
        }
        impl core::ops::BitOrAssign for $name {
            fn bitor_assign(&mut self, other: $name) {
                self.0 |= other.0;
            }
        }
        impl core::ops::BitAnd for $name {
            type Output = $name;
            fn bitand(self, other: $name) -> $name {
                $name(self.0 & other.0)
            }
        }
    };
}

named_byte! {
    /// THE ADDRESS TYPE (`Address::kind`): one byte, which says what an
    /// address is. One byte on the chain and in a key; a number in JSON.
    ///
    /// - 0 [`Kind::NONE`]: no type. With trustee and beneficiary the same
    ///   account and no tag, an account's own balance; with two accounts,
    ///   an escrow with no type.
    /// - 1 [`Kind::WAITING`]: the temporary escrow of a transfer that
    ///   waits for its receiver. Made only by such a transfer; never
    ///   accepted as a destination.
    /// - 2 [`Kind::UNISSUED`]: `{issuer, issuer, 2}`, what the issuer may
    ///   still mint. Not a stored row.
    /// - 3 [`Kind::RETIRED`]: `{issuer, issuer, 3}`, what was destroyed.
    ///   Not a stored row.
    /// - 4 to 15: reserved; refused as an address ("not an address").
    /// - 16 ([`Kind::FIRST_FREE`]) to 255: the trustee's own numbers. The
    ///   token service gives these no meaning: a service that holds funds
    ///   for others declares its kinds from here up.
    ///
    /// The four values the token service owns have names
    /// ([`KindName`], [`Kind::name`]); a trustee's have none here.
    Kind, "Kind"
}

impl Kind {
    /// No type: an own balance, or an escrow with no type.
    pub const NONE: Kind = Kind(0);
    /// The temporary escrow of a transfer that waits for its receiver.
    pub const WAITING: Kind = Kind(1);
    /// `{issuer, issuer, Kind::UNISSUED}`: what may still be issued.
    pub const UNISSUED: Kind = Kind(2);
    /// `{issuer, issuer, Kind::RETIRED}`: what was destroyed.
    pub const RETIRED: Kind = Kind(3);
    /// The first kind a trustee may give a meaning of its own (16). The
    /// kinds below are only what the token rule itself needs.
    pub const FIRST_FREE: Kind = Kind(16);

    /// The `n`th kind of a trustee's own: `FIRST_FREE + n` (a service
    /// declares its kinds with this; `n` at most 239).
    pub const fn own(n: u8) -> Kind {
        Kind(Self::FIRST_FREE.0 + n)
    }
    /// The byte.
    pub const fn value(self) -> u8 {
        self.0
    }
    /// 4 to 15: reserved, refused as an address.
    pub const fn is_reserved(self) -> bool {
        self.0 > Self::RETIRED.0 && self.0 < Self::FIRST_FREE.0
    }
    /// 16 to 255: a trustee's own number.
    pub const fn is_trustees(self) -> bool {
        self.0 >= Self::FIRST_FREE.0
    }
    /// The name of a kind the token service owns (0 to 3). `None`: a
    /// reserved number, or a trustee's own.
    pub const fn name(self) -> Option<KindName> {
        match self.0 {
            0 => Some(KindName::None),
            1 => Some(KindName::Waiting),
            2 => Some(KindName::Unissued),
            3 => Some(KindName::Retired),
            _ => None,
        }
    }
}

impl From<KindName> for Kind {
    fn from(name: KindName) -> Kind {
        Kind(name as u8)
    }
}

/// THE FOUR ADDRESS TYPES THE TOKEN SERVICE OWNS, by name: the values 0
/// to 3 of [`Kind`]. A kind is an open byte (16 to 255 are each
/// trustee's own numbers), so it cannot be this enum; this is what a
/// reader is told beside the byte where the byte is one of the four (the
/// query service's `kindName`, null for a trustee's kind).
///
/// Its number in PSSZ and in a key; its name in JSON and in GraphQL
/// (`"none"`, `"waiting"`, `"unissued"`, `"retired"`). Any other number
/// is refused wherever one is read.
#[repr(u8)]
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[serde(rename_all = "camelCase")]
pub enum KindName {
    /// 0: no type. `{account, account, 0}` with no tag is the account's
    /// own balance; with two accounts it is an escrow with no type.
    None = 0,
    /// 1: the temporary escrow `{sender, receiver, 1, tag}` of a transfer
    /// that waits for its receiver, until the receiver takes it or
    /// either side sends it back.
    Waiting = 1,
    /// 2: `{issuer, issuer, 2}`, what the issuer may still mint
    /// (`max_issued` less `issued`). Not a stored row.
    Unissued = 2,
    /// 3: `{issuer, issuer, 3}`, what was destroyed (a burn arrives
    /// here; nothing leaves). Not a stored row.
    Retired = 3,
}
psio::async_graphql_scalar!(KindName, "KindName", pql);

named_bits! {
    /// A TRANSFER'S FLAGS (`transfer`, `baseTransfer`; the `flags` of the
    /// transfer event), as bits:
    ///
    /// - 1 [`TransferFlags::PROVE`]: a merkle event for this transfer (it
    ///   makes the transfer public and provable to another chain).
    /// - 2 [`TransferFlags::WAIT`]: wait for the receiver's
    ///   acknowledgement even where the transfer would have landed.
    /// - 128 [`TransferFlags::BY_ISSUER`]: ON AN EVENT ONLY, never taken
    ///   from a caller: the movement is the issuer's own account of it
    ///   (`issuerEvent`), not one the token service made.
    ///
    /// Any other bit from a caller is refused ("no such transfer flags").
    TransferFlags, "TransferFlags"
}

impl TransferFlags {
    /// A merkle event for this transfer.
    pub const PROVE: TransferFlags = TransferFlags(0x01);
    /// Wait for the receiver's acknowledgement.
    pub const WAIT: TransferFlags = TransferFlags(0x02);
    /// On a transfer EVENT only: the issuer's own account of a movement
    /// (`issuerEvent`).
    pub const BY_ISSUER: TransferFlags = TransferFlags(0x80);
}

named_bits! {
    /// THE TERMS OF A ROW (`Escrow::terms`; `setOffer`, `setOrder`, the
    /// `terms` of `transfer`): what an address is, fixed when it opens,
    /// as bits:
    ///
    /// - 1 [`Terms::TRUSTEE_WITHDRAWS`]: the trustee may take funds out.
    /// - 2 [`Terms::BENEFICIARY_WITHDRAWS`]: the beneficiary may.
    /// - 4 [`Terms::ANYONE_DEPOSITS`]: somebody other than the two may
    ///   deposit. On an account's own balance: "accept".
    /// - 8 [`Terms::LINKS`]: the trustee links this row's transfers by
    ///   counterparty: each transfer in or out of the row is put on the
    ///   chain of (the row's trustee, each other account of the
    ///   transfer), which `tokens+1`'s `transfersIn` reads newest first
    ///   for either account of the pair with no scan. The transfer's
    ///   payer pays for the link. Never on an own balance.
    /// - 16 [`Terms::REFUSES`]: an own balance only: deposits by others
    ///   are refused ("reject"). Never offered.
    /// - 32 [`Terms::KEEP_ZERO`]: the row stays when it is empty.
    /// - 64 [`Terms::ALL_OR_NOTHING`]: funds leave only as the whole
    ///   amount.
    ///
    /// An offer or a set-up takes at least one of 1 and 2, and no bit but
    /// 1, 2, 4, 8, 32, 64 ("no such escrow terms"). 0 as an argument
    /// states nothing; 0 in an answer means there is no row.
    Terms, "Terms"
}

impl Terms {
    /// The trustee may take funds out.
    pub const TRUSTEE_WITHDRAWS: Terms = Terms(0x01);
    /// The beneficiary may take funds out.
    pub const BENEFICIARY_WITHDRAWS: Terms = Terms(0x02);
    /// Somebody other than the trustee and the beneficiary may deposit.
    pub const ANYONE_DEPOSITS: Terms = Terms(0x04);
    /// The trustee links this row's transfers by counterparty.
    pub const LINKS: Terms = Terms(0x08);
    /// An account's own balance only: deposits by others are refused.
    pub const REFUSES: Terms = Terms(0x10);
    /// The escrow stays when it is empty.
    pub const KEEP_ZERO: Terms = Terms(0x20);
    /// Funds leave it only as the whole amount.
    pub const ALL_OR_NOTHING: Terms = Terms(0x40);
}

named_bits! {
    /// THE ORDERS OF A ROW (`Escrow::orders`): the bits that change
    /// during its life, each by one party:
    ///
    /// - 1 [`Orders::TRUSTEE_PROVES`]: the trustee's standing order:
    ///   every transfer out of the address emits a merkle event.
    /// - 2 [`Orders::BENEFICIARY_PROVES`]: the beneficiary's, likewise
    ///   (both by `setOrder`).
    /// - 4 [`Orders::FROZEN`]: frozen by the token's issuer (`freeze`):
    ///   nothing arrives and nothing leaves, for everybody but the issuer.
    Orders, "Orders"
}

impl Orders {
    /// The trustee's standing order: every transfer out is proven.
    pub const TRUSTEE_PROVES: Orders = Orders(0x01);
    /// The beneficiary's, likewise.
    pub const BENEFICIARY_PROVES: Orders = Orders(0x02);
    /// Frozen by the token's issuer.
    pub const FROZEN: Orders = Orders(0x04);
}

named_bits! {
    /// A TOKEN'S SETTINGS (`TokenRow::flags`; `createWith`,
    /// `setTokenConf`), as bits. The first three are rights the issuer
    /// gives up, each for good: they are turned on (`setTokenConf`) and
    /// never off.
    ///
    /// - 1 [`TokenSettings::UNRECALLABLE`]: the issuer gave up taking
    ///   funds from others' addresses by its right.
    /// - 2 [`TokenSettings::UNFREEZABLE`]: it gave up freezing.
    /// - 4 [`TokenSettings::UNCANCELLABLE`]: it gave up cancelling the
    ///   issuance.
    /// - 8 [`TokenSettings::KEEPS_HISTORY`]: the issuer keeps a list of
    ///   every transfer of the token (the query `tokenHistory`). Only on a
    ///   token whose issuer sees all (16). The one setting that goes on
    ///   AND off: by `setHistory`, or given at creation; `setTokenConf`
    ///   refuses it.
    /// - 16 [`TokenSettings::ISSUER_SEES_ALL`]: the issuer may read every
    ///   balance and transfer of the token. Given when the token is
    ///   created (`createWith`) or never; never taken off.
    ///
    /// Any other bit is refused ("no such setting").
    TokenSettings, "TokenSettings"
}

impl TokenSettings {
    /// The issuer gave up taking funds by its right.
    pub const UNRECALLABLE: TokenSettings = TokenSettings(1 << 0);
    /// The issuer gave up freezing.
    pub const UNFREEZABLE: TokenSettings = TokenSettings(1 << 1);
    /// The issuer gave up cancelling the issuance.
    pub const UNCANCELLABLE: TokenSettings = TokenSettings(1 << 2);
    /// The issuer keeps a list of every transfer of the token, from the
    /// moment this is on (`setHistory`).
    pub const KEEPS_HISTORY: TokenSettings = TokenSettings(1 << 3);
    /// The issuer may read every balance and transfer of the token.
    pub const ISSUER_SEES_ALL: TokenSettings = TokenSettings(1 << 4);
}

named_bits! {
    /// ISSUER OVERRIDES: the groups of a token's actions that are routed
    /// to its issuer's service (`TokenRow::proxies`: now;
    /// `TokenRow::may_proxy`: may still come to be; `setProxies`,
    /// `giveUpProxy`, `createWith`), as bits:
    ///
    /// - 1 [`Proxies::TRANSFER`]: `transfer` and `burn`.
    /// - 2 [`Proxies::ACCEPT`]: `accept` (the issuer approves its
    ///   holders). A token without this bit in `may_proxy` is open to all.
    /// - 4 [`Proxies::SET_UP`]: `setOrder` and `setOffer`.
    /// - 8 [`Proxies::READ`]: `getBalance` and `getEscrow`.
    ///
    /// Any other bit is refused ("the token may not proxy this").
    Proxies, "Proxies"
}

impl Proxies {
    /// `transfer` and `burn`.
    pub const TRANSFER: Proxies = Proxies(0x01);
    /// `accept`. A token without this bit in `may_proxy` is open to all.
    pub const ACCEPT: Proxies = Proxies(0x02);
    /// `setOrder` and `setOffer`.
    pub const SET_UP: Proxies = Proxies(0x04);
    /// `getBalance` and `getEscrow`.
    pub const READ: Proxies = Proxies(0x08);
}

/// What a token's issuer has recorded for an account, as the event
/// `HolderSet`, the stored row and the query `holder` say it: nothing
/// (`forgetHolder`, or never recorded), approved (`allowHolder`),
/// rejected (`denyHolder`).
pub const HOLDER_NONE: u8 = 0;
/// The issuer approved the account (`allowHolder`): its `accept`
/// succeeds.
pub const HOLDER_APPROVED: u8 = 1;
/// The issuer rejected the account (`denyHolder`): its `accept` fails.
pub const HOLDER_REJECTED: u8 = 2;

/// What `canReceive` answers: the transfer would fail on arriving, land,
/// or wait for the receiver to take it.
pub const RECEIVE_FAILS: u8 = 0;
/// `canReceive`: the transfer would land at the address it is sent to.
pub const RECEIVE_LANDS: u8 = 1;
/// `canReceive`: the transfer would wait, held under its sender, for
/// the receiver to take it.
pub const RECEIVE_WAITS: u8 = 2;

/// What happens to strangers' deposits of a token into an account's
/// balance, as the account set it (`setState`'s `state`): they wait, held
/// under their sender, until the account takes them ([`STATE_ASK`]); they
/// land ([`STATE_ACCEPT`]); they fail ([`STATE_REJECT`]).
pub const STATE_ASK: u8 = 0;
/// `setState`: strangers' deposits of the token land in the account's
/// balance.
pub const STATE_ACCEPT: u8 = 1;
/// `setState`: strangers' deposits of the token fail.
pub const STATE_REJECT: u8 = 2;

/// The row of an address, as the service stores it: its `AddressTable`,
/// table [`ADDRESS_TABLE`], by (beneficiary, token, trustee, kind, tag).
/// For [`held`] only.
#[derive(
    Debug,
    Clone,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct AddressRow {
    /// The account the funds are held for.
    pub beneficiary: AccountNumber,
    /// The account that holds the funds; the same account as
    /// `beneficiary` for an account's own balance.
    pub trustee: AccountNumber,
    /// The address's type, as a bare byte (the number of a [`Kind`]).
    pub kind: u8,
    /// The number of the token the row is of.
    pub token: u32,
    /// The address's tag, as a bare number (that of a [`Tag`]); 0 for
    /// none.
    pub tag: u64,
    /// What is held at the address, in the token's smallest unit.
    pub amount: u64,
    /// The row's terms, as a bare byte (the bits of [`Terms`]).
    pub terms: u8,
    /// The row's orders, as a bare byte (the bits of [`Orders`]).
    pub orders: u8,
}

/// The number of the service's table of address rows.
pub const ADDRESS_TABLE: u16 = 3;

/// The key of an address's row within the service's table of address
/// rows (the primary index, then beneficiary, token, trustee, kind, tag).
///
/// For a PRIVILEGED service that is a party of the address and reads the
/// row itself, without entering the token service (billing reads a
/// payer's prepaid escrow this way before each transaction). The platform
/// does not let an ordinary service open another service's tables, and
/// this is no way around that: an ordinary service asks `getEscrow`.
/// The row's layout is the token service's own, and nothing checks this
/// copy of it against the service's when either is built: the billing
/// service's chain tests are what hold it (they buy fuel through the
/// service and read it back through this; a wrong key reads nothing).
pub fn address_key(token_id: u32, address: &Address) -> Vec<u8> {
    let mut key = psio::to_key(&0u8);
    key.extend_from_slice(&psio::to_key(&(
        address.beneficiary,
        token_id,
        address.trustee,
        address.kind.0,
        address.tag.0,
    )));
    key
}
#[cfg(not(psibase_sdk))]
#[crate::service(name = "tokens", dispatch = false, psibase_mod = "crate")]
#[allow(unused_variables)]
pub mod Service {
    use super::{
        Address, Escrow, IssuerName, Kind, OfferKey, Proxies, Seq, Tag, Terms, TokenName, TokenRow,
        TokenSettings, TransferFlags,
    };
    use crate::services::token_types::{Precision, Quantity};
    use crate::{AccountNumber, Memo, PackageHandle};

    /// Declares the indexes of the stored history. Run once at install.
    #[action]
    fn init() {
        unimplemented!()
    }

    /// Creates a token and gives its number. The sender is its issuer,
    /// for good. `precision` is the number of decimal places shown, at
    /// most 8; `max_issued` is the most that may ever be minted. The
    /// token starts with no setting.
    #[action]
    fn create(precision: Precision, max_issued: Quantity) -> u32 {
        unimplemented!()
    }

    /// `create`, with the settings the token starts with and the groups
    /// of actions it may come to route to its issuer's service.
    /// [`TokenSettings::ISSUER_SEES_ALL`] and `may_proxy` are given here
    /// or never.
    #[action]
    fn createWith(
        precision: Precision,
        max_issued: Quantity,
        settings: TokenSettings,
        may_proxy: Proxies,
    ) -> u32 {
        unimplemented!()
    }

    /// `createWith` and `setName` as one action: a token that has its
    /// issuer's name of it from the start.
    #[action]
    fn createNamed(
        precision: Precision,
        max_issued: Quantity,
        settings: TokenSettings,
        may_proxy: Proxies,
        name: TokenName,
    ) -> u32 {
        unimplemented!()
    }

    /// The same as `transfer` from `{sender, sender, unissued}` to the
    /// sender's own balance: only the token's issuer can.
    #[action]
    fn mint(token_id: u32, amount: Quantity, memo: Memo) -> Seq {
        unimplemented!()
    }

    /// The same as `transfer` from the sender's own balance to `{issuer,
    /// issuer, retired}`, which nothing leaves.
    #[action]
    fn burn(token_id: u32, amount: Quantity, memo: Memo) -> Seq {
        unimplemented!()
    }

    /// Moves `amount` of a token from one address to another: the one
    /// rule by which funds move.
    ///
    /// The funds may leave `from` if the sender is its trustee and the
    /// address lets the trustee withdraw, or its beneficiary and it lets
    /// the beneficiary withdraw; an all-or-nothing address gives up all
    /// of itself or nothing; a frozen address gives up nothing. The
    /// token's issuer may take from any address of its token unless the
    /// token has denied it the right.
    ///
    /// Arriving at an account's balance, they land if that account sent
    /// them or held them as trustee, or if it accepts the token and
    /// `flags` does not ask to wait; they fail if it rejects the token;
    /// and otherwise they wait, in a temporary escrow the sender holds
    /// for the receiver, until the receiver transfers that escrow to its
    /// balance or either side transfers it back. An account that has no
    /// balance of the token has not accepted it: a first payment waits.
    /// Arriving at an escrow, they land if its trustee or its beneficiary
    /// sent them, if it takes deposits from anyone, or if the trustee's
    /// offer opens it; anything else fails.
    ///
    /// `flags`: [`TransferFlags::PROVE`], [`TransferFlags::WAIT`].
    /// `terms`: the terms the sender expects of the escrow it pays into
    /// (0 states nothing). `memo` is text for people, at
    /// most 80 bytes; `data` at most 256 bytes of pjson. Both are in the
    /// transfer's events and in no row.
    #[action]
    fn transfer(
        token_id: u32,
        from: Address,
        to: Address,
        amount: Quantity,
        memo: Memo,
        data: Vec<u8>,
        flags: TransferFlags,
        terms: Terms,
    ) -> Seq {
        unimplemented!()
    }

    #[action]
    fn baseTransfer(
        token_id: u32,
        from: Address,
        to: Address,
        amount: Quantity,
        memo: Memo,
        data: Vec<u8>,
        flags: TransferFlags,
        terms: Terms,
    ) -> Seq {
        unimplemented!()
    }

    #[action]
    fn baseSetOrder(token_id: u32, address: Address, on: bool, terms: Option<Terms>) {
        unimplemented!()
    }

    #[action]
    fn baseSetOffer(token_id: u32, kind: Kind, terms: Option<Terms>) {
        unimplemented!()
    }

    #[action]
    fn baseGetEscrow(token_id: u32, address: Address) -> Escrow {
        unimplemented!()
    }

    #[action]
    fn issuerEvent(
        token_id: u32,
        from: Address,
        to: Address,
        amount: Quantity,
        memo: Memo,
        data: Vec<u8>,
    ) -> Seq {
        unimplemented!()
    }

    #[action]
    fn setProxies(token_id: u32, proxies: Proxies) {
        unimplemented!()
    }

    #[action]
    fn giveUpProxy(token_id: u32, bits: Proxies) {
        unimplemented!()
    }

    #[action]
    fn cancel(token_id: u32, days: u8) {
        unimplemented!()
    }

    #[action]
    fn sweep(
        token_id: u32,
        rows: Vec<Address>,
        offers: Vec<OfferKey>,
        holders: Vec<AccountNumber>,
        record: bool,
    ) {
        unimplemented!()
    }

    #[action]
    fn setOrder(token_id: u32, address: Address, on: bool, terms: Option<Terms>) {
        unimplemented!()
    }

    /// The token's issuer freezes or unfreezes an address.
    #[action]
    fn freeze(token_id: u32, address: Address, frozen: bool) {
        unimplemented!()
    }

    /// Accepting a token: the sender agrees to the terms of the token's
    /// issuer and may hold the token from now on (its own balance, which
    /// this opens, and what it holds for others). Fails where the issuer
    /// rejected the sender in advance, or approves its holders and did
    /// not approve this one (in advance, or when its service is asked:
    /// [`issuer`](super::issuer)).
    #[action]
    fn accept(token_id: u32) {
        unimplemented!()
    }

    /// The token's issuer approves `account` in advance of its accepting
    /// the token: its `accept` then succeeds without the issuer's service
    /// being asked. Refused once the token is open to all.
    #[action]
    fn allowHolder(token_id: u32, account: AccountNumber) {
        unimplemented!()
    }

    /// The token's issuer rejects `account` in advance of its accepting
    /// the token: its `accept` then fails. It does nothing to what the
    /// account already holds. Refused once the token is open to all.
    #[action]
    fn denyHolder(token_id: u32, account: AccountNumber) {
        unimplemented!()
    }

    /// The token's issuer takes away what it recorded for `account`
    /// (`allowHolder`, `denyHolder`). Never refused for an open token.
    #[action]
    fn forgetHolder(token_id: u32, account: AccountNumber) {
        unimplemented!()
    }

    /// What happens to strangers' deposits of this token into the
    /// sender's balance from now on: 0 they wait, held under their
    /// sender; 1 they land; 2 they fail. For an account that has
    /// accepted the token.
    #[action]
    fn setState(token_id: u32, state: u8) {
        unimplemented!()
    }

    /// The sender, as a trustee, offers escrows of `kind` in this token
    /// to anyone, for any beneficiary, on these terms. No terms
    /// withdraws the offer. Escrows already open keep theirs.
    #[action]
    fn setOffer(token_id: u32, kind: Kind, terms: Option<Terms>) {
        unimplemented!()
    }

    /// Turns settings of a token on, for good: `setting` is the bits to
    /// turn on, any of [`TokenSettings::UNRECALLABLE`],
    /// [`TokenSettings::UNFREEZABLE`], [`TokenSettings::UNCANCELLABLE`]
    /// (the same values `createWith` takes). A setting that is on already
    /// is nothing new; nothing turns one off.
    /// [`TokenSettings::ISSUER_SEES_ALL`] is fixed when the token is
    /// created and refused here. Issuer only.
    #[action]
    fn setTokenConf(token_id: u32, setting: TokenSettings) {
        unimplemented!()
    }

    /// Turns the issuer's list of every transfer of its token on or off
    /// ([`TokenSettings::KEEPS_HISTORY`]; the query `tokenHistory`).
    /// Issuer only, and only for a token created to let its issuer see
    /// all. Entries are listed from the moment it is on, never the ones
    /// before; turning it off removes none.
    #[action]
    fn setHistory(token_id: u32, on: bool) {
        unimplemented!()
    }

    /// Removes up to `n` (at most 64) expired entries of the history log
    /// (older than 18 months), oldest first, each with its index entries;
    /// answers how many it removed. Anyone may call it. The caller's
    /// transaction is credited the bytes it frees.
    #[action]
    fn cleanLog(n: u32) -> u32 {
        unimplemented!()
    }

    /// Sets the token's icon, or puts another in its place: `handle` is
    /// the 36 bytes of the content id of an image file in the content
    /// store (the Files app, `ipfs`; [`PackageHandle`](crate::PackageHandle)).
    /// Issuer only. Refused: bytes that are no content id's ("not a
    /// content id"); a handle the store has no file under ("the icon's
    /// file is not in the file store: store it first"); a file of more
    /// than 32,768 stored bytes ("an icon's file is at most 32,768
    /// bytes"). The handle the token has already changes nothing. A page asks for the image through its own host,
    /// at `/proxy/ipfs/ipfs/<the handle as text>`.
    #[action]
    fn setIcon(token_id: u32, handle: PackageHandle) {
        unimplemented!()
    }

    /// Takes the token's icon away. Issuer only.
    #[action]
    fn removeIcon(token_id: u32) {
        unimplemented!()
    }

    /// What the token is, in its issuer's words: three short texts a
    /// wallet shows beside the token's unique name. `display_name` is at
    /// most 32 bytes, `description` at most 60 characters (240 bytes),
    /// `rim` (the words on its coin's rim) at most 16 bytes; each is one
    /// line (no control character, no line separator). The three are
    /// given together; an empty one is none. None is unique and none
    /// is the token's identity. Issuer only. The words the token has
    /// already change nothing.
    #[action]
    fn describe(token_id: u32, display_name: String, description: String, rim: String) {
        unimplemented!()
    }

    /// Sets the sender's mark, or puts another in its place: `handle` is
    /// the 36 bytes of the content id of an image file in the content
    /// store, under `setIcon`'s rule (the file is in the store and is at
    /// most 32,768 stored bytes). A wallet shows it as the back of the
    /// coins of the tokens the sender issues. Any account, for itself.
    #[action]
    fn setMark(handle: PackageHandle) {
        unimplemented!()
    }

    /// Takes the sender's mark away. Refused where it has none.
    #[action]
    fn removeMark() {
        unimplemented!()
    }

    /// The sender's name for a kind of account it keeps ("Trading
    /// balance" for kind 16): `kind` is 16 to 255, `name` at most 24
    /// bytes, one line; empty takes the name away. A wallet shows it as
    /// text under the sender's account name. Any account, for the kinds
    /// of account it keeps.
    #[action]
    fn nameKind(kind: u8, name: String) {
        unimplemented!()
    }

    /// The two tokens a token stands for (a pool's share): `a` and `b`
    /// are tokens that exist, neither is `token_id`, and they differ.
    /// `setHalves(token_id, 0, 0)` takes the halves away. It is the
    /// issuer's word: the service does not hold it true. Issuer only.
    #[action]
    fn setHalves(token_id: u32, a: u32, b: u32) {
        unimplemented!()
    }

    /// The issuer names its token, once and for good: `name` is unique
    /// for the issuer. The token is called `issuer.name`.
    #[action]
    fn setName(token_id: u32, name: TokenName) {
        unimplemented!()
    }

    /// The name a token's issuer gave it, or nothing.
    #[action]
    fn getName(token_id: u32) -> Option<IssuerName> {
        unimplemented!()
    }

    /// The token an issuer gave this name to, or nothing.
    #[action]
    fn getNamed(issuer: AccountNumber, name: TokenName) -> Option<u32> {
        unimplemented!()
    }

    #[action]
    fn getToken(token_id: u32) -> Option<TokenRow> {
        unimplemented!()
    }

    /// What `account` can spend itself. For the account, and for the
    /// issuer of a token that was created letting it see all; nobody
    /// else is told.
    #[action]
    fn getBalance(token_id: u32, account: AccountNumber) -> Quantity {
        unimplemented!()
    }

    /// What is in an escrow. For its trustee and its beneficiary, and
    /// for the issuer of a token that was created letting it see all;
    /// nobody else is told.
    #[action]
    fn getEscrow(token_id: u32, address: Address) -> Escrow {
        unimplemented!()
    }

    /// `getEscrow` asked for `asker`, by the token service's own query
    /// service and by nobody else.
    #[action]
    fn readAs(token_id: u32, asker: AccountNumber, address: Address) -> Escrow {
        unimplemented!()
    }

    /// What `account` offers as a trustee for a type of escrow in a
    /// token: the terms such an escrow opens with, or nothing. Public.
    #[action]
    fn getOffer(token_id: u32, account: AccountNumber, kind: Kind) -> Option<Terms> {
        unimplemented!()
    }

    /// What a transfer of the token from `from` to `to` would do on
    /// arriving, as sent by the trustee of `from`: [`super::RECEIVE_FAILS`],
    /// [`super::RECEIVE_LANDS`] or [`super::RECEIVE_WAITS`]. It says
    /// nothing of whether the funds may leave `from`. It changes nothing
    /// and never fails; anyone may ask. The built-in rule's answer: a
    /// token that proxies transfers is not asked.
    #[action]
    fn canReceive(token_id: u32, from: Address, to: Address) -> u8 {
        unimplemented!()
    }

    /// The merkle event of a movement, emitted when the transfer asked
    /// for it or a standing order on the address it left does.
    #[event(merkle)]
    pub fn proven(
        token_id: u32,
        a: AccountNumber,
        b: AccountNumber,
        c: AccountNumber,
        d: AccountNumber,
        from_kind: u8,
        to_kind: u8,
        from_tag: Tag,
        to_tag: Tag,
        amount: u64,
        memo: String,
        data: Vec<u8>,
    ) {
        unimplemented!()
    }
}
#[cfg(not(psibase_sdk))]
#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}
#[cfg(not(psibase_sdk))]
/// WHAT A TOKEN'S ISSUER SERVICE IMPLEMENTS for the groups of actions its
/// token proxies (`setProxies`). The token service calls these on the
/// issuer's ACCOUNT, with the token's number (one account may issue
/// several tokens). EVERY HANDLER MUST CHECK THAT ITS CALLER IS THE TOKEN
/// SERVICE: anybody can call an action.
///
/// Each call has three outcomes, the handler's choice: ABORT (the action
/// is refused, with the handler's message); return `false` / `None`
/// ("continue": the built-in then runs for the original sender); return
/// `true` / `Some` ("handled": the built-in does not run, and for a read
/// the caller gets the amount returned). While it is asked the issuer may
/// call the token service's base actions (`baseTransfer`, ...) and
/// `issuerEvent`; calling the proxied action itself asks it again.
pub mod issuer {
    #[crate::service(name = "issuer", dispatch = false, psibase_mod = "crate")]
    #[allow(unused_variables)]
    pub mod Service {
        use super::super::{Address, Escrow, Kind, Terms, TransferFlags};
        use crate::services::token_types::Quantity;
        use crate::AccountNumber;

        /// `sender` calls `transfer` (or `burn`: `to` is then the
        /// retired address) of `token_id`.
        #[action]
        fn onTransfer(
            token_id: u32,
            sender: AccountNumber,
            from: Address,
            to: Address,
            amount: Quantity,
            memo: String,
            data: Vec<u8>,
            flags: TransferFlags,
            terms: Terms,
        ) -> bool {
            unimplemented!()
        }

        /// `account`, for which the issuer has recorded nothing, asks to
        /// hold `token_id`.
        #[action]
        fn onAccept(token_id: u32, account: AccountNumber) -> bool {
            unimplemented!()
        }

        #[action]
        fn onSetOrder(
            token_id: u32,
            sender: AccountNumber,
            address: Address,
            on: bool,
            terms: Option<Terms>,
        ) -> bool {
            unimplemented!()
        }

        #[action]
        fn onSetOffer(
            token_id: u32,
            sender: AccountNumber,
            kind: Kind,
            terms: Option<Terms>,
        ) -> bool {
            unimplemented!()
        }

        /// `asker` asks what is at `address` (`getBalance`, `getEscrow`).
        /// `Some`: the row as the issuer's books have it, in the shape
        /// `getEscrow` answers (amount, terms, orders, whether there is
        /// one); `None`: "continue", the token service answers.
        #[action]
        fn onRead(token_id: u32, asker: AccountNumber, address: Address) -> Option<Escrow> {
            unimplemented!()
        }
    }
}

// ---------------------------------------------------------------------
// THE NAMED VALUES OF THE QUERY SCHEMA (the query service `tokens+1` and
// the wallet's client plugin, which answers the same schema): each has a
// name in the schema, a meaning, a text form (JSON; a GraphQL query or
// answer written as text) and a binary form (PSSZ; a query sent as pql).

/// A TOKEN'S NUMBER: given by the token service when the token is
/// created, counted up from 1, never changed and never used again. It is
/// how every action, row and event names a token.
///
/// Text: the number (`7`). Binary: 4 bytes, little-endian; in a key, 4
/// bytes big-endian.
#[derive(
    Debug,
    Default,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::Key,
    psio::JsonText,
    psio::Serde,
)]
#[psio(transparent)]
pub struct TokenId(pub u32);
psio::async_graphql_scalar!(TokenId, "TokenId", pql);

impl From<u32> for TokenId {
    fn from(id: u32) -> TokenId {
        TokenId(id)
    }
}
impl From<TokenId> for u32 {
    fn from(id: TokenId) -> u32 {
        id.0
    }
}

/// AN AMOUNT OF A TOKEN, as the ledger stores it: a whole number of the
/// token's smallest unit. The token's `precision` says where the decimal
/// point is shown (the amount 12345 of a token of precision 2 is shown
/// as 123.45); it changes no stored number.
///
/// Text: its DECIMAL DIGITS IN A STRING, always (`"12345"`, `"0"`): a
/// JSON number does not hold 64 bits, and a reader is never given
/// sometimes a number and sometimes a string. Read from such a string
/// (digits only, no sign, no leading zero but `"0"` itself) and from
/// nothing else. Binary: 8 bytes, little-endian. (A node that does not
/// know this scalar's text form writes the bare number, with every
/// digit.)
#[derive(
    Debug,
    Default,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::Key,
    psio::Serde,
)]
#[psio(transparent, custom = "Amount")]
pub struct Amount(pub u64);

impl Amount {
    /// The amount this number is, in a token's smallest unit.
    pub const fn new(value: u64) -> Amount {
        Amount(value)
    }
    /// The number.
    pub const fn value(self) -> u64 {
        self.0
    }
}

impl From<u64> for Amount {
    fn from(value: u64) -> Amount {
        Amount(value)
    }
}

/// Decimal digits as a number is written once: no sign, no space, no
/// leading zero but "0" itself.
fn plain_digits(text: &str) -> bool {
    !text.is_empty()
        && text.bytes().all(|b| b.is_ascii_digit())
        && (text.len() == 1 || !text.starts_with('0'))
}

impl psio::json::TextForm for Amount {
    fn to_text(&self, out: &mut String) {
        out.push_str(&self.0.to_string());
    }
    fn from_text(text: &str) -> Option<Self> {
        plain_digits(text)
            .then(|| text.parse().ok())
            .flatten()
            .map(Amount::new)
    }
}
psio::json_text_form!(Amount);
psio::async_graphql_scalar!(Amount, "Amount", pql);

/// A SUM OF AMOUNTS that can pass 64 bits: a token's volume since it was
/// created (every transfer's amount, added up), in the token's smallest
/// unit.
///
/// Text: its DECIMAL DIGITS IN A STRING, always (`"2600"`,
/// `"340282366920938463463374607431768211455"`), read from such a
/// string and from nothing else. Binary: 16 bytes, little-endian. (A
/// node that does not know this scalar's text form writes a JSON number,
/// which does not keep the digits of a volume above 2^53.)
#[derive(
    Debug,
    Default,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::Serde,
)]
#[psio(transparent, custom = "Volume")]
pub struct Volume(pub u128);

impl psio::json::TextForm for Volume {
    fn to_text(&self, out: &mut String) {
        out.push_str(&self.0.to_string());
    }
    fn from_text(text: &str) -> Option<Self> {
        plain_digits(text)
            .then(|| text.parse().ok())
            .flatten()
            .map(Volume)
    }
}
psio::json_text_form!(Volume);
psio::async_graphql_scalar!(Volume, "Volume", pql);

/// A DAY: the number of days since 1 January 1970 (UTC), which is how
/// the ledger dates a token's daily totals (a block's time in seconds,
/// divided by 86,400).
///
/// Text: the number (`20804`). Binary: 4 bytes, little-endian.
#[derive(
    Debug,
    Default,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(transparent)]
pub struct Day(pub u32);
psio::async_graphql_scalar!(Day, "Day", pql);

/// WHAT A TOKEN'S ISSUER HAS RECORDED FOR AN ACCOUNT in advance of its
/// accepting the token (`allowHolder`, `denyHolder`, `forgetHolder`): the
/// values [`HOLDER_NONE`], [`HOLDER_APPROVED`], [`HOLDER_REJECTED`] by
/// name.
///
/// Text: its name (`"none"`, `"approved"`, `"rejected"`). Binary: one
/// byte, its number (0, 1, 2); any other number is refused wherever one
/// is read.
#[repr(u8)]
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[serde(rename_all = "camelCase")]
pub enum HolderState {
    /// 0: the issuer has recorded nothing for the account.
    None = 0,
    /// 1: approved (`allowHolder`): the account may accept the token.
    Approved = 1,
    /// 2: rejected (`denyHolder`): the account's `accept` is refused.
    Rejected = 2,
}
psio::async_graphql_scalar!(HolderState, "HolderState", pql);

impl HolderState {
    /// The state a stored number is ([`HOLDER_NONE`] and the two
    /// others). `None`: no state has that number.
    pub const fn of(number: u8) -> Option<HolderState> {
        match number {
            HOLDER_NONE => Some(HolderState::None),
            HOLDER_APPROVED => Some(HolderState::Approved),
            HOLDER_REJECTED => Some(HolderState::Rejected),
            _ => None,
        }
    }
}

/// THE PJSON A TRANSFER CARRIED (`transfer`'s `data`): at most 256
/// bytes, for the services and pages involved; the token service checks
/// only that it is well formed, and keeps it in the transfer's event and
/// in no row. Empty for none.
///
/// Text: as bytes are written in JSON. The node's text door answers
/// the list of the bytes' numbers (`[10, 31]`; `[]` for none); psio's
/// interoperable JSON (`psio::to_ijson`) writes their hex digits
/// (`"0a1f"`). Binary: the bytes, as a list of bytes is packed.
#[derive(
    Debug,
    Default,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
#[psio(transparent)]
pub struct TransferData(pub Vec<u8>);
psio::async_graphql_scalar!(TransferData, "TransferData", pql);

#[cfg(test)]
mod scalar_tests {
    use super::*;

    #[test]
    fn an_amount_is_its_digits_in_text_always_and_eight_bytes_in_binary() {
        for (amount, text) in [
            (0u64, "\"0\""),
            (12345, "\"12345\""),
            // What a JSON number holds exactly, one above it, and the most.
            (9007199254740991, "\"9007199254740991\""),
            (9007199254740992, "\"9007199254740992\""),
            (u64::MAX, "\"18446744073709551615\""),
        ] {
            assert_eq!(psio::to_json(&Amount::new(amount)), text);
            assert_eq!(psio::to_ijson(&Amount::new(amount)), text);
            assert_eq!(
                psio::from_json::<Amount>(text).unwrap(),
                Amount::new(amount)
            );
            assert_eq!(psio::to_pssz(&Amount::new(amount)), amount.to_le_bytes());
        }
        // Never a number, a sign, a space, a leading zero, a decimal
        // point, hex, nothing, or more than 64 bits hold.
        for bad in [
            "7",
            "\"+7\"",
            "\"-7\"",
            "\" 7\"",
            "\"007\"",
            "\"1.5\"",
            "\"0x10\"",
            "\"\"",
            "\"18446744073709551616\"",
        ] {
            assert!(psio::from_json::<Amount>(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_other_named_values_have_their_text_and_their_bytes() {
        assert_eq!(psio::to_json(&TokenId(7)), "7");
        assert_eq!(psio::to_pssz(&TokenId(7)), 7u32.to_le_bytes());
        assert_eq!(psio::from_json::<TokenId>("7").unwrap(), TokenId(7));
        // A volume: digits in a string whatever its size; 16 bytes.
        for (volume, text) in [
            (0u128, "\"0\""),
            (2600, "\"2600\""),
            (55340232221128654846, "\"55340232221128654846\""),
            (u128::MAX, "\"340282366920938463463374607431768211455\""),
        ] {
            assert_eq!(psio::to_json(&Volume(volume)), text);
            assert_eq!(psio::from_json::<Volume>(text).unwrap(), Volume(volume));
            assert_eq!(psio::to_pssz(&Volume(volume)), volume.to_le_bytes());
        }
        for bad in ["2600", "\"2.6e3\"", "\"-1\"", "\"\"", "\"0x10\""] {
            assert!(psio::from_json::<Volume>(bad).is_err(), "{bad}");
        }
        assert_eq!(psio::to_json(&Day(20804)), "20804");
        assert_eq!(psio::to_pssz(&Day(20804)), 20804u32.to_le_bytes());
        // A holder's state: its name in text, its number in binary.
        for (state, text, number) in [
            (HolderState::None, "\"none\"", HOLDER_NONE),
            (HolderState::Approved, "\"approved\"", HOLDER_APPROVED),
            (HolderState::Rejected, "\"rejected\"", HOLDER_REJECTED),
        ] {
            assert_eq!(psio::to_json(&state), text);
            assert_eq!(psio::to_pssz(&state), [number]);
            assert_eq!(HolderState::of(number), Some(state));
            assert_eq!(psio::from_json::<HolderState>(text).unwrap(), state);
        }
        assert_eq!(HolderState::of(3), None);
        assert!(psio::from_pssz::<HolderState>(&[3]).is_err());
        // A transfer's data: hex in text.
        let data = TransferData(vec![0x0a, 0x1f]);
        // (In the interoperable JSON, which is what a query's answer is
        // written in; psio's strict JSON writes bytes as a list.)
        assert_eq!(psio::to_ijson(&data).to_lowercase(), "\"0a1f\"");
        assert_eq!(psio::from_ijson::<TransferData>("\"0a1f\"").unwrap(), data);
        assert_eq!(psio::to_ijson(&TransferData::default()), "\"\"");
        assert_eq!(psio::to_pssz(&data), psio::to_pssz(&vec![0x0au8, 0x1f]));
    }
}

#[cfg(test)]
mod address_tests {
    use super::*;

    fn account(text: &str) -> AccountNumber {
        text.parse().unwrap()
    }

    /// The bytes every twin of `Address` must pack to: this type, and the
    /// service's own (held to the same vector in the service's tests,
    /// `an_address_packs_to_its_25_bytes_and_the_final_records_to_theirs`).
    /// (The wallet's client API has no such twin: its `Address` is what a
    /// view is shown, with its accounts as text, and is not these bytes.)
    pub const VECTOR: [u8; 25] = [
        0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, // trustee
        0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, // beneficiary
        0x21, // kind
        0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0xf8, // tag
    ];

    #[test]
    fn an_address_is_25_bytes_fixed_and_reads_back() {
        let address = Address {
            trustee: AccountNumber::new(0x0807060504030201),
            beneficiary: AccountNumber::new(0x1817161514131211),
            kind: Kind(0x21),
            tag: Tag(0xf837363534333231),
        };
        let packed = psio::to_pssz(&address);
        // Two accounts, one byte, one number: nothing before or between.
        assert_eq!(packed, VECTOR);
        assert_eq!(psio::from_pssz::<Address>(&packed).unwrap(), address);
        // The same size whatever it holds: an own balance too.
        assert_eq!(psio::to_pssz(&Address::own(account("alice"))).len(), 25);
        // One byte short or long is not an address.
        assert!(psio::from_pssz::<Address>(&packed[..24]).is_err());
        // In a list each takes exactly its 25 bytes (no offset, no size).
        let list = psio::to_pssz(&vec![address, address]);
        assert_eq!(list.len() - psio::to_pssz(&Vec::<Address>::new()).len(), 50);
    }

    #[test]
    fn the_small_final_records_have_only_their_members_bytes() {
        let key = OfferKey {
            trustee: account("alice"),
            kind: Kind::own(1),
        };
        assert_eq!(psio::to_pssz(&key).len(), 9);
        let name = IssuerName {
            issuer: account("alice"),
            name: TokenName::from_exact("usd").unwrap(),
        };
        assert_eq!(psio::to_pssz(&name).len(), 16);
    }

    #[test]
    fn a_tag_is_its_number_in_binary_and_its_digits_in_text() {
        assert_eq!(psio::to_pssz(&Tag(7)), 7u64.to_le_bytes());
        assert_eq!(psio::to_key(&Tag(7)), 7u64.to_be_bytes());
        // In text: its decimal digits in a string, whatever its size.
        for (tag, text) in [
            (0u64, "\"0\""),
            (7, "\"7\""),
            (9007199254740993, "\"9007199254740993\""),
            (u64::MAX, "\"18446744073709551615\""),
        ] {
            assert_eq!(psio::to_json(&Tag(tag)), text);
            assert_eq!(psio::to_ijson(&Tag(tag)), text);
            assert_eq!(psio::from_json::<Tag>(text).unwrap(), Tag(tag));
        }
        // No hex, no name, no empty text, no sign, no leading zero, no
        // bare number, nothing above 64 bits: a tag in text is its digits.
        for bad in [
            "\"\"",
            "\"ff\"",
            "\"0x7\"",
            "\"savings\"",
            "\"-1\"",
            "\"007\"",
            "7",
            "\"18446744073709551616\"",
        ] {
            assert!(psio::from_json::<Tag>(bad).is_err(), "{bad}");
        }
        // 0 is "none", and the only one.
        assert!(Tag::NONE.is_none() && Tag::default() == Tag::NONE && !Tag(1).is_none());
        assert_eq!(Address::own(account("alice")).tag, Tag::NONE);
    }

    /// A TRANSFER'S NUMBER: 8 bytes in binary (little-endian packed,
    /// big-endian in a key, so that keys are in the order things
    /// happened), its digits in a string as text; its high half is its
    /// block's time and it is the tag a waiting transfer is kept under.
    /// The value is above 2^63, as every number is from 2038.
    #[test]
    fn a_seq_is_its_number_in_binary_and_its_digits_in_text() {
        const N: u64 = 0xf000_0000_0000_0007;
        let seq = Seq(N);
        assert_eq!(psio::to_pssz(&seq), N.to_le_bytes());
        assert_eq!(psio::to_key(&seq), N.to_be_bytes());
        // (Keys sort as the numbers do, across the sign bit too.)
        assert!(psio::to_key(&Seq(i64::MAX as u64)) < psio::to_key(&seq));
        for (number, text) in [
            (0u64, "\"0\""),
            (7, "\"7\""),
            (N, "\"17293822569102704647\""),
        ] {
            assert_eq!(psio::to_json(&Seq(number)), text);
            assert_eq!(psio::to_ijson(&Seq(number)), text);
            assert_eq!(serde_json::to_string(&Seq(number)).unwrap(), text);
            assert_eq!(psio::from_json::<Seq>(text).unwrap(), Seq(number));
        }
        for bad in [
            "\"\"",
            "\"0x7\"",
            "\"-1\"",
            "\"007\"",
            "7",
            "\"18446744073709551616\"",
        ] {
            assert!(psio::from_json::<Seq>(bad).is_err(), "{bad}");
        }
        assert_eq!(seq.seconds(), 0xf000_0000);
        assert_eq!(seq.tag(), Tag(N));
        assert_eq!(seq.value(), N);
        assert!(Seq::NONE.is_none() && Seq::default() == Seq::NONE && !seq.is_none());
    }

    #[test]
    fn a_tag_of_a_name_is_the_names_code_and_shows_as_the_name() {
        let savings = Tag::of_name("savings").unwrap();
        assert_eq!(savings.0, psio::compress_name::name_to_number("savings"));
        assert_eq!(savings.name().as_deref(), Some("savings"));
        // Not names: capitals, a space, a digit first, 19 characters, nothing.
        for bad in ["Savings", "my savings", "1st", "abcdefghijklmnopqrs", ""] {
            assert_eq!(Tag::of_name(bad), None, "{bad}");
        }
        // A number that is no name's code has no name.
        assert_eq!(Tag(1).name(), None);
        assert_eq!(Tag::NONE.name(), None);
    }

    #[test]
    fn the_key_of_an_address_row_ends_with_the_tag() {
        // (What `vserver` holds for `alice` under its type 16, the first
        // a trustee gives a meaning of its own, with the tag 9.)
        let address = Address::tagged(
            account("vserver"),
            account("alice"),
            Kind::FIRST_FREE,
            Tag(9),
        );
        let key = address_key(3, &address);
        // table index, beneficiary, token, trustee, kind, tag.
        assert_eq!(key.len(), 1 + 8 + 4 + 8 + 1 + 8);
        assert_eq!(&key[key.len() - 8..], &9u64.to_be_bytes());
        assert_ne!(
            key,
            address_key(
                3,
                &Address {
                    tag: Tag(10),
                    ..address
                }
            )
        );
    }
}

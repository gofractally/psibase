//! The interface of the invite service's client plugin (`invite`'s
//! `/client/client-plugin.wasm`).
//!
//! A GIFT INVITE is a link that makes one new account, which starts with
//! fuel and a welcome gift its inviter paid for. On a network that has a
//! `favor` service, the inviter's good will is put on record there when
//! the account is made: a record of good will, not a claim on anybody. On
//! a network with none (the base system has none) the invite gives the
//! same and no favor comes of it: `Invite::favor` is empty.
//!
//! All of it but `made_me` is for this app's own view (the page of
//! `invite`), as the signed-in account. The key of an invite never leaves the device but as
//! part of the link: the view makes it, hands it over here sealed, and
//! this plugin keeps the link's secret in a table of this device, so that
//! the link can be shown again while the invite is open.
//!
//! WHO AN INVITE IS FOR is the inviter's own note ("Mom", "Sam from work"),
//! and it is PRIVATE TO THEM ON THIS DEVICE: kept in the same kind of table
//! as the link's secret (the host keeps it for this device, this network
//! and this account; no other app's plugin can read it), never part of a
//! transaction, a query, the link, the link's card or the accept page. An
//! invite made on another device has no label here.

use psibase_client_plugin::interface;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "invite";

/// What making a gift invite takes, for the signed-in account.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Quote {
    /// The network bills resources in a token: without that there is
    /// nothing to give, and no gift invite.
    pub available: bool,
    /// What the token is called, and its number of decimal places.
    pub label: String,
    pub precision: u8,
    /// What the network takes for the transaction that will make the
    /// account, beyond the fuel and the gift (never given back): a
    /// decimal, and the whole number of the smallest unit as digits.
    pub cost: String,
    pub cost_units: String,
    /// What the account has on deposit with the invite service now.
    pub deposit: String,
    pub deposit_units: String,
}

/// A gift invite the signed-in account made.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Invite {
    pub id: u32,
    /// The id as the link has it: `/i/<address>`.
    pub address: String,
    /// Decimals of the token `label`.
    pub fuel: String,
    pub gift: String,
    pub label: String,
    /// The favor on record once it is used: THE BARE NUMBER OF STEPS the
    /// invite's record holds, in digits (`2000000`), and EMPTY where it
    /// holds none: a host's sign-up, and every invite of a network with
    /// no `favor` service. A view says nothing of favor then.
    ///
    /// It is NOT what a person reads, and a view does not show it as an
    /// amount: the steps are of a unit of the `favor` service's, and the
    /// unit, its decimal places, its letters and how an amount of it is
    /// written are that service's own. Wording it is owed to Favor's own
    /// plugin, asked when it is shown.
    pub favor: String,
    /// `open`, `used`, `expired`, `cancelled`.
    pub state: String,
    /// The account it made; empty while there is none.
    pub account: String,
    /// Seconds since 1970.
    pub expires: u32,
    /// It ran out, and what it held has not been taken back yet.
    pub reclaimable: bool,
    /// The secret of its link, if THIS DEVICE made it and it is open;
    /// empty otherwise (the link cannot be shown again then).
    pub secret: String,
    /// Who the inviter said it is for, ON THIS DEVICE; empty: nothing was
    /// said here (or it was said on another device).
    pub whom: String,
    /// The account it made is one of the inviter's contacts, AS FAR AS
    /// THIS DEVICE WAS TOLD: the Contacts app said so when the inviter
    /// added it from here (`add_contact`). Contacts tells no app its list,
    /// so false is "not known", not "no".
    pub in_contacts: bool,
}

/// How an invite's link looks where it is pasted (a chat, a post): what the
/// link's own document says of itself to whoever previews it.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct LinkCard {
    pub title: String,
    pub description: String,
    /// The picture's address under the link's own host (it begins with
    /// `/`); empty: the link has no picture.
    pub picture: String,
    /// What the picture measures.
    pub width: u32,
    pub height: u32,
}

/// The most characters of a label (what a nickname in Contacts may be,
/// since that is what it is offered as).
pub const MAX_WHOM: usize = 40;

/// What a command answered: a sentence to show.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Done {
    pub text: String,
    /// The block it was applied in; 0 where the host did not say.
    pub block: u32,
}

interface! {
    pub trait Api = "invite" {
        fn login(user: String, service: String, chain: String);

        /// What a gift invite takes now, and the account's deposit.
        fn quote() -> Quote;
        /// The gift invites the signed-in account made (at most 100), the newest first.
        fn invites() -> Vec<Invite>;
        /// How the link of the invite `id` looks where it is pasted: asked
        /// of the invite service, which answers what the link's own
        /// document says in its head. Nothing of the link's secret is in it.
        fn link_card(id: u32) -> LinkCard;
        /// Makes the gift invite `id` in ONE transaction this plugin
        /// opens: where the account's deposit with the invite service is
        /// short of `fuel + gift + cost`, the wallet is asked for the
        /// rest (its `request_payment`: the wallet decides, asks the
        /// person where it must, and adds its own transfer), and this
        /// plugin adds its own action.
        /// `fingerprint`: the SHA-256 of the invite key's public half (DER), 64 hex digits.
        /// `sealed`: the invite key, encrypted with the link's secret, as the chain keeps it.
        /// `secret`: the link's secret, kept on this device only.
        /// `fuel`, `gift`: decimals of the billing token.
        /// `back`: the path of the view that asks, where a person returns from the wallet.
        /// `whom`: who it is for, in the inviter's words; empty: not said. Kept on this device only.
        /// Fails with `needs-user` (the wallet's) while the person has
        /// not decided: ask again, the same, afterwards.
        fn create(id: u32, fingerprint: String, sealed: String, secret: String, fuel: String, gift: String, back: String, whom: String) -> Done;
        /// Says who the invite `id` is for (one line, at most
        /// [`MAX_WHOM`] characters), or with an empty text takes the
        /// label away. On this device only; nothing is sent anywhere.
        fn label(id: u32, whom: String);
        /// "Add the account the invite `id` made to my contacts": asked of
        /// the Contacts app's plugin (`suggest`), with the invite's label
        /// offered as the nickname. THE PERSON ADDS IT in Contacts' own
        /// view, where they can change the nickname; this app is told only
        /// whether that account is a contact now, and remembers that on
        /// this device. True: it is. Fails with `needs-user` (Contacts')
        /// while the person has not decided, and `declined` if they did
        /// not add it. `back`: as for `create`.
        fn add_contact(id: u32, back: String) -> bool;
        /// Whether the gift invite `id` made THE SIGNED-IN ACCOUNT: what a
        /// new account's welcome asks before it names an inviter. The
        /// account is never an argument: it is who is signed in, asked of
        /// the invite service with that account's own session, which is
        /// answered about itself (and nobody else is, of this account).
        /// False for nobody signed in. FOR ANY APP'S PLUGIN AND THE DOCK:
        /// it says of the account only what the account's own arrival
        /// address already said to the page that asks.
        fn made_me(id: u32) -> bool;
        /// Takes an open invite back: its link stops working, and the
        /// fuel and the gift go back to the account's deposit with the
        /// invite service.
        fn cancel(id: u32) -> Done;
        /// Takes back what an invite that ran out unused held: to the same deposit.
        fn reclaim(id: u32) -> Done;
    }
}

//! The interface of Favor's client plugin (`favor`'s `/client/client-plugin.wasm`).
//!
//! A FAVOR is a non-binding accounting of good will or favors done; favors
//! should balance out. Nothing here is a claim on anybody: it is a record
//! two people keep of what they have done for each other, counted in a
//! UNIT the two choose from the built-in ones: a currency in circulation,
//! gold or silver by the ounce, `BTC`, `ETH`, `PSI` or the hour
//! ([`Api::units`]). A unit is what two people count in: it is tied to no
//! token, and nothing here moves one.
//!
//! A UNIT IS A NUMBER, its code ([`Unit::code`]), in every record and
//! every call; AN AMOUNT IS A WHOLE NUMBER of the unit's smallest steps
//! (cents of `USD`, yen of `JPY`, satoshis of `BTC`). Neither is ever
//! text here: the plugin reads no amount and no unit from words. How an
//! amount is written for a person is the unit's places ([`shown`]); what a
//! person types is turned into a unit and an amount by the view they type
//! it in, before any call.
//!
//! GOOD WILL IS AN OFFER AND AN ACCEPTANCE. What one of two extends the
//! other ([`Tie::you_extend`], [`Tie::they_extend`]) counts as far as the
//! other accepts it ([`Tie::they_accept`], [`Tie::you_accept`]): the
//! smaller of the two is in effect, and it is what the two `can_flow`
//! figures are worked out from. Anybody may extend anybody any amount; it
//! moves nothing and makes nobody a way for others until it is accepted.
//! So an account's ties are in FOUR lists, each tie in exactly one: its
//! people ([`Api::people`]: the ties whose side it set), and three of what
//! was extended to it and it has not made its own: by somebody it has a
//! tie with ([`Api::offers`]), by anybody else
//! ([`Api::offers_from_others`]), and what it put aside
//! ([`Api::put_aside`]).
//!
//! WHAT IS BYTES IS BYTES, and a kind is a number: a request's name and its
//! secret are 32 bytes ([`Request::hash`], [`Made::secret`]), a reference
//! 16 bytes that the plugin makes from its host's randomness
//! ([`Quote::reference`], [`Api::reference`]), and an entry's kind one of
//! seven numbers ([`kind`]). None is text in any record or call; a view
//! writes bytes as hex digits where a person reads them, and reads a secret
//! a person pastes into its bytes before it calls.
//!
//! An amount that is given or recorded is at most [`MAX_AMOUNT`], which a
//! page's number holds exactly. Only what CAN FLOW across a tie both of
//! whose sides extend very much can be more (at most twice that): psio
//! writes a 64-bit number above 2^53 - 1 for a page as its digits, never
//! rounded.
//!
//! The plugin's API is the UI: a view draws what these calls return and
//! sends what the person does, and holds no logic of its own. All of it is
//! for this app's own views (the page of `favor` and its terminal view),
//! as the signed-in account: no other app's plugin or page is answered.
//!
//! Every list is a connection, read a page at a time with the cursors the
//! plugin gives; a view never builds a cursor. Times are seconds since
//! 1970; account names are plain (`alice`).
//!
//! How the names are spelled for a page (psio's `JsonText`): a record's
//! members and a method's parameters as they are written here (snake
//! case), a connection's own members in camel case (`pageInfo`,
//! `hasNextPage`), an absent optional as `null`. Arguments are an object
//! by parameter name.

use psibase_client_plugin::{interface, Connection, Page};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub const SERVICE: &str = "favor";

/// The unit an invite's favor is recorded in (`PSI`, by its code): where
/// a newcomer's first tie is, and what a view opens on.
pub const INVITE_UNIT: u16 = favor_core::PSI.0;

/// The most an amount that is given or recorded may be, in a unit's
/// smallest steps: the same for every unit, and below 2^53.
pub const MAX_AMOUNT: u64 = 9_000_000_000_000_000;

/// What is accepted by one who takes WHATEVER the other extends, now and
/// later ([`Api::extend`]'s `accept`, [`Tie::you_accept`]): the most an
/// amount may be. A view says it in a word ("all"), not as a figure.
pub const ACCEPT_ALL: u64 = MAX_AMOUNT;

/// How an amount is written for a person, and the most places a unit
/// has: `favor_core`'s, which is where a unit's places are.
pub use favor_core::{shown, MAX_PLACES};

/// One of the built-in units: what a tie is counted in.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Unit {
    /// Its number: what every record and every call names it by. A
    /// currency's is its ISO 4217 numeric code (`USD` is 840).
    pub code: u16,
    /// What it is written with after an amount: `USD`, `XAU`, `HOUR`.
    #[psio(max = 4)]
    pub letters: String,
    /// Its name: `US Dollar`, `Gold`, `hour`.
    #[psio(max = 64)]
    pub name: String,
    /// How many decimal places its smallest step is of it: 2 for `USD`
    /// (an amount of 150 is 1.50), 0 for `JPY`, 8 for `BTC`. At most
    /// [`MAX_PLACES`].
    pub places: u8,
}

/// You and one other person, in one unit.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Tie {
    pub peer: String,
    /// The unit's code ([`Unit::code`]). Every amount of the record is a
    /// whole number of its smallest steps.
    pub unit: u16,
    /// "Favors they have shown you". 0 where the balance is in your
    /// favor: of this and `shown_by_you` at most one is not zero.
    pub shown_to_you: u64,
    /// "Favors you have shown them".
    pub shown_by_you: u64,
    /// "Good will you extend": how much favor you are willing to show them
    /// before any comes back. Yours alone to set (`extend`).
    pub you_extend: u64,
    /// "Good will they extend": theirs alone to set.
    pub they_extend: u64,
    /// How much of the good will they extend you accept: yours alone to
    /// set (`extend`). [`ACCEPT_ALL`]: whatever they extend. What is in
    /// effect of their good will is the smaller of this and `they_extend`;
    /// 0 where you have not answered what they extend, or put it aside.
    pub you_accept: u64,
    /// How much of the good will you extend they accept: theirs alone to
    /// set. 0 where they have not answered (which is all that is known:
    /// whether they have seen it, left it or put it aside is not told).
    pub they_accept: u64,
    /// How much more favor they can show you now (what `record_favor` has
    /// room for with them directly): what is in effect of their good
    /// will, with what stands in your favor.
    pub can_flow_to_you: u64,
    /// "Can flow back to @peer": how much favor you can show them now.
    pub can_flow_to_them: u64,
    /// What you keep of a favor you pass on to them, in millionths.
    pub your_fee_ppm: u32,
    pub their_fee_ppm: u32,
    /// Whether favors between others may go by way of you toward them.
    /// False until you set your own side of the tie (`extend`): the one
    /// who made the tie set only their own side, and a side that is not
    /// yet set extends nothing, keeps nothing and passes nothing on.
    pub your_forwarding: bool,
    pub their_forwarding: bool,
}

/// The kinds of a history entry (`Entry::kind`): the numbers of
/// `favor_core::entry::Kind`, which the service stores.
pub mod kind {
    use favor_core::entry::Kind;
    /// You recorded a favor `peer` showed you.
    pub const SHOWN_TO_YOU: u8 = Kind::ShownToYou.number();
    /// `peer` recorded a favor you showed them.
    pub const SHOWN_BY_YOU: u8 = Kind::ShownByYou.number();
    /// A favor between two others went by way of you (`from`, `to`).
    pub const PASSED_ON: u8 = Kind::PassedOn.number();
    /// You recorded that `peer` returned a favor.
    pub const RETURN_RECORDED: u8 = Kind::ReturnRecorded.number();
    /// `peer` recorded that you returned a favor.
    pub const RETURNED: u8 = Kind::Returned.number();
    /// Your inviter's favor: the fuel and the welcome gift your account began with.
    pub const INVITE_SHOWN_TO_YOU: u8 = Kind::InviteShownToYou.number();
    /// The favor you showed an account you invited.
    pub const INVITE_SHOWN_BY_YOU: u8 = Kind::InviteShownByYou.number();
}

/// Something that was recorded for you.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Entry {
    /// Its number among your own entries: 1, 2, 3 in the order they
    /// were recorded for you, with no gap. (The other person's entry of
    /// the same favor has their own number, which need not be this one.)
    pub id: u64,
    /// One of [`kind`], a number: 1 you recorded a favor `peer` showed
    /// you, 2 `peer` recorded a favor you showed them, 3 a favor between
    /// two others went by way of you, 4 you recorded that `peer` returned
    /// a favor, 5 `peer` recorded that you returned one, 6 your inviter's
    /// favor, 7 the favor you showed an account you invited. There is no
    /// other: the plugin refuses an answer that has any other number.
    pub kind: u8,
    /// The unit's code.
    pub unit: u16,
    /// The one other person it is about; empty for a favor passed on.
    pub peer: String,
    /// The favor's size: what was shown, passed on or returned. In the
    /// unit's smallest steps, as every amount of the record is. The same
    /// for both whom a favor is about.
    pub amount: u64,
    /// Who it reached you from, and who it went on to from you; empty
    /// where there is none. Both are set for a favor passed on.
    pub from: String,
    pub to: String,
    /// What reached you, and what went on from you. For a favor shown
    /// to you ([`kind::SHOWN_TO_YOU`], which you recorded;
    /// [`kind::INVITE_SHOWN_TO_YOU`], your inviter's): the favor's size,
    /// and what was put on your side for it, which is the favor and what
    /// those it went by way of kept (`sent - received`; the same where
    /// nobody kept anything).
    pub received: u64,
    pub sent: u64,
    /// What you kept of a favor you passed on; 0 otherwise.
    pub earned: u64,
    /// The note; a favor passed on has none, and neither has an invite's.
    pub memo: String,
    /// When: seconds since 1970.
    pub time: u32,
}

/// A request you made: whoever holds its secret may record a favor you
/// showed them against it, once, until it runs out. It is listed while it
/// can be used, and after it ran out until you withdraw it
/// (`revoke_request`). One that was used or withdrawn is on no list any
/// more: the chain deletes it. What is left of a used one is the favor's
/// entry in `history`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Request {
    /// Its name: the SHA-256 of its secret, as its 32 bytes. (A view
    /// that shows one to a person writes it as hex digits; no call takes
    /// or gives it as text.)
    pub hash: [u8; 32],
    /// The unit's code.
    pub unit: u16,
    /// In the unit's smallest steps; 0: any amount.
    pub amount: u64,
    /// When it runs out: seconds since 1970, by the chain's time
    /// (`Settings::server_time`). Past it the request opens nothing.
    pub expires_at: u32,
    /// The one account it is for; empty: whoever holds the secret.
    pub from: String,
    /// Its secret (32 bytes), if THIS DEVICE made it and it can still be
    /// used; none otherwise. What the other person is given (`quote`'s
    /// `request_secret`).
    pub secret: Option<[u8; 32]>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Settings {
    /// A favor you showed somebody is recorded only against a request of yours.
    pub request_only: bool,
    /// The network has provisioned what a quote is sealed with. While it
    /// has not, no favor can be recorded (`quote` fails); ties, returns
    /// and requests work.
    pub routing_ready: bool,
    /// The chain's time: seconds since 1970.
    pub server_time: u32,
}

/// A way for a favor to be recorded, found and sealed by the service:
/// what `record_favor` takes, as it was given. Good for about a minute.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Quote {
    /// Who showed you the favor.
    pub payee: String,
    /// The unit's code.
    pub unit: u16,
    /// In the unit's smallest steps, as `fee` and `total` are.
    pub amount: u64,
    /// What those who pass it on keep; 0 where it goes directly.
    pub fee: u64,
    /// `amount` and `fee`: what is put on your side of your first tie.
    pub total: u64,
    /// Until when it can be used: seconds since 1970.
    pub expires_at: u32,
    /// What makes this record one record: 16 bytes the plugin made from
    /// its host's randomness when the quote was asked for. Sending the
    /// quote twice records once.
    pub reference: [u8; 16],
    /// Opaque: the sealed way, as its bytes (491 of them). A view only
    /// hands it back.
    #[psio(max = 491)]
    pub encoded_route: Vec<u8>,
}

/// What a command answered.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Done {
    /// A sentence to show.
    pub text: String,
    /// The block it was applied in; 0 where the host did not say.
    pub block: u32,
    /// The transaction's id.
    pub transaction: String,
    /// The reference it was recorded under (`record_favor`,
    /// `record_return`); none for the others.
    pub reference: Option<[u8; 16]>,
}

/// A request that was just made.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Made {
    pub done: Done,
    /// The request's name: the SHA-256 of `secret`.
    pub hash: [u8; 32],
    /// What to give the other person: 32 bytes of the host's randomness.
    /// This device keeps it while the request can be used
    /// (`Request::secret`); the chain never has it.
    pub secret: [u8; 32],
    pub expires_at: u32,
}

/// A person as a view shows one: what Profiles says of the account.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Person {
    pub account: String,
    /// Empty: the account has given none.
    pub display_name: String,
    /// The picture: a path of the profiles app's site (`/avatar/<account>`),
    /// which a page asks for through its own host (`/proxy/profiles/...`).
    /// Empty: no picture; the view draws the account's identicon.
    pub avatar: String,
}

/// The most accounts one `profiles` call names (Profiles' own limit).
pub const MAX_PROFILES: usize = 50;

interface! {
    pub trait Api = "favor" {
        fn login(user: String, service: String, chain: String);
        /// Whether the gift invite `id` made THE SIGNED-IN ACCOUNT, as the
        /// invite app's plugin says it (`made_me`: asked of the invite
        /// service with the account's own session, which is answered about
        /// itself). For this app's welcome page, before it names an
        /// inviter; this app's own view only. The account is never an
        /// argument. False for nobody signed in.
        fn made_by_invite(id: u32) -> bool;

        // ---- the units ----
        /// The built-in units, by code: the ISO 4217 currencies in
        /// circulation, gold and silver, `BTC`, `ETH`, `PSI` and the hour.
        /// The same for everybody, and the plugin's own (nothing is asked
        /// of the node): what a view offers a person to choose from, and
        /// what it writes an amount with ([`shown`], the unit's letters).
        fn units() -> Vec<Unit>;

        // ---- what is now ----
        /// The people you have a tie with, by unit (its code) and then by
        /// account: the ties whose side you set yourself (or made by an
        /// invite you gave or took).
        fn people(page: Page) -> Connection<Tie>;
        /// Good will extended to you, in a unit you have not answered in,
        /// by somebody you have a tie of your own with in another unit.
        /// Nothing of it is in effect until you accept it (`extend`); it
        /// leaves this list when you do, or when you put it aside. In the
        /// order of `people`.
        fn offers(page: Page) -> Connection<Tie>;
        /// Good will extended to you by anybody else: somebody you have
        /// no tie of your own with. Anybody may extend it, so it is kept
        /// off the other lists and read only when a view asks for it.
        fn offers_from_others(page: Page) -> Connection<Tie>;
        /// What was extended to you and you put aside (`set_aside`).
        fn put_aside(page: Page) -> Connection<Tie>;
        /// Your tie with `peer` in `unit` (its code), whichever of the four
        /// lists it is in; none if there is none.
        fn tie(peer: String, unit: u16) -> Option<Tie>;
        fn settings() -> Settings;
        /// What Profiles says of these accounts (a display name, a
        /// picture), one entry for each in the order asked: ONE call for
        /// the people a view shows, at most [`MAX_PROFILES`]. It is asked
        /// of Profiles' own plugin, which decides whether Favor may read
        /// and asks the person the first time: until they have decided
        /// this call does not answer, so a view draws its people first
        /// (account names, identicons) and fills this in when it comes.
        /// Where Profiles says no the call fails with Profiles' words, and
        /// the view keeps the plain names.
        fn profiles(accounts: Vec<String>) -> Vec<Person>;

        // ---- what was ----
        /// What was recorded for you, THE NEWEST FIRST: `first` are the
        /// newest, `after` a cursor goes on to older ones.
        fn history(page: Page) -> Connection<Entry>;
        /// Your requests that are still there (usable, or run out and
        /// not withdrawn), by hash. One this device made has its `secret`
        /// while it has not run out BY THE CHAIN'S TIME; the device's
        /// clock has no part in it.
        fn requests(page: Page) -> Connection<Request>;

        // ---- recording a favor somebody showed you ----
        /// Finds a way to record that `payee` showed you a favor of
        /// `amount` (more than 0, in the smallest steps of `unit`):
        /// directly where your tie has room, otherwise by way of
        /// people who pass favors on (who may keep a part: `fee`).
        /// `request_secret`: the secret (32 bytes) of a request of the
        /// payee's, or none. The quote's reference is the plugin's: 16
        /// bytes of the host's randomness, made here and given with the
        /// quote. A view gives none and makes none.
        fn quote(payee: String, unit: u16, amount: u64, request_secret: Option<[u8; 32]>) -> Quote;
        /// Records the favor of a quote, as quoted: one transaction.
        /// `memo`: a note for the two of you, at most 256 bytes.
        fn record_favor(quote: Quote, memo: String) -> Done;

        // ---- the other commands: one transaction each ----
        /// Sets YOUR WHOLE SIDE of your tie with `peer` in `unit`, and
        /// nothing of theirs: the good will you extend them (`amount`: 0
        /// ends it; what stands on record stays), how much of the good
        /// will they extend you accept (`accept`: an amount,
        /// [`ACCEPT_ALL`] for whatever they extend, 0 for none), what you
        /// keep of a favor you pass on to them (`fee_ppm`, millionths, at
        /// most 1000000) and whether favors between others may go by way
        /// of you toward them.
        ///
        /// `accept` is always said: there is no acceptance that is
        /// assumed, and none for all your ties at once. What you extend
        /// is an offer until they accept it, and what they extend counts
        /// as far as you accept it: of each, the smaller is in effect.
        /// A tie you make leaves their side not yet set (extending
        /// nothing, accepting nothing, passing nothing on) until they set
        /// it; a tie you answer with this becomes one of your people.
        /// Where, after this, neither of you extends anything and nothing
        /// stands, there is no tie any more.
        fn extend(peer: String, unit: u16, amount: u64, accept: u64, fee_ppm: u32, forwarding: bool) -> Done;
        /// Puts what `peer` extends you in `unit` aside: it leaves your
        /// people and your offers and is listed by `put_aside` alone,
        /// and nothing of it is in effect. Only where you extend nothing
        /// on the tie and nothing stands on it. `peer` is told nothing by
        /// it: what they read of the tie is what they read of good will
        /// nobody answered. It STAYS aside until you take it up again
        /// with `extend`: also where `peer` ends what it extends and
        /// extends it again, in this unit. (What `peer` extends in another
        /// unit is another tie.)
        fn set_aside(peer: String, unit: u16) -> Done;
        /// A reference for ONE thing a person means to record: 16 bytes of
        /// the host's randomness (never a counter, never the clock). A
        /// view asks for one when the person begins, and hands it back
        /// with every try of that one thing (`record_return`), so that
        /// trying again records once.
        fn reference() -> [u8; 16];
        /// Records that `peer` returned `amount` of the favors you have
        /// shown them (at most `Tie::shown_by_you`). `reference`: one this
        /// plugin gave (`reference`). A second record under the same
        /// reference is refused by the service ("This was recorded
        /// already"): nothing is recorded twice.
        fn record_return(peer: String, unit: u16, amount: u64, reference: [u8; 16]) -> Done;
        fn set_receiving(request_only: bool) -> Done;
        /// Makes a request for `amount` of `unit` (0: any amount),
        /// good for `valid_seconds` (at most 30 days), for the account
        /// `from` or, where that is empty, for whoever holds the secret.
        ///
        /// The secret is kept on the device before the transaction is
        /// sent. After a failure whose kind says that nothing was applied
        /// (`chain`, `declined`, `not-signed-in`, `key-replaced`,
        /// `out-of-fuel`) there is no request and no secret. After any
        /// other (`unknown-outcome`: no reply came; `instance-ended`;
        /// `host`; `plugin`) the request may have been made all the same:
        /// the secret is still kept, and `requests` gives the request
        /// with it if it is there.
        fn create_request(unit: u16, amount: u64, valid_seconds: u32, from: String) -> Made;
        /// Withdraws your request of this name (`Request::hash`), one that
        /// can still be used or one that ran out: the chain deletes it. One
        /// that is not there any more is refused.
        fn revoke_request(hash: [u8; 32]) -> Done;
    }
}

pub mod events {
    use super::*;
    interface! {
        pub trait Api = "favor.events" {
            /// Something of the signed-in account's changed by a command
            /// made here: read again what is shown.
            fn changed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_largest_amount_is_exact_in_a_page_and_shown_without_loss() {
        // A page's number holds every whole number up to 2^53 - 1.
        assert!(MAX_AMOUNT < (1 << 53));
        for places in 0..=MAX_PLACES {
            for amount in [MAX_AMOUNT, MAX_AMOUNT - 1, 2 * MAX_AMOUNT, u64::MAX] {
                // What is written reads back as the amount: no digit is
                // lost (only trailing zeros past the second place are
                // left off).
                let text = shown(amount, places);
                assert_eq!(
                    favor_core::typed(&text, places),
                    Some(amount),
                    "{text} with {places} places"
                );
            }
        }
        assert_eq!(shown(MAX_AMOUNT, 2), "90000000000000.00");
        assert_eq!(shown(MAX_AMOUNT, 8), "90000000.00");
        assert_eq!(shown(MAX_AMOUNT - 1, 8), "89999999.99999999");
        assert_eq!(shown(u64::MAX, 9), "18446744073.709551615");
    }

    #[test]
    fn a_page_is_given_a_unit_as_a_number_and_an_amount_as_a_whole_number() {
        let tie = Tie {
            peer: "bob".into(),
            unit: 840,
            shown_to_you: 150,
            can_flow_to_you: MAX_AMOUNT,
            ..Default::default()
        };
        let text = psio::to_ijson(&tie);
        assert!(text.contains(r#""unit":840"#), "{text}");
        assert!(text.contains(r#""shown_to_you":150"#), "{text}");
        assert!(
            text.contains(r#""can_flow_to_you":9000000000000000"#),
            "{text}"
        );
        assert_eq!(psio::from_ijson::<Tie>(&text).unwrap(), tie);
        // What can flow across a tie may be more than a page's number
        // holds exactly: then it is its digits, and still exact.
        let wide = Tie {
            can_flow_to_them: 2 * MAX_AMOUNT,
            ..tie
        };
        let text = psio::to_ijson(&wide);
        assert!(
            text.contains(r#""can_flow_to_them":"18000000000000000""#),
            "{text}"
        );
        assert_eq!(psio::from_ijson::<Tie>(&text).unwrap(), wide);
        // A sealed way is bytes on the wire, never text.
        let quote = Quote {
            reference: [9; 16],
            encoded_route: vec![7; 491],
            ..Default::default()
        };
        let packed = psio::to_pssz(&quote);
        assert_eq!(psio::from_pssz::<Quote>(&packed).unwrap(), quote);
        assert!(packed.windows(491).any(|bytes| bytes == [7; 491]));
        // And so is its reference: 16 bytes, as they are.
        assert!(packed.windows(16).any(|bytes| bytes == [9; 16]));
    }
}

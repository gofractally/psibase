//! The key roots directory, for an app's client plugin.
//!
//! WHAT AN APP DOES WITH IT (`packages/user/Vault/README.md`, "Key roots"):
//!
//! ```text
//! let entry  = roots_of([peer]).await?[0];            // the directory: ANY signed-in account may read it
//! let keys   = entry.keys(app, chain)?;               // Err(NoKeys::NoRoots): the peer has published none
//! let sealed = keys.seal(context, &plaintext, &ephemeral)?;   // to the peer's key IN THIS APP; by anybody
//! keys.verify(context, &digest, &signature)           // the peer's signature in this app
//! // and for the signed-in account's own side, the host (the vault does it; no key is ever handed out):
//! let (eph, boxed) = keys::split_sealed(&sealed)?;    // Err: not a box (leave it out of the batch)
//! host::app_decap(expected, [DecapItem { eph, context }…]) -> [secret…]   then open_box(&secret, context, boxed)
//! host::app_sign(expected, [SignItem { digest, context }…]) -> [signature…]
//! // `expected`: the account's own key in this app from its own entry (`keys.enc` / `keys.sig`), so that a
//! // device whose passkey is not the roots' answers `other-passkey` instead of secrets that open nothing.
//! ```
//!
//! `context` is the app's label for what is sealed or signed: its message
//! type's name and its schema's version (at most 256 bytes). It is bound
//! into the secret, the box and the signature, so what was made as one
//! kind of message never opens or verifies as another.
//!
//! AN ACCOUNT WITH NO ROOTS CANNOT BE SEALED TO, AND NOTHING STANDS IN FOR
//! A ROOT. [`Entry::keys`] answers [`NoKeys::NoRoots`] (a type, not an
//! error text and not an empty key); there is no other way here to get a
//! key of an account, and none is to be made: not its signing key, not a
//! key an app keeps. The one thing an app may send such an account is a
//! CLEAR request, signed by the sender, with no content ("X wants to reach
//! you in app Y"), which prompts it to publish; that request is the app's.

use psibase_client_plugin::interface;
use psibase_names::AccountNumber;
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

pub use psibase_app_keys as keys;

pub mod live;

pub const SERVICE: &str = "key-roots";

/// The directory's own account: the number of [`SERVICE`].
pub const SERVICE_NUMBER: AccountNumber = AccountNumber::constant(SERVICE);

/// NO APP: what a row on the device, or a noted key, holds in the place
/// of an app where it is about THE ACCOUNT'S OWN published key. The
/// number 0 is no account's and no app's, and no call's text becomes it:
/// - 0 is what a text that is no account's reads to, and the one text
///   that is the number 0 itself (`#aaaaaaaaaaaaa`) reads to it as well,
///   so [`account_of`] refuses 0 whatever text it came from;
/// - [`number_of`] takes a name and no other text, and no name's number
///   is 0: the code of a name always has a bit set (the coder's last
///   step writes one), and a number that is a name's hash has its top
///   bit.
pub const NO_APP: AccountNumber = AccountNumber::new(0);

/// The most accounts one `roots_of` asks about.
pub const MAX_ACCOUNTS: usize = 64;

/// What the directory says of an account ([`Entry::state`]).
pub mod state {
    /// The account has published roots: they are in the entry.
    pub const ROOTS: u8 = 1;
    /// The account exists and has published none. Nothing can be sealed
    /// to it.
    pub const NO_ROOTS: u8 = 2;
    /// The network has no account of that name.
    pub const NO_ACCOUNT: u8 = 3;
}

/// What the directory says of an account name.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Entry {
    pub account: String,
    /// One of [`state`].
    pub state: u8,
    /// 0 unless `state` is [`state::ROOTS`]. A peer PINS (account,
    /// version, both roots): a higher version is taken and said to the
    /// user ("safety info changed"); a lower one is refused.
    pub version: u32,
    pub suite: u8,
    /// 65 bytes (a compressed point of secp256k1, then a chain code), or
    /// empty.
    pub enc_root: Vec<u8>,
    pub sig_root: Vec<u8>,
}

/// Why there are no keys of an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoKeys {
    /// The account exists and has published no roots. NOTHING CAN BE
    /// SEALED TO IT. Nothing else is used in a root's place.
    NoRoots,
    /// There is no such account.
    NoAccount,
    /// The entry's roots are of a suite this code does not know, or are
    /// not roots (the directory checks them; a reader checks again).
    BadRoots,
    /// What was asked to be made from them could not be (a context over
    /// 256 bytes, a one-time key that is not one, a name that is not an
    /// account's).
    Invalid,
}

impl core::fmt::Display for NoKeys {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            NoKeys::NoRoots => "the account has published no key roots",
            NoKeys::NoAccount => "there is no such account",
            NoKeys::BadRoots => "the account's key roots cannot be read",
            NoKeys::Invalid => "not what a key is made from",
        })
    }
}
impl std::error::Error for NoKeys {}

/// An account's two public keys in ONE app, made from its roots, with
/// what they are bound to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppKeys {
    pub scope: keys::Scope,
    /// The version of the roots these were made from.
    pub version: u32,
    /// What is sealed to: 33 bytes.
    pub enc: [u8; 33],
    /// What the account's signatures in the app verify under: 33 bytes.
    pub sig: [u8; 33],
}

/// The account number of a name (as `psibase::AccountNumber`, and as
/// the vault's `accountNumber`); `None` for what is not a name of an
/// account or an app: only `a-z`, `0-9` and `-`, and no sub-account.
pub fn number_of(name: &str) -> Option<u64> {
    psibase_names::is_account_name(name).then(|| psibase_names::account_number_from_str(name))
}

/// THE NUMBER OF AN ACCOUNT FROM EITHER OF ITS TEXTS: its name, or the
/// text of its number (for a hashed account `#` and 13 characters, which
/// is not a name). `None` for what is neither, and for a numbered account
/// (`name+3`). Two texts are of one account where this is equal: a hashed
/// account's name and the text of its number are different texts.
///
/// (A number has ONE text: the text of a number that has a name is refused
/// where it is read, so no account is named here by a third text.)
pub fn account_of(text: &str) -> Option<u64> {
    let number = psibase_names::account_number_from_str(text);
    (number != 0 && number & 0xff == 0).then_some(number)
}

/// The text of an account's number: the name where the number gives it
/// back, `#` and 13 characters where it does not. THE ONE TEXT OF AN
/// ACCOUNT that is the same whichever text it was named by. (A row on the
/// device is kept by the number itself, not by this text.)
pub fn account_text(number: u64) -> String {
    psibase_names::account_number_to_string(number)
}

/// AN ACCOUNT, OR AN APP (an app is an account), AS A CALL NAMED IT: its
/// NUMBER, read from the text ONCE, where the text arrived, and the text.
/// Every row on the device is kept by the number; an answer says the text.
/// What has the number at hand reads no text again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Named<'a> {
    pub number: AccountNumber,
    pub text: &'a str,
}

impl<'a> Named<'a> {
    /// An account under either of its texts ([`account_of`]). `None`: the
    /// text is no account's, or is a numbered account's.
    pub fn account(text: &'a str) -> Option<Named<'a>> {
        account_of(text).map(|number| Named {
            number: AccountNumber::new(number),
            text,
        })
    }

    /// An app under its NAME ([`number_of`]), the one text an app is
    /// named by here. `None`: the text is not a name.
    pub fn app(name: &'a str) -> Option<Named<'a>> {
        number_of(name).map(|number| Named {
            number: AccountNumber::new(number),
            text: name,
        })
    }

    /// Whether the text is the account's NAME; false: it is the text of
    /// its number (`#` and 13 characters; no name begins with `#`).
    pub fn is_name(&self) -> bool {
        !self.text.starts_with('#')
    }
}

impl Entry {
    /// THE ACCOUNT'S KEYS IN `app` on the network `chain` (its id, 32
    /// bytes). `Err(NoKeys::NoRoots)` for an account that has published
    /// none: there is then NO key, and no other is offered.
    pub fn keys(&self, app: &str, chain: &[u8; 32]) -> Result<AppKeys, NoKeys> {
        match self.state {
            state::ROOTS => {}
            state::NO_ROOTS => return Err(NoKeys::NoRoots),
            state::NO_ACCOUNT => return Err(NoKeys::NoAccount),
            _ => return Err(NoKeys::BadRoots),
        }
        if self.suite != keys::SUITE {
            return Err(NoKeys::BadRoots);
        }
        let enc = keys::Xpub::decode(&self.enc_root).map_err(|_| NoKeys::BadRoots)?;
        let sig = keys::Xpub::decode(&self.sig_root).map_err(|_| NoKeys::BadRoots)?;
        let (Some(account), Some(app)) = (account_of(&self.account), number_of(app)) else {
            return Err(NoKeys::Invalid);
        };
        Ok(AppKeys {
            scope: keys::Scope {
                chain_id: *chain,
                account,
                app,
            },
            version: self.version,
            enc: keys::app_public(&enc, app).map_err(|_| NoKeys::BadRoots)?,
            sig: keys::app_public(&sig, app).map_err(|_| NoKeys::BadRoots)?,
        })
    }
}

impl AppKeys {
    /// `eph || box`: `plaintext` sealed to the account's key in the app,
    /// as a message of the kind `context` names. `ephemeral`: 32 fresh
    /// random bytes, used for this one box.
    pub fn seal(
        &self,
        context: &[u8],
        plaintext: &[u8],
        ephemeral: &[u8; 32],
    ) -> Result<Vec<u8>, NoKeys> {
        keys::seal_to(&self.enc, &self.scope, context, plaintext, ephemeral)
            .map_err(|_| NoKeys::Invalid)
    }

    /// Whether `signature` is the account's, in the app, over `digest`,
    /// as a message of the kind `context` names.
    pub fn verify(&self, context: &[u8], digest: &[u8; 32], signature: &[u8]) -> bool {
        keys::verify_for(&self.sig, &self.scope, context, digest, signature)
    }
}

/// What [`KeyOf::state`] says.
pub mod key_state {
    /// There is a key to seal to: [`KeyOf::key`](super::KeyOf).
    pub const KEY: u8 = 1;
    /// The account exists and has published no key: it cannot be
    /// written to privately yet. Nothing stands in for a key.
    pub const NO_KEYS: u8 = 2;
    /// The network has no account of that name.
    pub const NO_ACCOUNT: u8 = 3;
    /// THE ACCOUNT'S PUBLISHED KEY IS NOT THE ONE THIS DEVICE LAST USED
    /// FOR IT. There is NO key in the answer: nothing is sealed to the
    /// new key or the old one until the person has been shown the change
    /// and chosen ([`Api::review_key`](super::api)). This is what a new
    /// passkey looks like, and what somebody else holding the account
    /// looks like.
    pub const CHANGED: u8 = 4;
}

/// Which key [`KeyOf::key`] is.
pub mod key_kind {
    /// The app's child of the account's first-contact key: opened with
    /// `host::AppKey::first_contact()`.
    pub const FIRST_CONTACT: u8 = 0;
    /// The app's published plain key: `host::AppKey::plain("enc")`.
    pub const PLAIN: u8 = 1;
    /// The app's published extended key (65 bytes): a box is sealed to
    /// one of its children ([`KeyOf::seal_child`](super::KeyOf)), opened
    /// with `host::AppKey::child("enc", selector)`.
    pub const EXTENDED: u8 = 2;
}

/// What [`KeyOf::changed`] says of a changed key.
pub mod changed {
    /// The account's published key.
    pub const ACCOUNT: u8 = 1;
    /// The app's published row.
    pub const APP_ROW: u8 = 2;
    /// THE ACCOUNT'S OWN ANSWER about its key in the app ([`Api::key_reply`](super::api))
    /// is another key than the one this device uses for it there.
    pub const ANSWER: u8 = 3;
}

/// What to seal to for an account in an app ([`Api::key_of`](api)).
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct KeyOf {
    pub account: String,
    pub app: String,
    /// One of [`key_state`].
    pub state: u8,
    /// When `state` is [`key_state::KEY`], by `kind`: THE APP'S PUBLISHED
    /// ROW where the account has one (33 bytes, a plain key; or 65, an
    /// extended key whose children are sealed to), else the account's
    /// first-contact key's child for the app (33 bytes). Otherwise empty.
    pub key: Vec<u8>,
    /// One of [`key_kind`]: which key `key` is, and so how the account's
    /// vault opens what is sealed to it.
    pub kind: u8,
    /// [`key_state::CHANGED`] only, one of [`changed`]: 1, the account's
    /// published key changed; 2, its row in the app did; 3, its own
    /// answer about the app is another key than the one in use.
    pub changed: u8,
    /// The account's published first-contact extended key (65 bytes) the
    /// chain holds now; empty where it holds none.
    pub first_contact: Vec<u8>,
    /// The block this device first read that published key at (0: the
    /// node did not say). ANSWERED TO THE DIRECTORY'S OWN VIEW ONLY: an
    /// app's plugin or view is answered 0. (The account's key is
    /// remembered once for every app, so the block would tell an app
    /// that the person dealt with the account in another app, and since
    /// when.)
    pub block: u32,
    /// [`key_state::CHANGED`] only: the key this device used before (the
    /// account's, 65 bytes; or the app's row's). ANSWERED TO THE
    /// DIRECTORY'S OWN VIEW ONLY: an app's plugin or view is answered
    /// none (empty). It is told `changed` and which key changed, which
    /// is what stops it sealing; the person sees both fingerprints in
    /// their account's panel.
    pub was: Vec<u8>,
    /// THE KEY IS THE CHAIN'S AND THIS DEVICE DID NOT REMEMBER IT: the
    /// asking app has made the device remember as many keys as one app
    /// may ([`MAX_REMEMBERED_BY_APP`]). So if this account's key changes
    /// later, this device WILL NOT NOTICE and will seal to the new one
    /// unshown. An app that is told this should say so to the person;
    /// their account's panel says it of the app.
    pub unremembered: bool,
    /// AN ASK TO PUT IN THE MESSAGE BEING SEALED (49 bytes; the app does
    /// not read it): there while the key is the first-contact child and
    /// this device's vault could make one. The account's reply carries
    /// its answer, which the app hands to [`Api::key_reply`](api); from
    /// then on the answer is the app's privately derived key.
    pub ask: Option<Vec<u8>>,
}

/// What [`Api::changed_keys`](api) answers.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct ChangedKeys {
    /// At most [`MAX_REVIEWED`] of them.
    pub keys: Vec<Changed>,
    /// THERE ARE MORE THAN THESE: the rest come once some of these have
    /// been adopted.
    pub more: bool,
    /// The apps (at most [`MAX_FULL_SAID`]) that have made this device
    /// remember as many keys as one app may: a changed key among the
    /// accounts they asked about since would not be shown.
    pub full: Vec<String>,
}

/// The most apps `changed_keys` names as full.
pub const MAX_FULL_SAID: usize = 16;

/// A key that changed ([`Api::changed_keys`](api)): whose, in which app
/// (empty: the account's own published key), and the two fingerprints.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Changed {
    pub account: String,
    pub app: String,
    pub was: String,
    pub now: String,
    /// It is the account's OWN ANSWER that differs from the key in use
    /// ([`changed::ANSWER`]), not what the chain holds: the one kind the
    /// person can also DISMISS ([`Api::dismiss_key`](api)).
    pub answer: bool,
}

/// The most changed keys one `changed_keys` answers.
pub const MAX_REVIEWED: usize = 128;

// THE PLUGIN'S TABLES ON THE DEVICE ARE KEYED BY NUMBERS. Wherever a key
// names an account it is the account's NUMBER, the 8 bytes every part of
// the system names an account by, and never a text of it: a hashed account
// has two texts, and what is remembered of it is one row. An app is an
// account, and is its number too; a key about the account's own published
// key holds [`NO_APP`] in the app's place.
//
// THE TABLES' NAMES END IN `ByNumber`. Each was kept under another name
// (`AccountKey`, `AppKey`, `ChangedKey`, `AskedBy`, `Answer`,
// `DifferingAnswer`, `DismissedAnswer`, `Ask`) with a TEXT in its key. No
// table here has one of those names, so no row of that form is read,
// turned or removed by this code: under these names a device starts with
// nothing.

/// A REMEMBERED KEY THAT `key_of` FOUND CHANGED: whose, and in which app
/// ([`NO_APP`]: the account's own published key). Written when `key_of`
/// answers `changed`, so that the account's panel lists what changed
/// from THIS table and never has to look through everything remembered.
/// Erased when the key is adopted, or when the chain is found to hold
/// the remembered key again.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct ChangedSeen {
    pub account: AccountNumber,
    pub app: AccountNumber,
}
psibase_client_plugin::table!(ChangedSeen as "ChangedKeyByNumber", persistent, (AccountNumber, AccountNumber), |row| (row.account, row.app));

/// HOW MANY KEYS ONE APP'S PLUGIN HAS MADE THIS DEVICE REMEMBER. `key_of`
/// answers every app's plugin about its own app, for any account, and
/// remembers what it first reads; this bounds what one app can make it
/// keep.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct AskedBy {
    pub app: AccountNumber,
    pub remembered: u32,
    /// The app asked about a key that could then not be remembered: said
    /// in the account's panel ([`ChangedKeys::full`]).
    pub full: bool,
}
psibase_client_plugin::table!(AskedBy as "AskedByNumber", persistent, AccountNumber, |row| row.app);

/// The most keys one app's plugin can make a device remember. PAST IT
/// `key_of` STILL ANSWERS, from the chain, and remembers nothing new for
/// that app's asks: an account first asked about after that is sealed to
/// as the chain says each time, and a later change of ITS key is not
/// noticed on this device. (Refusing instead would stop the app writing
/// to anybody new; forgetting the oldest instead would let an app flush
/// what the person relies on.) What was remembered stays and is checked.
pub const MAX_REMEMBERED_BY_APP: u32 = 1024;

/// Whether an app that has made the device remember `remembered` keys
/// may make it remember `more`.
pub fn may_remember(remembered: u32, more: u32) -> bool {
    remembered.saturating_add(more) <= MAX_REMEMBERED_BY_APP
}

/// THE ANSWER AS IT IS GIVEN where the device was to remember `more` keys
/// for it and the asking app has made it remember `remembered` already:
/// past the bound the key is the chain's all the same, AND THE ANSWER SAYS
/// THAT IT WAS NOT REMEMBERED ([`KeyOf::unremembered`]).
pub fn capped(answer: KeyOf, remembered: u32, more: u32) -> KeyOf {
    KeyOf {
        unremembered: more > 0 && !may_remember(remembered, more),
        ..answer
    }
}

/// The app a request came from: the sender's own name, or the app whose
/// view it is (`chat/view` is `chat`).
pub fn asking_app(sender: &str) -> &str {
    sender.split('/').next().unwrap_or(sender)
}

/// AN ACCOUNT'S OWN ANSWER ABOUT ITS KEY IN AN APP, opened by this
/// device's vault under the account's published key `first_contact` and
/// in use: what `key_of` answers where the app has no published row. It
/// counts only under that very published key.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct RememberedAnswer {
    pub account: AccountNumber,
    pub app: AccountNumber,
    /// [`key_kind::PLAIN`] or [`key_kind::EXTENDED`].
    pub kind: u8,
    pub key: Vec<u8>,
    pub first_contact: Vec<u8>,
    /// The answer's own bytes: the same bytes again are not taken to the
    /// vault again.
    pub answer: Vec<u8>,
    pub block: u32,
}
psibase_client_plugin::table!(RememberedAnswer as "AnswerByNumber", persistent, (AccountNumber, AccountNumber), |row| (row.account, row.app));

/// AN ANSWER THAT DIFFERS from the key this device uses for the account
/// in the app: SHOWN in the account's panel, NOT ADOPTED. While it is
/// here `key_of` answers [`key_state::CHANGED`] with no key. It goes when
/// the person adopts it, or when the account's published key is another.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct DifferingAnswer {
    pub account: AccountNumber,
    pub app: AccountNumber,
    pub kind: u8,
    pub key: Vec<u8>,
    pub first_contact: Vec<u8>,
    pub answer: Vec<u8>,
    pub block: u32,
}
psibase_client_plugin::table!(DifferingAnswer as "DifferingAnswerByNumber", persistent, (AccountNumber, AccountNumber), |row| (row.account, row.app));

/// A DIFFERING ANSWER THE PERSON DISMISSED in the account's panel: not
/// adopted, and no longer listed. The same key said again by that
/// account for that app (under the same published key) is dropped
/// without being listed again, and these very bytes are not taken to the
/// vault again. One for an (account, app): the last one dismissed.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct DismissedAnswer {
    pub account: AccountNumber,
    pub app: AccountNumber,
    pub kind: u8,
    pub key: Vec<u8>,
    pub first_contact: Vec<u8>,
    pub answer: Vec<u8>,
}
psibase_client_plugin::table!(DismissedAnswer as "DismissedAnswerByNumber", persistent, (AccountNumber, AccountNumber), |row| (row.account, row.app));

impl DismissedAnswer {
    /// Whether `other` says the key this one dismissed.
    pub fn is(&self, other: &DifferingAnswer) -> bool {
        (self.kind, &self.key, &self.first_contact)
            == (other.kind, &other.key, &other.first_contact)
    }
}

impl From<DifferingAnswer> for DismissedAnswer {
    fn from(d: DifferingAnswer) -> Self {
        DismissedAnswer {
            account: d.account,
            app: d.app,
            kind: d.kind,
            key: d.key,
            first_contact: d.first_contact,
            answer: d.answer,
        }
    }
}

impl From<DifferingAnswer> for RememberedAnswer {
    fn from(d: DifferingAnswer) -> Self {
        RememberedAnswer {
            account: d.account,
            app: d.app,
            kind: d.kind,
            key: d.key,
            first_contact: d.first_contact,
            answer: d.answer,
            block: d.block,
        }
    }
}

/// THE ASK THIS DEVICE MADE for an account in an app, under the
/// account's published key `first_contact`: the same ask rides every
/// message until it is answered (the vault is asked once), and only an
/// answer that names it is opened.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct AskMade {
    pub account: AccountNumber,
    pub app: AccountNumber,
    pub first_contact: Vec<u8>,
    pub ask: Vec<u8>,
}
psibase_client_plugin::table!(AskMade as "AskByNumber", persistent, (AccountNumber, AccountNumber), |row| (row.account, row.app));

/// An ask is `nonce[16] || eph[33]`; an answer is `nonce[16] || box`.
pub const ASK_LEN: usize = 49;
pub const ANSWER_LENS: [usize; 2] = [66, 98];
pub const ASK_NONCE_LEN: usize = 16;

/// Whether `answer` is of an answer's size and names `ask` (its first 16
/// bytes are the ask's): anything else is not taken to a vault.
pub fn answers(ask: &[u8], answer: &[u8]) -> bool {
    ask.len() == ASK_LEN
        && ANSWER_LENS.contains(&answer.len())
        && ask[..ASK_NONCE_LEN] == answer[..ASK_NONCE_LEN]
}

fn key_of_kind(kind: u8, key: &[u8]) -> bool {
    match kind {
        key_kind::PLAIN => keys::is_public_key(key),
        key_kind::EXTENDED => keys::Xpub::decode(key).is_ok(),
        _ => false,
    }
}

/// THE APP'S ROW AS THIS DEVICE HOLDS IT FOR [`decide_app`]: the row it
/// remembered; or, where it remembered none, THE ANSWER IN USE under the
/// account's published key as the chain has it now. So an app's row that
/// is published AFTER an answer was taken, and is another key, is
/// [`key_state::CHANGED`] and shown, never taken in silence.
pub fn held_app(
    read: &AccountRead,
    row: Option<RememberedApp>,
    answer: Option<&RememberedAnswer>,
) -> Option<RememberedApp> {
    row.or_else(|| {
        answer
            .filter(|a| a.first_contact == read.first_contact)
            .map(|a| RememberedApp {
                account: a.account,
                app: a.app,
                kind: a.kind,
                key: a.key.clone(),
                block: a.block,
            })
    })
}

/// THE THIRD BRANCH of `key_of`: `base` is [`decide_app`]'s answer (the
/// row, or the first-contact child). Only where that is a key, and only
/// answers taken UNDER THE ACCOUNT'S PUBLISHED KEY AS IT IS NOW:
/// - an answer that DIFFERS waits to be shown: [`key_state::CHANGED`]
///   ([`changed::ANSWER`]), no key, whatever else there is;
/// - the app has a published row: the row (`base`);
/// - an answer is in use: its key, of its kind, in the child's place;
/// - otherwise the child (`base`).
pub fn decide_answer(
    base: KeyOf,
    read: &AccountRead,
    answer: Option<&RememberedAnswer>,
    differing: Option<&DifferingAnswer>,
) -> KeyOf {
    if base.state != key_state::KEY {
        return base;
    }
    let answer = answer.filter(|a| a.first_contact == read.first_contact);
    if let Some(other) = differing.filter(|d| d.first_contact == read.first_contact) {
        let was = if read.kind != 0 {
            base.key.clone()
        } else {
            answer.map_or_else(|| base.key.clone(), |a| a.key.clone())
        };
        return KeyOf {
            state: key_state::CHANGED,
            key: Vec::new(),
            kind: other.kind,
            changed: changed::ANSWER,
            was,
            ..base
        };
    }
    match answer {
        Some(a) if read.kind == 0 => KeyOf {
            key: a.key.clone(),
            kind: a.kind,
            block: a.block,
            ..base
        },
        _ => base,
    }
}

/// What becomes of an answer the vault opened ([`take_answer`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Taken {
    /// It is the key in use already, or it is not a key: nothing changes.
    Nothing,
    /// The first key of the account's own in the app that this device
    /// has: used from now on, and remembered.
    Remember(RememberedAnswer),
    /// ANOTHER KEY THAN THE ONE IN USE: shown, not adopted.
    Differs(DifferingAnswer),
}

/// WHAT BECOMES OF AN ANSWER the vault opened as (`kind`, `key`) under
/// the account's published key `read.first_contact`. The key in use for
/// the account in the app is, in this order: the app's published row as
/// the chain has it; the answer in use (under this published key); the
/// row this device remembered (an app's row that was removed since).
/// The same key: nothing. Another: [`Taken::Differs`]. None in use:
/// [`Taken::Remember`], as a first row is taken. `account` and `app` are
/// the numbers the row made is kept by.
pub fn take_answer(
    account: AccountNumber,
    app: AccountNumber,
    read: &AccountRead,
    row: Option<&RememberedApp>,
    answer: Option<&RememberedAnswer>,
    kind: u8,
    key: &[u8],
    bytes: &[u8],
) -> Taken {
    if read.state != key_state::KEY || !key_of_kind(kind, key) {
        return Taken::Nothing;
    }
    let answer = answer.filter(|a| a.first_contact == read.first_contact);
    let used: Option<(u8, &[u8])> = if read.kind != 0 {
        Some((read.kind, &read.key))
    } else {
        answer
            .map(|a| (a.kind, &a.key[..]))
            .or(row.map(|r| (r.kind, &r.key[..])))
    };
    let made = RememberedAnswer {
        account,
        app,
        kind,
        key: key.to_vec(),
        first_contact: read.first_contact.clone(),
        answer: bytes.to_vec(),
        block: read.block,
    };
    match used {
        Some(used) if used == (kind, key) => {
            // (The key of a row removed since, said again by the account itself: in use as its answer from now on.)
            if read.kind == 0 && answer.is_none() {
                Taken::Remember(made)
            } else {
                Taken::Nothing
            }
        }
        Some(_) => Taken::Differs(DifferingAnswer {
            account: made.account,
            app: made.app,
            kind,
            key: made.key,
            first_contact: made.first_contact,
            answer: made.answer,
            block: made.block,
        }),
        None => Taken::Remember(made),
    }
}

/// What the directory said of an account's published key, with the block
/// it was read at.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccountRead {
    /// One of [`key_state`]'s `KEY`, `NO_KEYS`, `NO_ACCOUNT`.
    pub state: u8,
    pub suite: u8,
    pub first_contact: Vec<u8>,
    /// The app's own row: its kind ([`key_kind::PLAIN`] or
    /// [`key_kind::EXTENDED`]; 0: the app has no row) and its key.
    pub kind: u8,
    pub key: Vec<u8>,
    pub block: u32,
}

/// What this device remembers of an account's row in an app: the key it
/// has used, and the block it first read it at.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct RememberedApp {
    pub account: AccountNumber,
    pub app: AccountNumber,
    pub kind: u8,
    pub key: Vec<u8>,
    pub block: u32,
}
psibase_client_plugin::table!(RememberedApp as "AppKeyByNumber", persistent, (AccountNumber, AccountNumber), |row| (row.account, row.app));

/// What this device remembers of an account: the published key it has
/// used for it, and the block it first read that key at.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Remembered {
    pub account: AccountNumber,
    pub first_contact: Vec<u8>,
    pub block: u32,
}

// (Declared here, where the row is.)
psibase_client_plugin::table!(Remembered as "AccountKeyByNumber", persistent, AccountNumber, |row| row.account);

/// THE APP'S KEY OF AN ACCOUNT FROM ITS PUBLISHED ROW ALONE: the child of
/// the first-contact extended key (`row`, 65 bytes) that is the app's.
/// By anybody; nobody need be online and the app needs no row.
pub fn first_contact_key(row: &[u8], app: &str) -> Result<[u8; 33], NoKeys> {
    let app = number_of(app).ok_or(NoKeys::Invalid)?;
    first_contact_child(row, AccountNumber::new(app))
}

/// The same, for an app whose NUMBER is at hand: no text of it is read.
pub fn first_contact_child(row: &[u8], app: AccountNumber) -> Result<[u8; 33], NoKeys> {
    let parent = keys::Xpub::decode(row).map_err(|_| NoKeys::BadRoots)?;
    keys::child_public(&parent, app.value).map_err(|_| NoKeys::BadRoots)
}

/// THE ANSWER for (`account`, `app`) from what the chain says now and
/// what this device remembers, and what the device is to remember from
/// now on (`None`: what it remembers stays as it is). The answer says the
/// TEXTS the two were named by; what is remembered is kept by the
/// account's NUMBER.
///
/// A published key this device has not used before, where it remembers
/// none: used, and remembered with its block. The one remembered: used.
/// ANOTHER THAN THE ONE REMEMBERED: [`key_state::CHANGED`], no key, and
/// NOTHING IS REMEMBERED ANEW: only [`adopted`] does that, after the
/// person chose. A row that is gone leaves what is remembered in place,
/// so that a key published after it is compared with the one before.
pub fn decide(
    account: Named<'_>,
    app: Named<'_>,
    read: &AccountRead,
    remembered: Option<&Remembered>,
) -> Result<(KeyOf, Option<Remembered>), NoKeys> {
    let none = |state: u8| KeyOf {
        account: account.text.into(),
        app: app.text.into(),
        state,
        ..KeyOf::default()
    };
    match read.state {
        key_state::KEY => {}
        key_state::NO_KEYS => return Ok((none(key_state::NO_KEYS), None)),
        key_state::NO_ACCOUNT => return Ok((none(key_state::NO_ACCOUNT), None)),
        _ => return Err(NoKeys::BadRoots),
    }
    if read.suite != keys::APP_KEYS_SUITE {
        return Err(NoKeys::BadRoots);
    }
    // (Made before anything is compared: a row that is not a key is an error whatever is remembered.)
    let key = first_contact_child(&read.first_contact, app.number)?;
    let said = |block: u32| KeyOf {
        key: key.to_vec(),
        first_contact: read.first_contact.clone(),
        block,
        ..none(key_state::KEY)
    };
    match remembered {
        None => Ok((
            said(read.block),
            Some(Remembered {
                account: account.number,
                first_contact: read.first_contact.clone(),
                block: read.block,
            }),
        )),
        Some(held) if held.first_contact == read.first_contact => Ok((said(held.block), None)),
        Some(held) => Ok((
            KeyOf {
                first_contact: read.first_contact.clone(),
                block: read.block,
                was: held.first_contact.clone(),
                changed: 1,
                ..none(key_state::CHANGED)
            },
            None,
        )),
    }
}

/// THE APP'S ROW BEFORE THE CHILD: `base` is [`decide`]'s answer (the
/// account's row and the child). Where the account's row gave a key and
/// THE APP HAS A PUBLISHED ROW, the row's key is the answer: one this
/// device has not used before is used and remembered; the one remembered
/// is used; ANOTHER is [`key_state::CHANGED`] with no key, and nothing is
/// remembered anew. An app with no row (never published, or removed):
/// the child, and what is remembered of a row stays for the next one.
/// `account` and `app` are the numbers a row remembered is kept by.
pub fn decide_app(
    account: AccountNumber,
    app: AccountNumber,
    base: KeyOf,
    read: &AccountRead,
    remembered: Option<&RememberedApp>,
) -> Result<(KeyOf, Option<RememberedApp>), NoKeys> {
    if base.state != key_state::KEY || read.kind == 0 {
        return Ok((base, None));
    }
    let good = match read.kind {
        key_kind::PLAIN => keys::is_public_key(&read.key),
        key_kind::EXTENDED => keys::Xpub::decode(&read.key).is_ok(),
        _ => false,
    };
    if !good {
        return Err(NoKeys::BadRoots);
    }
    let said = |block: u32| KeyOf {
        key: read.key.clone(),
        kind: read.kind,
        block,
        ..base.clone()
    };
    match remembered {
        None => Ok((
            said(read.block),
            Some(RememberedApp {
                account,
                app,
                kind: read.kind,
                key: read.key.clone(),
                block: read.block,
            }),
        )),
        Some(held) if held.kind == read.kind && held.key == read.key => {
            Ok((said(held.block), None))
        }
        Some(held) => Ok((
            KeyOf {
                state: key_state::CHANGED,
                key: Vec::new(),
                kind: read.kind,
                changed: 2,
                block: read.block,
                was: held.key.clone(),
                ..base
            },
            None,
        )),
    }
}

/// What the device remembers once THE PERSON has said to use the
/// account's changed key in the app: the row the chain holds now.
pub fn adopted_app(
    account: AccountNumber,
    app: AccountNumber,
    read: &AccountRead,
) -> Option<RememberedApp> {
    let good = match read.kind {
        key_kind::PLAIN => keys::is_public_key(&read.key),
        key_kind::EXTENDED => keys::Xpub::decode(&read.key).is_ok(),
        _ => false,
    };
    good.then(|| RememberedApp {
        account,
        app,
        kind: read.kind,
        key: read.key.clone(),
        block: read.block,
    })
}

/// What the device remembers once THE PERSON has said to use the
/// account's changed key: the key the chain holds now.
pub fn adopted(account: AccountNumber, read: &AccountRead) -> Option<Remembered> {
    (read.state == key_state::KEY
        && read.suite == keys::APP_KEYS_SUITE
        && keys::Xpub::decode(&read.first_contact).is_ok())
    .then(|| Remembered {
        account,
        first_contact: read.first_contact.clone(),
        block: read.block,
    })
}

/// A key's fingerprint as a person compares it: the first 8 bytes of the
/// SHA-256 of its bytes, as four groups of four hex digits.
pub fn fingerprint(key: &[u8]) -> String {
    let digest = keys::sha256(key);
    digest[..8]
        .chunks(2)
        .map(|pair| format!("{:02x}{:02x}", pair[0], pair[1]))
        .collect::<Vec<_>>()
        .join(" ")
}

impl KeyOf {
    /// `eph || box`: `plaintext` sealed to the account's key in the app
    /// on the network `chain`, as a message of the kind `context` names.
    /// `ephemeral`: 32 fresh random bytes, used for this one box. No key
    /// ([`NoKeys::NoRoots`]) in every state but [`key_state::KEY`]: a
    /// changed key is sealed to by nobody until the person chose.
    pub fn seal(
        &self,
        chain: &[u8; 32],
        context: &[u8],
        plaintext: &[u8],
        ephemeral: &[u8; 32],
    ) -> Result<Vec<u8>, NoKeys> {
        match self.state {
            key_state::KEY => {}
            key_state::NO_ACCOUNT => return Err(NoKeys::NoAccount),
            _ => return Err(NoKeys::NoRoots),
        }
        // (An extended key is not sealed to itself: `seal_child`.)
        if self.kind == key_kind::EXTENDED {
            return Err(NoKeys::Invalid);
        }
        let key: [u8; 33] = self.key[..].try_into().map_err(|_| NoKeys::BadRoots)?;
        let (Some(account), Some(app)) = (account_of(&self.account), number_of(&self.app)) else {
            return Err(NoKeys::Invalid);
        };
        keys::seal_to(
            &key,
            &keys::Scope {
                chain_id: *chain,
                account,
                app,
            },
            context,
            plaintext,
            ephemeral,
        )
        .map_err(|_| NoKeys::Invalid)
    }

    /// The same, to THE CHILD `selector` (a number that is not 0: the
    /// app's own, a room's) of the account's published EXTENDED key in
    /// the app. Only where `kind` is [`key_kind::EXTENDED`].
    pub fn seal_child(
        &self,
        selector: u64,
        chain: &[u8; 32],
        context: &[u8],
        plaintext: &[u8],
        ephemeral: &[u8; 32],
    ) -> Result<Vec<u8>, NoKeys> {
        if self.state != key_state::KEY || self.kind != key_kind::EXTENDED {
            return Err(NoKeys::Invalid);
        }
        let parent = keys::Xpub::decode(&self.key).map_err(|_| NoKeys::BadRoots)?;
        let key = keys::child_public(&parent, selector).map_err(|_| NoKeys::Invalid)?;
        let (Some(account), Some(app)) = (account_of(&self.account), number_of(&self.app)) else {
            return Err(NoKeys::Invalid);
        };
        keys::seal_to(
            &key,
            &keys::Scope {
                chain_id: *chain,
                account,
                app,
            },
            context,
            plaintext,
            ephemeral,
        )
        .map_err(|_| NoKeys::Invalid)
    }
}

/// What a box holds, opened with the secret the host's `app_decap` gave
/// for its one-time key. `None`: it is not a box for this key, app,
/// account and context (or the secret is not one).
pub fn open_box(secret: &[u8], context: &[u8], boxed: &[u8]) -> Option<Vec<u8>> {
    let secret: [u8; 32] = secret.try_into().ok()?;
    keys::box_open(&secret, context, boxed).ok()
}

/// A network's id from its hex (`host::chain()`).
pub fn chain_id(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 || !hex.is_ascii() {
        return None;
    }
    let mut out = [0u8; 32];
    for (at, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * at..2 * at + 2], 16).ok()?;
    }
    Some(out)
}

interface! {
    pub trait Api = "key-roots" {
        fn login(user: String, service: String, chain: String);

        /// What the directory says of each of up to [`MAX_ACCOUNTS`]
        /// names, in the order asked. For ANY app's plugin, as the
        /// signed-in account; nobody signed in: an error of the kind
        /// `not-signed-in`. Asks nobody anything. An account handed over
        /// as the text of a number the host has no name for is an entry
        /// that says [`state::NO_ACCOUNT`], and the others are answered
        /// all the same.
        fn roots_of(accounts: Vec<String>) -> Vec<Entry>;

        /// WHAT TO SEAL TO for `account` in `app`: the one way a plugin
        /// learns an account's key. THE APP'S PUBLISHED ROW where the
        /// account has one; otherwise the app's child of the account's
        /// published first-contact key, which needs nobody online and no
        /// row of the app's. The device remembers the published keys it
        /// used (the account's, the app's); one that differs is answered
        /// [`key_state::CHANGED`] with no key. For ANY app's plugin ABOUT
        /// ITS OWN APP (`app` must be the app whose plugin or view calls,
        /// as for [`key_reply`]), and for the directory's own view about
        /// any app. Anybody else is refused, before anything is read or
        /// remembered: what this device holds for an app is told to no
        /// other app's plugin. As the signed-in account; asks nobody
        /// anything.
        ///
        /// `account` IS THE ACCOUNT'S NAME, OR THE TEXT OF ITS NUMBER
        /// ([`account_of`]): one account under either, and what the device
        /// remembers of it is found under either. The directory's service
        /// is asked by the registered name, which for the text of a hashed
        /// number the host says. WHERE THE HOST HAS NO NAME FOR THE NUMBER
        /// THE CALL FAILS, saying that the host could not say what the
        /// account is called: the directory was not asked, and no answer
        /// is made in its place ([`review_key`] and [`adopt_key`] fail the
        /// same way; or, for the account's own key with nothing remembered
        /// of the account, [`adopt_key`] answers false). The answer's
        /// `account` is the text that was asked under.
        fn key_of(account: String, app: String) -> KeyOf;

        /// THE ASK'S TWO VALUES, HANDED OVER BY THE APP THAT CARRIES THEM
        /// (`app` must be the app whose plugin calls). Both are optional
        /// and neither is the app's to read or make.
        ///
        /// `answer`: what came beside a message FROM `account`, where it
        /// had one. Opened by this device's vault under `account`'s
        /// published key; the key it says is used from then on where the
        /// app has no published row ([`key_of`]'s third branch), and
        /// ANOTHER KEY THAN THE ONE IN USE IS SHOWN IN THE ACCOUNT'S
        /// PANEL, NOT ADOPTED. An answer that is not one, was not asked
        /// for, or does not open is dropped in silence.
        ///
        /// `ask`: the ask that came in a message from `account`, handed
        /// over WHEN THE PERSON IS SENDING a message to `account` in the
        /// app. Answered: the bytes to put in THAT message (this
        /// account's vault's answer). `None`: there is nothing to put
        /// (no ask; the user removed their key in the app and holds it;
        /// the vault is locked; asked too often; this is not a call a
        /// page of the app began; or the host has no name for `account`:
        /// the vault is handed an account's name, or is not asked). The
        /// sender then stays on the first-contact child, which always
        /// works.
        fn key_reply(account: String, app: String, ask: Option<Vec<u8>>, answer: Option<Vec<u8>>) -> Option<Vec<u8>>;

        /// THE PERSON IS SHOWN that `account`'s published key changed (its
        /// own, or its key in `app`: the client's own question, with both
        /// fingerprints) and chooses.
        /// True: they said to use the new key, and it is the one
        /// remembered from now on. False: they did not, or nothing had
        /// changed. A client that cannot ask answers its own refusal, and
        /// nothing is adopted: no plugin can adopt a key by itself.
        /// ASKED BY THE APP ITSELF (`app` must be the app whose plugin or
        /// view calls) and by the directory's own view, and by nobody
        /// else: no plugin has the person asked about a key in another
        /// app's name. (The ACCOUNT's own key, which every app seals by,
        /// is asked about by whichever of them finds it changed.)
        fn review_key(account: String, app: String) -> bool;

        /// FOR THE ACCOUNT'S OWN PANEL (the dock, as this directory's
        /// view) AND NOBODY ELSE: the accounts whose published key is no
        /// longer the one this device used, each with both fingerprints.
        /// Listed from the keys `key_of` found changed (a table of its
        /// own, so that however many keys the device remembers, none
        /// that changed is left out); reads the chain once for each, at
        /// most [`MAX_REVIEWED`], and says whether there are more; and
        /// which apps are past what one app makes the device remember.
        /// Sends nothing.
        fn changed_keys() -> ChangedKeys;

        /// THE PERSON'S PRESS in that panel on one of them: the key the
        /// chain holds now is the one remembered, IF it is still the one
        /// whose fingerprint (`now`) they were shown. From the directory's
        /// own view only: no app's plugin can adopt a key.
        fn adopt_key(account: String, app: String, now: String) -> bool;

        /// THE PERSON'S OTHER PRESS there, on an account's own ANSWER
        /// that differs ([`Changed::answer`]): NOT ADOPTED, and no longer
        /// listed. The key in use stays in use (`key_of` answers it
        /// again), and the same differing key from that account for that
        /// app is not listed again. True: the answer whose fingerprint
        /// (`now`) they were shown was dismissed. A key the CHAIN holds
        /// that changed cannot be dismissed. From the directory's own
        /// view only.
        fn dismiss_key(account: String, app: String, now: String) -> bool;

        /// A LIVE QUERY of the directory's own view (the dock, as this
        /// directory's view) AND NOBODY ELSE: `query` is prepared against
        /// the schema this plugin publishes ([`live::SCHEMA`]), and it is
        /// answered again whenever what it selects changes. See
        /// [`live`] for the two fields. Nothing is read because time
        /// passed.
        fn live(query: Vec<u8>) -> psibase_client_plugin::live::Live;

        /// THE PERSON'S PRESS that makes the view ask again: what the
        /// open live queries select is read once, now (the directory's
        /// word on each key that changed, and the account's published
        /// keys), and they are answered again where it differs. With no
        /// live query open nothing is read. From the directory's own
        /// view only.
        fn refresh();
    }
}

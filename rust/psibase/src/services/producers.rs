use crate as psibase;
/// This service manages the active producers.
use crate::{account, AccountNumber};
use psio::pssz::{BoundedList, BoundedString};

pub const ROOT: AccountNumber = account!("root");
/// The joint account of the producers in force: it takes as many of
/// them as a decision does.
pub const PRODUCER_ACCOUNT_STRONG: AccountNumber = account!("producers+3");

/// The most producers a set names, and the most `MaxProducers` allows.
pub const MAX_SET: usize = 128;

/// The most bytes of a node's address: a candidate's, and the one
/// other nodes connect to ([`Card`]).
pub const MAX_ENDPOINT: usize = 256;
/// The most bytes of who runs a node, of its operator's own web site,
/// and of how the operator is reached ([`Card`]).
pub const MAX_OPERATOR: usize = 64;
pub const MAX_SITE: usize = 64;
pub const MAX_CONTACT: usize = 128;

/// A vote: none (a vote taken back).
pub const NONE: u8 = 0;
/// A vote: yes.
pub const YES: u8 = 1;
/// A vote: no.
pub const NO: u8 = 2;

/// One kind of change the producers decide (`propose`). A PSSZ variant:
/// the number of an alternative is part of the interface. Declared here,
/// once: the service and its readers use this declaration
/// (`producers_core::Change` is this type).
///
/// TWO RULES FOR A NEW SEAT, side by side, and meant to differ:
///
/// - An `Admit` is of ONE candidate. It ends as void, with the votes
///   it had, when that candidate changes what it registered (the key
///   it signs blocks with, `regCandidate`; its finality key,
///   `regFinality`) or leaves (`unregCand`): the yes given so far was
///   given to another seat. It voids only itself.
/// - A `Set` is the producers' decision about several things at once:
///   who, in what order, under which form of consensus. No candidate
///   ends it. A new name in it takes the seat with what its account
///   has registered when the last yes is counted, and never with no
///   key beside a key.
///
/// The producers vote for ACCOUNTS, and a seat's keys are its account's
/// own business: it may take another block key the day it is in force
/// (`takeKey`). So the one thing a `Set` could hold a new name to, and
/// does not, is its finality key; and no block is proved final by those
/// keys today. If aggregate finality ever gets a road, the form to take
/// up then is that a `Set` remembers the keys that were voted, and its
/// count is refused while a registration differs from them.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub enum Change {
    /// 0: a registered candidate joins the producers, with the key it
    /// has registered. One that has registered no key joins only while
    /// no producer has a key, in force or in a set that waits.
    Admit(AccountNumber),
    /// 1: a producer leaves.
    Remove(AccountNumber),
    /// 2: the whole set, in this order, and the form of consensus (BFT,
    /// or else CFT). A producer in force keeps the key in force; a
    /// candidate takes the key it has registered, and one that has
    /// registered none is named only while no producer has a key.
    Set {
        bft: bool,
        producers: BoundedList<AccountNumber, MAX_SET>,
    },
    /// 3: the most producers a set may name.
    MaxProducers(u8),
    /// 4: the time between snapshots, in seconds (0: none).
    SnapshotInterval(u32),
    /// 5: every account of a release runs the code and shows the pages
    /// the release names for it. `release`: the id of a release that
    /// was named first (`nameRelease`), the SHA-256 of what it says.
    Upgrade { release: [u8; 32] },
    /// 6: every account of the applied upgrade whose result has this
    /// number goes back to what it ran before, all together. The way
    /// back is kept of the last 8 upgrades that were made (a going back
    /// is one): the ninth made after an upgrade takes that upgrade's
    /// way back, and to go back from it is refused from then on ("no
    /// upgrade of this number is kept").
    GoBack(u32),
    /// 7: the most bytes of a block.
    MaxBlockSize(u32),
    /// 8: how deep one service may call into another.
    MaxCallDepth(u32),
    /// 9: the most services one transaction may call.
    MaxServices(u32),
    /// 10: the most UI events one block may emit.
    MaxUiEvents(u32),
    /// 11: an account is frozen. WHAT IS MADE: the accounts service
    /// takes the account's auth service and gives it the one that
    /// answers no to everybody (`auth-none`), so no transaction sent as
    /// the account passes until it is unfrozen. Nothing else of the
    /// account is touched: code it holds still runs when it is called.
    /// What is asked after the freeze is the account's auth service,
    /// and nothing more: a freeze that leaves it with any other than
    /// `auth-none` is not made ("... was not frozen: somebody still
    /// acts as it"). A `Freeze` that cannot be made is not ended by
    /// that: every yes that would carry it is refused, and the
    /// decision stays open, one of the 32, until its time passes or
    /// its proposer withdraws it.
    ///
    /// AS THINGS ARE, the accounts service still lets an account's auth
    /// service be set while the account is frozen, and the primary
    /// account of a numbered sub-account acts as it. So the primary of
    /// a frozen sub-account can put an auth service back on it, and the
    /// sub-account sends again while this service still has it as
    /// frozen. A second `Freeze` of it is then refused in the words
    /// above; after an `Unfreeze` a new one is made, and can be undone
    /// the same way. What closes it is `accounts.setAuthServ` refused
    /// while the account is frozen: a change of the accounts service,
    /// on a branch of its own that follows this one.
    Freeze(AccountNumber),
    /// 12: a frozen account is unfrozen.
    Unfreeze(AccountNumber),
}

impl Change {
    /// Which kind it is: the alternative's number.
    pub fn kind(&self) -> u8 {
        match self {
            Change::Admit(_) => 0,
            Change::Remove(_) => 1,
            Change::Set { .. } => 2,
            Change::MaxProducers(_) => 3,
            Change::SnapshotInterval(_) => 4,
            Change::Upgrade { .. } => 5,
            Change::GoBack(_) => 6,
            Change::MaxBlockSize(_) => 7,
            Change::MaxCallDepth(_) => 8,
            Change::MaxServices(_) => 9,
            Change::MaxUiEvents(_) => 10,
            Change::Freeze(_) => 11,
            Change::Unfreeze(_) => 12,
        }
    }

    /// What makes two changes the same decision: the kind and its
    /// subject. `Admit`, `Remove`, `Freeze`, `Unfreeze`: the account.
    /// `MaxProducers`, `SnapshotInterval` and the limits: the value.
    /// `GoBack`: the result's number. `Set`: the first 8 bytes of the
    /// SHA-256 of its packing, least significant first. `Upgrade`: the
    /// first 8 bytes of the release's id, least significant first.
    pub fn key(&self) -> (u8, u64) {
        let subject = match self {
            Change::Admit(account)
            | Change::Remove(account)
            | Change::Freeze(account)
            | Change::Unfreeze(account) => account.value,
            Change::Set { .. } => {
                let hash = crate::sha256(&psio::to_pssz(self));
                u64::from_le_bytes(hash[..8].try_into().unwrap())
            }
            Change::MaxProducers(most) => u64::from(*most),
            Change::SnapshotInterval(value)
            | Change::GoBack(value)
            | Change::MaxBlockSize(value)
            | Change::MaxCallDepth(value)
            | Change::MaxServices(value)
            | Change::MaxUiEvents(value) => u64::from(*value),
            Change::Upgrade { release } => u64::from_le_bytes(release[..8].try_into().unwrap()),
        };
        (self.kind(), subject)
    }
}

/// WHAT AN ACCOUNT SAYS OF THE NODE IT OFFERS OR RUNS (`setCard`), for
/// the other operators and for anybody who looks. It is what the
/// account says: nothing here is checked against anything, and nothing
/// of the chain depends on it. A member left empty (zeros, for the
/// country and the software) is not said. Declared here, once, as
/// [`Change`] is.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Card {
    /// The address other nodes connect to.
    pub peer: BoundedString<MAX_ENDPOINT>,
    /// Who runs the node.
    pub operator: BoundedString<MAX_OPERATOR>,
    /// The country it runs in: two capital letters.
    pub country: [u8; 2],
    /// Its operator's own web site.
    pub site: BoundedString<MAX_SITE>,
    /// How its operator is reached.
    pub contact: BoundedString<MAX_CONTACT>,
    /// The node software it runs: the three numbers of its version.
    pub software: [u16; 3],
}

impl Card {
    /// Why this is no card the service takes, if it is none. The one
    /// place its form is held (the lengths are its types').
    pub fn refused(&self) -> Option<&'static str> {
        let capital = |letter: &u8| letter.is_ascii_uppercase();
        if self.country != [0, 0] && !self.country.iter().all(capital) {
            return Some("a country is two capital letters");
        }
        None
    }

    /// Whether nothing is said: the card an account sets to have none.
    pub fn says_nothing(&self) -> bool {
        *self == Card::default()
    }
}

/// The most bytes of the name its publisher gives a release.
pub const MAX_LABEL: usize = 32;
/// The most accounts one release changes.
pub const MAX_RELEASE_ACCOUNTS: usize = 32;
/// The most code files a release sets for one account: the account's
/// own code and that of its numbered sub-accounts.
pub const MAX_CODE_FILES: usize = 4;
/// The most bytes of a code file's name in its folder.
pub const MAX_CODE_NAME: usize = 64;

/// One code file a release sets: the file `name` of the account's folder
/// is the code of the account (`sub` 0) or of its numbered sub-account
/// `sub`, and `hash` is what that account then runs: the hash `setCode`
/// records for the file (`psibase::app_deploy::deployed_code_hash`).
/// `sub` alone says whose code the file is, as the folder's own
/// statement does; the name says where the file is, and nothing more.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct CodeOf {
    pub sub: u8,
    pub name: BoundedString<MAX_CODE_NAME>,
    pub hash: [u8; 32],
}

/// What a release says of one account: the app folder it runs (the
/// digest of the folder's content id), and each code file of that
/// folder with its hash. The folder becomes the account's published
/// folder, whole: its pages, and the code its accounts run.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct AccountRelease {
    /// A primary account.
    pub account: AccountNumber,
    pub folder: [u8; 32],
    pub code: BoundedList<CodeOf, MAX_CODE_FILES>,
}

/// A RELEASE: for each account it changes, what that account runs. It
/// is named first (`nameRelease`) and then decided as one change
/// ([`Change::Upgrade`]), which moves its accounts together. Declared
/// here, once, as [`Change`] is.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Release {
    /// The folder the release was published as (the digest of its
    /// content id): where anybody reads all of it.
    pub folder: [u8; 32],
    /// What its publisher calls it ("0.30.1"). Not read by the service.
    pub label: BoundedString<MAX_LABEL>,
    /// The node software it needs, if it says so: the three numbers of
    /// a version.
    pub node: Option<[u16; 3]>,
    /// In the order of the accounts' numbers, each once.
    pub accounts: BoundedList<AccountRelease, MAX_RELEASE_ACCOUNTS>,
}

impl Release {
    /// THE ID OF A RELEASE: the SHA-256 of its packing. A vote for a
    /// release is for exactly these bytes.
    pub fn id(&self) -> [u8; 32] {
        crate::sha256(&psio::to_pssz(self))
    }

    /// Why this is no release the service takes, if it is none. The one
    /// place its form is held (the lengths are its types').
    pub fn refused(&self) -> Option<&'static str> {
        let accounts = &self.accounts.0;
        if accounts.is_empty() {
            return Some("a release names at least one account");
        }
        let in_order = |pair: &[AccountRelease]| pair[0].account.value < pair[1].account.value;
        if !accounts.windows(2).all(in_order) {
            return Some("a release names its accounts in the order of their numbers, each once");
        }
        for of in accounts {
            if of.account.is_subaccount() {
                return Some("a release names primary accounts");
            }
            let files = &of.code.0;
            for (at, file) in files.iter().enumerate() {
                if files[..at].iter().any(|other| other.sub == file.sub) {
                    return Some("an account is given one code file");
                }
                if file.hash == [0; 32] {
                    return Some("a code file names its hash");
                }
            }
        }
        None
    }
}

#[crate::service(name = "producers", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    use super::{Card, Change, Release};
    use crate::{services::transact::ServiceMethod, AccountNumber, Checksum256, Claim, Producer};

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
    pub struct CandidateInfo {
        pub account: AccountNumber,
        pub endpoint: String,
        pub claim: Claim,
        /// The key the account signs for a block's finality with, where
        /// the consensus proves finality by one aggregated signature
        /// (`regFinality`). Its proof of possession was checked when it
        /// was registered.
        pub finality: Option<Claim>,
        /// Whether the account has shown that it holds the key of `claim`
        /// (`regCandidate`, gofractally/psibase#2484). False only for a
        /// candidate with no key (the empty claim).
        pub proven: bool,
    }

    #[action]
    fn init() {
        unimplemented!();
    }

    /// The chain's first producers: sent by the service's own account in
    /// a chain's first block, while the chain has none. Refused after
    /// that, whoever sends it: the producers change their set by their
    /// decisions ([`propose`], [`vote`]).
    #[action]
    fn setProducers(producers: Vec<Producer>) {
        unimplemented!();
    }

    /// Registers the sender as a candidate, or replaces its registration.
    /// `proof` is the signature, by the key of `claim`, of
    /// sha256("psibase:candidate-key:v1" ‖ the sender's number as 8 bytes,
    /// least significant first ‖ PSSZ(claim)), in the form the claim's
    /// verify service takes; that service checks it here. A node that
    /// holds the key makes it (`psibase prove-key`). Registering the same
    /// claim again needs no proof; a candidate with no key (the empty
    /// claim) gives none.
    ///
    /// The producers vote on an account, and its seat is its
    /// registration when the last yes is counted. So a registration
    /// that changes the key (another, or none in place of one) ends an
    /// open decision to admit the sender as void, with the votes it
    /// had: the admission is proposed again, of the seat as it is.
    #[action]
    fn regCandidate(endpoint: String, claim: Claim, proof: Vec<u8>) {
        unimplemented!();
    }

    #[action]
    fn unregCand() {
        unimplemented!();
    }

    /// Registers the key the sender signs for a block's finality with
    /// (gofractally/psibase#2399), or, with no key, removes it. The sender
    /// is a registered candidate; `proof` is the key's proof of possession,
    /// checked here by the verify service the claim names.
    /// A key has one holder: a key another account has registered is
    /// refused. Replacing or removing a key frees the old one, and ends
    /// an open decision to admit the sender as void, with the votes it
    /// had (as a changed block key does, `regCandidate`).
    ///
    /// Refused while the sender has a seat among the producers, in
    /// force or decided and waiting: a seat's finality key is the one
    /// its account was seated with. A seated producer changes its
    /// finality key only by leaving the set and being admitted again.
    /// So a chain's only producer keeps what it has, a key or none (a
    /// set is never empty), and so does a producer of the first block
    /// until it leaves: that block seats the finality key an account
    /// registered in it, and no other.
    ///
    /// The seat is asked first, before the key is looked at: a seated
    /// account that sends the key it already has is refused like any
    /// other, though nothing would change.
    #[action]
    fn regFinality(finality: Option<Claim>, proof: Vec<u8>) {
        unimplemented!();
    }

    /// Opens a decision for `change`, with the sender's yes, and returns
    /// its number. Where a decision for the same change is open, this is
    /// the sender's yes there, and that decision's number is returned.
    /// The votes are counted at once: a producer that is enough alone has
    /// made the change when this returns.
    ///
    /// An open decision for the same change that is past its time is
    /// retired here as expired, and a new one is opened in its place.
    /// For an `Upgrade` that is no second chance: the expired decision
    /// takes the named release with it, so the one opened here has
    /// nothing to decide and ends as void in this same action. The
    /// release is named again first.
    ///
    /// The sender is a producer in force. Refused, with the reason, where
    /// the change cannot be decided as things stand, where 32 decisions
    /// are open, and where the sender's yes decides it and it cannot be
    /// made now.
    #[action]
    fn propose(change: Change) -> u32 {
        unimplemented!();
    }

    /// The sender's vote on decision `id`: [`YES`](super::YES),
    /// [`NO`](super::NO), or [`NONE`](super::NONE) to take its vote back.
    /// The vote it already has there is not cast again. The votes are
    /// then counted, of the producers in force now, whether or not a
    /// vote changed: the yes that reaches the number needed makes the
    /// change in this transaction, and is refused whole, with the
    /// reason, where the change cannot be made now.
    ///
    /// The sender is a producer in force. A decision past its time is
    /// retired as expired by this, and the vote counts for nothing.
    #[action]
    fn vote(id: u32, vote: u8) {
        unimplemented!();
    }

    /// Takes decision `id` back: it ends as withdrawn. By its proposer,
    /// whether or not it is still a producer.
    #[action]
    fn withdraw(id: u32) {
        unimplemented!();
    }

    /// The sender, a producer in force, takes the block key it has
    /// registered (`regCandidate`, with the proof that it holds it) in
    /// place of its key in force: alone, with nobody's vote. The set
    /// with that key in the sender's seat is pending from this block.
    ///
    /// Refused: where the sender's registration has no proven key, or
    /// its key is the key in force; while a change of consensus is
    /// pending; and within a day of the last key the sender took. The
    /// refusal for a pending change is the node's and comes last, when
    /// the set is asked for: where another of these also holds, that
    /// one is the refusal the sender gets.
    #[action]
    fn takeKey() {
        unimplemented!();
    }

    /// What the sender says of the node it offers or runs: alone, with
    /// nobody's vote, and held to nothing but its form
    /// ([`Card::refused`](super::Card::refused)). It replaces what the
    /// sender said before, whole; the card that says nothing
    /// ([`Card::says_nothing`](super::Card::says_nothing)) leaves the
    /// sender with none. A card goes with its account's registration
    /// (`unregCand`).
    ///
    /// The sender is an account that has registered a node
    /// (`regCandidate`), a producer or not.
    #[action]
    fn setCard(card: Card) {
        unimplemented!();
    }

    /// Names a release, so that it can be decided
    /// ([`Change::Upgrade`](super::Change::Upgrade)), and returns its id
    /// ([`Release::id`](super::Release::id)). Nothing runs it yet. A
    /// release that is named already (the same bytes) is the same
    /// release: nothing is written; but one that is past its time is
    /// named anew, by this sender and from now.
    ///
    /// The sender is a producer in force. Refused, with the reason:
    /// what is no release ([`Release::refused`](super::Release::refused));
    /// an account of it that `root` does not own, or one whose code it
    /// sets that is no account; a folder of it the file store does not
    /// have whole; and where 8 releases are named.
    ///
    /// A named release is erased when the decision for it ends, however
    /// it ends. With no decision open for it, it is past its time a
    /// week after it was named: no decision is opened for it then, and
    /// the actions that come after erase it.
    #[action]
    fn nameRelease(release: Release) -> Checksum256 {
        unimplemented!();
    }

    #[action]
    fn getCandidate(account: AccountNumber) -> Option<CandidateInfo> {
        unimplemented!();
    }

    #[action]
    fn getProducers() -> Vec<AccountNumber> {
        unimplemented!();
    }

    #[action]
    fn getMaxProds() -> u8 {
        unimplemented!()
    }

    #[action]
    fn getThreshold(account: AccountNumber) -> u32 {
        unimplemented!();
    }

    #[action]
    fn antiThreshold(account: AccountNumber) -> u32 {
        unimplemented!();
    }

    /// * `signedIn`: the account whose sign-in the request carries,
    ///               where a node's gateway asks; otherwise none. It and
    ///               `flags` are passed on to each producer's own auth
    ///               service as they came
    #[action]
    fn checkAuthSys(
        flags: u32,
        sender: AccountNumber,
        action: ServiceMethod,
        claims: Vec<Claim>,
        signedIn: Option<AccountNumber>,
    ) -> bool {
        unimplemented!()
    }

    #[action]
    fn canAuthUserSys(user: AccountNumber) {
        unimplemented!()
    }

    #[action]
    fn getDlgsSys(sender: AccountNumber) -> Vec<AccountNumber> {
        unimplemented!()
    }

    #[action]
    fn isAuthSys(sender: AccountNumber, authorizers: Vec<AccountNumber>) -> bool {
        unimplemented!()
    }

    #[action]
    fn isRejectSys(sender: AccountNumber, rejecters: Vec<AccountNumber>) -> bool {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}

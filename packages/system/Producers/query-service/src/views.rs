//! WHAT `producers+1` ANSWERS, AS TYPES: the records of its one GraphQL
//! schema, and how each is made of what the service declares
//! (`producers_core`). Declared once, here. The query service answers
//! with them from the service's tables (`lib.rs`); the service's client
//! plugin answers with the same types from what it holds in memory, and
//! takes this file by its path, so that the two publish one schema: a
//! compiled query names a field by its place and carries a signature of
//! the definitions it was compiled for.
//!
//! THE `///` LINES HERE ARE PUBLISHED: each is the description of its
//! type or field for whoever reads the schema.
//!
//! EACH TYPE IS ALSO WHAT AN ANSWER'S BYTES ARE READ AS. An answer is the
//! PSSZ of what its query selects, so the answer to a query that selects
//! every member of a type, in the order they stand here, is the PSSZ of
//! that type: the plugin reads what it holds of the service that way, by
//! these declarations and no second set of them.
//!
//! Accounts are accounts, times are block times in seconds, and a key
//! and its id are bytes: nothing is answered as hex text.

use producers_core::{AccountRelease, Card, Change, CodeOf};
use psibase::AccountNumber;

/// What a field answers: its value, or why it is refused, in words.
pub type Answer<T> = Result<T, String>;

/// What an account says of the node it offers or runs. It is what
/// the account says: nothing of it is checked against anything.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
#[graphql(name = "Card")]
pub struct CardView {
    /// The address other nodes connect to.
    pub peer: String,
    /// Who runs the node.
    pub operator: String,
    /// The country it runs in: two capital letters. Empty: not said.
    pub country: String,
    /// Its operator's own web site.
    pub site: String,
    /// How its operator is reached.
    pub contact: String,
    /// The node software it runs: the three numbers of its version.
    /// Three zeros: not said.
    pub software: Vec<u32>,
}

/// A producer's seat: the account, and the key its node signs its
/// blocks with.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct Seat {
    /// The producer's account. It votes by this account, not by the
    /// key.
    pub account: AccountNumber,
    /// The code that checks the key's signatures, by its hash: the
    /// 32 bytes the key's claim holds. 32 zero bytes for a seat with
    /// no key. (`codeAccount` answers under which account the chain's
    /// record lists a hash.)
    pub keyVerifier: Vec<u8>,
    /// The key's id: the SHA-256 of its packed claim, the id the
    /// service's events carry for the key.
    pub keyId: Vec<u8>,
    /// The key, as the service that checks it takes it. Empty for a
    /// seat with no key.
    pub key: Vec<u8>,
    /// What the account says of its node, if it has said anything.
    pub card: Option<CardView>,
}

/// A set of producers that is decided and has not taken over. It
/// takes over when the block it is pending from is final; until then
/// it changes nothing.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct Pending {
    /// The block that decided it.
    pub sinceBlock: u32,
    /// Its form of consensus: BFT, or else CFT.
    pub bft: bool,
    /// Its producers, in their order.
    pub producers: Vec<Seat>,
}

/// The producers of the network as they are now.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct Network {
    /// The form of consensus in force: BFT, or else CFT.
    pub bft: bool,
    /// How many of the producers in force must say yes for a change
    /// to be made.
    pub needed: u32,
    /// The most producers a set may name.
    pub maxProducers: u32,
    /// The producers in force, in their order.
    pub producers: Vec<Seat>,
    /// The set that is decided and has not taken over, if there is
    /// one.
    pub pending: Option<Pending>,
}

/// An account that has registered to produce blocks.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct Candidate {
    /// The candidate's account.
    pub account: AccountNumber,
    /// The address of its node.
    pub endpoint: String,
    /// The code that checks its key's signatures, by its hash: the
    /// 32 bytes the key's claim holds. 32 zero bytes for a candidate
    /// with no key. (`codeAccount` answers under which account the
    /// chain's record lists a hash.)
    pub keyVerifier: Vec<u8>,
    /// The key's id: the SHA-256 of its packed claim, the id the
    /// service's events carry for the key.
    pub keyId: Vec<u8>,
    /// The key, as the service that checks it takes it. Empty for a
    /// candidate with no key.
    pub key: Vec<u8>,
    /// It has shown that its node holds the key.
    pub proven: bool,
    /// It has registered a key for finality by one aggregated
    /// signature.
    pub finality: bool,
    /// It is a producer in force.
    pub producer: bool,
    /// What the account says of its node, if it has said anything.
    pub card: Option<CardView>,
}

/// One page of the candidates.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct CandidatePage {
    /// The candidates of the page, in the order of their accounts'
    /// numbers.
    pub candidates: Vec<Candidate>,
    /// The account to give as `after` for the next page. None: these
    /// were the last.
    pub next: Option<AccountNumber>,
}

/// A registered candidate joins the producers, with the key it has
/// registered.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct Admit {
    /// The candidate.
    pub account: AccountNumber,
}

/// A producer leaves.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct Remove {
    /// The producer.
    pub account: AccountNumber,
}

/// The whole set and the form of consensus. A producer in force
/// keeps the key in force; a candidate takes the key it has
/// registered.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct Set {
    /// BFT, or else CFT.
    pub bft: bool,
    /// The producers, in their order.
    pub producers: Vec<AccountNumber>,
}

/// The most producers a set may name.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct MaxProducers {
    /// The new maximum.
    pub most: u32,
}

/// The time between snapshots.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct SnapshotInterval {
    /// In seconds; 0: no snapshots.
    pub seconds: u32,
}

/// Every account of a named release runs the code and shows the
/// pages the release names for it.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct Upgrade {
    /// The release's id: the SHA-256 of what it says.
    pub release: Vec<u8>,
}

/// Every account of an applied upgrade goes back to what it ran
/// before.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct GoBack {
    /// The number of the upgrade's result.
    pub result: u32,
}

/// The most bytes of a block.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct MaxBlockSize {
    pub bytes: u32,
}

/// How deep one service may call into another.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct MaxCallDepth {
    pub depth: u32,
}

/// The most services one transaction may call.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct MaxServices {
    pub services: u32,
}

/// The most UI events one block may emit.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct MaxUiEvents {
    pub events: u32,
}

/// An account is frozen.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct Freeze {
    pub account: AccountNumber,
}

/// A frozen account is unfrozen.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct Unfreeze {
    pub account: AccountNumber,
}

/// One kind of change the producers decide.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlUnion)]
#[graphql(name = "Change")]
pub enum ChangeView {
    Admit(Admit),
    Remove(Remove),
    Set(Set),
    MaxProducers(MaxProducers),
    SnapshotInterval(SnapshotInterval),
    Upgrade(Upgrade),
    GoBack(GoBack),
    MaxBlockSize(MaxBlockSize),
    MaxCallDepth(MaxCallDepth),
    MaxServices(MaxServices),
    MaxUiEvents(MaxUiEvents),
    Freeze(Freeze),
    Unfreeze(Unfreeze),
}

impl From<Change> for ChangeView {
    fn from(change: Change) -> Self {
        match change {
            Change::Admit(account) => ChangeView::Admit(Admit { account }),
            Change::Remove(account) => ChangeView::Remove(Remove { account }),
            Change::Set { bft, producers } => ChangeView::Set(Set {
                bft,
                producers: producers.0,
            }),
            Change::MaxProducers(most) => {
                ChangeView::MaxProducers(MaxProducers { most: most.into() })
            }
            Change::SnapshotInterval(seconds) => {
                ChangeView::SnapshotInterval(SnapshotInterval { seconds })
            }
            Change::Upgrade { release } => ChangeView::Upgrade(Upgrade {
                release: release.to_vec(),
            }),
            Change::GoBack(result) => ChangeView::GoBack(GoBack { result }),
            Change::MaxBlockSize(bytes) => ChangeView::MaxBlockSize(MaxBlockSize { bytes }),
            Change::MaxCallDepth(depth) => ChangeView::MaxCallDepth(MaxCallDepth { depth }),
            Change::MaxServices(services) => ChangeView::MaxServices(MaxServices { services }),
            Change::MaxUiEvents(events) => ChangeView::MaxUiEvents(MaxUiEvents { events }),
            Change::Freeze(account) => ChangeView::Freeze(Freeze { account }),
            Change::Unfreeze(account) => ChangeView::Unfreeze(Unfreeze { account }),
        }
    }
}

/// An open decision of the producers: one change, and the votes on
/// it as they count now.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct Decision {
    /// Its number.
    pub id: u32,
    /// The number of the kind of its change (0: admit, 1: remove,
    /// 2: set, 3: the most producers, 4: the time between snapshots;
    /// more kinds may follow). What a reader that does not know the
    /// kind shows of the change.
    pub kind: u32,
    /// The change it decides.
    pub change: ChangeView,
    /// The producer that opened it.
    pub proposer: AccountNumber,
    /// When it was opened: the block's time, in seconds.
    pub proposed: u32,
    /// It is open while the block's time is before this, in seconds.
    pub expires: u32,
    /// The producers in force that said yes.
    pub yes: Vec<AccountNumber>,
    /// The producers in force that said no.
    pub no: Vec<AccountNumber>,
    /// How many yes make the change, of the producers in force.
    pub needed: u32,
}

/// How a decision ended.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
#[graphql(name = "Result")]
pub struct Ended {
    /// Its number.
    pub id: u32,
    /// The number of the kind of its change, as a decision has it.
    pub kind: u32,
    /// The change it decided.
    pub change: ChangeView,
    /// 1: the change was made. 2: refused (too many said no for it
    /// ever to carry). 3: expired. 4: its proposer took it back.
    /// 5: void (its change stopped being possible).
    pub outcome: u32,
    /// How many of the producers then in force had said yes.
    pub yes: u32,
    /// How many of the producers then in force had said no.
    pub no: u32,
    /// The block it ended in. A change of the producers that was
    /// made is pending from this block.
    pub block: u32,
    /// That block's time, in seconds.
    pub at: u32,
}

/// One code file a release sets: the file `name` of the account's
/// folder is the code of the account (`sub` 0) or of its numbered
/// sub-account, and `hash` is what that account then runs.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct CodeFile {
    pub sub: u32,
    pub name: String,
    pub hash: Vec<u8>,
}

/// What a release says of one account: the folder it runs (its
/// pages and its code), and each code file of it with its hash.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
#[graphql(name = "AccountRelease")]
pub struct AccountView {
    pub account: AccountNumber,
    /// The digest of the folder's content id.
    pub folder: Vec<u8>,
    pub code: Vec<CodeFile>,
}

/// A release that is named: what a decision to upgrade is for.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
#[graphql(name = "Release")]
pub struct ReleaseView {
    /// Its id: the SHA-256 of what it says. A vote for it is for
    /// exactly this.
    pub id: Vec<u8>,
    /// The folder it was published as (the digest of its content
    /// id): where anybody reads all of it.
    pub folder: Vec<u8>,
    /// What its publisher calls it.
    pub label: String,
    /// The node software it says it needs: the three numbers of a
    /// version.
    pub node: Option<Vec<u32>>,
    /// Its accounts, in the order of their numbers.
    pub accounts: Vec<AccountView>,
    /// The producer that named it.
    pub by: AccountNumber,
    /// When it was named: the block's time, in seconds.
    pub named: u32,
    /// It is past, and named again before it is decided, once the
    /// block's time reaches this, in seconds. None: a decision for
    /// it is open, and it stays while that is.
    pub until: Option<u32>,
}

/// What one account ran before an upgrade.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct Before {
    pub account: AccountNumber,
    /// What the upgrade made before it said of the account. None:
    /// no decision had made anything for it, and there is nothing
    /// to go back to.
    pub was: Option<AccountView>,
}

/// An upgrade that was made, by the number of its decision.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct UpgradeMade {
    /// The number of its decision.
    pub result: u32,
    /// The id of the release it made. None: it was a going back.
    pub release: Option<Vec<u8>>,
    /// That release's label. Empty for a going back.
    pub label: String,
    /// For each account it moved, in their order, what the account
    /// ran before: what a going back from it returns to.
    pub before: Vec<Before>,
}

/// What an account runs by a decision.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct Running {
    pub account: AccountNumber,
    /// The folder it runs (the digest of its content id).
    pub folder: Vec<u8>,
    pub code: Vec<CodeFile>,
    /// The folder it ran before that, which its files still keep.
    pub before: Option<Vec<u8>>,
}

/// A value a decision sets: what is in force, and the least and the
/// most a decision may set (both allowed), as the service holds a
/// proposal to them now.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct Limit {
    pub value: u32,
    pub least: u32,
    pub most: u32,
}

/// What the producers set by a decision, each with its bounds.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct Settings {
    /// The most producers a set may name. Its least is the number
    /// in force.
    pub maxProducers: Limit,
    /// The most bytes of a block.
    pub maxBlockSize: Limit,
    /// How deep one service may call into another.
    pub maxCallDepth: Limit,
    /// The most services one transaction may call.
    pub maxServices: Limit,
    /// The most UI events one block may emit. Its most is what the
    /// history events the chain allows leave.
    pub maxUiEvents: Limit,
}

/// An account a decision of the producers froze. (The auth service
/// the freeze took from it is not here: it is kept in one place, by
/// the accounts service. That service's own query answers it as a
/// paged list of ALL the frozen accounts,
/// `frozenAccounts(first: N) { edges { node { account authService } } }`,
/// and has no read by one account yet: that read comes with the
/// change of the accounts service that also refuses `setAuthServ`
/// while an account is frozen.)
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct Frozen {
    pub account: AccountNumber,
}

/// What the account that asks is.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack, psio::GraphqlObject)]
pub struct Me {
    /// It is a producer in force: it opens decisions and votes.
    pub producer: bool,
    /// It is a registered candidate.
    pub candidate: bool,
    /// The time, in seconds, before which the service refuses it
    /// another key of its own (`takeKey`): the block time of the
    /// last one it took and the interval after it. Nothing while
    /// it has taken none.
    pub ownKeyNotBefore: Option<u32>,
}

/// What an account says of its node, as it is answered.
pub fn card_view(card: Card) -> CardView {
    let said = |letters: [u8; 2]| letters != [0, 0];
    CardView {
        peer: card.peer.0,
        operator: card.operator.0,
        country: if said(card.country) {
            String::from_utf8_lossy(&card.country).into_owned()
        } else {
            String::new()
        },
        site: card.site.0,
        contact: card.contact.0,
        software: card.software.iter().map(|n| u32::from(*n)).collect(),
    }
}

/// The code files of an account, as they are answered.
pub fn code_view(code: Vec<CodeOf>) -> Vec<CodeFile> {
    code.into_iter()
        .map(|file| CodeFile {
            sub: file.sub.into(),
            name: file.name.0,
            hash: file.hash.to_vec(),
        })
        .collect()
}

/// What a release says of one account, as it is answered.
pub fn account_view(of: AccountRelease) -> AccountView {
    AccountView {
        account: of.account,
        folder: of.folder.to_vec(),
        code: code_view(of.code.0),
    }
}

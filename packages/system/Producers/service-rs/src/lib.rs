//! The `producers` service: the candidates, what the producers decide
//! about themselves, and the auth service of the producers' accounts.
//! Privileged: it writes the status row.
//!
//! THE PRODUCERS DECIDE BY THE VOTES OF THEIR ACCOUNTS
//! (gofractally/psibase#2484). A producer in force opens a decision for
//! one change (`propose`), producers vote on it (`vote`), and the vote
//! that reaches the number needed makes the change in the same
//! transaction. The votes are counted against the producers IN FORCE
//! each time they are counted: a set that is decided and has not taken
//! over changes nothing, and the vote of an account that is a producer
//! no more counts for nothing. A decision that ended is erased; how it
//! ended is said (`producers_core::ProducersUi`) and the last of the
//! results are kept.
//!
//! NOTHING ELSE CHANGES THE SET. `setProducers` is the chain's first
//! block's alone: sent by this service's own account while the chain has
//! no producers, it names the first ones, and after that it is refused,
//! whoever sends it. One producer changes one thing alone: the key of
//! its own seat, to one it registered with its proof, once in a day at
//! most (`takeKey`). The producers have one joint account,
//! `producers+3`, which takes as many of them as a decision does.
//!
//! `../../src/Producers.cpp` is the C++ form of the tables 0 to 2. It
//! has none of the decisions yet and still has the doors that took this
//! service's own account as sender (doc/consensus/cpp-follows.md). IT IS
//! OUT OF THE BUILD: it reads the code of a claim as an account, where
//! a claim names its code by the 32 bytes of the code's hash, and it is
//! not compiled until it is written again
//! (doc/consensus/claims-build.md, H.9). This is the service a chain
//! runs.

use psibase::AccountNumber;

/// HOW MANY YES A CHANGE NEEDS of `count` producers: a majority under
/// CFT, two thirds and one under BFT. The same number the producers'
/// joint account needs of them to authorize a transaction.
pub fn needed(count: usize, bft: bool) -> usize {
    if bft {
        count * 2 / 3 + 1
    } else {
        count / 2 + 1
    }
}

/// The votes of a decision as they count now.
pub struct Tally {
    /// The producers in force that said yes
    pub yes: Vec<AccountNumber>,
    /// The producers in force that said no
    pub no: Vec<AccountNumber>,
    /// How many yes the change needs
    pub needed: usize,
    /// How many producers are in force
    pub of: usize,
}

impl Tally {
    /// Enough said yes: the change is made.
    pub fn carried(&self) -> bool {
        self.yes.len() >= self.needed
    }

    /// So many said no that those left cannot carry it.
    pub fn cannot_carry(&self) -> bool {
        self.no.len() > self.of.saturating_sub(self.needed)
    }
}

/// COUNTS the stored votes `yes` and `no` of a decision against `set`,
/// the producers in force, under BFT or else CFT. A stored vote of an
/// account that is not in the set is not counted. The one function the
/// service decides by; whoever shows a count to a person uses it too.
pub fn tally(
    set: &[AccountNumber],
    bft: bool,
    yes: &[AccountNumber],
    no: &[AccountNumber],
) -> Tally {
    let in_force = |votes: &[AccountNumber]| -> Vec<AccountNumber> {
        votes
            .iter()
            .copied()
            .filter(|account| set.contains(account))
            .collect()
    };
    Tally {
        yes: in_force(yes),
        no: in_force(no),
        needed: needed(set.len(), bft),
        of: set.len(),
    }
}

/// The most producers a set may name while the producers have decided
/// no other number.
pub const DEFAULT_MAX_PRODUCERS: u8 = 13;

/// The most producers a set may name: what the producers decided, or
/// else [`DEFAULT_MAX_PRODUCERS`]. Read from the service's one record of
/// it, by the service and by whoever answers a reader.
pub fn most_producers(table: &tables::ProdsConfigTable) -> u8 {
    use psibase::Table;
    table
        .get_index_pk()
        .get(&())
        .map_or(DEFAULT_MAX_PRODUCERS, |config| config.maxProds)
}

/// THE ID OF A KEY: the SHA-256 of its packed claim. What the service's
/// events carry in a key's place, and what a reader is answered for it.
pub fn key_id(claim: &psibase::Claim) -> psibase::Checksum256 {
    psibase::sha256(&psio::to_pssz(claim))
}

/// The time a named release is past ([`tables::NamedRelease::until`])
/// while a decision for it is open: never.
pub const NEVER: u32 = u32::MAX;

/// WHAT AN ACCOUNT RAN BEFORE AN UPGRADE (a part of
/// [`tables::Upgraded`]): what the upgrade made before it said of the
/// account, whole, or none where no decision had made anything for it.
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
pub struct Before {
    pub account: AccountNumber,
    pub was: Option<producers_core::AccountRelease>,
}

#[psibase::service_tables]
#[allow(non_snake_case)]
pub mod tables {
    use crate::Before;
    use producers_core::{Card, Change, CodeOf, Release, MAX_CODE_FILES, MAX_LABEL};
    use psibase::*;
    use psio::pssz::{BoundedList, BoundedString};

    #[table(name = "CandidateInfoTable", index = 0)]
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
    pub struct CandidateInfo {
        pub account: AccountNumber,
        pub endpoint: String,
        pub claim: Claim,
        pub finality: Option<Claim>,
        pub proven: bool,
    }
    impl CandidateInfo {
        #[primary_key]
        fn pk(&self) -> AccountNumber {
            self.account
        }
    }

    #[table(name = "ProdsConfigTable", index = 1)]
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
    pub struct ProdsConfig {
        pub maxProds: u8,
    }
    impl ProdsConfig {
        #[primary_key]
        fn pk(&self) {}
    }

    #[table(name = "FinalityKeyTable", index = 2)]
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
    pub struct FinalityKeyRow {
        pub key: Checksum256,
        pub account: AccountNumber,
    }
    impl FinalityKeyRow {
        #[primary_key]
        fn pk(&self) -> Checksum256 {
            self.key
        }
    }

    /// AN OPEN DECISION: one change, and the votes on it. Erased when it
    /// ends, however it ends (`ResultTable` keeps how).
    ///
    /// `yes` and `no` are ACCOUNTS, each list in the order of the
    /// accounts' numbers, an account in one of them at most. They are
    /// what was voted, not what counts: a vote counts while its account
    /// is a producer in force, and the votes of accounts that are not
    /// are dropped whenever the decision is counted and stays open.
    /// Times are block times, in seconds: it is open while the block's
    /// time is before `expires`.
    ///
    /// `kind` and `subject` are the two parts of `change.key()`, written
    /// once when the decision is opened: a table's key is made of the
    /// record's own members, and by this one a change is open once.
    #[table(name = "DecisionTable", index = 3)]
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
    pub struct Decision {
        pub id: u32,
        pub change: Change,
        pub proposer: AccountNumber,
        pub proposed: u32,
        pub expires: u32,
        pub yes: Vec<AccountNumber>,
        pub no: Vec<AccountNumber>,
        pub kind: u8,
        pub subject: u64,
    }
    impl Decision {
        #[primary_key]
        fn pk(&self) -> u32 {
            self.id
        }
        /// One open decision for one change (`Change::key`).
        #[secondary_key(1)]
        fn by_change(&self) -> (u8, u64) {
            (self.kind, self.subject)
        }
        /// The first to pass its time first.
        #[secondary_key(2)]
        fn by_expiry(&self) -> (u32, u32) {
            (self.expires, self.id)
        }
    }

    /// The number the next decision gets. No record: 1.
    #[table(name = "NextIdTable", index = 4)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct NextId {
        pub id: u32,
    }
    impl NextId {
        #[primary_key]
        fn pk(&self) {}
    }

    /// HOW A DECISION ENDED: the last few are kept, the one with the
    /// lowest number erased when one more is added. `outcome`:
    /// `producers_core::APPLIED` ... `VOID`. `yes`, `no`: the votes of
    /// the producers in force when it ended, as counts; no account is
    /// kept. `block`, `at`: the block it ended in and that block's time.
    ///
    /// Kept in state for now so that a page can show what was decided;
    /// written and erased in one place (`retire`), to move to an index
    /// outside the chain's state when there is one.
    #[table(name = "ResultTable", index = 5)]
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
    pub struct DecisionResult {
        pub id: u32,
        pub change: Change,
        pub outcome: u8,
        pub yes: u8,
        pub no: u8,
        pub block: u32,
        pub at: u32,
    }
    impl DecisionResult {
        #[primary_key]
        fn pk(&self) -> u32 {
            self.id
        }
    }

    /// WHEN A PRODUCER LAST TOOK A KEY OF ITS OWN (`takeKey`): the time
    /// of that block, in seconds. Read to hold it to one in
    /// `producers_core::OWN_KEY_INTERVAL`; erased with the account's
    /// registration (`unregCand`), so there is one for a candidate at
    /// most.
    #[table(name = "OwnKeyTable", index = 6)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct OwnKey {
        pub account: AccountNumber,
        pub at: u32,
    }
    impl OwnKey {
        #[primary_key]
        fn pk(&self) -> AccountNumber {
            self.account
        }
    }

    /// WHAT AN ACCOUNT SAYS OF ITS NODE (`setCard`). An account that has
    /// a registration has one at most. Erased when its account sets the
    /// card that says nothing, and with the registration (`unregCand`).
    #[table(name = "CardTable", index = 7)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct CardRow {
        pub account: AccountNumber,
        pub card: Card,
    }
    impl CardRow {
        #[primary_key]
        fn pk(&self) -> AccountNumber {
            self.account
        }
    }

    /// AN ACCOUNT A DECISION FROZE (`Change::Freeze`): the account, and
    /// nothing else. Written when the freeze is made and erased when a
    /// decision unfreezes the account: `Unfreeze` is for an account
    /// that has this record and for no other. (That nobody can act as
    /// an account is not this: an account may have been made so, and no
    /// decision gives it an auth service.) The auth service that was
    /// taken from the account is kept once, by the accounts service,
    /// which puts it back; who wants to know it reads it there.
    #[table(name = "FrozenTable", index = 8)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Frozen {
        pub account: AccountNumber,
    }
    impl Frozen {
        #[primary_key]
        fn pk(&self) -> AccountNumber {
            self.account
        }
    }

    /// A RELEASE THAT IS NAMED (`nameRelease`), whole: what a decision
    /// to upgrade (`Change::Upgrade`) is for, by `id`, which is
    /// `release.id()`. `by`, `named`: who named it, and the time of that
    /// block in seconds. `until`: the time it is PAST, a week after it
    /// was named, or `u32::MAX` while a decision for it is open. There
    /// are 8 at most. Erased when the decision for it ends, however it
    /// ends, and by the actions that come after it is past its time
    /// (`retire_expired`).
    #[table(name = "ReleaseTable", index = 9)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct NamedRelease {
        pub id: Checksum256,
        pub release: Release,
        pub by: AccountNumber,
        pub named: u32,
        pub until: u32,
    }
    impl NamedRelease {
        #[primary_key]
        fn pk(&self) -> Checksum256 {
            self.id
        }
        /// The first to pass its time first.
        #[secondary_key(1)]
        fn by_until(&self) -> (u32, Checksum256) {
            (self.until, self.id)
        }
    }

    /// WHAT AN ACCOUNT RUNS BY A DECISION: what the upgrade last made
    /// for it said of it, whole (the account, its folder and its code:
    /// the members of an `AccountRelease`), and the folder it ran before
    /// that (`before`). Those are the two release folders the account
    /// keeps in its own files, each at the place its id gives it; an
    /// older one is taken out by the upgrade that brings a third. One
    /// for an account at most, and it stays: a going back reads it.
    #[table(name = "RunningTable", index = 10)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Running {
        pub account: AccountNumber,
        pub folder: Checksum256,
        pub code: BoundedList<CodeOf, MAX_CODE_FILES>,
        pub before: Option<Checksum256>,
    }
    impl Running {
        #[primary_key]
        fn pk(&self) -> AccountNumber {
            self.account
        }
    }

    /// AN UPGRADE THAT WAS MADE, under the number of its decision
    /// (`Change::Upgrade`, or `Change::GoBack`): the release with its
    /// label (none, and no text: a going back), and for each account it
    /// moved, in their order, what the account ran before. What
    /// `Change::GoBack` of this number returns to. The last
    /// `producers_core::MAX_UPGRADES` are kept: the upgrade that is
    /// made erases the lowest number where there is one more (`upgrade`).
    #[table(name = "UpgradeTable", index = 11)]
    #[derive(
        Debug,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Upgraded {
        pub result: u32,
        pub release: Option<Checksum256>,
        pub label: BoundedString<MAX_LABEL>,
        pub before: Vec<Before>,
    }
    impl Upgraded {
        #[primary_key]
        fn pk(&self) -> u32 {
            self.result
        }
    }
}

#[allow(non_snake_case, unused_variables)]
#[psibase::service(
    name = "producers",
    tables = "tables",
    ui_events = "producers_core::ProducersUi"
)]
pub mod service {
    use crate::tables::*;
    use crate::{key_id, tally, Before, NEVER};
    use producers_core::{
        change_bytes, fingerprint, max_producers_bounds, ui_event_bounds, AccountRelease, Card,
        Change, ProducersUi, Release, APPLIED, BLOCK_SIZE, CALL_DEPTH, EXPIRED, MAX_ENDPOINT,
        MAX_LABEL, MAX_NAMED, MAX_OPEN, MAX_RESULTS, MAX_UPGRADES, NO, NONE, OWN_KEY_INTERVAL,
        REFUSED, SERVICES, VOID, WITHDRAWN, YES,
    };
    use psibase::files_format::Cid;
    use psibase::services::accounts::{self, NewAccountMode};
    use psibase::services::transact::auth_interface::AuthWrapper;
    use psibase::services::transact::{self, ServiceMethod};
    use psibase::services::{auth_delegate, ipfs, setcode};
    use psibase::*;
    use psio::pssz::BoundedString;

    /// A decision is open this many seconds.
    const LIFETIME: u32 = 604_800;
    /// The most decisions and named releases past their time that one
    /// action retires, together.
    const MAX_RETIRED_PER_ACTION: usize = 2;
    const NOT_A_PRODUCER: &str = "only a producer in force opens or votes on a decision";
    const NO_SUCH_DECISION: &str = "no such decision";
    const NOT_IN_FORCE: &str = "only a producer in force takes a key of its own";
    const NO_REGISTRATION: &str = "only an account that has registered a node says who runs it";
    const NO_DECISION_FROZE: &str = "was not frozen by a decision of the producers";
    const NOT_A_PRODUCER_TO_NAME: &str = "only a producer in force names a release";
    const NOT_NAMED: &str = "no release of this id is named";
    const PAST_ITS_TIME: &str =
        "this release was named a week ago and not decided: it is named again first";
    const BY_DECISIONS: &str = "the producers are changed by their own decisions";
    const NO_SUCH_UPGRADE: &str = "no upgrade of this number is kept";

    // The joint account of the producers in force.
    const STRONG: AccountNumber = account!("producers+3");
    const ROOT: AccountNumber = account!("root");
    const AUTH_NONE: AccountNumber = account!("auth-none");
    const ACCOUNTS: AccountNumber = account!("accounts");
    const AUTH_DELEGATE: AccountNumber = account!("auth-delg");
    const CANDIDATE_KEY_TAG: &[u8] = b"psibase:candidate-key:v1";
    const SENDER_IS_NOT_THE_SERVICE: &str = "sender must match service account";

    fn check(condition: bool, message: &str) {
        if !condition {
            abort_message(message)
        }
    }

    fn no_claim(claim: &Claim) -> bool {
        *claim == Claim::default()
    }

    fn native(mode: KvMode) -> KvHandle {
        KvHandle::new(DbId::Native, &[], mode)
    }

    fn status_row(native: &KvHandle) -> Option<StatusRow> {
        kv_get::<StatusRow, _>(native, &status_key()).unwrap()
    }

    fn get_status() -> StatusRow {
        status_row(&native(KvMode::Read)).unwrap()
    }

    fn code_row(service: AccountNumber) -> Option<CodeRow> {
        kv_get::<CodeRow, _>(&native(KvMode::Read), &code_key(service)).unwrap()
    }

    fn producers_of(data: &ConsensusData) -> &Vec<Producer> {
        match data {
            ConsensusData::CftConsensus(c) => &c.producers,
            ConsensusData::BftConsensus(c) => &c.producers,
        }
    }

    fn with_producers(data: &ConsensusData, producers: Vec<Producer>) -> ConsensusData {
        match data {
            ConsensusData::CftConsensus(_) => {
                ConsensusData::CftConsensus(CftConsensus { producers })
            }
            ConsensusData::BftConsensus(_) => {
                ConsensusData::BftConsensus(BftConsensus { producers })
            }
        }
    }

    fn current_producers() -> Vec<Producer> {
        producers_of(&get_status().consensus.current.data).clone()
    }

    fn next_producers() -> Vec<Producer> {
        match get_status().consensus.next {
            Some(next) => producers_of(&next.consensus.data).clone(),
            None => Vec::new(),
        }
    }

    // How many of the producers of `data` their joint account takes: as
    // many as a decision does.
    fn threshold_of(data: &ConsensusData) -> usize {
        match data {
            ConsensusData::CftConsensus(c) => crate::needed(c.producers.len(), false),
            ConsensusData::BftConsensus(c) => crate::needed(c.producers.len(), true),
        }
    }

    fn count_overlapping(producers: &[AccountNumber], authorizers: &[AccountNumber]) -> usize {
        producers.iter().filter(|p| authorizers.contains(p)).count()
    }

    // Whether two of the claims are the same one
    fn has_duplicate(mut keys: Vec<Claim>) -> bool {
        keys.sort_by(|a, b| (&a.verifier, &a.rawData).cmp(&(&b.verifier, &b.rawData)));
        keys.windows(2).any(|pair| pair[0] == pair[1])
    }

    #[action]
    fn init() {
        check(get_sender() == get_service(), SENDER_IS_NOT_THE_SERVICE);

        let producers = current_producers();
        check(!producers.is_empty(), "no producers");

        for prod in producers {
            // The boot builder registers hashed producers from their spellings.
            if prod.name.is_hashed() {
                continue;
            }
            accounts::Wrapper::call_from(ACCOUNTS).newAccount(
                prod.name,
                AUTH_DELEGATE,
                NewAccountMode::RequireNew,
            );
        }
    }

    // The finality keys of a set of producers: a producer's finality key is
    // the one it registered; no two producers have the same one; where
    // finality is proved by one aggregated signature, every producer has
    // one, of the code that checks the proof.
    fn check_finality(producers: &[Producer], aggregate_finality: Option<Checksum256>) {
        let candidates = CandidateInfoTable::read();
        let mut keys: Vec<Claim> = Vec::new();
        for prod in producers {
            if let Some(finality) = &prod.finality {
                let candidate = candidates.get_index_pk().get(&prod.name);
                if !candidate.is_some_and(|candidate| candidate.finality == prod.finality) {
                    abort_message(&format!(
                        "The finality key of {} is not the one it registered",
                        prod.name
                    ));
                }
                keys.push(finality.clone());
            }
            // (Not reachable today: nothing sets the code for aggregate
            // finality, at the first block or after.)
            if let Some(code) = aggregate_finality {
                if !prod
                    .finality
                    .as_ref()
                    .is_some_and(|finality| finality.verifier == code)
                {
                    abort_message(&format!(
                        "Producer {} has no finality key of the code that checks the proof",
                        prod.name
                    ));
                }
            }
        }
        check(
            !has_duplicate(keys),
            "Two producers have the same finality key",
        );
    }

    // The keys producers sign blocks with: a producer with a key is a
    // producer of the current consensus with that same key, or a
    // registered candidate whose proven key it is; no two producers have
    // the same key. While the consensus in force has no producers (the
    // chain's first block) the producers are taken as they are given.
    fn check_keys(producers: &[Producer], current: &Consensus) {
        let in_force = producers_of(&current.data);
        let first = in_force.is_empty();
        let candidates = CandidateInfoTable::read();
        let mut keys: Vec<Claim> = Vec::new();
        for prod in producers {
            if no_claim(&prod.auth) {
                continue;
            }
            keys.push(prod.auth.clone());
            if first {
                continue;
            }
            if in_force
                .iter()
                .any(|p| p.name == prod.name && p.auth == prod.auth)
            {
                continue;
            }
            let candidate = candidates.get_index_pk().get(&prod.name);
            if !candidate.is_some_and(|candidate| candidate.proven && candidate.claim == prod.auth)
            {
                abort_message(&format!(
                    "The key of {} is not one it registered with a proof",
                    prod.name
                ));
            }
        }
        check(!has_duplicate(keys), "Two producers have the same key");
    }

    // THE NODE'S RULES FOR A CHANGE OF CONSENSUS ARE WRITTEN IN THE NODE,
    // and nowhere here. The node holds every put of the status row to
    // them (`verify_status_change`,
    // rust/node/psinode-native/src/native_functions.rs) and refuses the
    // put, and with it the transaction, in its own words:
    // - while a change an earlier block announced is pending ("a change
    //   of consensus is pending");
    // - in the block that announces other verify services ("a change of
    //   consensus changes the producers or the verify services, not
    //   both");
    // - where a claim names code the record that is written does not
    //   list, or code no entry of that list holds any more ("a
    //   producer's claim names a verify service the chain does not have
    //   yet").
    // A rule is written once. This service checks what is its own to
    // know (who is registered, with which key, how many seats) and asks
    // for the set; the node says whether the chain takes it now. So no
    // set this service asks for is asked here what code its claims
    // name: a key was held to the record when it was registered
    // (`check_listed`), for the sake of whoever registers it, and what
    // the record lists when the set is written is the node's to say.

    // What a change of consensus made in this block starts from: the
    // change already made in this block, if there is one, or else the
    // current consensus.
    fn pending_or_current(status: &StatusRow) -> &Consensus {
        match &status.consensus.next {
            Some(next) if next.blockNum == status.current.blockNum => &next.consensus,
            _ => &status.consensus.current,
        }
    }

    fn max_prods() -> u8 {
        crate::most_producers(&ProdsConfigTable::read_write())
    }

    fn check_count(producers: &[Producer], max: u8) {
        check(!producers.is_empty(), "There must be at least one producer");
        if producers.len() > max as usize {
            abort_message(&format!("Maximum producers ({}) exceeded", max));
        }
    }

    fn set_next(
        native: &KvHandle,
        mut status: StatusRow,
        data: ConsensusData,
        aggregate_finality: Option<Checksum256>,
    ) {
        status.consensus.next = Some(PendingConsensus {
            consensus: Consensus {
                data,
                services: status.consensus.current.services.clone(),
                wasmConfig: status.consensus.current.wasmConfig.clone(),
                aggregateFinality: aggregate_finality,
            },
            blockNum: status.current.blockNum,
        });
        kv_put(native, &status_key(), &status);
    }

    // Asks for the consensus `consensus`: its producers and its form.
    fn set_consensus(consensus: ConsensusData) {
        let native = native(KvMode::ReadWrite);
        let status = status_row(&native);

        let producers = producers_of(&consensus);
        check_count(producers, max_prods());
        let Some(status) = status else {
            abort_message("Missing status row")
        };
        let aggregate_finality = pending_or_current(&status).aggregateFinality;
        check(
            aggregate_finality.is_none() || matches!(consensus, ConsensusData::BftConsensus(_)),
            "Finality by one aggregated signature needs BFT consensus",
        );
        check_finality(producers, aggregate_finality);
        check_keys(producers, &status.consensus.current);
        set_next(&native, status, consensus, aggregate_finality);
    }

    // Asks for the producers `prods`, with the algorithm of `from` (the
    // current consensus, or the change this block already asked for).
    fn put_producers(status: StatusRow, from: ConsensusData, prods: Vec<Producer>, max: u8) {
        check_count(&prods, max);
        let aggregate_finality = pending_or_current(&status).aggregateFinality;
        check_finality(&prods, aggregate_finality);
        check_keys(&prods, &status.consensus.current);
        let data = with_producers(&from, prods);
        set_next(&native(KvMode::ReadWrite), status, data, aggregate_finality);
    }

    fn status_to_change() -> StatusRow {
        match status_row(&native(KvMode::ReadWrite)) {
            Some(status) => status,
            None => abort_message("Missing status row"),
        }
    }

    /// THE CHAIN'S FIRST PRODUCERS. Sent by the service's own account in
    /// a chain's first block, while the chain has none: `producers`, as
    /// they are given. After that it is refused, whoever sends it and
    /// however many producers stand behind the sender: the producers
    /// change their set by their decisions (`propose`, `vote`) and by
    /// nothing else.
    #[action]
    fn setProducers(producers: Vec<Producer>) {
        check(get_sender() == get_service(), SENDER_IS_NOT_THE_SERVICE);
        let status = status_to_change();
        check(
            producers_of(&status.consensus.current.data).is_empty(),
            BY_DECISIONS,
        );
        let from = status.consensus.current.data.clone();
        put_producers(status, from, producers, max_prods());
    }

    // The producers a change of one seat starts from (an admission, a
    // removal, a key taken): those of the current consensus, or of the
    // change this block already asked for. A change announced by an
    // earlier block is pending, and nothing is added to it or taken from
    // it: the set made from these is then one the node refuses to have
    // written (its rule, above), and nothing of the transaction is kept.
    fn producers_to_change(status: &StatusRow) -> Vec<Producer> {
        producers_of(&pending_or_current(status).data).clone()
    }

    // Whether any producer has a key to sign blocks with: one in force,
    // or one of a set that is decided and waiting.
    fn a_producer_has_a_key(status: &StatusRow) -> bool {
        let keyed = |consensus: &Consensus| {
            let seats = producers_of(&consensus.data);
            seats.iter().any(|seat| !no_claim(&seat.auth))
        };
        let waiting = status.consensus.next.as_ref();
        keyed(&status.consensus.current) || waiting.is_some_and(|next| keyed(&next.consensus))
    }

    // The seat a candidate takes among the producers: its name and the
    // keys it has registered. `Err`, with the reason: it is no candidate;
    // it has a key it has not proven; or it has no key and a producer
    // has one (`beside_a_key`).
    //
    // A SEAT WITH NO KEY is signed for by whoever reaches the network.
    // That is a test chain's seat, and on such a chain every seat is
    // one: beside a seat that has a key, none is made. (A producer in
    // force keeps the seat it has: this is asked of who would be
    // seated.)
    fn seat_of_candidate(name: AccountNumber, beside_a_key: bool) -> Result<Producer, String> {
        let Some(candidate) = CandidateInfoTable::read().get_index_pk().get(&name) else {
            return Err(format!("{} is not a registered candidate", name));
        };
        // (A candidate's key is stored only with its proof checked.)
        if !(candidate.proven || no_claim(&candidate.claim)) {
            return Err(format!("{} has not proven its key", name));
        }
        if beside_a_key && no_claim(&candidate.claim) {
            return Err(format!(
                "{} has registered no key, and a producer has one",
                name
            ));
        }
        Ok(Producer {
            name,
            auth: candidate.claim,
            finality: candidate.finality,
        })
    }

    fn seat_or_abort(name: AccountNumber, beside_a_key: bool) -> Producer {
        match seat_of_candidate(name, beside_a_key) {
            Ok(seat) => seat,
            Err(why) => abort_message(&why),
        }
    }

    // Asks for the producers without `name`.
    fn remove_producer(name: AccountNumber) {
        let status = status_to_change();
        let mut prods = producers_to_change(&status);
        let before = prods.len();
        prods.retain(|p| p.name != name);
        if prods.len() == before {
            abort_message(&format!("{} is not a producer", name));
        }
        check(!prods.is_empty(), "The last producer cannot be removed");
        let from = pending_or_current(&status).data.clone();
        put_producers(status, from, prods, max_prods());
    }

    fn candidate_key_digest(account: AccountNumber, claim: &Claim) -> Checksum256 {
        let mut bytes = CANDIDATE_KEY_TAG.to_vec();
        bytes.extend_from_slice(&account.value.to_le_bytes());
        bytes.extend_from_slice(&psio::to_pssz(claim));
        sha256(&bytes)
    }

    // What a key is registered against: the record the next change of
    // the set will carry. That is the pending record where a change is
    // pending, and the record in office otherwise (a set this service
    // asks for is written with the list in office).
    fn record_to_come(status: &StatusRow) -> &Consensus {
        match &status.consensus.next {
            Some(next) => &next.consensus,
            None => &status.consensus.current,
        }
    }

    // A KEY THAT IS REGISTERED NAMES CODE THE CHAIN'S RECORD LISTS
    // (doc/consensus/claims-build.md, 5.5). A claim names the code that
    // checks it by the code's hash, and the code that may check a
    // producer's signature is what the consensus record lists: asked of
    // the record by the library's one function for it
    // (`Consensus::listed`), and of no account. Said here for the sake
    // of whoever registers: a key under other code could never be
    // seated, and its account would learn it only at its admission.
    //
    // IN A CHAIN'S FIRST BLOCK THERE IS NO RECORD TO ASK, and nothing is
    // asked. No producers are in office (what `setProducers` knows the
    // first block by), and the node writes the list of the chain's
    // verify code at that block's end: a record that lists nothing
    // would refuse every key, and no first set could have one. What a
    // first block seats is the node's to hold to its rule.
    fn check_listed(claim: &Claim) {
        let status = get_status();
        if producers_of(&status.consensus.current.data).is_empty() {
            return;
        }
        check(
            record_to_come(&status).listed(&claim.verifier).is_some(),
            "a producer's claim names code the consensus does not list",
        );
    }

    // Says the registration of a candidate, whole, to anybody. The key is
    // not said but its id: a key may be larger than an event. Its code
    // is said by the hash the claim holds: what is said of a key is a
    // function of the claim alone.
    fn say_candidate(candidate: &CandidateInfo) {
        ProducersUi::CandidateSet {
            account: candidate.account,
            endpoint: BoundedString(candidate.endpoint.clone()),
            keyVerifier: candidate.claim.verifier,
            keyId: key_id(&candidate.claim),
            proven: candidate.proven,
            finality: candidate.finality.is_some(),
        }
        .emit_public();
    }

    #[action]
    fn regCandidate(endpoint: String, claim: Claim, proof: Vec<u8>) {
        check(
            endpoint.len() <= MAX_ENDPOINT,
            "the node address is at most 256 bytes",
        );
        let sender = get_sender();
        let table = CandidateInfoTable::read_write();
        let existing = table.get_index_pk().get(&sender);
        // The finality key is registered apart (regFinality) and stays.
        let finality = existing.as_ref().and_then(|row| row.finality.clone());
        let proven;
        if no_claim(&claim) {
            // No key: nothing to prove, and nothing is proven.
            check(
                proof.is_empty(),
                "A candidate with no key has nothing to prove",
            );
            proven = false;
        } else if existing
            .as_ref()
            .is_some_and(|row| row.proven && row.claim == claim)
        {
            // The key it has proven already: another endpoint.
            proven = true;
        } else {
            check_listed(&claim);
            // The proof that the account holds the key: the key's signature
            // of a digest made here, for this account and this claim,
            // checked by the code the claim names. The node is asked to
            // run that code by its hash, as it runs the code of a
            // transaction's claim (the library's `checker_accepts`), and
            // the code accepts by answering `true` and by nothing else
            // (doc/consensus/claims-build.md, 3.3): one that answers
            // anything else has not proven the key, whether it aborts or
            // not.
            check(
                checker_accepts(
                    &claim.verifier,
                    &candidate_key_digest(sender, &claim),
                    &claim.rawData,
                    &proof,
                ),
                "the claim's code did not accept the proof",
            );
            proven = true;
        }
        let candidate = CandidateInfo {
            account: sender,
            endpoint,
            claim,
            finality,
            proven,
        };
        // The registration it has already: nothing is written or said.
        if existing.as_ref() == Some(&candidate) {
            return;
        }
        table.put(&candidate).unwrap();
        say_candidate(&candidate);
        // IN AN ADMISSION, WHAT IS VOTED IS WHAT IS SEATED. The yes
        // given so far to admit an account was given to its seat as it
        // was registered then. Another key, or none in place of one, is
        // another seat: an open decision to admit the sender has
        // nothing to decide, as when it leaves. (Another address under
        // the same key is the same seat. A `Set` is the other rule and
        // is not ended here: it seats what is registered when its last
        // yes is counted. The two are told side by side at `Change`.)
        if existing.is_some_and(|was| was.claim != candidate.claim) {
            void_admission(sender);
        }
    }

    // Ends the open decision to admit `candidate`, if there is one, as
    // void, with the votes it had.
    fn void_admission(candidate: AccountNumber) {
        if let Some(decision) = DecisionTable::read()
            .get_index_by_change()
            .get(&Change::Admit(candidate).key())
        {
            retire(&decision, true, VOID, &in_force());
        }
    }

    fn finality_key_id(claim: &Claim) -> Checksum256 {
        key_id(claim)
    }

    // REFUSED WHILE THE SENDER HAS A SEAT, in force or waiting. Every set
    // this service asks for is held, seat by seat, to the finality key
    // its account has registered (`check_finality`), and a producer in
    // force keeps the seat it has. A registration that moved under a
    // seat would leave a seat that no set can keep: one producer, by
    // sending `None`, which needs no proof, would stop every admission,
    // every removal of another and every key another takes, until it is
    // removed itself. So a seated producer changes its finality key by
    // leaving the set and being admitted again, and by nothing else.
    //
    // TWO LIMITS FOLLOW, and are accepted as they are:
    //  - A chain's only producer cannot change its finality key, and
    //    with none gets none: it cannot leave the set, because a set is
    //    never empty.
    //  - A producer of the first block keeps what that block seated it
    //    with (the first block seats the finality key an account
    //    registered in it, and no other): it changes it, or gets one
    //    where it has none, only by leaving the set and being admitted
    //    again.
    // No block is proved final by these keys today: no action and no
    // first block sets a service for aggregate finality. If that ever
    // gets a road, these two limits are what it has to take up first.
    #[action]
    fn regFinality(finality: Option<Claim>, proof: Vec<u8>) {
        let sender = get_sender();
        check(
            !current_producers().iter().any(|p| p.name == sender),
            "Cannot change the finality key: account is an active producer",
        );
        check(
            !next_producers().iter().any(|p| p.name == sender),
            "Cannot change the finality key: account is scheduled to become a producer",
        );
        let table = CandidateInfoTable::read_write();
        let keys = FinalityKeyTable::read_write();
        let Some(mut candidate) = table.get_index_pk().get(&sender) else {
            abort_message("Not a registered candidate")
        };
        if candidate.finality == finality {
            return;
        }

        if let Some(finality) = &finality {
            check_listed(finality);
            // One holder for a key. (The sender's own key is not found
            // here: registering it again returned above.)
            let id = finality_key_id(finality);
            if let Some(holder) = keys.get_index_pk().get(&id) {
                abort_message(&format!(
                    "Finality key already registered by {}",
                    holder.account
                ));
            }
            // Nor a key that the consensus still names for another account.
            // (Not reachable today: a seat's finality key is the one its
            // account has registered, and a seated account's registration
            // does not move, so the holder found above is always that
            // account. It stays as the rule in its own words.)
            for set in [current_producers(), next_producers()] {
                for prod in set {
                    if prod.name != sender && prod.finality.as_ref() == Some(finality) {
                        abort_message(&format!(
                            "Finality key is still the key of producer {}",
                            prod.name
                        ));
                    }
                }
            }
            // The proof of possession, made for this account, checked by
            // the code the claim names, which the node is asked to run by
            // its hash (the library's `checker_accepts_possession`). A
            // yes is `true` and nothing else.
            check(
                checker_accepts_possession(&finality.verifier, sender, &finality.rawData, &proof),
                "the claim's code did not accept the proof",
            );
            keys.put(&FinalityKeyRow {
                key: id,
                account: sender,
            })
            .unwrap();
        }
        if let Some(old) = &candidate.finality {
            keys.erase(&finality_key_id(old));
        }
        candidate.finality = finality;
        table.put(&candidate).unwrap();
        say_candidate(&candidate);
        // IN AN ADMISSION, WHAT IS VOTED IS WHAT IS SEATED, for this key
        // as for the key that signs blocks (`regCandidate`): the yes
        // given so far was given to the seat with the finality key it
        // had then, and a candidate that changed it voids its own open
        // admission (and no `Set`: that is the other rule).
        void_admission(sender);
    }

    #[action]
    fn unregCand() {
        let sender = get_sender();

        check(
            !current_producers().iter().any(|p| p.name == sender),
            "Cannot unregister: account is an active producer",
        );
        check(
            !next_producers().iter().any(|p| p.name == sender),
            "Cannot unregister: account is scheduled to become a producer",
        );

        let table = CandidateInfoTable::read_write();
        let Some(candidate) = table.get_index_pk().get(&sender) else {
            return;
        };
        // Its finality key is free for another account
        if let Some(finality) = &candidate.finality {
            FinalityKeyTable::read_write().erase(&finality_key_id(finality));
        }
        table.erase(&sender);
        // (and the time it last took a key of its own, if it ever did)
        OwnKeyTable::read_write().erase(&sender);
        // (and what it said of its node)
        let cards = CardTable::read_write();
        if cards.get_index_pk().get(&sender).is_some() {
            cards.erase(&sender);
            ProducersUi::CardGone { account: sender }.emit_public();
        }
        ProducersUi::CandidateGone { account: sender }.emit_public();
        // A decision to admit it, if one is open, has nothing to decide.
        void_admission(sender);
    }

    // ------------------------------------------------------------------
    // The producers' decisions.

    // What an action reads of the chain's status, once: the block it runs
    // in, and the producers IN FORCE with their form. A set that is
    // decided and has not taken over (`status.consensus.next`) changes
    // nothing here until it is the one in force, and one thing is read
    // of it: whether a seat of it has a key (`a_key`).
    struct InForce {
        block: u32,
        at: u32,
        names: Vec<AccountNumber>,
        bft: bool,
        aggregate_finality: bool,
        // (The one thing read of a set that waits: `a_producer_has_a_key`.)
        a_key: bool,
    }

    fn in_force() -> InForce {
        let status = get_status();
        let current = &status.consensus.current;
        InForce {
            block: status.current.blockNum,
            at: status.current.time.ticks(),
            names: producers_of(&current.data).iter().map(|p| p.name).collect(),
            bft: matches!(current.data, ConsensusData::BftConsensus(_)),
            aggregate_finality: current.aggregateFinality.is_some(),
            a_key: a_producer_has_a_key(&status),
        }
    }

    // Whether `change` can be decided at all as things stand; `Err` with
    // the reason. Asked when it is proposed and each time its votes are
    // counted. (Whether it can be MADE now is found when it is made:
    // `make` aborts where it cannot.)
    fn applicable(change: &Change, now: &InForce) -> Result<(), String> {
        match change {
            Change::Admit(name) => {
                if now.names.contains(name) {
                    return Err(format!("{} is already a producer", name));
                }
                seat_of_candidate(*name, now.a_key)?;
                somebody_acts_as(*name)
            }
            Change::Remove(name) => {
                if !now.names.contains(name) {
                    return Err(format!("{} is not a producer", name));
                }
                if now.names.len() == 1 {
                    return Err("The last producer cannot be removed".into());
                }
                Ok(())
            }
            Change::Set { bft, producers } => {
                let names = &producers.0;
                if names.is_empty() {
                    return Err("There must be at least one producer".into());
                }
                let max = max_prods();
                if names.len() > max as usize {
                    return Err(format!("Maximum producers ({}) exceeded", max));
                }
                for (i, name) in names.iter().enumerate() {
                    if names[..i].contains(name) {
                        return Err(format!("{} is named twice", name));
                    }
                    // (a producer in force keeps its seat)
                    if !now.names.contains(name) {
                        seat_of_candidate(*name, now.a_key)?;
                        somebody_acts_as(*name)?;
                    }
                }
                if now.aggregate_finality && !*bft {
                    return Err("Finality by one aggregated signature needs BFT consensus".into());
                }
                Ok(())
            }
            Change::MaxProducers(most) => {
                let (least, ceiling) = max_producers_bounds(now.names.len());
                if u32::from(*most) < least {
                    return Err("the maximum is below the number of producers in force".into());
                }
                if u32::from(*most) > ceiling {
                    return Err(format!("the maximum is at most {}", ceiling));
                }
                Ok(())
            }
            // (Transact takes any number of seconds; 0 is no snapshots.)
            Change::SnapshotInterval(_) => Ok(()),
            Change::MaxBlockSize(bytes) => within("the most bytes of a block", *bytes, BLOCK_SIZE),
            Change::MaxCallDepth(depth) => within("the call depth", *depth, CALL_DEPTH),
            Change::MaxServices(count) => {
                within("the most services of a transaction", *count, SERVICES)
            }
            // (the node takes the UI events and the history events of a
            // block together: what the row allows of the one bounds the
            // other)
            Change::MaxUiEvents(count) => {
                let history = kv_get::<ConfigRow, _>(&native(KvMode::Read), &config_key())
                    .unwrap()
                    .unwrap_or_default()
                    .maxHistoryEvents;
                within(
                    "the most UI events of a block",
                    *count,
                    ui_event_bounds(history),
                )
            }
            Change::Freeze(account) => freezable(*account, now),
            Change::Unfreeze(account) => match frozen_by_decision(*account) {
                Some(_) => Ok(()),
                None => Err(format!("{account} {NO_DECISION_FROZE}")),
            },
            // (a release that is named, and not past its time: one whose
            // decision is open is not)
            Change::Upgrade { release } => match ReleaseTable::read().get_index_pk().get(release) {
                Some(named) if named.until > now.at => Ok(()),
                Some(_) => Err(PAST_ITS_TIME.into()),
                None => Err(NOT_NAMED.into()),
            },
            Change::GoBack(result) => back_from(*result).map(|_| ()),
        }
    }

    // The auth service of `account`; `Err` where it is no account. Asked
    // of the accounts service (no service reads another's rows).
    fn auth_of(account: AccountNumber) -> Result<AccountNumber, String> {
        match accounts::Wrapper::call().getAccount(account) {
            Some(row) => Ok(row.authService),
            None => Err(format!("{account} is not an account")),
        }
    }

    // NOBODY CAN ACT AS an account whose auth service is the one that
    // takes no transaction. That is what is true of it, whoever made it
    // so: a decision that froze it (it then has a record here), or its
    // making. `Err` where nobody can act as `account`, or it is none.
    //
    // Asked of whoever would become a producer: such a seat is a vote
    // nobody can give, in a decision (the account sends nothing) and in
    // the producers' joint account (its auth service answers no). It
    // stops nothing: auth-none answers no and does not abort, so the
    // others carry what they carry without it. What does stop every
    // joint act is an account whose auth service ABORTS when it is
    // asked, and this check does not see that
    // (gofractally/psibase#3450).
    fn somebody_acts_as(account: AccountNumber) -> Result<(), String> {
        if auth_of(account)? == AUTH_NONE {
            return Err(format!("nobody can act as {account}"));
        }
        Ok(())
    }

    // The record of `account` as a decision froze it, if one did.
    fn frozen_by_decision(account: AccountNumber) -> Option<Frozen> {
        FrozenTable::read().get_index_pk().get(&account)
    }

    // Whether a decision may freeze `account`. Not the accounts the road
    // of a decision runs through (`as_owned`: `root`, the joint account,
    // this service's own, and the accounts service's, which is the one
    // that unfreezes): a decision that froze one of them could not be
    // undone by any other. Not an account nobody can act as already: one
    // a decision froze, or one that is so for another reason, which no
    // decision would then give back what it had. Not a producer, in
    // force or in a set that is decided and waiting: its vote is
    // counted, so it is removed first.
    fn freezable(account: AccountNumber, now: &InForce) -> Result<(), String> {
        if [ROOT, STRONG, get_service(), ACCOUNTS].contains(&account) {
            return Err(format!("{account} is not frozen by a decision"));
        }
        if auth_of(account)? == AUTH_NONE {
            return Err(match frozen_by_decision(account) {
                Some(_) => format!("{account} is frozen already"),
                None => format!("nobody can act as {account} already"),
            });
        }
        if now.names.contains(&account) || next_producers().iter().any(|p| p.name == account) {
            return Err(format!("{account} is a producer: it is removed first"));
        }
        Ok(())
    }

    // Whether a limit's value is one a decision may set: within its
    // least and its most, both allowed.
    fn within(what: &str, value: u32, (least, most): (u32, u32)) -> Result<(), String> {
        if value < least {
            Err(format!("{what} is at least {least}"))
        } else if value > most {
            Err(format!("{what} is at most {most}"))
        } else {
            Ok(())
        }
    }

    // THE ROAD TO WHAT `root` OWNS. `action` is run as its own sender, an
    // account `root` owns: this service asks Transact to run, as the
    // producers' joint account, a second `runAs` that runs `action`. The
    // first is not asked about (this service is the joint account's base
    // and its auth service); the second holds because the joint account
    // stands behind the sender through `root`. Where it does not,
    // Transact refuses, and with it the vote that would have decided the
    // change. A decided change acts outside this service's own tables by
    // this and by nothing else.
    fn as_owned(action: Action) -> Vec<u8> {
        transact::Wrapper::call().runAs(
            transact::Wrapper::pack_from(STRONG).runAs(action, vec![]),
            vec![],
        )
    }

    // MAKES a decided change. Where it cannot be made now (the set would
    // be larger than the maximum; a key is not what was registered) it
    // aborts with the reason; where a decided set has not taken over yet
    // the node refuses the set this asks for. Either way the vote that
    // would have decided it fails with it: nothing is recorded, and the
    // same vote decides it when it can be made.
    fn make(change: &Change, id: u32, now: &InForce) {
        match change {
            Change::Admit(name) => {
                let status = status_to_change();
                let mut prods = producers_to_change(&status);
                // (in a set this same block decided)
                if prods.iter().any(|p| p.name == *name) {
                    abort_message(&format!("{} is already a producer", name));
                }
                prods.push(seat_or_abort(*name, now.a_key));
                let from = pending_or_current(&status).data.clone();
                put_producers(status, from, prods, max_prods());
            }
            Change::Remove(name) => remove_producer(*name),
            Change::Set { bft, producers } => {
                // A producer in force keeps its seat: as the set this
                // same block already decided has it, where that set has
                // it (a key the producer took in this block is its key),
                // or else as it is in force. Anybody else takes the seat
                // of its registration.
                let status = get_status();
                let in_force = producers_of(&status.consensus.current.data).as_slice();
                let decided = producers_of(&pending_or_current(&status).data).as_slice();
                let seat_of = |name: &AccountNumber| {
                    let held =
                        |set: &[Producer]| set.iter().find(|seat| seat.name == *name).cloned();
                    match held(in_force) {
                        Some(seat) => held(decided).unwrap_or(seat),
                        None => seat_or_abort(*name, now.a_key),
                    }
                };
                let producers: Vec<Producer> = producers.0.iter().map(seat_of).collect();
                set_consensus(if *bft {
                    ConsensusData::BftConsensus(BftConsensus { producers })
                } else {
                    ConsensusData::CftConsensus(CftConsensus { producers })
                });
            }
            Change::MaxProducers(most) => ProdsConfigTable::read_write()
                .put(&ProdsConfig { maxProds: *most })
                .unwrap(),
            Change::SnapshotInterval(seconds) => {
                as_owned(transact::Wrapper::pack_from(transact::SERVICE).setSnapTime(*seconds));
            }
            // (Transact and the node hold each of these to their own
            // bounds again when the row is written)
            Change::MaxBlockSize(bytes) => {
                as_owned(transact::Wrapper::pack_from(transact::SERVICE).setMaxBlockSize(*bytes));
            }
            Change::MaxCallDepth(depth) => {
                as_owned(transact::Wrapper::pack_from(transact::SERVICE).setMaxCallDepth(*depth));
            }
            Change::MaxServices(count) => {
                as_owned(
                    transact::Wrapper::pack_from(transact::SERVICE)
                        .setMaxServicesPerTransaction(*count),
                );
            }
            Change::MaxUiEvents(count) => {
                as_owned(transact::Wrapper::pack_from(transact::SERVICE).setMaxUiEvents(*count));
            }
            // What is taken from the account is not kept here: the
            // accounts service keeps its own record of it, and puts it
            // back from that when the account is unfrozen.
            Change::Freeze(account) => {
                as_owned(accounts::Wrapper::pack_from(ACCOUNTS).freeze(vec![*account], None));
                // What was asked for is held to what is true after it:
                // the accounts service changes nothing of an account it
                // has a record of, and no decision ends as made that
                // left somebody acting as the account.
                if auth_of(*account) != Ok(AUTH_NONE) {
                    abort_message(&format!(
                        "{account} was not frozen: somebody still acts as it"
                    ))
                }
                FrozenTable::read_write()
                    .put(&Frozen { account: *account })
                    .unwrap();
            }
            Change::Unfreeze(account) => {
                let Some(record) = frozen_by_decision(*account) else {
                    abort_message(&format!("{account} {NO_DECISION_FROZE}"))
                };
                as_owned(accounts::Wrapper::pack_from(ACCOUNTS).unfreeze(vec![*account], None));
                if let Err(still) = somebody_acts_as(*account) {
                    abort_message(&still)
                }
                FrozenTable::read_write().remove(&record);
            }
            Change::Upgrade { release } => {
                let Some(named) = ReleaseTable::read().get_index_pk().get(release) else {
                    abort_message(NOT_NAMED)
                };
                upgrade(
                    id,
                    Some(*release),
                    named.release.label,
                    &named.release.accounts.0,
                );
            }
            Change::GoBack(result) => match back_from(*result) {
                Ok(back) => upgrade(id, None, BoundedString(String::new()), &back),
                Err(why) => abort_message(&why),
            },
        }
    }

    // Who is sent an open decision and its votes: the producers in force
    // and the candidate it would admit, and nobody else. The account a
    // `Freeze` or an `Unfreeze` names is not told before the vote
    // carries; the end of every decision is said to anybody.
    fn readers(change: &Change, now: &InForce) -> Vec<AccountNumber> {
        let mut readers = now.names.clone();
        if let Change::Admit(candidate) = change {
            if !readers.contains(candidate) {
                readers.push(*candidate);
            }
        }
        readers
    }

    // ENDS a decision as `outcome`: its record is erased (`stored`: it
    // has one), the result is written and said. The one place a finished
    // decision goes through. The counts are of the producers in force.
    fn retire(decision: &Decision, stored: bool, outcome: u8, now: &InForce) {
        if stored {
            DecisionTable::read_write().remove(decision);
        }
        let votes = tally(&now.names, now.bft, &decision.yes, &decision.no);
        let result = DecisionResult {
            id: decision.id,
            change: decision.change.clone(),
            outcome,
            yes: votes.yes.len() as u8,
            no: votes.no.len() as u8,
            block: now.block,
            at: now.at,
        };
        let results = ResultTable::read_write();
        results.put(&result).unwrap();
        // One was added, so one too many at most: the lowest number goes.
        let kept: Vec<u32> = results
            .get_index_pk()
            .iter()
            .take(MAX_RESULTS + 1)
            .map(|result| result.id)
            .collect();
        // (What an upgrade kept of the way back does not go with its
        // result: one producer ends decisions alone, by opening them
        // and taking them back. `upgrade` bounds its own rows.)
        if kept.len() > MAX_RESULTS {
            results.erase(&kept[0]);
        }
        ProducersUi::Decided {
            id: result.id,
            kind: result.change.kind(),
            change: change_bytes(&result.change),
            outcome,
            yes: result.yes,
            no: result.no,
            block: result.block,
            at: result.at,
        }
        .emit_public();
        // A named release goes with the decision for it, however that
        // ended.
        if let Change::Upgrade { release } = &decision.change {
            if let Some(named) = ReleaseTable::read().get_index_pk().get(release) {
                forget(&named);
            }
        }
    }

    // Retires decisions whose time has passed, the first to pass first,
    // and then named releases that are past theirs, the same: `most` at
    // most of both together. The work one action does for those before
    // it.
    fn retire_expired(most: usize, now: &InForce) {
        let mut left = most;
        while left > 0 {
            let Some(decision) = DecisionTable::read()
                .get_index_by_expiry()
                .range(..=(now.at, u32::MAX))
                .next()
            else {
                break;
            };
            retire(&decision, true, EXPIRED, now);
            left -= 1;
        }
        let past: Vec<NamedRelease> = ReleaseTable::read()
            .get_index_by_until()
            .range(..=(now.at, [0xff; 32]))
            .take(left)
            .collect();
        for named in &past {
            forget(named);
        }
    }

    // COUNTS a decision's votes against the producers in force and does
    // what follows: the change is made, or the decision is closed because
    // it can no longer carry or its change is no longer possible, or it
    // stays open (and its record loses the votes of accounts that are
    // producers no more). `stored`: it has a record.
    fn count(mut decision: Decision, stored: bool, now: &InForce) {
        if applicable(&decision.change, now).is_err() {
            return retire(&decision, stored, VOID, now);
        }
        let votes = tally(&now.names, now.bft, &decision.yes, &decision.no);
        if votes.carried() {
            make(&decision.change, decision.id, now);
            retire(&decision, stored, APPLIED, now);
        } else if votes.cannot_carry() {
            retire(&decision, stored, REFUSED, now);
        } else {
            decision.yes = votes.yes;
            decision.no = votes.no;
            DecisionTable::read_write().put(&decision).unwrap();
            // Opened here, for a release: that is not past its time
            // while the decision is open. Said to anybody, once, with
            // the release's id and nothing of the decision: anybody
            // reads how long a release stays named, and the decision's
            // own events go to the producers.
            if let (false, Change::Upgrade { release }) = (stored, &decision.change) {
                let table = ReleaseTable::read_write();
                if let Some(mut named) = table.get_index_pk().get(release) {
                    named.until = NEVER;
                    table.put(&named).unwrap();
                    ProducersUi::ReleaseHeld { id: *release }.emit_public();
                }
            }
        }
    }

    // `voter`'s vote on a decision that is open: recorded and said,
    // unless it is the vote the account already has there, of which
    // nothing is written or said. The decision is counted either way: no
    // action runs when a set takes over, so a decision may have the votes
    // it needs of a smaller set and still be open, and then any producer
    // in force that asks again finds it decided.
    fn cast(mut decision: Decision, voter: AccountNumber, vote: u8, now: &InForce) {
        let held = if decision.yes.contains(&voter) {
            YES
        } else if decision.no.contains(&voter) {
            NO
        } else {
            NONE
        };
        if held != vote {
            decision.yes.retain(|account| *account != voter);
            decision.no.retain(|account| *account != voter);
            let list = match vote {
                YES => Some(&mut decision.yes),
                NO => Some(&mut decision.no),
                _ => None,
            };
            if let Some(list) = list {
                let at = list.partition_point(|account| account.value < voter.value);
                list.insert(at, voter);
            }
            ProducersUi::Voted {
                id: decision.id,
                voter,
                vote,
            }
            .emit(&readers(&decision.change, now));
        }
        count(decision, true, now);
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
    /// takes the named release with it (a named release is erased when
    /// its decision ends), so the one opened here has nothing to decide
    /// and ends as void in this same action. The release is named again
    /// first.
    ///
    /// The sender is a producer in force. Refused, with the reason, where
    /// the change cannot be decided as things stand, where 32 decisions
    /// are open, and where the sender's yes decides it and it cannot be
    /// made now.
    #[action]
    fn propose(change: Change) -> u32 {
        let sender = get_sender();
        let now = in_force();
        check(now.names.contains(&sender), NOT_A_PRODUCER);
        if let Err(why) = applicable(&change, &now) {
            abort_message(&why);
        }

        let table = DecisionTable::read_write();
        let mut budget = MAX_RETIRED_PER_ACTION;
        let mut open = table.get_index_by_change().get(&change.key());
        // One that is past its time is not open: it is retired here.
        if open.as_ref().is_some_and(|old| old.expires <= now.at) {
            retire(&open.take().unwrap(), true, EXPIRED, &now);
            budget -= 1;
        }
        retire_expired(budget, &now);
        if let Some(open) = open {
            check(
                open.change == change,
                "another open decision has the key of this change",
            );
            let id = open.id;
            cast(open, sender, YES, &now);
            return id;
        }

        if table.get_index_pk().iter().take(MAX_OPEN).count() >= MAX_OPEN {
            abort_message(&format!("{MAX_OPEN} decisions are open"));
        }
        let ids = NextIdTable::read_write();
        let id = ids.get_index_pk().get(&()).map_or(1, |next| next.id);
        let Some(next) = id.checked_add(1) else {
            abort_message("no number is left for a decision")
        };
        ids.put(&NextId { id: next }).unwrap();
        let (kind, subject) = change.key();
        let decision = Decision {
            id,
            change,
            proposer: sender,
            proposed: now.at,
            expires: now.at.saturating_add(LIFETIME),
            yes: vec![sender],
            no: vec![],
            kind,
            subject,
        };
        ProducersUi::Proposed {
            id,
            kind,
            change: change_bytes(&decision.change),
            proposer: sender,
            proposed: decision.proposed,
            expires: decision.expires,
        }
        .emit(&readers(&decision.change, &now));
        count(decision, false, &now);
        id
    }

    /// The sender's vote on decision `id`: `producers_core::YES`, `NO`,
    /// or `NONE` to take its vote back. The vote it already has there
    /// is not cast again. The votes are then counted, of the producers
    /// in force now, whether or not a vote changed: the yes that reaches
    /// the number needed makes the change in this transaction, and is
    /// refused whole, with the reason, where the change cannot be made
    /// now.
    ///
    /// The sender is a producer in force. A decision past its time is
    /// retired as expired by this, and the vote counts for nothing.
    #[action]
    fn vote(id: u32, vote: u8) {
        let sender = get_sender();
        let now = in_force();
        check(now.names.contains(&sender), NOT_A_PRODUCER);
        check(
            vote == NONE || vote == YES || vote == NO,
            "a vote is 0 (none), 1 (yes) or 2 (no)",
        );
        let Some(decision) = DecisionTable::read().get_index_pk().get(&id) else {
            abort_message(NO_SUCH_DECISION)
        };
        if decision.expires <= now.at {
            retire(&decision, true, EXPIRED, &now);
            retire_expired(MAX_RETIRED_PER_ACTION - 1, &now);
            return;
        }
        retire_expired(MAX_RETIRED_PER_ACTION, &now);
        cast(decision, sender, vote, &now);
    }

    /// Takes decision `id` back: it ends as withdrawn. By its proposer,
    /// whether or not it is still a producer.
    #[action]
    fn withdraw(id: u32) {
        let Some(decision) = DecisionTable::read().get_index_pk().get(&id) else {
            abort_message(NO_SUCH_DECISION)
        };
        check(
            get_sender() == decision.proposer,
            "only its proposer takes a decision back",
        );
        retire(&decision, true, WITHDRAWN, &in_force());
    }

    /// The sender, a producer in force, takes the block key it has
    /// registered (`regCandidate`, with the proof that it holds it) in
    /// place of its key in force: alone, with nobody's vote. The set
    /// with that key in the sender's seat is pending from this block,
    /// as a set the producers decided is, and is held to the same
    /// checks. In all else it is the set this block has decided
    /// already, where it has decided one, and otherwise the set in
    /// force.
    ///
    /// Refused: where the sender's registration has no proven key, or
    /// its key is the key in force; within
    /// `producers_core::OWN_KEY_INTERVAL` seconds of the last key the
    /// sender took (its first waits for none); and, by the node, while
    /// a change of consensus is pending (that rule is the node's, and
    /// is written there alone: the set is asked for and the node
    /// refuses it).
    #[action]
    fn takeKey() {
        let sender = get_sender();
        let status = status_to_change();
        let (block, at) = (status.current.blockNum, status.current.time.ticks());
        let in_force = producers_of(&status.consensus.current.data);
        let Some(key_in_force) = in_force
            .iter()
            .find(|seat| seat.name == sender)
            .map(|seat| seat.auth.clone())
        else {
            abort_message(NOT_IN_FORCE)
        };
        let mut seats = producers_to_change(&status);
        let registered = CandidateInfoTable::read().get_index_pk().get(&sender);
        let Some(claim) = registered
            .filter(|candidate| candidate.proven)
            .map(|candidate| candidate.claim)
        else {
            abort_message(&format!("{} has registered no key with its proof", sender))
        };
        if claim == key_in_force {
            abort_message(&format!(
                "the key {} has registered is the key in force",
                sender
            ));
        }
        let taken = OwnKeyTable::read_write();
        if let Some(last) = taken.get_index_pk().get(&sender) {
            if u64::from(at) < u64::from(last.at) + u64::from(OWN_KEY_INTERVAL) {
                abort_message(&format!(
                    "{} takes a key of its own at most once a day",
                    sender
                ));
            }
        }
        // Its seat in the set this change starts from: the set in force,
        // or the one this same block already decided.
        let Some(seat) = seats.iter_mut().find(|seat| seat.name == sender) else {
            abort_message(&format!(
                "{} has no seat in the set this block decided",
                sender
            ))
        };
        seat.auth = claim.clone();
        let from = pending_or_current(&status).data.clone();
        put_producers(status, from, seats, max_prods());
        taken
            .put(&OwnKey {
                account: sender,
                at,
            })
            .unwrap();
        ProducersUi::KeyTaken {
            account: sender,
            keyVerifier: claim.verifier,
            keyId: key_id(&claim),
            block,
        }
        .emit_public();
    }

    /// What the sender says of the node it offers or runs: alone, with
    /// nobody's vote, and held to nothing but its form
    /// (`producers_core::Card::refused`). It replaces what the sender
    /// said before, whole, and is said whole; the same card again
    /// writes and says nothing. The card that says nothing
    /// (`Card::says_nothing`) leaves the sender with none. A card goes
    /// with its account's registration (`unregCand`).
    ///
    /// The sender is an account that has registered a node
    /// (`regCandidate`), a producer or not.
    #[action]
    fn setCard(card: Card) {
        let sender = get_sender();
        check(
            CandidateInfoTable::read()
                .get_index_pk()
                .get(&sender)
                .is_some(),
            NO_REGISTRATION,
        );
        if let Some(why) = card.refused() {
            abort_message(why)
        }
        let table = CardTable::read_write();
        let held = table.get_index_pk().get(&sender);
        if card.says_nothing() {
            if held.is_some() {
                table.erase(&sender);
                ProducersUi::CardGone { account: sender }.emit_public();
            }
            return;
        }
        if held.is_some_and(|row| row.card == card) {
            return;
        }
        table
            .put(&CardRow {
                account: sender,
                card: card.clone(),
            })
            .unwrap();
        ProducersUi::CardSet {
            account: sender,
            card,
        }
        .emit_public();
    }

    // ------------------------------------------------------------------
    // Releases.

    // Whether a decision reaches `account`: `root` owns it now, which is
    // the road of `as_owned`. `Err` says what is true of it otherwise.
    fn reached(account: AccountNumber) -> Result<(), String> {
        // (3: its owner may act as the account. `auth-delg` answers that
        // of an account that is on it and has this owner, in one call.)
        if auth_delegate::Wrapper::call().mayAct(account, ROOT) == 3 {
            return Ok(());
        }
        somebody_acts_as(account)?;
        Err(format!("{account} is not owned by root"))
    }

    // Whether what a release says of one account can be made as things
    // stand: a decision reaches the account, and each account whose code
    // it sets is one (no decision makes an account) and is not the
    // producers' joint account, which is a numbered sub-account of this
    // service's.
    fn takes(of: &AccountRelease) -> Result<(), String> {
        reached(of.account)?;
        for file in &of.code.0 {
            let target = app_folder::code_account(of.account, file.sub);
            if target == STRONG {
                return Err(format!(
                    "{target} is the producers' joint account: it runs no code"
                ));
            }
            if file.sub != 0 && !accounts::Wrapper::call().exists(target) {
                return Err(format!("{target} is not an account"));
            }
        }
        Ok(())
    }

    // The named release `named` goes, and that is said.
    fn forget(named: &NamedRelease) {
        ReleaseTable::read_write().remove(named);
        ProducersUi::ReleaseGone { id: named.id }.emit_public();
    }

    // THE PLACE OF A RELEASE FOLDER IN ITS ACCOUNT'S FILES: `/r-` and
    // twelve signs of the folder's own id (the signs a key is shown in).
    // The same folder has the same place whichever release names it.
    fn place(folder: &Checksum256) -> String {
        let signs = fingerprint(folder);
        format!("/r-{}", core::str::from_utf8(&signs).unwrap())
    }

    // Whether `account` runs the code of this hash.
    fn runs(account: AccountNumber, hash: &Checksum256) -> bool {
        code_row(account).is_some_and(|row| row.codeHash == *hash)
    }

    // WHAT GOING BACK FROM UPGRADE `result` MAKES: for each account that
    // upgrade moved, what the account ran before it. `Err`, with the
    // reason, where that upgrade is not kept (it was none, or
    // `MAX_UPGRADES` were made after it), where one of its accounts ran
    // nothing a decision had made (every account returns, or none), and
    // where an account no longer keeps the folder it ran then (a later
    // upgrade took it out of its files).
    fn back_from(result: u32) -> Result<Vec<AccountRelease>, String> {
        let Some(then) = UpgradeTable::read().get_index_pk().get(&result) else {
            return Err(NO_SUCH_UPGRADE.into());
        };
        let running = RunningTable::read();
        let mut back = Vec::new();
        for before in then.before {
            let account = before.account;
            let Some(was) = before.was else {
                return Err(format!("{account} has nothing to go back to"));
            };
            let kept = running
                .get_index_pk()
                .get(&account)
                .is_some_and(|now| now.folder == was.folder || now.before == Some(was.folder));
            if !kept {
                return Err(format!(
                    "{account} no longer keeps the folder it ran before"
                ));
            }
            back.push(was);
        }
        Ok(back)
    }

    // MAKES AN UPGRADE: every account of `accounts` runs what is said of
    // it, in their order, or (where any call is refused) none does.
    // `result` is the number of the decision; `release` and `label` are
    // of the release that is made (none: a going back). What each
    // account ran before is kept under `result`.
    //
    // Asked again before any call, since things may have changed since
    // the release was named: that a decision reaches each account
    // (`takes`), and that no service that checks signatures gets other
    // code while a new set of producers waits. SetCode refuses that
    // itself; it is said here first, in words that name the service.
    // The vote that would have carried the upgrade is refused with it,
    // so the decision stays open with the votes it had, and the same
    // vote carries it once the set is in force. (Not asked each time
    // the votes are counted: a set that waits a few blocks would end
    // the decision as void.)
    fn upgrade(
        result: u32,
        release: Option<Checksum256>,
        label: BoundedString<MAX_LABEL>,
        accounts: &[AccountRelease],
    ) {
        let status = get_status();
        let waits = status
            .consensus
            .next
            .as_ref()
            .is_some_and(|next| next.blockNum != status.current.blockNum);
        for of in accounts {
            if let Err(why) = takes(of) {
                abort_message(&why)
            }
            for file in &of.code.0 {
                let target = app_folder::code_account(of.account, file.sub);
                let checks = |row: CodeRow| row.flags & CodeRow::IS_VERIFY != 0;
                if waits && !runs(target, &file.hash) && code_row(target).is_some_and(checks) {
                    abort_message(&format!(
                        "a new set of producers is waiting: the upgrade of {target} is made once it is in force"
                    ));
                }
            }
        }
        let table = RunningTable::read_write();
        let mut before = Vec::new();
        for of in accounts {
            let running = table.get_index_pk().get(&of.account);
            let kept = run(of, running.as_ref());
            table
                .put(&Running {
                    account: of.account,
                    folder: of.folder,
                    code: of.code.clone(),
                    before: kept,
                })
                .unwrap();
            before.push(Before {
                account: of.account,
                was: running.map(|running| AccountRelease {
                    account: running.account,
                    folder: running.folder,
                    code: running.code,
                }),
            });
        }
        let upgrades = UpgradeTable::read_write();
        upgrades
            .put(&Upgraded {
                result,
                release,
                label,
                before,
            })
            .unwrap();
        // One was added, so one too many at most: the lowest number goes.
        // (An account keeps two release folders, so there is no going
        // back from an upgrade once its accounts were upgraded twice
        // more: the rows that go are of no use to anybody.)
        let kept: Vec<u32> = upgrades
            .get_index_pk()
            .iter()
            .take(MAX_UPGRADES + 1)
            .map(|upgrade| upgrade.result)
            .collect();
        if kept.len() > MAX_UPGRADES {
            upgrades.erase(&kept[0]);
        }
    }

    // MAKES WHAT A RELEASE SAYS OF ONE ACCOUNT, each call as that account
    // (`as_owned`), as the account's own deploy of a folder does it:
    // the folder is given its place in the account's files; the account
    // consents to exactly the code named, for itself or its sub-account,
    // where that is not the code it runs (the store sets none then, and
    // a consent would be left over); the store deploys the folder (it
    // sets the code, which SetCode takes only under that consent); the
    // folder is published as the account's pages. Then the code each
    // account runs is held to the hash named: where the folder's file is
    // other code that the account runs already, nothing was set and
    // nothing was refused.
    //
    // `running`: what the account runs by an earlier decision. Returns
    // the folder the account ran before this one and still keeps; the
    // one before that is taken out of its files here.
    fn run(of: &AccountRelease, running: Option<&Running>) -> Option<Checksum256> {
        let account = of.account;
        let path = place(&of.folder);
        as_owned(
            ipfs::Wrapper::pack_from(account)
                .setPath(path.clone(), Cid::node(of.folder).to_string()),
        );
        let mut files = Vec::new();
        for file in &of.code.0 {
            let target = app_folder::code_account(account, file.sub);
            if !runs(target, &file.hash) {
                as_owned(setcode::Wrapper::pack_from(account).authCode(target, file.hash, 0, 0));
            }
            files.push(ipfs::CodeFile {
                sub: file.sub,
                name: file.name.0.clone(),
            });
        }
        as_owned(ipfs::Wrapper::pack_from(account).deploy(path, files, true));
        for file in &of.code.0 {
            let target = app_folder::code_account(account, file.sub);
            if !runs(target, &file.hash) {
                abort_message(&format!(
                    "the folder named for {account} does not hold the code named for {target}"
                ));
            }
        }
        as_owned(setcode::Wrapper::pack_from(account).setEntry(account, SITE_KIND, of.folder));
        // (anyone's to send: it takes the account's name and no more)
        ipfs::Wrapper::call().followEntry(account);

        let Some(running) = running else {
            return None;
        };
        // The same folder again: the two the account keeps are as they
        // were.
        if running.folder == of.folder {
            return running.before;
        }
        // AN ACCOUNT KEEPS TWO: this one and the one it ran until now.
        // The one before that goes (unless it is this one, come back).
        //
        // Where the account's own act took it out already, the upgrade
        // is refused until the account has put the same folder at the
        // same path again. The store says of a path that names nothing
        // only that; so it is asked first by a deploy of no code file
        // from that path, which changes nothing where the folder is
        // there, and is refused where it is not in words that name the
        // account and the path: what there is to put back.
        if let Some(older) = running.before.filter(|older| *older != of.folder) {
            let path = place(&older);
            as_owned(ipfs::Wrapper::pack_from(account).deploy(path.clone(), vec![], false));
            as_owned(ipfs::Wrapper::pack_from(account).unpin(path));
        }
        Some(running.folder)
    }

    /// Names a release, so that it can be decided (`Change::Upgrade`),
    /// and returns its id (`Release::id`: the SHA-256 of its packing).
    /// Nothing runs it yet. A release that is named already (the same
    /// bytes) is the same release: nothing is written or said; but one
    /// that is past its time is named anew, by this sender and from now.
    ///
    /// The sender is a producer in force. Refused, with the reason: what
    /// is no release (`Release::refused`); an account of it that `root`
    /// does not own, so that no decision reaches it; a code file for an
    /// account that is none, or for the producers' joint account; a
    /// folder of it the file store does not have whole; and where
    /// `MAX_NAMED` releases are named.
    ///
    /// A named release is erased when the decision for it ends, however
    /// it ends. With no decision open for it, it is past its time
    /// `LIFETIME` after it was named: no decision is opened for it then,
    /// and the actions that come after erase it (`retire_expired`).
    #[action]
    fn nameRelease(release: Release) -> Checksum256 {
        let sender = get_sender();
        let now = in_force();
        check(now.names.contains(&sender), NOT_A_PRODUCER_TO_NAME);
        if let Some(why) = release.refused() {
            abort_message(why)
        }
        retire_expired(MAX_RETIRED_PER_ACTION, &now);
        let id = release.id();
        let table = ReleaseTable::read_write();
        let held = table.get_index_pk().get(&id);
        if held.as_ref().is_some_and(|named| named.until > now.at) {
            return id;
        }
        for of in &release.accounts.0 {
            if let Err(why) = takes(of) {
                abort_message(&why)
            }
        }
        // Every folder it names is one the file store has whole: its
        // own, then each account's, asked in one call.
        let text = |folder: &Checksum256| Cid::node(*folder).to_string();
        let mut folders = vec![text(&release.folder)];
        folders.extend(release.accounts.0.iter().map(|of| text(&of.folder)));
        let stored = ipfs::Wrapper::call().stat(folders);
        for (at, stat) in stored.iter().enumerate() {
            // (1: a folder)
            if !stat.as_ref().is_some_and(|stat| stat.kind == 1) {
                let whose = match at.checked_sub(1) {
                    Some(at) => {
                        format!("the folder named for {}", release.accounts.0[at].account)
                    }
                    None => "the release's own folder".into(),
                };
                abort_message(&format!("{whose} is not one the file store has whole"));
            }
        }
        // (one that is past its time has its record already)
        if held.is_none() && table.get_index_pk().iter().take(MAX_NAMED).count() >= MAX_NAMED {
            abort_message(&format!(
                "{MAX_NAMED} releases are named: one is decided, or its week passes, first"
            ));
        }
        let label = release.label.clone();
        table
            .put(&NamedRelease {
                id,
                release,
                by: sender,
                named: now.at,
                until: now.at.saturating_add(LIFETIME),
            })
            .unwrap();
        ProducersUi::ReleaseNamed {
            id,
            label,
            by: sender,
            named: now.at,
        }
        .emit_public();
        id
    }

    #[action]
    fn getCandidate(account: AccountNumber) -> Option<CandidateInfo> {
        CandidateInfoTable::read().get_index_pk().get(&account)
    }

    fn producer_names() -> Vec<AccountNumber> {
        current_producers().into_iter().map(|p| p.name).collect()
    }

    #[action]
    fn getProducers() -> Vec<AccountNumber> {
        producer_names()
    }

    #[action]
    fn getMaxProds() -> u8 {
        max_prods()
    }

    fn threshold(account: AccountNumber) -> u32 {
        check(account == STRONG, "Invalid account");
        threshold_of(&get_status().consensus.current.data) as u32
    }

    fn anti_threshold(account: AccountNumber) -> u32 {
        let producers = current_producers().len() as u32;
        producers.wrapping_sub(threshold(account)).wrapping_add(1)
    }

    #[action]
    fn getThreshold(account: AccountNumber) -> u32 {
        threshold(account)
    }

    #[action]
    fn antiThreshold(account: AccountNumber) -> u32 {
        anti_threshold(account)
    }

    // Whether checkAuthSys is asking the producers' accounts. The question
    // can come back to this service (a producer's account whose authority
    // ends at the producers): it is answered "no" while this is set.
    static mut ASKING_PRODUCERS: bool = false;

    // The producers' authority over a transaction is proven by the
    // producers' ACCOUNTS (gofractally/psibase#2536). Each producer of the
    // consensus in force is asked through its own account's auth service,
    // with the transaction's claims, as transact asks the auth service of
    // any sender; those that say yes are counted against the threshold of
    // `sender` (the producers' joint account).
    //
    // - A key that signs blocks signs nothing else: a producer's claim
    //   (`Producer::auth`) is not looked at, and neither is its absence
    //   (gofractally/psibase#2538).
    // - A producer whose name is no account's is not counted.
    // - Asking stops when the threshold is met.
    // - Asked while it is asking (a producer's account that is itself the
    //   producers'), this service says no. Any other chain of accounts
    //   that does not end is cut by the chain's limit of nested calls.
    // - A change of the producers that is pending changes nothing here.
    // - What a node's gateway tells is passed on to each producer's
    //   service unchanged: the bit of `flags`, and `signedIn`, whose
    //   sign-in the request carries. So at a gateway a producer whose
    //   account is left to its host is counted under its own sign-in and
    //   no other; in a block it is counted as before.
    //
    // While the chain has no producers (its first block) nothing is needed.
    #[action]
    fn checkAuthSys(
        flags: u32,
        sender: AccountNumber,
        action: ServiceMethod,
        claims: Vec<Claim>,
        signedIn: Option<AccountNumber>,
    ) -> bool {
        if unsafe { ASKING_PRODUCERS } {
            return false;
        }

        let producers = current_producers();
        if producers.is_empty() {
            return true;
        }
        let needed = threshold(sender) as usize;

        unsafe { ASKING_PRODUCERS = true };
        let mut agreeing = 0;
        {
            let _reentry = recurse();
            for prod in &producers {
                let Some(account) = accounts::Wrapper::call().getAccount(prod.name) else {
                    continue;
                };
                if AuthWrapper::call_to(account.authService).checkAuthSys(
                    flags,
                    prod.name,
                    action.clone(),
                    claims.clone(),
                    signedIn,
                ) {
                    agreeing += 1;
                    if agreeing >= needed {
                        break;
                    }
                }
            }
        }
        unsafe { ASKING_PRODUCERS = false };
        agreeing >= needed
    }

    #[action]
    fn canAuthUserSys(user: AccountNumber) {
        check(user == STRONG, "Can only authorize predefined accounts");
    }

    #[action]
    fn getDlgsSys(sender: AccountNumber) -> Vec<AccountNumber> {
        producer_names()
    }

    #[action]
    fn isAuthSys(sender: AccountNumber, authorizers: Vec<AccountNumber>) -> bool {
        let producers = producer_names();
        let needed = if producers.is_empty() {
            0
        } else {
            threshold(sender) as usize
        };
        count_overlapping(&producers, &authorizers) >= needed
    }

    #[action]
    fn isRejectSys(sender: AccountNumber, rejecters: Vec<AccountNumber>) -> bool {
        let producers = producer_names();
        if producers.is_empty() {
            return false;
        }
        count_overlapping(&producers, &rejecters) >= anti_threshold(sender) as usize
    }
}

#[cfg(test)]
mod release_fixture;
#[cfg(test)]
mod tests;

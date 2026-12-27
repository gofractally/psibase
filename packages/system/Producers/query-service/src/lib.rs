//! `producers+1`: what a page or a script reads of the producers
//! (gofractally/psibase#2484): the set in force and the one that is
//! decided and has not taken over, the candidates, the producers' open
//! decisions and how the last ones ended; the releases that are named,
//! the upgrades that were made and what each account runs by them; the
//! settings a decision changes, with their bounds; what an account says
//! of its node; the accounts a decision froze.
//!
//! One GraphQL schema, served as pql and nothing else
//! (`psibase::serve_pql`: `POST /pql`, `GET /pql-schema`).
//!
//! WHO IS ANSWERED (default deny; a refusal is the field's error):
//!
//! - Nobody is answered nothing: a request with no signed-in account,
//!   and a request another app's page passes on, are refused every field.
//! - `network`, `candidate`, `candidates`, `results`, `release`,
//!   `releases`, `upgrade`, `running`, `settings`, `card`, `frozen`: any
//!   account that is signed in.
//! - `decisions`: a producer IN FORCE. `decision(id)`: a producer in
//!   force, and the candidate the decision would admit. Anybody else is
//!   refused in the same words whether or not the number is open: the
//!   refusal tells nothing of what is open.
//! - `me`: the account that asks, about itself.
//!
//! WHAT IS COUNTED IS COUNTED BY THE SERVICE'S OWN FUNCTION. A decision's
//! `yes`, `no` and `needed` are `producers_service::tally` of the
//! record's votes against the producers in force at the answer, as the
//! service counts them at the next vote; the record's own lists (which
//! may still hold the vote of an account that has left) are not answered.
//!
//! The set in force is the status record's `consensus.current`; the
//! pending one its `consensus.next`. Nothing here reads the pending set
//! as the one in force.
//!
//! Accounts are accounts, times are block times in seconds, and a key
//! and its id are bytes: nothing is answered as hex text.
//!
//! THE KINDS OF CHANGE ARE NOT A CLOSED SET. A decision and a result
//! carry the number of their change's kind (`kind`) beside the change
//! itself, so a reader built before a kind was added can still say "a
//! change of kind 7" of a row whose `change` it has no words for, and
//! shows the row all the same.
#![allow(non_snake_case)]

#[psibase::service(name = "producers+1", query = "Query")]
mod service {
    use producers_core::{
        max_producers_bounds, ui_event_bounds, AccountRelease, Card, Change, CodeOf, BLOCK_SIZE,
        CALL_DEPTH, OWN_KEY_INTERVAL, SERVICES,
    };
    use producers_service::tables::{
        CandidateInfo, CandidateInfoTable, CardTable, DecisionTable, FrozenTable, OwnKeyTable,
        ProdsConfigTable, ReleaseTable, ResultTable, RunningTable, UpgradeTable,
    };
    use producers_service::{key_id, most_producers, needed, tally, NEVER};
    use psibase::services::http_server;
    use psibase::*;

    const PRODUCERS: AccountNumber = producers_service::SERVICE;
    const SIGN_IN: &str = "not authorized: sign in to read the producers";
    const FOR_PRODUCERS: &str = "not authorized: for the producers";
    /// The most candidates one page answers.
    const MAX_PAGE: u32 = 100;
    /// The most open decisions, and the most results, the service keeps.
    const MAX_ROWS: usize = 32;

    type Answer<T> = Result<T, String>;

    /// What an account says of the node it offers or runs. It is what
    /// the account says: nothing of it is checked against anything.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    #[graphql(name = "Card")]
    struct CardView {
        /// The address other nodes connect to.
        peer: String,
        /// Who runs the node.
        operator: String,
        /// The country it runs in: two capital letters. Empty: not said.
        country: String,
        /// Its operator's own web site.
        site: String,
        /// How its operator is reached.
        contact: String,
        /// The node software it runs: the three numbers of its version.
        /// Three zeros: not said.
        software: Vec<u32>,
    }

    /// A producer's seat: the account, and the key its node signs its
    /// blocks with.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct Seat {
        /// The producer's account. It votes by this account, not by the
        /// key.
        account: AccountNumber,
        /// The service that checks the key's signatures. The account
        /// with no name (number 0) for a seat with no key.
        keyService: AccountNumber,
        /// The key's id: the SHA-256 of its packed claim, the id the
        /// service's events carry for the key.
        keyId: Vec<u8>,
        /// The key, as the service that checks it takes it. Empty for a
        /// seat with no key.
        key: Vec<u8>,
        /// What the account says of its node, if it has said anything.
        card: Option<CardView>,
    }

    /// A set of producers that is decided and has not taken over. It
    /// takes over when the block it is pending from is final; until then
    /// it changes nothing.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct Pending {
        /// The block that decided it.
        sinceBlock: u32,
        /// Its form of consensus: BFT, or else CFT.
        bft: bool,
        /// Its producers, in their order.
        producers: Vec<Seat>,
    }

    /// The producers of the network as they are now.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct Network {
        /// The form of consensus in force: BFT, or else CFT.
        bft: bool,
        /// How many of the producers in force must say yes for a change
        /// to be made.
        needed: u32,
        /// The most producers a set may name.
        maxProducers: u32,
        /// The producers in force, in their order.
        producers: Vec<Seat>,
        /// The set that is decided and has not taken over, if there is
        /// one.
        pending: Option<Pending>,
    }

    /// An account that has registered to produce blocks.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct Candidate {
        /// The candidate's account.
        account: AccountNumber,
        /// The address of its node.
        endpoint: String,
        /// The service that checks its key's signatures. The account
        /// with no name (number 0) for a candidate with no key.
        keyService: AccountNumber,
        /// The key's id: the SHA-256 of its packed claim, the id the
        /// service's events carry for the key.
        keyId: Vec<u8>,
        /// The key, as the service that checks it takes it. Empty for a
        /// candidate with no key.
        key: Vec<u8>,
        /// It has shown that its node holds the key.
        proven: bool,
        /// It has registered a key for finality by one aggregated
        /// signature.
        finality: bool,
        /// It is a producer in force.
        producer: bool,
        /// What the account says of its node, if it has said anything.
        card: Option<CardView>,
    }

    /// One page of the candidates.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct CandidatePage {
        /// The candidates of the page, in the order of their accounts'
        /// numbers.
        candidates: Vec<Candidate>,
        /// The account to give as `after` for the next page. None: these
        /// were the last.
        next: Option<AccountNumber>,
    }

    /// A registered candidate joins the producers, with the key it has
    /// registered.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct Admit {
        /// The candidate.
        account: AccountNumber,
    }

    /// A producer leaves.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct Remove {
        /// The producer.
        account: AccountNumber,
    }

    /// The whole set and the form of consensus. A producer in force
    /// keeps the key in force; a candidate takes the key it has
    /// registered.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct Set {
        /// BFT, or else CFT.
        bft: bool,
        /// The producers, in their order.
        producers: Vec<AccountNumber>,
    }

    /// The most producers a set may name.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct MaxProducers {
        /// The new maximum.
        most: u32,
    }

    /// The time between snapshots.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct SnapshotInterval {
        /// In seconds; 0: no snapshots.
        seconds: u32,
    }

    /// Every account of a named release runs the code and shows the
    /// pages the release names for it.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct Upgrade {
        /// The release's id: the SHA-256 of what it says.
        release: Vec<u8>,
    }

    /// Every account of an applied upgrade goes back to what it ran
    /// before.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct GoBack {
        /// The number of the upgrade's result.
        result: u32,
    }

    /// The most bytes of a block.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct MaxBlockSize {
        bytes: u32,
    }

    /// How deep one service may call into another.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct MaxCallDepth {
        depth: u32,
    }

    /// The most services one transaction may call.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct MaxServices {
        services: u32,
    }

    /// The most UI events one block may emit.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct MaxUiEvents {
        events: u32,
    }

    /// An account is frozen.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct Freeze {
        account: AccountNumber,
    }

    /// A frozen account is unfrozen.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct Unfreeze {
        account: AccountNumber,
    }

    /// One kind of change the producers decide.
    #[derive(Debug, Clone, psio::GraphqlUnion)]
    #[graphql(name = "Change")]
    enum ChangeView {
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
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct Decision {
        /// Its number.
        id: u32,
        /// The number of the kind of its change (0: admit, 1: remove,
        /// 2: set, 3: the most producers, 4: the time between snapshots;
        /// more kinds may follow). What a reader that does not know the
        /// kind shows of the change.
        kind: u32,
        /// The change it decides.
        change: ChangeView,
        /// The producer that opened it.
        proposer: AccountNumber,
        /// When it was opened: the block's time, in seconds.
        proposed: u32,
        /// It is open while the block's time is before this, in seconds.
        expires: u32,
        /// The producers in force that said yes.
        yes: Vec<AccountNumber>,
        /// The producers in force that said no.
        no: Vec<AccountNumber>,
        /// How many yes make the change, of the producers in force.
        needed: u32,
    }

    /// How a decision ended.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    #[graphql(name = "Result")]
    struct Ended {
        /// Its number.
        id: u32,
        /// The number of the kind of its change, as a decision has it.
        kind: u32,
        /// The change it decided.
        change: ChangeView,
        /// 1: the change was made. 2: refused (too many said no for it
        /// ever to carry). 3: expired. 4: its proposer took it back.
        /// 5: void (its change stopped being possible).
        outcome: u32,
        /// How many of the producers then in force had said yes.
        yes: u32,
        /// How many of the producers then in force had said no.
        no: u32,
        /// The block it ended in. A change of the producers that was
        /// made is pending from this block.
        block: u32,
        /// That block's time, in seconds.
        at: u32,
    }

    /// One code file a release sets: the file `name` of the account's
    /// folder is the code of the account (`sub` 0) or of its numbered
    /// sub-account, and `hash` is what that account then runs.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct CodeFile {
        sub: u32,
        name: String,
        hash: Vec<u8>,
    }

    /// What a release says of one account: the folder it runs (its
    /// pages and its code), and each code file of it with its hash.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    #[graphql(name = "AccountRelease")]
    struct AccountView {
        account: AccountNumber,
        /// The digest of the folder's content id.
        folder: Vec<u8>,
        code: Vec<CodeFile>,
    }

    /// A release that is named: what a decision to upgrade is for.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    #[graphql(name = "Release")]
    struct ReleaseView {
        /// Its id: the SHA-256 of what it says. A vote for it is for
        /// exactly this.
        id: Vec<u8>,
        /// The folder it was published as (the digest of its content
        /// id): where anybody reads all of it.
        folder: Vec<u8>,
        /// What its publisher calls it.
        label: String,
        /// The node software it says it needs: the three numbers of a
        /// version.
        node: Option<Vec<u32>>,
        /// Its accounts, in the order of their numbers.
        accounts: Vec<AccountView>,
        /// The producer that named it.
        by: AccountNumber,
        /// When it was named: the block's time, in seconds.
        named: u32,
        /// It is past, and named again before it is decided, once the
        /// block's time reaches this, in seconds. None: a decision for
        /// it is open, and it stays while that is.
        until: Option<u32>,
    }

    /// What one account ran before an upgrade.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct Before {
        account: AccountNumber,
        /// What the upgrade made before it said of the account. None:
        /// no decision had made anything for it, and there is nothing
        /// to go back to.
        was: Option<AccountView>,
    }

    /// An upgrade that was made, by the number of its decision.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct UpgradeMade {
        /// The number of its decision.
        result: u32,
        /// The id of the release it made. None: it was a going back.
        release: Option<Vec<u8>>,
        /// That release's label. Empty for a going back.
        label: String,
        /// For each account it moved, in their order, what the account
        /// ran before: what a going back from it returns to.
        before: Vec<Before>,
    }

    /// What an account runs by a decision.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct Running {
        account: AccountNumber,
        /// The folder it runs (the digest of its content id).
        folder: Vec<u8>,
        code: Vec<CodeFile>,
        /// The folder it ran before that, which its files still keep.
        before: Option<Vec<u8>>,
    }

    /// A value a decision sets: what is in force, and the least and the
    /// most a decision may set (both allowed), as the service holds a
    /// proposal to them now.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct Limit {
        value: u32,
        least: u32,
        most: u32,
    }

    /// What the producers set by a decision, each with its bounds.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct Settings {
        /// The most producers a set may name. Its least is the number
        /// in force.
        maxProducers: Limit,
        /// The most bytes of a block.
        maxBlockSize: Limit,
        /// How deep one service may call into another.
        maxCallDepth: Limit,
        /// The most services one transaction may call.
        maxServices: Limit,
        /// The most UI events one block may emit. Its most is what the
        /// history events the chain allows leave.
        maxUiEvents: Limit,
    }

    /// An account a decision of the producers froze.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct Frozen {
        account: AccountNumber,
        /// The auth service the freeze took from it.
        was: AccountNumber,
    }

    /// What the account that asks is.
    #[derive(Debug, Clone, psio::GraphqlObject)]
    struct Me {
        /// It is a producer in force: it opens decisions and votes.
        producer: bool,
        /// It is a registered candidate.
        candidate: bool,
        /// The time, in seconds, before which the service refuses it
        /// another key of its own (`takeKey`): the block time of the
        /// last one it took and the interval after it. Nothing while
        /// it has taken none.
        ownKeyNotBefore: Option<u32>,
    }

    fn status() -> StatusRow {
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        kv_get::<StatusRow, _>(&native, &status_key())
            .unwrap()
            .unwrap()
    }

    fn is_bft(consensus: &Consensus) -> bool {
        matches!(consensus.data, ConsensusData::BftConsensus(_))
    }

    /// The accounts of the producers IN FORCE, and whether their form is
    /// BFT: what the service counts against.
    fn in_force() -> (Vec<AccountNumber>, bool) {
        let current = status().consensus.current;
        (
            current.data.producers().iter().map(|p| p.name).collect(),
            is_bft(&current),
        )
    }

    fn card_view(card: Card) -> CardView {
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

    /// What `account` says of its node, by its account.
    fn card_of(account: AccountNumber) -> Option<CardView> {
        CardTable::with_service(PRODUCERS)
            .get_index_pk()
            .get(&account)
            .map(|row| card_view(row.card))
    }

    fn code_view(code: Vec<CodeOf>) -> Vec<CodeFile> {
        code.into_iter()
            .map(|file| CodeFile {
                sub: file.sub.into(),
                name: file.name.0,
                hash: file.hash.to_vec(),
            })
            .collect()
    }

    fn account_view(of: AccountRelease) -> AccountView {
        AccountView {
            account: of.account,
            folder: of.folder.to_vec(),
            code: code_view(of.code.0),
        }
    }

    fn release_view(row: producers_service::tables::NamedRelease) -> ReleaseView {
        ReleaseView {
            id: row.id.to_vec(),
            folder: row.release.folder.to_vec(),
            label: row.release.label.0,
            node: row
                .release
                .node
                .map(|version| version.iter().map(|n| u32::from(*n)).collect()),
            accounts: row
                .release
                .accounts
                .0
                .into_iter()
                .map(account_view)
                .collect(),
            by: row.by,
            named: row.named,
            until: (row.until != NEVER).then_some(row.until),
        }
    }

    fn seats(consensus: &Consensus) -> Vec<Seat> {
        consensus
            .data
            .producers()
            .iter()
            .map(|producer| Seat {
                account: producer.name,
                keyService: producer.auth.service,
                keyId: key_id(&producer.auth).to_vec(),
                key: producer.auth.rawData.to_vec(),
                card: card_of(producer.name),
            })
            .collect()
    }

    fn candidate_view(row: CandidateInfo, producers: &[AccountNumber]) -> Candidate {
        Candidate {
            account: row.account,
            endpoint: row.endpoint,
            keyService: row.claim.service,
            keyId: key_id(&row.claim).to_vec(),
            key: row.claim.rawData.to_vec(),
            proven: row.proven,
            finality: row.finality.is_some(),
            producer: producers.contains(&row.account),
            card: card_of(row.account),
        }
    }

    fn decision_view(
        row: producers_service::tables::Decision,
        producers: &[AccountNumber],
        bft: bool,
    ) -> Decision {
        let votes = tally(producers, bft, &row.yes, &row.no);
        Decision {
            id: row.id,
            kind: row.change.kind().into(),
            change: row.change.into(),
            proposer: row.proposer,
            proposed: row.proposed,
            expires: row.expires,
            yes: votes.yes,
            no: votes.no,
            needed: votes.needed as u32,
        }
    }

    struct Query {
        user: Option<AccountNumber>,
    }

    impl Query {
        /// The account that asks; nobody is refused.
        fn asker(&self) -> Answer<AccountNumber> {
            self.user.ok_or_else(|| SIGN_IN.to_string())
        }
    }

    #[psio::graphql_object]
    impl Query {
        /// The producers in force with their form of consensus, how many
        /// yes a change needs, the most producers a set may name, and
        /// the set that is decided and has not taken over. Answered to
        /// any account that is signed in.
        fn network(&self) -> Answer<Network> {
            self.asker()?;
            let consensus = status().consensus;
            let current = &consensus.current;
            let bft = is_bft(current);
            let most = most_producers(&ProdsConfigTable::with_service(PRODUCERS));
            Ok(Network {
                bft,
                needed: needed(current.data.producers().len(), bft) as u32,
                maxProducers: most.into(),
                producers: seats(current),
                pending: consensus.next.as_ref().map(|next| Pending {
                    sinceBlock: next.blockNum,
                    bft: is_bft(&next.consensus),
                    producers: seats(&next.consensus),
                }),
            })
        }

        /// One candidate. None: the account is not registered. Answered
        /// to any account that is signed in.
        ///
        /// - `account`: the candidate's account.
        fn candidate(&self, account: AccountNumber) -> Answer<Option<Candidate>> {
            self.asker()?;
            let (producers, _) = in_force();
            Ok(CandidateInfoTable::with_service(PRODUCERS)
                .get_index_pk()
                .get(&account)
                .map(|row| candidate_view(row, &producers)))
        }

        /// The candidates, in the order of their accounts' numbers, a
        /// page at a time. Answered to any account that is signed in.
        ///
        /// - `first`: how many, 100 at most; 100 when not given.
        /// - `after`: the page begins after this account (the `next` of
        ///   the page before).
        fn candidates(
            &self,
            first: Option<u32>,
            after: Option<AccountNumber>,
        ) -> Answer<CandidatePage> {
            self.asker()?;
            let first = first.unwrap_or(MAX_PAGE);
            if first > MAX_PAGE {
                return Err("at most 100 candidates in one query".into());
            }
            let (producers, _) = in_force();
            let index = CandidateInfoTable::with_service(PRODUCERS).get_index_pk();
            let begin = match after {
                Some(after) => match after.value.checked_add(1) {
                    Some(next) => AccountNumber::new(next),
                    None => {
                        return Ok(CandidatePage {
                            candidates: Vec::new(),
                            next: None,
                        })
                    }
                },
                None => AccountNumber::new(0),
            };
            let mut rows = index.range(begin..);
            let candidates: Vec<Candidate> = rows
                .by_ref()
                .take(first as usize)
                .map(|row| candidate_view(row, &producers))
                .collect();
            let next = match (rows.next(), candidates.last()) {
                (Some(_), Some(last)) => Some(last.account),
                _ => None,
            };
            Ok(CandidatePage { candidates, next })
        }

        /// One open decision, with its votes as they count now. None:
        /// no decision of that number is open. Answered to a producer in
        /// force, and to the candidate the decision would admit; anybody
        /// else is refused, whether or not the number is open.
        ///
        /// - `id`: the decision's number.
        fn decision(&self, id: u32) -> Answer<Option<Decision>> {
            let asker = self.asker()?;
            let (producers, bft) = in_force();
            let row = DecisionTable::with_service(PRODUCERS)
                .get_index_pk()
                .get(&id);
            let admits_asker = row
                .as_ref()
                .is_some_and(|row| row.change == Change::Admit(asker));
            if !producers.contains(&asker) && !admits_asker {
                return Err(FOR_PRODUCERS.into());
            }
            Ok(row.map(|row| decision_view(row, &producers, bft)))
        }

        /// The open decisions, in the order of their numbers (32 at
        /// most), each with its votes as they count now. Answered to a
        /// producer in force; anybody else is refused.
        fn decisions(&self) -> Answer<Vec<Decision>> {
            let asker = self.asker()?;
            let (producers, bft) = in_force();
            if !producers.contains(&asker) {
                return Err(FOR_PRODUCERS.into());
            }
            Ok(DecisionTable::with_service(PRODUCERS)
                .get_index_pk()
                .iter()
                .take(MAX_ROWS)
                .map(|row| decision_view(row, &producers, bft))
                .collect())
        }

        /// How the last decisions ended (32 at most), the highest number
        /// first. Counts, no accounts. Answered to any account that is
        /// signed in.
        fn results(&self) -> Answer<Vec<Ended>> {
            self.asker()?;
            Ok(ResultTable::with_service(PRODUCERS)
                .get_index_pk()
                .iter()
                .rev()
                .take(MAX_ROWS)
                .map(|row| Ended {
                    id: row.id,
                    kind: row.change.kind().into(),
                    change: row.change.into(),
                    outcome: row.outcome.into(),
                    yes: row.yes.into(),
                    no: row.no.into(),
                    block: row.block,
                    at: row.at,
                })
                .collect())
        }

        /// One release that is named, whole. None: no release of this
        /// id is named (it was decided, or its time passed, or it never
        /// was). Answered to any account that is signed in.
        ///
        /// - `id`: the release's id, 32 bytes.
        fn release(&self, id: Vec<u8>) -> Answer<Option<ReleaseView>> {
            self.asker()?;
            let id: Checksum256 = id
                .try_into()
                .map_err(|_| "the id of a release is 32 bytes".to_string())?;
            Ok(ReleaseTable::with_service(PRODUCERS)
                .get_index_pk()
                .get(&id)
                .map(release_view))
        }

        /// The releases that are named (8 at most), each whole, in the
        /// order of their ids. Answered to any account that is signed
        /// in.
        fn releases(&self) -> Answer<Vec<ReleaseView>> {
            self.asker()?;
            Ok(ReleaseTable::with_service(PRODUCERS)
                .get_index_pk()
                .iter()
                .take(MAX_ROWS)
                .map(release_view)
                .collect())
        }

        /// An upgrade that was made, or a going back: what each of its
        /// accounts ran before. None: no upgrade of this number is kept
        /// (the number is no upgrade's, or its result has left the last
        /// 32). Answered to any account that is signed in.
        ///
        /// - `result`: the number of the upgrade's decision.
        fn upgrade(&self, result: u32) -> Answer<Option<UpgradeMade>> {
            self.asker()?;
            Ok(UpgradeTable::with_service(PRODUCERS)
                .get_index_pk()
                .get(&result)
                .map(|row| UpgradeMade {
                    result: row.result,
                    release: row.release.map(|id| id.to_vec()),
                    label: row.label.0,
                    before: row
                        .before
                        .into_iter()
                        .map(|before| Before {
                            account: before.account,
                            was: before.was.map(account_view),
                        })
                        .collect(),
                }))
        }

        /// What an account runs by a decision of the producers, and the
        /// folder it ran before that. None: no decision has made
        /// anything for the account. Answered to any account that is
        /// signed in.
        ///
        /// - `account`: the account asked about.
        fn running(&self, account: AccountNumber) -> Answer<Option<Running>> {
            self.asker()?;
            Ok(RunningTable::with_service(PRODUCERS)
                .get_index_pk()
                .get(&account)
                .map(|row| Running {
                    account: row.account,
                    folder: row.folder.to_vec(),
                    code: code_view(row.code.0),
                    before: row.before.map(|folder| folder.to_vec()),
                }))
        }

        /// What the producers set by a decision, each with the value in
        /// force and the least and the most a decision may set now.
        /// Answered to any account that is signed in.
        fn settings(&self) -> Answer<Settings> {
            self.asker()?;
            let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
            let config = kv_get::<ConfigRow, _>(&native, &config_key())
                .unwrap()
                .unwrap_or_default();
            let limit = |value: u32, (least, most): (u32, u32)| Limit { value, least, most };
            let (producers, _) = in_force();
            let most = most_producers(&ProdsConfigTable::with_service(PRODUCERS));
            Ok(Settings {
                maxProducers: limit(most.into(), max_producers_bounds(producers.len())),
                maxBlockSize: limit(config.maxBlockSize, BLOCK_SIZE),
                maxCallDepth: limit(config.call_depth_limit(), CALL_DEPTH),
                maxServices: limit(config.services_limit(), SERVICES),
                maxUiEvents: limit(config.maxUiEvents, ui_event_bounds(config.maxHistoryEvents)),
            })
        }

        /// What an account says of the node it offers or runs. None: it
        /// has said nothing. Answered to any account that is signed in.
        ///
        /// - `account`: the account asked about.
        fn card(&self, account: AccountNumber) -> Answer<Option<CardView>> {
            self.asker()?;
            Ok(card_of(account))
        }

        /// An account a decision of the producers froze, with the auth
        /// service that was taken from it. None: no decision froze it
        /// (that nobody can act as an account is not this: an account
        /// may have been made so, and no decision unfreezes it).
        /// Answered to any account that is signed in.
        ///
        /// - `account`: the account asked about.
        fn frozen(&self, account: AccountNumber) -> Answer<Option<Frozen>> {
            self.asker()?;
            Ok(FrozenTable::with_service(PRODUCERS)
                .get_index_pk()
                .get(&account)
                .map(|row| Frozen {
                    account: row.account,
                    was: row.was,
                }))
        }

        /// What the account that asks is: a producer in force, a
        /// registered candidate, both or neither.
        fn me(&self) -> Answer<Me> {
            let asker = self.asker()?;
            let (producers, _) = in_force();
            Ok(Me {
                producer: producers.contains(&asker),
                candidate: CandidateInfoTable::with_service(PRODUCERS)
                    .get_index_pk()
                    .get(&asker)
                    .is_some(),
                ownKeyNotBefore: OwnKeyTable::with_service(PRODUCERS)
                    .get_index_pk()
                    .get(&asker)
                    .map(|last| last.at.saturating_add(OWN_KEY_INTERVAL)),
            })
        }
    }

    #[action]
    fn serveSys(
        request: HttpRequest,
        _socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        if get_sender() != http_server::SERVICE {
            abort_message("only the HTTP service may call serveSys");
        }
        // A request passed on from another app's page carries that app's
        // visitor: it is answered as nobody.
        let passed_on = request
            .headers
            .iter()
            .any(|header| header.matches("X-Psibase-Via"));
        let user = if passed_on { None } else { user };
        serve_pql(&request, &Query { user })
    }
}

// (what the service's tests publish a release with, read by its path)
#[cfg(test)]
#[path = "../../service-rs/src/release_fixture.rs"]
mod release_fixture;
#[cfg(test)]
mod tests;

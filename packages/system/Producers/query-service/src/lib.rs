//! `producers+1`: what a page or a script reads of the producers
//! (gofractally/psibase#2484): the set in force and the one that is
//! decided and has not taken over, the candidates, the producers' open
//! decisions and how the last ones ended; the releases that are named,
//! the upgrades that were made and what each account runs by them; the
//! settings a decision changes, with their bounds; what an account says
//! of its node; the accounts a decision froze.
//!
//! One GraphQL schema, served as pql (`psibase::serve_pql`: `POST /pql`,
//! `GET /pql-schema`). Any other request is answered from the app's site
//! folder (`psibase::serve_site`): each address of the page is the page.
//! The addresses of queries (`/pql`, `/pql-schema`, `/graphql`) are never
//! a page, whatever the method.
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

pub mod views;

#[psibase::service(name = "producers+1", query = "Query")]
mod service {
    use crate::views::{
        account_view, card_view, code_view, Answer, Before, Candidate, CandidatePage, CardView,
        Decision, Ended, Frozen, Limit, Me, Network, Pending, ReleaseView, Running, Seat, Settings,
        UpgradeMade,
    };
    use producers_core::{
        max_producers_bounds, ui_event_bounds, Change, BLOCK_SIZE, CALL_DEPTH, MAX_NAMED, MAX_OPEN,
        MAX_PAGE, MAX_RESULTS, OWN_KEY_INTERVAL, SERVICES,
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

    /// What `account` says of its node, by its account.
    fn card_of(account: AccountNumber) -> Option<CardView> {
        CardTable::with_service(PRODUCERS)
            .get_index_pk()
            .get(&account)
            .map(|row| card_view(row.card))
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
                keyVerifier: producer.auth.verifier.to_vec(),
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
            keyVerifier: row.claim.verifier.to_vec(),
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
                return Err(format!("at most {MAX_PAGE} candidates in one query"));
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
                .take(MAX_OPEN)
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
                .take(MAX_RESULTS)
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
                .take(MAX_NAMED)
                .map(release_view)
                .collect())
        }

        /// An upgrade that was made, or a going back: what each of its
        /// accounts ran before. None: no upgrade of this number is kept
        /// (the number is no upgrade's, or eight upgrades were made
        /// after it). Answered to any account that is signed in.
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

        /// An account a decision of the producers froze. None: no
        /// decision froze it (that nobody can act as an account is not
        /// this: an account may have been made so, and no decision
        /// unfreezes it). The hold is a mark in the account's own row,
        /// which the accounts service keeps; the account's auth
        /// service stays what it was. That service's own query lists
        /// the frozen accounts, each with its auth service, a page at
        /// a time (`frozenAccounts(first: N)`: see `Frozen`); it has
        /// no read by one account yet. Answered to any account that
        /// is signed in.
        ///
        /// - `account`: the account asked about.
        fn frozen(&self, account: AccountNumber) -> Answer<Option<Frozen>> {
            self.asker()?;
            Ok(FrozenTable::with_service(PRODUCERS)
                .get_index_pk()
                .get(&account)
                .map(|row| Frozen {
                    account: row.account,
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

        /// The account under which the chain's consensus record lists
        /// the code of a hash: the record in force, or else the one
        /// that is decided and has not taken over. None: neither lists
        /// such code. For a reader that wants a name for the code of a
        /// key (`keyVerifier`): the record is asked at the time of the
        /// answer, and what it lists changes with it. Answered to any
        /// account that is signed in.
        ///
        /// - `hash`: the code's hash, 32 bytes.
        fn codeAccount(&self, hash: Vec<u8>) -> Answer<Option<AccountNumber>> {
            self.asker()?;
            let hash: Checksum256 = hash
                .try_into()
                .map_err(|_| "the hash of code is 32 bytes".to_string())?;
            let consensus = status().consensus;
            // (Which entry of a record's list holds a hash is the
            // library's to say: `Consensus::listed`.)
            let waiting = consensus.next.as_ref().map(|next| &next.consensus);
            Ok(consensus
                .current
                .listed(&hash)
                .or_else(|| waiting.and_then(|record| record.listed(&hash)))
                .map(|entry| entry.codeNum))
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
        serve_pql(&request, &Query { user }).or_else(|| {
            let target = request.target.to_string_lossy();
            let path = target.split_once('?').map_or(&*target, |(path, _)| path);
            // Safety: a query's address is never answered with the page.
            if matches!(path, "/pql" | "/pql-schema" | "/graphql") {
                return None;
            }
            serve_site(&request, "site")
        })
    }
}

// (what the service's tests publish a release with, read by its path)
#[cfg(test)]
#[path = "../../service-rs/src/release_fixture.rs"]
mod release_fixture;
#[cfg(test)]
mod tests;

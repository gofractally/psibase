//! WHAT THE PLUGIN ITSELF ASKS OF `producers+1`: four queries, compiled
//! when this crate is built (`pql_query!`, against the one schema file),
//! and the reading of their answers.
//!
//! - [`whole`]: all the plugin holds, asked once as the query of its
//!   subscription to the service's events;
//! - [`set`]: what depends on the producers in force, asked again while a
//!   decided set waits to take over (the service does not say when it
//!   does);
//! - [`candidate`]: one candidate, asked when the service says an
//!   account registered a key the plugin does not hold (an event carries
//!   the key's id: a key may be larger than an event);
//! - [`release`]: one named release, asked when the service says one was
//!   named (an event carries its id and its label: a release does not
//!   fit one).
//!
//! AN ANSWER IS READ AS THE QUERY SERVICE'S OWN TYPES (`views`). Each of
//! the four selects every member of every type it reaches, in the order
//! the type declares them, so its answer is the PSSZ of those types (an
//! answer is the PSSZ of what its query selects). The test at the end of
//! this file holds each query to that: what the types pack is read by the
//! reader `pql_query!` made for the query, member by member.
//!
//! A refusal is never read as "nothing there": a field the service
//! refused fails the reading, in the service's words, but for the one
//! field it refuses by who asks (`decisions`, to an account that is no
//! producer), whose refusal is kept as it was said.

use crate::views::{Candidate, CandidatePage, Decision, Ended, Me, Network, ReleaseView, Settings};
use psio::graphql::prepared::{self, Answer};
use psio::graphql::FieldError;

/// The most candidates one page of the service answers
/// (`producers_core::MAX_PAGE`, the one place it is written): what the
/// plugin is answered where it names no number, and holds where they
/// are all of them.
pub const PAGE: u32 = producers_core::MAX_PAGE;

psio_pql_macros::pql_query! {
    pub mod whole,
    schema = "api/schema.bin",
    scalars(AccountNumber = ::psibase::AccountNumber),
    query = "{ \
        network { bft needed maxProducers \
            producers { account keyVerifier keyId key \
                card { peer operator country site contact software } } \
            pending { sinceBlock bft \
                producers { account keyVerifier keyId key \
                    card { peer operator country site contact software } } } } \
        candidates { \
            candidates { account endpoint keyVerifier keyId key proven finality producer \
                card { peer operator country site contact software } } \
            next } \
        decisions { id kind \
            change { \
                ... on Admit { account } ... on Remove { account } \
                ... on Set { bft producers } ... on MaxProducers { most } \
                ... on SnapshotInterval { seconds } ... on Upgrade { release } \
                ... on GoBack { result } ... on MaxBlockSize { bytes } \
                ... on MaxCallDepth { depth } ... on MaxServices { services } \
                ... on MaxUiEvents { events } ... on Freeze { account } \
                ... on Unfreeze { account } } \
            proposer proposed expires yes no needed } \
        results { id kind \
            change { \
                ... on Admit { account } ... on Remove { account } \
                ... on Set { bft producers } ... on MaxProducers { most } \
                ... on SnapshotInterval { seconds } ... on Upgrade { release } \
                ... on GoBack { result } ... on MaxBlockSize { bytes } \
                ... on MaxCallDepth { depth } ... on MaxServices { services } \
                ... on MaxUiEvents { events } ... on Freeze { account } \
                ... on Unfreeze { account } } \
            outcome yes no block at } \
        releases { id folder label node \
            accounts { account folder code { sub name hash } } \
            by named until } \
        settings { \
            maxProducers { value least most } maxBlockSize { value least most } \
            maxCallDepth { value least most } maxServices { value least most } \
            maxUiEvents { value least most } } \
        me { producer candidate ownKeyNotBefore } }",
}

psio_pql_macros::pql_query! {
    pub mod set,
    schema = "api/schema.bin",
    scalars(AccountNumber = ::psibase::AccountNumber),
    query = "{ \
        network { bft needed maxProducers \
            producers { account keyVerifier keyId key \
                card { peer operator country site contact software } } \
            pending { sinceBlock bft \
                producers { account keyVerifier keyId key \
                    card { peer operator country site contact software } } } } \
        decisions { id kind \
            change { \
                ... on Admit { account } ... on Remove { account } \
                ... on Set { bft producers } ... on MaxProducers { most } \
                ... on SnapshotInterval { seconds } ... on Upgrade { release } \
                ... on GoBack { result } ... on MaxBlockSize { bytes } \
                ... on MaxCallDepth { depth } ... on MaxServices { services } \
                ... on MaxUiEvents { events } ... on Freeze { account } \
                ... on Unfreeze { account } } \
            proposer proposed expires yes no needed } \
        me { producer candidate ownKeyNotBefore } }",
}

psio_pql_macros::pql_query! {
    pub mod candidate,
    schema = "api/schema.bin",
    scalars(AccountNumber = ::psibase::AccountNumber),
    query = "query ($account: AccountNumber!) { \
        candidate(account: $account) { \
            account endpoint keyVerifier keyId key proven finality producer \
            card { peer operator country site contact software } } }",
}

psio_pql_macros::pql_query! {
    pub mod release,
    schema = "api/schema.bin",
    scalars(AccountNumber = ::psibase::AccountNumber),
    query = "query ($id: [Int!]!) { \
        release(id: $id) { id folder label node \
            accounts { account folder code { sub name hash } } \
            by named until } }",
}

/// What the answer to [`whole`] is the PSSZ of.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct WholeData {
    pub network: Option<Network>,
    pub candidates: Option<CandidatePage>,
    pub decisions: Option<Vec<Decision>>,
    pub results: Option<Vec<Ended>>,
    pub releases: Option<Vec<ReleaseView>>,
    pub settings: Option<Settings>,
    pub me: Option<Me>,
}

/// What the answer to [`set`] is the PSSZ of.
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct SetData {
    pub network: Option<Network>,
    pub decisions: Option<Vec<Decision>>,
    pub me: Option<Me>,
}

/// What the answer to [`candidate`] is the PSSZ of. (The outer `Option`
/// is the field's place in the answer, none where the service refused
/// it; the inner one is the field's own: no such candidate.)
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct CandidateData {
    pub candidate: Option<Option<Candidate>>,
}

/// What the answer to [`release`] is the PSSZ of. (As [`CandidateData`].)
#[derive(Debug, Clone, PartialEq, Eq, psio::PsszPack, psio::PsszUnpack)]
pub struct ReleaseData {
    pub release: Option<Option<ReleaseView>>,
}

/// All the plugin holds of the service, as the service answered it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Whole {
    pub network: Network,
    pub candidates: CandidatePage,
    /// The open decisions, or the words the service refused them in to
    /// an account that is no producer in force.
    pub decisions: Result<Vec<Decision>, String>,
    pub results: Vec<Ended>,
    pub releases: Vec<ReleaseView>,
    pub settings: Settings,
    pub me: Me,
}

/// What depends on the producers in force, as the service answered it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Set {
    pub network: Network,
    pub decisions: Result<Vec<Decision>, String>,
    pub me: Me,
}

/// The request that asks for all the plugin holds.
pub fn whole_request() -> Vec<u8> {
    whole::Variables::default()
        .request()
        .expect("a request with no values")
}

/// The request that asks for what depends on the producers in force.
pub fn set_request() -> Vec<u8> {
    set::Variables::default()
        .request()
        .expect("a request with no values")
}

/// The request that asks for the candidate `account`.
pub fn candidate_request(account: psibase::AccountNumber) -> Vec<u8> {
    candidate::Variables { account }
        .request()
        .expect("an account's number fits a request")
}

/// The request that asks for the named release `id`.
pub fn release_request(id: [u8; 32]) -> Vec<u8> {
    release::Variables { id: id.to_vec() }
        .request()
        .expect("an id fits a request")
}

/// The data of an answer and the fields the service refused, each by its
/// name with the service's words. An answer that is none (the service
/// refused the request, has other definitions than this plugin was built
/// for, or sent no data) fails, with why.
fn data_of<T>(answer: &[u8], fields: &[(u32, &str)]) -> Result<(T, Vec<(String, String)>), String>
where
    T: psio::pssz::PsszPack<psio::pssz::Pssz> + psio::pssz::PsszUnpack<psio::pssz::Pssz>,
{
    match prepared::read::<T>(answer).map_err(|why| format!("not an answer: {why}"))? {
        Answer::Data {
            data: Some(data),
            errors,
        } => Ok((
            data,
            errors
                .iter()
                .map(|error: &FieldError| (prepared::path(fields, error), error.message.clone()))
                .collect(),
        )),
        Answer::Data { data: None, .. } => Err("the service's answer has no data".into()),
        Answer::Refused(why) => Err(why),
        Answer::OtherDefinitions => {
            Err("the service's schema is not the one this plugin was built for".into())
        }
    }
}

/// A field every signed-in account is answered: there, or the reading
/// fails with the service's words for it.
fn answered<T>(field: &str, value: Option<T>, refused: &[(String, String)]) -> Result<T, String> {
    match (value, refused.iter().find(|(name, _)| name == field)) {
        (Some(value), None) => Ok(value),
        (_, Some((_, why))) => Err(format!("{field}: {why}")),
        (None, None) => Err(format!("{field}: not answered")),
    }
}

/// The open decisions: there, or the words the service refused them in.
fn by_who_asks<T>(
    field: &str,
    value: Option<T>,
    refused: &[(String, String)],
) -> Result<Result<T, String>, String> {
    match (value, refused.iter().find(|(name, _)| name == field)) {
        (Some(value), None) => Ok(Ok(value)),
        (None, Some((_, why))) => Ok(Err(why.clone())),
        _ => Err(format!("{field}: neither answered nor refused")),
    }
}

/// Reads the answer to [`whole_request`].
pub fn read_whole(answer: &[u8]) -> Result<Whole, String> {
    let (data, refused): (WholeData, _) = data_of(answer, whole::FIELDS)?;
    Ok(Whole {
        network: answered("network", data.network, &refused)?,
        candidates: answered("candidates", data.candidates, &refused)?,
        decisions: by_who_asks("decisions", data.decisions, &refused)?,
        results: answered("results", data.results, &refused)?,
        releases: answered("releases", data.releases, &refused)?,
        settings: answered("settings", data.settings, &refused)?,
        me: answered("me", data.me, &refused)?,
    })
}

/// Reads the answer to [`set_request`].
pub fn read_set(answer: &[u8]) -> Result<Set, String> {
    let (data, refused): (SetData, _) = data_of(answer, set::FIELDS)?;
    Ok(Set {
        network: answered("network", data.network, &refused)?,
        decisions: by_who_asks("decisions", data.decisions, &refused)?,
        me: answered("me", data.me, &refused)?,
    })
}

/// Reads the answer to [`candidate_request`]. `Ok(None)`: the account is
/// no candidate.
pub fn read_candidate(answer: &[u8]) -> Result<Option<Candidate>, String> {
    let (data, refused): (CandidateData, _) = data_of(answer, candidate::FIELDS)?;
    answered("candidate", data.candidate, &refused)
}

/// Reads the answer to [`release_request`]. `Ok(None)`: no release of the
/// id is named.
pub fn read_release(answer: &[u8]) -> Result<Option<ReleaseView>, String> {
    let (data, refused): (ReleaseData, _) = data_of(answer, release::FIELDS)?;
    answered("release", data.release, &refused)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::{
        AccountView, Admit, CardView, ChangeView, CodeFile, Freeze, GoBack, Limit, MaxBlockSize,
        MaxCallDepth, MaxProducers, MaxServices, MaxUiEvents, Pending, Remove, Seat,
        Set as SetChange, SnapshotInterval, Unfreeze, Upgrade,
    };
    use psibase::AccountNumber;

    fn account(n: u64) -> AccountNumber {
        AccountNumber::new(n)
    }

    fn card(n: u32) -> CardView {
        CardView {
            peer: format!("peer{n}"),
            operator: format!("operator{n}"),
            country: "DE".into(),
            site: format!("site{n}"),
            contact: format!("contact{n}"),
            software: vec![n, n + 1, n + 2],
        }
    }

    fn seat(n: u64, said: bool) -> Seat {
        Seat {
            account: account(n),
            keyVerifier: vec![n as u8 + 100; 32],
            keyId: vec![n as u8; 32],
            key: vec![n as u8 + 1; 91],
            card: said.then(|| card(n as u32)),
        }
    }

    /// Every kind of change, each with members no other has.
    fn changes() -> Vec<ChangeView> {
        vec![
            ChangeView::Admit(Admit {
                account: account(1),
            }),
            ChangeView::Remove(Remove {
                account: account(2),
            }),
            ChangeView::Set(SetChange {
                bft: true,
                producers: vec![account(3), account(4)],
            }),
            ChangeView::MaxProducers(MaxProducers { most: 5 }),
            ChangeView::SnapshotInterval(SnapshotInterval { seconds: 6 }),
            ChangeView::Upgrade(Upgrade {
                release: vec![7; 32],
            }),
            ChangeView::GoBack(GoBack { result: 8 }),
            ChangeView::MaxBlockSize(MaxBlockSize { bytes: 9 }),
            ChangeView::MaxCallDepth(MaxCallDepth { depth: 10 }),
            ChangeView::MaxServices(MaxServices { services: 11 }),
            ChangeView::MaxUiEvents(MaxUiEvents { events: 12 }),
            ChangeView::Freeze(Freeze {
                account: account(13),
            }),
            ChangeView::Unfreeze(Unfreeze {
                account: account(14),
            }),
        ]
    }

    fn network() -> Network {
        Network {
            bft: true,
            needed: 3,
            maxProducers: 21,
            producers: vec![seat(1, true), seat(2, false)],
            pending: Some(Pending {
                sinceBlock: 77,
                bft: false,
                producers: vec![seat(3, false), seat(4, true)],
            }),
        }
    }

    fn decisions() -> Vec<Decision> {
        changes()
            .into_iter()
            .enumerate()
            .map(|(n, change)| Decision {
                id: n as u32 + 1,
                kind: n as u32,
                change,
                proposer: account(20 + n as u64),
                proposed: 1000 + n as u32,
                expires: 2000 + n as u32,
                yes: vec![account(1), account(2)],
                no: vec![account(3)],
                needed: 3,
            })
            .collect()
    }

    fn a_release(n: u8) -> ReleaseView {
        ReleaseView {
            id: vec![n; 32],
            folder: vec![n + 1; 32],
            label: format!("release {n}"),
            node: (n % 2 == 0).then(|| vec![1, 2, u32::from(n)]),
            accounts: vec![AccountView {
                account: account(30),
                folder: vec![n + 2; 32],
                code: vec![CodeFile {
                    sub: 1,
                    name: "server/a.wasm".into(),
                    hash: vec![n + 3; 32],
                }],
            }],
            by: account(31),
            named: 500,
            until: (n % 2 == 1).then_some(900),
        }
    }

    fn a_candidate(n: u64) -> Candidate {
        Candidate {
            account: account(n),
            endpoint: format!("node{n}.example:8080"),
            keyVerifier: vec![n as u8 + 100; 32],
            keyId: vec![n as u8; 32],
            key: vec![n as u8 + 1; 91],
            proven: n % 2 == 0,
            finality: n % 3 == 0,
            producer: n % 5 == 0,
            card: (n % 2 == 1).then(|| card(n as u32)),
        }
    }

    fn whole_data() -> WholeData {
        let limit = |value| Limit {
            value,
            least: value - 1,
            most: value + 1,
        };
        WholeData {
            network: Some(network()),
            candidates: Some(CandidatePage {
                candidates: vec![a_candidate(5), a_candidate(6)],
                next: Some(account(6)),
            }),
            decisions: Some(decisions()),
            results: Some(
                changes()
                    .into_iter()
                    .enumerate()
                    .map(|(n, change)| Ended {
                        id: n as u32 + 1,
                        kind: n as u32,
                        change,
                        outcome: 1 + (n as u32 % 5),
                        yes: 2,
                        no: 1,
                        block: 40 + n as u32,
                        at: 3000 + n as u32,
                    })
                    .collect(),
            ),
            releases: Some(vec![a_release(1), a_release(2)]),
            settings: Some(Settings {
                maxProducers: limit(21),
                maxBlockSize: limit(1 << 20),
                maxCallDepth: limit(8),
                maxServices: limit(16),
                maxUiEvents: limit(1024),
            }),
            me: Some(Me {
                producer: true,
                candidate: false,
                ownKeyNotBefore: Some(4000),
            }),
        }
    }

    /// What the types pack is what the query's own reader reads: the
    /// same bytes back, and a member from each end of each record where
    /// it was put.
    #[test]
    fn the_whole_query_selects_the_types_member_for_member() {
        let ours = whole_data();
        let bytes = psio::to_pssz(&ours);
        let read: whole::Data = psio::from_pssz(&bytes).expect("the query's reader reads it");
        assert_eq!(psio::to_pssz(&read), bytes);
        let network = read.network.unwrap();
        assert_eq!(network.max_producers, 21);
        assert_eq!(
            network.producers[0].card.as_ref().unwrap().software,
            [1, 2, 3]
        );
        assert_eq!(network.producers[1].key, vec![3; 91]);
        let pending = network.pending.unwrap();
        assert_eq!((pending.since_block, pending.bft), (77, false));
        assert_eq!(pending.producers[1].card.as_ref().unwrap().peer, "peer4");
        let page = read.candidates.unwrap();
        assert_eq!(page.next, Some(account(6)));
        assert_eq!(page.candidates[0].endpoint, "node5.example:8080");
        assert!(page.candidates[0].producer && !page.candidates[1].producer);
        assert_eq!(
            page.candidates[0].card.as_ref().unwrap().contact,
            "contact5"
        );
        let open = read.decisions.unwrap();
        assert_eq!(open.len(), 13);
        assert_eq!((open[12].id, open[12].needed), (13, 3));
        assert_eq!(open[2].no, [account(3)]);
        let ended = read.results.unwrap();
        assert_eq!((ended[4].outcome, ended[4].at), (5, 3004));
        let named = read.releases.unwrap();
        assert_eq!((named[0].until, named[1].until), (Some(900), None));
        assert_eq!(named[1].node, Some(vec![1, 2, 2]));
        assert_eq!(named[0].accounts[0].code[0].name, "server/a.wasm");
        let settings = read.settings.unwrap();
        assert_eq!(
            (settings.max_ui_events.least, settings.max_ui_events.most),
            (1023, 1025)
        );
        assert_eq!(read.me.unwrap().own_key_not_before, Some(4000));
    }

    /// Each kind of change is read as its own kind, with its own member.
    #[test]
    fn every_kind_of_change_is_read_as_itself() {
        let bytes = psio::to_pssz(&whole_data());
        let read: whole::Data = psio::from_pssz(&bytes).unwrap();
        let open = read.decisions.unwrap();
        use whole::DataDecisionsChange as C;
        assert!(matches!(&open[0].change, C::Admit(c) if c.account == account(1)));
        assert!(matches!(&open[1].change, C::Remove(c) if c.account == account(2)));
        assert!(
            matches!(&open[2].change, C::Set(c) if c.bft && c.producers == [account(3), account(4)])
        );
        assert!(matches!(&open[3].change, C::MaxProducers(c) if c.most == 5));
        assert!(matches!(&open[4].change, C::SnapshotInterval(c) if c.seconds == 6));
        assert!(matches!(&open[5].change, C::Upgrade(c) if c.release == [7; 32]));
        assert!(matches!(&open[6].change, C::GoBack(c) if c.result == 8));
        assert!(matches!(&open[7].change, C::MaxBlockSize(c) if c.bytes == 9));
        assert!(matches!(&open[8].change, C::MaxCallDepth(c) if c.depth == 10));
        assert!(matches!(&open[9].change, C::MaxServices(c) if c.services == 11));
        assert!(matches!(&open[10].change, C::MaxUiEvents(c) if c.events == 12));
        assert!(matches!(&open[11].change, C::Freeze(c) if c.account == account(13)));
        assert!(matches!(&open[12].change, C::Unfreeze(c) if c.account == account(14)));
        use whole::DataResultsChange as R;
        let ended = read.results.unwrap();
        assert!(matches!(&ended[5].change, R::Upgrade(c) if c.release == [7; 32]));
        assert!(matches!(&ended[12].change, R::Unfreeze(c) if c.account == account(14)));
    }

    #[test]
    fn the_three_smaller_queries_select_the_types_member_for_member() {
        let ours = SetData {
            network: Some(network()),
            decisions: Some(decisions()),
            me: Some(Me {
                producer: false,
                candidate: true,
                ownKeyNotBefore: None,
            }),
        };
        let bytes = psio::to_pssz(&ours);
        let read: set::Data = psio::from_pssz(&bytes).expect("the query's reader reads it");
        assert_eq!(psio::to_pssz(&read), bytes);
        assert_eq!(
            read.network.unwrap().pending.unwrap().producers[1].key_id,
            vec![4; 32]
        );
        assert_eq!(read.decisions.unwrap()[12].expires, 2012);
        let me = read.me.unwrap();
        assert!(me.candidate && !me.producer && me.own_key_not_before.is_none());

        let ours = CandidateData {
            candidate: Some(Some(a_candidate(9))),
        };
        let bytes = psio::to_pssz(&ours);
        let read: candidate::Data = psio::from_pssz(&bytes).expect("the query's reader reads it");
        assert_eq!(psio::to_pssz(&read), bytes);
        let row = read.candidate.unwrap().expect("a candidate");
        assert_eq!(
            (row.account, row.finality, row.proven),
            (account(9), true, false)
        );
        assert_eq!(row.card.unwrap().site, "site9");

        let ours = ReleaseData {
            release: Some(Some(a_release(3))),
        };
        let bytes = psio::to_pssz(&ours);
        let read: release::Data = psio::from_pssz(&bytes).expect("the query's reader reads it");
        assert_eq!(psio::to_pssz(&read), bytes);
        let named = read.release.unwrap().expect("a release");
        assert_eq!(
            (named.by, named.named, named.until),
            (account(31), 500, Some(900))
        );
        assert_eq!(named.accounts[0].code[0].hash, vec![6; 32]);
    }
}

//! A RECOVERY PARTNER'S TWO LISTS, ASKED AND READ IN ONE PLACE
//! (gofractally/psibase#3275).
//!
//! auth-sig's query service answers two lists to a recovery partner, and to
//! the partner's own session alone: every account whose partner it is
//! (`accountsByPartner`), and of those the ones that wait for it, paused or
//! frozen (`requestsForPartner`). An account is listed with its whole
//! record and with the sets of new keys that wait for the partner while it
//! is frozen (`recoveryRequests`).
//!
//! A LIST IS READ PAGE AFTER PAGE, and the rule of that is here once, for
//! both plugins: [`first_page`] is the page to ask first; what the service
//! answers it is given to [`Page::answered`], which hands back the page to
//! ask next or the list, whole. The first page names no place to start
//! after (the place is not given: it is not null either); each later page
//! names the place the page before ended at, as the service gave it. There
//! is no way to be handed a list that was cut short.
//!
//! WHICH LIST AN ANSWER IS OF, THE ANSWER DOES NOT SAY: an answer carries
//! no field's name, and the two lists select the same members, so a page
//! of one list reads as a page of the other. Only the request names the
//! list. A page is therefore read by the [`Page`] that made its request,
//! and what holds a plugin to the right list is its tests, which hold what
//! it posts.
//!
//! HELD TO THE SERVICE'S OWN BYTES, as one account's record is: the two
//! queries are prepared when this crate is built, their texts are the ones
//! `recovery.lists` of `../test/vectors/record-pql.json` has, and every
//! page's request and answer are held to that file's `pages`
//! (`tests/lists.rs`), which the service's own test writes from the running
//! service. The rules of the paging are held here, below, with pages that
//! are made up.

use crate::{data_of, key, time, Key, NotRecord, Record, Time};
use psio::pssz::RawString;

psio_pql_macros::pql_query! {
    mod by_partner,
    schema = "../schema.bin",
    scalars(
        AccountNumber = u64,
        SubjectPublicKeyInfo = Vec<u8>,
        AccountState = u8,
        ChangeKind = u8,
        DateTimeSeconds = i64,
    ),
    query = "query ($partner: AccountNumber!, $first: Int!, $after: String) { \
             accountsByPartner(partner: $partner, first: $first, after: $after) { \
             edges { node { account \
             owner { checker key seq } active { checker key seq } \
             partner pauseSeconds freezeSeconds state stateSince stateUntil \
             pending { kind owner { checker key seq } active { checker key seq } \
             partner pauseSeconds freezeSeconds requested } \
             priorOwners { checker key seq expires paused } nextRequestId \
             recoveryRequests { id owner { checker key seq } active { checker key seq } time } \
             } } pageInfo { hasNextPage endCursor } } }",
}

psio_pql_macros::pql_query! {
    mod waiting,
    schema = "../schema.bin",
    scalars(
        AccountNumber = u64,
        SubjectPublicKeyInfo = Vec<u8>,
        AccountState = u8,
        ChangeKind = u8,
        DateTimeSeconds = i64,
    ),
    query = "query ($partner: AccountNumber!, $first: Int!, $after: String) { \
             requestsForPartner(partner: $partner, first: $first, after: $after) { \
             edges { node { account \
             owner { checker key seq } active { checker key seq } \
             partner pauseSeconds freezeSeconds state stateSince stateUntil \
             pending { kind owner { checker key seq } active { checker key seq } \
             partner pauseSeconds freezeSeconds requested } \
             priorOwners { checker key seq expires paused } nextRequestId \
             recoveryRequests { id owner { checker key seq } active { checker key seq } time } \
             } } pageInfo { hasNextPage endCursor } } }",
}

/// Which of the two lists the service answers to a recovery partner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
    /// Every account whose recovery partner it is.
    Accounts,
    /// Of those, the ones that wait for it: the accounts whose stored state
    /// is paused or frozen.
    Waiting,
}

impl List {
    pub const ALL: [List; 2] = [List::Accounts, List::Waiting];

    /// The field of the service's query root that answers it.
    pub const fn field(self) -> &'static str {
        match self {
            List::Accounts => "accountsByPartner",
            List::Waiting => "requestsForPartner",
        }
    }

    /// The text its query was prepared from when this crate was built.
    pub const fn query(self) -> &'static str {
        match self {
            List::Accounts => by_partner::TEXT,
            List::Waiting => waiting::TEXT,
        }
    }
}

/// How many accounts a page is asked to hold, for whoever has no reason to
/// ask otherwise: the one number of both plugins.
pub const PAGE: i32 = 50;

/// A set of new keys that an account asks its recovery partner to let it
/// back in with, while it is frozen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryRequest {
    /// The request's id, among those of its account. The ids of an account
    /// need not be in a row: a request the partner turned down is gone.
    pub id: u32,
    pub owner: Key,
    pub active: Key,
    /// When it was asked.
    pub time: Time,
}

/// An account as a partner's list has it: its record, and the sets of new
/// keys that wait for the partner, in the service's order (none unless the
/// account is frozen).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub record: Record,
    pub recovery_requests: Vec<RecoveryRequest>,
}

/// A page of a list that is to be asked for: its request, and what the
/// pages before it listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    list: List,
    partner: u64,
    first: i32,
    request: Vec<u8>,
    listed: Vec<Listed>,
}

/// What the answer to a page leaves to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Listing {
    /// The list goes on: the page to ask next.
    More(Page),
    /// The list, whole: its accounts, in the order of their numbers.
    Whole(Vec<Listed>),
}

fn page_request(
    list: List,
    partner: u64,
    first: i32,
    after: Option<RawString>,
) -> Result<Vec<u8>, &'static str> {
    match list {
        List::Accounts => by_partner::Variables {
            partner,
            first,
            after,
        }
        .request(),
        List::Waiting => waiting::Variables {
            partner,
            first,
            after,
        }
        .request(),
    }
}

/// THE PAGE TO ASK FIRST of `list` for the recovery partner `partner` (its
/// number), `first` accounts to a page. It names no place to start after.
pub fn first_page(list: List, partner: u64, first: i32) -> Page {
    Page {
        list,
        partner,
        first,
        request: page_request(list, partner, first, None)
            .expect("an account's number and a count fit a request"),
        listed: Vec::new(),
    }
}

/// The accounts of a page, whether the list goes on after it and the place
/// it ended at, from the answer to the prepared query `$query` whose root
/// field is `$field`. The two queries select the same members under types
/// of their own, so this is written once and stands for each.
macro_rules! page_of {
    ($query:ident, $field:ident, $answer:expr) => {{
        let data: $query::Data = data_of($answer, $query::FIELDS)?;
        let list = data.$field.ok_or(NotRecord::NotAnAnswer(
            "it has no list and names no field that failed",
        ))?;
        let mut accounts = Vec::with_capacity(list.edges.len());
        for edge in list.edges {
            let node = edge.node;
            let mut recovery_requests = Vec::with_capacity(node.recovery_requests.len());
            for asked in node.recovery_requests {
                recovery_requests.push(RecoveryRequest {
                    id: asked.id,
                    owner: key(
                        "recoveryRequests.owner",
                        asked.owner.checker,
                        asked.owner.key,
                        asked.owner.seq,
                    )?,
                    active: key(
                        "recoveryRequests.active",
                        asked.active.checker,
                        asked.active.key,
                        asked.active.seq,
                    )?,
                    time: time("recoveryRequests.time", asked.time)?,
                });
            }
            accounts.push(Listed {
                record: record_of!(node),
                recovery_requests,
            });
        }
        (
            accounts,
            list.page_info.has_next_page,
            list.page_info.end_cursor,
        )
    }};
}

impl Page {
    /// THE ONE MAKER OF A PAGE'S REQUEST: the body of the `POST /pql` that
    /// asks auth-sig's query service for this page. The service answers it
    /// to the partner's own session, signed in to auth-sig, and to no
    /// other.
    pub fn request(&self) -> &[u8] {
        &self.request
    }

    /// THE ONE READER OF A PAGE'S ANSWER: what the service answered
    /// [`Page::request`]. The page is taken whole or refused whole, as one
    /// account's record is ([`crate::read`]), each account of it with its
    /// sets of new keys.
    ///
    /// A key of a set of new keys whose id is 8 zero bytes is refused as a
    /// key of the record is. The service never stores one: with a key it
    /// stores the id of code that the key's checker account holds
    /// (`resolve` in `../service-rs`), and a node stores no code whose id
    /// is 8 zero bytes (doc/consensus/claims-build.md, 3.1). The refusal is
    /// for rows that are not of the service's making.
    ///
    /// A list is never handed on cut short and never read without end: a
    /// page that says the list goes on must list an account and give the
    /// place it ended at, and every account must come after the one listed
    /// before it, in the order of their numbers, which is the order the
    /// service lists them in. Anything else is a refusal.
    pub fn answered(mut self, answer: &[u8]) -> Result<Listing, NotRecord> {
        let (accounts, more, end) = match self.list {
            List::Accounts => page_of!(by_partner, accounts_by_partner, answer),
            List::Waiting => page_of!(waiting, requests_for_partner, answer),
        };
        if more && accounts.is_empty() {
            return Err(NotRecord::NotAnAnswer(
                "it lists no account and says that the list goes on",
            ));
        }
        for account in accounts {
            let after_the_last = self
                .listed
                .last()
                .is_none_or(|last| last.record.account < account.record.account);
            if !after_the_last {
                return Err(NotRecord::NotAnAnswer(
                    "an account it lists is not after the one listed before it",
                ));
            }
            self.listed.push(account);
        }
        if !more {
            return Ok(Listing::Whole(self.listed));
        }
        let end = end.ok_or(NotRecord::NotAnAnswer(
            "it says that the list goes on and gives no place to go on from",
        ))?;
        self.request =
            page_request(self.list, self.partner, self.first, Some(end)).map_err(|_| {
                NotRecord::NotAnAnswer("the place it gives to go on from is too large to ask with")
            })?;
        Ok(Listing::More(self))
    }
}

#[cfg(test)]
mod tests {
    //! THE RULES OF THE PAGING, with pages that are made up here. What the
    //! service's own bytes are is `tests/lists.rs`; this is what must hold
    //! whatever they are.

    use super::*;
    use by_partner as q;
    use psio::graphql::FieldError;

    const PARTNER: u64 = 7;

    /// A checker for a made-up page: every byte of it `byte`. A page's
    /// `checker` has the type the schema file gives it, so the width is
    /// taken from the member this is written into.
    fn hash<const WIDTH: usize>(byte: u8) -> [u8; WIDTH] {
        [byte; WIDTH]
    }

    fn node(account: u64) -> q::DataAccountsByPartnerEdgesNode {
        q::DataAccountsByPartnerEdgesNode {
            account,
            owner: q::DataAccountsByPartnerEdgesNodeOwner {
                checker: hash(1),
                key: vec![0x11],
                seq: 1,
            },
            active: q::DataAccountsByPartnerEdgesNodeActive {
                checker: hash(2),
                key: vec![0x22],
                seq: 2,
            },
            partner: Some(PARTNER),
            pause_seconds: 3,
            freeze_seconds: 4,
            state: 2,
            state_since: Some(5),
            state_until: None,
            pending: None,
            prior_owners: Vec::new(),
            next_request_id: 6,
            recovery_requests: Vec::new(),
        }
    }

    /// A set of new keys: every member of it is its own value, so that one
    /// read in another's place shows.
    fn asks(id: u32) -> q::DataAccountsByPartnerEdgesNodeRecoveryRequests {
        let n = id as u8;
        q::DataAccountsByPartnerEdgesNodeRecoveryRequests {
            id,
            owner: q::DataAccountsByPartnerEdgesNodeRecoveryRequestsOwner {
                checker: hash(0x10 + n),
                key: vec![0x30 + n],
                seq: 100 + u64::from(id),
            },
            active: q::DataAccountsByPartnerEdgesNodeRecoveryRequestsActive {
                checker: hash(0x20 + n),
                key: vec![0x40 + n],
                seq: 200 + u64::from(id),
            },
            time: 1_000 + i64::from(id),
        }
    }

    /// The whole body of an answer whose data is `data`, with no field
    /// that failed.
    fn answer_of<T: psio::pssz::PsszPack<psio::pssz::Pssz>>(data: &T) -> Vec<u8> {
        let data = psio::pssz::to_pssz(data);
        let mut answer = vec![0];
        answer.extend(u32::try_from(data.len()).unwrap().to_le_bytes());
        answer.extend(data);
        answer.extend(psio::pssz::to_pssz(&Vec::<FieldError>::new()));
        answer
    }

    fn page(
        nodes: Vec<q::DataAccountsByPartnerEdgesNode>,
        more: bool,
        end: Option<&str>,
    ) -> Vec<u8> {
        answer_of(&q::Data {
            accounts_by_partner: Some(q::DataAccountsByPartner {
                edges: nodes
                    .into_iter()
                    .map(|node| q::DataAccountsByPartnerEdges { node })
                    .collect(),
                page_info: q::DataAccountsByPartnerPageInfo {
                    has_next_page: more,
                    end_cursor: end.map(RawString::from),
                },
            }),
        })
    }

    fn first() -> Page {
        first_page(List::Accounts, PARTNER, 2)
    }

    fn more(listing: Result<Listing, NotRecord>) -> Page {
        match listing {
            Ok(Listing::More(page)) => page,
            other => panic!("the list does not go on: {other:?}"),
        }
    }

    fn whole(listing: Result<Listing, NotRecord>) -> Vec<u64> {
        match listing {
            Ok(Listing::Whole(listed)) => listed.iter().map(|l| l.record.account).collect(),
            other => panic!("the list is not whole: {other:?}"),
        }
    }

    fn refused(listing: Result<Listing, NotRecord>) -> NotRecord {
        match listing {
            Err(why) => why,
            Ok(read) => panic!("read as {read:?}"),
        }
    }

    /// THE FAULTS THIS CATCHES: a first page that names a place to start
    /// after, an empty one or null, where the rule is that it names none; a
    /// later page that does not name the place the page before ended at,
    /// so that the same page is asked for again; the partner or the size
    /// of a page lost after the first page; one list asked for with the
    /// other's query.
    #[test]
    fn the_first_page_names_no_place_and_each_later_one_where_the_page_before_ended() {
        let request = |query: (u64, &[u8]), values: &[u8]| {
            [&query.0.to_le_bytes()[..], query.1, values].concat()
        };
        // Three parameters; the partner's number at 8, the size at 16, and
        // no place: its slot is 0, which is "not given".
        let no_place = [
            &[3, 0, 8, 0, 16, 0, 0, 0][..],
            &PARTNER.to_le_bytes(),
            &2i32.to_le_bytes(),
        ]
        .concat();
        // The place at 20: how many bytes it is, and they.
        let from_abc = [
            &[3, 0, 8, 0, 16, 0, 20, 0][..],
            &PARTNER.to_le_bytes(),
            &2i32.to_le_bytes(),
            &[3, 0, b'a', b'b', b'c'],
        ]
        .concat();
        let by_partner = (q::SIGNATURE, q::PQL);

        let page_1 = first();
        assert_eq!(page_1.request(), request(by_partner, &no_place));
        let page_2 = more(page_1.answered(&page(vec![node(3), node(5)], true, Some("abc"))));
        assert_eq!(page_2.request(), request(by_partner, &from_abc));
        // The last page's own place is asked for nothing.
        assert_eq!(
            whole(page_2.answered(&page(vec![node(9)], false, Some("zzz")))),
            [3, 5, 9]
        );

        // The other list: its own query, and the same values.
        assert_ne!(q::SIGNATURE, waiting::SIGNATURE);
        assert_eq!(
            first_page(List::Waiting, PARTNER, 2).request(),
            request((waiting::SIGNATURE, waiting::PQL), &no_place)
        );
    }

    /// THE FAULTS THIS CATCHES: a list handed on as whole where the service
    /// said it goes on; a reader that asks for the same page for ever (a
    /// page that goes on from nowhere, or lists nothing and goes on); an
    /// account listed twice, which whoever counts the list would count
    /// twice.
    #[test]
    fn a_list_that_cannot_be_read_on_is_refused_and_none_is_cut_short() {
        // It goes on, and from where is not said.
        assert_eq!(
            refused(first().answered(&page(vec![node(3)], true, None))),
            NotRecord::NotAnAnswer(
                "it says that the list goes on and gives no place to go on from"
            )
        );
        // It goes on, and nothing was listed.
        assert_eq!(
            refused(first().answered(&page(Vec::new(), true, Some("abc")))),
            NotRecord::NotAnAnswer("it lists no account and says that the list goes on")
        );
        // It goes on, from a place no request can carry (65535 bytes are
        // the most the values of a request may be).
        assert_eq!(
            refused(first().answered(&page(vec![node(3)], true, Some(&"a".repeat(65_536))))),
            NotRecord::NotAnAnswer("the place it gives to go on from is too large to ask with")
        );
        // An account again, on the next page and on the same one; and one
        // before the one listed before it.
        let out_of_order =
            NotRecord::NotAnAnswer("an account it lists is not after the one listed before it");
        let page_2 = || more(first().answered(&page(vec![node(3), node(5)], true, Some("abc"))));
        for again in [5, 4] {
            assert_eq!(
                refused(page_2().answered(&page(vec![node(again)], false, None))),
                out_of_order
            );
        }
        assert_eq!(
            refused(first().answered(&page(vec![node(5), node(5)], false, None))),
            out_of_order
        );
        // What is no fault: a last page that lists nothing, and a list of
        // no account at all.
        assert_eq!(
            whole(page_2().answered(&page(Vec::new(), false, None))),
            [3, 5]
        );
        assert_eq!(
            whole(first().answered(&page(Vec::new(), false, None))),
            [0u64; 0]
        );
    }

    /// THE FAULTS THIS CATCHES: a set of new keys read with its two keys
    /// swapped, with a member of another set, or out of the service's
    /// order; one handed on with a key whose hash names no code, for which
    /// the partner would then be asked to let the account back in; and the
    /// record of a listed account read otherwise than one account's record
    /// is.
    #[test]
    fn an_account_is_listed_with_its_record_and_its_sets_of_new_keys_in_their_order() {
        let frozen = || {
            let mut frozen = node(5);
            frozen.recovery_requests = vec![asks(1), asks(3)];
            frozen
        };
        let listed = match first().answered(&page(vec![node(3), frozen()], false, None)) {
            Ok(Listing::Whole(listed)) => listed,
            other => panic!("{other:?}"),
        };
        assert_eq!(listed.len(), 2);
        assert!(listed[0].recovery_requests.is_empty());
        let set = |id: u32| {
            let n = id as u8;
            RecoveryRequest {
                id,
                owner: Key {
                    checker: [0x10 + n; 32],
                    key: vec![0x30 + n],
                    seq: 100 + u64::from(id),
                },
                active: Key {
                    checker: [0x20 + n; 32],
                    key: vec![0x40 + n],
                    seq: 200 + u64::from(id),
                },
                time: Time::of_seconds(1_000 + i64::from(id)).unwrap(),
            }
        };
        assert_eq!(listed[1].recovery_requests, [set(1), set(3)]);
        let record = &listed[1].record;
        assert_eq!(record.account, 5);
        assert_eq!((record.owner.seq, record.active.seq), (1, 2));
        assert_eq!(
            (record.owner.key.as_slice(), record.active.key.as_slice()),
            (&[0x11][..], &[0x22][..])
        );
        assert_eq!(record.partner, Some(PARTNER));
        assert_eq!((record.pause_seconds, record.freeze_seconds), (3, 4));
        assert_eq!(record.state, crate::State::Frozen);
        assert_eq!(record.state_since, Time::of_seconds(5));
        assert_eq!(record.next_request_id, 6);

        // A key with no code, in a set of new keys and in the record.
        let with = |change: fn(&mut q::DataAccountsByPartnerEdgesNode)| {
            let mut changed = frozen();
            change(&mut changed);
            refused(first().answered(&page(vec![node(3), changed], false, None)))
        };
        assert_eq!(
            with(|node| node.recovery_requests[1].owner.checker = hash(0)),
            NotRecord::NoCode {
                key: "recoveryRequests.owner"
            }
        );
        assert_eq!(
            with(|node| node.recovery_requests[0].active.checker = hash(0)),
            NotRecord::NoCode {
                key: "recoveryRequests.active"
            }
        );
        assert_eq!(
            with(|node| node.active.checker = hash(0)),
            NotRecord::NoCode { key: "active" }
        );
        assert_eq!(
            with(|node| node.recovery_requests[1].time = 253_402_300_800),
            NotRecord::NoSuchTime {
                member: "recoveryRequests.time",
                seconds: 253_402_300_800
            }
        );
        assert_eq!(with(|node| node.state = 3), NotRecord::NoSuchState(3));
    }

    /// THE FAULTS THIS CATCHES: an answer that is no page read as "the
    /// partner has no account" (a refused request, a field that failed,
    /// other definitions, a list that is null with nothing said, bytes cut
    /// short or with more after them); and a refusal that loses the
    /// service's reason or the field it is of.
    #[test]
    fn what_is_no_page_is_refused_in_words_and_never_read_as_an_empty_list() {
        for list in List::ALL {
            let first = || first_page(list, PARTNER, 2);
            assert_eq!(
                refused(first().answered(b"\x01the query is too large")),
                NotRecord::Refused("the query is too large".to_string())
            );
            assert_eq!(refused(first().answered(&[2])), NotRecord::OtherDefinitions);
            let mut failed = vec![0, 0, 0, 0, 0];
            failed.extend(psio::pssz::to_pssz(&vec![FieldError {
                message: "the table could not be read".to_string(),
                path: vec![0],
            }]));
            assert_eq!(
                refused(first().answered(&failed)),
                NotRecord::Failed {
                    at: list.field().to_string(),
                    why: "the table could not be read".to_string()
                }
            );
        }
        assert_eq!(
            refused(first().answered(&answer_of(&q::Data {
                accounts_by_partner: None
            }))),
            NotRecord::NotAnAnswer("it has no list and names no field that failed")
        );
        let one = page(vec![node(3)], false, None);
        for bytes in [
            Vec::new(),
            vec![3],
            vec![0, 0, 0, 0, 0],
            one[..one.len() - 1].to_vec(),
            [one.as_slice(), &[0]].concat(),
        ] {
            match first().answered(&bytes) {
                Err(NotRecord::NotAnAnswer(_)) => {}
                other => panic!("{bytes:?} read as {other:?}"),
            }
        }
    }
}

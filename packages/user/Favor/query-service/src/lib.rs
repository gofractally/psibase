//! Favor's queries.
//!
//! A favor is a non-binding accounting of good will or favors done; favors
//! should balance out. This service tells the signed-in account what the
//! `favor` service has on record for it, in those words ([`words`]), and
//! nobody anything about anybody else.
//!
//! One GraphQL schema, served as pql and nothing else: a client compiles
//! its query text against the schema published at `/pql-schema` and posts
//! the compiled query to `/pql`; the answer is pssz (`psio::graphql`). No
//! query text is parsed here and no JSON is written: there is no
//! `/graphql`. Anything else that is asked of this host is a file of the
//! site, which is kept in Files (the folder `site`).
//!
//! WHAT IS NOW and WHAT WAS are separate fields, so that a page that shows
//! people never reads history:
//!
//! - now: `people` (the asker's ties, a page at a time), `offers`,
//!   `offersFromOthers` and `putAside` (what was extended to the asker
//!   and the asker has not set its own side of: each a list of its own,
//!   so that no number of them is in the way of the people), `tie` (one
//!   tie, whichever list it is in), `settings`;
//! - history: `history` (what was recorded, by number), `requests`.
//!
//! A UNIT is its code (a number: `favor_core`) and an AMOUNT is a whole
//! number of the unit's smallest steps, in every field and every argument:
//! nothing here writes an amount as text or reads one from text. `units`
//! lists the built-in units (code, letters, name, places) for whoever
//! shows them to a person; it is the one field that is about nobody.
//!
//! Every list is a Relay connection read a page at a time in the order of
//! its key ([`pages`]); every query is a key lookup or one page of a range.
//! `quote` finds a way for a favor to be recorded and seals it for the
//! asker to sign; it is the one field that searches.

pub mod pages;
pub mod words;

#[psibase::service(name = "favor+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use crate::pages::{self, connection, merged, nothing, slice, taken};
    use crate::words::{figures, spelled, told};
    use favor::{
        class, now, Line, Lines, Preferences, Receipt, Receipts, Requests, RouteKeys, Unit,
    };
    use psibase::services::http_server;
    use psibase::*;
    use psio::graphql::Connection;

    /// What a field that can refuse answers: the refusal is the field's
    /// error, in these words, and the field is null.
    type Answer<T> = Result<T, String>;
    type Page<N> = Answer<Connection<N>>;

    const SIGN_IN: &str = "Sign in to Favor to see the favors you have given and been shown";

    /// One of the built-in units: what a tie is counted in.
    #[derive(psio::GraphqlObject)]
    pub struct UnitInfo {
        /// Its number: what every field and argument names it by.
        pub code: u16,
        /// What it is written with after an amount: `USD`, `XAU`, `HOUR`.
        pub letters: String,
        pub name: String,
        /// How many decimal places its smallest step is of it: an amount
        /// `n` of it is `n / 10^places`.
        pub places: u8,
    }

    /// You and one other person, in one unit. Amounts are whole numbers
    /// of the unit's smallest steps.
    #[derive(psio::GraphqlObject)]
    pub struct Tie {
        pub peer: String,
        /// The unit's code.
        pub unit: u16,
        /// Favors they have shown you. Zero where the balance is in your favor.
        pub shown_to_you: u64,
        /// Favors you have shown them. Zero where the balance is in theirs.
        pub shown_by_you: u64,
        /// Good will you extend them: yours alone to set.
        pub you_extend: u64,
        /// Good will they extend you: theirs alone to set.
        pub they_extend: u64,
        /// How much of what they extend you take: yours alone to set.
        /// What is in effect is the smaller of the two.
        pub you_accept: u64,
        /// How much of what you extend they take: theirs alone to set.
        pub they_accept: u64,
        /// How much more favor they can show you now: what is in effect
        /// of their good will (the smaller of what they extend and what
        /// you accept), and what stands in your favor.
        pub can_flow_to_you: u64,
        /// How much favor can flow back to them now: what is in effect of
        /// your good will, and what stands in their favor.
        pub can_flow_to_them: u64,
        /// What you keep of a favor you pass on to them, in millionths.
        pub your_fee_ppm: u32,
        pub their_fee_ppm: u32,
        /// Whether favors between others may go by way of you toward them.
        /// False until you set your own side of the tie: whoever made the
        /// tie set only its own.
        pub your_forwarding: bool,
        pub their_forwarding: bool,
    }

    // The route and ledger use numbers. Only public spellings belong in
    // an answer. A number that spells nothing and has no row in Accounts
    // has no name: the field fails, in words (`words::spelled`).
    fn account_name(id: AccountNumber) -> Answer<String> {
        Ok(spelled(id, |id| {
            psibase::services::accounts::Wrapper::call()
                .getAccount(id)
                .map(|row| row.display_name())
        })?)
    }

    fn tie_of(line: &Line, you: AccountNumber) -> Answer<Tie> {
        let seen = figures(line, you);
        Ok(Tie {
            peer: account_name(seen.peer)?,
            unit: line.unit.0,
            shown_to_you: seen.shown_to_you,
            shown_by_you: seen.shown_by_you,
            you_extend: seen.you_extend,
            they_extend: seen.they_extend,
            you_accept: seen.you_accept,
            they_accept: seen.they_accept,
            can_flow_to_you: seen.can_flow_to_you,
            can_flow_to_them: seen.can_flow_to_them,
            your_fee_ppm: seen.your_fee_ppm,
            their_fee_ppm: seen.their_fee_ppm,
            your_forwarding: seen.your_forwarding,
            their_forwarding: seen.their_forwarding,
        })
    }

    /// Something that was recorded for you. `kind` is a number
    /// (`favor_core::entry::Kind`): 1 you recorded a favor somebody showed
    /// you, 2 somebody recorded a favor you showed them, 3 a favor between
    /// two others went by way of you, 4 you recorded that `peer` returned
    /// a favor, 5 `peer` recorded that you returned one, 6 your inviter's
    /// favor (what your account began with), 7 the favor you showed an
    /// account you invited. There is no other: a stored row of any other
    /// number fails the field, in words.
    #[derive(psio::GraphqlObject)]
    pub struct Entry {
        /// Its number among your own entries: 1, 2, 3 in the order they
        /// were recorded for you, with no gap. A JSON number. (The other
        /// person's entry of the same favor has their own number.)
        pub id: u64,
        pub kind: u8,
        /// The unit's code.
        pub unit: u16,
        /// The one other person it is about; none for a favor passed on.
        pub peer: Option<String>,
        /// The favor's size: what was shown, passed on or returned. In
        /// the unit's smallest steps, as every amount here is. The same
        /// for both whom a favor is about.
        pub amount: u64,
        /// Who it reached you from, where it reached you from somebody.
        pub from: Option<String>,
        /// Who it went on to from you, where it did.
        pub to: Option<String>,
        /// What reached you, and what went on from you. For a favor
        /// shown to you (kind 1, which you recorded; kind 6, your
        /// inviter's): the favor's size, and what was put on your side for
        /// it, which is the favor and what those it went by way of kept
        /// (`sent - received`; the same where nobody kept anything).
        pub received: u64,
        pub sent: u64,
        /// What you kept of a favor you passed on.
        pub earned: u64,
        /// The note; a favor passed on has none.
        pub memo: String,
        /// When: seconds since 1970.
        pub time: u32,
    }

    fn seconds(time: i64) -> u32 {
        time.clamp(0, u32::MAX as i64) as u32
    }

    fn entry_of(receipt: Receipt) -> Answer<Entry> {
        let said = told(&receipt)?;
        Ok(Entry {
            id: receipt.id,
            kind: said.kind.number(),
            unit: receipt.unit.0,
            peer: said.peer.map(account_name).transpose()?,
            amount: said.amount,
            from: receipt.incoming.map(account_name).transpose()?,
            to: receipt.outgoing.map(account_name).transpose()?,
            received: receipt.received,
            sent: receipt.sent,
            earned: said.earned,
            memo: receipt.memo,
            time: seconds(receipt.time),
        })
    }

    /// A request you made: somebody who holds its secret may record a
    /// favor you showed them, once, until it runs out. It is listed while
    /// it can still be used, and after it ran out until you withdraw it.
    /// One that was used or withdrawn is not listed: its row is deleted
    /// (what is left of a used one is the favor's entry in `history`).
    #[derive(psio::GraphqlObject)]
    pub struct Request {
        /// Its name: the SHA-256 of its secret, as its 32 bytes.
        pub hash: Vec<u8>,
        /// The unit's code.
        pub unit: u16,
        /// In the unit's smallest steps; 0: any amount.
        pub amount: u64,
        /// When it runs out: seconds since 1970. Past `settings`'
        /// `serverTime`, it opens nothing any more.
        pub expires_at: u32,
        /// The one account it is for; none: whoever holds the secret.
        pub from: Option<String>,
    }

    #[derive(psio::GraphqlObject)]
    pub struct Settings {
        /// A favor you showed somebody is recorded only against a request of yours.
        pub request_only: bool,
        /// The network has provisioned what a quote is sealed with.
        pub routing_ready: bool,
        /// The chain's time: seconds since 1970.
        pub server_time: u32,
    }

    /// A way for the favor to be recorded, sealed: what `pay` takes.
    #[derive(psio::GraphqlObject)]
    pub struct Quote {
        /// In the unit's smallest steps, as `fee` and `total` are.
        pub amount: u64,
        /// What those who pass it on keep.
        pub fee: u64,
        /// `amount` and `fee`: what is put on your side of your first tie.
        pub total: u64,
        /// The unit's code.
        pub unit: u16,
        pub payee: String,
        /// Until when it can be used: seconds since 1970.
        pub expires_at: u32,
        /// The reference it was asked for under: 16 bytes.
        pub reference: Vec<u8>,
        /// The sealed way: bytes (`favor::crypto::ENVELOPE` of them),
        /// handed to `pay` as they are.
        pub encoded_route: Vec<u8>,
    }

    /// One page of `you`'s ties of one class (`favor::class`), by unit
    /// and then by account: `people` and the three lists of what was
    /// extended to you are this one read, each of its own class. The
    /// class is the second member of the two keys, so a page of a list
    /// reads rows of that list only, however many the others have.
    fn ties_of_class(
        you: AccountNumber,
        class: u8,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> Page<Tie> {
        let asked = slice(first, last, &before, &after, pages::person_key)?;
        let full = |key: &(u16, u64)| (you, class, Unit(key.0), AccountNumber::new(key.1));
        let Some(range) = asked.bounds(
            (you, class, Unit(0), AccountNumber::new(0)),
            (you, class, Unit(u16::MAX), AccountNumber::new(u64::MAX)),
            full,
        ) else {
            return Ok(nothing(&asked));
        };
        // A tie is in one of two indexes: the one of the ties in which
        // you are the lower name, or the one in which you are the
        // higher. Both are in the list's order; one page is merged
        // out of the two, from the cursor on.
        let table = Lines::with_service(favor::SERVICE);
        let (low, high) = (table.get_index_by_low(), table.get_index_by_high());
        let keyed = |line: Line| {
            (
                (
                    line.unit.0,
                    if line.low == you {
                        line.high.value
                    } else {
                        line.low.value
                    },
                ),
                line,
            )
        };
        let rows = if asked.from_end {
            merged(
                low.range(range.clone()).rev().map(keyed),
                high.range(range).rev().map(keyed),
                asked.limit,
                true,
            )
        } else {
            merged(
                low.range(range.clone()).map(keyed),
                high.range(range).map(keyed),
                asked.limit,
                false,
            )
        };
        Ok(connection(
            rows.each(|line| tie_of(&line, you))?,
            &asked,
            pages::person_cursor,
            |tie| tie,
        ))
    }

    struct Query {
        user: Option<AccountNumber>,
    }

    impl Query {
        fn user(&self) -> Answer<AccountNumber> {
            self.user.ok_or_else(|| SIGN_IN.to_string())
        }
    }

    // The query root, on psio's engine alone: each method is a field, its
    // parameters the field's arguments, an `Err` the field's error. No
    // field takes an account to answer about: all of it is the asker's.
    #[psio::graphql_object]
    impl Query {
        /// The built-in units, by code: the same for everybody, and
        /// about nobody (it is answered signed in or not).
        fn units(&self) -> Vec<UnitInfo> {
            favor_core::UNITS
                .iter()
                .map(|row| UnitInfo {
                    code: row.unit.0,
                    letters: row.letters.to_string(),
                    name: row.name.to_string(),
                    places: row.places,
                })
                .collect()
        }

        /// The people you have a tie with, by unit and then by account:
        /// the ties whose side you set yourself.
        fn people(
            &self,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Page<Tie> {
            ties_of_class(self.user()?, class::OWN, first, last, before, after)
        }

        /// Good will extended to you, in a unit you have not set your side
        /// of, by somebody you have a tie of your own with (in another
        /// unit). Nothing of it is in effect until you accept it.
        fn offers(
            &self,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Page<Tie> {
            ties_of_class(self.user()?, class::OFFERED, first, last, before, after)
        }

        /// Good will extended to you by anybody else: somebody you have
        /// no tie of your own with. Anybody may extend it; it is listed
        /// only here, and nothing of it is in effect until you accept it.
        fn offersFromOthers(
            &self,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Page<Tie> {
            ties_of_class(
                self.user()?,
                class::OFFERED_BY_OTHERS,
                first,
                last,
                before,
                after,
            )
        }

        /// What was extended to you and you put aside.
        fn putAside(
            &self,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Page<Tie> {
            ties_of_class(self.user()?, class::ASIDE, first, last, before, after)
        }

        /// Your tie with one person in one unit (its code), whichever of
        /// the lists it is in; none if there is none.
        fn tie(&self, peer: AccountNumber, unit: u16) -> Answer<Option<Tie>> {
            let you = self.user()?;
            let line = Lines::with_service(favor::SERVICE)
                .get_index_by_pair()
                .get(&favor::pair_key(Unit(unit), you, peer));
            line.filter(|line| line.low == you || line.high == you)
                .map(|line| tie_of(&line, you))
                .transpose()
        }

        fn settings(&self) -> Answer<Settings> {
            let you = self.user()?;
            Ok(Settings {
                request_only: Preferences::with_service(favor::SERVICE)
                    .get_index_pk()
                    .get(&you)
                    .is_some_and(|row| row.request_only),
                routing_ready: RouteKeys::with_service(favor::SERVICE)
                    .get_index_pk()
                    .get(&0)
                    .is_some(),
                server_time: seconds(now()),
            })
        }

        /// What was recorded for you, oldest first: ask for the `last`
        /// ones, and for those `before` them.
        fn history(
            &self,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Page<Entry> {
            let you = self.user()?;
            let asked = slice(first, last, &before, &after, pages::id_key)?;
            let Some(range) = asked.bounds((you, 0), (you, u64::MAX), |id| (you, *id)) else {
                return Ok(nothing(&asked));
            };
            let index = Receipts::with_service(favor::SERVICE).get_index_pk();
            let keyed = |receipt: Receipt| (receipt.id, receipt);
            let rows = if asked.from_end {
                taken(index.range(range).rev().map(keyed), asked.limit, true)
            } else {
                taken(index.range(range).map(keyed), asked.limit, false)
            };
            Ok(connection(
                rows.each(entry_of)?,
                &asked,
                pages::id_cursor,
                |entry| entry,
            ))
        }

        /// The requests you made, by hash.
        fn requests(
            &self,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Page<Request> {
            let you = self.user()?;
            let asked = slice(first, last, &before, &after, pages::hash_key)?;
            // (A name is 32 bytes: from all zeros to all ones.)
            let Some(range) = asked.bounds((you, [0; 32]), (you, [0xff; 32]), |hash| (you, *hash))
            else {
                return Ok(nothing(&asked));
            };
            let index = Requests::with_service(favor::SERVICE).get_index_pk();
            let keyed = |request: favor::Request| (request.hash, request);
            let rows = if asked.from_end {
                taken(index.range(range).rev().map(keyed), asked.limit, true)
            } else {
                taken(index.range(range).map(keyed), asked.limit, false)
            };
            let said = |request: favor::Request| -> Answer<Request> {
                Ok(Request {
                    hash: request.hash.to_vec(),
                    unit: request.unit.0,
                    amount: request.amount,
                    expires_at: seconds(request.expires_at),
                    from: request.payer.map(account_name).transpose()?,
                })
            };
            Ok(connection(
                rows.each(said)?,
                &asked,
                pages::hash_cursor,
                |request| request,
            ))
        }

        /// A way for you to record a favor of `amount` (in the smallest
        /// steps of `unit`, its code) that `payee` showed you: directly
        /// where your tie has room, otherwise by way of people who pass
        /// favors on. The search is made here and now; what it found is
        /// sealed into `encodedRoute`, which you sign into `pay` and which
        /// is checked again when it is applied. `requestSecret`: the 32
        /// bytes of the secret of a request of `payee`'s, to record it
        /// against that request. `reference`: the 16 bytes the record will
        /// be made under, which the asker's client plugin makes from its
        /// host's randomness; `pay` takes the same ones.
        fn quote(
            &self,
            payee: AccountNumber,
            unit: u16,
            amount: u64,
            reference: Vec<u8>,
            requestSecret: Option<Vec<u8>>,
        ) -> Answer<Quote> {
            let you = self.user()?;
            // A reference is 16 bytes; anything else is none.
            let reference = <[u8; favor::crypto::REFERENCE]>::try_from(reference)
                .map_err(|_| favor::crypto::INVALID.to_string())?;
            // A request's secret is its 32 bytes; anything else opens nothing.
            let secret = requestSecret
                .map(<[u8; favor::crypto::HASH]>::try_from)
                .transpose()
                .map_err(|_| favor::crypto::INVALID.to_string())?;
            let mut random = [0_u8; favor::crypto::RANDOM];
            unsafe {
                psibase::native_raw::getRandom(random.as_mut_ptr(), random.len());
            }
            let (context, encoded_route) = favor::quote(
                you,
                payee,
                Unit(unit),
                amount,
                &reference,
                secret.as_ref(),
                &random,
            )?;
            Ok(Quote {
                amount,
                fee: context.total - amount,
                total: context.total,
                unit,
                payee: account_name(payee)?,
                expires_at: seconds(context.expires_at),
                reference: reference.to_vec(),
                encoded_route,
            })
        }
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        assert_eq!(
            get_sender(),
            http_server::SERVICE,
            "permission denied: only 'http-server' may call serveSys"
        );

        // A session of another host, or a request another app's page made
        // through the node, is nobody here.
        let root = http_server::Wrapper::call().rootHost(request.host.clone());
        let root = root.to_string_lossy();
        let via_another_app = request
            .headers
            .iter()
            .any(|header| header.matches("X-Psibase-Via"));
        let user = (!via_another_app
            && request.host.eq_ignore_ascii_case(&format!("favor.{root}")))
        .then_some(user)
        .flatten();

        // Who is asking is decided once, above. `POST /pql` and
        // `GET /pql-schema` are the queries; anything else is a file of
        // the site, which is kept in Files (the folder `site`).
        serve_pql(&request, &Query { user }).or_else(|| psibase::serve_site(&request, "site"))
    }
}

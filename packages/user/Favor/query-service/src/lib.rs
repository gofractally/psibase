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
//! - now: `people` (the asker's ties, a page at a time), `tie` (one of
//!   them), `settings`;
//! - history: `history` (what was recorded, by number), `requests`.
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
    use crate::words::{figures, told};
    use favor::{
        now, routing::decimal, Line, Lines, Preferences, Receipt, Receipts, Requests, RouteKeys,
    };
    use psibase::services::http_server;
    use psibase::*;
    use psio::graphql::Connection;

    /// What a field that can refuse answers: the refusal is the field's
    /// error, in these words, and the field is null.
    type Answer<T> = Result<T, String>;
    type Page<N> = Answer<Connection<N>>;

    const SIGN_IN: &str = "Sign in to Favor to see the favors you have given and been shown";
    /// Above every symbol: a symbol is at most 12 upper-case letters.
    const PAST_SYMBOLS: &str = "ZZZZZZZZZZZZZ";

    /// You and one other person, in one symbol. Amounts are decimals of
    /// the symbol (at most 8 places).
    #[derive(psio::GraphqlObject)]
    pub struct Tie {
        pub peer: String,
        pub symbol: String,
        /// Favors they have shown you. Zero where the balance is in your favor.
        pub shown_to_you: String,
        /// Favors you have shown them. Zero where the balance is in theirs.
        pub shown_by_you: String,
        /// Good will you extend them: yours alone to set.
        pub you_extend: String,
        /// Good will they extend you: theirs alone to set.
        pub they_extend: String,
        /// How much more favor they can show you now.
        pub can_flow_to_you: String,
        /// How much favor can flow back to them now.
        pub can_flow_to_them: String,
        /// What you keep of a favor you pass on to them, in millionths.
        pub your_fee_ppm: u32,
        pub their_fee_ppm: u32,
        /// Whether favors between others may go by way of you toward them.
        pub your_forwarding: bool,
        pub their_forwarding: bool,
    }

    // The route and ledger use numbers. Only public spellings belong in
    // the wallet's history, requests and payment preview.
    fn account_name(id: AccountNumber) -> String {
        if id.is_hashed() {
            psibase::services::accounts::Wrapper::call()
                .getAccount(id)
                .map(|row| row.display_name())
                .unwrap_or_default()
        } else {
            id.to_string()
        }
    }

    fn tie_of(line: &Line, you: AccountNumber) -> Tie {
        let seen = figures(line, you);
        Tie {
            peer: account_name(seen.peer),
            symbol: line.symbol.clone(),
            shown_to_you: decimal(seen.shown_to_you),
            shown_by_you: decimal(seen.shown_by_you),
            you_extend: decimal(seen.you_extend),
            they_extend: decimal(seen.they_extend),
            can_flow_to_you: decimal(seen.can_flow_to_you),
            can_flow_to_them: decimal(seen.can_flow_to_them),
            your_fee_ppm: seen.your_fee_ppm,
            their_fee_ppm: seen.their_fee_ppm,
            your_forwarding: seen.your_forwarding,
            their_forwarding: seen.their_forwarding,
        }
    }

    /// Something that was recorded for you. `kind`: `SHOWN_TO_YOU` (you
    /// recorded a favor somebody showed you), `SHOWN_BY_YOU` (somebody
    /// recorded a favor you showed them), `PASSED_ON` (a favor between two
    /// others went by way of you), `RETURN_RECORDED` (you recorded that
    /// `peer` returned a favor), `RETURNED` (`peer` recorded that you
    /// returned one), `INVITE_SHOWN_TO_YOU` (your inviter's favor: what
    /// your account began with), `INVITE_SHOWN_BY_YOU` (the favor you
    /// showed an account you invited), `OTHER`.
    #[derive(psio::GraphqlObject)]
    pub struct Entry {
        /// Its number: the same for everybody one record is about.
        pub id: String,
        pub kind: String,
        pub symbol: String,
        /// The one other person it is about; none for `PASSED_ON`.
        pub peer: Option<String>,
        /// The favor's size: what was shown, passed on or returned.
        pub amount: String,
        /// Who it reached you from, where it reached you from somebody.
        pub from: Option<String>,
        /// Who it went on to from you, where it did.
        pub to: Option<String>,
        /// What reached you, and what went on from you.
        pub received: String,
        pub sent: String,
        /// What you kept of a favor you passed on.
        pub earned: String,
        /// The note; a favor passed on has none.
        pub memo: String,
        /// When: seconds since 1970.
        pub time: u32,
    }

    fn seconds(time: i64) -> u32 {
        time.clamp(0, u32::MAX as i64) as u32
    }

    fn entry_of(receipt: Receipt) -> Entry {
        let said = told(&receipt);
        Entry {
            id: receipt.id.to_string(),
            kind: said.kind.to_string(),
            symbol: receipt.symbol,
            peer: said.peer.map(account_name),
            amount: decimal(said.amount),
            from: receipt.incoming.map(account_name),
            to: receipt.outgoing.map(account_name),
            received: decimal(receipt.received),
            sent: decimal(receipt.sent),
            earned: decimal(said.earned),
            memo: receipt.memo,
            time: seconds(receipt.time),
        }
    }

    /// A request you made: somebody who holds its secret may record a
    /// favor you showed them, once, until it runs out.
    #[derive(psio::GraphqlObject)]
    pub struct Request {
        /// The SHA-256 of its secret, as 64 hex digits: its name.
        pub hash: String,
        pub symbol: String,
        /// "0": any amount.
        pub amount: String,
        /// Seconds since 1970.
        pub expires_at: u32,
        /// The one account it is for; none: whoever holds the secret.
        pub from: Option<String>,
        pub used: bool,
        pub revoked: bool,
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
        pub amount: String,
        /// What those who pass it on keep.
        pub fee: String,
        /// `amount` and `fee`: what is put on your side of your first tie.
        pub total: String,
        pub symbol: String,
        pub payee: String,
        /// Until when it can be used: seconds since 1970.
        pub expires_at: u32,
        pub reference: String,
        pub encoded_route: String,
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
        /// The people you have a tie with, by symbol and then by account.
        fn people(
            &self,
            first: Option<i32>,
            last: Option<i32>,
            before: Option<String>,
            after: Option<String>,
        ) -> Page<Tie> {
            let you = self.user()?;
            let asked = slice(first, last, &before, &after, pages::person_key)?;
            let full = |key: &(String, u64)| (you, key.0.clone(), AccountNumber::new(key.1));
            let Some(range) = asked.bounds(
                (you, String::new(), AccountNumber::new(0)),
                (you, PAST_SYMBOLS.to_string(), AccountNumber::new(u64::MAX)),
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
                        line.symbol.clone(),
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
            Ok(connection(rows, &asked, pages::person_cursor, |line| {
                tie_of(&line, you)
            }))
        }

        /// Your tie with one person in one symbol; none if there is none.
        fn tie(&self, peer: AccountNumber, symbol: String) -> Answer<Option<Tie>> {
            let you = self.user()?;
            let line = Lines::with_service(favor::SERVICE)
                .get_index_by_pair()
                .get(&favor::pair_key(&symbol, you, peer));
            Ok(line
                .filter(|line| line.low == you || line.high == you)
                .map(|line| tie_of(&line, you)))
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
            Ok(connection(rows, &asked, pages::id_cursor, entry_of))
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
            // (A hash is 64 hex digits: "g" is past them all.)
            let Some(range) = asked.bounds((you, String::new()), (you, "g".to_string()), |hash| {
                (you, hash.clone())
            }) else {
                return Ok(nothing(&asked));
            };
            let index = Requests::with_service(favor::SERVICE).get_index_by_owner();
            let keyed = |request: favor::Request| (request.hash.clone(), request);
            let rows = if asked.from_end {
                taken(index.range(range).rev().map(keyed), asked.limit, true)
            } else {
                taken(index.range(range).map(keyed), asked.limit, false)
            };
            Ok(connection(rows, &asked, pages::hash_cursor, |request| {
                Request {
                    hash: request.hash,
                    symbol: request.symbol,
                    amount: decimal(request.amount),
                    expires_at: seconds(request.expires_at),
                    from: request.payer.map(account_name),
                    used: request.consumed,
                    revoked: request.revoked,
                }
            }))
        }

        /// A way for you to record a favor of `amount` that `payee` showed
        /// you: directly where your tie has room, otherwise by way of
        /// people who pass favors on. The search is made here and now;
        /// what it found is sealed into `encodedRoute`, which you sign
        /// into `pay` and which is checked again when it is applied.
        fn quote(
            &self,
            payee: AccountNumber,
            symbol: String,
            amount: String,
            reference: String,
            requestSecret: Option<String>,
        ) -> Answer<Quote> {
            let you = self.user()?;
            let value =
                favor::routing::units(&amount).map_err(|_| favor::crypto::INVALID.to_string())?;
            let mut random = [0_u8; 360];
            unsafe {
                psibase::native_raw::getRandom(random.as_mut_ptr(), random.len());
            }
            let (context, encoded_route) = favor::quote(
                you,
                payee,
                &symbol,
                value,
                &reference,
                requestSecret.as_deref(),
                &random,
            )?;
            Ok(Quote {
                amount: decimal(value),
                fee: decimal(context.total - value),
                total: decimal(context.total),
                symbol,
                payee: account_name(payee),
                expires_at: seconds(context.expires_at),
                reference,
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

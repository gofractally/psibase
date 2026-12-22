//! The `minewasm` service's queries.
//!
//! One GraphQL schema, served as pql and nothing else (`psibase::serve_pql`:
//! `POST /pql`, `GET /pql-schema`). No query text is parsed here.
//!
//! WHO IS ANSWERED. What mining runs by and the rounds: anybody. What an
//! account holds in rounds and what it has earned (`held`, `earned`):
//! the account itself, signed in to this app, and nobody else; that is
//! who the service's events of them are sent to. A hash is bytes.
//!
//! A REQUEST ANOTHER APP'S PAGE PASSED ON (`/proxy/minewasm/...` at that
//! app's host) HAS NO USER: the node's HTTP service hands it on as nobody
//! and takes the mark `X-Psibase-Via` off whatever a client sent. That is
//! where the guard lives. There is none here: no request reaches
//! `serveSys` with both a user and another app's host or mark, so a check
//! here would be a branch no test can fail. The service's tests ask
//! through another app's host and hold the rule.
//!
//! Every field but two is read from the service's own tables, which only
//! the service's actions change, each with a UI event that says the new
//! values (`luckyblock_core::ui::LuckyUi`). No field depends on the time:
//! which window is "now" is the asker's to work out. THE TWO: a token's
//! `label` and `precision` are the token service's, where they never
//! change.
//!
//! EVERY ANSWER IS BOUNDED: at most [`MAX_ROUNDS`] rounds (or what an
//! account holds in as many), and a page of what an account holds is at
//! most [`MAX_HELD`] rows.

/// The folder of the app's files that holds its pages.
pub const SITE_FOLDER: &str = "site";

pub const MAX_ROUNDS: usize = 16;
pub const MAX_HELD: usize = 32;

pub const NOT_YOURS: &str = "this is answered to the account itself, signed in to LuckyBlock";
pub const TOO_MANY: &str = "at most 16 rounds are read in one query";

#[psibase::service(name = "minewasm+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use crate::{MAX_HELD, MAX_ROUNDS};
    use minewasm::tables;
    use psibase::services::http_server;
    use psibase::services::tokens::Wrapper as Tokens;
    use psibase::*;

    const MINEWASM: AccountNumber = minewasm::SERVICE;

    /// What a round opened from now on shares, and where the rounds
    /// have got to.
    #[derive(psio::GraphqlObject)]
    struct State {
        /// The token a pot is in, as the token service names it, and its
        /// decimal places.
        token: u32,
        label: String,
        precision: u8,
        /// The pot, in the token's smallest units.
        pot: u64,
        /// The window of the newest round, and of the one opened before
        /// it. 0: none yet.
        newest: u32,
        before: u32,
    }

    #[derive(psio::GraphqlObject)]
    struct Round {
        window: u32,
        seed: Vec<u8>,
        difficulty: u8,
        /// The SHA-256 of the round's program.
        program: Vec<u8>,
        token: u32,
        pot: u64,
        /// The weight of every win taken, and their count.
        weight: u64,
        wins: u32,
        /// The smallest digest of a win so far, and whose: all ones and
        /// no account before the first.
        best: Vec<u8>,
        finder: AccountNumber,
    }

    /// What an account holds in a round, and what its share is worked
    /// out from: the round's token and pot, and the weight of all the
    /// round's wins.
    #[derive(psio::GraphqlObject)]
    struct Held {
        window: u32,
        weight: u64,
        /// The least nonce the account's next win in the round may have.
        next: u64,
        token: u32,
        pot: u64,
        total: u64,
    }

    /// What an account has earned and not claimed. No amount: nothing.
    #[derive(psio::GraphqlObject)]
    struct Earned {
        token: u32,
        amount: u64,
    }

    pub struct Query {
        /// Whose session the request is of; none: nobody's.
        pub user: Option<AccountNumber>,
    }

    impl Query {
        fn own(&self, account: AccountNumber) -> Result<(), String> {
            if self.user == Some(account) {
                Ok(())
            } else {
                Err(crate::NOT_YOURS.to_string())
            }
        }
    }

    /// (A round is kept while anybody holds something in it.)
    fn held_of(rounds: &tables::RoundTable, h: tables::Held) -> Held {
        let (token, pot, total) = rounds
            .get_index_pk()
            .get(&h.window)
            .map_or((0, 0, 0), |r| (r.token, r.pot, r.weight));
        Held {
            window: h.window,
            weight: h.weight,
            next: h.next,
            token,
            pot,
            total,
        }
    }

    #[psio::graphql_object]
    impl Query {
        /// Nothing before mining is started. Changed by `start` and
        /// `setPot` (event `Pot`) and `open` (event `Round`).
        fn state(&self) -> Option<State> {
            let state = tables::StateTable::with_service(MINEWASM)
                .get_index_pk()
                .get(&())?;
            let token = Tokens::call().getToken(state.token);
            Some(State {
                token: state.token,
                label: token.as_ref().map_or(String::new(), |row| {
                    psibase::services::tokens::label_of(state.token, row.issuer)
                }),
                precision: token.map_or(0, |row| row.precision),
                pot: state.pot,
                newest: state.newest,
                before: state.before,
            })
        }

        /// The rounds of these windows, in the order asked: nothing
        /// where no round was opened or the round is paid and gone. At
        /// most 16. Changed by `open` (event `Round`), `submit` (event
        /// `Total`), and where a round's row goes, by `open` and
        /// `credit` (event `Gone`).
        fn rounds(&self, windows: Vec<u32>) -> Result<Vec<Option<Round>>, String> {
            if windows.len() > MAX_ROUNDS {
                return Err(crate::TOO_MANY.to_string());
            }
            let table = tables::RoundTable::with_service(MINEWASM);
            Ok(windows
                .iter()
                .map(|window| {
                    table.get_index_pk().get(window).map(|r| Round {
                        window: r.window,
                        seed: r.seed.to_vec(),
                        difficulty: r.difficulty,
                        program: r.program.to_vec(),
                        token: r.token,
                        pot: r.pot,
                        weight: r.weight,
                        wins: r.wins,
                        best: r.best.to_vec(),
                        finder: r.finder,
                    })
                })
                .collect())
        }

        /// What an account holds and is not yet credited, oldest round
        /// first, from the window after `after`: at most 32. To the
        /// account itself. Changed by `submit` and `credit` (event
        /// `Held`); `total` by anybody's `submit` in the round (event
        /// `Total`).
        fn held(&self, account: AccountNumber, after: Option<u32>) -> Result<Vec<Held>, String> {
            self.own(account)?;
            let from = after.map_or(0, |window| window.saturating_add(1));
            let rounds = tables::RoundTable::with_service(MINEWASM);
            Ok(tables::HeldTable::with_service(MINEWASM)
                .get_index_by_account()
                .range((account, from)..=(account, u32::MAX))
                .take(MAX_HELD)
                .map(|h| held_of(&rounds, h))
                .collect())
        }

        /// What an account holds in the rounds of these windows, in the
        /// order asked: nothing where it holds nothing. At most 16. To
        /// the account itself. Changed as `held` is.
        fn stakes(
            &self,
            account: AccountNumber,
            windows: Vec<u32>,
        ) -> Result<Vec<Option<Held>>, String> {
            self.own(account)?;
            if windows.len() > MAX_ROUNDS {
                return Err(crate::TOO_MANY.to_string());
            }
            let rounds = tables::RoundTable::with_service(MINEWASM);
            let table = tables::HeldTable::with_service(MINEWASM);
            Ok(windows
                .iter()
                .map(|window| {
                    table
                        .get_index_pk()
                        .get(&(*window, account))
                        .map(|h| held_of(&rounds, h))
                })
                .collect())
        }

        /// What an account has earned and not claimed. To the account
        /// itself. Changed by `credit` and `claim` (event `Earned`).
        fn earned(&self, account: AccountNumber) -> Result<Earned, String> {
            self.own(account)?;
            Ok(tables::EarnedTable::with_service(MINEWASM)
                .get_index_pk()
                .get(&account)
                .map_or(
                    Earned {
                        token: 0,
                        amount: 0,
                    },
                    |row| Earned {
                        token: row.token,
                        amount: row.amount,
                    },
                ))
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
        // (A request passed on from another app's page arrives with no user: the header comment.)
        None.or_else(|| serve_pql(&request, &Query { user }))
            // Everything else is a file of the site: the folder `site` of this app's files.
            .or_else(|| serve_site(&request, crate::SITE_FOLDER))
    }
}

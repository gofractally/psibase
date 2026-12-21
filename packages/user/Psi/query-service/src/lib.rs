//! The `psi` service's queries.
//!
//! One GraphQL schema, served as pql and nothing else (`psibase::serve_pql`:
//! `POST /pql`, `GET /pql-schema`). No query text is parsed here.
//!
//! PUBLIC: what the service runs by, its totals, the pools, the days, the
//! budget lines, the bonds' tokens, what falls due and what rolled over.
//! A pool's total is its price.
//! AN ACCOUNT'S OWN: what it paid into pools and days and has not yet
//! taken (`bids`, `btcBids`), answered to that account signed in to this
//! app and to nobody else.
//!
//! Every field but one is read from the service's own tables, which only
//! the service's actions change, each with a UI event that says the new
//! values (`psi_core::ui::PsiUi`). No field depends on the time: which
//! closing or day is "now" is the asker's to work out from the calendar
//! in `config`. THE ONE: `lands` asks the token service where psi's
//! payment to an account would come to rest; no event of psi says it.
//!
//! EVERY ANSWER IS BOUNDED: a range of closings is at most
//! [`MAX_CLOSINGS`] (seven pools each), a range of days at most
//! [`MAX_DAYS`], a list of maturities at most [`MAX_BONDS`], a page of an
//! account's payments at most [`MAX_ROWS`].

pub mod terms;

/// The header the node puts on a request it hands on from another app's
/// host, naming that app.
pub const VIA_HEADER: &str = "X-Psibase-Via";
/// The folder of the app's files that holds its pages.
pub const SITE_FOLDER: &str = "site";

pub const MAX_CLOSINGS: u32 = 12;
pub const MAX_DAYS: u32 = 31;
pub const MAX_BONDS: usize = 64;
pub const MAX_ROWS: usize = 64;
/// The most closings whose maturing bonds one query reads: more than the
/// longest term in moons, so what is still to fall due is one query.
pub const MAX_MATURING: u32 = 128;

#[psibase::service(name = "psi+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use crate::{MAX_BONDS, MAX_CLOSINGS, MAX_DAYS, MAX_MATURING, MAX_ROWS};
    use psi::tables;
    use psibase::services::http_server;
    use psibase::*;

    const PSI: AccountNumber = psi::SERVICE;

    /// What the service runs by.
    #[derive(psio::GraphqlObject)]
    struct Config {
        /// The token of psi.
        token: u32,
        /// The token the daily pool takes; 0: there is no btc pool yet.
        btc: u32,
        /// Closing `n` is at `anchor + n * period` seconds since 1970.
        anchor: u32,
        period: u32,
        /// The seconds of a day: day `n` is from `n * day`.
        day: u32,
        /// The bonds each pool sells, in psi's smallest unit.
        for_sale: u64,
        /// The psi each day's btc pool sells.
        btc_rate: u64,
        /// The decimal places of psi and of every bond.
        precision: u8,
        /// The decimal places of btc; 0 while there is no btc pool. Read
        /// from the token service's record of the token, where they never
        /// change: no event is needed for them beyond `Config`, which says
        /// them when `btc` is set.
        btc_precision: u8,
    }

    /// The service's totals, in the smallest unit of psi (`btc`: of btc).
    #[derive(psio::GraphqlObject, Default)]
    struct Totals {
        /// The psi the service holds to pay from before it issues any.
        reserves: u64,
        /// The bonds of every pool that took a payment.
        sold: u64,
        /// The bonds redeemed. `sold` less this is what is owed.
        redeemed: u64,
        /// The psi paid to budget lines, and to those who paid btc.
        paid_lines: u64,
        paid_btc: u64,
        /// Of what was paid out, the part newly issued: for the budget
        /// lines, for redemptions, for btc.
        minted_lines: u64,
        minted_redeem: u64,
        minted_btc: u64,
        /// The btc the day pools took in.
        btc: u64,
    }

    /// The pool of one term at one closing: `bonds` are sold for `paid`.
    #[derive(psio::GraphqlObject)]
    struct Pool {
        closing: u32,
        /// The term in moons.
        term: u8,
        paid: u64,
        bonds: u64,
    }

    /// A day's btc pool: `psi` is sold for `btc`.
    #[derive(psio::GraphqlObject)]
    struct Day {
        day: u32,
        btc: u64,
        psi: u64,
    }

    /// A budget line: the address `{trustee, beneficiary, kind, tag}` is
    /// due `carried` and `rate` a day from `since`, of which `paidSince`
    /// is paid.
    #[derive(psio::GraphqlObject)]
    struct Line {
        id: u8,
        trustee: AccountNumber,
        beneficiary: AccountNumber,
        kind: u8,
        tag: u64,
        /// Psi a day; 0: the line is ended.
        rate: u64,
        since: u32,
        /// What it was due and not paid when it was last set.
        carried: u64,
        paid_since: u64,
        /// All the line was ever paid, and the part of it newly issued.
        paid: u64,
        minted: u64,
    }

    /// The token of the bond that matures at a closing.
    #[derive(psio::GraphqlObject)]
    struct Bond {
        maturity: u32,
        token: u32,
    }

    /// The bonds that mature at a closing: `sold`, of every pool that
    /// took a payment and matures then, and how many of them were
    /// redeemed.
    #[derive(psio::GraphqlObject)]
    struct Maturing {
        maturity: u32,
        sold: u64,
        redeemed: u64,
    }

    /// From which pool on a kind of pool has its amount still for sale:
    /// `since` is the first closing whose pool of `term` has not sold
    /// (for term 0, the day's btc pool: the first such day). The pool at
    /// a closing `c` not before it sells what `c - since + 1` pools sell.
    #[derive(psio::GraphqlObject)]
    struct Carry {
        /// The term in moons; 0: the day's btc pool.
        term: u8,
        since: u32,
    }

    /// A page of the bonds that have a token, by maturity. `more`: there
    /// are others after the last.
    #[derive(psio::GraphqlObject)]
    struct BondPage {
        rows: Vec<Bond>,
        more: bool,
    }

    /// What an account paid into a pool and has not taken, with the
    /// pool's own totals: the account's bonds are `poolBonds` times
    /// `paid` over `poolPaid`, rounded down.
    #[derive(psio::GraphqlObject)]
    struct Bid {
        closing: u32,
        term: u8,
        paid: u64,
        /// What everybody paid into the pool (event `Pool`).
        pool_paid: u64,
        /// The bonds the pool sells (event `Pool`).
        pool_bonds: u64,
    }

    /// A page of them, by closing then term. `more`: there are others
    /// after the last.
    #[derive(psio::GraphqlObject)]
    struct Bids {
        rows: Vec<Bid>,
        more: bool,
    }

    /// What an account paid into a day's pool and has not taken, with
    /// the day's own totals: the account's psi is `dayPsi` times `paid`
    /// over `dayBtc`, rounded down.
    #[derive(psio::GraphqlObject)]
    struct BtcBid {
        day: u32,
        paid: u64,
        /// The btc everybody paid into the day (event `Day`).
        day_btc: u64,
        /// The psi the day sells (event `Day`).
        day_psi: u64,
    }

    /// A page of them, by day. `more`: there are others after the last.
    #[derive(psio::GraphqlObject)]
    struct BtcBids {
        rows: Vec<BtcBid>,
        more: bool,
    }

    pub struct Query {
        /// Who is signed in to this app; none: anybody.
        pub user: Option<AccountNumber>,
    }

    impl Query {
        fn own(&self, account: AccountNumber) -> Result<(), String> {
            if self.user == Some(account) {
                Ok(())
            } else {
                Err("this is answered to the account itself, signed in to psi".to_string())
            }
        }
    }

    #[psio::graphql_object]
    impl Query {
        /// What the service runs by; null: it has not been started.
        /// Changed by `start` and `setBtc` (event `Config`).
        fn config(&self) -> Option<Config> {
            let c = tables::ConfigTable::with_service(PSI)
                .get_index_pk()
                .get(&())?;
            Some(Config {
                token: c.token,
                btc: c.btc,
                anchor: c.anchor,
                period: c.period,
                day: c.day,
                for_sale: c.for_sale,
                btc_rate: c.btc_rate,
                precision: c.precision,
                btc_precision: match c.btc {
                    0 => 0,
                    btc => psibase::services::tokens::Wrapper::call()
                        .getToken(btc)
                        .map_or(0, |row| row.precision),
                },
            })
        }

        /// Whether what psi pays `account` (a redeemed bond's psi, a day's
        /// psi) would LAND IN ITS OWN BALANCE now; false: it would be held
        /// for it at psi, as `redeem`, `redeemBonds` and `claimDay` then
        /// do. False too before psi is started.
        ///
        /// NOT THIS SERVICE'S STATE: it is the token service's rule for a
        /// deposit by another account (its `canReceive`, which anyone may
        /// ask), as the account set it in its wallet. No event of psi says
        /// it changed: it is asked when a payment is about to be made and
        /// is kept by nobody.
        fn lands(&self, account: AccountNumber) -> bool {
            use psibase::services::tokens::{Address, Wrapper as Tokens, RECEIVE_LANDS};
            tables::ConfigTable::with_service(PSI)
                .get_index_pk()
                .get(&())
                .is_some_and(|c| {
                    Tokens::call().canReceive(c.token, Address::own(PSI), Address::own(account))
                        == RECEIVE_LANDS
                })
        }

        /// The service's totals. Changed by every action that pays in or
        /// out (event `Totals`).
        fn totals(&self) -> Totals {
            match tables::TotalsTable::with_service(PSI)
                .get_index_pk()
                .get(&())
            {
                Some(t) => Totals {
                    reserves: t.reserves,
                    sold: t.sold,
                    redeemed: t.redeemed,
                    paid_lines: t.paid_lines,
                    paid_btc: t.paid_btc,
                    minted_lines: t.minted_lines,
                    minted_redeem: t.minted_redeem,
                    minted_btc: t.minted_btc,
                    btc: t.btc,
                },
                None => Totals::default(),
            }
        }

        /// The pools of the closings `from` to `to`, both included, by
        /// closing then term: those that took a payment (a pool nobody
        /// paid into has no row and sold nothing). At most 12 closings.
        /// Changed by `bid` (event `Pool`).
        fn pools(&self, from: u32, to: u32) -> Result<Vec<Pool>, String> {
            if to < from || to - from >= MAX_CLOSINGS {
                return Err("at most 12 closings are read in one query".to_string());
            }
            Ok(tables::PoolTable::with_service(PSI)
                .get_index_pk()
                .range((from, 0u8)..=(to, u8::MAX))
                .map(|p| Pool {
                    closing: p.closing,
                    term: p.term,
                    paid: p.paid,
                    bonds: p.bonds,
                })
                .collect())
        }

        /// The btc pools of the days `from` to `to`, both included: those
        /// that took a payment. At most 31 days. Changed by `bidBtc`
        /// (event `Day`).
        fn days(&self, from: u32, to: u32) -> Result<Vec<Day>, String> {
            if to < from || to - from >= MAX_DAYS {
                return Err("at most 31 days are read in one query".to_string());
            }
            Ok(tables::DayTable::with_service(PSI)
                .get_index_pk()
                .range(from..=to)
                .map(|d| Day {
                    day: d.day,
                    btc: d.btc,
                    psi: d.psi,
                })
                .collect())
        }

        /// The budget lines, by number: at most 16. Changed by `setLine`
        /// and `payLine` (event `Line`).
        fn lines(&self) -> Vec<Line> {
            tables::LineTable::with_service(PSI)
                .get_index_pk()
                .iter()
                .map(|l| Line {
                    id: l.id,
                    trustee: l.to.trustee,
                    beneficiary: l.to.beneficiary,
                    kind: l.to.kind.value(),
                    tag: l.to.tag.value(),
                    rate: l.rate,
                    since: l.since,
                    carried: l.carried.unwrap_or(0),
                    paid_since: l.paid_since,
                    paid: l.paid,
                    minted: l.minted,
                })
                .collect()
        }

        /// The tokens of the bonds that mature at these closings: one
        /// entry for each, in the order given; null where no token has
        /// been made for that maturity yet. At most 64. Changed by
        /// `claim` (event `Bond`).
        fn bonds(&self, maturities: Vec<u32>) -> Result<Vec<Option<Bond>>, String> {
            if maturities.len() > MAX_BONDS {
                return Err("at most 64 bonds are read in one query".to_string());
            }
            let table = tables::BondTable::with_service(PSI);
            Ok(maturities
                .into_iter()
                .map(|m| {
                    table.get_index_pk().get(&m).map(|b| Bond {
                        maturity: b.maturity,
                        token: b.token,
                    })
                })
                .collect())
        }

        /// Every bond that has a token, by maturity, from after the
        /// maturity `after` where one is given: at most 64, and whether
        /// there are more. A token is never unmade: the list only grows,
        /// by `claim` (event `Bond`).
        fn all_bonds(&self, after: Option<u32>) -> BondPage {
            let table = tables::BondTable::with_service(PSI);
            let from = match after {
                Some(maturity) => std::ops::Bound::Excluded(maturity),
                None => std::ops::Bound::Unbounded,
            };
            let mut rows: Vec<Bond> = table
                .get_index_pk()
                .range((from, std::ops::Bound::Unbounded))
                .take(MAX_ROWS + 1)
                .map(|b| Bond {
                    maturity: b.maturity,
                    token: b.token,
                })
                .collect();
            let more = rows.len() > MAX_ROWS;
            rows.truncate(MAX_ROWS);
            BondPage { rows, more }
        }

        /// What `account` paid into pools and has not taken as tokens or
        /// redeemed, by closing then term, from after the pool
        /// (`afterClosing`, `afterTerm`) where those are given: at most
        /// 64, and whether there are more. For the account itself,
        /// signed in to psi. Changed by `bid`, `claim` and `redeem`
        /// (event `Bid`); a row's `poolPaid` and `poolBonds` by anybody's
        /// `bid` into that pool (event `Pool`, which everybody is sent).
        fn bids(
            &self,
            account: AccountNumber,
            after_closing: Option<u32>,
            after_term: Option<u8>,
        ) -> Result<Bids, String> {
            self.own(account)?;
            let table = tables::BidTable::with_service(PSI);
            let index = table.get_index_pk();
            let from = match after_closing {
                Some(closing) => {
                    std::ops::Bound::Excluded((account, closing, after_term.unwrap_or(u8::MAX)))
                }
                None => std::ops::Bound::Included((account, 0u32, 0u8)),
            };
            let pools = tables::PoolTable::with_service(PSI);
            let pools = pools.get_index_pk();
            let mut rows: Vec<Bid> = index
                .range((
                    from,
                    std::ops::Bound::Included((account, u32::MAX, u8::MAX)),
                ))
                .take(MAX_ROWS + 1)
                .map(|b| {
                    // (A payment is never without its pool: the same action writes both.)
                    let (pool_paid, pool_bonds) = pools
                        .get(&(b.closing, b.term))
                        .map_or((0, 0), |p| (p.paid, p.bonds));
                    Bid {
                        closing: b.closing,
                        term: b.term,
                        paid: b.paid,
                        pool_paid,
                        pool_bonds,
                    }
                })
                .collect();
            let more = rows.len() > MAX_ROWS;
            rows.truncate(MAX_ROWS);
            Ok(Bids { rows, more })
        }

        /// What `account` paid into day pools and has not taken its psi
        /// for, by day, from after `afterDay` where that is given: at
        /// most 64, and whether there are more. For the account itself,
        /// signed in to psi. Changed by `bidBtc` and `claimDay` (event
        /// `BtcBid`); a row's `dayBtc` and `dayPsi` by anybody's `bidBtc`
        /// on that day (event `Day`, which everybody is sent).
        fn btc_bids(
            &self,
            account: AccountNumber,
            after_day: Option<u32>,
        ) -> Result<BtcBids, String> {
            self.own(account)?;
            let table = tables::BtcBidTable::with_service(PSI);
            let index = table.get_index_pk();
            let from = match after_day {
                Some(day) => std::ops::Bound::Excluded((account, day)),
                None => std::ops::Bound::Included((account, 0u32)),
            };
            let days = tables::DayTable::with_service(PSI);
            let days = days.get_index_pk();
            let mut rows: Vec<BtcBid> = index
                .range((from, std::ops::Bound::Included((account, u32::MAX))))
                .take(MAX_ROWS + 1)
                .map(|b| {
                    let (day_btc, day_psi) = days.get(&b.day).map_or((0, 0), |d| (d.btc, d.psi));
                    BtcBid {
                        day: b.day,
                        paid: b.paid,
                        day_btc,
                        day_psi,
                    }
                })
                .collect();
            let more = rows.len() > MAX_ROWS;
            rows.truncate(MAX_ROWS);
            Ok(BtcBids { rows, more })
        }

        /// WHAT FALLS DUE at the closings `from` to `to`, both included,
        /// by closing: the bonds that mature at each (those at which
        /// none do have no row). At most 128 closings. Changed by `bid`
        /// (a pool's first payment), `redeem` and `redeemBonds` (event
        /// `Maturing`).
        fn maturing(&self, from: u32, to: u32) -> Result<Vec<Maturing>, String> {
            if to < from {
                return Ok(Vec::new());
            }
            if to - from >= MAX_MATURING {
                return Err("at most 128 closings are read in one query".to_string());
            }
            Ok(tables::MaturingTable::with_service(PSI)
                .get_index_pk()
                .range(from..=to)
                .map(|m| Maturing {
                    maturity: m.maturity,
                    sold: m.sold,
                    redeemed: m.redeemed,
                })
                .collect())
        }

        /// WHAT ROLLED OVER, by kind of pool: one row for each term, and
        /// one (term 0) for the day's btc pool; at most 8. A pool that
        /// has taken no payment yet sells what one pool sells
        /// (`config.forSale`, `config.btcRate`) for each closing (day)
        /// from `since` to its own. A kind with no row carries nothing:
        /// the service was started before it kept these, and that kind
        /// has taken no payment since. Changed by `start`, `setBtc`, and
        /// a pool's or a day's first payment (event `Carry`).
        fn carry(&self) -> Vec<Carry> {
            tables::CarryTable::with_service(PSI)
                .get_index_pk()
                .iter()
                .take(psi_core::TERMS.len() + 1)
                .map(|row| Carry {
                    term: row.term,
                    since: row.since,
                })
                .collect()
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
        // through the node, is told what anybody is told.
        let root = http_server::Wrapper::call().rootHost(request.host.clone());
        let root = root.to_string_lossy();
        let via_another_app = request
            .headers
            .iter()
            .any(|header| header.matches(crate::VIA_HEADER));
        let user = (!via_another_app
            && request.host.eq_ignore_ascii_case(&format!("{PSI}.{root}")))
        .then_some(user)
        .flatten();

        None.or_else(|| serve_pql(&request, &Query { user }))
            // The terms pages of the tokens this account issues (psi, and each bond).
            .or_else(|| {
                tokens_terms::answer(&crate::terms::Issuer(tokens_terms::OnChain), &request)
            })
            // Everything else is a file of the site: the folder `site` of this app's files.
            .or_else(|| serve_site(&request, crate::SITE_FOLDER))
    }
}

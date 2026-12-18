//! The mining service's queries (gofractally/psibase#2506). Public: the
//! rules, the work to commit to, the windows and the proofs that wait
//! to be paid are all in the service's public actions and events.
//!
//! Hashes and targets are hex here, for people and for JSON. A hash is
//! shown as the hash function gives it; a target and a rate as a number,
//! most significant byte first.

#[psibase::service(name = "mining+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use async_graphql::connection::{Connection, Edge};
    use async_graphql::*;
    use mining::chain::{self, Rows};
    use mining::tables::{EarnedTable, OwedTable, State};
    use mining_core::{commitment, compact, hex, unhex32};
    use psibase::services::tokens::Wrapper as Tokens;
    use psibase::*;

    const MINING: AccountNumber = mining::SERVICE;

    /// What a token is called, by the token service's rule (its query
    /// type `Token.label`): `psibase::services::token_types::label`.
    /// Empty: no such token.
    fn token_label(token: u32) -> String {
        let Some(issuer) = Tokens::call().getToken(token).map(|row| row.issuer) else {
            return String::new();
        };
        psibase::services::tokens::label_of(token, issuer)
    }

    fn state(rows: &Rows) -> Option<State> {
        rows.state.get_index_pk().get(&())
    }

    /// The rules mining runs by, and what a window opened now pays.
    #[derive(SimpleObject)]
    struct Rules {
        window_blocks: u32,
        freshness: u32,
        proof_blocks: u32,
        easiest: String,
        chain_number: u32,
        token: u32,
        /// Decimal text: the token's smallest units.
        pot: String,
        first_window: u32,
        keep: u32,
        /// Of the token service, about that token: how many of an
        /// amount's digits are after the point, and what it is called
        /// (the token service's `label`: "alice.GOLD"; "alice.#7" while
        /// its issuer has not named it; empty: no such token). Shown;
        /// nothing is decided by them.
        precision: u8,
        token_label: String,
        /// WHAT THE POT IS PAID FROM: the service's own balance of that
        /// token now, LESS what accounts have earned and not claimed
        /// (`owed`); decimal text in its smallest units. Windows are
        /// paid from it until it is spent; whoever pays the service
        /// fills it.
        holds: String,
        /// What accounts have earned of that token and not claimed: it
        /// is in the service's balance until they claim it.
        owed: String,
    }

    /// What an account has earned and not claimed: one amount.
    #[derive(SimpleObject)]
    struct Earned {
        account: AccountNumber,
        /// The token it is in; 0 with an amount of 0: nothing to claim.
        token: u32,
        /// Decimal text: the token's smallest units.
        amount: String,
        /// Of the token service, about that token (as `rules`').
        precision: u8,
        token_label: String,
    }

    /// WHAT TO COMMIT TO NOW: the newest block the service has noted
    /// (`note`), the target of its window, and the commitment for an
    /// account.
    #[derive(SimpleObject)]
    struct Work {
        chain_id: String,
        chain_number: u32,
        /// The block to commit to: its id and number.
        block_id: String,
        block_num: u32,
        /// The chain's newest block's number.
        head_num: u32,
        window: u32,
        /// The target of that block's window.
        target: String,
        /// The same as bitcoin's compact form, rounded down.
        bits: u32,
        /// `sha256(chain id ‖ block id ‖ account)`.
        commitment: String,
        /// The last block in which a proof of this commitment is taken.
        fresh_through: u32,
        token: u32,
        pot: String,
    }

    #[derive(SimpleObject)]
    struct Window {
        window: u32,
        target: String,
        token: u32,
        pot: String,
        proofs: u32,
        paid: u32,
        /// It can receive no more proofs: its proofs can be paid.
        closed: bool,
    }

    /// A proof that waits to be paid.
    #[derive(SimpleObject)]
    struct Waiting {
        header: String,
        window: u32,
        account: AccountNumber,
        /// Its window can receive no more proofs: `credit` will take it.
        payable: bool,
    }

    /// One proof asked about by its header's hash.
    #[derive(SimpleObject)]
    struct Asked {
        header: String,
        /// It waits to be credited. False: no such proof waits (it was credited,
        /// or never taken).
        waiting: bool,
        window: u32,
        account: Option<AccountNumber>,
        payable: bool,
        /// What `credit` would add now: the window's pot over its proofs so
        /// far, decimal text. Final once `payable`.
        share: String,
        token: u32,
    }

    #[derive(SimpleObject)]
    struct Rate {
        /// Hashes per block of this chain, rounded down: hex of a
        /// 256-bit number.
        hashes_per_block: String,
        /// The same as a float, for display.
        approx: f64,
        target: String,
        proofs: u32,
        closed: bool,
    }

    #[derive(SimpleObject)]
    struct Share {
        /// This chain's hash rate for the window over bitcoin's, in parts
        /// per billion, rounded down: decimal text.
        parts_per_billion: String,
        bitcoin_height: u32,
        bitcoin_target: String,
        proofs: u32,
        closed: bool,
    }

    #[derive(Default)]
    struct Query;

    #[Object]
    impl Query {
        /// Nothing: mining has not been started on this chain.
        async fn rules(&self) -> Option<Rules> {
            let s = state(&Rows::of(MINING))?;
            let owed = OwedTable::with_service(MINING)
                .get_index_pk()
                .get(&s.token)
                .map_or(0, |o| o.amount);
            Some(Rules {
                window_blocks: s.windowBlocks,
                freshness: s.freshness,
                proof_blocks: s.proofBlocks,
                easiest: hex(&s.easiest),
                chain_number: s.chainNumber,
                token: s.token,
                pot: s.pot.to_string(),
                first_window: s.first,
                keep: s.keep,
                precision: Tokens::call().getToken(s.token).map_or(0, |t| t.precision),
                token_label: token_label(s.token),
                holds: if s.token == 0 {
                    "0".to_string()
                } else {
                    Tokens::call()
                        .getBalance(s.token, MINING)
                        .value
                        .saturating_sub(owed)
                        .to_string()
                },
                owed: owed.to_string(),
            })
        }

        /// WHAT AN ACCOUNT HAS EARNED AND NOT CLAIMED (the service's
        /// `claim` pays it whole). An amount of 0: nothing.
        async fn earned(&self, account: AccountNumber) -> Earned {
            match EarnedTable::with_service(MINING)
                .get_index_pk()
                .get(&account)
            {
                Some(row) => Earned {
                    account,
                    token: row.token,
                    amount: row.amount.to_string(),
                    precision: Tokens::call()
                        .getToken(row.token)
                        .map_or(0, |t| t.precision),
                    token_label: token_label(row.token),
                },
                None => Earned {
                    account,
                    token: 0,
                    amount: "0".to_string(),
                    precision: 0,
                    token_label: String::new(),
                },
            }
        }

        /// Nothing: mining has not been started, or no block the
        /// service has noted is within the freshness limit (`noteDue` is
        /// then true: send `note` and ask again).
        async fn work(&self, account: AccountNumber) -> Option<Work> {
            let rows = Rows::of(MINING);
            let s = state(&rows)?;
            let rules = chain::rules(&s);
            let now = chain::now();
            let block_id = chain::newest_noted(MINING, &now, &rules).0?;
            let block_num = mining_core::block_num(&block_id);
            let window = rules.window_of(block_num);
            let (previous, newest) = chain::targets(&rows, &s, &rules, now.block);
            let target = if window == rules.window_of(now.block) {
                newest.target
            } else {
                previous?.target
            };
            Some(Work {
                chain_id: hex(&now.chain_id),
                chain_number: s.chainNumber,
                block_id: hex(&block_id),
                block_num,
                head_num: now.block.saturating_sub(1),
                window,
                target: hex(&target),
                bits: compact(&target),
                commitment: hex(&commitment(&now.chain_id, &block_id, account.value)),
                fresh_through: block_num + s.freshness,
                token: s.token,
                pot: s.pot.to_string(),
            })
        }

        /// The newest noted block is getting old (older than half the
        /// freshness limit) or there is none: whoever wants work sends
        /// the service's `note`. False where mining has not been started.
        async fn note_due(&self) -> bool {
            let rows = Rows::of(MINING);
            let Some(s) = state(&rows) else { return false };
            chain::newest_noted(MINING, &chain::now(), &chain::rules(&s)).1
        }

        /// The windows that have a row, newest first.
        async fn windows(
            &self,
            first: Option<i32>,
            after: Option<String>,
        ) -> Connection<String, Window> {
            let rows = Rows::of(MINING);
            let Some(s) = state(&rows) else {
                return Connection::new(false, false);
            };
            let rules = chain::rules(&s);
            let block = chain::now().block;
            let most = first.unwrap_or(20).clamp(1, 100) as usize;
            let below = after
                .and_then(|a| a.parse::<u32>().ok())
                .unwrap_or(u32::MAX);
            let index = rows.windows.get_index_pk();
            let mut found = index.range(..below).rev();
            let mut connection = Connection::new(false, false);
            for row in found.by_ref().take(most) {
                let closed = rules.closed(row.window, block);
                connection.edges.push(Edge::new(
                    row.window.to_string(),
                    Window {
                        window: row.window,
                        target: hex(&row.target),
                        token: row.token,
                        pot: row.pot.to_string(),
                        proofs: row.count,
                        paid: row.paid,
                        closed,
                    },
                ));
            }
            connection.has_next_page = found.next().is_some();
            connection
        }

        /// The proofs that wait to be paid, by header hash.
        async fn waiting(
            &self,
            first: Option<i32>,
            after: Option<String>,
        ) -> Connection<String, Waiting> {
            let rows = Rows::of(MINING);
            let Some(s) = state(&rows) else {
                return Connection::new(false, false);
            };
            let rules = chain::rules(&s);
            let block = chain::now().block;
            let most = first.unwrap_or(20).clamp(1, 100) as usize;
            let index = rows.proofs.get_index_pk();
            let mut found = match after.as_deref().and_then(unhex32) {
                Some(after) => {
                    index.range((std::ops::Bound::Excluded(after), std::ops::Bound::Unbounded))
                }
                None => index.range(..),
            };
            let mut connection = Connection::new(false, false);
            for row in found.by_ref().take(most) {
                let payable = rules.closed(row.window, block);
                connection.edges.push(Edge::new(
                    hex(&row.header),
                    Waiting {
                        header: hex(&row.header),
                        window: row.window,
                        account: row.account,
                        payable,
                    },
                ));
            }
            connection.has_next_page = found.next().is_some();
            connection
        }

        /// Up to 32 proofs, by header hash (hex), in the order asked.
        async fn proofs(&self, headers: Vec<String>) -> async_graphql::Result<Vec<Asked>> {
            if headers.len() > 32 {
                return Err("at most 32 proofs are asked about at once".into());
            }
            let rows = Rows::of(MINING);
            let Some(s) = state(&rows) else {
                return Ok(Vec::new());
            };
            let rules = chain::rules(&s);
            let block = chain::now().block;
            let mut out = Vec::new();
            for text in headers {
                let header = unhex32(&text.to_ascii_lowercase())
                    .ok_or("a header's hash is 64 hex digits")?;
                let found = rows
                    .proofs
                    .get_index_pk()
                    .get(&header)
                    .and_then(|p| rows.windows.get_index_pk().get(&p.window).map(|w| (p, w)));
                out.push(match found {
                    Some((p, w)) => Asked {
                        header: hex(&header),
                        waiting: true,
                        window: p.window,
                        account: Some(p.account),
                        payable: rules.closed(p.window, block),
                        share: (w.pot / u64::from(w.count.max(1))).to_string(),
                        token: w.token,
                    },
                    None => Asked {
                        header: hex(&header),
                        waiting: false,
                        window: 0,
                        account: None,
                        payable: false,
                        share: "0".into(),
                        token: 0,
                    },
                });
            }
            Ok(out)
        }

        /// The part of bitcoin's hash power that mined a window (the
        /// service's `hashShare`). Nothing: the window is not kept, or
        /// this chain has no bitcoin relay with headers.
        async fn hash_share(&self, window: u32) -> Option<Share> {
            Query::share(window)
        }

        /// The hash rate that mined a window (the service's `hashRate`).
        /// Nothing: the window is not kept.
        async fn hash_rate(&self, window: u32) -> Option<Rate> {
            let rows = Rows::of(MINING);
            let s = state(&rows)?;
            let rate = chain::hash_rate(&rows, &s, chain::now().block, window)?;
            let approx = rate
                .hashesPerBlock
                .iter()
                .fold(0f64, |acc, b| acc * 256.0 + f64::from(*b));
            Some(Rate {
                hashes_per_block: hex(&rate.hashesPerBlock),
                approx,
                target: hex(&rate.target),
                proofs: rate.proofs,
                closed: rate.closed,
            })
        }
    }

    impl Query {
        /// As the service's `hashShare`, from its rows as they are read here.
        fn share(window: u32) -> Option<Share> {
            let rows = Rows::of(MINING);
            let s = state(&rows)?;
            let rate = chain::hash_rate(&rows, &s, chain::now().block, window)?;
            let (height, target) = chain::bitcoin_target()?;
            Some(Share {
                parts_per_billion: mining_core::hash_share(
                    &rate.target,
                    rate.proofs,
                    s.windowBlocks,
                    &target,
                )
                .to_string(),
                bitcoin_height: height,
                bitcoin_target: hex(&target),
                proofs: rate.proofs,
                closed: rate.closed,
            })
        }
    }

    #[action]
    fn serveSys(request: HttpRequest) -> Option<HttpReply> {
        // The queries, then the site: the pages are the folder `site` of
        // this account's files in the file store (`site-store = "files"`
        // in ../service/Cargo.toml), which an account with a server of its
        // own names itself.
        serve_graphql(&request, Query).or_else(|| psibase::serve_site(&request, "site"))
    }
}

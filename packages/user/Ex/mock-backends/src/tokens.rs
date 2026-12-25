//! The token service as `tokens-contract.md` writes it, for tests on the
//! host: the log of transfers and the one read of a pair's transfers (R3,
//! with its limits), and what the wallet's plugin answers an app (W1, W3,
//! W6). The balances themselves are the model's ledger.

use ex_model::ledger::{flags, kind, Address, Ledger, MAX_PRECISION};
use std::collections::{BTreeMap, BTreeSet};

/// `TransferRecord` (R3): no block number; the time is the seq's high half.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferRecord {
    pub seq: u64,
    pub token: u32,
    pub from: Address,
    pub to: Address,
    pub amount: u64,
    pub flags: u8,
    pub by: String,
    pub memo: String,
    /// The record's data as pjson text; empty: none.
    pub data: String,
}

impl TransferRecord {
    /// `seq.seconds()`.
    pub fn time(&self) -> u32 {
        (self.seq >> 32) as u32
    }
    fn party(&self, account: &str) -> bool {
        [
            &self.from.trustee,
            &self.from.beneficiary,
            &self.to.trustee,
            &self.to.beneficiary,
        ]
        .iter()
        .any(|a| *a == account)
    }
    /// One of the two rows is held by `trustee` for somebody (an own
    /// balance is no such row: it has no trustee's terms).
    fn held_by(&self, trustee: &str) -> bool {
        [&self.from, &self.to]
            .iter()
            .any(|a| a.trustee == trustee && a.kind != kind::OWN)
    }
}

/// `TransferPage { transfers, last, more }`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TransferPage {
    pub transfers: Vec<TransferRecord>,
    /// The last record walked: the next `before`. 0: nothing was walked.
    pub last: u64,
    pub more: bool,
}

/// What `tokens.token(id)` of the wallet's plugin says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenFacts {
    pub precision: u8,
    pub label: String,
    pub listable: bool,
}

#[derive(Debug, Clone, Default)]
pub struct MockTokens {
    /// Ascending by seq.
    pub log: Vec<TransferRecord>,
    in_second: (u32, u32),
    /// THE TRUSTEES WHOSE ROWS LINK THEIR TRANSFERS BY COUNTERPARTY (the
    /// token service's `terms::LINKS`, bit 8 of a row's terms, fixed when
    /// the row opens). A read with a counterparty walks the PAIR'S CHAIN,
    /// which holds the transfers that touched a linked row whose trustee
    /// is one of the two, the other being another account of the transfer
    /// (`Tokens/query-service`, `transfersIn`). A PAIR WITH NO CHAIN IS
    /// ANSWERED AN EMPTY PAGE: nothing is refused.
    /// EMPTY IS THE EXCHANGE OF TODAY: `ex` opens its rows without the
    /// bit (`service/src/rules.rs`, `TERMS_SPOT`), so no pair of `ex` and
    /// a person has a chain and a person's transfers with it read EMPTY
    /// on a chain. A trustee named here is answered as if every row of
    /// its had the bit: only this crate's own tests name one; the plugin's
    /// name none (the history reader reads the person's transfers from
    /// the wallet: [`MockTokens::transfers_with`]), nor does the join,
    /// which holds this to the chain.
    pub links: BTreeSet<String>,
    /// A READ THAT DOES NOT COME BACK: the call ends the request in these
    /// words, as a service's abort does (the node answers 500 with them).
    /// NO TOKEN SERVICE OF TODAY ENDS `transfersIn` FOR A PARTY'S OWN
    /// SERVICE (it did before its pairs' chains: "<party> has not turned
    /// on its counterparty index"). What a node still answers 500 for is
    /// a run of a query that it could not finish. Set, with words of
    /// their own, by the tests of what a plugin and a view do with a list
    /// that could not be read.
    pub ends: Option<String>,
    /// How many records of a chain ONE call walks at most (the real one:
    /// 512 entries): a page may come short, or empty, with `more` true.
    pub walk_cap: usize,
    /// The names tokens were given, by id (a label only).
    pub labels: BTreeMap<u32, String>,
    /// How often `transfers_in` was called.
    pub calls: u32,
}

/// The most records a call gives.
pub const PAGE_MAX: u32 = 100;

impl MockTokens {
    pub fn new() -> MockTokens {
        MockTokens {
            walk_cap: 512,
            ..MockTokens::default()
        }
    }

    /// A transfer is logged at `time`: its seq (greater than every seq
    /// before it; the time in the high half).
    pub fn record(
        &mut self,
        time: u32,
        token: u32,
        from: &Address,
        to: &Address,
        amount: u64,
        by: &str,
        memo: &str,
        data: &str,
    ) -> u64 {
        if self.in_second.0 != time {
            self.in_second = (time, 0);
        }
        self.in_second.1 += 1;
        let seq = ((time as u64) << 32) | self.in_second.1 as u64;
        assert!(
            self.log.last().is_none_or(|last| last.seq < seq),
            "time went back"
        );
        self.log.push(TransferRecord {
            seq,
            token,
            from: from.clone(),
            to: to.clone(),
            amount,
            flags: 0,
            by: by.into(),
            memo: memo.into(),
            data: data.into(),
        });
        seq
    }

    /// `transfersIn(party, token_id?, counterparty?, before, limit)`:
    /// DESCENDING from `before` (0: from the newest); a `limit` above
    /// [`PAGE_MAX`] is [`PAGE_MAX`], as the service has it. With a
    /// counterparty: the pair's chain ([`MockTokens::links`]), an empty
    /// page where the pair has none. `Err`: only [`MockTokens::ends`].
    pub fn transfers_in(
        &mut self,
        party: &str,
        token: Option<u32>,
        counterparty: Option<&str>,
        before: u64,
        limit: u32,
    ) -> Result<TransferPage, String> {
        self.calls += 1;
        let limit = limit.min(PAGE_MAX);
        if let Some(why) = &self.ends {
            return Err(why.clone());
        }
        // (A pair's chain: a linked row of one of the two is at an end of
        // the transfer, and the other is an account of it.)
        let links = &self.links;
        let chained = |r: &TransferRecord, other: &str| {
            [(party, other), (other, party)]
                .iter()
                .any(|(trustee, with)| {
                    links.contains(*trustee) && r.held_by(trustee) && r.party(with)
                })
        };
        let chain = self
            .log
            .iter()
            .rev()
            .filter(|r| r.party(party) && counterparty.is_none_or(|c| chained(r, c)))
            .filter(|r| before == 0 || r.seq < before);
        let mut page = TransferPage::default();
        let mut walked = 0;
        for record in chain {
            if page.transfers.len() == limit as usize || walked == self.walk_cap {
                page.more = true;
                break;
            }
            walked += 1;
            page.last = record.seq;
            // (The token is a filter applied WHILE walking.)
            if token.is_none_or(|t| t == record.token) {
                page.transfers.push(record.clone());
            }
        }
        Ok(page)
    }

    /// What the wallet's plugin knows of a token. A precision is at most 8.
    pub fn token(&self, ledger: &Ledger, id: u32) -> Option<TokenFacts> {
        let t = ledger.tokens.get(&id)?;
        assert!(t.precision <= MAX_PRECISION);
        Some(TokenFacts {
            precision: t.precision,
            label: self
                .labels
                .get(&id)
                .cloned()
                .unwrap_or_else(|| format!("{}.#{id}", t.issuer)),
            listable: t.flags & flags::LISTABLE == flags::LISTABLE
                && t.may_proxy & (flags::PROXY_TRANSFER | flags::PROXY_ACCEPT) == 0,
        })
    }
}

// ------------------------------------------------------------------
// THE WALLET PLUGIN'S THREE LIVE FIELDS FOR ANOTHER APP (Tokens' draft
// branch claude/tokens-wallet-live, its client plugin's schema): `heldBy`,
// `userBalances`, `tokens`. Answered here as the JSON of what a query
// selecting every field of them reads. A test answers them again after a
// block, as the plugin does when a row changed.

/// An amount as the token writes it: decimal text with the token's places.
pub fn decimal(atoms: u64, precision: u8) -> String {
    let unit = 10u64.pow(precision as u32);
    match precision {
        0 => atoms.to_string(),
        _ => format!(
            "{}.{:0width$}",
            atoms / unit,
            atoms % unit,
            width = precision as usize
        ),
    }
}

impl MockTokens {
    /// `heldBy(tokens)`: the rows whose trustee is `app` (the broker's word
    /// for who asks, never an argument) and whose beneficiary is `user`: in
    /// the order of the tokens asked, each token's by kind and tag; a row
    /// kept at zero is listed at "0", a removed row is not. `changed`: the
    /// seq of the last transfer on the row among those made after
    /// `known_since` (when the wallet's plugin started), else null.
    pub fn held_by(
        &self,
        ledger: &Ledger,
        app: &str,
        user: Option<&str>,
        tokens: &[u32],
        known_since: u64,
    ) -> Result<serde_json::Value, String> {
        let user = user.ok_or("not-signed-in")?;
        if tokens.len() > 100 {
            return Err("at most 100 tokens".into());
        }
        let mut rows = Vec::new();
        for token in tokens {
            let Some(facts) = ledger.tokens.get(token) else {
                continue;
            };
            let mut of_token: Vec<(&Address, &ex_model::ledger::Row)> = ledger
                .rows
                .iter()
                .filter(|((a, t), _)| t == token && a.trustee == app && a.beneficiary == user)
                .map(|((a, _), row)| (a, row))
                .collect();
            of_token.sort_by_key(|(a, _)| (a.kind, a.tag));
            for (a, row) in of_token {
                let changed = self
                    .log
                    .iter()
                    .rev()
                    .find(|r| r.token == *token && (r.from == *a || r.to == *a))
                    .map(|r| r.seq)
                    .filter(|seq| *seq > known_since);
                rows.push(serde_json::json!({
                    "tokenId": token, "kind": a.kind, "tag": a.tag, "amount": decimal(row.amount, facts.precision),
                    "terms": row.terms, "frozen": row.frozen, "changed": changed,
                }));
            }
        }
        Ok(serde_json::json!({ "rows": rows, "more": false }))
    }

    /// `userBalances(tokens)`: the person's OWN balance of each token, in
    /// the order given, null for a number that is no token's; only with the
    /// read grant (`not-granted` otherwise: a query asks the person nothing).
    pub fn user_balances(
        &self,
        ledger: &Ledger,
        user: Option<&str>,
        granted: bool,
        tokens: &[u32],
    ) -> Result<serde_json::Value, String> {
        let user = user.ok_or("not-signed-in")?;
        if !granted {
            return Err("not-granted".into());
        }
        if tokens.len() > 100 {
            return Err("at most 100 tokens".into());
        }
        Ok(tokens
            .iter()
            .map(|token| {
                ledger.tokens.get(token).map(|facts| {
                    let units = ledger.balance(&Address::wallet(user), *token);
                    serde_json::json!({ "units": units, "text": decimal(units, facts.precision) })
                })
            })
            .collect())
    }

    /// `tokens(ids)`: public; null at a miss; more than 100 is a failure.
    pub fn tokens(&self, ledger: &Ledger, ids: &[u32]) -> Result<Vec<Option<TokenFacts>>, String> {
        if ids.len() > 100 {
            return Err("at most 100 tokens".into());
        }
        Ok(ids.iter().map(|id| self.token(ledger, *id)).collect())
    }
}

// ------------------------------------------------------------------
// THE WALLET PLUGIN'S READ OF THE PERSON'S TRANSFERS AN APP TOOK PART IN:
// the live field `transfersWith(token, first, after)` and the call
// `transfers_with_app` (Tokens' client plugin, `plugin::transfers_with`).
// A page of THE PERSON'S OWN HISTORY is read, and of it only the transfers
// with the asking app as a party are kept. No row needs a link for it.

/// One transfer of such a page: the wallet's `AppTransfer`. Its accounts
/// are still the model's names here: an `AppTransfer`'s accounts are TEXT
/// of which equal text is not promised (a spelling, or the `#` text of a
/// number), and which text an answer writes is the host's to say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppTransfer {
    /// The transfer's number: its place in the person's history.
    pub seq: u64,
    /// The high half of `seq`.
    pub time: u32,
    pub token: u32,
    pub from: Address,
    pub to: Address,
    /// What moved, in the token's smallest unit.
    pub units: u64,
    /// The same as decimal text with the token's places.
    pub amount: String,
    pub flags: u8,
    pub by: String,
    pub memo: String,
    /// The bytes the transfer carried (pjson); empty: none.
    pub data: Vec<u8>,
}

/// A page of [`MockTokens::transfers_with`], newest first.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AppTransfers {
    pub transfers: Vec<AppTransfer>,
    /// `pageInfo.endCursor`. Where older entries were not read: the number
    /// of the last entry READ, which may be one the page left out (the
    /// next `after`). Else the last transfer of the page; none: an empty
    /// page.
    pub end: Option<u64>,
    /// `pageInfo.hasNextPage`: older entries of the person's history were
    /// not read.
    pub more: bool,
}

impl MockTokens {
    /// `transfersWith(token, first, after)`: `first` entries (at least 1,
    /// at most [`PAGE_MAX`]) of `user`'s OWN history are read, after the
    /// entry `after` (none: from the newest), newest first, and those in
    /// which `app` (the broker's word for who asks, never an argument) is
    /// the trustee or the beneficiary of either address are kept. So A
    /// PAGE MAY HOLD FEWER THAN WERE READ, OR NONE, WITH `more` TRUE: the
    /// person's other transfers are read past. `token` 0 is every token;
    /// another number reads the person's history of that token alone.
    /// `Err`: nobody is signed in (`not-signed-in`), or the node ended the
    /// read ([`MockTokens::ends`]: the field fails in the node's words).
    pub fn transfers_with(
        &self,
        ledger: &Ledger,
        app: &str,
        user: Option<&str>,
        token: u32,
        first: u32,
        after: Option<u64>,
    ) -> Result<AppTransfers, String> {
        let user = user.ok_or("not-signed-in")?;
        if let Some(why) = &self.ends {
            return Err(why.clone());
        }
        let first = first.clamp(1, PAGE_MAX) as usize;
        let mut history = self
            .log
            .iter()
            .rev()
            .filter(|r| r.party(user) && (token == 0 || r.token == token))
            .filter(|r| after.is_none_or(|after| r.seq < after));
        let read: Vec<&TransferRecord> = history.by_ref().take(first).collect();
        let more = history.next().is_some();
        let transfers: Vec<AppTransfer> = read
            .iter()
            .filter(|r| r.party(app))
            .map(|r| {
                Ok(AppTransfer {
                    seq: r.seq,
                    time: r.time(),
                    token: r.token,
                    from: r.from.clone(),
                    to: r.to.clone(),
                    units: r.amount,
                    amount: decimal(
                        r.amount,
                        ledger.tokens.get(&r.token).map_or(0, |t| t.precision),
                    ),
                    flags: r.flags,
                    by: r.by.clone(),
                    memo: r.memo.clone(),
                    data: match r.data.as_str() {
                        "" => Vec::new(),
                        text => psio::pjson_json::from_json(text)
                            .map_err(|_| format!("a transfer's data is no pjson: {text}"))?,
                    },
                })
            })
            .collect::<Result<_, String>>()?;
        let end = match more {
            true => read.last().map(|r| r.seq),
            false => transfers.last().map(|t| t.seq),
        };
        Ok(AppTransfers {
            transfers,
            end,
            more,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(n: u32) -> MockTokens {
        let mut t = MockTokens::new();
        for i in 0..n {
            t.record(
                100 + i / 3,
                if i % 2 == 0 { 1 } else { 2 },
                &Address::wallet("alice"),
                &Address::spot("alice"),
                1 + i as u64,
                "alice",
                "deposit",
                "",
            );
        }
        t
    }

    #[test]
    fn a_seq_grows_and_carries_the_time_in_its_high_half() {
        let t = filled(7);
        assert!(t.log.windows(2).all(|w| w[0].seq < w[1].seq));
        assert_eq!(t.log[4].time(), 101);
    }

    /// The token service of today (`Tokens/query-service`, `transfersIn`
    /// with a counterparty): a pair with no chain is answered an EMPTY
    /// page and nothing is refused; a trustee whose rows link their
    /// transfers is answered the pair's chain, from either end of it.
    #[test]
    fn a_pair_whose_rows_are_not_linked_reads_empty_and_a_linked_pair_reads_its_chain() {
        let mut t = filled(3);
        // (bob and the exchange: a transfer that alice has no part in.)
        t.record(
            200,
            1,
            &Address::wallet("bob"),
            &Address::spot("bob"),
            9,
            "bob",
            "deposit",
            "",
        );
        assert_eq!(
            t.transfers_in("ex", None, Some("alice"), 0, 10),
            Ok(TransferPage::default()),
            "no row of the exchange is linked: an empty page, no refusal"
        );
        t.links.insert("ex".into());
        let seqs = |page: TransferPage| page.transfers.iter().map(|r| r.seq).collect::<Vec<u64>>();
        let alices: Vec<u64> = t.log[..3].iter().rev().map(|r| r.seq).collect();
        assert_eq!(
            seqs(t.transfers_in("ex", None, Some("alice"), 0, 10).unwrap()),
            alices
        );
        // One chain serves both accounts of the pair.
        assert_eq!(
            seqs(t.transfers_in("alice", None, Some("ex"), 0, 10).unwrap()),
            alices
        );
        assert_eq!(
            seqs(t.transfers_in("ex", None, Some("bob"), 0, 10).unwrap()),
            [t.log[3].seq]
        );
        // A transfer between a person's own balances touches no row of the exchange: on no chain of its.
        t.record(
            201,
            1,
            &Address::wallet("alice"),
            &Address::wallet("bob"),
            4,
            "alice",
            "",
            "",
        );
        assert_eq!(
            seqs(t.transfers_in("ex", None, Some("alice"), 0, 10).unwrap()),
            alices
        );
        assert_eq!(
            seqs(t.transfers_in("alice", None, Some("ex"), 0, 10).unwrap()),
            alices,
            "read from alice's end too: her own transfer to bob is not hers with the exchange"
        );
        // A linked trustee the two never met through: no chain, an empty page.
        assert_eq!(
            t.transfers_in("ex", None, Some("carol"), 0, 10),
            Ok(TransferPage::default())
        );
    }

    /// A read that does not come back ends in the words set, whatever is asked.
    #[test]
    fn a_read_that_ends_the_request_says_the_words_set_and_gives_no_page() {
        let mut t = filled(3);
        t.links.insert("ex".into());
        t.ends = Some("the run was ended".into());
        assert_eq!(
            t.transfers_in("ex", None, Some("alice"), 0, 10),
            Err("the run was ended".to_string())
        );
        assert_eq!(
            t.transfers_in("ex", None, None, 0, 10),
            Err("the run was ended".to_string())
        );
        assert_eq!(t.calls, 2, "a call that ended is a call");
        t.ends = None;
        assert_eq!(
            t.transfers_in("ex", None, Some("alice"), 0, 10)
                .unwrap()
                .transfers
                .len(),
            3
        );
    }

    #[test]
    fn the_walk_is_newest_first_from_before_with_at_most_a_hundred_and_says_more() {
        let mut t = filled(250);
        // (A limit above the most is the most, as the service has it: not a refusal.)
        let first = t.transfers_in("ex", None, None, 0, 4_000).unwrap();
        assert_eq!((first.transfers.len(), first.more), (100, true));
        assert!(first.transfers.windows(2).all(|w| w[0].seq > w[1].seq));
        assert_eq!(first.last, first.transfers[99].seq);
        let second = t.transfers_in("ex", None, None, first.last, 100).unwrap();
        assert_eq!(second.transfers[0].seq, t.log[149].seq);
        let third = t.transfers_in("ex", None, None, second.last, 100).unwrap();
        assert_eq!((third.transfers.len(), third.more), (50, false));
    }

    /// alice's history: deposits to the exchange (every third entry) among
    /// her transfers to bob, which the exchange has no part in.
    fn mixed(n: u32) -> (MockTokens, Ledger) {
        let mut t = MockTokens::new();
        for i in 0..n {
            let to = match i % 3 {
                0 => Address::spot("alice"),
                _ => Address::wallet("bob"),
            };
            t.record(
                100 + i,
                1,
                &Address::wallet("alice"),
                &to,
                1 + i as u64,
                "alice",
                "",
                "",
            );
        }
        // (bob's own deposit: no entry of alice's history.)
        t.record(
            900,
            1,
            &Address::wallet("bob"),
            &Address::spot("bob"),
            5,
            "bob",
            "",
            "",
        );
        let mut ledger = Ledger::default();
        ledger
            .create(
                1,
                ex_model::ledger::Token {
                    precision: 2,
                    flags: 0,
                    may_proxy: 0,
                    issuer: "issuer".into(),
                    supply: 0,
                    denies_ex: false,
                },
            )
            .unwrap();
        (t, ledger)
    }

    #[test]
    fn an_apps_page_keeps_only_its_transfers_of_the_entries_read_and_goes_on_from_the_last_read() {
        let (t, ledger) = mixed(10);
        let seq = |i: usize| t.log[i].seq;
        let page = t
            .transfers_with(&ledger, "ex", Some("alice"), 0, 4, None)
            .unwrap();
        // The newest four of ALICE'S entries are 9, 8, 7, 6 (bob's deposit is not hers); the exchange's: 9, 6.
        let seqs: Vec<u64> = page.transfers.iter().map(|x| x.seq).collect();
        assert_eq!(seqs, [seq(9), seq(6)]);
        assert_eq!((page.end, page.more), (Some(seq(6)), true));
        assert_eq!(page.transfers[0].time, 109);
        assert_eq!(
            (page.transfers[0].units, page.transfers[0].amount.as_str()),
            (10, "0.10")
        );
        // A SHORT PAGE: entries 5, 4 are read; the exchange's are none of them; the page goes on from 4.
        let short = t
            .transfers_with(&ledger, "ex", Some("alice"), 0, 2, page.end)
            .unwrap();
        assert_eq!(
            (short.transfers.len(), short.end, short.more),
            (0, Some(seq(4)), true),
            "an empty page with more: the next page goes on from the last entry READ"
        );
        // The rest: 3, 2, 1, 0; the exchange's: 3, 0. Nothing older: the end is the page's last transfer.
        let rest = t
            .transfers_with(&ledger, "ex", Some("alice"), 0, 100, short.end)
            .unwrap();
        let seqs: Vec<u64> = rest.transfers.iter().map(|x| x.seq).collect();
        assert_eq!(seqs, [seq(3), seq(0)]);
        assert_eq!((rest.end, rest.more), (Some(seq(0)), false));
    }

    #[test]
    fn an_apps_page_reads_at_most_a_hundred_entries_and_one_at_the_least() {
        let (t, ledger) = mixed(250);
        let page = t
            .transfers_with(&ledger, "ex", Some("alice"), 0, 4_000, None)
            .unwrap();
        // Entries 249..=150 are read: the exchange's are those with i % 3 == 0, 34 of them.
        assert_eq!((page.transfers.len(), page.more), (34, true));
        assert_eq!(page.end, Some(t.log[150].seq));
        let one = t
            .transfers_with(&ledger, "ex", Some("alice"), 0, 0, None)
            .unwrap();
        assert_eq!(
            (one.transfers.len(), one.end, one.more),
            (1, Some(t.log[249].seq), true)
        );
    }

    #[test]
    fn an_apps_page_is_of_nobody_signed_out_and_empty_of_a_person_without_entries() {
        let (mut t, ledger) = mixed(3);
        assert_eq!(
            t.transfers_with(&ledger, "ex", None, 0, 100, None),
            Err("not-signed-in".to_string())
        );
        assert_eq!(
            t.transfers_with(&ledger, "ex", Some("carol"), 0, 100, None),
            Ok(AppTransfers::default())
        );
        // One token's history alone.
        assert_eq!(
            t.transfers_with(&ledger, "ex", Some("alice"), 2, 100, None),
            Ok(AppTransfers::default())
        );
        t.ends = Some("the run was ended".into());
        assert_eq!(
            t.transfers_with(&ledger, "ex", Some("alice"), 0, 100, None),
            Err("the run was ended".to_string())
        );
    }

    /// The data of a transfer is answered as the bytes the transfer
    /// carried: the pjson of the text the model wrote.
    #[test]
    fn an_apps_transfer_carries_its_data_as_bytes() {
        let (mut t, ledger) = mixed(0);
        t.record(
            950,
            1,
            &Address::spot("alice"),
            &Address::wallet("alice"),
            3,
            "ex",
            "",
            r#"{"v":1,"w":"move","mk":7}"#,
        );
        let page = t
            .transfers_with(&ledger, "ex", Some("alice"), 0, 100, None)
            .unwrap();
        let said: serde_json::Value =
            serde_json::from_str(&psio::pjson_json::to_json(&page.transfers[0].data).unwrap())
                .unwrap();
        assert_eq!(said, serde_json::json!({ "v": 1, "w": "move", "mk": 7 }));
        assert_eq!(page.transfers[0].by, "ex");
    }

    #[test]
    fn a_page_of_one_token_comes_short_with_more() {
        let mut t = filled(40);
        t.walk_cap = 10;
        let page = t.transfers_in("ex", Some(2), None, 0, 100).unwrap();
        assert_eq!((page.transfers.len(), page.more), (5, true));
        assert_eq!(page.last, t.log[30].seq);
    }
}

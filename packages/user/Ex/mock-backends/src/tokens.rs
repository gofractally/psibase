//! The token service as `tokens-contract.md` writes it, for tests on the
//! host: the log of transfers and the one read of a pair's transfers (R3,
//! with its limits), and what the wallet's plugin answers an app (W1, W3,
//! W6). The balances themselves are the model's ledger.

use ex_model::ledger::{flags, Address, Ledger, MAX_PRECISION};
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
    /// The parties for which a read with a counterparty is ANSWERED.
    /// EMPTY IS THE TOKEN SERVICE OF TODAY: it refuses every read that
    /// names a counterparty, for every party ("<party> has not turned on
    /// its counterparty index"), its links per pair being not built, and
    /// it has no action that turns anything on. A party named here is
    /// answered as its `transfersIn` says it will be once they are: only
    /// the plugin's own tests name one (the history reader has nothing
    /// else to read); the join names none, and holds this to the chain.
    pub counterparty_index: BTreeSet<String>,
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
    /// [`PAGE_MAX`] is [`PAGE_MAX`], as the service has it.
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
        if counterparty.is_some() && !self.counterparty_index.contains(party) {
            return Err(format!("{party} has not turned on its counterparty index"));
        }
        let chain = self
            .log
            .iter()
            .rev()
            .filter(|r| r.party(party) && counterparty.is_none_or(|c| r.party(c)))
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

    #[test]
    fn a_counterparty_is_refused_for_a_party_that_did_not_turn_its_index_on() {
        let mut t = filled(3);
        assert_eq!(
            t.transfers_in("ex", None, Some("alice"), 0, 10)
                .unwrap_err(),
            "ex has not turned on its counterparty index"
        );
        t.counterparty_index.insert("ex".into());
        assert_eq!(
            t.transfers_in("ex", None, Some("alice"), 0, 10)
                .unwrap()
                .transfers
                .len(),
            3
        );
        assert!(t
            .transfers_in("ex", None, Some("bob"), 0, 10)
            .unwrap()
            .transfers
            .is_empty());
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

    #[test]
    fn a_page_of_one_token_comes_short_with_more() {
        let mut t = filled(40);
        t.walk_cap = 10;
        let page = t.transfers_in("ex", Some(2), None, 0, 100).unwrap();
        assert_eq!((page.transfers.len(), page.more), (5, true));
        assert_eq!(page.last, t.log[30].seq);
    }
}

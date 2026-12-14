//! The ETH bridge's queries as GraphQL (`/graphql`, and `/pql` for the
//! same root sent packed): what a client plugin reads.
//!
//! Every list is a connection, read a page at a time in the order of its
//! key (`first` rows after `after`, or `last` rows before `before`), at
//! most [`MAX_ROWS`] rows a page. No list has a count: that would be a
//! read of all of it; `pageInfo.hasNextPage` says there is more. A cursor
//! is the row's id as digits.
//!
//! WHO IS ANSWERED WHAT. The chain's content is private: only what is
//! listed here as public is answered to anybody.
//!
//! - An account's own rows, to that account and nobody else: `deposits`,
//!   `deposit`, `withdrawals`, `withdrawal`, `heldFor`. "That account" is
//!   the session of THIS app's own host (`Query::user`: no request that
//!   came through another app's host, see `lib.rs`). `deposits` and
//!   `withdrawals` REQUIRE `owner` and read that account's own stretch of
//!   the by-owner index: there is no list of everybody's, for anybody.
//!   (That Ethereum's log shows a deposit's recipient and amount does not
//!   make this a list of every account's; and which Ethereum address an
//!   account withdraws to is on no chain but this one.)
//! - Public, because the bridge cannot work without it or because it is
//!   the bridge's own and no account's: `state` (settings, totals, custody
//!   keys, the relay), `header`, `accountNumber` (arithmetic on a name),
//!   `depositCredited` (whether a deposit of the vault's, by the VAULT's
//!   id, was proved here: what whoever publishes proofs must know, and
//!   what the `deposit` action tells any sender anyway by refusing a
//!   second proof), and `batches` / `batch`: a batch's status, signature
//!   counts, digest, total and the payments it makes on Ethereum
//!   (addresses and amounts: what the three signers sign and what the
//!   call that anybody may send to Ethereum carries). A batch does NOT
//!   say which request, and so which account, a payment is of: an account
//!   finds its own payment by its own withdrawal's `batch`.
//!
//! Nothing here reads a balance: what an account can spend is the token
//! service's to say, to that account.
//!
//! 64-bit numbers (ids, amounts in 10-gwei units, slots) are decimal
//! digits in a string: a JSON number cannot hold them.
//!
//! No field says the head block: the node stamps every reply with the
//! block it was read at (`Psibase-Block`, `Psibase-Block-Id`).

use async_graphql::connection::{Connection, Edge};
use async_graphql::{Object, OutputType, SimpleObject};
use psibase::*;

/// The most rows one page returns.
pub const MAX_ROWS: usize = 100;
/// The rows of a page when neither `first` nor `last` is given.
pub const DEFAULT_ROWS: usize = 25;

/// One page of a list whose key is a 64-bit id: where it starts and
/// ends (both inclusive), how many rows, and from which end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slice {
    pub low: u64,
    pub high: u64,
    pub limit: usize,
    pub from_end: bool,
    /// Nothing can be in it (a cursor at the list's edge).
    pub empty: bool,
    pub had_after: bool,
    pub had_before: bool,
}

/// A cursor: an id as digits, nothing else.
pub fn id_from_cursor(text: &str) -> Option<u64> {
    if text.is_empty() || text.len() > 20 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// What was asked of a list, as a slice of it.
pub fn slice(
    first: Option<i32>,
    last: Option<i32>,
    before: &Option<String>,
    after: &Option<String>,
) -> Result<Slice, &'static str> {
    if first.is_some() && last.is_some() {
        return Err("give `first` or `last`, not both");
    }
    let read = |given: &Option<String>| match given {
        None => Ok(None),
        Some(text) => id_from_cursor(text)
            .map(Some)
            .ok_or("not a cursor of this list"),
    };
    let (after, before) = (read(after)?, read(before)?);
    let rows = |asked: i32| (asked.max(0) as usize).min(MAX_ROWS);
    let (limit, from_end) = match (first, last) {
        (_, Some(last)) => (rows(last), true),
        (Some(first), None) => (rows(first), false),
        (None, None) => (DEFAULT_ROWS, false),
    };
    let mut empty = false;
    let low = match after {
        None => 0,
        Some(u64::MAX) => {
            empty = true;
            u64::MAX
        }
        Some(id) => id + 1,
    };
    let high = match before {
        None => u64::MAX,
        Some(0) => {
            empty = true;
            0
        }
        Some(id) => id - 1,
    };
    if low > high {
        empty = true;
    }
    Ok(Slice {
        low,
        high,
        limit,
        from_end,
        empty,
        had_after: after.is_some(),
        had_before: before.is_some(),
    })
}

/// A page as a connection. `rows` are at most `limit + 1` rows taken
/// from the slice's end it is read from, in the order they were read;
/// the one past the limit only says that there is more.
pub fn connection<R, N: OutputType>(
    slice: &Slice,
    mut rows: Vec<R>,
    id: impl Fn(&R) -> u64,
    node: impl Fn(R) -> N,
) -> Connection<String, N> {
    let more = rows.len() > slice.limit;
    rows.truncate(slice.limit);
    if slice.from_end {
        rows.reverse();
    }
    let (previous, next) = if slice.from_end {
        (more, slice.had_before)
    } else {
        (slice.had_after, more)
    };
    let mut connection = Connection::new(previous, next);
    connection.edges.extend(
        rows.into_iter()
            .map(|row| Edge::new(id(&row).to_string(), node(row))),
    );
    connection
}

/// The bridge's settings and totals.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct Config {
    pub chain_id: String,
    pub deployment: String,
    /// The vault's address: 40 hex digits, no `0x`.
    pub vault: String,
    pub code_hash: String,
    pub token: u32,
    pub treasury: String,
    pub fee_bps: u32,
    pub publisher_bps: u32,
    pub withdrawal_fee: String,
    pub batch_size: u32,
    pub next_request: String,
    pub next_batch: String,
    /// The batch that is outstanding, if one is.
    pub active: Option<String>,
    pub reserve: String,
    pub liability: String,
    pub escrow: String,
    pub paused: bool,
}

/// One of the three custody keys.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct Custody {
    pub index: u32,
    pub key: u32,
    pub provider: String,
    pub public: String,
    pub address: String,
}

/// The Ethereum relay's state.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct Relay {
    pub network: String,
    pub checkpoint: String,
    pub period: String,
    pub finalized_slot: String,
    pub finalized_root: String,
    pub paused: bool,
    pub reason: String,
}

/// Everything a page shows that is not a list.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct State {
    /// None: the bridge is not initialized.
    pub config: Option<Config>,
    pub custody: Vec<Custody>,
    pub relay: Option<Relay>,
    /// The selector of the vault's `deposit(uint64)`: 8 hex digits.
    pub deposit_selector: String,
    /// The selector of the vault's `claimFor(address)`.
    pub claim_selector: String,
    pub vault_code_hash: String,
    /// The chain's time at the block this was read at: seconds since 1970.
    pub now: String,
}

/// A credited deposit.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct Deposit {
    pub id: String,
    pub owner: String,
    pub amount: String,
    pub credited: String,
    pub fee: String,
    pub bounty: String,
    pub publisher: String,
    pub block: String,
    pub transaction_index: String,
    pub log_index: u32,
}

impl Deposit {
    fn new(row: ethbridge::Deposit) -> Deposit {
        Deposit {
            id: row.id.to_string(),
            owner: row.owner.to_string(),
            amount: row.amount.to_string(),
            credited: row.credited.to_string(),
            fee: row.fee.to_string(),
            bounty: row.bounty.to_string(),
            publisher: row.publisher.to_string(),
            block: row.block,
            transaction_index: row.transaction_index.to_string(),
            log_index: row.log_index,
        }
    }
}

/// A withdrawal request. `status`: 0 queued, 1 committed to a batch,
/// 2 allocated on Ethereum, 3 cancelled.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct Withdrawal {
    pub id: String,
    pub owner: String,
    /// 40 hex digits, no `0x`.
    pub address: String,
    pub amount: String,
    pub fee: String,
    /// Seconds since 1970.
    pub created: String,
    pub status: u32,
    pub batch: Option<String>,
}

impl Withdrawal {
    fn new(row: ethbridge::Request) -> Withdrawal {
        Withdrawal {
            id: row.id.to_string(),
            owner: row.owner.to_string(),
            address: row.address,
            amount: row.amount.to_string(),
            fee: row.fee.to_string(),
            created: row.created.to_string(),
            status: row.status as u32,
            batch: row.batch.map(|n| n.to_string()),
        }
    }
}

/// One payment of a batch, as Ethereum will see it: no request and no
/// account (whose it is, is its owner's to know).
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct Payment {
    pub address: String,
    pub amount: String,
}

/// A batch of withdrawals. `status`: 0 outstanding, 1 finalized.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct Batch {
    pub nonce: String,
    pub payments: Vec<Payment>,
    pub payments_hash: String,
    pub digest: String,
    pub total: String,
    /// For each of the three signers: its provider has published its
    /// signature (so `gather` for that signer can succeed).
    pub published: Vec<bool>,
    /// For each of the three signers: the bridge has gathered it.
    pub gathered: Vec<bool>,
    /// The call to the vault, once two signatures are gathered: hex, no
    /// `0x`; empty before.
    pub calldata: String,
    pub status: u32,
    /// The Ethereum block whose proof finalized it; empty before.
    pub block: String,
}

impl Batch {
    fn new(row: ethbridge::Batch) -> Batch {
        // The row's payments name their requests: not read here.
        #[derive(serde::Deserialize)]
        struct Paid {
            address: String,
            amount: u64,
        }
        let payments: Vec<Paid> = serde_json::from_str(&row.payments).unwrap_or_default();
        let published = row
            .signing_requests
            .iter()
            .map(|id| {
                signing::Wrapper::call()
                    .findRequest(*id)
                    .is_some_and(|request| request.complete)
            })
            .collect();
        Batch {
            nonce: row.nonce.to_string(),
            payments: payments
                .into_iter()
                .map(|p| Payment {
                    address: p.address,
                    amount: p.amount.to_string(),
                })
                .collect(),
            payments_hash: row.payments_hash,
            digest: row.digest,
            total: row.total.to_string(),
            published,
            gathered: row.signatures.iter().map(|s| !s.is_empty()).collect(),
            calldata: row.calldata,
            status: row.status as u32,
            block: row.block,
        }
    }
}

/// An Ethereum execution header the relay has authenticated.
#[derive(SimpleObject, psio::GraphqlObject)]
pub struct Header {
    pub hash: String,
    pub parent: String,
    pub number: String,
    pub state_root: String,
    pub receipts_root: String,
}

fn read_page<R>(
    slice: &Slice,
    forward: impl FnOnce(usize) -> Vec<R>,
    backward: impl FnOnce(usize) -> Vec<R>,
) -> Vec<R> {
    if slice.empty || slice.limit == 0 {
        // A page of no rows still says whether there is one: read one.
        if slice.empty {
            return Vec::new();
        }
    }
    if slice.from_end {
        backward(slice.limit + 1)
    } else {
        forward(slice.limit + 1)
    }
}

pub struct Query {
    /// The account signed in to this app's own host, if one is (and the
    /// request did not come through another app's host).
    pub user: Option<AccountNumber>,
}

impl Query {
    /// `owner`'s own rows are answered to `owner`, on this app's own
    /// host, and to nobody else.
    fn own(&self, owner: AccountNumber) -> async_graphql::Result<()> {
        if self.user != Some(owner) {
            return Err(async_graphql::Error::new(format!(
                "permission denied: these are {owner}'s own, answered to {owner} on the bridge's own host"
            )));
        }
        Ok(())
    }

    /// One row by its id, for the account it is of: nobody is signed in,
    /// or the row is another account's, is refused in the same words.
    fn own_row(&self, owner: AccountNumber) -> async_graphql::Result<()> {
        if self.user != Some(owner) {
            return Err("permission denied: a row is answered to the account it is of, on the bridge's own host".into());
        }
        Ok(())
    }
}

// Both engines read this one block: async-graphql for a query sent as
// text (`/graphql`), psio for one sent as pql (`/pql`).
#[psio::graphql_object]
#[Object]
impl Query {
    /// The bridge's settings and totals, its custody keys and the relay.
    async fn state(&self) -> State {
        let config = ethbridge::ConfigTable::read()
            .get_index_pk()
            .get(&())
            .map(|c| Config {
                chain_id: c.chain_id.to_string(),
                deployment: c.deployment,
                vault: c.vault,
                code_hash: c.code_hash,
                token: c.token,
                treasury: c.treasury.to_string(),
                fee_bps: c.fee_bps as u32,
                publisher_bps: c.publisher_bps as u32,
                withdrawal_fee: c.withdrawal_fee.to_string(),
                batch_size: c.batch_size,
                next_request: c.next_request.to_string(),
                next_batch: c.next_batch.to_string(),
                active: c.active.map(|n| n.to_string()),
                reserve: c.reserve.to_string(),
                liability: c.liability.to_string(),
                escrow: c.escrow.to_string(),
                paused: c.paused,
            });
        let custody = ethbridge::CustodyTable::read()
            .get_index_pk()
            .iter()
            .take(3)
            .map(|k| Custody {
                index: k.index as u32,
                key: k.key,
                provider: k.provider.to_string(),
                public: k.public,
                address: k.address,
            })
            .collect();
        let relay = ethrelay::Wrapper::call().findState().map(|r| Relay {
            network: r.network,
            checkpoint: r.checkpoint,
            period: r.period.to_string(),
            finalized_slot: r.finalized_slot.to_string(),
            finalized_root: r.finalized_root,
            paused: r.paused,
            reason: r.reason,
        });
        let now = psibase::services::transact::Wrapper::call()
            .currentBlock()
            .time
            .floor::<psibase::psio::time::Seconds>()
            .ticks();
        State {
            config,
            custody,
            relay,
            deposit_selector: "13765838".to_string(),
            claim_selector: "ddeae033".to_string(),
            vault_code_hash: ethbridge::VAULT_CODE_HASH.trim().to_string(),
            now: now.to_string(),
        }
    }

    /// `owner`'s credited deposits by id: for `owner` only.
    async fn deposits(
        &self,
        owner: String,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<String, Deposit>> {
        let owner = AccountNumber::from_exact(&owner).map_err(|_| "not an account")?;
        self.own(owner)?;
        let s = slice(first, last, &before, &after)?;
        let table = ethbridge::DepositTable::read();
        let rows = read_page(
            &s,
            |n| {
                table
                    .get_index_by_owner()
                    .range((owner, s.low)..=(owner, s.high))
                    .take(n)
                    .collect()
            },
            |n| {
                table
                    .get_index_by_owner()
                    .range((owner, s.low)..=(owner, s.high))
                    .rev()
                    .take(n)
                    .collect()
            },
        );
        Ok(connection(&s, rows, |row| row.id, Deposit::new))
    }

    /// One deposit, by the vault's id for it: for the account it was
    /// credited to only. None: no such deposit was credited.
    async fn deposit(&self, id: String) -> async_graphql::Result<Option<Deposit>> {
        let id = id_from_cursor(&id).ok_or("not an id")?;
        if self.user.is_none() {
            return Err("permission denied: a row is answered to the account it is of, on the bridge's own host".into());
        }
        match ethbridge::DepositTable::read().get_index_pk().get(&id) {
            Some(row) => {
                self.own_row(row.owner)?;
                Ok(Some(Deposit::new(row)))
            }
            None => Ok(None),
        }
    }

    /// Whether the vault's deposit `id` was proved and credited here. For
    /// anybody: it is what a publisher of proofs must know before making
    /// one (and what the `deposit` action says to any sender by refusing a
    /// second proof); it names no account and no amount.
    async fn deposit_credited(&self, id: String) -> async_graphql::Result<bool> {
        let id = id_from_cursor(&id).ok_or("not an id")?;
        Ok(ethbridge::DepositTable::read()
            .get_index_pk()
            .get(&id)
            .is_some())
    }

    /// `owner`'s withdrawal requests by id: for `owner` only.
    async fn withdrawals(
        &self,
        owner: String,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<String, Withdrawal>> {
        let owner = AccountNumber::from_exact(&owner).map_err(|_| "not an account")?;
        self.own(owner)?;
        let s = slice(first, last, &before, &after)?;
        let table = ethbridge::RequestTable::read();
        let rows = read_page(
            &s,
            |n| {
                table
                    .get_index_by_owner()
                    .range((owner, s.low)..=(owner, s.high))
                    .take(n)
                    .collect()
            },
            |n| {
                table
                    .get_index_by_owner()
                    .range((owner, s.low)..=(owner, s.high))
                    .rev()
                    .take(n)
                    .collect()
            },
        );
        Ok(connection(&s, rows, |row| row.id, Withdrawal::new))
    }

    /// One withdrawal request: for the account that made it only. None:
    /// there is no such request.
    async fn withdrawal(&self, id: String) -> async_graphql::Result<Option<Withdrawal>> {
        let id = id_from_cursor(&id).ok_or("not an id")?;
        if self.user.is_none() {
            return Err("permission denied: a row is answered to the account it is of, on the bridge's own host".into());
        }
        match ethbridge::RequestTable::read().get_index_pk().get(&id) {
            Some(row) => {
                self.own_row(row.owner)?;
                Ok(Some(Withdrawal::new(row)))
            }
            None => Ok(None),
        }
    }

    /// Batches by nonce: for anybody, and with nothing that says whose a
    /// payment is.
    async fn batches(
        &self,
        first: Option<i32>,
        last: Option<i32>,
        before: Option<String>,
        after: Option<String>,
    ) -> async_graphql::Result<Connection<String, Batch>> {
        let s = slice(first, last, &before, &after)?;
        let table = ethbridge::BatchTable::read();
        let rows = read_page(
            &s,
            |n| table.get_index_pk().range(s.low..=s.high).take(n).collect(),
            |n| {
                table
                    .get_index_pk()
                    .range(s.low..=s.high)
                    .rev()
                    .take(n)
                    .collect()
            },
        );
        Ok(connection(
            &s,
            rows,
            |row: &ethbridge::Batch| row.nonce,
            Batch::new,
        ))
    }

    /// One batch: as `batches`.
    async fn batch(&self, nonce: String) -> async_graphql::Result<Option<Batch>> {
        let nonce = id_from_cursor(&nonce).ok_or("not a nonce")?;
        Ok(ethbridge::BatchTable::read()
            .get_index_pk()
            .get(&nonce)
            .map(Batch::new))
    }

    /// What the bridge holds for `owner` (`ethbridge.<owner>.16`), in
    /// units: what a withdrawal is taken from, and what the owner may take
    /// back. For that account only.
    async fn held_for(&self, owner: String) -> async_graphql::Result<String> {
        let owner = AccountNumber::from_exact(&owner).map_err(|_| "not an account")?;
        self.own(owner)?;
        if ethbridge::ConfigTable::read()
            .get_index_pk()
            .get(&())
            .is_none()
        {
            return Ok("0".to_string());
        }
        Ok(ethbridge::Wrapper::call().heldFor(owner).to_string())
    }

    /// The number an account's name stands for: what `vault.deposit`
    /// takes as the recipient on Ethereum.
    async fn account_number(&self, account: String) -> async_graphql::Result<String> {
        Ok(AccountNumber::from_exact(&account)
            .map_err(|_| "not an account")?
            .value
            .to_string())
    }

    /// An execution header the relay has authenticated, by its hash (64
    /// hex digits).
    async fn header(&self, hash: String) -> async_graphql::Result<Option<Header>> {
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("not an Ethereum hash".into());
        }
        Ok(ethrelay::Wrapper::call()
            .findHeader(hash.to_lowercase())
            .map(|h| Header {
                hash: h.hash,
                parent: h.parent,
                number: h.number.to_string(),
                state_root: h.state_root,
                receipts_root: h.receipts_root,
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cursor_is_an_id_as_digits() {
        assert_eq!(id_from_cursor("0"), Some(0));
        assert_eq!(id_from_cursor("18446744073709551615"), Some(u64::MAX));
        for bad in [
            "",
            "+1",
            "-1",
            "1 ",
            "0x1",
            "18446744073709551616",
            "999999999999999999999",
        ] {
            assert_eq!(id_from_cursor(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_page_is_a_slice_held_to_its_size() {
        let none = None;
        let s = slice(None, None, &none, &none).unwrap();
        assert_eq!(
            (s.low, s.high, s.limit, s.from_end, s.empty),
            (0, u64::MAX, DEFAULT_ROWS, false, false)
        );
        let s = slice(Some(100_000), None, &none, &Some("4".into())).unwrap();
        assert_eq!((s.low, s.limit, s.had_after), (5, MAX_ROWS, true));
        let s = slice(None, Some(3), &Some("9".into()), &none).unwrap();
        assert_eq!(
            (s.high, s.limit, s.from_end, s.had_before),
            (8, 3, true, true)
        );
        assert_eq!(slice(Some(-5), None, &none, &none).unwrap().limit, 0);
        assert!(slice(Some(1), Some(1), &none, &none).is_err());
        assert!(slice(Some(1), None, &none, &Some("x".into())).is_err());
        // A cursor at an edge leaves nothing; batch nonce 0 is a row like any other.
        assert!(
            slice(None, Some(1), &Some("0".into()), &none)
                .unwrap()
                .empty
        );
        assert!(
            slice(Some(1), None, &none, &Some(u64::MAX.to_string()))
                .unwrap()
                .empty
        );
        assert!(
            slice(Some(1), None, &Some("3".into()), &Some("5".into()))
                .unwrap()
                .empty
        );
        assert!(
            !slice(Some(1), None, &Some("3".into()), &Some("1".into()))
                .unwrap()
                .empty
        );
    }

    #[test]
    fn a_connection_says_more_on_the_side_it_was_read_toward() {
        #[derive(SimpleObject)]
        struct N {
            id: u32,
        }
        let none = None;
        let s = slice(Some(2), None, &none, &none).unwrap();
        let c = connection(&s, vec![1u64, 2, 3], |r| *r, |r| N { id: r as u32 });
        assert_eq!(
            c.edges.iter().map(|e| e.cursor.clone()).collect::<Vec<_>>(),
            ["1", "2"]
        );
        assert!(c.has_next_page && !c.has_previous_page);
        // From the end: read 9, 8, 7 (the third only says there is more), shown in order.
        let s = slice(None, Some(2), &Some("10".into()), &none).unwrap();
        let c = connection(&s, vec![9u64, 8, 7], |r| *r, |r| N { id: r as u32 });
        assert_eq!(
            c.edges.iter().map(|e| e.cursor.clone()).collect::<Vec<_>>(),
            ["8", "9"]
        );
        assert!(c.has_previous_page && c.has_next_page);
    }
}

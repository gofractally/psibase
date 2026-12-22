//! What the Bitcoin app's page shows of the bridge: ONE GraphQL schema,
//! SERVED AS pql AND NOTHING ELSE (`psibase::serve_pql`: `POST /pql`,
//! `GET /pql-schema`). No query text is parsed here: the app's client
//! plugin sends text (`host::read`), which its host compiles against the
//! published schema; a tool that posts text to `/graphql` is answered by
//! the node's virtual door. Asked as the signed-in account.
//!
//! `bridge`: the bridge's and the relay's state. Anybody's to read.
//! `mine(owner)`: what is one account's own (what the bridge holds for it,
//! its deposit addresses, its withdrawals in progress). Answered to that
//! account and to nobody else.
//! `credited(outpoints)`: whether the bridge has credited a Bitcoin output.
//! The bridge's outputs are public on Bitcoin; it says nothing of whose.
//! `payout(batch)`: a batch's Bitcoin transaction, whole, once two signers
//! have signed it: anybody's to read and to send to Bitcoin.
//!
//! Every list is bounded: the newest rows, at most the stated number. An
//! account's withdrawals in progress go on by a cursor (`mine`'s `after`,
//! the answer's `withdrawalsNext`), a page of that number at a time, so
//! that every one of them can be reached.
use btcbridge::{
    AddressTable, BatchTable, ConfigTable, RequestTable, RevisionTable, SignatureTable, UtxoTable,
};
use psibase::{AccountNumber, ServiceWrapper, Table};

/// The most deposit addresses of one account answered, and the most of its
/// withdrawals in one page.
const MAX_ROWS: usize = 50;
/// The most outputs one `credited` asks about.
const MAX_OUTPOINTS: usize = 32;

pub struct Query {
    /// Who is asking, as the node says; none for a visitor.
    pub user: Option<AccountNumber>,
}

/// What a resolver answers: its value, or why not, in words.
type Answer<T> = Result<T, String>;

/// The id of the Bitcoin transaction a batch's revision plans, as Bitcoin
/// shows it (the plan's own word: no signature changes it).
fn planned_txid(batch: u32, revision: u32) -> Option<String> {
    let r = RevisionTable::read()
        .get_index_pk()
        .get(&(batch, revision))?;
    serde_json::from_str::<serde_json::Value>(&r.plan)
        .ok()?
        .get("txid")?
        .as_str()
        .map(str::to_string)
}

/// The bridge and the Bitcoin relay it reads.
#[derive(psio::GraphqlObject, Default)]
pub struct Bridge {
    /// False until the bridge is set up: then the rest is empty.
    pub ready: bool,
    /// The Bitcoin network the bridge holds bitcoin on, as the relay
    /// names it: `bitcoin`, `signet` or `regtest`.
    pub network: String,
    /// The bridge's token: one unit is one satoshi.
    pub token: u32,
    pub paused: bool,
    pub reason: String,
    /// The confirmations a deposit or a payment needs before it counts.
    pub required: u32,
    /// The newest Bitcoin block the relay has, and that block's own time
    /// (seconds since 1970).
    pub relay_height: u32,
    pub relay_time: u32,
    pub relay_paused: bool,
    /// In satoshis.
    pub min_deposit: u64,
    pub min_withdrawal: u64,
    pub service_fee: u64,
    /// The share of a deposit kept as its fee now, in hundredths of a
    /// percent.
    pub deposit_fee_bps: u32,
    /// A fee that was announced and does not apply yet: the share, and
    /// from when (seconds since 1970). None announced: the fee that
    /// applies, and 0.
    pub next_fee_bps: u32,
    pub next_fee_at: u64,
}

#[derive(psio::GraphqlObject)]
pub struct MyAddress {
    pub index: u32,
    pub address: String,
}

#[derive(psio::GraphqlObject)]
pub struct MyWithdrawal {
    pub id: u64,
    pub address: String,
    pub amount: u64,
    pub max_fee: u64,
    pub service_fee: u64,
    /// 0 waiting for a batch; 1 in a batch; 4 set aside, its fee allowance
    /// too low for now; 5 waiting for the bridge's Bitcoin to be enough.
    /// (A paid or cancelled one is not answered.)
    pub status: u8,
    /// The batch it is in; 0: none yet.
    pub batch: u32,
    /// How many of the three signers' signatures the bridge has for that
    /// batch's transaction.
    pub signed: u32,
    /// The id of the Bitcoin transaction that pays it, once it is in a
    /// batch (the batch's transaction as it is now: a raised fee makes it
    /// another). Empty: in no batch yet.
    pub txid: String,
    /// While it waits for a batch (status 0): from when (seconds since
    /// 1970) anybody may have the batch made (`makeBatch`). Otherwise 0.
    pub due: u64,
}

/// What is one account's own.
#[derive(psio::GraphqlObject)]
pub struct Mine {
    /// What the bridge holds for the account, in satoshis.
    pub held: u64,
    /// Its deposit addresses, newest first.
    pub addresses: Vec<MyAddress>,
    /// Its withdrawals that are not settled yet, newest first: one page, at
    /// most 50. The newest, or (asked `after` a number) those below it.
    pub withdrawals: Vec<MyWithdrawal>,
    /// THE CURSOR TO THE NEXT PAGE of `withdrawals`: the number of the last
    /// one answered here, to be asked as `after`. Null: there is no more.
    pub withdrawals_next: Option<u64>,
}

#[psio::graphql_object]
impl Query {
    /// The bridge's and the relay's state. Anybody's to read.
    fn bridge(&self) -> Bridge {
        let Some(config) = ConfigTable::read().get_index_pk().get(&()) else {
            return Bridge::default();
        };
        let policy: serde_json::Value = serde_json::from_str(&config.policy).unwrap_or_default();
        let sats = |name: &str| policy.get(name).and_then(|v| v.as_u64()).unwrap_or(0);
        let (fee, next_fee_bps, next_fee_at) = btcbridge::deposit_fee_said(btcbridge::now());
        let relay = btcrelay::Wrapper::call().findState();
        let tip = relay
            .as_ref()
            .and_then(|r| btcrelay::Wrapper::call().findHeader(r.tip.clone()));
        // A header is 80 bytes; its time is the four at 68, little-endian.
        let relay_time = tip
            .as_ref()
            .and_then(|h| h.raw.get(136..144))
            .and_then(|hex| u32::from_str_radix(hex, 16).ok())
            .map(u32::swap_bytes)
            .unwrap_or(0);
        Bridge {
            ready: true,
            network: policy
                .get("network")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            token: config.token,
            paused: config.paused,
            reason: config.reason,
            required: relay.as_ref().map_or(0, |r| r.required),
            relay_height: relay.as_ref().map_or(0, |r| r.height),
            relay_time,
            relay_paused: relay.as_ref().is_some_and(|r| r.paused),
            min_deposit: sats("min_deposit"),
            min_withdrawal: sats("min_withdrawal"),
            service_fee: sats("service_fee"),
            deposit_fee_bps: fee as u32,
            next_fee_bps: next_fee_bps as u32,
            next_fee_at,
        }
    }

    /// What is `owner`'s own. Only `owner` may ask.
    ///
    /// - `after`: the number of the last withdrawal already answered (the
    ///   `withdrawalsNext` of the page before): `withdrawals` is then the
    ///   account's withdrawals in progress below that number. Not given:
    ///   its newest. (`held` and `addresses` are the same on every page.)
    fn mine(&self, owner: AccountNumber, after: Option<u64>) -> Answer<Mine> {
        if self.user != Some(owner) {
            return Err("this is the account's own: only that account may read it".to_string());
        }
        let held = if ConfigTable::read().get_index_pk().get(&()).is_some() {
            btcbridge::Wrapper::call().heldFor(owner)
        } else {
            0
        };
        let addresses = AddressTable::read()
            .get_index_by_owner()
            .range((owner, 0)..=(owner, u32::MAX))
            .rev()
            .take(MAX_ROWS)
            .map(|a| MyAddress {
                index: a.index,
                address: a.address,
            })
            .collect();
        // THE ACCOUNT'S OPEN REQUESTS, READ BY KEY. The index has an
        // account's open requests (queued, in a batch, fee allowance too
        // low, waiting for the reserve) before its finished ones: its
        // second part is the time the request finished, which is 0 while it
        // is open. This range is the open ones and no other row, however
        // many the account has finished since; from its end, the newest
        // first. A finished request (paid or cancelled) stays a row, as
        // history, for 548 days (the service's clean-up); it is settled,
        // and is neither answered here nor looked at.
        //
        // A PAGE AT A TIME, EVERY ONE REACHED. The range ends below the
        // cursor (`after`, the last number answered; with none, at the end
        // of the open ones), so the next page begins with the open request
        // next below it: none twice, none missed. `MAX_ROWS` are answered;
        // one more is read to know whether there is a next page, and where
        // there is, the cursor to it is the last number answered. At most
        // `MAX_ROWS + 1` index entries and rows are read, whatever the
        // account has.
        let below = after.map_or((owner, 1, 0), |after| (owner, 0, after));
        let mut open: Vec<_> = RequestTable::read()
            .get_index_by_owner_open()
            .range((owner, 0, 0)..below)
            .rev()
            .take(MAX_ROWS + 1)
            .collect();
        let more = open.len() > MAX_ROWS;
        open.truncate(MAX_ROWS);
        let withdrawals_next = open.last().filter(|_| more).map(|r| r.id);
        let withdrawals = open
            .into_iter()
            .map(|r| {
                let batch = (r.batch != 0)
                    .then(|| BatchTable::read().get_index_pk().get(&r.batch))
                    .flatten();
                let signed = batch.as_ref().map_or(0, |b| {
                    SignatureTable::read()
                        .get_index_pk()
                        .range((b.id, b.current_revision, 0)..=(b.id, b.current_revision, 2))
                        .count() as u32
                });
                let txid = batch
                    .as_ref()
                    .and_then(|b| planned_txid(b.id, b.current_revision))
                    .unwrap_or_default();
                let due = if r.status == 0 { r.due } else { 0 };
                MyWithdrawal {
                    id: r.id,
                    address: r.address,
                    amount: r.amount,
                    max_fee: r.max_fee,
                    service_fee: r.service_fee,
                    status: r.status,
                    batch: r.batch,
                    signed,
                    txid,
                    due,
                }
            })
            .collect();
        Ok(Mine {
            held,
            addresses,
            withdrawals,
            withdrawals_next,
        })
    }

    /// The Bitcoin transaction of `batch` as it is now, whole (hex), once
    /// two of the three signers have signed it: what anybody may send to
    /// Bitcoin. None before that, and for no batch. Anybody's to read: it
    /// is public on Bitcoin as soon as it is sent.
    fn payout(&self, batch: u32) -> Option<String> {
        let b = BatchTable::read().get_index_pk().get(&batch)?;
        RevisionTable::read()
            .get_index_pk()
            .get(&(b.id, b.current_revision))
            .map(|r| r.raw)
            .filter(|raw| !raw.is_empty())
    }

    /// For each output (`<txid>:<index>`, the id as Bitcoin shows it):
    /// whether the bridge has credited it. At most 32 at a time.
    fn credited(&self, outpoints: Vec<String>) -> Answer<Vec<bool>> {
        if outpoints.len() > MAX_OUTPOINTS {
            return Err("at most 32 outputs at a time".to_string());
        }
        outpoints
            .iter()
            .map(|outpoint| {
                let (txid, vout) = outpoint
                    .split_once(':')
                    .and_then(|(txid, vout)| Some((txid, vout.parse::<u32>().ok()?)))
                    .filter(|(txid, _)| {
                        txid.len() == 64 && txid.bytes().all(|b| b.is_ascii_hexdigit())
                    })
                    .ok_or_else(|| "an output is <txid>:<index>".to_string())?;
                Ok(UtxoTable::read()
                    .get_index_pk()
                    .get(&format!("{}:{:08x}", txid.to_lowercase(), vout))
                    .is_some())
            })
            .collect()
    }
}

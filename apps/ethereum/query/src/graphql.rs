//! What a client shows of the Ethereum bridge: ONE GraphQL schema, SERVED
//! AS pql AND NOTHING ELSE (`psibase::serve_pql`: `POST /pql`,
//! `GET /pql-schema`). No query text is parsed here: the app's client
//! plugin sends text (`host::read`), which its host compiles against the
//! published schema; a tool that posts text to `/graphql` is answered by
//! the node's virtual door. Asked as the signed-in account.
//!
//! WHO ASKS: the bridge's own client plugin (../client-plugin), once, when
//! it keeps nothing; from then on the service SAYS each change as it
//! happens (`ethbridge::ui::BridgeUi`), and nothing is read. Each field
//! answers what the event of the same name says, so that a client that
//! read and one that was told hold the same.
//!
//! `bridge`: the bridge's terms and totals and its three signers.
//! Anybody's to read.
//! `mine(owner)`: what is one account's own (what the bridge holds for it,
//! its credited deposits, its withdrawals). Answered to that account and
//! to nobody else.
//! `batches`, `batch(nonce)`: the batches, and one batch's payments as
//! Ethereum will see them. Anybody's to read; neither says whose a
//! payment is.
//! `credited(ids)`: whether the bridge has credited a deposit of the
//! vault's. The vault's deposits are public on Ethereum; it says nothing
//! of whose.
//!
//! Every list is bounded: the newest rows, at most the stated number.
//! Nothing here writes.
use ethbridge::{BatchTable, ConfigTable, CustodyTable, DepositTable, RequestTable};
use psibase::{AccountNumber, ServiceWrapper, Table};

/// The most deposits, and withdrawals, of one account answered.
pub const MAX_ROWS: usize = 50;
/// The most batches answered.
pub const MAX_BATCHES: usize = 20;
/// The most deposits one `credited` asks about.
pub const MAX_IDS: usize = 32;

pub struct Query {
    /// Who is asking, as the node says; none for a visitor.
    pub user: Option<AccountNumber>,
}

/// What a resolver answers: its value, or why not, in words.
type Answer<T> = Result<T, String>;

/// One of the vault's three signers.
#[derive(psio::GraphqlObject)]
pub struct Signer {
    /// 0, 1 or 2.
    pub index: u32,
    /// The signing provider whose key it is.
    pub provider: String,
    /// The key's Ethereum address (40 hex digits).
    pub address: String,
}

/// The bridge: its terms (`BridgeUi::Terms`) and its totals
/// (`BridgeUi::Totals`).
#[derive(psio::GraphqlObject)]
pub struct Bridge {
    /// The bridge's token: one unit is 10 gwei.
    pub token: u32,
    /// The Ethereum network the vault is on.
    pub chain_id: u64,
    /// The vault's address there (40 hex digits).
    pub vault: String,
    pub paused: bool,
    /// The share of a deposit kept as its fee, in hundredths of a percent.
    pub fee_bps: u32,
    /// The share of that fee paid to whoever published the deposit's
    /// proof, in hundredths of a percent; the rest is the treasury's.
    pub publisher_bps: u32,
    /// What a withdrawal costs, in units.
    pub withdrawal_fee: u64,
    /// How many queued withdrawals make a batch at once.
    pub batch_size: u32,
    pub treasury: String,
    /// The vault's three signers, two of whom must sign a batch.
    pub signers: Vec<Signer>,
    /// The units in the vault.
    pub reserve: u64,
    /// Of them, locked for withdrawals asked for and not yet paid.
    pub locked: u64,
    /// The one batch outstanding; null: none is.
    pub batch: Option<u64>,
}

/// A deposit that was proven and credited (`BridgeUi::Credited`).
#[derive(psio::GraphqlObject)]
pub struct Deposit {
    /// The vault's number of the deposit.
    pub id: u64,
    /// In units: what was deposited, what of it is held for the account,
    /// what was kept as the fee, and what of the fee its publisher got.
    pub amount: u64,
    pub credited: u64,
    pub fee: u64,
    pub bounty: u64,
    /// Who published the proof.
    pub publisher: String,
    /// The Ethereum block it was proven in (64 hex digits).
    pub block: String,
}

/// A withdrawal as it is now (`BridgeUi::Request`).
#[derive(psio::GraphqlObject)]
pub struct Withdrawal {
    pub id: u64,
    /// The Ethereum address it pays (40 hex digits).
    pub address: String,
    /// In units: what is paid, and what it costs.
    pub amount: u64,
    pub fee: u64,
    /// When it was asked (seconds since 1970).
    pub created: u64,
    /// 0 waiting for a batch; 1 in a batch; 2 paid; 3 cancelled.
    pub status: u8,
    /// The batch it is in; null: none.
    pub batch: Option<u64>,
}

/// What is one account's own.
#[derive(psio::GraphqlObject)]
pub struct Mine {
    /// What the bridge holds for the account, in units.
    pub held: u64,
    /// Its credited deposits, the newest (the vault's highest number)
    /// first: at most 50.
    pub deposits: Vec<Deposit>,
    /// Its withdrawals, whatever became of them, the newest first: at
    /// most 50.
    pub withdrawals: Vec<Withdrawal>,
}

/// A batch as it is now (`BridgeUi::Batch`).
#[derive(psio::GraphqlObject)]
pub struct Batch {
    pub nonce: u64,
    /// 0 outstanding; 1 settled (its execution by the vault is proven).
    pub status: u8,
    /// Bit `i` is set when signer `i`'s signature is gathered.
    pub gathered: u8,
    /// Two are: the batch's call can be sent to the vault.
    pub ready: bool,
    /// How many payments, and their sum in units.
    pub count: u32,
    pub total: u64,
    /// The Ethereum block whose proof settled it; empty before.
    pub block: String,
}

/// One payment of a batch, as Ethereum will see it: no request and no
/// account (whose it is, is its owner's to know).
#[derive(psio::GraphqlObject)]
pub struct Payment {
    pub address: String,
    pub amount: u64,
}

/// What a batch pays and how it is signed.
#[derive(psio::GraphqlObject)]
pub struct BatchDetail {
    pub nonce: u64,
    pub payments: Vec<Payment>,
    /// What the three signers sign (64 hex digits).
    pub digest: String,
    /// For each of the three signers: its provider has published its
    /// signature, so `gather` for that signer can succeed. THE SIGNING
    /// APP'S, AS OF THIS READ: the bridge is not told when one is
    /// published, and says nothing of it.
    pub published: Vec<bool>,
    /// The call to the vault that executes the batch (hex), once two
    /// signatures are gathered; empty before.
    pub call: String,
}

fn batch_said(row: &ethbridge::Batch) -> Batch {
    Batch {
        nonce: row.nonce,
        status: row.status,
        gathered: row
            .signatures
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.is_empty())
            .fold(0, |bits, (i, _)| bits | 1 << i),
        ready: !row.calldata.is_empty(),
        count: row.requests.len() as u32,
        total: row.total,
        block: row.block.clone(),
    }
}

#[psio::graphql_object]
impl Query {
    /// The bridge's terms and totals; null before the bridge is set up.
    /// Anybody's to read.
    fn bridge(&self) -> Option<Bridge> {
        let config = ConfigTable::read().get_index_pk().get(&())?;
        Some(Bridge {
            token: config.token,
            chain_id: config.chain_id,
            vault: config.vault,
            paused: config.paused,
            fee_bps: config.fee_bps as u32,
            publisher_bps: config.publisher_bps as u32,
            withdrawal_fee: config.withdrawal_fee,
            batch_size: config.batch_size,
            treasury: config.treasury.to_string(),
            signers: CustodyTable::read()
                .get_index_pk()
                .iter()
                .take(3)
                .map(|custody| Signer {
                    index: custody.index as u32,
                    provider: custody.provider.to_string(),
                    address: custody.address,
                })
                .collect(),
            reserve: config.reserve,
            locked: config.escrow,
            batch: config.active,
        })
    }

    /// What is `owner`'s own. Only `owner` may ask.
    fn mine(&self, owner: AccountNumber) -> Answer<Mine> {
        if self.user != Some(owner) {
            return Err("this is the account's own: only that account may read it".to_string());
        }
        let held = if ConfigTable::read().get_index_pk().get(&()).is_some() {
            ethbridge::Wrapper::call().heldFor(owner)
        } else {
            0
        };
        let deposits = DepositTable::read()
            .get_index_by_owner()
            .range((owner, 0)..=(owner, u64::MAX))
            .rev()
            .take(MAX_ROWS)
            .map(|d| Deposit {
                id: d.id,
                amount: d.amount,
                credited: d.credited,
                fee: d.fee,
                bounty: d.bounty,
                publisher: d.publisher.to_string(),
                block: d.block,
            })
            .collect();
        let withdrawals = RequestTable::read()
            .get_index_by_owner()
            .range((owner, 0)..=(owner, u64::MAX))
            .rev()
            .take(MAX_ROWS)
            .map(|r| Withdrawal {
                id: r.id,
                address: r.address,
                amount: r.amount,
                fee: r.fee,
                created: r.created,
                status: r.status,
                batch: r.batch,
            })
            .collect();
        Ok(Mine {
            held,
            deposits,
            withdrawals,
        })
    }

    /// The batches, the newest first: at most 20. Anybody's to read.
    fn batches(&self) -> Vec<Batch> {
        BatchTable::read()
            .get_index_pk()
            .iter()
            .rev()
            .take(MAX_BATCHES)
            .map(|row| batch_said(&row))
            .collect()
    }

    /// What the batch `nonce` pays and how it is signed; null for no
    /// batch. Anybody's to read: it is what the vault is asked to do,
    /// public on Ethereum once sent.
    fn batch(&self, nonce: u64) -> Option<BatchDetail> {
        let row = BatchTable::read().get_index_pk().get(&nonce)?;
        // The row's payments name their requests: not read here.
        #[derive(serde::Deserialize)]
        struct Paid {
            address: String,
            amount: u64,
        }
        let payments: Vec<Paid> = serde_json::from_str(&row.payments).unwrap_or_default();
        Some(BatchDetail {
            nonce: row.nonce,
            payments: payments
                .into_iter()
                .map(|p| Payment {
                    address: p.address,
                    amount: p.amount,
                })
                .collect(),
            digest: row.digest,
            // (Another service's rows are not this one's to open: the
            // signing app is ASKED.)
            published: row
                .signing_requests
                .iter()
                .map(|id| {
                    signing::Wrapper::call()
                        .findRequest(*id)
                        .is_some_and(|request| request.complete)
                })
                .collect(),
            call: row.calldata,
        })
    }

    /// For each of the vault's deposits (its number), in the order given:
    /// whether the bridge has credited it. At most 32 at a time.
    fn credited(&self, ids: Vec<u64>) -> Answer<Vec<bool>> {
        if ids.len() > MAX_IDS {
            return Err("at most 32 deposits at a time".to_string());
        }
        Ok(ids
            .iter()
            .map(|id| DepositTable::read().get_index_pk().get(id).is_some())
            .collect())
    }
}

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
//! `bridge`: the bridge's terms, its three signers and its one outstanding
//! batch. Anybody's to read.
//! `coins(after)`, `coin(token)`: the coins (ETH, and each ERC20 coin whose
//! registration was proven), each with its token, its contract and its
//! counts. Anybody's to read.
//! `mine(owner)`: what is one account's own (its credited deposits and its
//! withdrawals, each with its coin, and what the bridge holds for it of
//! ETH). `held(owner, tokens)`: what the bridge holds for it of any coins.
//! Answered to that account and to nobody else.
//! `batches`, `batch(nonce)`: the batches, each with its payments as
//! Ethereum will see them, and one batch's call. Anybody's to read;
//! neither says whose a payment is.
//! `credited(ids)`: whether the bridge has credited a deposit of the
//! vault's. The vault's deposits are public on Ethereum; it says nothing
//! of whose.
//! `relay`: what the Ethereum relay holds that a proof of finality must
//! agree with (its network, its period and that period's committee, the
//! next one's, its finalized block), as the relay answers it. Anybody's to
//! read. It is another app's: its three roots are bytes here (`Hash`),
//! whatever the relay keeps them as; its network is the relay's own text.
//!
//! AN ADDRESS OR A HASH IS BYTES here as in the service's rows and events,
//! not text: the scalars `Address` (20 bytes), `Hash` (32), `Signature`
//! (65) and `Bytes` (any number) are their bytes in pql. (JSON has no
//! bytes: where an answer is written as JSON, the door that writes it
//! chooses the form, a list of numbers or hex digits. A reader of JSON
//! takes either, as the client plugin does.)
//!
//! WHAT NO EVENT KEEPS CURRENT, and so is asked when it is wanted: what
//! the bridge holds for an account (`mine.held`, `held`: the token
//! service's, which the account moves without the bridge), `credited`
//! (said to a deposit's owner only), `batch.published` (the signing
//! app's) and `relay` (the relay's). And a row that is removed is not said (the service's text says
//! when: 548 days after a deposit was credited, a request finished or a
//! batch settled).
//!
//! Every list is bounded: at most the stated number. Nothing here writes.
use ethbridge::{BatchTable, CoinTable, ConfigTable, CustodyTable, DepositTable, RequestTable};
use psibase::{AccountNumber, ServiceWrapper, Table};

/// The most deposits, and withdrawals, of one account answered.
pub const MAX_ROWS: usize = 50;
/// The most batches answered.
pub const MAX_BATCHES: usize = 20;
/// The most deposits one `credited` asks about.
pub const MAX_IDS: usize = 32;
/// The most coins one `coins` answers, and one `held` asks about.
pub const MAX_COINS: usize = 50;

/// THE BYTES OF AN ANSWER: a scalar each, which is its bytes on the wire
/// (pql) and nothing else, of the length its name says. (psio's GraphQL has
/// no answer for a plain `[u8; 20]`; it has one for a type declared a
/// scalar, as the token service's `TransferData` is.)
macro_rules! bytes_scalar {
    ($(#[$doc:meta])* $name:ident($inner:ty) as $said:literal, $about:literal) => {
        $(#[$doc])*
        #[derive(
            Debug,
            Clone,
            PartialEq,
            Eq,
            psio::PsszPack,
            psio::PsszUnpack,
            psio::ToPsszSchema,
            psio::JsonText,
            psio::Serde,
        )]
        #[psio(transparent)]
        pub struct $name(pub $inner);
        psio::graphql_scalar!($name as $said, doc = $about);
    };
}
bytes_scalar!(
    /// An Ethereum address: an account's, or a coin's contract.
    Address([u8; 20]) as "Address",
    "An Ethereum address: its 20 bytes."
);
bytes_scalar!(
    /// A hash of 32 bytes: an Ethereum block's, a batch's digest.
    Hash([u8; 32]) as "Hash",
    "A hash: its 32 bytes."
);
bytes_scalar!(
    /// A signature as the vault reads it: r, s and v.
    Signature([u8; 65]) as "Signature",
    "A signature as the vault reads it: its 65 bytes (r, s and v)."
);
bytes_scalar!(
    /// Bytes of any number: the data of a call.
    Bytes(Vec<u8>) as "Bytes",
    "Bytes, of any number."
);
fn address(bytes: &[u8; 20]) -> Address {
    Address(*bytes)
}
fn hash(bytes: &[u8; 32]) -> Hash {
    Hash(*bytes)
}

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
    /// The key's Ethereum address.
    pub address: Address,
}

/// The bridge: its terms (`BridgeUi::Terms`), and the one batch
/// outstanding (the batch `BridgeUi::Batch` last said outstanding).
#[derive(psio::GraphqlObject)]
pub struct Bridge {
    /// The Ethereum network the vault is on.
    pub chain_id: u64,
    /// The vault's address there.
    pub vault: Address,
    pub paused: bool,
    /// The share of a deposit kept as its fee, in hundredths of a percent.
    pub fee_bps: u32,
    /// The share of that fee paid to whoever published the deposit's
    /// proof, in hundredths of a percent; the rest is the treasury's.
    pub publisher_bps: u32,
    /// A fee that was announced: the two shares for every deposit proven
    /// from `next_fee_at` on (this chain's time, seconds since 1970).
    /// None announced: the two shares above, and 0.
    pub next_fee_bps: u32,
    pub next_publisher_bps: u32,
    pub next_fee_at: u64,
    /// What a withdrawal of ETH costs, in units of ETH. A withdrawal of
    /// another coin costs nothing here.
    pub withdrawal_fee: u64,
    /// How many queued withdrawals make a batch at once.
    pub batch_size: u32,
    pub treasury: String,
    /// The vault's three signers, two of whom must sign a batch.
    pub signers: Vec<Signer>,
    /// The one batch outstanding; null: none is.
    pub batch: Option<u64>,
}

/// A coin as it is now (`BridgeUi::Coin`).
#[derive(psio::GraphqlObject)]
pub struct Coin {
    /// The coin's token here. (Its name is the token service's.)
    pub token: u32,
    /// The coin's contract on Ethereum; all zeros: ETH.
    pub contract: Address,
    /// What the contract said when the vault registered it.
    pub decimals: u8,
    /// The decimal places of a unit here.
    pub places: u8,
    /// The units in the vault.
    pub reserve: u64,
    /// Of them, locked for withdrawals asked for and not yet paid.
    pub locked: u64,
}

/// A deposit that was proven and credited (`BridgeUi::Credited`).
#[derive(psio::GraphqlObject)]
pub struct Deposit {
    /// The vault's number of the deposit.
    pub id: u64,
    /// The coin's token.
    pub token: u32,
    /// In units of the coin: what was deposited, what of it is held for
    /// the account, what was kept as the fee, and what of the fee its
    /// publisher got.
    pub amount: u64,
    pub credited: u64,
    pub fee: u64,
    pub bounty: u64,
    /// Who published the proof.
    pub publisher: String,
    /// The Ethereum block it was proven in.
    pub block: Hash,
    /// When it was credited (seconds since 1970).
    pub time: u64,
}

/// A withdrawal as it is now (`BridgeUi::Request`).
#[derive(psio::GraphqlObject)]
pub struct Withdrawal {
    pub id: u64,
    /// The coin's token.
    pub token: u32,
    /// The Ethereum address it pays.
    pub receiver: Address,
    /// In units of the coin: what is paid, and what it costs.
    pub amount: u64,
    pub fee: u64,
    /// When it was asked, and when it was paid or cancelled (seconds since
    /// 1970; zero while it is neither).
    pub created: u64,
    pub finished: u64,
    /// 0 waiting for a batch; 1 in a batch; 2 paid; 3 cancelled.
    pub status: u8,
    /// The batch it is in; null: none.
    pub batch: Option<u64>,
}

/// What is one account's own.
#[derive(psio::GraphqlObject)]
pub struct Mine {
    /// What the bridge holds for the account of ETH, in units. (Of another
    /// coin: `held`.)
    pub held: u64,
    /// Its credited deposits, the newest (the vault's highest number)
    /// first: at most 50.
    pub deposits: Vec<Deposit>,
    /// Its withdrawals, whatever became of them, the newest first: at
    /// most 50.
    pub withdrawals: Vec<Withdrawal>,
}

/// One payment of a batch, as Ethereum will see it: no request and no
/// account (whose it is, is its owner's to know).
#[derive(psio::GraphqlObject)]
pub struct Payment {
    /// The coin's token.
    pub token: u32,
    pub receiver: Address,
    /// In units of the coin.
    pub units: u64,
}

/// A batch as it is now (`BridgeUi::Batch`).
#[derive(psio::GraphqlObject)]
pub struct Batch {
    pub nonce: u64,
    /// 0 outstanding; 1 settled (its execution by the vault is proven).
    pub status: u8,
    /// Bit `i` is set when signer `i`'s signature is gathered.
    pub gathered: u8,
    /// When it was made, and when it was settled (seconds since 1970;
    /// zero while it is outstanding).
    pub made: u64,
    pub settled: u64,
    /// The Ethereum block whose proof settled it; all zeros before.
    pub block: Hash,
    /// What the three signers sign.
    pub digest: Hash,
    /// What it pays, in the vault's order: at most 32.
    pub payments: Vec<Payment>,
    /// Once two signatures are gathered: the two the vault is called
    /// with, in the order it asks for (65 bytes each); none before.
    pub signatures: Vec<Signature>,
}

/// A batch, and how to execute it.
#[derive(psio::GraphqlObject)]
pub struct BatchDetail {
    pub batch: Batch,
    /// For each of the three signers: its provider has published its
    /// signature, so `gather` for that signer can succeed. THE SIGNING
    /// APP'S, AS OF THIS READ: the bridge is not told when one is
    /// published, and says nothing of it.
    pub published: Vec<bool>,
    /// The data of the call to the vault that executes the batch, once
    /// two signatures are gathered; empty before. (It is the batch's
    /// number, its payments with each coin's contract, and its two
    /// signatures, as the vault's `execute` takes them.)
    pub call: Bytes,
}

fn coin_said(row: &ethbridge::Coin) -> Coin {
    Coin {
        token: row.token,
        contract: address(&row.contract),
        decimals: row.decimals,
        places: row.places,
        reserve: row.reserve,
        locked: row.locked,
    }
}

fn batch_said(row: &ethbridge::Batch, signers: &[[u8; 20]; 3]) -> Batch {
    Batch {
        nonce: row.nonce,
        status: row.status,
        gathered: row
            .signatures
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.is_empty())
            .fold(0, |bits, (i, _)| bits | 1 << i),
        made: row.made,
        settled: row.settled,
        block: hash(&row.block),
        digest: hash(&row.digest),
        // The row's payments name their requests: not answered here.
        payments: row
            .payments
            .iter()
            .map(|p| Payment {
                token: p.token,
                receiver: address(&p.receiver),
                units: p.units,
            })
            .collect(),
        signatures: ethbridge::call_signatures(row, signers)
            .into_iter()
            .map(Signature)
            .collect(),
    }
}

/// WHAT THE ETHEREUM RELAY HOLDS THAT A PROOF OF FINALITY MUST AGREE
/// WITH: the relay's own row, as the relay answers it (`findState`). A
/// person who brings their own deposit over makes the proof on their
/// device from a beacon node's answer, and the relay takes it only on the
/// network it was set up with and signed by the committee it holds for
/// the period: so the client holds the proof to these before it spends a
/// transaction on it, and takes neither from the beacon node. (The
/// relay's own app says its state as it changes, for what is shown; it
/// does not say these.)
#[derive(psio::GraphqlObject)]
pub struct RelayHeld {
    /// The Ethereum network the relay follows, as it keeps it: JSON, its
    /// genesis validators root, its genesis time and its fork schedule.
    pub network: String,
    /// The sync-committee period the relay is in.
    pub period: u64,
    /// The root of that period's committee.
    pub current: Hash,
    /// The root of the next period's committee; null: the relay has not
    /// been shown it.
    pub next: Option<Hash>,
    /// The finalized beacon block the relay holds: its slot and its root.
    pub slot: u64,
    pub root: Hash,
}

/// A root of the relay's, which keeps it as 64 hex digits: its 32 bytes.
/// (The relay writes each root itself, from evidence it has checked: one
/// that is not 32 bytes is the state of a relay that is not this build's.
/// No test's chain can make the relay hold one, so the refusal here is
/// reached by none.)
fn root_of(text: &str) -> Answer<Hash> {
    ethrelay_core::bytes::<32>(text)
        .map(Hash)
        .map_err(|_| "the relay holds a root that is not 32 bytes".to_string())
}

/// Whether the bridge is set up (its signers are known then).
fn set_up() -> bool {
    ConfigTable::read().get_index_pk().get(&()).is_some()
}

#[psio::graphql_object]
impl Query {
    /// The bridge's terms; null before the bridge is set up. Anybody's to
    /// read.
    fn bridge(&self) -> Option<Bridge> {
        let config = ConfigTable::read().get_index_pk().get(&())?;
        Some(Bridge {
            chain_id: config.chain_id,
            vault: address(&config.vault),
            paused: config.paused,
            fee_bps: config.fee_bps as u32,
            publisher_bps: config.publisher_bps as u32,
            next_fee_bps: config.next_fee_bps as u32,
            next_publisher_bps: config.next_publisher_bps as u32,
            next_fee_at: config.next_fee_at,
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
                    address: address(&custody.address),
                })
                .collect(),
            batch: config.active,
        })
    }

    /// The coins, in the order of their tokens (ETH, the first made, is
    /// first): at most 50, those whose token is above `after` (null: from
    /// the first). Anybody's to read.
    fn coins(&self, after: Option<u32>) -> Vec<Coin> {
        let from = after.map_or(0, |token| token.saturating_add(1));
        if after == Some(u32::MAX) {
            return vec![];
        }
        CoinTable::read()
            .get_index_pk()
            .range(from..=u32::MAX)
            .take(MAX_COINS)
            .map(|row| coin_said(&row))
            .collect()
    }

    /// The coin whose token is `token`; null: the bridge has no such coin.
    /// Anybody's to read.
    fn coin(&self, token: u32) -> Option<Coin> {
        CoinTable::read()
            .get_index_pk()
            .get(&token)
            .map(|row| coin_said(&row))
    }

    /// What is `owner`'s own. Only `owner` may ask.
    fn mine(&self, owner: AccountNumber) -> Answer<Mine> {
        if self.user != Some(owner) {
            return Err("this is the account's own: only that account may read it".to_string());
        }
        // (ETH's coin is there once the bridge is set up.)
        let held = ethbridge::coin_of(&ethbridge::ETH).map_or(0, |eth| {
            ethbridge::Wrapper::call().heldFor(eth.token, owner)
        });
        let deposits = DepositTable::read()
            .get_index_by_owner()
            .range((owner, 0)..=(owner, u64::MAX))
            .rev()
            .take(MAX_ROWS)
            .map(|d| Deposit {
                id: d.id,
                token: d.token,
                amount: d.amount,
                credited: d.credited,
                fee: d.fee,
                bounty: d.bounty,
                publisher: d.publisher.to_string(),
                block: hash(&d.block),
                time: d.time,
            })
            .collect();
        let withdrawals = RequestTable::read()
            .get_index_by_owner()
            .range((owner, 0)..=(owner, u64::MAX))
            .rev()
            .take(MAX_ROWS)
            .map(|r| Withdrawal {
                id: r.id,
                token: r.token,
                receiver: address(&r.receiver),
                amount: r.amount,
                fee: r.fee,
                created: r.created,
                finished: r.finished,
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

    /// What the bridge holds for `owner` of each of the coins `tokens`, in
    /// units, in the order given: at most 50 at a time. Only `owner` may
    /// ask.
    fn held(&self, owner: AccountNumber, tokens: Vec<u32>) -> Answer<Vec<u64>> {
        if self.user != Some(owner) {
            return Err("this is the account's own: only that account may read it".to_string());
        }
        if tokens.len() > MAX_COINS {
            return Err("at most 50 coins at a time".to_string());
        }
        let coins = CoinTable::read();
        tokens
            .iter()
            .map(|token| match coins.get_index_pk().get(token) {
                Some(_) => Ok(ethbridge::Wrapper::call().heldFor(*token, owner)),
                None => Err(format!("the bridge has no coin with the token {token}")),
            })
            .collect()
    }

    /// The batches, the newest first: at most 20. Anybody's to read.
    fn batches(&self) -> Vec<Batch> {
        if !set_up() {
            return vec![];
        }
        let signers = ethbridge::signers();
        BatchTable::read()
            .get_index_pk()
            .iter()
            .rev()
            .take(MAX_BATCHES)
            .map(|row| batch_said(&row, &signers))
            .collect()
    }

    /// The batch `nonce` and how to execute it; null for no batch.
    /// Anybody's to read: it is what the vault is asked to do, public on
    /// Ethereum once sent.
    fn batch(&self, nonce: u64) -> Option<BatchDetail> {
        let row = BatchTable::read().get_index_pk().get(&nonce)?;
        Some(BatchDetail {
            batch: batch_said(&row, &ethbridge::signers()),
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
            call: Bytes(ethbridge::call_of(&row)),
        })
    }

    /// For each of the vault's deposits (its number), in the order given:
    /// whether the bridge has credited it. At most 32 at a time.
    fn credited(&self, ids: Vec<u64>) -> Answer<Vec<bool>> {
        if ids.len() > MAX_IDS {
            return Err("at most 32 deposits at a time".to_string());
        }
        Ok(ids.iter().map(|id| ethbridge::is_credited(*id)).collect())
    }

    /// What the Ethereum relay holds that a proof of finality must agree
    /// with; null before the relay is set up. Anybody's to read: all of it
    /// is public on Ethereum. (Another service's rows are not this one's
    /// to open: the relay is ASKED.)
    fn relay(&self) -> Answer<Option<RelayHeld>> {
        let Some(held) = ethrelay::Wrapper::call().findState() else {
            return Ok(None);
        };
        Ok(Some(RelayHeld {
            network: held.network,
            period: held.period,
            current: root_of(&held.current)?,
            next: held.next.as_deref().map(root_of).transpose()?,
            slot: held.finalized_slot,
            root: root_of(&held.finalized_root)?,
        }))
    }
}

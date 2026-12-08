//! The merkle service's queries (gofractally/psibase#2447, `../DESIGN.md`).
//!
//! DEFAULT DENY. A receipt is given to an account the event names as a
//! party, and to nobody else: to the account signed in on this service's
//! own host, or through the emitting service's own query service, which
//! says which account asks (`receiptFor`). Anyone is told how many merkle
//! events a block has and their root, which is in the block's header
//! anyway. Nothing here lists events to somebody who is not a party to
//! them.

use merkle::tables::{BlockRow, BlockTable, ByPartyTable, LeafRow, LeafTable};
use merkle_core::{leaf_hash, Leaf, Receipt};
use psibase::{AccountNumber, Block, Checksum256, DbId, KvHandle, KvMode, StatusRow, Table};

/// The most receipts one answer lists.
pub const MAX_LIST: usize = 100;

/// The header the node sets on a request it passes on from another app's
/// host (gofractally/psibase#2328).
pub const VIA_HEADER: &str = "X-Psibase-Via";

/// A receipt as a list shows it: enough to choose one, nothing it proves.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct ReceiptRef {
    pub id: u64,
    pub block: u32,
    pub service: AccountNumber,
    pub r#type: String,
}

/// What anyone may know of a block's merkle events.
#[derive(Debug, Clone, PartialEq, Eq, async_graphql::SimpleObject)]
pub struct BlockEvents {
    pub number: u32,
    /// How many merkle events the block has.
    pub count: u32,
    /// Their root, in hex: the `eventMerkleRoot` of the block's header.
    pub root: String,
}

fn leaves() -> LeafTable {
    LeafTable::with_service(merkle::SERVICE)
}

fn status() -> StatusRow {
    let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
    psibase::kv_get::<StatusRow, _>(&native, &psibase::status_key()).unwrap().unwrap()
}

fn block_row(block: u32) -> Option<BlockRow> {
    BlockTable::with_service(merkle::SERVICE).get_index_pk().get(&block)
}

/// The hashes of a block's merkle events, in order.
fn block_hashes(row: &BlockRow) -> Option<Vec<Checksum256>> {
    let table = leaves();
    let index = table.get_index_pk();
    (row.first..row.first + row.count as u64).map(|id| index.get(&id).map(|leaf| leaf_hash(&as_leaf(&leaf)))).collect()
}

fn as_leaf(row: &LeafRow) -> Leaf {
    Leaf { id: row.id, service: row.service, r#type: row.r#type, data: row.data.clone() }
}

pub fn block_events(number: u32) -> BlockEvents {
    let hex = |hash: &Checksum256| hash.iter().map(|b| format!("{b:02x}")).collect::<String>();
    match block_row(number).and_then(|row| Some((row.count, block_hashes(&row)?))) {
        Some((count, hashes)) => BlockEvents { number, count, root: hex(&merkle_core::root(&hashes)) },
        None => BlockEvents { number, count: 0, root: hex(&[0u8; 32]) },
    }
}

/// THE RECEIPT OF ONE EVENT, for `account` if it is a party to it. `Err`
/// says why not, in words for a person. The block must be published: a
/// query reads the head, so that is every event a query can see.
pub fn receipt(id: u64, account: AccountNumber) -> Result<String, String> {
    const NONE: &str = "there is no receipt with this number for this account";
    // (One answer for "no such event" and "not yours": who is not a party
    // is not told that the event exists.)
    let row = leaves().get_index_pk().get(&id).filter(|row| row.parties.contains(&account)).ok_or(NONE)?;
    let in_block = block_row(row.block).ok_or("the block's events are not kept on this node")?;
    let hashes = block_hashes(&in_block).ok_or("the block's events are not kept on this node")?;
    let log = KvHandle::new(DbId::BlockLog, &[], KvMode::Read);
    let block = psibase::kv_get::<Block, _>(&log, &row.block).ok().flatten().ok_or("the block is not in this node's block log")?;
    if merkle_core::root(&hashes) != block.header.eventMerkleRoot {
        return Err("the block's header does not carry the root of the events kept for it".into());
    }
    let path = merkle_core::path(&hashes, row.index as usize).ok_or("the block's events are not kept on this node")?;
    Ok(Receipt::new(&status().chainId, &block.header, &as_leaf(&row), row.index, in_block.count, &path).to_json())
}

/// The receipts `account` is a party to, newest first: those with a
/// number below `before` (0: from the newest), at most `limit` (100 at
/// most); of one emitting service, or of all.
pub fn receipts_of(account: AccountNumber, service: Option<AccountNumber>, before: u64, limit: u32) -> Vec<ReceiptRef> {
    let limit = (limit as usize).min(MAX_LIST);
    let upper = if before == 0 { u64::MAX } else { before - 1 };
    let table = leaves();
    let index = table.get_index_pk();
    ByPartyTable::with_service(merkle::SERVICE)
        .get_index_pk()
        .range((account, 0)..=(account, upper))
        .rev()
        .filter_map(|party| index.get(&party.id))
        .filter(|row| service.is_none_or(|service| row.service == service))
        .take(limit)
        .map(|row| ReceiptRef { id: row.id, block: row.block, service: row.service, r#type: row.r#type.to_string() })
        .collect()
}

#[psibase::service(name = "r-merkle")]
#[allow(non_snake_case)]
mod service {
    use super::*;
    use async_graphql::*;
    use psibase::services::http_server;
    use psibase::*;

    struct Query {
        user: Option<AccountNumber>,
    }

    impl Query {
        fn signed_in(&self) -> async_graphql::Result<AccountNumber> {
            self.user.ok_or_else(|| async_graphql::Error::new("sign in to see your receipts"))
        }
    }

    #[Object]
    impl Query {
        /// How many merkle events a block has, and their root.
        async fn block(&self, number: u32) -> BlockEvents {
            block_events(number)
        }

        /// The receipt of one event the signed-in account is a party to:
        /// the text of the file.
        async fn receipt(&self, id: u64) -> async_graphql::Result<String> {
            receipt(id, self.signed_in()?).map_err(async_graphql::Error::new)
        }

        /// The signed-in account's own receipts, newest first.
        async fn my_receipts(&self, before: Option<u64>, limit: Option<u32>) -> async_graphql::Result<Vec<ReceiptRef>> {
            Ok(receipts_of(self.signed_in()?, None, before.unwrap_or(0), limit.unwrap_or(20)))
        }
    }

    /// The service the sender answers for: itself, or the service whose
    /// registered query service it is.
    fn emitter_asking(service: AccountNumber) {
        let sender = get_sender();
        if sender != service && http_server::Wrapper::call().getServer(service) != Some(sender) {
            abort_message("only the emitting service or its query service asks for its events' receipts");
        }
    }

    /// FOR THE EMITTING SERVICE'S OWN QUERY SERVICE: the receipt of event
    /// `id`, which `service` emitted, for `account`, a party to it. The
    /// sender must be `service` or its registered query service; it says
    /// who is asking, as it is the one that knows who is signed in on its
    /// host. None when there is no such event of that service for that
    /// account.
    #[action]
    fn receiptFor(service: AccountNumber, id: u64, account: AccountNumber) -> Option<String> {
        emitter_asking(service);
        leaves().get_index_pk().get(&id).filter(|row| row.service == service)?;
        receipt(id, account).ok()
    }

    /// For the same senders: the receipts of `service`'s events that
    /// `account` is a party to, newest first, below `before` (0: from the
    /// newest), at most `limit` (100 at most).
    #[action]
    fn receiptsOf(service: AccountNumber, account: AccountNumber, before: u64, limit: u32) -> Vec<ReceiptRef> {
        emitter_asking(service);
        receipts_of(account, Some(service), before, limit)
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(request: HttpRequest, socket: Option<i32>, user: Option<AccountNumber>) -> Option<HttpReply> {
        assert_eq!(get_sender(), http_server::SERVICE, "permission denied: only 'http-server' may call serveSys");
        // The session of this service's own host, and of no other: not of
        // an account this server is reused by, nor of another app's page
        // asking through the node (gofractally/psibase#2328).
        let root = http_server::Wrapper::call().rootHost(request.host.clone());
        let root = root.to_string_lossy();
        let via = request.headers.iter().any(|header| header.matches(VIA_HEADER));
        let user = (!via && request.host.eq_ignore_ascii_case(&format!("merkle.{root}"))).then_some(user).flatten();
        None.or_else(|| serve_graphql(&request, Query { user })).or_else(|| serve_graphiql(&request))
    }
}

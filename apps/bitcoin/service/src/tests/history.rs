//! HISTORY IS ROWS, AND IS CLEANED UP. Tests on the simulated chain, as
//! the rest of `tests.rs`: Bitcoin is made here, and the relay, the signing
//! service and the ledger are the real ones.
//!
//! What is tested: a credited deposit, a finished request and a settled
//! batch are rows in state, each with the time of the block that made it
//! history; no stored event is emitted; a history row is kept 548 days and
//! then goes, a bounded number at a time, with nothing else; what the bridge
//! decides by (an open request, an outstanding batch, the outputs, its own
//! transactions) never goes; and the query service's three history reads
//! answer from the rows.
//!
//! TIME. Every action a test pushes is a block of its own, a second after
//! the one before. `at` names the time of the next block, so the action
//! pushed next runs at exactly that second: a row's time is known, and a
//! clean-up is run one second short of 548 days and then at 548 days.

use super::*;
use crate::{
    Batch, Deposit, DepositTable, RequestTable, SignatureTable, TxTable, UtxoTable, Withdrawal,
    HISTORY_SECONDS, MAX_CLEAN, PRUNE_BATCH_ROWS, PRUNE_PER_RECORD,
};
use serde_json::{json, Value};

/// The next block of the chain is at `seconds` (since 1970): the action
/// pushed next runs then.
fn at(chain: &Chain, seconds: u64) {
    chain.start_block_at(psibase::BlockTime::from_ticks(seconds as u32));
}
/// Bitcoin goes on to the chain's time: one more block, a minute before
/// `seconds`, brought to the relay, which then is not stale for six hours.
/// The chain's time is `seconds` or a little less.
fn bitcoin_goes_on(chain: &Chain, world: &mut World, seconds: u64) -> Result<(), Error> {
    world.bitcoin.time = seconds as u32 - 60;
    let block = world.bitcoin.block();
    world.bitcoin.time = world.bitcoin.tip_time() + 1;
    headers(chain, world, &[block])
}
/// Bitcoin's next block is a second after its newest (not ten minutes: a
/// test that mines many must not run ahead of the chain's clock, which the
/// relay holds a header's time to).
fn close(world: &mut World) {
    world.bitcoin.time = world.bitcoin.tip_time() + 1;
}

/// A transaction of Bitcoin's that is two blocks deep and that the relay
/// knows: what a proof of it is made of.
struct Proven {
    raw: String,
    txid: String,
    block: String,
    siblings: Vec<String>,
}
impl Proven {
    /// The output `vout` as the bridge names it.
    fn outpoint(&self, vout: u32) -> String {
        format!("{}:{:08x}", self.txid, vout)
    }
    /// The publisher proves the output `vout` as a deposit.
    fn deposit(&self, chain: &Chain, world: &World, vout: u32) -> Result<(), Error> {
        Wrapper::push_from(chain, world.publisher)
            .deposit(
                self.raw.clone(),
                self.block.clone(),
                self.siblings.clone(),
                1,
                vout,
            )
            .get()
    }
    /// The publisher proves it as a batch's payment.
    fn complete(&self, chain: &Chain, world: &World) -> Result<(), Error> {
        Wrapper::push_from(chain, world.publisher)
            .complete(
                self.raw.clone(),
                self.block.clone(),
                self.siblings.clone(),
                1,
            )
            .get()
    }
}
/// Bitcoin confirms `tx` (a block holding it, and one on top), and the
/// relay is told.
fn confirmed(chain: &Chain, world: &mut World, tx: &Transaction) -> Result<Proven, Error> {
    let (block, siblings) = world.bitcoin.block_holding(tx);
    close(world);
    let on_top = world.bitcoin.block();
    close(world);
    headers(chain, world, &[block, on_top])?;
    Ok(Proven {
        raw: btc::bitcoin::consensus::encode::serialize_hex(tx),
        txid: tx.compute_txid().to_string(),
        block: block.block_hash().to_string(),
        siblings,
    })
}
/// `owner` is given a deposit address, and ONE Bitcoin transaction pays it
/// `values`, an output each, confirmed. Nothing is proven to the bridge
/// yet: each output is a deposit of its own (`Proven::deposit`).
fn paid(
    chain: &Chain,
    world: &mut World,
    owner: AccountNumber,
    values: &[u64],
) -> Result<Proven, Error> {
    let address = Wrapper::push_from(chain, owner).newAddress().get()?;
    let mut tx = paying(&address.script, 0);
    tx.output = values
        .iter()
        .map(|value| TxOut {
            value: Amount::from_sat(*value),
            script_pubkey: ScriptBuf::from_hex(&address.script).unwrap(),
        })
        .collect();
    confirmed(chain, world, &tx)
}
/// An address that is nothing of the bridge's: where a withdrawal goes.
fn outside(world: &World) -> String {
    let key = btc::bitcoin::CompressedPublicKey(
        Xpub::from_str(&world.policy.xpubs[2])
            .unwrap()
            .derive_pub(
                &btc::bitcoin::secp256k1::Secp256k1::new(),
                &[btc::bitcoin::bip32::ChildNumber::from_normal_idx(77).unwrap()],
            )
            .unwrap()
            .public_key,
    );
    btc::bitcoin::Address::p2wpkh(&key, btc::bitcoin::Network::Regtest).to_string()
}
/// `who` asks to withdraw `amount` (a fee allowance of 10,000): the
/// request's number.
fn withdraw(chain: &Chain, world: &World, who: AccountNumber, amount: u64) -> Result<u64, Error> {
    Wrapper::push_from(chain, who)
        .withdraw(outside(world), amount, 10_000)
        .get()
}
/// `who` asks, and takes it back: a cancelled request. Its number.
fn cancelled(chain: &Chain, world: &World, who: AccountNumber, amount: u64) -> Result<u64, Error> {
    let id = withdraw(chain, world, who, amount)?;
    Wrapper::push_from(chain, who).cancel(id).get()?;
    Ok(id)
}
/// The batch that is due is made (the policy's batches hold one request).
fn batch(chain: &Chain, world: &World) -> Result<u32, Error> {
    let id = Wrapper::push_from(chain, world.publisher)
        .makeBatch()
        .get()?;
    assert_ne!(id, 0, "a batch was made");
    Ok(id)
}
/// `signers` are asked for their signatures of `batch`'s first revision,
/// sign as their daemons do, and the bridge gathers them. With two the
/// transaction is whole: answers it.
fn signed(chain: &Chain, world: &World, batch: u32, signers: &[u8]) -> Result<Transaction, Error> {
    for signer in signers {
        Wrapper::push_from(chain, world.publisher)
            .requestSigs(batch, 0, *signer, 16)
            .get()?;
    }
    chain.start_block();
    chain.start_block();
    for signer in signers {
        let links: Vec<_> = chain
            .open::<_, SigningLinkTable>()
            .get_index_pk()
            .range((batch, 0, *signer, 0)..=(batch, 0, *signer, u32::MAX))
            .collect();
        for link in links {
            let asked = signing::Wrapper::push_from(chain, world.publisher)
                .getRequest(link.request)
                .get()?;
            let signature =
                signing_core::sign(&seed(*signer as usize), asked.key, &asked.path, &asked.hash)
                    .unwrap();
            signing::Wrapper::push_from(chain, world.providers[*signer as usize])
                .publishSig(link.request, signature)
                .get()?;
        }
        Wrapper::push_from(chain, world.publisher)
            .gather(batch, 0, *signer)
            .get()?;
    }
    let revision = chain
        .open::<_, RevisionTable>()
        .get_index_pk()
        .get(&(batch, 0))
        .unwrap();
    Ok(btc::decode(&revision.raw, 400_000).unwrap())
}

// ---- the rows, read from the chain's state ---------------------------------

fn deposits(chain: &Chain) -> Vec<Deposit> {
    chain
        .open::<_, DepositTable>()
        .get_index_pk()
        .iter()
        .collect()
}
/// The deposits' outpoints, the one credited longest ago first.
fn deposit_ids(chain: &Chain) -> Vec<String> {
    let mut rows = deposits(chain);
    rows.sort_by_key(|d| (d.credited_at, d.id.clone()));
    rows.into_iter().map(|d| d.id).collect()
}
fn requests(chain: &Chain) -> Vec<Withdrawal> {
    chain
        .open::<_, RequestTable>()
        .get_index_pk()
        .iter()
        .collect()
}
fn request(chain: &Chain, id: u64) -> Option<Withdrawal> {
    chain.open::<_, RequestTable>().get_index_pk().get(&id)
}
fn request_ids(chain: &Chain) -> Vec<u64> {
    requests(chain).into_iter().map(|r| r.id).collect()
}
fn batch_row(chain: &Chain, id: u32) -> Option<Batch> {
    chain.open::<_, BatchTable>().get_index_pk().get(&id)
}
fn batch_ids(chain: &Chain) -> Vec<u32> {
    chain
        .open::<_, BatchTable>()
        .get_index_pk()
        .iter()
        .map(|b| b.id)
        .collect()
}
/// How many rows a batch has: its signing links, its signatures, its
/// revisions, and its own (1 or 0).
fn batch_rows(chain: &Chain, id: u32) -> (usize, usize, usize, usize) {
    (
        chain
            .open::<_, SigningLinkTable>()
            .get_index_pk()
            .range((id, 0, 0, 0)..=(id, u32::MAX, u8::MAX, u32::MAX))
            .count(),
        chain
            .open::<_, SignatureTable>()
            .get_index_pk()
            .range((id, 0, 0)..=(id, u32::MAX, u8::MAX))
            .count(),
        chain
            .open::<_, RevisionTable>()
            .get_index_pk()
            .range((id, 0)..=(id, u32::MAX))
            .count(),
        batch_row(chain, id).map_or(0, |_| 1),
    )
}
/// Every output the bridge knows, as JSON (the guard's rows, whole).
fn outputs(chain: &Chain) -> Vec<Value> {
    chain
        .open::<_, UtxoTable>()
        .get_index_pk()
        .iter()
        .map(|u| json!(u))
        .collect()
}
/// The ids of the Bitcoin transactions the bridge fixed (the other guard).
fn bridge_transactions(chain: &Chain) -> Vec<String> {
    chain
        .open::<_, TxTable>()
        .get_index_pk()
        .iter()
        .map(|t| t.txid)
        .collect()
}
/// EVERY INDEX OF A HISTORY TABLE FINDS EXACTLY THE ROWS THAT ARE THERE: no
/// entry is left behind for a row that went, and none is missing.
fn indexes_agree(chain: &Chain) {
    let table = chain.open::<_, DepositTable>();
    let rows = table.get_index_pk().iter().count();
    assert_eq!(table.get_index_by_height().iter().count(), rows);
    assert_eq!(table.get_index_by_owner().iter().count(), rows);
    assert_eq!(table.get_index_by_credited().iter().count(), rows);
    let table = chain.open::<_, RequestTable>();
    let rows = table.get_index_pk().iter().count();
    assert_eq!(table.get_index_by_status().iter().count(), rows);
    assert_eq!(table.get_index_by_owner().iter().count(), rows);
    assert_eq!(table.get_index_by_finished().iter().count(), rows);
    assert_eq!(table.get_index_by_owner_open().iter().count(), rows);
    // A REQUEST IS OPEN EXACTLY WHILE IT HAS NO TIME IT FINISHED: paid and
    // cancelled are finished, every other status is open. (The clean-up goes
    // by that time, and so does the index an account's open requests are
    // read by: a status written without it leaves the entry where it was.)
    for r in table.get_index_pk().iter() {
        let finished = matches!(r.status, status::PAID | status::CANCELLED);
        assert_eq!(
            finished,
            r.finished != 0,
            "request {}: status {}, finished at {}",
            r.id,
            r.status,
            r.finished
        );
    }
    let table = chain.open::<_, BatchTable>();
    let rows = table.get_index_pk().iter().count();
    assert_eq!(table.get_index_by_status().iter().count(), rows);
    assert_eq!(table.get_index_by_settled().iter().count(), rows);
}
/// THE BRIDGE'S AUDIT, as every action that moves funds runs it (`audit`),
/// held from outside, and one thing more: what the bridge holds is the sum
/// of its unspent outputs' rows (the guard's rows are all there). And the
/// history tables' indexes agree with their rows.
fn audit_holds(chain: &Chain) {
    let c = config(chain);
    assert_eq!(c.reserve, c.liability, "tracked reserve and liability");
    assert_eq!(
        Tokens::push_from(chain, APP)
            .getBalance(c.token, APP)
            .get()
            .unwrap()
            .value,
        c.escrow,
        "the bridge's own balance is what is locked"
    );
    let token = Tokens::push_from(chain, APP)
        .getToken(c.token)
        .get()
        .unwrap()
        .unwrap();
    assert!(
        token.issued - token.retired <= c.liability,
        "no unbacked supply"
    );
    let unspent: u64 = chain
        .open::<_, UtxoTable>()
        .get_index_pk()
        .iter()
        .filter(|u| u.status != 2)
        .map(|u| u.value)
        .sum();
    assert_eq!(unspent, c.reserve, "the reserve is the unspent outputs");
    indexes_agree(chain);
}
/// `clean(n)`, called by `who`: how many rows went.
fn clean(chain: &Chain, who: AccountNumber, n: u32) -> u32 {
    Wrapper::push_from(chain, who).clean(n).get().unwrap()
}

// ---- the query service's reads ---------------------------------------------

/// A GET at the app's host, as nobody: the status and the JSON answered.
fn get(chain: &Chain, path: &str) -> (u16, Value) {
    let reply = chain.get(APP, path).unwrap();
    let body = serde_json::from_slice(&reply.body)
        .unwrap_or_else(|_| panic!("{path}: {}", String::from_utf8_lossy(&reply.body)));
    (reply.status, body)
}
/// A page of a list: its rows and its cursor to the next page.
fn page(chain: &Chain, path: &str) -> (Vec<Value>, Option<String>) {
    let (status, body) = get(chain, path);
    assert_eq!(status, 200, "{path}: {body}");
    (
        body["rows"].as_array().expect("rows").clone(),
        body["next"].as_str().map(str::to_string),
    )
}
/// A finished request as `/explorer/retired` answers it, from its row: the
/// state it finished from as `status` (a cancelled one's `cancelled_from`;
/// a paid one's 1, it was in a batch), why (`reason`) and when (`retired`).
fn retired(r: &Withdrawal) -> Value {
    let paid = r.status == status::PAID;
    let mut row = json!(r);
    row["status"] = if paid {
        json!(status::IN_BATCH)
    } else {
        json!(r.cancelled_from)
    };
    row["reason"] = json!(if paid { "paid" } else { "cancelled" });
    row["retired"] = json!(r.finished);
    row
}
/// The cursor of a page of `/explorer/retired` that ends with the request
/// `id`: when it finished, and its number.
fn finished_cursor(chain: &Chain, id: u64) -> String {
    let r = request(chain, id).expect("the request");
    assert_ne!(r.finished, 0, "request {id} is finished");
    format!("{}-{}", r.finished, r.id)
}

// ---- a row for each thing that happened ------------------------------------

/// The faults this catches: `deposit` writing no receipt, or one with a
/// member left out or wrong (the split, who proved it, the fee terms that
/// applied, the Bitcoin block, the time); a time that is not the block's.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn a_credited_deposit_is_a_row_whole_with_its_time(chain: Chain) -> Result<(), Error> {
    let mut world = world(&chain)?;
    let token = set_up(&chain, &world)?;
    // A fee (30 in 10,000 of the deposit, 4,000 in 10,000 of that to whoever
    // proves it), so that every part of the split is a figure of its own.
    Wrapper::push_from(&chain, APP)
        .setDepFees(30, 4_000)
        .get()?;
    let alice = world.alice;
    let coin = paid(&chain, &mut world, alice, &[1_000_000, 250_000])?;
    assert!(deposits(&chain).is_empty(), "nothing is credited yet");
    let height = btcrelay::Wrapper::push(&chain).getState().get()?.height - 1;

    let when = NOW as u64 + 1_000;
    at(&chain, when);
    coin.deposit(&chain, &world, 1)?;

    let (net, treasury_fee, bounty) = btc::deposit_split(250_000, 30, 4_000).unwrap();
    assert_eq!((net, treasury_fee, bounty), (249_250, 450, 300));
    let rows = deposits(&chain);
    assert_eq!(rows.len(), 1, "one receipt for the one output proven");
    assert_eq!(
        json!(rows[0]),
        json!({
            "id": coin.outpoint(1),
            "txid": coin.txid,
            "vout": 1,
            "owner": "alice",
            "address_index": 0,
            "value": 250_000,
            "credited": net,
            "fee": 250_000 - net,
            "bounty": bounty,
            "publisher": "publisher",
            "fee_bps": 30,
            "publisher_bps": 4_000,
            "height": height,
            "block": coin.block,
            "credited_at": when,
            "legacy": false,
        })
    );
    assert_eq!(held(&chain, token, alice), net);
    // The other output of the same transaction is another deposit, with a
    // receipt of its own and its own time.
    at(&chain, when + 50);
    coin.deposit(&chain, &world, 0)?;
    let rows = deposits(&chain);
    assert_eq!(rows.len(), 2);
    assert_eq!(
        (rows[0].id.clone(), rows[0].value, rows[0].credited_at),
        (coin.outpoint(0), 1_000_000, when + 50)
    );
    audit_holds(&chain);
    Ok(())
}

/// The faults this catches: a cancelled request erased (nothing left to
/// find it by); its row left as it was (still "queued", or with no time);
/// the state it was cancelled from lost, or written into `status`; a
/// cancelled request cancelled, and given back, a second time.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn a_cancelled_request_stays_a_row_with_its_time_and_the_state_it_was_cancelled_from(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    let token = set_up(&chain, &world)?;
    let alice = world.alice;
    let coin = paid(&chain, &mut world, alice, &[1_000_000])?;
    coin.deposit(&chain, &world, 0)?;
    let before = held(&chain, token, alice);

    // CANCELLED WHILE QUEUED.
    let first = withdraw(&chain, &world, alice, 500_000)?;
    let asked = request(&chain, first).unwrap();
    assert_eq!(
        (asked.status, asked.finished, asked.cancelled_from),
        (status::QUEUED, 0, None),
        "an open request has no time and was cancelled from nothing"
    );
    let when = NOW as u64 + 1_000;
    at(&chain, when);
    Wrapper::push_from(&chain, alice).cancel(first).get()?;
    let row = request(&chain, first).expect("a cancelled request stays a row");
    let mut expected = json!(asked);
    expected["status"] = json!(status::CANCELLED);
    expected["finished"] = json!(when);
    expected["cancelled_from"] = json!(status::QUEUED);
    assert_eq!(json!(row), expected, "the row as asked, cancelled");
    assert_eq!(held(&chain, token, alice), before, "given back");
    assert_eq!(config(&chain).escrow, 0);

    // A cancelled request is not cancelled again, and nothing is given back twice.
    assert!(
        refused(Wrapper::push_from(&chain, alice).cancel(first).get())
            .contains("Withdrawal already cancelled")
    );
    assert_eq!(held(&chain, token, alice), before);
    assert_eq!(json!(request(&chain, first).unwrap()), expected);

    // CANCELLED WHILE WAITING FOR THE RESERVE (5): two requests each of
    // which the bridge's one output can pay; the first is put into a batch,
    // which takes the output, and the second then waits for the reserve.
    let second = withdraw(&chain, &world, alice, 500_000)?;
    let third = withdraw(&chain, &world, alice, 400_000)?;
    batch(&chain, &world)?;
    assert_eq!(
        Wrapper::push_from(&chain, world.publisher)
            .makeBatch()
            .get()?,
        0,
        "no batch can be made of the third"
    );
    assert_eq!(
        request(&chain, third).unwrap().status,
        status::WAITING_FOR_RESERVE
    );
    Wrapper::push_from(&chain, alice).cancel(third).get()?;
    let row = request(&chain, third).unwrap();
    assert_eq!(
        (row.status, row.cancelled_from),
        (status::CANCELLED, Some(status::WAITING_FOR_RESERVE))
    );
    assert!(row.finished > when);
    // The one in the batch is open, and cannot be cancelled.
    assert!(
        refused(Wrapper::push_from(&chain, alice).cancel(second).get())
            .contains("Committed withdrawals cannot be cancelled")
    );
    assert_eq!(
        request_ids(&chain),
        [first, second, third],
        "every request is a row"
    );
    audit_holds(&chain);
    Ok(())
}

/// The faults this catches: a paid request, or a settled batch, with no
/// time (it would never be cleaned up), or with a time that is not the
/// block's; an open request or an outstanding batch that has a time (it
/// would be cleaned up while the bridge still owes it).
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn a_paid_request_and_its_settled_batch_have_the_time_they_were_paid(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    set_up(&chain, &world)?;
    let alice = world.alice;
    let coin = paid(&chain, &mut world, alice, &[1_000_000])?;
    coin.deposit(&chain, &world, 0)?;
    let asked = withdraw(&chain, &world, alice, 500_000)?;
    let made = batch(&chain, &world)?;
    let payment = signed(&chain, &world, made, &[0, 1])?;
    let proof = confirmed(&chain, &mut world, &payment)?;
    // In a batch, signed, confirmed on Bitcoin and not proven here: open.
    let open = request(&chain, asked).unwrap();
    assert_eq!(
        (open.status, open.finished, open.cancelled_from),
        (status::IN_BATCH, 0, None)
    );
    let outstanding = batch_row(&chain, made).unwrap();
    assert_eq!((outstanding.status, outstanding.settled), (0, 0));

    let when = NOW as u64 + 1_000;
    at(&chain, when);
    proof.complete(&chain, &world)?;
    let paid_row = request(&chain, asked).unwrap();
    assert_eq!(
        (
            paid_row.status,
            paid_row.finished,
            paid_row.cancelled_from,
            paid_row.txid.clone()
        ),
        (status::PAID, when, None, proof.txid.clone())
    );
    assert!(paid_row.paid_fee > 0);
    let settled = batch_row(&chain, made).unwrap();
    assert_eq!(
        (settled.status, settled.settled, settled.txid),
        (1, when, proof.txid.clone())
    );
    audit_holds(&chain);
    Ok(())
}

/// The faults this catches: a stored (history) event emitted by any action,
/// which a node would keep outside state and which the owner's rule
/// forbids; the service still declaring one.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn no_action_emits_a_stored_event(chain: Chain) -> Result<(), Error> {
    // What the service declares: no history event, and no merkle event.
    let declared = <Wrapper as psibase::ToServiceSchema>::schema();
    assert!(
        declared.history.is_empty(),
        "the service declares a history event"
    );
    assert!(
        declared.merkle.is_empty(),
        "the service declares a merkle event"
    );

    // Every action that changes anything, run: set up, an address, a
    // deposit, a withdrawal cancelled, one batched, signed and paid, a fee
    // set, and the clean-up removing rows.
    let mut world = world(&chain)?;
    set_up(&chain, &world)?;
    let alice = world.alice;
    let coin = paid(&chain, &mut world, alice, &[1_000_000, 1_000_000])?;
    coin.deposit(&chain, &world, 0)?;
    cancelled(&chain, &world, alice, 300_000)?;
    withdraw(&chain, &world, alice, 500_000)?;
    let made = batch(&chain, &world)?;
    let payment = signed(&chain, &world, made, &[0, 1])?;
    let proof = confirmed(&chain, &mut world, &payment)?;
    proof.complete(&chain, &world)?;
    Wrapper::push_from(&chain, APP).setDepFees(30, 10).get()?;
    let later = NOW as u64 + HISTORY_SECONDS + 10_000;
    at(&chain, later);
    bitcoin_goes_on(&chain, &mut world, later)?;
    // (A new deposit and a new cancelled request: each removes old rows.)
    coin.deposit(&chain, &world, 1)?;
    cancelled(&chain, &world, alice, 300_000)?;
    assert!(clean(&chain, world.publisher, 64) > 0, "rows were removed");

    chain.finish_block();
    chain.start_block();
    let events = chain.take_events();
    let ours: Vec<_> = events.iter().filter(|e| e.service == APP).collect();
    // (The bridge's events are seen here: its UI events, which are kind 0
    // and are not stored.)
    assert!(
        ours.iter().filter(|e| e.kind == 0).count() >= 10,
        "the bridge's UI events are among them: {}",
        ours.len()
    );
    let stored: Vec<_> = ours.iter().filter(|e| e.kind != 0).collect();
    assert!(
        stored.is_empty(),
        "the bridge emitted {} stored event(s)",
        stored.len()
    );
    Ok(())
}

// ---- kept 548 days, then cleaned up ----------------------------------------

/// The faults this catches: a receipt removed before it is 548 days old (a
/// second early is early); none removed by a new deposit once it is; more
/// than two removed by one new deposit; a newer one removed before an older
/// one; an index entry left behind; an output's row (the guard) removed
/// with its receipt.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn a_new_deposit_removes_the_two_oldest_expired_receipts_and_no_more(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    set_up(&chain, &world)?;
    let alice = world.alice;
    // Eight outputs of one transaction: five are proven now, three later.
    let coin = paid(&chain, &mut world, alice, &[100_000; 8])?;
    // (Credited 100 seconds apart: at `first`, `first + 100`, ...)
    let first = NOW as u64 + 1_000;
    for vout in 0..5 {
        at(&chain, first + 100 * vout as u64);
        coin.deposit(&chain, &world, vout)?;
    }
    let old: Vec<String> = (0..5).map(|vout| coin.outpoint(vout)).collect();
    assert_eq!(deposit_ids(&chain), old);
    assert_eq!(
        deposits(&chain)
            .iter()
            .map(|d| d.credited_at)
            .collect::<Vec<_>>(),
        (0..5).map(|n| first + 100 * n).collect::<Vec<_>>()
    );
    let guard = outputs(&chain);
    assert_eq!(guard.len(), 5);
    assert_eq!(PRUNE_PER_RECORD, 2);

    // ONE SECOND SHORT OF 548 DAYS for the oldest: a new deposit removes
    // nothing.
    at(&chain, first + HISTORY_SECONDS - 600);
    bitcoin_goes_on(&chain, &mut world, first + HISTORY_SECONDS - 600)?;
    at(&chain, first + HISTORY_SECONDS - 1);
    coin.deposit(&chain, &world, 5)?;
    assert_eq!(
        deposit_ids(&chain),
        [&old[..], &[coin.outpoint(5)]].concat(),
        "nothing is 548 days old yet"
    );
    audit_holds(&chain);

    // AT 548 DAYS for the second oldest, to the second (and so past it for
    // the oldest), and not yet for the third: the next deposit removes
    // those two.
    at(&chain, first + 100 + HISTORY_SECONDS);
    coin.deposit(&chain, &world, 6)?;
    assert_eq!(
        deposit_ids(&chain),
        [&old[2..], &[coin.outpoint(5), coin.outpoint(6)]].concat(),
        "the two that are 548 days old went, and the third, 100 seconds younger, did not"
    );
    audit_holds(&chain);

    // THREE ARE EXPIRED NOW: the next deposit removes the two oldest of
    // them, and no more.
    at(&chain, first + 400 + HISTORY_SECONDS + 60);
    coin.deposit(&chain, &world, 7)?;
    assert_eq!(
        deposit_ids(&chain),
        [
            old[4].clone(),
            coin.outpoint(5),
            coin.outpoint(6),
            coin.outpoint(7)
        ],
        "two went, oldest first, and the third expired one stays for the next"
    );
    audit_holds(&chain);

    // THE GUARD: every output's row is there, the five old ones as they were.
    let outputs = outputs(&chain);
    assert_eq!(outputs.len(), 8);
    for row in &guard {
        assert!(outputs.contains(row), "an output's row changed or went");
    }
    Ok(())
}

/// The faults this catches: a finished request removed early, or not at
/// all; more than two removed by one newly finished request; AN OPEN
/// REQUEST REMOVED because it is old (it is what the bridge owes: the
/// allowance locked for it would be nobody's).
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn a_newly_finished_request_removes_the_two_oldest_expired_ones_and_never_an_open_one(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    let token = set_up(&chain, &world)?;
    let alice = world.alice;
    let coin = paid(&chain, &mut world, alice, &[1_000_000])?;
    coin.deposit(&chain, &world, 0)?;

    // An open request, older than everything else here: it stays queued.
    let open = withdraw(&chain, &world, alice, 30_000)?;
    // Five cancelled ones, finished 100 seconds apart from `first` on.
    let first = NOW as u64 + 1_000;
    let mut old = vec![];
    for n in 0..5 {
        let id = withdraw(&chain, &world, alice, 20_000 + n)?;
        at(&chain, first + 100 * n);
        Wrapper::push_from(&chain, alice).cancel(id).get()?;
        old.push(id);
    }
    assert_eq!(
        old.iter()
            .map(|id| request(&chain, *id).unwrap().finished)
            .collect::<Vec<_>>(),
        (0..5).map(|n| first + 100 * n).collect::<Vec<_>>()
    );
    let locked = config(&chain).escrow;
    assert!(locked > 30_000, "the open request's allowance is locked");

    // ONE SECOND SHORT OF 548 DAYS for the oldest: a newly cancelled
    // request removes nothing.
    at(&chain, first + HISTORY_SECONDS - 600);
    bitcoin_goes_on(&chain, &mut world, first + HISTORY_SECONDS - 600)?;
    let a = withdraw(&chain, &world, alice, 21_000)?;
    at(&chain, first + HISTORY_SECONDS - 1);
    Wrapper::push_from(&chain, alice).cancel(a).get()?;
    assert_eq!(
        request_ids(&chain),
        [&[open][..], &old[..], &[a]].concat(),
        "nothing is 548 days old yet"
    );
    audit_holds(&chain);

    // AT 548 DAYS for the second oldest, to the second (and so past it for
    // the oldest), and not yet for the third.
    let b = withdraw(&chain, &world, alice, 22_000)?;
    at(&chain, first + 100 + HISTORY_SECONDS);
    Wrapper::push_from(&chain, alice).cancel(b).get()?;
    assert_eq!(
        request_ids(&chain),
        [&[open][..], &old[2..], &[a, b]].concat(),
        "the two that are 548 days old went; the open one, older than both, did not"
    );
    audit_holds(&chain);

    // THREE ARE EXPIRED NOW: the next one removes two, and no more.
    at(&chain, first + 400 + HISTORY_SECONDS + 60);
    let c = cancelled(&chain, &world, alice, 23_000)?;
    assert_eq!(
        request_ids(&chain),
        [open, old[4], a, b, c],
        "two went, oldest first, and the third expired one stays for the next"
    );
    audit_holds(&chain);

    // THE OPEN REQUEST, 548 days old and more, is as it was asked: still
    // queued, its allowance still locked, and its owner can still take it back.
    let row = request(&chain, open).unwrap();
    assert_eq!((row.status, row.finished), (status::QUEUED, 0));
    assert_eq!(config(&chain).escrow, locked);
    let before = held(&chain, token, alice);
    Wrapper::push_from(&chain, alice).cancel(open).get()?;
    assert_eq!(held(&chain, token, alice), before + locked);
    audit_holds(&chain);
    Ok(())
}

/// The faults this catches: THE GUARD REMOVED WITH THE HISTORY: once a
/// deposit's receipt is cleaned up, the same output proven again would be
/// credited a second time (tokens minted for bitcoin the bridge was paid
/// once). The audit cannot see that: both sides of it rise together. Only
/// the output's row refuses it.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn the_guard_outlives_the_history_a_deposit_cleaned_up_is_still_refused_a_second_time(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    let token = set_up(&chain, &world)?;
    let alice = world.alice;
    let coin = paid(&chain, &mut world, alice, &[1_000_000])?;
    coin.deposit(&chain, &world, 0)?;
    let credited = held(&chain, token, alice);
    let guard = outputs(&chain);
    assert_eq!(guard.len(), 1);
    assert_eq!(deposit_ids(&chain), [coin.outpoint(0)]);
    assert!(refused(coin.deposit(&chain, &world, 0)).contains("Bitcoin output already processed"));

    // 548 days and more later the receipt is cleaned up, and nothing of the
    // history tables knows the deposit any more.
    let later = NOW as u64 + HISTORY_SECONDS + 10_000;
    at(&chain, later);
    assert_eq!(clean(&chain, world.treasury, 64), 1);
    assert!(deposits(&chain).is_empty(), "the receipt went");
    assert_eq!(
        get(
            &chain,
            &format!("/explorer/deposit?outpoint={}-00000000", coin.txid)
        ),
        (200, Value::Null)
    );
    // THE SAME PROOF, BROUGHT AGAIN while Bitcoin goes on and the relay is
    // live, IS REFUSED as it was on the first day, and nothing is credited:
    bitcoin_goes_on(&chain, &mut world, later)?;
    let again = coin.deposit(&chain, &world, 0);
    assert!(
        again.is_err(),
        "THE SAME OUTPUT WAS CREDITED A SECOND TIME: {} held, {} in reserve",
        held(&chain, token, alice),
        config(&chain).reserve
    );
    assert!(refused(again).contains("Bitcoin output already processed"));
    assert_eq!(held(&chain, token, alice), credited);
    assert_eq!(config(&chain).reserve, 1_000_000);
    assert!(deposits(&chain).is_empty());
    // because THE OUTPUT'S ROW IS STILL THERE, as it was.
    assert_eq!(outputs(&chain), guard);
    // And the page is still told the output is credited.
    let said = ask(
        &chain,
        None,
        &format!(r#"query {{ credited(outpoints: ["{}:0"]) }}"#, coin.txid),
    );
    assert_eq!(said["data"]["credited"], json!([true]), "{said}");
    audit_holds(&chain);
    Ok(())
}

/// The faults this catches: more than two batches cleaned up by one newly
/// settled batch; an OUTSTANDING batch removed because it is old (the
/// payment it fixed could no longer be proven, and its requests' allowances
/// would stay locked for good); a batch's own row removed while rows of it
/// are left; a paid request not removed with the others; THE BRIDGE'S
/// TRANSACTIONS' ROWS removed with their batch (a payment the bridge made
/// could be proven to it as a deposit); a settled batch that was cleaned up
/// settled a second time.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn a_newly_settled_batch_removes_two_expired_batches_and_never_an_outstanding_one(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    set_up(&chain, &world)?;
    let alice = world.alice;
    let coin = paid(&chain, &mut world, alice, &[100_000; 6])?;
    for vout in 0..6 {
        coin.deposit(&chain, &world, vout)?;
    }
    // Five requests, each in a batch of its own (one output pays each).
    let mut asked = vec![];
    let mut made = vec![];
    for _ in 0..5 {
        asked.push(withdraw(&chain, &world, alice, 50_000)?);
        made.push(batch(&chain, &world)?);
    }
    // Three are signed, paid on Bitcoin and settled now: six rows each (two
    // signing links, two signatures, one revision, its own).
    let mut proofs = vec![];
    for n in 0..3 {
        let payment = signed(&chain, &world, made[n], &[0, 1])?;
        let proof = confirmed(&chain, &mut world, &payment)?;
        proof.complete(&chain, &world)?;
        assert_eq!(batch_rows(&chain, made[n]), (2, 2, 1, 1));
        proofs.push(proof);
    }
    // The fourth is signed and paid on Bitcoin, and not proven here yet;
    // the fifth was only made. Both are OUTSTANDING.
    let payment = signed(&chain, &world, made[3], &[0, 1])?;
    let fourth = confirmed(&chain, &mut world, &payment)?;
    assert_eq!(batch_rows(&chain, made[4]), (0, 0, 1, 1));
    let transactions = bridge_transactions(&chain);
    assert_eq!(transactions.len(), 5);
    audit_holds(&chain);

    // 548 DAYS AND MORE LATER the fourth is proven: a newly settled batch.
    let later = NOW as u64 + HISTORY_SECONDS + 10_000;
    at(&chain, later - 600);
    bitcoin_goes_on(&chain, &mut world, later - 600)?;
    at(&chain, later);
    fourth.complete(&chain, &world)?;
    // THE OUTSTANDING ONE, older than 548 days, IS THERE, with its revision,
    assert_eq!(
        batch_rows(&chain, made[4]),
        (0, 0, 1, 1),
        "an outstanding batch was cleaned up"
    );
    assert_eq!(batch_row(&chain, made[4]).unwrap().status, 0);
    // THE TWO SETTLED LONGEST AGO WENT, WHOLE; the third, as old, did not
    // (though the step's 32 rows were not used up: two batches is the bound).
    assert_eq!(batch_rows(&chain, made[0]), (0, 0, 0, 0));
    assert_eq!(batch_rows(&chain, made[1]), (0, 0, 0, 0));
    assert_eq!(batch_rows(&chain, made[2]), (2, 2, 1, 1));
    // The newly settled one is there, with its time.
    assert_eq!(batch_rows(&chain, made[3]), (2, 2, 1, 1));
    assert_eq!(batch_row(&chain, made[3]).unwrap().settled, later);
    assert_eq!(batch_ids(&chain), made[2..]);
    // Its one paid request removed the two finished longest ago; the third
    // stays; the fifth, in the outstanding batch, is open and stays.
    assert_eq!(request_ids(&chain), asked[2..]);
    assert_eq!(request(&chain, asked[3]).unwrap().finished, later);
    assert_eq!(request(&chain, asked[4]).unwrap().status, status::IN_BATCH);
    audit_holds(&chain);

    // THE BRIDGE'S TRANSACTIONS ARE ALL STILL KNOWN, those of the batches
    // that went too:
    assert_eq!(bridge_transactions(&chain), transactions);
    // a batch that went is not settled a second time,
    assert!(refused(proofs[0].complete(&chain, &world)).contains("Batch already completed"));
    // and its payment is not a deposit.
    assert!(refused(proofs[0].deposit(&chain, &world, 0))
        .contains("Bridge transaction is not a new deposit"));

    // THE OUTSTANDING BATCH IS STILL PAID: signed now, proven, settled.
    let payment = signed(&chain, &world, made[4], &[1, 2])?;
    let fifth = confirmed(&chain, &mut world, &payment)?;
    fifth.complete(&chain, &world)?;
    assert_eq!(request(&chain, asked[4]).unwrap().status, status::PAID);
    assert_eq!(config(&chain).escrow, 0);
    // (Newly settled, it removed the third batch and the third request.)
    assert_eq!(batch_ids(&chain), made[3..]);
    assert_eq!(request_ids(&chain), asked[3..]);
    audit_holds(&chain);
    Ok(())
}

/// The faults this catches: one newly settled batch removing more than 32
/// rows; a batch's own row removed before its other rows (they could never
/// be found again); a batch larger than one step never finished; a read of
/// the query service failing on a batch whose rows are partly gone.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn a_newly_settled_batch_removes_at_most_32_rows_a_batchs_own_row_last(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    set_up(&chain, &world)?;
    let alice = world.alice;
    let coin = paid(&chain, &mut world, alice, &[100_000; 9])?;
    for vout in 0..9 {
        coin.deposit(&chain, &world, vout)?;
    }
    // Two batches of four inputs each, signed by all three: 17 rows each
    // (twelve signing links, three signatures, one revision, its own).
    let mut asked = vec![];
    let mut made = vec![];
    for amount in [350_000, 350_000, 50_000] {
        asked.push(withdraw(&chain, &world, alice, amount)?);
        made.push(batch(&chain, &world)?);
    }
    for n in 0..2 {
        let payment = signed(&chain, &world, made[n], &[0, 1, 2])?;
        assert_eq!(payment.input.len(), 4);
        let proof = confirmed(&chain, &mut world, &payment)?;
        proof.complete(&chain, &world)?;
        assert_eq!(batch_rows(&chain, made[n]), (12, 3, 1, 1));
    }
    // A third, signed and paid on Bitcoin, to be proven later.
    let payment = signed(&chain, &world, made[2], &[0, 1])?;
    let third = confirmed(&chain, &mut world, &payment)?;
    assert_eq!(PRUNE_BATCH_ROWS, 32);
    audit_holds(&chain);

    // 548 DAYS AND MORE LATER it is proven: 32 rows go and no more. The
    // first batch whole (17), and of the second its signing links and its
    // signatures (15): its revision and ITS OWN ROW are left.
    let later = NOW as u64 + HISTORY_SECONDS + 10_000;
    at(&chain, later - 600);
    bitcoin_goes_on(&chain, &mut world, later - 600)?;
    at(&chain, later);
    third.complete(&chain, &world)?;
    assert_eq!(batch_rows(&chain, made[0]), (0, 0, 0, 0));
    assert_eq!(batch_rows(&chain, made[1]), (0, 0, 1, 1));
    assert_eq!(batch_rows(&chain, made[2]), (2, 2, 1, 1));
    assert_eq!(request_ids(&chain), asked[2..], "its two requests went");
    audit_holds(&chain);
    // The reads answer of a batch whose rows are partly gone.
    let (rows, _) = page(&chain, "/explorer/batches?status=1");
    assert_eq!(
        rows.iter()
            .map(|r| r["batch"]["id"].clone())
            .collect::<Vec<_>>(),
        [json!(made[2]), json!(made[1])]
    );
    assert!(!rows[1]["transaction"].is_null());

    // `clean`, a row at a time: the nine receipts first (deposits come
    // before batches), then the second batch's revision, and its own row last.
    let nobody = world.treasury;
    assert_eq!(clean(&chain, nobody, 9), 9);
    assert!(deposits(&chain).is_empty());
    assert_eq!(batch_rows(&chain, made[1]), (0, 0, 1, 1));
    assert_eq!(clean(&chain, nobody, 1), 1);
    assert_eq!(batch_rows(&chain, made[1]), (0, 0, 0, 1));
    // (Its own row alone: listed with no transaction, and not opened.)
    let (rows, _) = page(&chain, "/explorer/batches?status=1");
    assert_eq!(rows[1]["batch"]["id"], json!(made[1]));
    assert!(rows[1]["transaction"].is_null(), "{}", rows[1]);
    assert_eq!(
        get(&chain, &format!("/explorer/batch?id={}", made[1])),
        (400, json!({"error": "Unknown batch"}))
    );
    assert_eq!(get(&chain, "/explorer/withdrawals").0, 200);
    assert_eq!(get(&chain, "/snapshot").0, 200);
    assert_eq!(clean(&chain, nobody, 1), 1);
    assert_eq!(batch_rows(&chain, made[1]), (0, 0, 0, 0));
    assert_eq!(batch_ids(&chain), [made[2]]);
    assert_eq!(clean(&chain, nobody, 64), 0, "nothing else is expired");
    assert_eq!(bridge_transactions(&chain).len(), 3);
    audit_holds(&chain);
    Ok(())
}

/// The faults this catches: `clean` removing more than 64 rows in a call
/// (its cost is whoever calls it; its bound is the service's); answering
/// another number than it removed; removing a row that is not expired, or
/// one of a kind that is never history; refusing a caller who is nobody in
/// particular, or a call when nothing is expired; needing a live relay;
/// saying something (an event) for a row it removes.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn clean_removes_up_to_64_expired_rows_of_any_kind_for_anyone_and_says_how_many(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    let token = set_up(&chain, &world)?;
    let alice = world.alice;
    let nobody = account!("nobody");
    chain.new_account(nobody)?;
    // HISTORY: 70 receipts, three cancelled requests, one paid request and
    // its settled batch (six rows).
    let coin = paid(&chain, &mut world, alice, &[100_000; 72])?;
    for vout in 0..70 {
        coin.deposit(&chain, &world, vout)?;
    }
    for n in 0..3 {
        cancelled(&chain, &world, alice, 20_000 + n)?;
    }
    let paid_request = withdraw(&chain, &world, alice, 50_000)?;
    let settled = batch(&chain, &world)?;
    let payment = signed(&chain, &world, settled, &[0, 1])?;
    let proof = confirmed(&chain, &mut world, &payment)?;
    proof.complete(&chain, &world)?;
    assert_eq!(batch_rows(&chain, settled), (2, 2, 1, 1));
    // NOT HISTORY: a request in an outstanding batch (one signer asked: a
    // signing link), and a queued request.
    let in_batch = withdraw(&chain, &world, alice, 60_000)?;
    let outstanding = batch(&chain, &world)?;
    Wrapper::push_from(&chain, world.publisher)
        .requestSigs(outstanding, 0, 0, 16)
        .get()?;
    let queued = withdraw(&chain, &world, alice, 70_000)?;
    assert_eq!(batch_rows(&chain, outstanding), (1, 0, 1, 1));
    assert_eq!(requests(&chain).len(), 6);
    let guard = outputs(&chain);
    assert_eq!(guard.len(), 71, "70 deposits and the batch's change");
    let transactions = bridge_transactions(&chain);
    let locked = config(&chain).escrow;
    let was_held = held(&chain, token, alice);

    // NOTHING IS EXPIRED: nothing is removed, and nothing is refused.
    assert_eq!(clean(&chain, nobody, 64), 0);
    assert_eq!(deposits(&chain).len(), 70);
    // An hour short of 548 days for the oldest row: still nothing.
    let first = deposits(&chain)
        .iter()
        .map(|d| d.credited_at)
        .min()
        .unwrap();
    at(&chain, first + HISTORY_SECONDS - 3_600);
    assert_eq!(clean(&chain, nobody, 64), 0);
    assert_eq!((deposits(&chain).len(), requests(&chain).len()), (70, 6));

    // 548 DAYS AFTER THE LAST OF THEM, every history row is expired: 70
    // receipts, 4 finished requests, 6 rows of the settled batch. (Bitcoin
    // has not gone on and the relay is stale: `clean` asks neither.)
    at(&chain, NOW as u64 + HISTORY_SECONDS + 10_000);
    // (What the bridge has said so far is taken: see the end of the clean-up.)
    chain.finish_block();
    chain.start_block();
    chain.take_events();
    assert_eq!(clean(&chain, nobody, 0), 0, "none asked for");
    assert_eq!(deposits(&chain).len(), 70);
    assert_eq!(clean(&chain, nobody, 1), 1, "one asked for");
    assert_eq!(
        deposit_ids(&chain)[0],
        coin.outpoint(1),
        "the receipt credited longest ago went first"
    );
    audit_holds(&chain);
    // MORE THAN 64 ASKED FOR IS 64.
    assert_eq!(clean(&chain, nobody, 1_000), MAX_CLEAN);
    assert_eq!(MAX_CLEAN, 64);
    assert_eq!(
        deposits(&chain).len(),
        5,
        "64 more receipts went, and no more"
    );
    assert_eq!(requests(&chain).len(), 6);
    assert_eq!(batch_rows(&chain, settled), (2, 2, 1, 1));
    audit_holds(&chain);
    // THE REST, OF EVERY KIND: 5 receipts, 4 finished requests, 6 rows of
    // the settled batch.
    assert_eq!(clean(&chain, nobody, 64), 15);
    assert!(deposits(&chain).is_empty());
    assert_eq!(batch_rows(&chain, settled), (0, 0, 0, 0));
    assert!(request(&chain, paid_request).is_none());
    assert_eq!(clean(&chain, nobody, 64), 0, "and then nothing");
    audit_holds(&chain);
    // REMOVING A ROW SAYS NOTHING: the bridge emitted no event of any kind
    // in the blocks of those calls, which removed 80 rows.
    chain.finish_block();
    chain.start_block();
    let said = chain
        .take_events()
        .iter()
        .filter(|e| e.service == APP)
        .count();
    assert_eq!(said, 0, "the clean-up emitted {said} event(s)");

    // WHAT IS NOT HISTORY IS AS IT WAS: the open requests, the outstanding
    // batch with its rows, every output, every bridge transaction, what is
    // locked and what is held.
    assert_eq!(request_ids(&chain), [in_batch, queued]);
    assert_eq!(batch_ids(&chain), [outstanding]);
    assert_eq!(batch_rows(&chain, outstanding), (1, 0, 1, 1));
    assert_eq!(outputs(&chain), guard);
    assert_eq!(bridge_transactions(&chain), transactions);
    assert_eq!(config(&chain).escrow, locked);
    assert_eq!(held(&chain, token, alice), was_held);

    // AND THE BRIDGE GOES ON: a deposit is credited (the action's own audit
    // runs), with a receipt.
    let later = NOW as u64 + HISTORY_SECONDS + 20_000;
    at(&chain, later);
    bitcoin_goes_on(&chain, &mut world, later)?;
    coin.deposit(&chain, &world, 70)?;
    assert_eq!(deposit_ids(&chain), [coin.outpoint(70)]);
    audit_holds(&chain);
    Ok(())
}

// ---- the three reads, from the tables --------------------------------------

/// The faults this catches: `/explorer/deposit` answering anything but the
/// receipt's row; `/explorer/deposits` in another order than newest first by
/// the Bitcoin block's height, a page that repeats or skips a row at its
/// cursor, another account's receipt among an owner's; a receipt that was
/// cleaned up still answered.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn the_deposit_reads_answer_from_the_rows(chain: Chain) -> Result<(), Error> {
    let mut world = world(&chain)?;
    set_up(&chain, &world)?;
    let (alice, bob) = (world.alice, account!("bob"));
    chain.new_account(bob)?;
    // Three Bitcoin blocks, each higher than the one before: two outputs
    // for alice, one for bob, one for alice.
    let low = paid(&chain, &mut world, alice, &[100_000, 110_000])?;
    let middle = paid(&chain, &mut world, bob, &[300_000])?;
    let high = paid(&chain, &mut world, alice, &[500_000])?;
    // (Proven in another order than Bitcoin's: the list is by height.)
    high.deposit(&chain, &world, 0)?;
    low.deposit(&chain, &world, 1)?;
    middle.deposit(&chain, &world, 0)?;
    low.deposit(&chain, &world, 0)?;
    let row = |id: String| {
        json!(chain
            .open::<_, DepositTable>()
            .get_index_pk()
            .get(&id)
            .expect("the receipt"))
    };
    let (h, m, l1, l0) = (
        row(high.outpoint(0)),
        row(middle.outpoint(0)),
        row(low.outpoint(1)),
        row(low.outpoint(0)),
    );
    assert!(h["height"].as_u64() > m["height"].as_u64());
    assert!(m["height"].as_u64() > l1["height"].as_u64());

    // ONE ROW, by its outpoint; none for an output never credited.
    assert_eq!(
        get(
            &chain,
            &format!("/explorer/deposit?outpoint={}-00000001", low.txid)
        ),
        (200, l1.clone())
    );
    assert_eq!(l1["owner"], "alice");
    assert_eq!(l1["value"], 110_000);
    assert_eq!(
        get(
            &chain,
            &format!("/explorer/deposit?outpoint={}-00000007", low.txid)
        ),
        (200, Value::Null)
    );
    assert_eq!(get(&chain, "/explorer/deposit?outpoint=nothing").0, 400);

    // A PAGE, newest first by the Bitcoin block's height, AND THE NEXT.
    let (rows, next) = page(&chain, "/explorer/deposits");
    assert_eq!(rows, [h.clone(), m.clone(), l1.clone(), l0.clone()]);
    assert_eq!(next, None);
    let (rows, next) = page(&chain, "/explorer/deposits?limit=3");
    assert_eq!(rows, [h.clone(), m.clone(), l1.clone()]);
    let cursor = next.expect("there is one more");
    assert_eq!(
        cursor,
        format!("{}-{}-00000001", l1["height"], low.txid),
        "the last row's height and outpoint"
    );
    let (rows, next) = page(
        &chain,
        &format!("/explorer/deposits?limit=3&cursor={cursor}"),
    );
    assert_eq!(rows, [l0.clone()]);
    assert_eq!(next, None);

    // AN OWNER'S ROWS ONLY, paged the same way.
    let (rows, next) = page(&chain, "/explorer/deposits?owner=alice");
    assert_eq!(rows, [h.clone(), l1.clone(), l0.clone()]);
    assert_eq!(next, None);
    assert_eq!(
        page(&chain, "/explorer/deposits?owner=bob"),
        (vec![m.clone()], None)
    );
    assert_eq!(
        page(&chain, "/explorer/deposits?owner=publisher"),
        (vec![], None)
    );
    let (rows, next) = page(&chain, "/explorer/deposits?owner=alice&limit=2");
    assert_eq!(rows, [h.clone(), l1.clone()]);
    let (rows, next) = page(
        &chain,
        &format!(
            "/explorer/deposits?owner=alice&limit=2&cursor={}",
            next.expect("one more of alice's")
        ),
    );
    assert_eq!((rows, next), (vec![l0.clone()], None));

    // A ROW THAT WAS CLEANED UP IS NOT THERE: 548 days on, bob has a new
    // deposit and the four old receipts are removed.
    let later = NOW as u64 + HISTORY_SECONDS + 10_000;
    at(&chain, later);
    bitcoin_goes_on(&chain, &mut world, later)?;
    let new = paid(&chain, &mut world, bob, &[700_000])?;
    new.deposit(&chain, &world, 0)?;
    assert_eq!(
        clean(&chain, bob, 64),
        2,
        "the new deposit removed two itself"
    );
    let n = row(new.outpoint(0));
    assert_eq!(page(&chain, "/explorer/deposits"), (vec![n.clone()], None));
    assert_eq!(
        page(&chain, "/explorer/deposits?owner=alice"),
        (vec![], None)
    );
    assert_eq!(
        page(&chain, "/explorer/deposits?owner=bob"),
        (vec![n.clone()], None)
    );
    assert_eq!(
        get(
            &chain,
            &format!("/explorer/deposit?outpoint={}-00000001", low.txid)
        ),
        (200, Value::Null)
    );
    // (The output itself is still answered: its row is the guard's.)
    let (status, output) = get(&chain, &format!("/outpoint?txid={}&vout=1", low.txid));
    assert_eq!((status, output["value"].clone()), (200, json!(110_000)));
    Ok(())
}

/// The faults this catches: `/explorer/retired` listing an open request, or
/// leaving out a finished one (a paid one: it is ONE LIST, every finished
/// request, with an owner or without), or in another order than last
/// finished first; asked of ONE ACCOUNT, listing another account's; a page
/// that repeats or skips a row at its cursor; the two forms differing in
/// their cursor; the state a request finished from not answered as `status`,
/// as this read always answered it; a finished request that was cleaned up
/// still answered.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn the_retired_read_answers_the_finished_requests_everybodys_or_one_accounts_from_their_rows(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    set_up(&chain, &world)?;
    let (alice, bob) = (world.alice, account!("bob"));
    chain.new_account(bob)?;
    let coin = paid(&chain, &mut world, alice, &[1_000_000, 1_000_000])?;
    coin.deposit(&chain, &world, 0)?;
    coin.deposit(&chain, &world, 1)?;
    // alice: two cancelled; one that is PAID; one cancelled while it waited
    // for the reserve (the paid one's batch took both outputs).
    let a1 = cancelled(&chain, &world, alice, 100_000)?;
    let a2 = cancelled(&chain, &world, alice, 110_000)?;
    let paid_request = withdraw(&chain, &world, alice, 1_900_000)?;
    let waiting = withdraw(&chain, &world, alice, 60_000)?;
    let made = batch(&chain, &world)?;
    assert_eq!(
        Wrapper::push_from(&chain, world.publisher)
            .makeBatch()
            .get()?,
        0
    );
    Wrapper::push_from(&chain, alice).cancel(waiting).get()?;
    let payment = signed(&chain, &world, made, &[0, 1])?;
    let proof = confirmed(&chain, &mut world, &payment)?;
    proof.complete(&chain, &world)?;
    // bob: one cancelled, one OPEN (queued), one cancelled.
    let bobs = paid(&chain, &mut world, bob, &[1_000_000])?;
    bobs.deposit(&chain, &world, 0)?;
    let b1 = cancelled(&chain, &world, bob, 120_000)?;
    let open = withdraw(&chain, &world, bob, 20_000)?;
    let b2 = cancelled(&chain, &world, bob, 15_000)?;
    assert_eq!(request(&chain, paid_request).unwrap().status, status::PAID);
    assert_eq!(request(&chain, open).unwrap().status, status::QUEUED);
    let row = |id: u64| retired(&request(&chain, id).expect("the request"));

    // A PAGE: EVERY FINISHED REQUEST, THE PAID ONE TOO, THE ONE THAT
    // FINISHED LAST FIRST (the paid one was asked before the one that waited
    // and finished after it), and bob's open one not among them.
    let (rows, next) = page(&chain, "/explorer/retired");
    assert_eq!(
        rows,
        [
            row(b2),
            row(b1),
            row(paid_request),
            row(waiting),
            row(a2),
            row(a1)
        ]
    );
    assert_eq!(next, None);
    // (What a row says: the request, the state it was cancelled from as
    // `status`, why and when.)
    assert_eq!(
        (
            &rows[3]["id"],
            &rows[3]["owner"],
            &rows[3]["amount"],
            &rows[3]["status"],
            &rows[3]["cancelled_from"],
            &rows[3]["reason"]
        ),
        (
            &json!(waiting),
            &json!("alice"),
            &json!(60_000),
            &json!(status::WAITING_FOR_RESERVE),
            &json!(status::WAITING_FOR_RESERVE),
            &json!("cancelled")
        )
    );
    assert_eq!(rows[5]["status"], json!(status::QUEUED));
    assert_eq!(rows[5]["retired"], rows[5]["finished"]);
    assert!(rows[5]["retired"].as_u64() > Some(NOW as u64));

    // ONE ROW, AND THE CURSOR TO THE NEXT PAGE: when the page's last request
    // finished, and its number.
    let (rows, next) = page(&chain, "/explorer/retired?limit=1");
    assert_eq!(
        (rows, next.clone()),
        (vec![row(b2)], Some(finished_cursor(&chain, b2)))
    );
    let (rows, next) = page(
        &chain,
        &format!("/explorer/retired?limit=3&cursor={}", next.unwrap()),
    );
    assert_eq!(rows, [row(b1), row(paid_request), row(waiting)]);
    assert_eq!(next, Some(finished_cursor(&chain, waiting)));
    let (rows, next) = page(
        &chain,
        &format!("/explorer/retired?limit=3&cursor={}", next.unwrap()),
    );
    assert_eq!((rows, next), (vec![row(a2), row(a1)], None));
    // (Exactly a page, and none after it: no cursor.)
    assert_eq!(page(&chain, "/explorer/retired?limit=6").1, None);

    // ONE ACCOUNT'S: ITS FINISHED REQUESTS, in the same order, and nobody
    // else's.
    assert_eq!(
        page(&chain, "/explorer/retired?owner=alice"),
        (
            vec![row(paid_request), row(waiting), row(a2), row(a1)],
            None
        )
    );
    // (What a paid one's row says: why, the state it was paid from, when,
    // and the Bitcoin transaction that paid it.)
    let said = row(paid_request);
    assert_eq!(
        (&said["reason"], &said["status"], &said["retired"]),
        (
            &json!("paid"),
            &json!(status::IN_BATCH),
            &json!(request(&chain, paid_request).unwrap().finished)
        )
    );
    assert_eq!(said["txid"], json!(payment.compute_txid().to_string()));
    // (Bob's open request is not among his.)
    assert_eq!(
        page(&chain, "/explorer/retired?owner=bob"),
        (vec![row(b2), row(b1)], None)
    );
    assert_eq!(
        page(&chain, "/explorer/retired?owner=treasury"),
        (vec![], None)
    );
    // Its pages: the same cursor.
    let (rows, next) = page(&chain, "/explorer/retired?owner=alice&limit=2");
    assert_eq!(
        (rows, next.clone()),
        (
            vec![row(paid_request), row(waiting)],
            Some(finished_cursor(&chain, waiting))
        )
    );
    assert_eq!(
        page(
            &chain,
            &format!(
                "/explorer/retired?owner=alice&limit=2&cursor={}",
                next.unwrap()
            )
        ),
        (vec![row(a2), row(a1)], None)
    );
    // (Exactly a page of an owner's, and none after it: no cursor; one
    // short of it: the cursor.)
    assert_eq!(
        page(&chain, "/explorer/retired?owner=bob&limit=2"),
        (vec![row(b2), row(b1)], None)
    );
    assert_eq!(
        page(&chain, "/explorer/retired?owner=bob&limit=1"),
        (vec![row(b2)], Some(finished_cursor(&chain, b2)))
    );
    // (The cursor is a time and a number, with an owner or without: a
    // number alone is none; nor is a time of 0, which is an open request's.)
    for cursor in ["x", "7", "7-x", "0-7"] {
        for form in ["/explorer/retired?owner=alice&", "/explorer/retired?"] {
            assert_eq!(
                get(&chain, &format!("{form}cursor={cursor}")),
                (400, json!({"error": "Invalid cursor"})),
                "{form}cursor={cursor}"
            );
        }
    }

    // A ROW THAT WAS CLEANED UP IS NOT THERE: 548 days on bob cancels one
    // more, and the old ones are removed.
    let later = NOW as u64 + HISTORY_SECONDS + 10_000;
    at(&chain, later);
    bitcoin_goes_on(&chain, &mut world, later)?;
    let new = cancelled(&chain, &world, bob, 16_000)?;
    while clean(&chain, bob, 64) != 0 {}
    assert_eq!(request_ids(&chain), [open, new]);
    assert_eq!(request(&chain, open).unwrap().status, status::QUEUED);
    assert_eq!(page(&chain, "/explorer/retired"), (vec![row(new)], None));
    assert_eq!(
        page(&chain, "/explorer/retired?owner=bob"),
        (vec![row(new)], None)
    );
    assert_eq!(
        page(&chain, "/explorer/retired?owner=alice"),
        (vec![], None)
    );
    Ok(())
}

/// The faults this catches: `/explorer/retired?owner=` looking at an
/// account's open requests to find its finished ones (a page that is empty,
/// or short, while the account has finished requests it did not reach: an
/// account may have any number open); an open request answered.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn an_owners_retired_page_is_its_finished_requests_however_many_are_open_after_them(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    set_up(&chain, &world)?;
    let alice = world.alice;
    let coin = paid(&chain, &mut world, alice, &[3_000_000])?;
    coin.deposit(&chain, &world, 0)?;
    // Two cancelled requests, and then 101 open ones.
    let first = cancelled(&chain, &world, alice, 10_000)?;
    let second = cancelled(&chain, &world, alice, 10_001)?;
    for n in 0..101 {
        withdraw(&chain, &world, alice, 10_100 + n)?;
    }
    assert_eq!(requests(&chain).len(), 103);
    let row = |id: u64| retired(&request(&chain, id).expect("the request"));
    // ONE PAGE: the two finished ones, and no more to come.
    assert_eq!(
        page(&chain, "/explorer/retired?owner=alice"),
        (vec![row(second), row(first)], None)
    );
    // A page of one, and the other by its cursor: no page is empty, and
    // none is an open request.
    let (rows, next) = page(&chain, "/explorer/retired?owner=alice&limit=1");
    assert_eq!(
        (rows, next.clone()),
        (vec![row(second)], Some(finished_cursor(&chain, second)))
    );
    assert_eq!(
        page(
            &chain,
            &format!(
                "/explorer/retired?owner=alice&limit=1&cursor={}",
                next.unwrap()
            )
        ),
        (vec![row(first)], None)
    );
    // (Asked of everybody's: the same two, the 101 open ones not looked at.)
    assert_eq!(
        page(&chain, "/explorer/retired"),
        (vec![row(second), row(first)], None)
    );
    assert_eq!(
        every_page(&chain, "/explorer/retired?", 1),
        (vec![row(second), row(first)], 2)
    );
    Ok(())
}

/// Every page of a list, `limit` rows at a time, each by the cursor of the
/// one before: the rows of all of them in order, and how many pages.
fn every_page(chain: &Chain, path: &str, limit: usize) -> (Vec<Value>, usize) {
    let (mut all, mut pages, mut cursor) = (vec![], 0, None::<String>);
    loop {
        let (rows, next) = page(
            chain,
            &format!(
                "{path}limit={limit}{}",
                cursor.map_or(String::new(), |c| format!("&cursor={c}"))
            ),
        );
        assert!(rows.len() <= limit, "{path}: a page of {}", rows.len());
        // (A page that is not the last is full: no walk ends one early.)
        assert!(
            next.is_none() || rows.len() == limit,
            "{path}: a short page with more to come"
        );
        all.extend(rows);
        pages += 1;
        assert!(pages <= 100, "{path}: the cursor does not go on");
        match next {
            Some(next) => cursor = Some(next),
            None => return (all, pages),
        }
    }
}

/// The faults this catches: AN OPEN REQUEST ANSWERED AS FINISHED, in any of
/// its states (queued, in a batch, set aside for its fee allowance, waiting
/// for the reserve), by either form of the read; a request that finishes
/// not answered from then on.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn no_open_request_is_in_the_retired_answers_whatever_its_state(chain: Chain) -> Result<(), Error> {
    let mut world = world(&chain)?;
    set_up(&chain, &world)?;
    let alice = world.alice;
    // (As in the test of `mine` in every open state: one large output and
    // five small ones.)
    let coin = paid(
        &chain,
        &mut world,
        alice,
        &[2_000_000, 30_000, 30_000, 30_000, 30_000, 30_000],
    )?;
    for vout in 0..6 {
        coin.deposit(&chain, &world, vout)?;
    }
    let taken_back = cancelled(&chain, &world, alice, 20_000)?;
    let in_batch = withdraw(&chain, &world, alice, 900_000)?;
    let fee_too_low = Wrapper::push_from(&chain, alice)
        .withdraw(outside(&world), 100_000, 700)
        .get()?;
    let waiting = withdraw(&chain, &world, alice, 200_000)?;
    let made = batch(&chain, &world)?;
    for _ in 0..2 {
        assert_eq!(
            Wrapper::push_from(&chain, world.publisher)
                .makeBatch()
                .get()?,
            0
        );
    }
    let queued = withdraw(&chain, &world, alice, 20_000)?;
    assert_eq!(
        [in_batch, fee_too_low, waiting, queued, taken_back]
            .map(|id| request(&chain, id).unwrap().status),
        [
            status::IN_BATCH,
            status::FEE_TOO_LOW,
            status::WAITING_FOR_RESERVE,
            status::QUEUED,
            status::CANCELLED
        ]
    );
    let row = |id: u64| retired(&request(&chain, id).expect("the request"));
    let finished = |path: &str| {
        // (Read a row at a time, so that every row is at a page's end once.)
        every_page(&chain, path, 1).0
    };

    // FOUR OPEN, ONE IN EACH STATE, AND ONE CANCELLED: the cancelled one
    // is the whole answer, of the account's and of everybody's.
    assert_eq!(
        finished("/explorer/retired?owner=alice&"),
        [row(taken_back)]
    );
    assert_eq!(finished("/explorer/retired?"), [row(taken_back)]);

    // AS EACH FINISHES IT IS ANSWERED, and the ones still open are not:
    // the one in a batch is paid,
    let payment = signed(&chain, &world, made, &[0, 1])?;
    let proof = confirmed(&chain, &mut world, &payment)?;
    proof.complete(&chain, &world)?;
    assert_eq!(
        finished("/explorer/retired?owner=alice&"),
        [row(in_batch), row(taken_back)]
    );
    assert_eq!(
        finished("/explorer/retired?"),
        [row(in_batch), row(taken_back)]
    );
    // the queued one and the one set aside are cancelled,
    Wrapper::push_from(&chain, alice).cancel(queued).get()?;
    Wrapper::push_from(&chain, alice)
        .cancel(fee_too_low)
        .get()?;
    assert_eq!(
        finished("/explorer/retired?owner=alice&"),
        [
            row(fee_too_low),
            row(queued),
            row(in_batch),
            row(taken_back)
        ]
    );
    // (of everybody's: the same, last finished first: the one set aside
    // was asked before the queued one and cancelled after it)
    assert_eq!(
        finished("/explorer/retired?"),
        [
            row(fee_too_low),
            row(queued),
            row(in_batch),
            row(taken_back)
        ]
    );
    // and the one that waited, open all along, is in neither answer, though
    // it is older than two that are.
    assert_eq!(
        request(&chain, waiting).unwrap().status,
        status::WAITING_FOR_RESERVE
    );
    audit_holds(&chain);
    Ok(())
}

/// One transaction of several actions, each its sender's own.
fn push_together(chain: &Chain, actions: Vec<psibase::Action>) -> Result<(), Error> {
    let mut trx = psibase::Transaction {
        tapos: Default::default(),
        actions,
        claims: vec![],
    };
    chain.fill_tapos(&mut trx, 2);
    let trace = chain.push(&psibase::SignedTransaction {
        transaction: psio::pssz::Nested::new(&trx).unwrap(),
        proofs: Default::default(),
        subjectiveData: None,
    });
    match trace.error_text() {
        Some(error) => Err(psibase::anyhow!("{error}")),
        None => Ok(()),
    }
}

/// The faults this catches: A PAGE BOUNDARY AMONG REQUESTS THAT FINISHED IN
/// THE SAME SECOND skipping the rest of that second (a cursor that is the
/// time alone), or answering the cursor's own request again (a cursor that
/// is taken inclusively), in either form; a page that ends early; another
/// account's request, finished in the same second, among an owner's, or
/// left out of everybody's.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn the_retired_cursors_go_on_exactly_among_requests_finished_in_the_same_second(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    // (Batches of three requests: one `complete` pays three.)
    world.policy.batch_size = 3;
    set_up(&chain, &world)?;
    let (alice, bob) = (world.alice, account!("bob"));
    chain.new_account(bob)?;
    let coin = paid(&chain, &mut world, alice, &[1_000_000])?;
    coin.deposit(&chain, &world, 0)?;
    let bobs = paid(&chain, &mut world, bob, &[1_000_000])?;
    bobs.deposit(&chain, &world, 0)?;

    // THREE OF ALICE'S, PAID BY ONE `complete`: finished in the same second.
    let p: Vec<u64> = (0..3)
        .map(|n| withdraw(&chain, &world, alice, 50_000 + n))
        .collect::<Result<_, _>>()?;
    let made = batch(&chain, &world)?;
    assert_eq!(batch_row(&chain, made).unwrap().requests, p);
    // THREE CANCELLED IN ONE TRANSACTION, two of alice's with one of bob's
    // between them: finished in the same second, before the paid ones.
    let c1 = withdraw(&chain, &world, alice, 20_000)?;
    let b1 = withdraw(&chain, &world, bob, 21_000)?;
    let c2 = withdraw(&chain, &world, alice, 22_000)?;
    push_together(
        &chain,
        vec![
            Wrapper::pack_from(alice).cancel(c1),
            Wrapper::pack_from(bob).cancel(b1),
            Wrapper::pack_from(alice).cancel(c2),
        ],
    )?;
    let payment = signed(&chain, &world, made, &[0, 1])?;
    let proof = confirmed(&chain, &mut world, &payment)?;
    proof.complete(&chain, &world)?;
    // (One more of alice's, open: in no answer below.)
    withdraw(&chain, &world, alice, 23_000)?;
    let when = |id: u64| request(&chain, id).unwrap().finished;
    assert_eq!((when(c1), when(b1)), (when(c2), when(c2)));
    assert_eq!((when(p[0]), when(p[1])), (when(p[2]), when(p[2])));
    assert!(when(c1) != 0 && when(p[0]) > when(c1));
    let row = |id: u64| retired(&request(&chain, id).expect("the request"));

    // ALICE'S, last finished first, and of one second the newest number
    // first: every row once, whatever the page's size, and no page short.
    let alices = [row(p[2]), row(p[1]), row(p[0]), row(c2), row(c1)];
    assert_eq!(
        page(&chain, "/explorer/retired?owner=alice"),
        (alices.to_vec(), None)
    );
    for (limit, pages) in [(1, 5), (2, 3), (3, 2), (4, 2), (5, 1)] {
        assert_eq!(
            every_page(&chain, "/explorer/retired?owner=alice&", limit),
            (alices.to_vec(), pages),
            "pages of {limit}"
        );
    }
    // (The cursors between requests of one second: the time, and the
    // number of the last one answered.)
    let (rows, next) = page(&chain, "/explorer/retired?owner=alice&limit=2");
    assert_eq!(
        (rows, next),
        (
            vec![row(p[2]), row(p[1])],
            Some(format!("{}-{}", when(p[1]), p[1]))
        )
    );
    assert_eq!(
        page(
            &chain,
            &format!(
                "/explorer/retired?owner=alice&limit=2&cursor={}-{}",
                when(c2),
                c2
            )
        ),
        (vec![row(c1)], None)
    );
    // BOB'S: his one, of the same second as alice's two.
    assert_eq!(
        page(&chain, "/explorer/retired?owner=bob"),
        (vec![row(b1)], None)
    );

    // EVERYBODY'S: the three paid in one second, then the three cancelled
    // in one second with bob's between alice's two, every row once whatever
    // the page's size.
    let everybodys = [row(p[2]), row(p[1]), row(p[0]), row(c2), row(b1), row(c1)];
    for (limit, pages) in [(1, 6), (2, 3), (3, 2), (4, 2), (5, 2), (6, 1)] {
        assert_eq!(
            every_page(&chain, "/explorer/retired?", limit),
            (everybodys.to_vec(), pages),
            "pages of {limit}"
        );
    }
    // (The cursor between bob's and alice's of one second.)
    assert_eq!(
        page(
            &chain,
            &format!("/explorer/retired?limit=2&cursor={}-{}", when(b1), b1)
        ),
        (vec![row(c1)], None)
    );
    audit_holds(&chain);
    Ok(())
}

// ---- `mine`: an account's open requests, however many it finished -----------

/// What `mine` answers `who` of its withdrawals, asked and read as the
/// client plugin asks and reads it: each one's number and status, in the
/// order answered.
fn mine_withdrawals(chain: &Chain, who: AccountNumber) -> Vec<(u64, u8)> {
    let read = ask(
        chain,
        Some(who),
        &format!(
            r#"query {{ mine(owner: "{}") {} }}"#,
            who,
            plugin::MINE_FIELDS
        ),
    );
    read_as_the_plugin(&read)
        .mine
        .unwrap_or_else(|| panic!("{read}"))
        .withdrawals
        .iter()
        .map(|w| (w.id, w.status))
        .collect()
}

/// The faults this catches: `mine` looking at a number of the account's
/// newest requests and leaving the finished ones out of those (an account
/// that asked for a withdrawal, and then asked and took back many more, is
/// not shown the one the bridge still owes it: its page has nothing "in
/// progress", and no Cancel for it).
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn mine_lists_an_open_request_with_more_than_200_finished_ones_after_it(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    set_up(&chain, &world)?;
    let alice = world.alice;
    let coin = paid(&chain, &mut world, alice, &[1_000_000])?;
    coin.deposit(&chain, &world, 0)?;
    // One request that stays open, and then 201 asked and taken back: each
    // is finished, and each is a row.
    let open = withdraw(&chain, &world, alice, 30_000)?;
    for n in 0..201 {
        cancelled(&chain, &world, alice, 20_000 + n)?;
    }
    assert_eq!(requests(&chain).len(), 202);
    assert_eq!(request(&chain, open).unwrap().status, status::QUEUED);
    assert_eq!(
        mine_withdrawals(&chain, alice),
        [(open, status::QUEUED)],
        "the open request, older than 201 finished ones, is the account's one withdrawal in progress"
    );
    Ok(())
}

/// An account's requests as the index by owner and open state has them:
/// its open ones, and then its finished ones, each group read from its end
/// (the newest open request first; the one that finished last first). Each
/// one's number and status.
fn by_owner_open(chain: &Chain, who: AccountNumber) -> (Vec<(u64, u8)>, Vec<(u64, u8)>) {
    let table = chain.open::<_, RequestTable>();
    let index = table.get_index_by_owner_open();
    (
        index
            .range((who, 0, 0)..(who, 1, 0))
            .rev()
            .map(|r| (r.id, r.status))
            .collect(),
        index
            .range((who, 1, 0)..=(who, u64::MAX, u64::MAX))
            .rev()
            .map(|r| (r.id, r.status))
            .collect(),
    )
}

/// The faults this catches: a request in one of the open states (queued, in
/// a batch, set aside for its fee allowance, waiting for the reserve) taken
/// for finished, and so not shown to its owner; a finished one (paid,
/// cancelled) shown as in progress; an action that changes a request's
/// status leaving its entry where it was; the index in another order than
/// open first, each group newest first; another account's request among an
/// account's.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn mine_lists_a_request_in_every_open_state_newest_first_and_none_that_is_finished(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    set_up(&chain, &world)?;
    let (alice, bob) = (world.alice, account!("bob"));
    chain.new_account(bob)?;
    // One large output and five small ones, in that order: the large one
    // alone pays any of the requests below, the small ones together 150,000.
    let coin = paid(
        &chain,
        &mut world,
        alice,
        &[2_000_000, 30_000, 30_000, 30_000, 30_000, 30_000],
    )?;
    for vout in 0..6 {
        coin.deposit(&chain, &world, vout)?;
    }

    let taken_back = cancelled(&chain, &world, alice, 20_000)?;
    let in_batch = withdraw(&chain, &world, alice, 900_000)?;
    // (A fee allowance that one input's transaction is within, and four
    // inputs' is not.)
    let fee_too_low = Wrapper::push_from(&chain, alice)
        .withdraw(outside(&world), 100_000, 700)
        .get()?;
    let waiting = withdraw(&chain, &world, alice, 200_000)?;
    // The oldest is put into a batch, which takes the large output;
    let made = batch(&chain, &world)?;
    // the next can be paid by four of the small outputs, for more than its
    // fee allowance: set aside; the third cannot be paid by what is left.
    for _ in 0..2 {
        assert_eq!(
            Wrapper::push_from(&chain, world.publisher)
                .makeBatch()
                .get()?,
            0
        );
    }
    let queued = withdraw(&chain, &world, alice, 20_000)?;
    // (Another account, with a request of its own.)
    let bobs = paid(&chain, &mut world, bob, &[1_000_000])?;
    bobs.deposit(&chain, &world, 0)?;
    let of_bob = withdraw(&chain, &world, bob, 15_000)?;
    assert_eq!(
        [in_batch, fee_too_low, waiting, queued, taken_back]
            .map(|id| request(&chain, id).unwrap().status),
        [
            status::IN_BATCH,
            status::FEE_TOO_LOW,
            status::WAITING_FOR_RESERVE,
            status::QUEUED,
            status::CANCELLED
        ]
    );

    // EVERY OPEN STATE IS LISTED, the newest request first, and the
    // cancelled one is not.
    assert_eq!(
        mine_withdrawals(&chain, alice),
        [
            (queued, status::QUEUED),
            (waiting, status::WAITING_FOR_RESERVE),
            (fee_too_low, status::FEE_TOO_LOW),
            (in_batch, status::IN_BATCH)
        ]
    );
    // THE INDEX: an account's open requests, newest first, and apart from
    // them its finished ones; nobody else's.
    assert_eq!(
        by_owner_open(&chain, alice),
        (
            vec![
                (queued, status::QUEUED),
                (waiting, status::WAITING_FOR_RESERVE),
                (fee_too_low, status::FEE_TOO_LOW),
                (in_batch, status::IN_BATCH)
            ],
            vec![(taken_back, status::CANCELLED)]
        )
    );
    assert_eq!(
        mine_withdrawals(&chain, bob),
        [(of_bob, status::QUEUED)],
        "another account's requests are not among one's own"
    );
    // (With a request in every status but paid: each open one has no time
    // it finished, and the cancelled one has.)
    audit_holds(&chain);

    // PAID: the request leaves what is in progress.
    let payment = signed(&chain, &world, made, &[0, 1])?;
    let proof = confirmed(&chain, &mut world, &payment)?;
    proof.complete(&chain, &world)?;
    assert_eq!(
        mine_withdrawals(&chain, alice),
        [
            (queued, status::QUEUED),
            (waiting, status::WAITING_FOR_RESERVE),
            (fee_too_low, status::FEE_TOO_LOW)
        ]
    );
    // CANCELLED from "queued", and then from "fee allowance too low": each
    // leaves.
    Wrapper::push_from(&chain, alice).cancel(queued).get()?;
    Wrapper::push_from(&chain, alice)
        .cancel(fee_too_low)
        .get()?;
    assert_eq!(
        mine_withdrawals(&chain, alice),
        [(waiting, status::WAITING_FOR_RESERVE)]
    );
    // (The finished ones, apart from the open one: the one that finished
    // last first, which is not the order of their numbers.)
    assert_eq!(
        by_owner_open(&chain, alice),
        (
            vec![(waiting, status::WAITING_FOR_RESERVE)],
            vec![
                (fee_too_low, status::CANCELLED),
                (queued, status::CANCELLED),
                (in_batch, status::PAID),
                (taken_back, status::CANCELLED)
            ]
        )
    );
    // The one that waited is offered again once the bridge can pay it (the
    // batch's change is there now): it rejoins the queue and, the oldest
    // there, is put into the next batch. Open all along, and listed.
    batch(&chain, &world)?;
    assert_eq!(
        mine_withdrawals(&chain, alice),
        [(waiting, status::IN_BATCH)]
    );
    assert_eq!(
        by_owner_open(&chain, alice).0,
        [(waiting, status::IN_BATCH)]
    );
    assert_eq!(mine_withdrawals(&chain, bob), [(of_bob, status::QUEUED)]);
    audit_holds(&chain);
    Ok(())
}

/// The faults this catches: `mine` answering every open request of an
/// account that has any number of them (its read has no bound); the oldest
/// ones where the bound cuts, and not the newest; another order than newest
/// first.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn mine_answers_the_50_newest_open_requests_newest_first(chain: Chain) -> Result<(), Error> {
    let mut world = world(&chain)?;
    set_up(&chain, &world)?;
    let alice = world.alice;
    let coin = paid(&chain, &mut world, alice, &[2_000_000])?;
    coin.deposit(&chain, &world, 0)?;
    // 52 open requests, with a finished one between every two.
    let mut open = vec![];
    for n in 0..52 {
        open.push(withdraw(&chain, &world, alice, 10_000 + n)?);
        cancelled(&chain, &world, alice, 20_000 + n)?;
    }
    let newest: Vec<(u64, u8)> = open
        .iter()
        .rev()
        .take(50)
        .map(|id| (*id, status::QUEUED))
        .collect();
    assert_eq!(mine_withdrawals(&chain, alice), newest);
    Ok(())
}

/// A 64-bit number of an answer, written as a number or as its digits.
fn number(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|digits| digits.parse().ok()))
}
/// One page of `who`'s open requests as `mine` answers it, asked `after`
/// the last number of the page before (none: the first page): each one's
/// number and status in the order answered, and the cursor to the next
/// page (none: there is no more).
fn mine_page(
    chain: &Chain,
    who: AccountNumber,
    after: Option<u64>,
) -> (Vec<(u64, u8)>, Option<u64>) {
    let read = ask(
        chain,
        Some(who),
        &format!(
            r#"query {{ mine(owner: "{who}"{}) {{ withdrawals {{ id status }} withdrawalsNext }} }}"#,
            after.map_or(String::new(), |after| format!(", after: {after}"))
        ),
    );
    let mine = &read["data"]["mine"];
    let rows = mine["withdrawals"]
        .as_array()
        .unwrap_or_else(|| panic!("{read}"))
        .iter()
        .map(|w| {
            (
                number(&w["id"]).unwrap_or_else(|| panic!("{read}")),
                w["status"].as_u64().unwrap_or_else(|| panic!("{read}")) as u8,
            )
        })
        .collect();
    let next = &mine["withdrawalsNext"];
    assert!(next.is_null() || number(next).is_some(), "{read}");
    (rows, number(next))
}

/// The faults this catches: AN ACCOUNT'S OPEN REQUESTS BEYOND ITS 50 NEWEST
/// REACHED BY NO READ (the oldest are the ones not shown: what the bridge
/// has owed longest, and no Cancel for it); a page that begins with its
/// cursor's request again, or skips the one below it; a cursor said where
/// there is no more, or none where there is; a finished request on a later
/// page.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn mine_reaches_every_open_request_by_its_cursor_50_a_page(chain: Chain) -> Result<(), Error> {
    let mut world = world(&chain)?;
    set_up(&chain, &world)?;
    let alice = world.alice;
    let coin = paid(&chain, &mut world, alice, &[2_000_000])?;
    coin.deposit(&chain, &world, 0)?;
    // 51 open requests, with a finished one before each.
    let (mut open, mut finished) = (vec![], vec![]);
    for n in 0..51 {
        finished.push(cancelled(&chain, &world, alice, 20_000 + n)?);
        open.push(withdraw(&chain, &world, alice, 10_000 + n)?);
    }
    let newest_first: Vec<(u64, u8)> = open.iter().rev().map(|id| (*id, status::QUEUED)).collect();

    // THE FIRST PAGE: the 50 newest, and the cursor to the next, which is
    // the last number answered.
    let (first, next) = mine_page(&chain, alice, None);
    assert_eq!(first, newest_first[..50]);
    assert_eq!(next, Some(open[1]));
    // THE SECOND PAGE, by that cursor: the one left, and no cursor.
    let (second, end) = mine_page(&chain, alice, next);
    assert_eq!(second, [(open[0], status::QUEUED)]);
    assert_eq!(end, None);
    // NOTHING TWICE, NOTHING MISSED.
    assert_eq!([first.clone(), second].concat(), newest_first);
    // (Asked as the plugin asks, with no cursor: the first page.)
    assert_eq!(mine_withdrawals(&chain, alice), first);

    // A cursor is a number, and the page is what is below it: from the
    // middle; from a finished request's number, which is between two open
    // ones; from the oldest, and from below everything.
    assert_eq!(
        mine_page(&chain, alice, Some(open[10])),
        (newest_first[41..].to_vec(), None)
    );
    assert!(open[9] < finished[10] && finished[10] < open[10]);
    assert_eq!(
        mine_page(&chain, alice, Some(finished[10])),
        (newest_first[41..].to_vec(), None)
    );
    assert_eq!(mine_page(&chain, alice, Some(open[0])), (vec![], None));
    assert_eq!(mine_page(&chain, alice, Some(0)), (vec![], None));
    // (From above everything: the first page.)
    assert_eq!(
        mine_page(&chain, alice, Some(open[50] + 1)),
        (first.clone(), Some(open[1]))
    );

    // EXACTLY 50 OPEN: one page, and no cursor (there is none after it).
    Wrapper::push_from(&chain, alice).cancel(open[50]).get()?;
    assert_eq!(
        mine_page(&chain, alice, None),
        (newest_first[1..].to_vec(), None)
    );
    Ok(())
}

// ---- what the worst `complete` costs ----------------------------------------

use psibase::services::token_types::{Precision, Quantity, TID};
use psibase::services::tokens::{self, Address};
use psibase::services::virtual_server::{self, fuel_address, Billed, UI_EVENT_BILLED};
use psibase::tester::PRODUCER_ACCOUNT;

type Billing = virtual_server::Wrapper;

const ISSUER: AccountNumber = account!("issuer");
const FEES: AccountNumber = account!("fees");
/// The fuel bought for the account whose `complete` is measured, in the
/// billing token's smallest unit.
const FUEL: u64 = 1000_0000;
/// How many times each of the two is run, each on a copy of the same chain.
const SAMPLES: usize = 7;

fn pay(chain: &Chain, token: TID, from: AccountNumber, to: Address, amount: u64) {
    Tokens::push_from(chain, from)
        .transfer(
            token,
            Address::own(from),
            to,
            amount.into(),
            "".into(),
            vec![],
            tokens::TransferFlags::NONE,
            tokens::Terms::NONE,
        )
        .get()
        .unwrap();
}

/// BILLING ON, as the resource service's own tests turn it on (and
/// MultiAuth's `billing_on`): a billing token of an issuer made here, the
/// producer's buffer bought, billing enabled, and `FUEL` bought for
/// `payer`. FROM HERE ON EVERY TRANSACTION IS BILLED TO ITS SENDER, and a
/// sender without fuel is refused: only `payer` (and the issuer) can push.
fn billing_on(chain: &Chain, payer: AccountNumber) -> TID {
    for name in [ISSUER, FEES] {
        chain.new_account(name).unwrap();
    }
    let supply: u64 = 21_000_000_000_0000;
    let token = Tokens::push_from(chain, ISSUER)
        .create(Precision::new(4).unwrap(), Quantity::from(supply))
        .get()
        .unwrap();
    Tokens::push_from(chain, ISSUER)
        .mint(token, Quantity::from(supply), "".into())
        .get()
        .unwrap();
    for setting in [
        tokens::TokenSettings::UNRECALLABLE,
        tokens::TokenSettings::UNFREEZABLE,
        tokens::TokenSettings::UNCANCELLABLE,
    ] {
        Tokens::push_from(chain, ISSUER)
            .setTokenConf(token, setting)
            .get()
            .unwrap();
    }
    for account in [FEES, PRODUCER_ACCOUNT] {
        Tokens::push_from(chain, account)
            .accept(token)
            .get()
            .unwrap();
        Tokens::push_from(chain, account)
            .setState(token, tokens::STATE_ACCEPT)
            .get()
            .unwrap();
    }
    chain.finish_block();

    Billing::push(chain).init().get().unwrap();
    let session = chain.login(PRODUCER_ACCOUNT, Billing::SERVICE).unwrap();
    chain.finish_block();
    chain
        .propose::<Billing>(PRODUCER_ACCOUNT, Billing::SERVICE)
        .init_billing(FEES, token)
        .get()
        .unwrap();
    let reply: Value = chain
        .graphql_auth(
            Billing::SERVICE,
            &format!(
                r#"query {{ userResources(account: "{PRODUCER_ACCOUNT}") {{ bufferCapacityUnits }} }}"#
            ),
            &session,
        )
        .unwrap();
    let buffer: u64 = reply["data"]["userResources"]["bufferCapacityUnits"]
        .as_str()
        .unwrap_or_else(|| panic!("{reply}"))
        .parse()
        .unwrap();
    pay(
        chain,
        token,
        ISSUER,
        Address::own(PRODUCER_ACCOUNT),
        buffer + 50_000_0000,
    );
    pay(
        chain,
        token,
        PRODUCER_ACCOUNT,
        fuel_address(PRODUCER_ACCOUNT, None),
        buffer,
    );
    chain
        .propose::<Billing>(PRODUCER_ACCOUNT, Billing::SERVICE)
        .enable_billing()
        .get()
        .unwrap();
    pay(
        chain,
        token,
        PRODUCER_ACCOUNT,
        fuel_address(ISSUER, None),
        1000_0000,
    );
    pay(chain, token, ISSUER, fuel_address(payer, None), FUEL);
    token
}

/// What the billing service told `payer` its transactions cost, of the
/// blocks finished since last asked (the block being built is finished).
fn billed(chain: &Chain, payer: AccountNumber) -> Vec<Billed> {
    chain.finish_block();
    chain
        .take_events()
        .iter()
        .filter(|e| e.service == Billing::SERVICE && e.kind == 0)
        .filter_map(|e| {
            let event = psibase::unpack_event(&e.event).expect("a UI event");
            (event.r#type & ((1 << 56) - 1) == UI_EVENT_BILLED)
                .then(|| Billed::unpack(&event.data).expect("a billing event"))
        })
        .filter(|b| b.account == payer)
        .collect()
}

/// The time the node measured for the bridge's action `method` in a trace,
/// in nanoseconds: the action's own, with everything it called.
fn action_ns(trace: &TransactionTrace, method: MethodNumber) -> i64 {
    fn walk(a: &ActionTrace, method: MethodNumber) -> Option<i64> {
        if a.action.service == APP && a.action.method == method {
            return Some(a.total_time.ticks());
        }
        a.inner_traces.iter().find_map(|inner| match &inner.inner {
            InnerTraceEnum::ActionTrace(child) => walk(child, method),
            _ => None,
        })
    }
    trace
        .action_traces
        .iter()
        .find_map(|a| walk(a, method))
        .expect("the action is in the trace")
}

/// Every row of every batch: signing links, signatures, revisions, and the
/// batches' own.
fn all_batch_rows(chain: &Chain) -> usize {
    chain
        .open::<_, SigningLinkTable>()
        .get_index_pk()
        .iter()
        .count()
        + chain
            .open::<_, SignatureTable>()
            .get_index_pk()
            .iter()
            .count()
        + chain
            .open::<_, RevisionTable>()
            .get_index_pk()
            .iter()
            .count()
        + batch_ids(chain).len()
}

/// One `complete`, measured.
#[derive(Debug)]
struct Sample {
    /// The `complete` action's time as the node measured it (the trace's
    /// `total_time` of that action), in nanoseconds.
    action_ns: i64,
    /// The time the billing service was told the transaction ran, and
    /// billed (`Billed::cpu_ns`).
    billed_ns: u64,
    /// The push as this test's clock saw it, in microseconds.
    wall_us: u128,
    /// The transaction's size, as billed.
    net_bytes: u64,
    /// The billed bytes its writes added to state, and removed; of those
    /// added, how many were bought at the market's price; of those removed,
    /// how many were the sender's own, paid for by it (they become its
    /// reserved disk), and how many were not (they go to the pool of freed
    /// bytes, and pay the sender nothing).
    disk_added: u64,
    disk_removed: u64,
    disk_from_market: u64,
    disk_freed: u64,
    disk_pooled: u64,
    /// What it cost its sender: for the time, for the size, for the disk,
    /// and in all; in the billing token's smallest unit.
    cpu_cost: u64,
    net_cost: u64,
    disk_cost: i64,
    cost: i64,
    /// How many request rows went, and how many batch rows.
    requests_gone: usize,
    batch_rows_gone: usize,
}

/// On a copy of `base`: the chain's clock goes to `when`, Bitcoin with it,
/// and the publisher proves `proof` (`complete`), measured.
fn complete_measured(
    base: &Chain,
    world: &World,
    proof: &Proven,
    when: u64,
) -> Result<Sample, Error> {
    let chain = base.fork();
    let mut world = World {
        bitcoin: Bitcoin {
            tip: world.bitcoin.tip,
            time: world.bitcoin.time,
        },
        alice: world.alice,
        treasury: world.treasury,
        publisher: world.publisher,
        providers: world.providers.clone(),
        policy: world.policy.clone(),
    };
    at(&chain, when - 600);
    // (The publisher's transaction: with it the fuel bought for it is its
    // own, and from here on only goes down by what it is billed.)
    bitcoin_goes_on(&chain, &mut world, when - 600)?;
    billed(&chain, world.publisher);
    let before = (requests(&chain).len(), all_batch_rows(&chain));

    at(&chain, when);
    let started = std::time::Instant::now();
    let done = Wrapper::push_from(&chain, world.publisher).complete(
        proof.raw.clone(),
        proof.block.clone(),
        proof.siblings.clone(),
        1,
    );
    let wall_us = started.elapsed().as_micros();
    done.get()?;
    let bills = billed(&chain, world.publisher);
    assert_eq!(bills.len(), 1, "one transaction, billed to the publisher");
    let bill = bills[0];
    Ok(Sample {
        action_ns: action_ns(&done.trace, method!("complete")),
        billed_ns: bill.cpu_ns,
        wall_us,
        net_bytes: bill.net_bytes,
        disk_added: bill.disk_added,
        disk_removed: bill.disk_removed,
        disk_from_market: bill.disk_from_market,
        disk_freed: bill.disk_freed,
        disk_pooled: bill.disk_pooled,
        cpu_cost: bill.cpu_cost,
        net_cost: bill.net_cost,
        disk_cost: bill.disk_cost,
        cost: bill.cost,
        requests_gone: before.0 - requests(&chain).len(),
        batch_rows_gone: before.1 - all_batch_rows(&chain),
    })
}

/// THE WORST `complete`, MEASURED: one that pays a batch of 32 requests
/// while 64 expired requests and 32 rows of expired batches are there for it
/// to remove (2 for each paid request, `PRUNE_PER_RECORD`; 32 rows,
/// `PRUNE_BATCH_ROWS`), beside the same `complete` of the same batch on the
/// same chain where nothing is expired yet. Each is run `SAMPLES` times,
/// every run on a copy of the one chain (`Chain::fork`), in turn.
///
/// ITS FIGURES ARE PRINTED, in lines that begin `MEASURED`
/// (`cargo psibase test -p btcbridge the_worst_complete`): the time the
/// node measured for the action (the trace), and what the billing service
/// billed its sender (time, size, disk, and their cost in the billing
/// token's smallest unit, at a new chain's prices). They are the tester's,
/// on the machine it runs on, and the times are not the same from run to
/// run. Billing is turned on once the rows are there (a chain test does not
/// bill unless it is), so nobody had paid for the rows that go: whoever
/// completes is a stranger to them, which is the dearest case (rows the
/// sender had paid for itself would become its reserved disk again).
///
/// What is held is that the first removes 96 rows and the second none, and
/// that each is one transaction billed to whoever completes.
///
/// The faults this catches: a `complete` that removes more rows than its
/// bounds say (it is paid by whoever completes), or fewer while more are
/// expired.
#[psibase::test_case(packages(
    "BtcBridge",
    "BtcRelay",
    "Signing",
    "VirtualServer",
    "StagedTx",
    "Tokens"
))]
fn the_worst_complete_removes_96_rows_and_its_cost_is_measured(chain: Chain) -> Result<(), Error> {
    let mut world = world(&chain)?;
    // (The policy's batch size as it is on a network: 32.)
    world.policy.batch_size = 32;
    set_up(&chain, &world)?;
    let alice = world.alice;
    // Eight small outputs, for two batches of four inputs each, and one
    // large one, which alone pays everything after them.
    let mut values = vec![100_000; 8];
    values.push(3_000_000);
    let coin = paid(&chain, &mut world, alice, &values)?;
    for vout in 0..9 {
        coin.deposit(&chain, &world, vout)?;
    }
    // TWO SETTLED BATCHES OF 17 ROWS EACH (four inputs signed by all three:
    // twelve signing links, three signatures, one revision, its own): 34
    // rows, of which one step removes 32. (A batch of one request is due
    // 300 seconds after the request.)
    for _ in 0..2 {
        let asked = withdraw(&chain, &world, alice, 350_000)?;
        at(&chain, request(&chain, asked).unwrap().created + 300);
        let made = batch(&chain, &world)?;
        let payment = signed(&chain, &world, made, &[0, 1, 2])?;
        assert_eq!(payment.input.len(), 4);
        let proof = confirmed(&chain, &mut world, &payment)?;
        proof.complete(&chain, &world)?;
        assert_eq!(batch_rows(&chain, made), (12, 3, 1, 1));
    }
    // 64 CANCELLED REQUESTS: with the two paid ones, 66 finished.
    for n in 0..64 {
        cancelled(&chain, &world, alice, 20_000 + n)?;
    }
    // THE BATCH OF 32 REQUESTS, signed and paid on Bitcoin, and not proven
    // to the bridge yet.
    let mut asked = vec![];
    for n in 0..32 {
        asked.push(withdraw(&chain, &world, alice, 50_000 + n)?);
    }
    let made = batch(&chain, &world)?;
    assert_eq!(batch_row(&chain, made).unwrap().requests, asked);
    let payment = signed(&chain, &world, made, &[0, 1])?;
    assert_eq!((payment.input.len(), payment.output.len()), (1, 33));
    let proof = confirmed(&chain, &mut world, &payment)?;
    assert_eq!((requests(&chain).len(), all_batch_rows(&chain)), (98, 40));
    audit_holds(&chain);
    let last_finished = requests(&chain).iter().map(|r| r.finished).max().unwrap();

    billing_on(&chain, world.publisher);

    // 548 days after everything that is finished here: all of it expired.
    let expired = last_finished + HISTORY_SECONDS + 100_000;
    // 548 days less a day after the first of it: nothing expired.
    let not_yet = NOW as u64 + HISTORY_SECONDS - 86_400;
    let (mut worst, mut plain) = (vec![], vec![]);
    for _ in 0..SAMPLES {
        worst.push(complete_measured(&chain, &world, &proof, expired)?);
        plain.push(complete_measured(&chain, &world, &proof, not_yet)?);
    }
    for (name, samples) in [
        ("with 96 rows to remove", &worst),
        ("with nothing to remove", &plain),
    ] {
        for s in samples.iter() {
            println!("MEASURED complete of 32 requests {name}: {s:?}");
        }
        let least = |f: fn(&Sample) -> i64| samples.iter().map(f).min().unwrap();
        let median = |f: fn(&Sample) -> i64| {
            let mut all: Vec<i64> = samples.iter().map(f).collect();
            all.sort();
            all[all.len() / 2]
        };
        println!(
            "MEASURED complete of 32 requests {name}, {SAMPLES} runs: the action's time ns least {} median {}; billed time ns least {} median {}; cost least {} median {}",
            least(|s| s.action_ns),
            median(|s| s.action_ns),
            least(|s| s.billed_ns as i64),
            median(|s| s.billed_ns as i64),
            least(|s| s.cost),
            median(|s| s.cost),
        );
    }
    // WHAT IS HELD: the worst removes 64 requests (2 for each of the 32
    // paid) and 32 batch rows, and no more; the other removes nothing.
    assert_eq!(PRUNE_PER_RECORD * 32 + PRUNE_BATCH_ROWS, 96);
    for s in &worst {
        assert_eq!((s.requests_gone, s.batch_rows_gone), (64, 32));
    }
    for s in &plain {
        assert_eq!((s.requests_gone, s.batch_rows_gone), (0, 0));
    }
    Ok(())
}

// ---- what the heaviest reads cost -------------------------------------------

/// THE WORST STATE'S FIGURES, each at the ceiling the bridge sets: the most
/// batches outstanding at once (`makeBatch`: "Open batch limit"), the most
/// inputs of a batch (the policy's `max_inputs`), the most requests a batch
/// pays (the policy's `batch_size`), and the most times a batch's fee is
/// raised (`bump`: "Fee revision limit").
const HEAVY_BATCHES: u32 = 16;
const HEAVY_INPUTS: u32 = 64;
const HEAVY_PAID: u32 = 32;
const HEAVY_BUMPS: u32 = 8;
/// What each output a heavy batch spends is worth, and what each request it
/// pays asks for: 32 requests are 6,304,000, more than 63 outputs hold, and
/// 64 outputs (6,400,000) pay that, the dust, and the fee of 64 inputs and 33
/// outputs (7,766 virtual bytes) at every rate up to 12.
const HEAVY_OUTPUT: u64 = 100_000;
const HEAVY_AMOUNT: u64 = 197_000;
/// How many times each read is asked: seven, or three of one whose first
/// answer took longer than `SLOW_US`.
const HEAVY_SAMPLES: usize = 7;
const FEW_SAMPLES: usize = 3;
const SLOW_US: u128 = 30_000_000;

/// The same world, for a copy of the chain (`Chain::fork`).
fn another(world: &World) -> World {
    World {
        bitcoin: Bitcoin {
            tip: world.bitcoin.tip,
            time: world.bitcoin.time,
        },
        alice: world.alice,
        treasury: world.treasury,
        publisher: world.publisher,
        providers: world.providers.clone(),
        policy: world.policy.clone(),
    }
}
/// `signers` are each asked for their signature of every input of `batch`'s
/// revision `rev`: 16 inputs a call, the most `requestSigs` takes. How many
/// calls that was.
fn links_asked(
    chain: &Chain,
    world: &World,
    batch: u32,
    rev: u32,
    signers: u8,
    inputs: u32,
) -> Result<usize, Error> {
    let mut calls = 0;
    for signer in 0..signers {
        for _ in 0..inputs.div_ceil(16) {
            Wrapper::push_from(chain, world.publisher)
                .requestSigs(batch, rev, signer, 16)
                .get()?;
            calls += 1;
        }
    }
    Ok(calls)
}
/// How many signing links `batch`'s revision `rev` has.
fn links_of(chain: &Chain, batch: u32, rev: u32) -> usize {
    chain
        .open::<_, SigningLinkTable>()
        .get_index_pk()
        .range((batch, rev, 0, 0)..=(batch, rev, u8::MAX, u32::MAX))
        .count()
}
/// The batches that are outstanding, oldest first.
fn outstanding(chain: &Chain) -> Vec<Batch> {
    chain
        .open::<_, BatchTable>()
        .get_index_pk()
        .iter()
        .filter(|b| b.status == 0)
        .collect()
}
/// How many batches are outstanding, how many revisions there are, and how
/// many signing links.
fn heavy_counts(chain: &Chain) -> (usize, usize, usize) {
    (
        outstanding(chain).len(),
        chain
            .open::<_, RevisionTable>()
            .get_index_pk()
            .iter()
            .count(),
        chain
            .open::<_, SigningLinkTable>()
            .get_index_pk()
            .iter()
            .count(),
    )
}
/// How many inputs `batch`'s revision `rev` spends.
fn inputs_of(chain: &Chain, batch: u32, rev: u32) -> usize {
    let revision = chain
        .open::<_, RevisionTable>()
        .get_index_pk()
        .get(&(batch, rev))
        .expect("the revision");
    serde_json::from_str::<btc::Plan>(&revision.plan)
        .unwrap()
        .inputs
        .len()
}

/// GET `path` at the app's host, as nobody, `HEAVY_SAMPLES` times (or
/// `FEW_SAMPLES`), EACH TIMED BY THIS TEST'S CLOCK from before the call to
/// the tester until the reply is in the test's hands, whole. Prints a
/// `MEASURED` line for each and one for all, with `calls`: how many calls of
/// `signing.findRequest` the read makes, computed from the rows. Answers the
/// reply as JSON; `None` if the read was not answered with 200, the words it
/// was answered with printed.
fn read_measured(chain: &Chain, state: &str, path: &str, calls: usize) -> Option<Value> {
    let mut runs = HEAVY_SAMPLES;
    let mut times = vec![];
    let mut answer = None;
    while times.len() < runs {
        let started = std::time::Instant::now();
        let reply = chain.get(APP, path);
        let micros = started.elapsed().as_micros();
        let run = times.len() + 1;
        let reply = match reply {
            Ok(reply) => reply,
            Err(error) => {
                println!(
                    "MEASURED {state}: GET {path}: run {run}: NOT ANSWERED after {micros} us; the tester's words: {error:#}"
                );
                return None;
            }
        };
        println!(
            "MEASURED {state}: GET {path}: run {run}: status {}, {} bytes, {micros} us",
            reply.status,
            reply.body.len()
        );
        if reply.status != 200 {
            let words = String::from_utf8_lossy(&reply.body);
            println!(
                "MEASURED {state}: GET {path}: NOT ANSWERED WITH 200; the reply's words: {}",
                words.chars().take(2000).collect::<String>()
            );
            return None;
        }
        if run == 1 && micros > SLOW_US {
            runs = FEW_SAMPLES;
        }
        times.push(micros);
        answer = Some(reply);
    }
    times.sort();
    let reply = answer.expect("asked at least once");
    println!(
        "MEASURED {state}: GET {path}: findRequest calls computed {calls}; status {}; {} bytes; time us least {} median {}; {} runs",
        reply.status,
        reply.body.len(),
        times[0],
        times[times.len() / 2],
        times.len()
    );
    Some(serde_json::from_slice(&reply.body).expect("the reply is JSON"))
}
/// How many members the array `name` of a reply has.
fn members(reply: &Value, name: &str) -> usize {
    reply[name]
        .as_array()
        .unwrap_or_else(|| panic!("{name} is a list"))
        .len()
}

/// `/snapshot` asked once of the state `chain` is in, as nobody.
struct Probe {
    /// The state: outstanding batches, revisions, signing links.
    counts: (usize, usize, usize),
    /// What was answered: the status (0: the tester gave no reply), the
    /// reply's bytes, and the time by this test's clock.
    status: u16,
    bytes: usize,
    micros: u128,
    /// The reply's words where it is not 200 (or the tester's).
    words: String,
}
impl Probe {
    fn state(&self) -> String {
        format!(
            "{} batches, {} revisions, {} signing links",
            self.counts.0, self.counts.1, self.counts.2
        )
    }
}
fn snapshot_probed(chain: &Chain) -> Probe {
    let counts = heavy_counts(chain);
    let started = std::time::Instant::now();
    let reply = chain.get(APP, "/snapshot");
    let micros = started.elapsed().as_micros();
    match reply {
        Ok(reply) => Probe {
            counts,
            status: reply.status,
            bytes: reply.body.len(),
            micros,
            words: if reply.status == 200 {
                String::new()
            } else {
                String::from_utf8_lossy(&reply.body)
                    .chars()
                    .take(2000)
                    .collect()
            },
        },
        Err(error) => Probe {
            counts,
            status: 0,
            bytes: 0,
            micros,
            words: format!("{error:#}"),
        },
    }
}

/// THE FIVE READS, MEASURED on the state `chain` is in (`read_measured`),
/// and held to what the rows say each must carry. The calls of
/// `signing.findRequest` each makes are computed from the rows as the query
/// service's code makes them:
///
/// - `/snapshot`, and with an owner: one for every signing link of every
///   revision of every outstanding batch (of at most 16 batches);
/// - `/explorer/batch?id=`: one for every link of its current revision,
///   once for the links and once more for the transaction's summary, and one
///   for every link of each of its revisions;
/// - `/explorer/batches?limit=10`: one for every link of the current
///   revision of each of the ten newest outstanding batches;
/// - `/explorer/withdrawals?limit=50`: for each of the 50 newest requests
///   that is in a batch, one for every link of that batch's current revision.
fn heavy_reads(chain: &Chain, state: &str) {
    let batches = outstanding(chain);
    assert!(
        batches.len() <= 16,
        "the snapshot reads 16 outstanding batches"
    );
    let all_revisions: usize = batches
        .iter()
        .map(|b| b.current_revision as usize + 1)
        .sum();
    let all_links: usize = batches
        .iter()
        .map(|b| {
            (0..=b.current_revision)
                .map(|rev| links_of(chain, b.id, rev))
                .sum::<usize>()
        })
        .sum();
    let current_links = |id: u32| {
        let b = batch_row(chain, id).expect("the batch");
        links_of(chain, id, b.current_revision)
    };
    // (A read asked before any is timed: the query service runs once.)
    let (status, _) = get(chain, "/explorer/addresses?limit=1");
    assert_eq!(status, 200);

    for path in ["/snapshot", "/snapshot?owner=alice"] {
        if let Some(reply) = read_measured(chain, state, path, all_links) {
            assert_eq!(members(&reply, "batches"), batches.len(), "{path}");
            assert_eq!(members(&reply, "revisions"), all_revisions, "{path}");
            assert_eq!(members(&reply, "signing_links"), all_links, "{path}");
            // (One answer of `findRequest` for each call made.)
            assert_eq!(members(&reply, "hash_requests"), all_links, "{path}");
            println!(
                "MEASURED {state}: GET {path} carries: {} batches, {} revisions, {} signing links, {} hash requests, {} signatures, {} requests, {} outputs, {} addresses",
                members(&reply, "batches"),
                members(&reply, "revisions"),
                members(&reply, "signing_links"),
                members(&reply, "hash_requests"),
                members(&reply, "signatures"),
                members(&reply, "requests"),
                members(&reply, "utxos"),
                members(&reply, "addresses"),
            );
        }
    }

    let newest = batches.last().expect("a batch is outstanding");
    let calls = 2 * current_links(newest.id)
        + (0..=newest.current_revision)
            .map(|rev| links_of(chain, newest.id, rev))
            .sum::<usize>();
    let path = format!("/explorer/batch?id={}", newest.id);
    if let Some(reply) = read_measured(chain, state, &path, calls) {
        assert_eq!(
            members(&reply, "inputs"),
            inputs_of(chain, newest.id, newest.current_revision),
            "{path}"
        );
        assert_eq!(
            members(&reply, "revisions"),
            newest.current_revision as usize + 1,
            "{path}"
        );
        assert_eq!(
            members(&reply, "withdrawals"),
            newest.requests.len(),
            "{path}"
        );
    }

    let listed: Vec<&Batch> = batches.iter().rev().take(10).collect();
    let calls = listed.iter().map(|b| current_links(b.id)).sum();
    let path = "/explorer/batches?limit=10";
    if let Some(reply) = read_measured(chain, state, path, calls) {
        assert_eq!(members(&reply, "rows"), listed.len(), "{path}");
    }

    let mut newest_requests = requests(chain);
    newest_requests.reverse();
    newest_requests.truncate(50);
    let in_batches: Vec<&Withdrawal> = newest_requests.iter().filter(|r| r.batch != 0).collect();
    let calls = in_batches.iter().map(|r| current_links(r.batch)).sum();
    let path = "/explorer/withdrawals?limit=50";
    if let Some(reply) = read_measured(chain, state, path, calls) {
        let rows = reply["rows"].as_array().expect("rows");
        assert_eq!(rows.len(), newest_requests.len(), "{path}");
        assert_eq!(
            rows.iter().filter(|row| !row["batch"].is_null()).count(),
            in_batches.len(),
            "{path}"
        );
        println!(
            "MEASURED {state}: GET {path} carries: {} rows, {} of them in a batch, each batch's transaction of {:?} inputs",
            rows.len(),
            in_batches.len(),
            rows.iter()
                .filter_map(|row| row["batch"]["transaction"]["input_count"].as_u64())
                .collect::<std::collections::BTreeSet<_>>(),
        );
    }
}

/// BUILDS `batches` OUTSTANDING BATCHES AT THE BRIDGE'S CEILINGS, by the
/// bridge's own actions: each spends 64 outputs (`HEAVY_INPUTS`) and pays 32
/// requests of Alice's (`HEAVY_PAID`), each has its fee raised `bumps` times
/// (at most 8, 300 seconds apart, the rate one more each time), and of each
/// of its revisions every signing link is asked for before the next (the
/// three signers, 16 inputs a call): `batches` x (`bumps` + 1) revisions and
/// 192 links each. Nobody signs. The batches are numbered 1 to `batches`;
/// the n-th spends the outputs of the n-th Bitcoin transaction made here.
///
/// `after_links(revision, batch)` is called each time one batch's links of
/// one revision have all been asked for (192 more links).
///
/// WHAT IT NEEDS: a chain that `world` and `set_up` just made, with the
/// policy's `batch_size` set to `HEAVY_PAID` before `set_up` (and its
/// `max_inputs` 64, as `world` has it), and no output, request or batch on
/// it yet. At most 16 batches (`makeBatch`: "Open batch limit"). It moves the
/// chain's clock 300 seconds on for each raise, and Bitcoin with it.
///
/// Answers how many transactions it pushed.
fn heavy_batches(
    chain: &Chain,
    world: &mut World,
    batches: u32,
    bumps: u32,
    mut after_links: impl FnMut(u32, u32),
) -> Result<usize, Error> {
    assert_eq!(
        (world.policy.batch_size, world.policy.max_inputs),
        (HEAVY_PAID, HEAVY_INPUTS)
    );
    let alice = world.alice;
    let first_rate = world.policy.fee_rate;
    assert!(first_rate + bumps as u64 <= world.policy.max_fee_rate);
    // For each batch one Bitcoin transaction of 64 outputs, each proven as
    // a deposit: the outputs are spent oldest first, so the n-th batch
    // spends the n-th transaction's. And one more output, the newest, that
    // no batch reaches: with it Alice holds what the requests lock (amount,
    // fee allowance and service fee).
    let mut pushes = 0;
    for _ in 0..batches {
        let coin = paid(
            chain,
            world,
            alice,
            &vec![HEAVY_OUTPUT; HEAVY_INPUTS as usize],
        )?;
        for vout in 0..HEAVY_INPUTS {
            coin.deposit(chain, world, vout)?;
        }
        pushes += 2 + HEAVY_INPUTS as usize;
    }
    let rest = paid(chain, world, alice, &[10_000_000])?;
    rest.deposit(chain, world, 0)?;
    pushes += 3;
    for _ in 0..batches * HEAVY_PAID {
        withdraw(chain, world, alice, HEAVY_AMOUNT)?;
        pushes += 1;
    }
    for n in 1..=batches {
        let made = batch(chain, world)?;
        assert_eq!(made, n);
        assert_eq!(inputs_of(chain, made, 0), HEAVY_INPUTS as usize);
        assert_eq!(
            batch_row(chain, made).unwrap().requests.len(),
            HEAVY_PAID as usize
        );
        pushes += 1;
    }
    for rev in 0..=bumps {
        for batch in 1..=batches {
            pushes += links_asked(chain, world, batch, rev, 3, HEAVY_INPUTS)?;
            after_links(rev, batch);
        }
        if rev == bumps {
            break;
        }
        // A fee is raised 300 seconds after the revision before it was made
        // (the newest of them, here): the chain's clock goes there, and
        // Bitcoin with it (the relay is not stale).
        let due = (1..=batches)
            .map(|batch| {
                chain
                    .open::<_, RevisionTable>()
                    .get_index_pk()
                    .get(&(batch, rev))
                    .unwrap()
                    .created
            })
            .max()
            .unwrap()
            + 300;
        at(chain, due);
        bitcoin_goes_on(chain, world, due)?;
        for batch in 1..=batches {
            Wrapper::push_from(chain, world.publisher)
                .bump(batch, first_rate + rev as u64 + 1)
                .get()?;
            assert_eq!(
                inputs_of(chain, batch, rev + 1),
                HEAVY_INPUTS as usize,
                "a raised fee spends the same outputs"
            );
        }
        pushes += 1 + batches as usize;
    }
    Ok(pushes)
}

/// THE HEAVIEST READS OF THE QUERY SERVICE, MEASURED, on the worst state
/// the bridge's own actions reach, beside an ordinary one.
///
/// THE WORST STATE (`heavy_batches`): 16 batches outstanding at once (a
/// 17th is refused), each spending 64 outputs and paying 32 requests (the
/// policy's `max_inputs` and `batch_size` at their ceilings), each with its
/// fee raised 8 times (a 9th is refused), and of each of its 9 revisions
/// every signing link asked for before the next: 144 revisions and 27,648
/// signing links. Nobody signs: a link's request at the signing service has
/// no signature, and the bridge has gathered none.
///
/// THE ORDINARY STATE, on a copy of the same chain as it is set up: one
/// batch of one request and three inputs, never raised, two signers asked.
///
/// THE READS (`heavy_reads`): `/snapshot`, `/snapshot?owner=alice`,
/// `/explorer/batch?id=`, `/explorer/batches?limit=10` and
/// `/explorer/withdrawals?limit=50`, each asked as nobody seven times, on
/// the ordinary state and on the worst one.
///
/// ON THE WAY TO THE WORST STATE `/snapshot` is asked once each time 192
/// more links are there (`snapshot_probed`). A copy of the chain is kept of
/// the largest state it answered, and where it stopped answering before the
/// worst state, the reads are measured on that copy as well.
///
/// ITS FIGURES ARE PRINTED, in lines that begin `MEASURED`
/// (`cargo psibase test -p btcbridge the_heaviest_reads`): for each read its
/// status, the bytes of its reply, and its time BY THIS TEST'S CLOCK, from
/// before the call to the tester until the reply is in the test's hands
/// (the tester's API answers no time and no trace for a request); and of a
/// read that is not answered with 200, the words it is answered with. The
/// times are the tester's on the machine it runs on, with what the tester
/// does around the query service's run.
///
/// What is held is the counts: the state's (16 outstanding batches, 144
/// revisions, 27,648 signing links), that no larger state is answered once
/// a smaller one was not, and, of a read that is answered, that its reply
/// carries what the rows say (one `hash_requests` member for every call of
/// `signing.findRequest` the snapshot makes). WHETHER A READ IS ANSWERED IS
/// NOT HELD: it is what this measures.
///
/// The faults this catches: a state that is not the worst one (a batch of
/// fewer inputs, a revision with links missing), and a read that leaves out
/// a batch, a revision or a link it is to answer.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn the_heaviest_reads_of_the_query_service_are_measured_on_the_worst_state(
    chain: Chain,
) -> Result<(), Error> {
    let began = std::time::Instant::now();
    let mut world = world(&chain)?;
    world.policy.batch_size = HEAVY_PAID;
    set_up(&chain, &world)?;
    let alice = world.alice;
    // (The memory a service's run may have on this chain: its row of the
    // node's limits, or the default where it has none.)
    let limits = chain
        .kv_get::<psibase::WasmConfigRow, _>(
            psibase::WasmConfigRow::DB,
            &psibase::WasmConfigRow::key(psibase::TRANSACTION_WASM_CONFIG_TABLE),
        )
        .unwrap();
    let pages = limits
        .as_ref()
        .map_or(psibase::VMOptions::default().max_pages, |row| {
            row.vmOptions.max_pages
        });
    println!(
        "MEASURED this chain's limit on a service's memory: {pages} pages of 64 KiB, {} MiB ({})",
        pages / 16,
        if limits.is_some() {
            "its own row"
        } else {
            "it has no row: the default"
        }
    );

    // AN ORDINARY STATE, on a copy: one batch of one request (due 300
    // seconds after it) that spends three outputs, two signers asked.
    {
        let chain = chain.fork();
        let mut world = another(&world);
        let coin = paid(&chain, &mut world, alice, &[HEAVY_OUTPUT; 3])?;
        for vout in 0..3 {
            coin.deposit(&chain, &world, vout)?;
        }
        let asked = withdraw(&chain, &world, alice, 250_000)?;
        at(&chain, request(&chain, asked).unwrap().created + 300);
        let made = batch(&chain, &world)?;
        assert_eq!(inputs_of(&chain, made, 0), 3);
        links_asked(&chain, &world, made, 0, 2, 3)?;
        assert_eq!(heavy_counts(&chain), (1, 1, 6));
        heavy_reads(
            &chain,
            "ordinary state (1 batch, 1 revision, 3 inputs, 6 signing links)",
        );
    }

    // THE WORST STATE, and on the way to it `/snapshot` asked once each
    // time 192 more links are there: the largest state it answers is kept,
    // as a copy of the chain, and the first it does not answer is
    // remembered.
    let mut largest: Option<(Chain, Probe)> = None;
    let mut first_refused: Option<Probe> = None;
    let pushes = heavy_batches(&chain, &mut world, HEAVY_BATCHES, HEAVY_BUMPS, |_, _| {
        let probe = snapshot_probed(&chain);
        println!(
            "MEASURED probe: GET /snapshot with {}: status {}, {} bytes, {} us{}",
            probe.state(),
            probe.status,
            probe.bytes,
            probe.micros,
            if probe.words.is_empty() {
                String::new()
            } else {
                format!("; the words: {}", probe.words)
            }
        );
        if probe.status == 200 {
            assert!(
                first_refused.is_none(),
                "a larger state is answered after a smaller one was not"
            );
            largest = Some((chain.fork(), probe));
        } else if first_refused.is_none() {
            first_refused = Some(probe);
        }
    })?;
    // (No more batches than these can be outstanding, and no fee is raised
    // more often than these were.)
    assert!(refused(
        Wrapper::push_from(&chain, world.publisher)
            .makeBatch()
            .get()
    )
    .contains("Open batch limit"));
    assert!(refused(
        Wrapper::push_from(&chain, world.publisher)
            .bump(1, world.policy.fee_rate + HEAVY_BUMPS as u64 + 1)
            .get()
    )
    .contains("Fee revision limit"));
    // WHAT IS HELD OF THE STATE: 16 outstanding batches, 144 revisions,
    // 27,648 signing links.
    let counts = heavy_counts(&chain);
    assert_eq!(counts, (16, 144, 27_648));
    audit_holds(&chain);
    println!(
        "MEASURED set-up: the worst state is reached: {} outstanding batches, {} revisions, {} signing links, by {pushes} transactions; {} s since the test began",
        counts.0,
        counts.1,
        counts.2,
        began.elapsed().as_secs()
    );
    heavy_reads(
        &chain,
        "worst state (16 batches, 144 revisions, 64 inputs, 27648 signing links)",
    );
    // THE LARGEST STATE `/snapshot` ANSWERED on the way, and the first it
    // did not: the reads again, on the copy kept of the former.
    match &first_refused {
        Some(probe) => println!(
            "MEASURED the first state /snapshot did not answer: {}: status {}, after {} us; the words: {}",
            probe.state(),
            probe.status,
            probe.micros,
            probe.words
        ),
        None => println!("MEASURED /snapshot answered every state on the way"),
    }
    if let (Some((kept, probe)), Some(_)) = (&largest, &first_refused) {
        println!(
            "MEASURED the largest state /snapshot answered: {}: {} bytes, {} us",
            probe.state(),
            probe.bytes,
            probe.micros
        );
        assert_eq!(heavy_counts(kept), probe.counts);
        heavy_reads(
            kept,
            &format!("largest state /snapshot answered ({})", probe.state()),
        );
    }
    println!("MEASURED the whole test: {} s", began.elapsed().as_secs());
    Ok(())
}

// ---- what refuses a `/snapshot` that is too large ---------------------------

/// The node's limits for a service's run on this chain (the row a
/// transaction's and a query's run are prepared with): its row, or the
/// default where it has none.
fn service_limits(chain: &Chain) -> psibase::WasmConfigRow {
    chain
        .kv_get::<psibase::WasmConfigRow, _>(
            psibase::WasmConfigRow::DB,
            &psibase::WasmConfigRow::key(psibase::TRANSACTION_WASM_CONFIG_TABLE),
        )
        .unwrap()
        .unwrap_or(psibase::WasmConfigRow {
            numExecutionMemories: 32,
            vmOptions: psibase::VMOptions::default(),
        })
}
/// A copy of `chain` on which a service's run may have `pages` pages of
/// memory (64 KiB each). The row is written as the tester writes a row,
/// between blocks, AND COMMITTED (`commitState`): what a test writes between
/// blocks is in a session of its own until then, and a request is answered
/// from the head's state, which does not have it (the next block would drop
/// it). `committed: false` leaves it uncommitted, as the first experiment
/// did.
fn with_memory_as(chain: &Chain, pages: u32, committed: bool) -> Chain {
    let mut copy = chain.fork();
    copy.finish_block();
    let mut row = service_limits(&copy);
    row.vmOptions.max_pages = pages;
    copy.kv_put(
        psibase::WasmConfigRow::DB,
        &psibase::WasmConfigRow::key(psibase::TRANSACTION_WASM_CONFIG_TABLE),
        &row,
    );
    assert_eq!(service_limits(&copy).vmOptions.max_pages, pages);
    if committed {
        let head = copy
            .kv_get::<psibase::StatusRow, _>(psibase::StatusRow::DB, &psibase::status_key())
            .unwrap()
            .expect("the status row")
            .head
            .expect("a head block");
        // (The head's state delta is named as it was, where it was named.)
        let reference = copy
            .delta_ref(&head.blockId)
            .unwrap_or(psibase::StateDeltaRef {
                id: Default::default(),
                size: 0,
            });
        copy.commit_state_with_delta(&reference);
        assert_eq!(service_limits(&copy).vmOptions.max_pages, pages);
    }
    copy
}
fn with_memory(chain: &Chain, pages: u32) -> Chain {
    with_memory_as(chain, pages, true)
}
/// What one limit has answered and refused so far.
struct Frontier {
    pages: u32,
    largest: Option<Probe>,
    refused: Option<Probe>,
}

/// WHAT REFUSES A `/snapshot` WHOSE REPLY PASSES 4 MiB: a control, then the
/// question. On the way to the worst state (`heavy_batches`), each time 192
/// more signing links are there, `/snapshot` is asked on copies of the chain
/// whose limit on a service's memory is LOWERED (8 and 16 MiB), LEFT (32
/// MiB, written again as it is) and RAISED (64 and 128 MiB), each until it
/// first refuses. Then the worst state is asked at every limit up to 1 GiB.
///
/// THE CONTROL: a state that is answered at 32 MiB and refused at a lower
/// limit shows that the row reaches a query's run; so does one page, with
/// which no service runs. Everything is printed in lines that begin
/// `MEASURED`. Asserted: the control (both forms, and that an uncommitted row
/// changes nothing), and the worst state's answer at the chain's own limit
/// (refused) and at 128 MiB and above (answered). Where each limit first
/// refuses is only printed.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn what_refuses_a_snapshot_is_found_by_lowering_and_raising_a_services_memory(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    world.policy.batch_size = HEAVY_PAID;
    set_up(&chain, &world)?;
    let default_pages = service_limits(&chain).vmOptions.max_pages;
    println!("MEASURED this chain's limit on a service's memory: {default_pages} pages");
    let frontiers = std::cell::RefCell::new(
        [128u32, 256, 512, 1024, 2048]
            .map(|pages| Frontier {
                pages,
                largest: None,
                refused: None,
            })
            .into_iter()
            .collect::<Vec<_>>(),
    );
    // THE ROW, UNCOMMITTED, DOES NOT REACH A REQUEST: with one page of memory
    // written and not committed, a read is answered as before.
    let reply = with_memory_as(&chain, 1, false)
        .get(APP, "/explorer/addresses?limit=1")
        .unwrap();
    println!(
        "MEASURED limit 1 page, written and NOT committed: a small read is answered {}",
        reply.status
    );
    assert_eq!(reply.status, 200);
    // COMMITTED, IT DOES: with one page no service runs.
    let reply = with_memory(&chain, 1)
        .get(APP, "/explorer/addresses?limit=1")
        .unwrap();
    println!(
        "MEASURED limit 1 page, written and committed: a small read is answered {}: {}",
        reply.status,
        String::from_utf8_lossy(&reply.body)
            .chars()
            .take(300)
            .collect::<String>()
    );
    assert_eq!(reply.status, 500);
    assert!(String::from_utf8_lossy(&reply.body).contains("exceeds max_pages"));
    // (The module is asked for something small at each limit first: whether
    // it runs at all there.)
    for f in frontiers.borrow().iter() {
        let copy = with_memory(&chain, f.pages);
        let reply = copy.get(APP, "/explorer/addresses?limit=1").unwrap();
        println!(
            "MEASURED limit {} pages ({} MiB): a small read is answered {}: {}",
            f.pages,
            f.pages / 16,
            reply.status,
            String::from_utf8_lossy(&reply.body)
                .chars()
                .take(200)
                .collect::<String>()
        );
    }
    heavy_batches(&chain, &mut world, HEAVY_BATCHES, HEAVY_BUMPS, |_, _| {
        for f in frontiers.borrow_mut().iter_mut() {
            if f.refused.is_some() {
                continue;
            }
            let probe = snapshot_probed(&with_memory(&chain, f.pages));
            if probe.status == 200 {
                println!(
                    "MEASURED limit {} pages: answered {} links: {} bytes, {} us",
                    f.pages, probe.counts.2, probe.bytes, probe.micros
                );
                f.largest = Some(probe);
            } else {
                println!(
                    "MEASURED limit {} pages ({} MiB): /snapshot FIRST REFUSED at {}: status {}, after {} us; the words: {}",
                    f.pages,
                    f.pages / 16,
                    probe.state(),
                    probe.status,
                    probe.micros,
                    probe.words.chars().take(300).collect::<String>()
                );
                f.refused = Some(probe);
            }
        }
    })?;
    assert_eq!(heavy_counts(&chain), (16, 144, 27_648));
    for f in frontiers.borrow().iter() {
        match &f.largest {
            Some(probe) => println!(
                "MEASURED limit {} pages ({} MiB): the largest /snapshot answered: {}: {} bytes, {} us; first refused at {}",
                f.pages,
                f.pages / 16,
                probe.state(),
                probe.bytes,
                probe.micros,
                f.refused
                    .as_ref()
                    .map_or("no state: every one was answered".to_string(), Probe::state)
            ),
            None => println!(
                "MEASURED limit {} pages ({} MiB): no /snapshot was answered",
                f.pages,
                f.pages / 16
            ),
        }
    }
    // THE WORST STATE, at every limit.
    for pages in [512u32, 1024, 2048, 4096, 8192, 16384] {
        let probe = snapshot_probed(&with_memory(&chain, pages));
        println!(
            "MEASURED the worst state ({}) with a limit of {} pages ({} MiB): status {}, {} bytes, {} us; the words: {}",
            probe.state(),
            pages,
            pages / 16,
            probe.status,
            probe.bytes,
            probe.micros,
            probe.words.chars().take(300).collect::<String>()
        );
        // Memory it is: refused at the chain's own limit, answered from four
        // times it up.
        assert_eq!(
            probe.status,
            match pages {
                512 => 500,
                1024 => probe.status,
                _ => 200,
            },
            "at {pages} pages"
        );
    }
    // THE CONTROL: the lowered limits refused a state the chain's own limit
    // answered.
    let frontiers = frontiers.borrow();
    let links = |p: &Option<Probe>| p.as_ref().map(|p| p.counts.2);
    let (lowest, own) = (&frontiers[0], &frontiers[2]);
    assert_eq!(own.pages, default_pages);
    println!(
        "MEASURED the control: at {} pages the first refused state has {:?} links; at the chain's own {} pages the largest answered has {:?}",
        lowest.pages,
        links(&lowest.refused),
        own.pages,
        links(&own.largest)
    );
    assert!(
        links(&lowest.refused) < links(&own.largest),
        "the row does not reach a query's run"
    );
    Ok(())
}

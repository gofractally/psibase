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
    HISTORY_SECONDS,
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
    // (And the index a batch's coins are read by: every coin once, and among
    // the coins of one status the smaller first.)
    let table = chain.open::<_, UtxoTable>();
    let by_value: Vec<_> = table
        .get_index_by_value()
        .iter()
        .map(|u| (u.status, u.value, u.id))
        .collect();
    assert_eq!(by_value.len(), table.get_index_pk().iter().count());
    assert!(by_value.windows(2).all(|w| w[0] < w[1]), "{by_value:?}");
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
        c.escrow + c.prepaid,
        "the bridge's own balance is what is locked and what its coins brought"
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
    let unspent: Vec<_> = chain
        .open::<_, UtxoTable>()
        .get_index_pk()
        .iter()
        .filter(|u| u.status != 2)
        .collect();
    assert_eq!(
        unspent.iter().map(|u| u.value).sum::<u64>(),
        c.reserve,
        "the reserve is the unspent outputs"
    );
    assert_eq!(
        unspent.iter().map(|u| u.prepaid).sum::<u64>(),
        c.prepaid,
        "what the bridge keeps towards spending its coins is what each brought"
    );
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
    // It is announced a day ahead: the clock goes past that day, and Bitcoin
    // with it.
    Wrapper::push_from(&chain, APP)
        .setDepFees(30, 4_000)
        .get()?;
    let day = NOW as u64 + 86_400 + 60;
    at(&chain, day);
    bitcoin_goes_on(&chain, &mut world, day)?;
    let alice = world.alice;
    let coin = paid(&chain, &mut world, alice, &[1_000_000, 250_000])?;
    assert!(deposits(&chain).is_empty(), "nothing is credited yet");
    let height = btcrelay::Wrapper::push(&chain).getState().get()?.height - 1;

    let when = day + 1_000;
    at(&chain, when);
    coin.deposit(&chain, &world, 1)?;

    let (net, treasury_fee, bounty) = btc::deposit_split(250_000, 30, 4_000).unwrap();
    assert_eq!((net, treasury_fee, bounty), (249_250, 450, 300));
    // (What spending the deposit's coin will cost: one input at 2 sat.)
    let spend_cost = 210;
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
            "credited": net - spend_cost,
            "fee": 250_000 - net,
            "spend_cost": spend_cost,
            "bounty": bounty,
            "publisher": "publisher",
            "fee_bps": 30,
            "publisher_bps": 4_000,
            "height": height,
            "block": coin.block,
            "credited_at": when,
        })
    );
    assert_eq!(held(&chain, token, alice), net - spend_cost);
    assert_eq!(
        (
            held(&chain, token, world.treasury),
            held(&chain, token, world.publisher)
        ),
        (treasury_fee, bounty)
    );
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
    audit_holds(&chain);
    let rows = all_batch_rows(&chain);
    assert_eq!(rows, 17 + 17 + 6);

    // 548 DAYS AND MORE LATER it is proven: 32 rows go and no more. The
    // first batch whole (17), and of the second its signing links and its
    // signatures (15): its revision and ITS OWN ROW are left.
    let later = NOW as u64 + HISTORY_SECONDS + 10_000;
    at(&chain, later - 600);
    bitcoin_goes_on(&chain, &mut world, later - 600)?;
    at(&chain, later);
    third.complete(&chain, &world)?;
    assert_eq!(rows - all_batch_rows(&chain), 32);
    assert_eq!(batch_rows(&chain, made[0]), (0, 0, 0, 0));
    assert_eq!(batch_rows(&chain, made[1]), (0, 0, 1, 1));
    assert_eq!(batch_rows(&chain, made[2]), (2, 2, 1, 1));
    assert_eq!(request_ids(&chain), asked[2..], "its two requests went");
    audit_holds(&chain);
    // The reads answer of a batch whose rows are partly gone: it is being
    // cleaned up (its own row and the mark; the test after the next holds
    // that answer at every step).
    let being_cleaned =
        |id: u32| json!({"batch": batch_row(&chain, id).unwrap(), "cleaning": true});
    let (rows, _) = page(&chain, "/explorer/batches?status=1");
    assert_eq!(
        rows.iter()
            .map(|r| r["batch"]["id"].clone())
            .collect::<Vec<_>>(),
        [json!(made[2]), json!(made[1])]
    );
    assert_eq!(rows[1], being_cleaned(made[1]));

    // `clean`, a row at a time: the nine receipts first (deposits come
    // before batches), then the second batch's revision, and its own row last.
    let nobody = world.treasury;
    assert_eq!(clean(&chain, nobody, 9), 9);
    assert!(deposits(&chain).is_empty());
    assert_eq!(batch_rows(&chain, made[1]), (0, 0, 1, 1));
    assert_eq!(clean(&chain, nobody, 1), 1);
    assert_eq!(batch_rows(&chain, made[1]), (0, 0, 0, 1));
    // (Its own row alone: listed and opened as before, being cleaned up.)
    let (rows, _) = page(&chain, "/explorer/batches?status=1");
    assert_eq!(rows[1], being_cleaned(made[1]));
    assert_eq!(
        get(&chain, &format!("/explorer/batch?id={}", made[1])),
        (200, being_cleaned(made[1]))
    );
    assert_eq!(get(&chain, "/explorer/withdrawals").0, 200);
    // (`/snapshot` is no longer a read of the query service: the path is
    // answered as any path the app has nothing at.)
    for path in ["/snapshot", "/snapshot?owner=alice"] {
        let reply = chain.get(APP, path).unwrap();
        assert_eq!(
            (reply.status, String::from_utf8_lossy(&reply.body).as_ref()),
            (404, format!("The resource '{path}' was not found").as_str())
        );
    }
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
    assert_eq!(clean(&chain, nobody, 1_000), 64);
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

// ---- a batch that is being cleaned up, as the reads answer it ---------------

/// `/explorer/batch?id=`: the status and what is answered.
fn batch_detail(chain: &Chain, id: u32) -> (u16, Value) {
    get(chain, &format!("/explorer/batch?id={id}"))
}
/// The batch `id` as `/explorer/batches` lists it among the settled ones,
/// if it does.
fn batch_listed(chain: &Chain, id: u32) -> Option<Value> {
    page(chain, "/explorer/batches?status=1&limit=10")
        .0
        .into_iter()
        .find(|row| row["batch"]["id"] == json!(id))
}
/// The `batch` of the request `id`'s row of `/explorer/withdrawals`, if the
/// request is listed.
fn batch_of_request(chain: &Chain, id: u64) -> Option<Value> {
    page(chain, "/explorer/withdrawals")
        .0
        .into_iter()
        .find(|row| row["withdrawal"]["id"] == json!(id))
        .map(|row| row["batch"].clone())
}
/// THE BATCH `id` IS ANSWERED AS BEING CLEANED UP: its own row and the mark,
/// and nothing else (no transaction, no signing figure, no input), by the
/// detail and by the list of batches; and, where `paid` names a request of it
/// whose row is still there, as that request's `batch` in the list of
/// requests.
fn answered_as_being_cleaned(chain: &Chain, id: u32, paid: Option<u64>) {
    let row = batch_row(chain, id).expect("the batch's own row is there");
    let marked = json!({"batch": row, "cleaning": true});
    assert_eq!(batch_detail(chain, id), (200, marked.clone()), "detail");
    assert_eq!(batch_listed(chain, id), Some(marked.clone()), "the list");
    if let Some(paid) = paid {
        assert!(request(chain, paid).is_some(), "request {paid} is there");
        assert_eq!(batch_of_request(chain, paid), Some(marked), "its request");
    }
}
/// The batch `id` is answered whole, as one that is not expired is: the
/// detail is `whole` to the letter, with every signer's figures (`inputs`
/// asked for, signed, gathered), and no mark; the lists say `summary`.
fn answered_whole(
    chain: &Chain,
    id: u32,
    paid: u64,
    inputs: u64,
    whole: &(u16, Value),
    summary: &Value,
) {
    let detail = batch_detail(chain, id);
    assert_eq!(&detail, whole);
    assert_eq!(detail.0, 200);
    assert!(detail.1.get("cleaning").is_none(), "{}", detail.1);
    assert_eq!(detail.1["transaction"]["input_count"], json!(inputs));
    let providers = detail.1["providers"].as_array().expect("providers");
    assert_eq!(providers.len(), 3);
    for p in providers {
        assert_eq!(
            (&p["requested"], &p["signed"], &p["total"], &p["gathered"]),
            (&json!(inputs), &json!(inputs), &json!(inputs), &json!(true)),
            "{p}"
        );
    }
    assert!(summary.get("cleaning").is_none(), "{summary}");
    assert!(!summary["transaction"].is_null(), "{summary}");
    assert_eq!(batch_listed(chain, id).as_ref(), Some(summary));
    assert_eq!(batch_of_request(chain, paid).as_ref(), Some(summary));
}

/// A SETTLED BATCH PAST ITS 548 DAYS IS ANSWERED AS BEING CLEANED UP, FROM
/// THE SECOND IT EXPIRES, whether or not a row of it has gone: nothing
/// records that its clean-up began, and from that second any action may
/// remove its rows. The detail and both lists answer its own row with
/// `cleaning: true`, and no figure of its signing; "Unknown batch" is a batch
/// whose own row is gone, and no other.
///
/// Two batches of 17 rows are followed here. Of the one, a newly settled
/// batch removes the signing links and the signatures while its request's row
/// stays (the request is still listed, with the batch marked); `clean` then
/// takes the rest a row at a time. The other is taken by `clean` alone, a row
/// at a time from its first to its last. (`clean` removes an expired request
/// before a row of any batch, so only the first shows a request's `batch`
/// while rows of the batch are gone.)
///
/// The faults this catches: a batch whose rows are partly gone answered
/// "Unknown batch", or with zeros for signatures that were all there, or
/// listed with no transaction and no word why; a batch marked a second
/// before it expires, or not marked in the second it does; the mark
/// depending on which of its rows are left; an outstanding batch marked.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn a_settled_batch_past_its_548_days_is_answered_as_being_cleaned_until_its_own_row_goes(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    set_up(&chain, &world)?;
    let alice = world.alice;
    let nobody = world.treasury;
    let coin = paid(&chain, &mut world, alice, &[100_000; 13])?;
    for vout in 0..13 {
        coin.deposit(&chain, &world, vout)?;
    }
    // Two requests cancelled first: the finished requests a newly settled
    // batch removes, in place of the batches' own.
    let mut taken_back = vec![];
    for n in 0..2 {
        taken_back.push(cancelled(&chain, &world, alice, 20_000 + n)?);
    }
    // Three batches of four inputs each.
    let mut asked = vec![];
    let mut made = vec![];
    for _ in 0..3 {
        asked.push(withdraw(&chain, &world, alice, 350_000)?);
        made.push(batch(&chain, &world)?);
    }
    let (first, second, third) = (made[0], made[1], made[2]);
    // The first two are signed by all three and settled: 17 rows each.
    for n in 0..2 {
        let payment = signed(&chain, &world, made[n], &[0, 1, 2])?;
        assert_eq!(payment.input.len(), 4);
        let proof = confirmed(&chain, &mut world, &payment)?;
        proof.complete(&chain, &world)?;
        assert_eq!(batch_rows(&chain, made[n]), (12, 3, 1, 1));
    }
    // The third is signed by all three and paid on Bitcoin, to be proven later.
    let payment = signed(&chain, &world, third, &[0, 1, 2])?;
    let proof = confirmed(&chain, &mut world, &payment)?;
    // What is answered of the second today, settled and not expired.
    let whole = batch_detail(&chain, second);
    let summary = batch_listed(&chain, second).expect("listed");
    answered_whole(&chain, second, asked[1], 4, &whole, &summary);

    // ONE SECOND BEFORE THE SECOND BATCH EXPIRES it is answered whole, as it
    // was. The first, settled before it, expired some seconds ago: it is
    // being cleaned, THOUGH NO ROW OF IT HAS GONE.
    let expires = batch_row(&chain, second).unwrap().settled + HISTORY_SECONDS;
    assert!(batch_row(&chain, first).unwrap().settled + HISTORY_SECONDS < expires);
    at(&chain, expires - 600);
    bitcoin_goes_on(&chain, &mut world, expires - 600)?;
    at(&chain, expires - 1);
    answered_whole(&chain, second, asked[1], 4, &whole, &summary);
    assert_eq!(batch_rows(&chain, first), (12, 3, 1, 1));
    answered_as_being_cleaned(&chain, first, Some(asked[0]));

    // IN THE SECOND IT EXPIRES it is being cleaned, every row of it there.
    at(&chain, expires);
    assert_eq!(batch_rows(&chain, second), (12, 3, 1, 1));
    answered_as_being_cleaned(&chain, second, Some(asked[1]));
    // AN OUTSTANDING BATCH IS NEVER BEING CLEANED, however long ago it was
    // made: the third, made more than 548 days ago, is answered whole.
    let outstanding = batch_row(&chain, third).unwrap();
    assert_eq!((outstanding.status, outstanding.settled), (0, 0));
    assert!(outstanding.created + HISTORY_SECONDS < expires);
    let detail = batch_detail(&chain, third);
    assert_eq!(detail.0, 200);
    assert!(detail.1.get("cleaning").is_none(), "{}", detail.1);
    assert_eq!(detail.1["transaction"]["input_count"], json!(4));
    let (rows, _) = page(&chain, "/explorer/batches");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["batch"], json!(outstanding));
    assert!(rows[0].get("cleaning").is_none(), "{}", rows[0]);
    assert_eq!(rows[0]["transaction"], detail.1["transaction"]);
    assert_eq!(batch_of_request(&chain, asked[2]).as_ref(), Some(&rows[0]));

    // THE THIRD IS SETTLED in that second, and removes 32 rows: the first
    // batch whole, and of the second its signing links and its signatures.
    // The two requests it removes are the cancelled ones: the batches' own
    // requests stay.
    proof.complete(&chain, &world)?;
    assert_eq!(batch_rows(&chain, first), (0, 0, 0, 0));
    assert_eq!(batch_rows(&chain, second), (0, 0, 1, 1));
    assert_eq!(request_ids(&chain), asked);
    // The second, its transaction still there and none of its signing: being
    // cleaned, by the detail, the list, and its request's row.
    answered_as_being_cleaned(&chain, second, Some(asked[1]));
    // The first is gone: unknown, not listed, and its request has no batch.
    let unknown = (400, json!({"error": "Unknown batch"}));
    assert_eq!(batch_detail(&chain, first), unknown);
    assert_eq!(batch_listed(&chain, first), None);
    assert_eq!(batch_of_request(&chain, asked[0]), Some(Value::Null));
    // The third, newly settled, is answered whole.
    let third_whole = batch_detail(&chain, third);
    let third_summary = batch_listed(&chain, third).expect("listed");
    answered_whole(&chain, third, asked[2], 4, &third_whole, &third_summary);

    // `clean`, A ROW AT A TIME. The 13 receipts go first, then the first
    // batch's request: the second is answered the same after each.
    for left in (0..13).rev() {
        assert_eq!(clean(&chain, nobody, 1), 1);
        assert_eq!(deposits(&chain).len(), left);
        answered_as_being_cleaned(&chain, second, Some(asked[1]));
    }
    assert_eq!(clean(&chain, nobody, 1), 1);
    assert_eq!(request_ids(&chain), asked[1..]);
    answered_as_being_cleaned(&chain, second, Some(asked[1]));
    // Its own request goes: no longer listed, and the batch as before.
    assert_eq!(clean(&chain, nobody, 1), 1);
    assert_eq!(request_ids(&chain), asked[2..]);
    assert_eq!(batch_of_request(&chain, asked[1]), None);
    answered_as_being_cleaned(&chain, second, None);
    // Its transaction (its one revision) goes: its own row alone.
    assert_eq!(clean(&chain, nobody, 1), 1);
    assert_eq!(batch_rows(&chain, second), (0, 0, 0, 1));
    answered_as_being_cleaned(&chain, second, None);
    // ITS OWN ROW GOES: unknown, and not listed.
    assert_eq!(clean(&chain, nobody, 1), 1);
    assert_eq!(batch_rows(&chain, second), (0, 0, 0, 0));
    assert_eq!(batch_detail(&chain, second), unknown);
    assert_eq!(batch_listed(&chain, second), None);
    assert_eq!(clean(&chain, nobody, 64), 0, "nothing else is expired");
    answered_whole(&chain, third, asked[2], 4, &third_whole, &third_summary);

    // THE THIRD, BY `clean` ALONE. (A read is answered at the second of the
    // block being built, the one the action pushed next runs in.) One second
    // before it expires it is answered whole, and the `clean` of that second
    // removes nothing.
    let expires = batch_row(&chain, third).unwrap().settled + HISTORY_SECONDS;
    at(&chain, expires - 1);
    answered_whole(&chain, third, asked[2], 4, &third_whole, &third_summary);
    assert_eq!(clean(&chain, nobody, 64), 0);
    // The block after that one is the second it expires: it is being
    // cleaned, every row there,
    assert_eq!(batch_rows(&chain, third), (12, 3, 1, 1));
    answered_as_being_cleaned(&chain, third, Some(asked[2]));
    // and the `clean` of that second removes. Its request goes first, then
    // its 16 other rows, one at a time: twelve signing links, three
    // signatures, its revision. After each it is being cleaned, with its own
    // row, and never unknown.
    assert_eq!(clean(&chain, nobody, 1), 1);
    assert!(requests(&chain).is_empty());
    assert_eq!(batch_of_request(&chain, asked[2]), None);
    answered_as_being_cleaned(&chain, third, None);
    for left in (0..16usize).rev() {
        assert_eq!(clean(&chain, nobody, 1), 1);
        let (links, signatures, revisions, own) = batch_rows(&chain, third);
        assert_eq!((links + signatures + revisions, own), (left, 1));
        answered_as_being_cleaned(&chain, third, None);
    }
    // Its own row, the last: unknown, and not listed.
    assert_eq!(clean(&chain, nobody, 1), 1);
    assert_eq!(batch_rows(&chain, third), (0, 0, 0, 0));
    assert_eq!(batch_detail(&chain, third), unknown);
    assert_eq!(batch_listed(&chain, third), None);
    assert_eq!(
        page(&chain, "/explorer/batches?status=all").0,
        [] as [Value; 0]
    );
    assert_eq!(clean(&chain, nobody, 64), 0);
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
    let waiting = withdraw(&chain, &world, alice, 50_000)?;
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
            &json!(50_000),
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
/// its states a chain can bring about (queued, in a batch, waiting for the
/// reserve), by either form of the read; a request that finishes not
/// answered from then on.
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
    let waiting = withdraw(&chain, &world, alice, 200_000)?;
    let made = batch(&chain, &world)?;
    assert_eq!(
        Wrapper::push_from(&chain, world.publisher)
            .makeBatch()
            .get()?,
        0
    );
    let older = withdraw(&chain, &world, alice, 20_000)?;
    let queued = withdraw(&chain, &world, alice, 20_000)?;
    assert_eq!(
        [in_batch, waiting, older, queued, taken_back]
            .map(|id| request(&chain, id).unwrap().status),
        [
            status::IN_BATCH,
            status::WAITING_FOR_RESERVE,
            status::QUEUED,
            status::QUEUED,
            status::CANCELLED
        ]
    );
    let row = |id: u64| retired(&request(&chain, id).expect("the request"));
    let finished = |path: &str| {
        // (Read a row at a time, so that every row is at a page's end once.)
        every_page(&chain, path, 1).0
    };

    // FOUR OPEN, SOME IN EACH STATE, AND ONE CANCELLED: the cancelled one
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
    // the two queued ones are cancelled, the newer first,
    Wrapper::push_from(&chain, alice).cancel(queued).get()?;
    Wrapper::push_from(&chain, alice).cancel(older).get()?;
    assert_eq!(
        finished("/explorer/retired?owner=alice&"),
        [row(older), row(queued), row(in_batch), row(taken_back)]
    );
    // (of everybody's: the same, last finished first: the older of the two
    // was asked before the other and cancelled after it)
    assert_eq!(
        finished("/explorer/retired?"),
        [row(older), row(queued), row(in_batch), row(taken_back)]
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

/// The faults this catches: a request in one of the open states a chain can
/// bring about (queued, in a batch, waiting for the reserve) taken for
/// finished, and so not shown to its owner; a finished one (paid,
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
    let waiting = withdraw(&chain, &world, alice, 200_000)?;
    // The oldest is put into a batch, which takes the large output; the
    // next cannot be paid by what is left.
    let made = batch(&chain, &world)?;
    assert_eq!(
        Wrapper::push_from(&chain, world.publisher)
            .makeBatch()
            .get()?,
        0
    );
    let older = withdraw(&chain, &world, alice, 20_000)?;
    let queued = withdraw(&chain, &world, alice, 20_000)?;
    // (Another account, with a request of its own.)
    let bobs = paid(&chain, &mut world, bob, &[1_000_000])?;
    bobs.deposit(&chain, &world, 0)?;
    let of_bob = withdraw(&chain, &world, bob, 15_000)?;
    assert_eq!(
        [in_batch, waiting, older, queued, taken_back]
            .map(|id| request(&chain, id).unwrap().status),
        [
            status::IN_BATCH,
            status::WAITING_FOR_RESERVE,
            status::QUEUED,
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
            (older, status::QUEUED),
            (waiting, status::WAITING_FOR_RESERVE),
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
                (older, status::QUEUED),
                (waiting, status::WAITING_FOR_RESERVE),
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
            (older, status::QUEUED),
            (waiting, status::WAITING_FOR_RESERVE)
        ]
    );
    // CANCELLED, the newer of the two queued ones first: each leaves.
    Wrapper::push_from(&chain, alice).cancel(queued).get()?;
    Wrapper::push_from(&chain, alice).cancel(older).get()?;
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
                (older, status::CANCELLED),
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
/// How many times each `complete` is run, each on a copy of the same chain.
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
    /// billed (`Billed::cpu_ns`): what the chain's limit is held against.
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
    /// What is left of the batch that is watched: its signing links, its
    /// signatures, its revisions, its own row.
    left: (usize, usize, usize, usize),
}

/// On a copy of `base`: the chain's clock goes to `when`, Bitcoin with it,
/// and the publisher proves `proof` (`complete`), measured. `watched`: the
/// batch whose rows are counted afterwards.
fn complete_measured(
    base: &Chain,
    world: &World,
    proof: &Proven,
    when: u64,
    watched: u32,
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
        left: batch_rows(&chain, watched),
    })
}

/// A BATCH AT THE BRIDGE'S CEILINGS: the most inputs it spends (the policy's
/// `max_inputs`), the most requests it pays (the policy's `batch_size`), and
/// the most times its fee is raised (`bump`: "Fee revision limit").
const HEAVY_INPUTS: u32 = 64;
const HEAVY_PAID: u32 = 32;
const HEAVY_BUMPS: u32 = 8;
/// What each output a heavy batch spends is worth, and what each request it
/// pays asks for: 32 requests are 63,008,000, more than 63 outputs hold, and
/// 64 outputs (64,000,000) pay that, the dust, and the fee of 64 inputs and
/// 33 outputs (7,766 virtual bytes) at every rate up to 12. Outputs of this
/// size, so that the deposits themselves hold what the requests lock: 64 of
/// them are credited 63,346,560 (the bridge's 1% and each coin's own cost
/// are taken off) and the 32 requests lock 63,331,200 (each its amount, a
/// fee allowance of 10,000 and the service fee).
const HEAVY_OUTPUT: u64 = 1_000_000;
const HEAVY_AMOUNT: u64 = 1_969_000;

/// The three signers are each asked for their signature of every input of
/// `batch`'s revision `rev`: 16 inputs a call, the most `requestSigs` takes.
fn links_asked(chain: &Chain, world: &World, batch: u32, rev: u32) -> Result<(), Error> {
    for signer in 0..3 {
        for _ in 0..HEAVY_INPUTS.div_ceil(16) {
            Wrapper::push_from(chain, world.publisher)
                .requestSigs(batch, rev, signer, 16)
                .get()?;
        }
    }
    Ok(())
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
/// The first `signers` of the three sign `batch`'s revision `rev`, whose
/// links were asked for: each publishes its signature of every input, as its
/// daemon does (one transaction for all of a signer's), and the bridge
/// gathers them. With two the revision's transaction is whole.
fn revision_signed(
    chain: &Chain,
    world: &World,
    batch: u32,
    rev: u32,
    signers: u8,
) -> Result<(), Error> {
    // (A signature is taken once the blocks that fixed the revision and
    // asked for it are final.)
    chain.start_block();
    chain.start_block();
    for signer in 0..signers {
        let provider = world.providers[signer as usize];
        let published = chain
            .open::<_, SigningLinkTable>()
            .get_index_pk()
            .range((batch, rev, signer, 0)..=(batch, rev, signer, u32::MAX))
            .map(|link| {
                let asked = chain
                    .open::<_, signing::HashRequestTable>()
                    .get_index_pk()
                    .get(&link.request)
                    .expect("the signing request");
                let signature =
                    signing_core::sign(&seed(signer as usize), asked.key, &asked.path, &asked.hash)
                        .unwrap();
                signing::Wrapper::pack_from(provider).publishSig(link.request, signature)
            })
            .collect::<Vec<_>>();
        assert_eq!(published.len(), HEAVY_INPUTS as usize);
        push_together(chain, published)?;
        Wrapper::push_from(chain, world.publisher)
            .gather(batch, rev, signer)
            .get()?;
    }
    Ok(())
}

/// BUILDS `batches` OUTSTANDING BATCHES AT THE BRIDGE'S CEILINGS, by the
/// bridge's own actions: each spends 64 outputs (`HEAVY_INPUTS`) and pays 32
/// requests of Alice's (`HEAVY_PAID`), each has its fee raised `bumps` times
/// (at most 8, 300 seconds apart, the rate one more each time), and of each
/// of its revisions every signing link is asked for before the next (the
/// three signers, 16 inputs a call): `bumps` + 1 revisions and 192 links
/// each. `signers(batch, revision)` says how many of the three sign that
/// revision before the fee is raised again (`revision_signed`). The batches
/// are numbered 1 to `batches`; each spends the 64 outputs of one of the
/// Bitcoin transactions made here.
///
/// WHAT IT NEEDS: a chain that `world` and `set_up` just made, with the
/// policy's `batch_size` set to `HEAVY_PAID` before `set_up` (and its
/// `max_inputs` 64, as `world` has it), and no output, request or batch on
/// it yet. At most 16 batches (`makeBatch`: "Open batch limit"). It moves the
/// chain's clock 300 seconds on for each raise, and Bitcoin with it.
fn heavy_batches(
    chain: &Chain,
    world: &mut World,
    batches: u32,
    bumps: u32,
    signers: impl Fn(u32, u32) -> u8,
) -> Result<(), Error> {
    assert_eq!(
        (world.policy.batch_size, world.policy.max_inputs),
        (HEAVY_PAID, HEAVY_INPUTS)
    );
    let alice = world.alice;
    let first_rate = world.policy.fee_rate;
    assert!(first_rate + bumps as u64 <= world.policy.max_fee_rate);
    // For each batch one Bitcoin transaction of 64 outputs, each proven as
    // a deposit. A batch is paid from the largest coins, and among equal
    // ones in the order of their outpoints: so each batch spends the 64
    // outputs of one of these transactions, and the bridge holds no other
    // coin while they are made (a larger one would pay in their place).
    // What Alice is credited for them is what the requests lock
    // (`HEAVY_OUTPUT`).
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
    }
    for _ in 0..batches * HEAVY_PAID {
        withdraw(chain, world, alice, HEAVY_AMOUNT)?;
    }
    for n in 1..=batches {
        let made = batch(chain, world)?;
        assert_eq!(made, n);
        assert_eq!(inputs_of(chain, made, 0), HEAVY_INPUTS as usize);
        assert_eq!(
            batch_row(chain, made).unwrap().requests.len(),
            HEAVY_PAID as usize
        );
    }
    for rev in 0..=bumps {
        for batch in 1..=batches {
            links_asked(chain, world, batch, rev)?;
            let signing = signers(batch, rev);
            if signing > 0 {
                revision_signed(chain, world, batch, rev, signing)?;
            }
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
    }
    Ok(())
}

/// THE WORST `complete`, HELD: one that settles a batch at the bridge's
/// ceilings (64 inputs, 32 requests paid) while its clean-up has the most to
/// remove that the rules give it: 64 expired requests (2 for each request
/// paid) and 32 rows of an expired batch, THE HEAVIEST 32 A BATCH HAS.
///
/// WHICH 32 ROWS. The clean-up takes a batch's rows in one order: its
/// signing links, its signatures, its revisions, its own row; 32 rows a
/// step, of at most two batches, the next batch beginning with its links
/// again. A batch at the ceilings, raised 8 times and signed by all three at
/// every revision, has 1,728 links (five numbers each), 27 signature rows
/// (64 signatures: about 9,200 characters each), 9 revisions (the plan,
/// about 20,400 characters, and the whole signed transaction, about 39,700:
/// about 60,600 each) and its own row. A step is 32 rows that follow one
/// another in that order, so none holds more bytes than THE 9 REVISIONS
/// WITH THE 23 SIGNATURE ROWS BEFORE THEM: every other step has fewer
/// revisions, or links (or the batch's own row) in place of signature rows.
/// That step is reached here as a chain would reach it: `clean` first takes
/// what is before it (the receipts, the batch's own requests, its 1,728
/// links and 4 of its signature rows).
///
/// It is measured beside two others on the same chain, each `SAMPLES` times
/// on a copy of it (`Chain::fork`): the `complete` of the same batch that
/// removes the 64 requests and 32 SIGNING LINKS (the step a batch's clean-up
/// begins with, and the one most steps are), and the same `complete` where
/// NOTHING is expired. The figures are printed in lines that begin
/// `MEASURED` (`cargo psibase test -p btcbridge the_worst_complete`).
///
/// WHAT IS HELD, (a), THE FIGURES THAT DO NOT MOVE from run to run, exactly:
/// the rows that go; the billed bytes the transaction adds and removes, and
/// of those removed how many go to the pool of freed bytes (billing is
/// turned on once the rows are there, so whoever completes is a stranger to
/// them: nothing of what it removes is its own, and it is paid nothing for
/// it); the transaction's size and what that and the disk cost, in the
/// billing token's smallest unit at a new chain's prices. They are the
/// node's count of the rows this test writes and move when a row of the
/// bridge, of the token service or of the billing service changes its
/// shape: they are then to be read again from the `MEASURED` lines.
///
/// (b), THE TIME, AS A SHARE OF THE CHAIN'S OWN LIMIT. A transaction's CPU
/// limit is set by the billing service when it names who pays
/// (`virtual-server`: `setBillableAcc`, `cpu_limit`): what the payer's fuel
/// affords, and at most what a block holds, the billing service's
/// `NetworkSpecs.cpu_ns`. THAT FIGURE IS READ FROM THE CHAIN here (its query
/// `getNetworkSpecs { cpuNs }`): 196,000,000 ns on a new chain. (With
/// billing off it sets none, by its code: `setCpuLimit(None)`.) Held: of the
/// worst `complete`, THE MEDIAN OF ITS 7 RUNS IS UNDER HALF THE LIMIT
/// (98 ms), both the time billed for the transaction (what the limit is
/// held against) and the action's own time in the trace.
///
/// MEASURED on the machine this was written on, under a load of 12 to 15,
/// in two runs of the test: billed 9.7 to 17.5 ms, the medians 11.2 and
/// 12.5 ms, which is 5.7% and 6.4% of the limit; the action's own time 9.4
/// to 16.8 ms, the medians 10.8 and 12.1 ms. Beside it, the medians billed:
/// 6.0 and 11.4 ms where 32 links go, 5.2 and 6.6 ms where nothing does.
/// (Under that load one run's times spread by a factor of two; the least of
/// the 7 is the steadier figure: 9.7 and 11.5 ms, 5.9 and 6.6 ms, 4.7 and
/// 5.0 ms. By those the heaviest step takes 5 to 7 ms more than none, and
/// the links' step 1 to 2 ms.) THE ROOM: half the limit is 7.8 times the
/// larger median and 5.6 times the slowest single run: a machine several
/// times slower still passes.
///
/// IF (b) FAILS, the figures of (a) say which it is. Where they still hold,
/// the same work took eight times as long: a much slower machine, or a
/// slower node (read the `MEASURED` lines before changing the share). Where
/// they moved, `complete` does more than it did. Past the whole limit the
/// worst `complete` could not be run at all, and a batch at the ceilings
/// would not be settled while expired rows are there.
///
/// The faults this catches: a `complete` that removes more rows than its
/// bounds say (it is paid by whoever completes), or fewer while more are
/// expired; a clean-up that costs whoever completes for bytes it frees; a
/// `complete` whose worst case grows towards what a block holds.
#[psibase::test_case(packages(
    "BtcBridge",
    "BtcRelay",
    "Signing",
    "VirtualServer",
    "StagedTx",
    "Tokens"
))]
fn the_worst_complete_removes_96_rows_the_heaviest_a_batch_has_and_its_cost_is_held(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    // (The policy's batch size as it is on a network: 32.)
    world.policy.batch_size = HEAVY_PAID;
    set_up(&chain, &world)?;
    let alice = world.alice;
    // TWO BATCHES AT THE CEILINGS, each raised 8 times, every link of every
    // revision asked for. The first, `old`, is signed by all three at every
    // revision: the most rows, and the largest, a batch can have. The second,
    // `paying`, is signed by two at its last revision: it is the one whose
    // `complete` is measured.
    let (old, paying) = (1, 2);
    heavy_batches(&chain, &mut world, 2, HEAVY_BUMPS, |batch, rev| {
        match (batch, rev) {
            (1, _) => 3,
            (_, HEAVY_BUMPS) => 2,
            _ => 0,
        }
    })?;
    assert_eq!(batch_rows(&chain, old), (1728, 27, 9, 1));
    assert_eq!(batch_rows(&chain, paying), (1728, 2, 9, 1));
    // One deposit more, now that the two batches have their coins (the
    // bridge's largest coin pays, and this one is larger than theirs): what
    // Alice asks for further down, and the coin that pays it.
    let rest = paid(&chain, &mut world, alice, &[10_000_000])?;
    rest.deposit(&chain, &world, 0)?;
    // (What makes its last rows the heaviest: every revision is larger than
    // every signature row, and a signature row than a link's five numbers.)
    let lightest_revision = chain
        .open::<_, RevisionTable>()
        .get_index_pk()
        .range((old, 0)..=(old, u32::MAX))
        .map(|r| r.plan.len() + r.policy.len() + r.raw.len())
        .min()
        .unwrap();
    let signature_rows: Vec<usize> = chain
        .open::<_, SignatureTable>()
        .get_index_pk()
        .range((old, 0, 0)..=(old, u32::MAX, u8::MAX))
        .map(|s| s.signatures.iter().map(String::len).sum())
        .collect();
    println!(
        "MEASURED a batch at the ceilings: its lightest revision {lightest_revision} characters; its signature rows {} to {}",
        signature_rows.iter().min().unwrap(),
        signature_rows.iter().max().unwrap()
    );
    assert!(lightest_revision > 59_000);
    assert!(signature_rows
        .iter()
        .all(|row| (9_000..10_000).contains(row)));
    // The whole transaction of a batch's last revision, as Bitcoin gets it.
    let whole = |batch: u32| -> Transaction {
        let revision = chain
            .open::<_, RevisionTable>()
            .get_index_pk()
            .get(&(batch, HEAVY_BUMPS))
            .unwrap();
        btc::decode(&revision.raw, 400_000).unwrap()
    };
    // THE OLD ONE IS SETTLED: all its rows stay, history from here on.
    let payment = whole(old);
    assert_eq!((payment.input.len(), payment.output.len()), (64, 33));
    let proof = confirmed(&chain, &mut world, &payment)?;
    proof.complete(&chain, &world)?;
    let settled = batch_row(&chain, old).unwrap().settled;
    assert_eq!(batch_rows(&chain, old), (1728, 27, 9, 1));

    // LATER, 64 MORE REQUESTS ARE PAID, by two small batches: the 64
    // finished requests the measured `complete` removes. (Paid, not
    // cancelled: a paid request's row is the larger, it names its
    // transaction. Later than the old batch: `clean` can take that batch's
    // links while these are not expired yet.)
    at(&chain, settled + 10_000);
    bitcoin_goes_on(&chain, &mut world, settled + 10_000)?;
    for _ in 0..2 {
        for n in 0..32 {
            withdraw(&chain, &world, alice, 20_000 + n)?;
        }
        let made = batch(&chain, &world)?;
        let payment = signed(&chain, &world, made, &[0, 1])?;
        let proof = confirmed(&chain, &mut world, &payment)?;
        proof.complete(&chain, &world)?;
    }
    // THE PAYING BATCH is paid on Bitcoin, and not proven to the bridge yet.
    let payment = whole(paying);
    assert_eq!((payment.input.len(), payment.output.len()), (64, 33));
    let proof = confirmed(&chain, &mut world, &payment)?;
    assert_eq!((deposits(&chain).len(), requests(&chain).len()), (129, 128));
    audit_holds(&chain);
    let last_finished = requests(&chain).iter().map(|r| r.finished).max().unwrap();

    billing_on(&chain, world.publisher);
    // THE CHAIN'S LIMIT for a transaction's time: what a block holds.
    let specs: Value = chain
        .graphql(Billing::SERVICE, "query { getNetworkSpecs { cpuNs } }")
        .unwrap();
    let limit_ns = number(&specs["data"]["getNetworkSpecs"]["cpuNs"])
        .unwrap_or_else(|| panic!("the billing service's network specs: {specs}"));
    assert_eq!(limit_ns, 196_000_000);
    let share_ns = (limit_ns / 2) as i64;

    // The chain as it is, kept: nothing of the old batch has gone.
    let uncleaned = chain.fork();
    // 548 DAYS AFTER THE OLD BATCH WAS SETTLED, `clean` takes what is before
    // its heaviest rows: 129 receipts, its 32 requests, its 1,728 signing
    // links and 4 of its 27 signature rows (1,893 rows: 29 calls of 64, and
    // 37). The 64 requests paid later are not expired yet.
    at(&chain, settled + HISTORY_SECONDS);
    for _ in 0..29 {
        assert_eq!(clean(&chain, world.publisher, 64), 64);
    }
    assert_eq!(clean(&chain, world.publisher, 37), 37);
    assert_eq!(batch_rows(&chain, old), (0, 23, 9, 1));
    assert_eq!((deposits(&chain).len(), requests(&chain).len()), (0, 96));

    // 548 days after everything that is finished here: all of it expired.
    let expired = last_finished + HISTORY_SECONDS + 100_000;
    // 548 days less a day after the first of it: nothing expired.
    let not_yet = NOW as u64 + HISTORY_SECONDS - 86_400;
    let (mut heaviest, mut links, mut plain) = (vec![], vec![], vec![]);
    for _ in 0..SAMPLES {
        heaviest.push(complete_measured(&chain, &world, &proof, expired, old)?);
        links.push(complete_measured(&uncleaned, &world, &proof, expired, old)?);
        plain.push(complete_measured(&uncleaned, &world, &proof, not_yet, old)?);
    }
    let median = |samples: &[Sample], f: fn(&Sample) -> i64| {
        let mut all: Vec<i64> = samples.iter().map(f).collect();
        all.sort();
        all[all.len() / 2]
    };
    for (name, samples) in [
        ("that removes 23 signature rows and 9 revisions", &heaviest),
        ("that removes 32 signing links", &links),
        ("with nothing to remove", &plain),
    ] {
        for s in samples.iter() {
            println!("MEASURED complete of 32 requests {name}: {s:?}");
        }
        let least = |f: fn(&Sample) -> i64| samples.iter().map(f).min().unwrap();
        println!(
            "MEASURED complete of 32 requests {name}, {SAMPLES} runs: the action's time ns least {} median {}; billed time ns least {} median {}, of the chain's limit of {limit_ns} ns; cost least {} median {}",
            least(|s| s.action_ns),
            median(samples, |s| s.action_ns),
            least(|s| s.billed_ns as i64),
            median(samples, |s| s.billed_ns as i64),
            least(|s| s.cost),
            median(samples, |s| s.cost),
        );
    }

    // (a) WHAT DOES NOT MOVE, of every run. The rows that go, and what is
    // left of the old batch; the billed bytes removed, and of them those
    // that go to the pool.
    for (samples, gone, left, removed, pooled) in [
        // 64 requests, 23 signature rows and 9 revisions: its own row is left.
        (&heaviest, (64, 32), (0, 0, 0, 1), 896_324, 895_548),
        // 64 requests and 32 signing links.
        (&links, (64, 32), (1696, 27, 9, 1), 130_431, 129_655),
        // Nothing. (What it removes is what it rewrites: the bytes of
        // index entries written again at another key. By the node's count
        // of a stored row: of each of the 64 coins spent its entry by
        // status, 287, and its entry by value, 297; of each of the 32
        // requests three entries, 160; of the batch its two, 77.)
        (&plain, (0, 0), (1728, 27, 9, 1), 42_573, 41_797),
    ] {
        for s in samples.iter() {
            assert_eq!((s.requests_gone, s.batch_rows_gone), gone);
            assert_eq!(s.left, left);
            assert_eq!((s.disk_removed, s.disk_pooled), (removed, pooled));
            // Nothing removed is freed to whoever completes, in any of the
            // three; and what the transaction adds, its size and what the
            // two cost are the same in all three: THE CLEAN-UP COSTS WHOEVER
            // COMPLETES ITS TIME, and nothing else.
            assert_eq!(s.disk_freed, 0);
            assert_eq!((s.disk_added, s.disk_from_market), (70_129, 69_353));
            assert_eq!(s.disk_cost, 1_824_268);
            assert_eq!((s.net_bytes, s.net_cost), (39_931, 39_931));
            assert_eq!(s.cost, s.disk_cost + (s.net_cost + s.cpu_cost) as i64);
        }
    }
    // (b) THE TIME of the worst, the median of its runs: under half of what
    // the chain allows a transaction.
    let (billed_ns, action) = (
        median(&heaviest, |s| s.billed_ns as i64),
        median(&heaviest, |s| s.action_ns),
    );
    assert!(
        billed_ns <= share_ns && action <= share_ns,
        "the worst complete: billed {billed_ns} ns, the action {action} ns; half the chain's limit is {share_ns} ns"
    );
    // (And what the time costs, the one part of a `complete`'s cost that
    // moves: at least 1 and at most 196, what the whole limit costs at a new
    // chain's price, beside 1,864,199 for its disk and its size.)
    for s in heaviest.iter().chain(&links).chain(&plain) {
        assert!((1..=196).contains(&s.cpu_cost), "{s:?}");
    }
    Ok(())
}

// ---- who pays for a request's row -------------------------------------------

/// THE BILLED BYTES OF THE REQUEST `id`: of its row, and of each of its four
/// index entries (by status, by owner, by the time it finished, by owner and
/// that time), each as the node counts a stored row (`psibase::storage_cost`
/// of its whole key and its value, read here from the chain's state at the
/// key a table writes it at: a key that is not there fails).
fn request_billed_bytes(chain: &Chain, id: u64) -> (u64, Vec<u64>) {
    use psibase::{Table, TableRecord};
    let row = request(chain, id).expect("the request");
    let table = psibase::psio::to_key(&(APP, RequestTable::TABLE_INDEX));
    let stored = |index: u8, key: &psibase::RawKey| {
        let mut whole = table.clone();
        whole.extend_from_slice(&psibase::psio::to_key(&index));
        whole.extend_from_slice(&psibase::psio::to_key(key));
        let value = chain
            .kv_get_bytes(psibase::DbId::Service, &whole)
            .unwrap_or_else(|| panic!("request {id}: nothing stored at its key {index}"));
        psibase::storage_cost(whole.len() as u64, value.len() as u64)
    };
    let entries = row.get_secondary_keys();
    assert_eq!(entries.len(), 4);
    (
        stored(0, &row.get_primary_key()),
        entries
            .iter()
            .enumerate()
            .map(|(n, key)| stored(n as u8 + 1, key))
            .collect(),
    )
}

/// WHO PAYS FOR A REQUEST'S ROW, AND WHAT A CANCEL GIVES BACK: NOTHING. With
/// billing on, the billing service's record of a transaction (`Billed`, told
/// to the account that sent its first action) says what the transaction did
/// to that account's disk, in billed bytes, and what it cost in the billing
/// token's smallest unit.
///
/// `withdraw` adds 917 billed bytes and removes none, ALL BILLED TO THE
/// ACCOUNT THAT ASKS. Of them the request's row is 328 and its four index
/// entries 213 (44, 53, 53 and 63); the other 376 are what the action wrote
/// beside them (by the code, the token service's rows for the transfer that
/// locks the funds: not looked at here). The account has no reserved disk:
/// all 917 are bought from the market, 24,121 at a new chain's price.
///
/// `cancel` adds 533 and removes 160. The row is rewritten in place, 5 bytes
/// larger; three of its entries move (by status, by the time it finished, by
/// owner and that time: 44 + 53 + 63 = 160 removed, and as many added at
/// their new keys); the other 368 added are again what the action wrote
/// beside them (the transfer back). The 160 removed are the account's own
/// and are used again at once; the 373 beyond them are bought, 9,812.
/// NOTHING IS FREED into the account's reserved disk, nothing goes to the
/// pool, nothing is paid back: after the cancel the account has paid for
/// 917 + 373 bytes, and the row is there, for 548 days.
///
/// The figures are the node's count of the rows this test writes (the same
/// in every run) and the billing service's price for them on a chain where
/// nobody has bought disk. They move when a row of the bridge or of the
/// token service changes its shape, and are then to be read again. The time
/// a transaction ran, and what that cost, is not held: it moves from run to
/// run.
///
/// The faults this catches: `cancel` removing the request's row (bytes come
/// back to whoever cancels, and the request is gone); the row's bytes billed
/// to another account than the one that asks, or to nobody.
#[psibase::test_case(packages(
    "BtcBridge",
    "BtcRelay",
    "Signing",
    "VirtualServer",
    "StagedTx",
    "Tokens"
))]
fn whoever_asks_is_billed_for_its_requests_row_and_a_cancel_gives_nothing_back(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    set_up(&chain, &world)?;
    let alice = world.alice;
    let coin = paid(&chain, &mut world, alice, &[1_000_000])?;
    coin.deposit(&chain, &world, 0)?;
    // (A request asked before anything is billed, and left open: what the
    // account's first request makes beside its row is there already.)
    let earlier = withdraw(&chain, &world, alice, 30_000)?;
    billing_on(&chain, alice);
    assert_eq!(billed(&chain, alice), [], "nothing billed to it yet");
    // The one record of the one transaction `who` sent since last asked.
    let record = |who: AccountNumber| {
        let records = billed(&chain, who);
        assert_eq!(records.len(), 1, "one transaction: {records:?}");
        records[0]
    };

    // IT ASKS: the row, and everything written with it, is billed to it.
    let id = withdraw(&chain, &world, alice, 50_000)?;
    let asked = record(alice);
    println!("MEASURED withdraw, billed to who asks: {asked:?}");
    assert_eq!(request(&chain, id).unwrap().status, status::QUEUED);
    assert_eq!((asked.disk_added, asked.disk_removed), (917, 0));
    // (Of the 917: the row, and its entries by status, by owner, by the
    // time it finished, by owner and that time.)
    assert_eq!(
        request_billed_bytes(&chain, id),
        (328, vec![44, 53, 53, 63])
    );
    assert_eq!((asked.disk_from_reserve, asked.disk_from_market), (0, 917));
    assert_eq!((asked.disk_curve, asked.disk_surge), (24_121, 0));
    assert_eq!(asked.disk_cost, 24_121);
    assert_eq!((asked.reserved, asked.paid), (0, 917));
    assert_eq!(
        asked.cost,
        asked.disk_cost + (asked.net_cost + asked.cpu_cost) as i64
    );

    // IT CANCELS: more is billed to it, and nothing comes back.
    Wrapper::push_from(&chain, alice).cancel(id).get()?;
    let back = record(alice);
    println!("MEASURED cancel, billed to who cancels: {back:?}");
    assert_eq!((back.disk_added, back.disk_removed), (533, 160));
    // (The row is 5 bytes larger, and its entries are as large as before.)
    assert_eq!(
        request_billed_bytes(&chain, id),
        (333, vec![44, 53, 53, 63])
    );
    assert_eq!((back.disk_from_reserve, back.disk_from_market), (0, 373));
    assert_eq!(
        (
            back.disk_freed,
            back.disk_pooled,
            back.disk_sold,
            back.disk_redeemed
        ),
        (0, 0, 0, 0),
        "nothing is freed, pooled, sold or redeemed"
    );
    assert_eq!((back.disk_curve, back.disk_surge), (9_812, 0));
    assert_eq!(back.disk_cost, 9_812);
    assert_eq!((back.reserved, back.paid), (0, 917 + 373));
    assert_eq!(
        back.cost,
        back.disk_cost + (back.net_cost + back.cpu_cost) as i64
    );
    // Its fuel fell by what the cancel cost, and by no less.
    assert_eq!(back.credit, asked.credit - back.cost as u64);
    // THE ROW IS STILL THERE, cancelled, and the earlier request is as it was.
    let row = request(&chain, id).expect("the cancelled request's row");
    assert_eq!(
        (row.status, row.cancelled_from),
        (status::CANCELLED, Some(status::QUEUED))
    );
    assert_ne!(row.finished, 0);
    assert_eq!(request_ids(&chain), [earlier, id]);
    Ok(())
}

/// What `batch`'s first transaction spends (each coin's value, in the
/// transaction's order), the miner's fee, and what each request is charged.
fn planned(chain: &Chain, batch: u32) -> (Vec<u64>, u64, Vec<u64>) {
    let plan: btc::Plan = serde_json::from_str(
        &chain
            .open::<_, RevisionTable>()
            .get_index_pk()
            .get(&(batch, 0))
            .unwrap()
            .plan,
    )
    .unwrap();
    (
        plan.inputs.iter().map(|i| i.value).collect(),
        plan.fee,
        plan.fees,
    )
}
/// WHAT THE COIN RULES GIVE, whenever the small coins came: the large coin
/// pays, eight of the small ones go along (1,030 virtual bytes at 2 sat for
/// the miners), and the request is charged what a payment from one coin
/// costs, 380: each coin taken brings the 210 its depositor paid.
fn the_large_coin_pays_and_eight_small_ones_go_along(chain: &Chain, batch: u32) {
    assert_eq!(
        planned(chain, batch),
        (
            [&[2_000_000][..], &[1_000; 8][..]].concat(),
            2_060,
            vec![380]
        )
    );
    audit_holds(chain);
}

/// THE CONTROL of the test after it: the bridge holds one large coin and,
/// in a LATER Bitcoin block, as many of the smallest deposits as a payment
/// may have inputs. A withdrawal the large coin can pay is taken, and its
/// batch is made.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn a_withdrawal_is_paid_by_the_large_coin_with_the_most_small_coins_after_it(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    set_up(&chain, &world)?;
    let alice = world.alice;
    let small = vec![world.policy.min_deposit; world.policy.max_inputs as usize];
    let large = paid(&chain, &mut world, alice, &[2_000_000])?;
    large.deposit(&chain, &world, 0)?;
    let crowd = paid(&chain, &mut world, alice, &small)?;
    for vout in 0..small.len() as u32 {
        crowd.deposit(&chain, &world, vout)?;
    }
    let asked = withdraw(&chain, &world, alice, 500_000)?;
    let made = batch(&chain, &world)?;
    assert_eq!(request(&chain, asked).unwrap().status, status::IN_BATCH);
    the_large_coin_pays_and_eight_small_ones_go_along(&chain, made);
    Ok(())
}

/// The faults this catches (gofractally/psibase#3167): THE BRIDGE PAYING
/// ONLY FROM ITS OLDEST COINS. The same coins as in the control, but the
/// small deposits are in the OLDER block: as many of the policy's smallest
/// deposit as a payment may have inputs (64 of 1,000 sat), and after them
/// one coin of 2,000,000. The large coin alone pays a withdrawal of
/// 500,000 four times over, so the withdrawal is taken and its batch is
/// made, whatever the small coins are worth together (64,000, less than
/// the withdrawal). A planner that tries only the oldest coins answers
/// that the bridge cannot pay.
///
/// RED ON HEAD at `0e63fb866d`: `withdraw` refuses the request with "The
/// bridge can pay at most 49390 sat to this address now, with a network
/// fee of 13610 sat", while the bridge holds 2,064,000 sat.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn a_withdrawal_the_large_coin_can_pay_is_paid_with_the_most_small_coins_before_it(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    set_up(&chain, &world)?;
    let alice = world.alice;
    let small = vec![world.policy.min_deposit; world.policy.max_inputs as usize];
    let crowd = paid(&chain, &mut world, alice, &small)?;
    for vout in 0..small.len() as u32 {
        crowd.deposit(&chain, &world, vout)?;
    }
    let large = paid(&chain, &mut world, alice, &[2_000_000])?;
    large.deposit(&chain, &world, 0)?;
    let asked = withdraw(&chain, &world, alice, 500_000)?;
    let made = batch(&chain, &world)?;
    assert_eq!(request(&chain, asked).unwrap().status, status::IN_BATCH);
    the_large_coin_pays_and_eight_small_ones_go_along(&chain, made);
    Ok(())
}

/// The values of the coins no batch has taken, smallest first.
fn free_coins(chain: &Chain) -> Vec<u64> {
    let mut values: Vec<u64> = chain
        .open::<_, UtxoTable>()
        .get_index_pk()
        .iter()
        .filter(|u| u.status == 0)
        .map(|u| u.value)
        .collect();
    values.sort();
    values
}

/// THE EIGHT SMALLEST COINS A BATCH IS OFFERED ARE THE SMALLEST WORTH
/// TAKING ALONG. A batch's change may be worth less than that (here the
/// policy's `dust` is 500, under the 840 that four inputs cost): such a
/// coin stays the bridge's, no batch takes it along, and it does not take
/// the place of a coin that is worth taking among the coins the service
/// reads for the planner. The bridge holds more large coins here than a
/// payment may have inputs (9), so the small ones reach the planner only as
/// "the smallest".
///
/// The fault this catches: the service reading the eight smallest free
/// coins of ANY value (`offered_coins`): the coin of 620 is one of them,
/// the planner is offered seven of the eight small deposits and takes seven
/// along.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn a_coin_not_worth_taking_along_hides_no_small_coin_from_a_batch(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    world.policy.dust = 500;
    world.policy.max_inputs = 9;
    set_up(&chain, &world)?;
    let alice = world.alice;
    // A CHANGE COIN OF 620: one deposit of 20,000 (held for her: 19,590)
    // pays 19,000 and the 380 a payment from one coin costs.
    let first = paid(&chain, &mut world, alice, &[20_000])?;
    first.deposit(&chain, &world, 0)?;
    Wrapper::push_from(&chain, alice)
        .withdraw(outside(&world), 19_000, 380)
        .get()?;
    let made = batch(&chain, &world)?;
    assert_eq!(planned(&chain, made), (vec![20_000], 380, vec![380]));
    let payment = signed(&chain, &world, made, &[0, 1])?;
    let proof = confirmed(&chain, &mut world, &payment)?;
    proof.complete(&chain, &world)?;
    assert_eq!(free_coins(&chain), [620]);

    // One large coin, nine middling ones (with the large one, more than a
    // payment's nine inputs) and eight of the smallest deposits.
    let values = [&[2_000_000][..], &[20_000; 9][..], &[1_000; 8][..]].concat();
    let coins = paid(&chain, &mut world, alice, &values)?;
    for vout in 0..values.len() as u32 {
        coins.deposit(&chain, &world, vout)?;
    }
    let asked = withdraw(&chain, &world, alice, 500_000)?;
    let made = batch(&chain, &world)?;
    assert_eq!(request(&chain, asked).unwrap().status, status::IN_BATCH);
    // ALL EIGHT GO ALONG, and the coin of 620 is where it was.
    the_large_coin_pays_and_eight_small_ones_go_along(&chain, made);
    assert_eq!(free_coins(&chain), [&[620][..], &[20_000; 9][..]].concat());
    Ok(())
}

//! THE BRIDGE ASKS ITS SIGNERS ITSELF AND IS TOLD OF EACH SIGNATURE. Tests
//! on the simulated chain, with the helpers of `history.rs`: Bitcoin is
//! made here, and the relay, the signing service and the ledger are the
//! real ones. A signer's program is played by `publish`: one transaction
//! of the provider's that publishes a signature at the signing app and
//! then tells the bridge (`sigPublished`), as the program does for an
//! owner it names.
//!
//! What is tested: how many signatures are asked for with a batch and how
//! many more at each one the bridge is told of (a payment of more coins
//! than are asked for at once is signed with nobody sending
//! `requestSigs`), in an order that lets any two signers finish without
//! the third; that being told NEVER ABORTS, whatever the bridge can or
//! cannot do with the signature (a settled batch, a replaced fee, links
//! that were cleaned up, a stopped bridge, a stopped relay, a signer it
//! has already), so that the transaction that publishes is never refused
//! for it; that a relay which is only stale holds nothing back; and the
//! time the bridge names for a waiting withdrawal: at first, anew when
//! the queue moves (a batch made, the oldest set aside, a place free among
//! the open batches), and when a request that was set aside can be paid
//! (a coin is the bridge's again).
//!
//! (That anyone may tell the bridge and nothing is taken on their word:
//! also `tests.rs`,
//! `a_withdrawal_is_locked_signed_by_two_providers_proven_and_retired`.)

use super::*;

/// The requests `signer` was asked for of `batch`'s revision `rev`, by
/// input.
fn links_of(chain: &Chain, batch: u32, rev: u32, signer: u8) -> Vec<SigningLink> {
    chain
        .open::<_, SigningLinkTable>()
        .get_index_pk()
        .range((batch, rev, signer, 0)..=(batch, rev, signer, u32::MAX))
        .collect()
}
/// How many signatures each of the three signers was asked for.
fn asked(chain: &Chain, batch: u32, rev: u32) -> [usize; 3] {
    [0, 1, 2].map(|signer| links_of(chain, batch, rev, signer).len())
}
/// `signer`'s program signs what `link` asks for, publishes it at the
/// signing app and tells the bridge, in one transaction of the provider's.
fn publish(chain: &Chain, world: &World, signer: u8, link: &SigningLink) -> Result<(), Error> {
    publish_told(chain, world, signer, link.request)
}
/// The same by a program that does not name the bridge: the signature is
/// published, and nobody is told.
fn publish_alone(
    chain: &Chain,
    world: &World,
    signer: u8,
    link: &SigningLink,
) -> Result<(), Error> {
    signing::Wrapper::push_from(chain, world.providers[signer as usize])
        .publishSig(link.request, signature_of(chain, signer, link.request))
        .get()
}
/// The signing app has the signature `link` asks for.
fn stands(chain: &Chain, link: &SigningLink) -> bool {
    !chain
        .open::<_, signing::HashRequestTable>()
        .get_index_pk()
        .get(&link.request)
        .expect("the signing request")
        .signature
        .is_empty()
}
/// The bridge has `signer`'s signatures of `batch`'s revision `rev`.
fn taken(chain: &Chain, batch: u32, rev: u32, signer: u8) -> bool {
    chain
        .open::<_, SignatureTable>()
        .get_index_pk()
        .get(&(batch, rev, signer))
        .is_some()
}
/// `batch`'s revision `rev` is a whole Bitcoin transaction.
fn whole(chain: &Chain, batch: u32, rev: u32) -> bool {
    !chain
        .open::<_, RevisionTable>()
        .get_index_pk()
        .get(&(batch, rev))
        .expect("the revision")
        .raw
        .is_empty()
}
/// The blocks that fixed a batch and asked for its signatures are final:
/// the signing app publishes nothing before.
fn final_now(chain: &Chain) {
    chain.start_block();
    chain.start_block();
}
/// What the bridge said of withdrawals since the events were last taken,
/// in order, each to `owner` alone: the request, its state, its batch and
/// its time.
fn said(chain: &Chain, owner: AccountNumber) -> Vec<(u64, u8, u32, u64)> {
    ui_events(chain)
        .into_iter()
        .filter_map(|(readers, event)| match event {
            BridgeUi::Request {
                id,
                status,
                batch,
                due,
                ..
            } => {
                assert_eq!(readers, Some(vec![owner]));
                Some((id, status, batch, due))
            }
            _ => None,
        })
        .collect()
}
/// How often the transaction of `trace` called `service`'s action
/// `method`, at any depth.
fn calls(trace: &TransactionTrace, service: AccountNumber, method: MethodNumber) -> usize {
    fn walk(a: &ActionTrace, service: AccountNumber, method: MethodNumber) -> usize {
        let inner: usize = a
            .inner_traces
            .iter()
            .map(|inner| match &inner.inner {
                InnerTraceEnum::ActionTrace(child) => walk(child, service, method),
                _ => 0,
            })
            .sum();
        inner + (a.action.service == service && a.action.method == method) as usize
    }
    trace
        .action_traces
        .iter()
        .map(|a| walk(a, service, method))
        .sum()
}
/// The same world, for a copy of the chain (`Chain::fork`).
fn again(world: &World) -> World {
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

/// A PAYMENT THAT SPENDS SEVEN COINS NEEDS 21 SIGNATURES. The bridge asks
/// for 16 in the transaction that makes the batch (input by input, the
/// three signers of each in turn: five coins of all three, and the sixth
/// of the first signer), for 4 more when it is told of the first
/// signature, for the last one with the second, and for nothing after.
/// Nobody sends `requestSigs`, and nobody sends `gather`: told of a
/// signer's last signature the bridge has that signer's, and with two
/// signers the transaction is whole.
///
/// WHAT IS PUBLISHED AND NOT TOLD IS NOT TAKEN, and anyone may tell: the
/// bridge reads what the signing app has, whoever says so. Told again of a
/// signer it has, it changes nothing and says nothing.
///
/// The faults this catches: more or fewer asked for with the batch than
/// one transaction is to carry (16); nothing, or another number than 4,
/// asked for when the bridge is told, so that a payment of more than five
/// coins waits for somebody to send `requestSigs`; a request asked for
/// twice; a signer's signatures taken before its last; a signer taken a
/// second time, and three said to have signed where two have; the bridge
/// reading every signature a signer has published each time it is told of
/// one more.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn the_bridge_asks_for_16_signatures_with_a_batch_and_4_more_as_each_is_published(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    set_up(&chain, &world)?;
    let alice = world.alice;
    // Seven outputs of 100,000, and a withdrawal six of them cannot pay.
    let coin = paid(&chain, &mut world, alice, &[100_000; 7])?;
    for vout in 0..7 {
        coin.deposit(&chain, &world, vout)?;
    }
    withdraw(&chain, &world, alice, 650_000)?;
    let made = batch(&chain, &world)?;
    assert_eq!(inputs_of(&chain, made, 0), 7);

    // WITH THE BATCH: 16.
    assert_eq!(asked(&chain, made, 0), [6, 5, 5]);
    final_now(&chain);
    let first = links_of(&chain, made, 0, 0);
    // TOLD OF THE FIRST SIGNATURE: 4 more.
    publish(&chain, &world, 0, &first[0])?;
    assert_eq!(asked(&chain, made, 0), [7, 7, 6]);
    // Of the second: the one that was left. Then there is nothing to ask.
    publish(&chain, &world, 0, &first[1])?;
    assert_eq!(asked(&chain, made, 0), [7, 7, 7]);
    final_now(&chain);
    let first = links_of(&chain, made, 0, 0);
    for link in &first[2..6] {
        publish(&chain, &world, 0, link)?;
        assert!(!taken(&chain, made, 0, 0), "not before its last");
    }
    assert_eq!(batch_rows(&chain, made), (21, 0, 1, 1));
    // (TOLD BEFORE A SIGNER'S LAST, THE BRIDGE ASKS THE SIGNING APP FOR ONE
    // REQUEST: the last coin's, which is not published. Not for each of
    // the six that are: it would ask for one more with every signature,
    // at the cost of whoever tells it.)
    let told = Wrapper::push_from(&chain, world.publisher).sigPublished(first[5].request);
    told.get()?;
    assert_eq!(
        calls(&told.trace, signing::SERVICE, method!("findRequest")),
        1
    );
    assert!(!taken(&chain, made, 0, 0));
    // TOLD OF A SIGNER'S LAST the bridge has that signer's.
    publish(&chain, &world, 0, &first[6])?;
    assert!(taken(&chain, made, 0, 0));
    assert!(!whole(&chain, made, 0));
    // (Told of it again, by anyone: nothing changes and nothing is said.)
    ui_events(&chain);
    Wrapper::push_from(&chain, world.publisher)
        .sigPublished(first[6].request)
        .get()?;
    assert_eq!(batch_rows(&chain, made), (21, 1, 1, 1));
    assert_eq!(ui_events(&chain), []);
    // WHAT IS PUBLISHED AND NOT TOLD IS NOT TAKEN: the second signer's
    // program does not name the bridge.
    let second = links_of(&chain, made, 0, 1);
    for link in &second {
        publish_alone(&chain, &world, 1, link)?;
        assert!(stands(&chain, link));
    }
    assert!(!taken(&chain, made, 0, 1));
    // ANYONE TELLS THE BRIDGE, and it has them: with two signers the
    // transaction is whole.
    Wrapper::push_from(&chain, world.publisher)
        .sigPublished(second[0].request)
        .get()?;
    assert!(taken(&chain, made, 0, 1));
    assert!(whole(&chain, made, 0));
    assert_eq!(batch_rows(&chain, made), (21, 2, 1, 1));
    // The third signer's, asked for along the way, are taken the same.
    final_now(&chain);
    for link in links_of(&chain, made, 0, 2) {
        publish(&chain, &world, 2, &link)?;
    }
    assert_eq!(batch_rows(&chain, made), (21, 3, 1, 1));
    audit_holds(&chain);
    Ok(())
}

/// A SIGNATURE THAT COMES TOO LATE IS PUBLISHED, AND CHANGES NOTHING AT THE
/// BRIDGE. A signer's program tells the bridge in the transaction that
/// publishes, so whatever the bridge cannot use it must leave: an abort
/// would have that transaction refused. Three ways a signature comes too
/// late:
///
/// - its batch is settled (two signed, Bitcoin confirmed it, it was
///   proven): the third signer's signature is not kept, and nothing is
///   said;
/// - its batch's fee was raised: a signature of the transaction that was
///   replaced is not kept (the signers are asked for the new one with the
///   raise, and a signature of that one is);
/// - its batch's rows were cleaned up, 548 days after it was settled: the
///   bridge no longer knows the request.
///
/// The faults this catches: `sigPublished` aborting where it has nothing
/// to do, which has a provider's program send every such signature twice
/// (refused with the bridge told, then alone); a third signature kept and said of a batch that is settled; signatures
/// kept, and counted to the accounts the batch pays, for a transaction the
/// bridge has replaced.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn a_signature_that_comes_too_late_is_published_and_changes_nothing(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    set_up(&chain, &world)?;
    let alice = world.alice;
    let coin = paid(&chain, &mut world, alice, &[1_000_000; 3])?;
    for vout in 0..3 {
        coin.deposit(&chain, &world, vout)?;
    }
    for _ in 0..3 {
        withdraw(&chain, &world, alice, 500_000)?;
    }
    // Three batches of one request and one coin each: two are settled, and
    // the third's fee is raised.
    let (settled, cleaned, raised) = (
        batch(&chain, &world)?,
        batch(&chain, &world)?,
        batch(&chain, &world)?,
    );
    for made in [settled, cleaned] {
        let payment = signed(&chain, &world, made, &[0, 1])?;
        let proof = confirmed(&chain, &mut world, &payment)?;
        proof.complete(&chain, &world)?;
        assert_eq!(batch_rows(&chain, made), (3, 2, 1, 1));
    }
    let when = batch_row(&chain, cleaned).unwrap().settled;
    ui_events(&chain);

    // ITS BATCH IS SETTLED.
    let late = links_of(&chain, settled, 0, 2);
    assert_eq!(late.len(), 1);
    publish(&chain, &world, 2, &late[0])?;
    assert!(stands(&chain, &late[0]));
    assert_eq!(batch_rows(&chain, settled), (3, 2, 1, 1));
    assert_eq!(ui_events(&chain), []);

    // ITS BATCH'S FEE WAS RAISED: the signers are asked for the new
    // transaction with the raise.
    let due = chain
        .open::<_, RevisionTable>()
        .get_index_pk()
        .get(&(raised, 0))
        .unwrap()
        .created
        + 300;
    at(&chain, due);
    bitcoin_goes_on(&chain, &mut world, due)?;
    Wrapper::push_from(&chain, world.publisher)
        .bump(raised, world.policy.fee_rate + 1)
        .get()?;
    assert_eq!(asked(&chain, raised, 1), [1, 1, 1]);
    assert_eq!(batch_rows(&chain, raised), (6, 0, 2, 1));
    final_now(&chain);
    ui_events(&chain);
    let replaced = links_of(&chain, raised, 0, 0);
    publish(&chain, &world, 0, &replaced[0])?;
    assert!(stands(&chain, &replaced[0]));
    assert_eq!(batch_rows(&chain, raised), (6, 0, 2, 1));
    assert_eq!(ui_events(&chain), []);
    // (A signature of the new transaction is kept.)
    publish(&chain, &world, 0, &links_of(&chain, raised, 1, 0)[0])?;
    assert!(taken(&chain, raised, 1, 0));
    assert_eq!(batch_rows(&chain, raised), (6, 1, 2, 1));

    // ITS BATCH'S ROWS WERE CLEANED UP.
    let late = links_of(&chain, cleaned, 0, 2);
    assert_eq!(late.len(), 1);
    at(&chain, when + HISTORY_SECONDS);
    while clean(&chain, world.publisher, 64) > 0 {}
    assert_eq!(batch_rows(&chain, cleaned), (0, 0, 0, 0));
    ui_events(&chain);
    publish(&chain, &world, 2, &late[0])?;
    assert!(stands(&chain, &late[0]));
    assert_eq!(batch_rows(&chain, cleaned), (0, 0, 0, 0));
    assert_eq!(ui_events(&chain), []);
    // (The batch that is outstanding lost nothing to the clean-up.)
    assert_eq!(batch_rows(&chain, raised), (6, 1, 2, 1));
    Ok(())
}

/// A STOPPED BRIDGE, AND A BRIDGE WHOSE RELAY STOPPED, TAKES NO SIGNATURE,
/// AND THE PUBLICATION STANDS. A bridge stops when an output of its own is
/// spent by a transaction that is not its own (`reportSpend`); its relay
/// stops when a branch of Bitcoin with more work would remove a block the
/// bridge has acted on. Neither runs again. From then the bridge makes no
/// payment whole and says no signature, as `gather` would not; the
/// provider's publication is not undone for that.
///
/// A RELAY THAT IS ONLY STALE (no Bitcoin header for six hours) HOLDS
/// NOTHING BACK: the payment was fixed while the relay was live, nothing of
/// Bitcoin is read to keep a signature, and nobody would come back to
/// gather it (`gather` is refused while the relay is stale).
///
/// Each on a copy of one chain (`Chain::fork`) with a batch made and asked
/// for, beside the copy where nothing is stopped.
///
/// The faults this catches: a stopped bridge that goes on assembling
/// payments, which a page would then send to Bitcoin; `sigPublished`
/// aborting while the bridge or the relay is stopped, which has the
/// transaction that publishes refused; signatures left behind, with nobody to gather
/// them, because nobody brought a Bitcoin header for six hours.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn a_stopped_bridge_or_relay_takes_no_signature_and_the_publication_stands(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    set_up(&chain, &world)?;
    let alice = world.alice;
    // Bitcoin as it is before her coins: where another branch of it begins.
    let before = (world.bitcoin.tip, world.bitcoin.time);
    // Two outputs: the batch spends one, the other is free.
    let coin = paid(&chain, &mut world, alice, &[1_000_000, 1_000_000])?;
    coin.deposit(&chain, &world, 0)?;
    coin.deposit(&chain, &world, 1)?;
    withdraw(&chain, &world, alice, 500_000)?;
    let made = batch(&chain, &world)?;
    assert_eq!(batch_rows(&chain, made), (3, 0, 1, 1));
    final_now(&chain);
    let link = links_of(&chain, made, 0, 0).remove(0);
    let gather_says = |chain: &Chain, world: &World| {
        refused(
            Wrapper::push_from(chain, world.publisher)
                .gather(made, 0, 0)
                .get(),
        )
    };

    // NOTHING IS STOPPED: the bridge has the signer's with its publication.
    {
        let chain = chain.fork();
        publish(&chain, &world, 0, &link)?;
        assert!(stands(&chain, &link));
        assert_eq!(batch_rows(&chain, made), (3, 1, 1, 1));
    }

    // THE BRIDGE STOPPED: its free output was spent behind its back.
    {
        let chain = chain.fork();
        let mut world = again(&world);
        let free = chain
            .open::<_, UtxoTable>()
            .get_index_pk()
            .iter()
            .find(|u| u.status == 0)
            .expect("an output no batch spends");
        let mut theft = paying("6a", 900_000);
        theft.input[0].previous_output = OutPoint {
            txid: Txid::from_str(&free.txid).unwrap(),
            vout: free.vout,
        };
        let proof = confirmed(&chain, &mut world, &theft)?;
        Wrapper::push_from(&chain, world.publisher)
            .reportSpend(
                proof.raw.clone(),
                proof.block.clone(),
                proof.siblings.clone(),
                1,
            )
            .get()?;
        assert!(config(&chain).paused);
        final_now(&chain);
        publish(&chain, &world, 0, &link)?;
        assert!(stands(&chain, &link));
        assert_eq!(batch_rows(&chain, made), (3, 0, 1, 1));
        assert!(gather_says(&chain, &world).contains("Bitcoin bridge paused"));
    }

    // THE RELAY STOPPED: three blocks on the block before her coins' are
    // more work than the two the relay follows, and would remove the block
    // her deposits were proven in.
    {
        let chain = chain.fork();
        let world = again(&world);
        let mut other = Bitcoin {
            tip: before.0,
            time: before.1,
        };
        let mut branch = vec![];
        for _ in 0..3 {
            branch.push(other.block());
            other.time = other.tip_time() + 1;
        }
        headers(&chain, &world, &branch)?;
        let relay = btcrelay::Wrapper::push_from(&chain, world.publisher)
            .findState()
            .get()?
            .expect("the relay");
        assert!(relay.paused, "{}", relay.reason);
        assert!(!config(&chain).paused);
        final_now(&chain);
        publish(&chain, &world, 0, &link)?;
        assert!(stands(&chain, &link));
        assert_eq!(batch_rows(&chain, made), (3, 0, 1, 1));
        assert!(gather_says(&chain, &world).contains("Bitcoin relay paused"));
    }

    // THE RELAY IS ONLY STALE: six hours and a second after Bitcoin's
    // newest block. (After `confirmed` Bitcoin's next block is a second
    // after its newest: the newest is at `time - 1`.)
    {
        let chain = chain.fork();
        at(&chain, world.bitcoin.time as u64 + 21_600);
        assert!(refused(
            btcrelay::Wrapper::push_from(&chain, world.publisher)
                .assertLive()
                .get()
        )
        .contains("Bitcoin relay is stale"));
        publish(&chain, &world, 0, &link)?;
        assert!(stands(&chain, &link));
        assert_eq!(batch_rows(&chain, made), (3, 1, 1, 1));
    }
    Ok(())
}

/// A WITHDRAWAL THAT WAITS IS NAMED A TIME (`Request.due`, to its account,
/// and on its row): from then on `makeBatch` does not refuse whoever sends
/// it as not due. Where a batch takes more than one request that is the
/// policy's time after it was asked for: a second before it `makeBatch` is
/// refused, and at that second it makes the batch. An app that starts the
/// batch when the time has come (its page's press, or its plugin where the
/// person allowed that) is never refused for being early. In a batch a
/// request says no time.
///
/// A queue that is full is taken sooner from whoever sends `makeBatch`,
/// and no time is named for that: the third request here is named the
/// policy's time though the queue is full with it, and a request that
/// still waits when that batch is made, its time not yet come, is told
/// nothing more.
///
/// The faults this catches: a time earlier than `makeBatch` takes (every
/// start at it is refused); a time that depends on how many wait, which is
/// wrong as soon as somebody cancels or a batch is made, with nobody told;
/// a time left on a request that is in a batch; a request named a new time
/// before its own has come.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn a_waiting_withdrawal_is_named_the_time_from_which_its_batch_is_not_refused(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    // (A batch takes two requests.)
    world.policy.batch_size = 2;
    set_up(&chain, &world)?;
    let alice = world.alice;
    // (Four outputs: a batch sets aside what it spends, and a withdrawal
    // is only taken while the others can pay it.)
    let coin = paid(&chain, &mut world, alice, &[1_000_000; 4])?;
    for vout in 0..4 {
        coin.deposit(&chain, &world, vout)?;
    }
    ui_events(&chain);
    let make = |chain: &Chain| Wrapper::push_from(chain, world.publisher).makeBatch().get();
    let seconds = world.policy.batch_seconds as u64;

    // ONE WAITS, of the two a batch takes: the policy's time after it was
    // asked for.
    let asked_at = NOW as u64 + 1_000;
    at(&chain, asked_at);
    let first = withdraw(&chain, &world, alice, 100_000)?;
    assert_eq!(request(&chain, first).unwrap().created, asked_at);
    assert_eq!(
        said(&chain, alice),
        [(first, status::QUEUED, 0, asked_at + seconds)]
    );
    assert_eq!(request(&chain, first).unwrap().due, asked_at + seconds);
    at(&chain, asked_at + seconds - 1);
    assert!(refused(make(&chain)).contains("Withdrawal batch is not due"));
    // (The next block is a second later: at that time.)
    let made = make(&chain)?;
    assert_ne!(made, 0);
    assert_eq!(
        chain
            .open::<_, RevisionTable>()
            .get_index_pk()
            .get(&(made, 0))
            .unwrap()
            .created,
        asked_at + seconds
    );
    // (In a batch: no time.)
    assert_eq!(said(&chain, alice), [(first, status::IN_BATCH, made, 0)]);

    // THREE WAIT, one more than a batch takes: each is named the policy's
    // time after its own asking, the third too, with which the queue is
    // full.
    let mut waits = vec![];
    for _ in 0..3 {
        let id = withdraw(&chain, &world, alice, 100_000)?;
        let asked = request(&chain, id).unwrap().created;
        assert_eq!(
            said(&chain, alice),
            [(id, status::QUEUED, 0, asked + seconds)]
        );
        waits.push((id, asked));
    }
    assert!(waits[2].1 < waits[0].1 + seconds);
    // THE FULL QUEUE IS TAKEN AT ONCE from whoever sends `makeBatch`: the
    // two oldest. The third still waits, its time not yet come: it is told
    // nothing, and its time stands.
    let next = make(&chain)?;
    let (third, third_at) = waits[2];
    assert_eq!(
        said(&chain, alice),
        [
            (waits[0].0, status::IN_BATCH, next, 0),
            (waits[1].0, status::IN_BATCH, next, 0)
        ]
    );
    assert_eq!(request(&chain, third).unwrap().batch, 0);
    assert_eq!(request(&chain, third).unwrap().due, third_at + seconds);
    // At its time a batch of it alone is made.
    at(&chain, third_at + seconds - 1);
    assert!(refused(make(&chain)).contains("Withdrawal batch is not due"));
    let last = make(&chain)?;
    assert_eq!(request(&chain, third).unwrap().batch, last);
    Ok(())
}

/// A BATCH IS MADE AND REQUESTS STILL WAIT WHOSE TIME HAS PASSED: EACH IS
/// NAMED A NEW TIME, the oldest this block's and each after it a second
/// later. Here a batch takes one request and three wait, each named its
/// own asking time (a queue of one is full: at once). Whoever starts a
/// batch starts the oldest request's; the two behind it are then named new
/// times, a second apart, and when the next batch is made the last one is
/// named a new time again.
///
/// Why it matters: an app starts a batch once for each time the bridge
/// names. Without a new time, an account whose start paid an older
/// request has its own left waiting for a press, for good.
///
/// The faults this catches: no new time (the queue moves one request for
/// each new arrival, and the last waits for a press); the same time for
/// all who wait (their apps all send in the same block); a new time on the
/// row and not said to the account, or said and not on the row (the page
/// and the query service would disagree).
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn a_batch_made_without_a_request_whose_time_has_passed_names_it_a_new_time(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    set_up(&chain, &world)?;
    let alice = world.alice;
    let coin = paid(&chain, &mut world, alice, &[1_000_000; 3])?;
    for vout in 0..3 {
        coin.deposit(&chain, &world, vout)?;
    }
    ui_events(&chain);
    let mut waits = vec![];
    for _ in 0..3 {
        let id = withdraw(&chain, &world, alice, 100_000)?;
        let asked = request(&chain, id).unwrap().created;
        // (A batch takes one request: at once.)
        assert_eq!(said(&chain, alice), [(id, status::QUEUED, 0, asked)]);
        waits.push(id);
    }
    let made_at = |batch: u32| {
        chain
            .open::<_, RevisionTable>()
            .get_index_pk()
            .get(&(batch, 0))
            .unwrap()
            .created
    };
    // THE FIRST BATCH takes the oldest. The two behind it are named new
    // times: the batch's block's, and a second later.
    let one = batch(&chain, &world)?;
    let then = made_at(one);
    assert!(then > request(&chain, waits[2]).unwrap().created);
    assert_eq!(
        said(&chain, alice),
        [
            (waits[0], status::IN_BATCH, one, 0),
            (waits[1], status::QUEUED, 0, then),
            (waits[2], status::QUEUED, 0, then + 1)
        ]
    );
    assert_eq!(
        [waits[1], waits[2]].map(|id| request(&chain, id).unwrap().due),
        [then, then + 1]
    );
    // THE SECOND takes the next, and the last is named a new time again.
    let two = batch(&chain, &world)?;
    let then = made_at(two);
    assert_eq!(
        said(&chain, alice),
        [
            (waits[1], status::IN_BATCH, two, 0),
            (waits[2], status::QUEUED, 0, then)
        ]
    );
    // The third takes the last: nobody waits, and nobody is told a time.
    let three = batch(&chain, &world)?;
    assert_eq!(
        said(&chain, alice),
        [(waits[2], status::IN_BATCH, three, 0)]
    );
    audit_holds(&chain);
    Ok(())
}

/// ANY TWO SIGNERS FINISH A PAYMENT OF MANY COINS WITHOUT THE THIRD. A
/// payment that spends 17 coins needs 51 signatures, and 16 are asked for
/// with the batch. One signer's program is away for good: each of the
/// three in turn. The other two publish what is asked of them and tell
/// the bridge, which asks for 4 more each time: every signature of theirs
/// is asked for along the way, they finish, and the transaction is whole,
/// with nobody sending `requestSigs`.
///
/// The fault this catches: the first 16 asked of one signer alone (signer
/// by signer), or of two. With one of those away too little is published,
/// the bridge is told too seldom, and the third is never asked.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn any_two_signers_finish_a_payment_of_many_coins_without_the_third(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    set_up(&chain, &world)?;
    let alice = world.alice;
    // Seventeen outputs of 100,000, and a withdrawal sixteen cannot pay.
    let coin = paid(&chain, &mut world, alice, &[100_000; 17])?;
    for vout in 0..17 {
        coin.deposit(&chain, &world, vout)?;
    }
    withdraw(&chain, &world, alice, 1_650_000)?;
    let made = batch(&chain, &world)?;
    assert_eq!(inputs_of(&chain, made, 0), 17);
    // With the batch: 16, of which any two have ten or eleven.
    assert_eq!(asked(&chain, made, 0), [6, 5, 5]);
    for away in 0..3u8 {
        let chain = chain.fork();
        let here: Vec<u8> = (0..3).filter(|signer| *signer != away).collect();
        // The two who are there publish whatever is asked of them, look
        // after look (a signature is taken once its asking is final).
        let mut looks = 0;
        loop {
            final_now(&chain);
            // (One look: what is asked of the two, and final, when it
            // begins. What the bridge asks for as it is told is for the
            // next.)
            let mut waiting = vec![];
            for signer in &here {
                for link in links_of(&chain, made, 0, *signer) {
                    if !stands(&chain, &link) {
                        waiting.push((*signer, link));
                    }
                }
            }
            if waiting.is_empty() {
                break;
            }
            for (signer, link) in &waiting {
                publish(&chain, &world, *signer, link)?;
            }
            looks += 1;
            assert!(looks < 20, "without {away}: the signers are asked for ever");
        }
        // Every signature was asked for, those of the one away too (which
        // nobody answered), and the payment is whole with the other two.
        assert_eq!(asked(&chain, made, 0), [17, 17, 17], "without {away}");
        assert!(links_of(&chain, made, 0, away)
            .iter()
            .all(|link| !stands(&chain, link)));
        assert!(!taken(&chain, made, 0, away));
        assert!(
            here.iter().all(|signer| taken(&chain, made, 0, *signer)),
            "without {away}"
        );
        assert!(whole(&chain, made, 0), "without {away}");
        assert_eq!(batch_rows(&chain, made), (51, 2, 1, 1));
        audit_holds(&chain);
    }
    Ok(())
}

/// A REQUEST SET ASIDE FOR THE RESERVE IS PUT BACK AND NAMED A TIME WHEN A
/// COIN THAT CAN PAY IT IS THE BRIDGE'S AGAIN. The bridge has one coin and
/// three requests. The first one's batch takes the coin. A start for the
/// next finds nothing to pay it with: it is set aside (waiting for the
/// reserve), no batch is made, AND THE ONE BEHIND IT IS NAMED A NEW TIME
/// (the queue moved; its own time passed while a start was spent on the
/// one before it). Its start sets it aside too. Then:
///
/// - a deposit is proven that can pay the smaller one and not the larger:
///   the smaller rejoins the queue and is named that block's time, its
///   owner is told, and the larger is left;
/// - the first payment is proven, and its change can pay the larger: it
///   rejoins and is named that block's time.
///
/// Each time a start then makes its batch. Nobody else asked for a
/// withdrawal in between.
///
/// Why it matters: a request set aside is told no time, so its owner's app
/// offers no press and starts nothing. Before, it rejoined only inside
/// somebody's `makeBatch`: it waited for a stranger's withdrawal.
///
/// The faults this catches: a request set aside that stays so when a coin
/// can pay it (a deposit, or a payment's change); one put back with no new
/// time, or with a time and its owner not told; one put back that the
/// coins cannot pay (its owner's start would only set it aside again, at
/// each deposit); no new time for whoever waits behind a request that a
/// start set aside.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn a_request_set_aside_rejoins_and_is_named_a_time_when_a_coin_that_pays_it_is_free(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    set_up(&chain, &world)?;
    let (alice, publisher) = (world.alice, world.publisher);
    let coin = paid(&chain, &mut world, alice, &[1_000_000])?;
    coin.deposit(&chain, &world, 0)?;
    let first = withdraw(&chain, &world, alice, 300_000)?;
    let small = withdraw(&chain, &world, alice, 100_000)?;
    let large = withdraw(&chain, &world, alice, 500_000)?;
    ui_events(&chain);
    let make = move |chain: &Chain| Wrapper::push_from(chain, publisher).makeBatch().get();
    let state = |id: u64| {
        let row = request(&chain, id).unwrap();
        (row.status, row.due)
    };
    let mut time = NOW as u64 + 1_000;
    let mut next = || {
        time += 100;
        at(&chain, time);
        time
    };

    // The first one's batch takes the bridge's one coin; the two behind it
    // are named their turns.
    let then = next();
    let one = batch(&chain, &world)?;
    assert_eq!(
        said(&chain, alice),
        [
            (first, status::IN_BATCH, one, 0),
            (small, status::QUEUED, 0, then),
            (large, status::QUEUED, 0, then + 1)
        ]
    );
    // A START FINDS NOTHING TO PAY THE NEXT ONE WITH: it is set aside, no
    // batch is made, and the one behind it is named a new time.
    let then = next();
    assert_eq!(make(&chain)?, 0);
    assert_eq!(
        said(&chain, alice),
        [
            (small, status::WAITING_FOR_RESERVE, 0, 0),
            (large, status::QUEUED, 0, then)
        ]
    );
    assert_eq!(state(large), (status::QUEUED, then));
    // Its start sets it aside too: nobody waits in the queue, and nobody
    // is named a time.
    next();
    assert_eq!(make(&chain)?, 0);
    assert_eq!(
        said(&chain, alice),
        [(large, status::WAITING_FOR_RESERVE, 0, 0)]
    );
    next();
    assert!(refused(make(&chain)).contains("No pending withdrawals"));
    assert_eq!(said(&chain, alice), []);

    // A DEPOSIT IS PROVEN THAT CAN PAY THE SMALLER ONE: it is back in the
    // queue from this block's time, and its owner is told. The larger one
    // is left: the coin cannot pay it.
    let more = paid(&chain, &mut world, alice, &[150_000])?;
    let then = next();
    more.deposit(&chain, &world, 0)?;
    assert_eq!(said(&chain, alice), [(small, status::QUEUED, 0, then)]);
    assert_eq!(state(small), (status::QUEUED, then));
    assert_eq!(state(large).0, status::WAITING_FOR_RESERVE);
    next();
    let two = batch(&chain, &world)?;
    assert_eq!(said(&chain, alice), [(small, status::IN_BATCH, two, 0)]);

    // THE FIRST PAYMENT IS PROVEN, AND ITS CHANGE CAN PAY THE LARGER ONE.
    let payment = signed(&chain, &world, one, &[0, 1])?;
    let proof = confirmed(&chain, &mut world, &payment)?;
    ui_events(&chain);
    let then = next();
    proof.complete(&chain, &world)?;
    assert_eq!(
        said(&chain, alice),
        [
            (first, status::PAID, one, 0),
            (large, status::QUEUED, 0, then)
        ]
    );
    assert_eq!(state(large), (status::QUEUED, then));
    next();
    let three = batch(&chain, &world)?;
    assert_eq!(said(&chain, alice), [(large, status::IN_BATCH, three, 0)]);
    audit_holds(&chain);
    Ok(())
}

/// REQUESTS SET ASIDE BEFORE THEIR TIME KEEP THAT TIME WHEN THEY REJOIN,
/// and two that rejoin together are named a second apart. Here a batch
/// takes two requests, and a full queue is taken at once from whoever
/// sends `makeBatch`: so two requests are set aside before the policy's
/// time has passed for them (the bridge's coin is in the batch before).
/// A deposit that can pay each is proven: both are back in the queue, each
/// from the time it was named when it was asked for, which has not come.
/// Set aside after that time instead, they are named the deposit's
/// block's time and the second after.
///
/// The faults this catches: a request named a time before the one from
/// which `makeBatch` takes it (its owner's start is refused as not due,
/// and nothing is started for it again); two that rejoin named the same
/// moment (their owners' apps send in the same block).
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn requests_that_rejoin_are_named_a_second_apart_and_never_before_their_own_time(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    // (A batch takes two requests.)
    world.policy.batch_size = 2;
    set_up(&chain, &world)?;
    let (alice, publisher) = (world.alice, world.publisher);
    let seconds = world.policy.batch_seconds as u64;
    let coin = paid(&chain, &mut world, alice, &[1_000_000])?;
    coin.deposit(&chain, &world, 0)?;
    let make = move |chain: &Chain| Wrapper::push_from(chain, publisher).makeBatch().get();
    // (All four are asked for while the coin is free: a withdrawal is
    // taken only while the bridge's free coins can pay it.)
    for _ in 0..2 {
        withdraw(&chain, &world, alice, 100_000)?;
    }
    // (Each with the time it is named as it is asked for.)
    let mut waits = [(0u64, 0u64); 2];
    for wait in &mut waits {
        let id = withdraw(&chain, &world, alice, 100_000)?;
        *wait = (id, request(&chain, id).unwrap().created + seconds);
    }
    assert_ne!(make(&chain)?, 0, "the full queue, and the coin with it");
    assert_eq!(make(&chain)?, 0, "nothing to pay the other two with");
    assert_eq!(
        waits.map(|(id, _)| request(&chain, id).unwrap().status),
        [status::WAITING_FOR_RESERVE; 2]
    );
    let more = paid(&chain, &mut world, alice, &[500_000])?;
    ui_events(&chain);

    // BEFORE THEIR TIME: each rejoins from its own.
    {
        let chain = chain.fork();
        let world = again(&world);
        more.deposit(&chain, &world, 0)?;
        assert_eq!(
            said(&chain, alice),
            waits.map(|(id, due)| (id, status::QUEUED, 0, due))
        );
        assert_eq!(
            waits.map(|(id, _)| request(&chain, id).unwrap().due),
            waits.map(|(_, due)| due)
        );
    }
    // AFTER IT: the deposit's block's time, and the second after.
    let then = waits[1].1 + 50;
    at(&chain, then);
    more.deposit(&chain, &world, 0)?;
    assert_eq!(
        said(&chain, alice),
        [
            (waits[0].0, status::QUEUED, 0, then),
            (waits[1].0, status::QUEUED, 0, then + 1)
        ]
    );
    assert_ne!(make(&chain)?, 0);
    audit_holds(&chain);
    Ok(())
}

/// SIXTEEN BATCHES MAY BE OPEN, AND WHEN ONE OF THEM IS PROVEN WHOEVER
/// WAITS PAST THEIR TIME IS NAMED A NEW ONE. With sixteen open every start
/// is refused ("Open batch limit"), whoever's it is, so the time of each
/// request that waits passes with nothing started; when a payment is
/// proven a batch can be made again, and nobody would tell them. Here its
/// change also pays a request that was set aside: that one rejoins in the
/// same block and is named the second after.
///
/// And only then: with fewer open (one, and fifteen), a proven payment
/// names nobody who waits in the queue a time (nothing kept their start
/// from being taken, and a request whose owner has not started it would be
/// told a new time with every payment anybody proves).
///
/// And while sixteen are open a deposit puts nobody back who was set
/// aside: the time it named would pass with every start refused.
///
/// The faults this catches: nobody named a time when a place is free
/// among the open batches (with the person's switch on their withdrawal
/// waits for a press, for good); everybody who waits named a new time at
/// every proven payment; one who waited and one who rejoins named the same
/// second (their apps send in the same block); a deposit that names a time
/// while no batch can be started.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn a_proven_payment_names_who_waits_a_new_time_only_where_no_more_batches_could_be_open(
    chain: Chain,
) -> Result<(), Error> {
    let mut world = world(&chain)?;
    set_up(&chain, &world)?;
    let (alice, publisher) = (world.alice, world.publisher);
    // (A batch spends the bridge's oldest coins first: the first batch
    // takes the large one, and its change is large.)
    let mut values = vec![1_000_000];
    values.extend([100_000; 17]);
    let coin = paid(&chain, &mut world, alice, &values)?;
    for vout in 0..18 {
        coin.deposit(&chain, &world, vout)?;
    }
    let make = move |chain: &Chain| Wrapper::push_from(chain, publisher).makeBatch().get();
    let first = withdraw(&chain, &world, alice, 50_000)?;
    let one = batch(&chain, &world)?;
    let waits = withdraw(&chain, &world, alice, 50_000)?;
    let named = request(&chain, waits).unwrap().due;

    // ONE BATCH IS OPEN, and a request waits whose owner has not started
    // it: the payment is proven, and it is told nothing.
    {
        let chain = chain.fork();
        let mut world = again(&world);
        let payment = signed(&chain, &world, one, &[0, 1])?;
        let proof = confirmed(&chain, &mut world, &payment)?;
        ui_events(&chain);
        proof.complete(&chain, &world)?;
        assert_eq!(said(&chain, alice), [(first, status::PAID, one, 0)]);
        assert_eq!(request(&chain, waits).unwrap().due, named);
    }

    // (Asked for while the coins can pay each: thirteen more, a large one
    // and one after it.)
    for _ in 0..13 {
        withdraw(&chain, &world, alice, 50_000)?;
    }
    let aside = withdraw(&chain, &world, alice, 400_000)?;
    let behind = withdraw(&chain, &world, alice, 50_000)?;
    // FIFTEEN ARE OPEN, and three coins of 100,000 are left: the large
    // one's turn comes, they cannot pay it, and it is set aside.
    for _ in 0..14 {
        batch(&chain, &world)?;
    }
    assert_eq!(make(&chain)?, 0);
    assert_eq!(
        request(&chain, aside).unwrap().status,
        status::WAITING_FOR_RESERVE
    );
    // A PLACE IS STILL FREE AMONG THE OPEN BATCHES: a payment proven now
    // names the one behind no time (it keeps the one that start named
    // it). The one set aside, which the change can pay, rejoins all the
    // same, at this block's time.
    {
        let chain = chain.fork();
        let mut world = again(&world);
        let named = request(&chain, behind).unwrap().due;
        let payment = signed(&chain, &world, one, &[0, 1])?;
        let proof = confirmed(&chain, &mut world, &payment)?;
        ui_events(&chain);
        let then = NOW as u64 + 5_000;
        at(&chain, then);
        proof.complete(&chain, &world)?;
        assert_eq!(
            said(&chain, alice),
            [
                (first, status::PAID, one, 0),
                (aside, status::QUEUED, 0, then)
            ]
        );
        assert_eq!(request(&chain, behind).unwrap().due, named);
    }
    // SIXTEEN ARE OPEN: a start is refused, whoever's.
    batch(&chain, &world)?;
    let last = withdraw(&chain, &world, alice, 50_000)?;
    assert!(refused(make(&chain)).contains("Open batch limit"));
    // AND A DEPOSIT THAT COULD PAY THE ONE SET ASIDE DOES NOT PUT IT BACK
    // while sixteen are open: a time named now would pass with every
    // start refused. It stays set aside and its owner is told nothing;
    // the proof of a payment, below, is what looks at it.
    {
        let chain = chain.fork();
        let mut world = again(&world);
        let coin = paid(&chain, &mut world, alice, &[1_000_000])?;
        ui_events(&chain);
        coin.deposit(&chain, &world, 0)?;
        assert!(said(&chain, alice).is_empty());
        assert_eq!(
            request(&chain, aside).unwrap().status,
            status::WAITING_FOR_RESERVE
        );
    }
    // The first payment is proven. The request that waits in the queue is
    // named this block's time; the one set aside, which the change can
    // pay, rejoins and is named the second after.
    let payment = signed(&chain, &world, one, &[0, 1])?;
    let proof = confirmed(&chain, &mut world, &payment)?;
    ui_events(&chain);
    let then = NOW as u64 + 5_000;
    at(&chain, then);
    proof.complete(&chain, &world)?;
    assert_eq!(
        said(&chain, alice),
        [
            (first, status::PAID, one, 0),
            (last, status::QUEUED, 0, then),
            (aside, status::QUEUED, 0, then + 1)
        ]
    );
    assert_eq!(
        [last, aside].map(|id| request(&chain, id).unwrap().due),
        [then, then + 1]
    );
    // A start then makes the batch of the oldest: the one that rejoined,
    // in its old place.
    let made = batch(&chain, &world)?;
    assert_eq!(request(&chain, aside).unwrap().batch, made);
    audit_holds(&chain);
    Ok(())
}

/// THE LOOK AT WHO WAS SET ASIDE, AT ITS MOST: what it costs whoever
/// proves a deposit or a payment, and that it looks at 32 requests and no
/// more. Whoever brings a proof is a stranger to the requests it frees, so
/// the look is bounded and its time is held here.
///
/// The bridge's free coins are 63 small ones, 33 requests are set aside
/// that the 63 cannot pay, and fifteen batches are open. THE DEPOSIT: one
/// more coin, with which each of the 33 can be paid alone, and only by all
/// 64 coins (the most a payment spends: the planner tries every shorter
/// run of them first). The 32 set aside longest rejoin, each named its
/// second and its owner told; the 33rd stays as it is.
///
/// THE PROOF OF A PAYMENT, with sixteen open and 32 more requests waiting
/// in the queue past their time: the 32 that wait are named a new time,
/// and the 32 set aside longest rejoin after them (the change pays each,
/// with the 62 small coins before it). 64 rows written and 64 owners told,
/// beside what the proof does for its own batch.
///
/// HELD: of each, the median of 7 runs of the action's own time is under
/// half of what the chain allows a transaction (98 ms of 196 ms; that
/// limit is read from the chain by
/// `the_worst_complete_removes_96_rows_the_heaviest_a_batch_has_and_its_cost_is_held`).
/// Beside them, printed and not held: the same deposit with nobody set
/// aside. The figures are in the lines that begin `MEASURED`
/// (`cargo psibase test -p btcbridge the_32_set_aside_longest`).
///
/// The faults this catches: a look that takes more than 32 (the 33rd
/// rejoins: whoever proves pays for as many as anybody has had set
/// aside); two that rejoin, or one that waits and one that rejoins, named
/// the same second; a look whose cost grows towards what a block holds.
#[psibase::test_case(packages("BtcBridge", "BtcRelay", "Signing"))]
fn a_deposit_or_a_proof_frees_the_32_set_aside_longest_and_its_time_is_held(
    chain: Chain,
) -> Result<(), Error> {
    const LARGE: u64 = 15_000_000;
    const SMALL: u64 = 100_000;
    const LIMIT_NS: i64 = 196_000_000;
    let mut world = world(&chain)?;
    set_up(&chain, &world)?;
    let (alice, publisher) = (world.alice, world.publisher);
    assert_eq!(world.policy.max_inputs, 64);
    let make = move |chain: &Chain| Wrapper::push_from(chain, publisher).makeBatch().get();
    // THE BRIDGE'S COINS: fifteen large ones, and after them 63 small.
    let large = paid(&chain, &mut world, alice, &[LARGE; 15])?;
    for vout in 0..15 {
        large.deposit(&chain, &world, vout)?;
    }
    let crowd = paid(&chain, &mut world, alice, &[SMALL; 63])?;
    for vout in 0..63 {
        crowd.deposit(&chain, &world, vout)?;
    }
    // ASKED FOR while a large coin pays each (a request is taken only
    // where the free coins pay it): fifteen small requests, and 33 for
    // what the 63 small coins are worth, which with the fee is more than
    // they pay.
    for _ in 0..15 {
        withdraw(&chain, &world, alice, 50_000)?;
    }
    let mut aside = vec![];
    for _ in 0..33 {
        aside.push(withdraw(&chain, &world, alice, 63 * SMALL)?);
    }
    // FIFTEEN BATCHES ARE OPEN, each of one large coin (a batch spends
    // the oldest coins first): the 63 small ones are free. The turn of
    // each of the 33 comes, and a start sets it aside.
    let one = batch(&chain, &world)?;
    for _ in 0..14 {
        batch(&chain, &world)?;
    }
    for _ in 0..33 {
        assert_eq!(make(&chain)?, 0);
    }
    let states = |chain: &Chain, ids: &[u64]| -> Vec<(u8, u64)> {
        ids.iter()
            .map(|id| {
                let r = request(chain, *id).unwrap();
                (r.status, r.due)
            })
            .collect()
    };
    assert!(states(&chain, &aside)
        .iter()
        .all(|(state, _)| *state == status::WAITING_FOR_RESERVE));
    let median = |mut all: Vec<i64>| {
        all.sort();
        (all[0], all[all.len() / 2])
    };
    let then = NOW as u64 + 5_000;

    // THE DEPOSIT of the 64th coin, in 7 copies of the chain.
    let coin = paid(&chain, &mut world, alice, &[1_000_000])?;
    let deposit_ns = |chain: &Chain| -> Result<i64, Error> {
        at(chain, then);
        let done = Wrapper::push_from(chain, publisher).deposit(
            coin.raw.clone(),
            coin.block.clone(),
            coin.siblings.clone(),
            1,
            0,
        );
        done.get()?;
        Ok(action_ns(&done.trace, method!("deposit")))
    };
    let (mut frees, mut plain) = (vec![], vec![]);
    for _ in 0..SAMPLES {
        let chain = chain.fork();
        frees.push(deposit_ns(&chain)?);
        let now = states(&chain, &aside);
        for (n, state) in now[..32].iter().enumerate() {
            assert_eq!(*state, (status::QUEUED, then + n as u64));
        }
        assert_eq!(now[32].0, status::WAITING_FOR_RESERVE);
        audit_holds(&chain);
    }
    // (Beside it: nobody is set aside. Each of the 33 is taken back.)
    for _ in 0..SAMPLES {
        let chain = chain.fork();
        for id in &aside {
            Wrapper::push_from(&chain, alice).cancel(*id).get()?;
        }
        plain.push(deposit_ns(&chain)?);
    }
    let (frees, plain) = (median(frees), median(plain));
    println!(
        "MEASURED deposit that frees 32 requests set aside, each paid by 64 coins, {SAMPLES} runs: the action's time ns least {} median {}; with nobody set aside least {} median {}",
        frees.0, frees.1, plain.0, plain.1
    );

    // SIXTEEN ARE OPEN (the sixteenth pays a small request with one small
    // coin), and 32 more requests wait in the queue: every start is
    // refused, and their time passes.
    withdraw(&chain, &world, alice, 50_000)?;
    batch(&chain, &world)?;
    let mut waits = vec![];
    for _ in 0..32 {
        waits.push(withdraw(&chain, &world, alice, 50_000)?);
    }
    assert!(refused(make(&chain)).contains("Open batch limit"));
    // THE FIRST PAYMENT IS PROVEN, in 7 copies of the chain.
    let payment = signed(&chain, &world, one, &[0, 1])?;
    let proof = confirmed(&chain, &mut world, &payment)?;
    let mut proofs = vec![];
    for _ in 0..SAMPLES {
        let chain = chain.fork();
        at(&chain, then);
        let done = Wrapper::push_from(&chain, publisher).complete(
            proof.raw.clone(),
            proof.block.clone(),
            proof.siblings.clone(),
            1,
        );
        done.get()?;
        proofs.push(action_ns(&done.trace, method!("complete")));
        for (n, state) in states(&chain, &waits).iter().enumerate() {
            assert_eq!(*state, (status::QUEUED, then + n as u64));
        }
        let now = states(&chain, &aside);
        for (n, state) in now[..32].iter().enumerate() {
            assert_eq!(*state, (status::QUEUED, then + 32 + n as u64));
        }
        assert_eq!(now[32].0, status::WAITING_FOR_RESERVE);
        audit_holds(&chain);
    }
    let proofs = median(proofs);
    println!(
        "MEASURED complete that names 32 who wait and frees 32 set aside, each paid by 63 coins, {SAMPLES} runs: the action's time ns least {} median {}",
        proofs.0, proofs.1
    );
    assert!(
        frees.1 <= LIMIT_NS / 2 && proofs.1 <= LIMIT_NS / 2,
        "the deposit {} ns, the proof {} ns; half the chain's limit is {} ns",
        frees.1,
        proofs.1,
        LIMIT_NS / 2
    );
    Ok(())
}

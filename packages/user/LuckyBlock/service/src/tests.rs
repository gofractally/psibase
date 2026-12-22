use crate::Wrapper;
use psibase::services::tokens::Wrapper as Tokens;
use psibase::{
    account, AccountNumber, Chain, Claim, HttpHeader, HttpRequest, MicroSeconds, Push,
    ServiceWrapper, SignedTransaction, Transaction, TransactionTrace,
};
use psio::pssz::Nested;
use wasm_pow_proof::{
    batch_fuel, computation_claim, decode_claim, program, reward_weight, summary, VERIFY_WASM_POW,
    WEIGHT_SCALE,
};

type Best = ([u8; 32], u64);

pub(super) fn mine(ticket: &[u8], count: usize) -> (Vec<u64>, u64, u64, Best) {
    let mut best = ([255; 32], u64::MAX);
    let ticket = decode_claim(ticket).unwrap();
    let mut nonces = Vec::new();
    let mut weight = 0;
    let mut bad = None;
    for nonce in 0..4096 {
        match verify_wasm_pow::verify_ticket(&ticket, nonce) {
            Ok(proof) if nonces.len() < count => {
                nonces.push(nonce);
                best = best.min((proof.digest, nonce));
                weight += reward_weight(&proof.digest, ticket.difficulty);
            }
            Ok(_) => (),
            Err("Wasm PoW share does not meet difficulty") => bad = Some(nonce),
            Err(error) => panic!("cannot execute workload: {error}"),
        }
        if let Some(invalid) = bad {
            if nonces.len() == count {
                return (nonces, weight, invalid, best);
            }
        }
    }
    panic!("test ticket needs a full batch and an invalid nonce");
}

pub(super) fn submit(
    chain: &Chain,
    sender: AccountNumber,
    ticket: &[u8],
    nonces: &[u64],
    weight: u64,
    best: Best,
    action_digest: [u8; 32],
    actions: usize,
) -> TransactionTrace {
    let code = program(&decode_claim(ticket).unwrap().seed);
    submit_program(
        chain,
        sender,
        ticket,
        nonces,
        weight,
        best,
        action_digest,
        actions,
        &code,
    )
}

fn submit_program(
    chain: &Chain,
    sender: AccountNumber,
    ticket: &[u8],
    nonces: &[u64],
    weight: u64,
    best: Best,
    action_digest: [u8; 32],
    actions: usize,
    code: &[u8],
) -> TransactionTrace {
    let mut input = ticket.to_vec();
    input.extend(nonces.iter().flat_map(|n| n.to_le_bytes()));
    let input_hash = psibase::sha256(&input);
    let ticket = decode_claim(ticket).unwrap();
    let summary = summary(nonces.len(), weight, best.1);
    let claim = computation_claim(
        &psibase::sha256(code),
        &input_hash,
        &ticket,
        &summary,
        &best.0,
    );
    let proof = psibase::verify_wasm::Request {
        code,
        input: &input,
        fuel: batch_fuel(summary[0]),
    }
    .proof()
    .unwrap();
    let action = Wrapper::pack_from(sender).submit(action_digest, summary, input_hash);
    let mut trx = Transaction {
        tapos: Default::default(),
        actions: vec![action; actions],
        claims: vec![Claim {
            service: VERIFY_WASM_POW,
            rawData: claim.to_vec().into(),
        }],
    };
    chain.fill_tapos(&mut trx, 20);
    chain.push(&SignedTransaction {
        transaction: Nested::new(&trx).unwrap(),
        proofs: vec![proof.into()],
        subjectiveData: None,
    })
}

#[psibase::test_case(packages("Tokens", "WasmPow"))]
fn actual_work_claims_are_consumed_once_and_pay_100_pow(
    chain: Chain,
) -> Result<(), psibase::Error> {
    let alice = account!("alice");
    let bob = account!("bob");
    chain.new_account(alice)?;
    chain.new_account(bob)?;
    // Keep every action at the asserted timestamp at the round boundary.
    let mut chain = chain;
    chain.set_auto_block_start(false);
    chain.start_block();
    let query = |owner| {
        Wrapper::push_from(&chain, owner)
            .challenge(owner)
            .get()
            .unwrap()
            .unwrap()
    };
    // Start at a known round boundary, lowering the difficulty for the
    // 100-share end-to-end fixture by skipping empty rounds.
    let initial = query(alice);
    assert!(!initial.active);
    let start = initial.expiresAt + 60;
    let verify_seq = || {
        psibase::services::setcode::Wrapper::push_from(&chain, alice)
            .verifySeq()
            .get()
            .unwrap()
    };
    let initial_verify_seq = verify_seq();
    let at = |sec: u64| {
        chain.start_block_at(psibase::TimePointUSec::from_ticks((sec * 1_000_000) as i64))
    };
    at(start);
    Wrapper::push_from(&chain, alice).tick().get()?;
    let first = query(alice);
    assert_eq!(first.expiresAt, start + 30);
    assert_eq!(first.parent, [0; 32]);
    assert_eq!(first.powHeight, 0);
    assert_eq!(first.difficulty, crate::MIN_DIFFICULTY);
    assert!(Wrapper::push_from(&chain, alice).powHead().get()?.is_none());
    assert!(first.active);
    assert_eq!(first.targetSharesPerBlock, 100);
    assert!(first.difficulty > 0);
    for owner in [alice, bob] {
        let tokens = Tokens::push_from(&chain, owner);
        tokens.accept(first.token).get()?;
        tokens.setState(first.token, 1).get()?;
    }
    chain.finish_block();
    let asset = |path: &str| {
        chain.http(&HttpRequest {
            host: format!("{}.psibase.io", Wrapper::SERVICE),
            method: "GET".into(),
            target: path.into(),
            contentType: "".into(),
            body: Vec::new().into(),
            headers: vec![HttpHeader::new("Accept-Encoding", "identity")],
        })
    };
    let page = asset("/")?;
    assert_eq!(page.status, 200);
    assert!(String::from_utf8(page.body)?.contains("LuckyBlock"));
    for path in ["/pow.wasm", "/client/client-plugin.wasm"] {
        let wasm = asset(path)?;
        assert_eq!(wasm.status, 200, "{path}");
        assert!(wasm.body.starts_with(b"\0asm"), "{path}");
    }
    let reply: serde_json::Value = chain.graphql(
        Wrapper::SERVICE,
        r#"{ challenge(owner: "alice") { active difficulty epoch ownerSequence targetSharesPerBlock ticket } }"#,
    )?;
    let web_challenge = &reply["data"]["challenge"];
    let ticket: String = first.claimData.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(web_challenge["ticket"], ticket, "{reply}");
    assert_eq!(web_challenge["targetSharesPerBlock"], 100);
    assert_eq!(web_challenge["difficulty"], first.difficulty);
    assert_eq!(web_challenge["active"], true);
    chain.start_block();
    let (nonces, weight, invalid, best) = mine(&first.claimData, 3);
    assert!(weight >= 3 * WEIGHT_SCALE);
    let batch = |sender, list: &[u64], total, actions| {
        submit(
            &chain,
            sender,
            &first.claimData,
            list,
            total,
            best,
            best.0,
            actions,
        )
        .error_text()
    };
    // All-or-nothing. Neither a duplicated winner nor an overstated
    // aggregate may earn anything or consume the account sequence.
    let mut false_winner = best.0;
    false_winner[31] ^= 1;
    // The computation verifier is deliberately chain-agnostic. Even a
    // genuine winning batch for an otherwise identical foreign round must
    // fail in the app when only the chain ID used to derive its seed differs.
    let status = chain
        .kv_get::<psibase::StatusRow, _>(psibase::DbId::Native, &psibase::status_key())?
        .unwrap();
    let mut foreign_chain = status.chainId;
    foreign_chain[0] ^= 1;
    let mut foreign = decode_claim(&first.claimData).unwrap();
    foreign.seed =
        wasm_pow_proof::round_seed(&foreign_chain, &first.anchor, first.round, &first.parent);
    assert_ne!(foreign.seed, first.seed);
    let other = wasm_pow_proof::encode_claim(&foreign);
    let (foreign_nonces, foreign_weight, _, foreign_best) = mine(&other, 1);
    let replay = submit(
        &chain,
        alice,
        &other,
        &foreign_nonces,
        foreign_weight,
        foreign_best,
        foreign_best.0,
        1,
    );
    assert!(replay
        .action_traces
        .iter()
        .any(|t| t.action.service == VERIFY_WASM_POW && t.error.is_none()));
    assert!(replay
        .error_text()
        .unwrap()
        .contains("batch does not match"));

    // A valid computation for a different program cannot earn credit.
    // A custom section changes the program hash while preserving its result.
    let mut other_code = program(&first.seed);
    other_code.extend_from_slice(&[0, 2, 1, b'x']);
    let mismatch = submit_program(
        &chain,
        alice,
        &first.claimData,
        &nonces,
        weight,
        best,
        best.0,
        1,
        &other_code,
    );
    assert!(mismatch
        .action_traces
        .iter()
        .any(|t| t.action.service == VERIFY_WASM_POW && t.error.is_none()));
    assert!(mismatch
        .error_text()
        .unwrap()
        .contains("batch does not match"));
    // A correct proof with a forged digest in the action fails on the serial path.
    assert!(submit(
        &chain,
        alice,
        &first.claimData,
        &nonces,
        weight,
        best,
        false_winner,
        1
    )
    .error_text()
    .is_some());
    assert!(batch(alice, &nonces, weight + 1, 1).is_some());
    assert!(batch(alice, &[nonces[0], nonces[0], nonces[2]], weight, 1).is_some());
    assert!(batch(alice, &[invalid], WEIGHT_SCALE, 1).is_some());
    assert!(batch(bob, &nonces, weight, 1).is_some());
    assert!(batch(alice, &nonces, weight, 2).is_some());
    chain.start_block();
    assert_eq!(query(alice).ownerSequence, first.ownerSequence);
    assert_eq!(batch(alice, &nonces, weight, 1), None);
    chain.start_block();
    assert!(batch(alice, &nonces, weight, 1).is_some());

    let second = query(alice);
    assert_eq!(second.ownerSequence, first.ownerSequence + 1);
    let (valid, second_weight, _, second_best) = mine(&second.claimData, wasm_pow_proof::MAX_BATCH);
    assert_eq!(valid.len(), 100);
    let trace = submit(
        &chain,
        alice,
        &second.claimData,
        &valid,
        second_weight,
        second_best,
        second_best.0,
        1,
    );
    assert_eq!(trace.error_text(), None);
    let verifier = trace
        .action_traces
        .iter()
        .find(|t| t.action.service == VERIFY_WASM_POW)
        .expect("missing verifySys trace");
    assert!(verifier
        .inner_traces
        .iter()
        .all(|t| !matches!(&t.inner, psibase::InnerTraceEnum::ActionTrace(_))));
    println!(
        "verify-wsm checked 100 shares in {} ns",
        verifier.total_time.ticks()
    );
    let alice_weight = weight + second_weight;
    let bob_ticket = query(bob);
    let (valid, bob_weight, _, bob_best) = mine(&bob_ticket.claimData, 1);
    assert_eq!(
        submit(
            &chain,
            bob,
            &bob_ticket.claimData,
            &valid,
            bob_weight,
            bob_best,
            bob_best.0,
            1
        )
        .error_text(),
        None
    );
    let total = alice_weight + bob_weight;
    assert!(Wrapper::push_from(&chain, alice)
        .claim(first.rewardEpoch)
        .get()
        .is_err());

    // Include every batch admitted up to the hard close. A later tick
    // cannot change a parent once miners have its child challenge.
    at(first.expiresAt - 1);
    assert!(query(bob).active);
    Wrapper::push_from(&chain, alice).tick().get()?;
    assert!(Wrapper::push_from(&chain, alice).powHead().get()?.is_none());
    at(first.expiresAt);
    assert!(!query(alice).active);
    Wrapper::push_from(&chain, alice).tick().get()?;
    let head = Wrapper::push_from(&chain, alice).powHead().get()?.unwrap();
    let expected = [
        (best.0, alice.value, first.ownerSequence, best.1),
        (
            second_best.0,
            alice.value,
            second.ownerSequence,
            second_best.1,
        ),
        (bob_best.0, bob.value, bob_ticket.ownerSequence, bob_best.1),
    ]
    .into_iter()
    .min()
    .unwrap();
    assert_eq!(head.winner.rank(), expected);
    assert_eq!(head.height, 1);
    assert_eq!(head.round, first.round);
    assert_eq!(head.seed, first.seed);
    assert_eq!(head.anchor, first.anchor);
    assert_eq!(head.parent, [0; 32]);
    assert_eq!(
        head.seed,
        wasm_pow_proof::round_seed(&head.chainId, &head.anchor, head.round, &head.parent)
    );
    let replay =
        verify_wasm_pow::verify_ticket(&decode_claim(&head.ticket()).unwrap(), head.winner.nonce)
            .unwrap();
    assert_eq!(replay.digest, head.winner.digest);

    let child = query(bob);
    assert_eq!(child.parent, head.winner.digest);
    assert_eq!(child.powHeight, 1);
    assert_eq!(
        child.seed,
        wasm_pow_proof::round_seed(&head.chainId, &child.anchor, child.round, &child.parent)
    );
    // Let an empty round elapse. The next winner still points to the first.
    at(child.expiresAt);
    Wrapper::push_from(&chain, bob).tick().get()?;
    let third = query(bob);
    assert_eq!(third.parent, head.winner.digest);
    assert_eq!(third.powHeight, 1);
    assert_ne!(third.seed, child.seed);
    // The new program is usable in the very same block as tick.
    let (old_nonces, old_weight, _, old_best) = mine(&child.claimData, 1);
    assert!(submit(
        &chain,
        bob,
        &child.claimData,
        &old_nonces,
        old_weight,
        old_best,
        old_best.0,
        1
    )
    .error_text()
    .is_some());
    let (child_nonces, child_weight, _, child_best) = mine(&third.claimData, 2);
    assert_eq!(
        submit(
            &chain,
            bob,
            &third.claimData,
            &child_nonces,
            child_weight,
            child_best,
            child_best.0,
            1
        )
        .error_text(),
        None
    );
    let bonus = if third.rewardEpoch == first.rewardEpoch {
        child_weight
    } else {
        0
    };
    let total = total + bonus;
    at(third.expiresAt);
    Wrapper::push_from(&chain, bob).tick().get()?;
    Wrapper::push_from(&chain, alice).tick().get()?;
    let tip = Wrapper::push_from(&chain, bob).powHead().get()?.unwrap();
    assert_eq!(verify_seq(), initial_verify_seq);
    assert_eq!(tip.height, 2);
    assert_eq!(tip.round, third.round);
    assert_eq!(tip.parent, head.winner.digest);
    assert_eq!(tip.winner.digest, child_best.0);
    assert_eq!(tip.ticket().as_slice(), third.claimData);
    chain.finish_block();
    let history: serde_json::Value = chain.graphql(Wrapper::SERVICE,r#"{ powHead {height parent digest} first: powBlock(height:"1") {height round chainId anchor parent seed difficulty ticket nonce digest} second: powBlock(height:"2") {height round chainId anchor parent seed difficulty ticket nonce digest} }"#)?;
    let data = &history["data"];
    assert_eq!(data["powHead"]["height"], "2", "{history}");
    assert_eq!(data["first"]["digest"], data["second"]["parent"]);
    assert_eq!(data["powHead"]["digest"], data["second"]["digest"]);
    assert_eq!(data["first"]["ticket"].as_str().unwrap().len(), 98);
    println!(
        "Replay blocks {}",
        serde_json::json!([data["first"], data["second"]])
    );

    chain.start_block_after(MicroSeconds::from_ticks(301_000_000));
    Wrapper::push_from(&chain, alice)
        .claim(first.rewardEpoch)
        .get()?;
    Wrapper::push_from(&chain, bob)
        .claim(first.rewardEpoch)
        .get()?;
    let balance = |owner| {
        Tokens::push_from(&chain, owner)
            .getBalance(first.token, owner)
            .get()
            .unwrap()
    };
    let alice_units = crate::REWARD_UNITS * alice_weight / total;
    assert_eq!(balance(alice).value, alice_units);
    assert_eq!(balance(bob).value, crate::REWARD_UNITS - alice_units);
    chain.finish_block();
    let reply: serde_json::Value = chain.graphql(
        Wrapper::SERVICE,
        &format!(r#"{{ reward(owner: "alice", epoch: "{}") {{ claimed closed shares totalShares claimableUnits }} }}"#, first.rewardEpoch),
    )?;
    assert_eq!(
        reply["data"]["reward"],
        serde_json::json!({
            "claimed": true, "closed": true, "shares": alice_weight.to_string(), "totalShares": total.to_string(), "claimableUnits": "0"
        })
    );
    chain.start_block();
    assert!(Wrapper::push_from(&chain, alice)
        .claim(first.rewardEpoch)
        .get()
        .is_err());
    Ok(())
}

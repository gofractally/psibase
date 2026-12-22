//! The WasmPow page hashes in a Web Worker. This plugin reads the app's
//! challenge and sends evidence-backed actions for the signed-in account.
pub use wasmpow_client_api as api;

use api::{ApiHandler, Reward, Work};
use psibase::{AccountNumber, Checksum256};
use psibase_client_plugin::{envelope, host, kind, Error, Result};
use serde_json::Value;
use wasm_pow_proof::{
    batch_fuel, computation_claim, decode_claim, encode_claim, encode_proof, program,
    reward_weight, summary, validate_claim, ClaimData, CLAIM_LEN, MAX_BATCH, PROOF_LEN,
    VERIFY_WASM_POW,
};

struct WasmPow;

fn own_view_only() -> Result<()> {
    if host::origin() == host::service() && envelope::is_view(&host::sender()) {
        return Ok(());
    }
    Err(Error::new("this is for the WasmPow app's own view"))
}

fn signed_in() -> Result<(String, AccountNumber)> {
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "sign in to mine POW"));
    }
    let account = AccountNumber::from_exact(&user)
        .map_err(|_| Error::new("the signed-in account has no account name"))?;
    Ok((user, account))
}

async fn ask(query: String) -> Result<Value> {
    let text = host::query(query).await?;
    let mut answer: Value = serde_json::from_str(&text)
        .map_err(|_| Error::new("the WasmPow service did not answer a query"))?;
    if let Some(error) = answer["errors"].get(0) {
        return Err(Error::new(
            error["message"]
                .as_str()
                .unwrap_or("the WasmPow service refused a query")
                .to_string(),
        ));
    }
    Ok(answer["data"].take())
}

fn text(value: &Value, name: &str) -> Result<String> {
    value[name]
        .as_str()
        .map(str::to_string)
        .or_else(|| value[name].as_u64().map(|v| v.to_string()))
        .ok_or_else(|| Error::new(format!("the WasmPow answer has no {name}")))
}

fn number(value: &Value, name: &str) -> Result<u64> {
    value[name]
        .as_u64()
        .or_else(|| value[name].as_str().and_then(|s| s.parse().ok()))
        .ok_or_else(|| Error::new(format!("the WasmPow answer has no {name}")))
}

fn unhex<const N: usize>(hex: &str, field: &str) -> Result<[u8; N]> {
    let invalid = || Error::new(format!("the {field} must be {N} bytes of hex"));
    if hex.len() != 2 * N || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid());
    }
    let mut bytes = [0; N];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).map_err(|_| invalid())?;
    }
    Ok(bytes)
}

fn own_ticket(ticket: &str, owner: AccountNumber) -> Result<ClaimData> {
    let bytes = unhex::<CLAIM_LEN>(ticket, "work ticket")?;
    let claim = decode_claim(&bytes).map_err(Error::new)?;
    if claim.owner != owner {
        return Err(Error::new("the work ticket is for another account"));
    }
    Ok(claim)
}

fn parse_work(value: &Value, user: String, owner: AccountNumber) -> Result<Work> {
    if value.is_null() {
        return Ok(Work {
            account: user,
            ..Work::default()
        });
    }
    let ticket = text(value, "ticket")?.to_ascii_lowercase();
    let claim = own_ticket(&ticket, owner)?;
    let seed = text(value, "seed")?.to_ascii_lowercase();
    if unhex::<32>(&seed, "seed")? != claim.seed {
        return Err(Error::new("the work ticket does not carry the stated seed"));
    }
    if number(value, "difficulty")? != u64::from(claim.difficulty) {
        return Err(Error::new(
            "the work ticket does not carry the stated difficulty",
        ));
    }
    if claim.sequence != number(value, "ownerSequence")? {
        return Err(Error::new("the work ticket has another sequence"));
    }
    Ok(Work {
        active: value["active"].as_bool().unwrap_or(false),
        account: user,
        ticket,
        seed,
        difficulty: claim.difficulty,
        round: text(value, "round")?,
        expires_at: text(value, "expiresAt")?,
        epoch: text(value, "epoch")?,
        target_shares_per_block: number(value, "targetSharesPerBlock")? as u32,
        token: number(value, "token")? as u32,
        owner_sequence: claim.sequence.to_string(),
        block_num: number(value, "blockNum")? as u32,
    })
}

// The verifier gets the ticket and all nonces. The action carries the
// winning digest so the service can check the commitment in the claim.
struct Submission {
    evidence: host::Evidence,
    best_digest: Checksum256,
    summary: [u8; 13],
    input_hash: Checksum256,
}

fn batch_evidence(
    owner: AccountNumber,
    ticket: &str,
    nonces: &[String],
    digests: &[String],
) -> Result<Submission> {
    let count = nonces.len();
    if !(1..=MAX_BATCH).contains(&count) || count != digests.len() {
        return Err(Error::new(format!(
            "submit 1 to {MAX_BATCH} nonces with matching digests"
        )));
    }
    let ticket = own_ticket(ticket, owner)?;
    validate_claim(&ticket).map_err(Error::new)?;
    let mut proof = Vec::with_capacity(CLAIM_LEN + count * PROOF_LEN);
    proof.extend_from_slice(&encode_claim(&ticket));
    let mut previous = None;
    let mut total = 0;
    let mut best = ([u8::MAX; 32], u64::MAX);
    for (nonce, digest) in nonces.iter().zip(digests) {
        if !nonce.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Error::new("invalid work nonce"));
        }
        let nonce = nonce
            .parse::<u64>()
            .map_err(|_| Error::new("invalid work nonce"))?;
        if previous.is_some_and(|prev| nonce <= prev) {
            return Err(Error::new("work nonces must be strictly increasing"));
        }
        previous = Some(nonce);
        let digest = unhex(digest, "result digest")?;
        let weight = reward_weight(&digest, ticket.difficulty);
        if weight == 0 {
            return Err(Error::new("a result digest missed the required difficulty"));
        }
        total += weight;
        // Compare the full big-endian digest, breaking ties by numeric nonce.
        best = best.min((digest, nonce));
        proof.extend_from_slice(&encode_proof(nonce));
    }
    let (best_digest, best_nonce) = best;
    let summary = summary(count, total, best_nonce);
    let code = program(&ticket.seed);
    let input_hash = psibase::sha256(&proof);
    let claim = computation_claim(
        &psibase::sha256(&code),
        &input_hash,
        &ticket,
        &summary,
        &best_digest,
    );
    let proof = psibase::verify_wasm::Request {
        code: &code,
        input: &proof,
        fuel: batch_fuel(count as u8),
    }
    .proof()
    .map_err(Error::new)?;
    let evidence = host::Evidence {
        verify_service: VERIFY_WASM_POW.to_string(),
        claim: claim.to_vec(),
        proof,
    };
    Ok(Submission {
        evidence,
        best_digest,
        summary,
        input_hash,
    })
}

impl ApiHandler for WasmPow {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        Ok(())
    }

    async fn work(&self) -> Result<Work> {
        own_view_only()?;
        let (user, owner) = signed_in()?;
        let data = ask(format!("query {{ challenge(owner: \"{owner}\") {{ ticket seed difficulty round expiresAt active epoch targetSharesPerBlock token ownerSequence blockNum }} }}")).await?;
        parse_work(&data["challenge"], user, owner)
    }

    async fn tick(&self) -> Result<()> {
        own_view_only()?;
        signed_in()?;
        let mut transaction = host::transaction();
        transaction.add("tick", psio::to_pssz(&()));
        transaction.submit().await?;
        Ok(())
    }

    async fn submit(&self, ticket: String, nonce: String, digest: String) -> Result<String> {
        self.submit_batch(ticket, vec![nonce], vec![digest]).await
    }

    async fn submit_batch(
        &self,
        ticket: String,
        nonces: Vec<String>,
        digests: Vec<String>,
    ) -> Result<String> {
        own_view_only()?;
        let (_, owner) = signed_in()?;
        let Submission {
            evidence,
            best_digest,
            summary,
            input_hash,
        } = batch_evidence(owner, &ticket, &nonces, &digests)?;
        let mut transaction = host::transaction();
        transaction.add("submit", psio::to_pssz(&(best_digest, summary, input_hash)));
        transaction.evidence(evidence.verify_service, evidence.claim, evidence.proof);
        Ok(transaction.submit().await?.id)
    }

    async fn reward(&self, epoch: String) -> Result<Reward> {
        own_view_only()?;
        let (_, owner) = signed_in()?;
        let epoch = epoch
            .parse::<u64>()
            .map_err(|_| Error::new("invalid reward epoch"))?;
        let data = ask(format!("query {{ reward(owner: \"{owner}\", epoch: \"{epoch}\") {{ epoch shares totalShares closed claimed claimableUnits token }} }}")).await?;
        let value = &data["reward"];
        if value.is_null() {
            return Ok(Reward {
                epoch: epoch.to_string(),
                ..Reward::default()
            });
        }
        Ok(Reward {
            available: true,
            epoch: text(value, "epoch")?,
            shares: text(value, "shares")?,
            total_shares: text(value, "totalShares")?,
            closed: value["closed"].as_bool().unwrap_or(false),
            claimed: value["claimed"].as_bool().unwrap_or(false),
            claimable_units: text(value, "claimableUnits")?,
            token: number(value, "token")? as u32,
        })
    }

    async fn claim(&self, epoch: String) -> Result<String> {
        own_view_only()?;
        signed_in()?;
        let epoch = epoch
            .parse::<u64>()
            .map_err(|_| Error::new("invalid reward epoch"))?;
        let mut transaction = host::transaction();
        transaction.add("claim", psio::to_pssz(&(epoch,)));
        Ok(transaction.submit().await?.id)
    }
}

psibase_client_plugin::export! {
    interfaces: [api::api::Tag],
    tables: [],
    dispatch: |m: psibase_client_plugin::Incoming| async move { api::api_dispatch(&WasmPow, &m.method, &m.body).await },
}

#[cfg(test)]
mod tests {
    use super::*;
    use wasm_pow_proof::{parse_summary, MAX_WEIGHT};

    const OWNER: AccountNumber = AccountNumber::new(1);
    // The browser miner's seed [1; 32], difficulty 4, owner 1, sequence 7.
    const TICKET: &str = concat!(
        "0101010101010101010101010101010101010101010101010101010101010101",
        "04",
        "0100000000000000",
        "0700000000000000"
    );

    #[test]
    fn browser_results_encode_as_one_compact_claim() {
        let nonces = ["14", "20", "21"].map(String::from);
        let digests = [
            "0e47b41cae2c61643d43a9d9f57381d5560cc1dc0f871d6020ef5bfbd8f896e0",
            "053f57618d1724a6f6226ce42312fe083856caca6d4795ee591f470d8a8cafec",
            "0abc54ef95129519189b58a3c04e53b2b20e6f6d12a9a7cbd55f665fb53668be",
        ]
        .map(String::from);
        let Submission {
            evidence: piece,
            best_digest: best,
            summary,
            input_hash,
        } = batch_evidence(OWNER, TICKET, &nonces, &digests).unwrap();
        assert_eq!(best, unhex::<32>(&digests[1], "digest").unwrap());
        assert_eq!(piece.verify_service, "verify-wsm");
        let request = psibase::verify_wasm::Request::parse(&piece.proof).unwrap();
        assert_eq!(request.fuel, 12_000_000);
        assert_eq!(request.code, program(&[1; 32]));
        assert_eq!(input_hash, psibase::sha256(request.input));
        assert_eq!(parse_summary(&summary).unwrap(), (3, 56598, 20));
        assert_eq!(
            piece.claim,
            computation_claim(
                &psibase::sha256(request.code),
                &input_hash,
                &own_ticket(TICKET, OWNER).unwrap(),
                &summary,
                &best
            )
        );
        assert_eq!(
            request.input[..CLAIM_LEN],
            unhex::<49>(TICKET, "ticket").unwrap()
        );
        assert_eq!(
            request.input[CLAIM_LEN..],
            [14u64, 20, 21].map(u64::to_le_bytes).concat()
        );
        assert_eq!(host::evidence_out_of_bounds(&[piece]), None);
    }

    #[test]
    fn capped_weights_still_select_the_lowest_digest_then_the_smallest_nonce() {
        let nonces = ["7", "255", "256"].map(String::from);
        let digests = [2, 1, 1].map(|n| format!("{n:064x}"));
        let Submission {
            evidence: piece,
            best_digest: best,
            summary,
            input_hash,
        } = batch_evidence(OWNER, TICKET, &nonces, &digests).unwrap();
        let request = psibase::verify_wasm::Request::parse(&piece.proof).unwrap();
        assert_eq!(input_hash, psibase::sha256(request.input));
        let (size, weight, winner) = parse_summary(&summary).unwrap();
        assert_eq!(size, 3);
        assert_eq!(weight, 3 * MAX_WEIGHT);
        assert_eq!(best, unhex::<32>(&digests[1], "digest").unwrap());
        assert_eq!(winner, 255);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn single_and_batch_api_send_one_action_and_one_evidence() {
        use psibase_client_plugin::rt::testing as broker;

        let ticket = TICKET.to_string();
        let nonce = "123".to_string();
        let digest = "01".repeat(32);
        let single = psio::to_pssz(&(ticket.clone(), nonce.clone(), digest.clone()));
        let batch = psio::to_pssz(&(ticket, vec![nonce], vec![digest]));
        let send = |method: &str, body| {
            broker::reset();
            broker::login(__dispatcher, &OWNER.to_string(), api::SERVICE, "c0ffee");
            broker::sent();
            broker::request(__dispatcher, "wasmpow/view", 1, method, body);
            let sent = broker::sent();
            assert_eq!(sent.len(), 1, "{sent:?}");
            assert_eq!(sent[0].method, "submit_with");
            let tx = psio::from_pssz::<host::api::args::submit_with>(&sent[0].body).unwrap();
            assert_eq!(tx.actions.len(), 1);
            assert_eq!(tx.actions[0].method, "submit");
            let (digest, summary, input_hash) =
                psio::from_pssz::<(Checksum256, [u8; 13], Checksum256)>(&tx.actions[0].data)
                    .unwrap();
            assert_eq!(digest, [1; 32]);
            let request = psibase::verify_wasm::Request::parse(&tx.evidence[0].proof).unwrap();
            assert_eq!(psibase::sha256(request.input), input_hash);
            assert_eq!(
                tx.evidence[0].claim,
                computation_claim(
                    &psibase::sha256(request.code),
                    &input_hash,
                    &own_ticket(TICKET, OWNER).unwrap(),
                    &summary,
                    &digest
                )
            );
            assert_eq!(tx.evidence.len(), 1);
            (tx.evidence, summary)
        };
        assert_eq!(send("submit", single), send("submit_batch", batch));

        let nonces = ["8", "10", "11"].map(String::from).to_vec();
        let digests = ["02", "01", "03"].map(|byte| byte.repeat(32)).to_vec();
        let multi = psio::to_pssz(&(TICKET.to_owned(), nonces, digests));
        let (_, summary) = send("submit_batch", multi);
        let (count, _, winner) = parse_summary(&summary).unwrap();
        assert_eq!(count, 3);
        assert_eq!(winner, 10);
    }

    #[test]
    fn single_and_largest_batch_fit_host_limits() {
        for count in [1, MAX_BATCH] {
            let nonces: Vec<_> = (0..count)
                .map(|i| (u64::MAX - (count - i - 1) as u64).to_string())
                .collect();
            let digests: Vec<_> = (0..count).rev().map(|i| format!("{i:064x}")).collect();
            let Submission {
                evidence: piece,
                best_digest: best,
                summary,
                input_hash,
            } = batch_evidence(OWNER, TICKET, &nonces, &digests).unwrap();
            let request = psibase::verify_wasm::Request::parse(&piece.proof).unwrap();
            assert_eq!(input_hash, psibase::sha256(request.input));
            let (size, weight, winner) = parse_summary(&summary).unwrap();
            assert_eq!(size, count);
            assert_eq!(weight, count as u64 * MAX_WEIGHT);
            assert_eq!(winner, u64::MAX);
            assert_eq!(best, [0; 32]);
            assert_eq!(request.input.len(), CLAIM_LEN + count * PROOF_LEN);
            assert!(piece.proof.ends_with(&u64::MAX.to_le_bytes()));
            assert_eq!(host::evidence_out_of_bounds(&[piece]), None);
        }
    }

    #[test]
    fn invalid_batches_are_rejected_before_submission() {
        let digests = vec!["00".repeat(32); MAX_BATCH + 1];
        let nonces: Vec<_> = (0..=MAX_BATCH).map(|i| i.to_string()).collect();
        assert!(batch_evidence(OWNER, TICKET, &[], &[]).is_err());
        assert!(batch_evidence(OWNER, TICKET, &nonces, &digests).is_err());
        assert!(batch_evidence(OWNER, TICKET, &nonces[..2], &digests[..1]).is_err());
        assert!(
            batch_evidence(AccountNumber::new(2), TICKET, &nonces[..1], &digests[..1]).is_err()
        );
        for bad in [
            ["1", "01"],
            ["11", "7"],
            ["1", "18446744073709551616"],
            ["0", "+1"],
        ] {
            assert!(batch_evidence(OWNER, TICKET, &bad.map(String::from), &digests[..2]).is_err());
        }
        for bad in ["ff".repeat(32), "zz".repeat(32), "00".repeat(31)] {
            assert!(
                batch_evidence(OWNER, TICKET, &nonces[..2], &[digests[0].clone(), bad]).is_err()
            );
        }
    }
}

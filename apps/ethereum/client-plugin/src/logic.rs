//! Everything of the plugin that needs no host and is not a query: an
//! Ethereum address as a person writes it, the Ethereum calls the plugin
//! describes but never sends, and the proof steps `prove` publishes.

use crate::api::{eth, EthCall, WEI_PER_UNIT};
use crate::queries;
use psibase_client_plugin::{Error, Result};
use serde::Deserialize;

// ---------------------------------------------------------------- addresses

/// An Ethereum address a person typed: 40 hex digits, with or without
/// `0x`. Answers the 40 digits in lower case.
pub fn address(text: &str) -> Result<String> {
    let text = text.trim();
    let hex = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .unwrap_or(text);
    if hex.len() != 40 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::new("an Ethereum address is 0x and 40 hex digits"));
    }
    Ok(hex.to_lowercase())
}

// ---------------------------------------------------------------- Ethereum calls

/// The selector of the vault's `deposit(uint64)`.
pub const DEPOSIT_SELECTOR: [u8; 4] = [0x13, 0x76, 0x58, 0x38];
/// The selector of the vault's `claimFor(address,address)`: the coin (all
/// zeros: ETH) and the recipient.
pub const CLAIM_SELECTOR: [u8; 4] = [0xb4, 0xba, 0x9e, 0x11];

fn open(bridge: &queries::Bridge) -> Result<()> {
    if bridge.paused {
        return Err(Error::new("the bridge is paused"));
    }
    Ok(())
}

/// `vault.deposit(uint64 recipient)` with `units` of ETH: the recipient is
/// the signed-in account's number, so the credit can go to nobody else.
pub fn deposit_call(bridge: &queries::Bridge, user: &str, units: u64) -> Result<EthCall> {
    open(bridge)?;
    // (The empty name is account 0: nobody.)
    let account = psibase::AccountNumber::from_exact(user)
        .ok()
        .filter(|account| account.value != 0)
        .ok_or_else(|| Error::new("a deposit is credited to the account that is signed in"))?;
    if units == 0 {
        return Err(Error::new("an amount is more than nothing"));
    }
    let mut data = DEPOSIT_SELECTOR.to_vec();
    data.extend_from_slice(&[0; 24]);
    data.extend_from_slice(&account.value.to_be_bytes());
    Ok(EthCall {
        chain_id: bridge.chain_id,
        to: bridge.vault.clone(),
        value_wei: (units as u128 * WEI_PER_UNIT).to_string(),
        data,
        text: format!(
            "Deposit {} into the vault, to be credited to {user}",
            eth(units)
        ),
    })
}

/// `vault.execute(...)` for a batch that has two signatures: the call the
/// bridge itself made of them (`call`, hex). `eth`: ETH's token, by which
/// the batch's payments of ETH are told for the words.
pub fn batch_call(
    bridge: &queries::Bridge,
    eth: u32,
    batch: &queries::Batch,
    detail: &queries::BatchDetail,
) -> Result<EthCall> {
    open(bridge)?;
    if batch.status != crate::api::batch_status::OUTSTANDING {
        return Err(Error::new("that batch is settled already"));
    }
    if detail.call.is_empty() {
        return Err(Error::new("that batch does not have two signatures yet"));
    }
    let data =
        bytes_of(&detail.call).ok_or_else(|| Error::new("the batch's call could not be read"))?;
    let (count, total) = batch.of(eth);
    let recipients = |count: usize| {
        if count == 1 {
            "recipient"
        } else {
            "recipients"
        }
    };
    // (What it pays of another coin is said plainly, as a count: its
    // amounts are the coin's own units, which are not shown here yet.)
    let others = batch.payments.len() - count as usize;
    let mut text = format!(
        "Execute batch {}: {} to {count} {}",
        batch.nonce,
        crate::api::eth(total),
        recipients(count as usize)
    );
    if others > 0 {
        text.push_str(&format!(
            ", and other coins to {others} {}",
            recipients(others)
        ));
    }
    Ok(EthCall {
        chain_id: bridge.chain_id,
        to: bridge.vault.clone(),
        value_wei: "0".to_string(),
        data,
        text,
    })
}

/// `vault.claimFor(address coin, address recipient)` for ETH (the coin of
/// all zeros): what batches kept of ETH for the recipient.
pub fn claim_call(bridge: &queries::Bridge, recipient: &str) -> Result<EthCall> {
    open(bridge)?;
    let recipient = address(recipient)?;
    let mut data = CLAIM_SELECTOR.to_vec();
    data.extend_from_slice(&[0; 32]);
    data.extend_from_slice(&[0; 12]);
    data.extend_from_slice(&bytes_of(&recipient).expect("forty hex digits"));
    Ok(EthCall {
        chain_id: bridge.chain_id,
        to: bridge.vault.clone(),
        value_wei: "0".to_string(),
        data,
        text: format!("Collect what batches kept of ETH for 0x{recipient}"),
    })
}

/// The bytes hex digits say; none: they are not whole bytes of hex.
pub fn bytes_of(hex: &str) -> Option<Vec<u8>> {
    if hex.len() % 2 != 0 || !hex.is_ascii() {
        return None;
    }
    (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).ok())
        .collect()
}

// ---------------------------------------------------------------- proofs

/// The chain's verify service that checks Ethereum evidence: the relay's
/// validator. It is the RELAY's, so this plugin never names it in
/// evidence itself (a host takes it only from the relay's own plugin):
/// the relay's plugin attaches a step's proof to the transaction this
/// plugin opens (`ethrelay_client_api`'s `attach`, gofractally/psibase#2954).
pub const VERIFY_SERVICE: &str = ethrelay_client_api::VALIDATOR;
/// The most bytes of a step's text (a witness, a fact and what names them).
pub const MAX_STEP: usize = 262_144;
/// The most bytes of what `prove` is handed (what a terminal's client
/// hands a view of a file, `term::MAX_FILE`).
pub const MAX_STEPS_TEXT: usize = 512 * 1024;
/// The most steps in what `prove` is handed: a finality update, the
/// headers back to a receipt's block (a proof source walks at most 128),
/// and the receipts.
pub const MAX_STEPS: usize = 136;
/// The most bytes of a fact, as the bridge's service takes it.
pub const MAX_FACT: usize = 32_768;

/// One proof step, ready to send: the bridge's action and the evidence
/// its transaction carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proof {
    /// The bridge's action: `relay`, `deposit` or `complete`.
    pub method: &'static str,
    /// Its arguments, packed as the service takes them.
    pub args: Vec<u8>,
    /// The fact, as the relay's JSON: what the action carries, and what
    /// the relay's plugin is handed with the proof.
    pub fact: String,
    /// The claim the relay's validator (`ethrelay+255`) checks: the fact's commitment, 32 bytes.
    pub claim: Vec<u8>,
    /// The proof for it: the witness, as JSON.
    pub proof: Vec<u8>,
    /// What was published, in words.
    pub text: String,
}

/// Reads what `prove` is handed into its steps, in order: one step, a
/// list of steps, or a proof source's answer (`{"steps": [...]}`, whose
/// other members are the source's own; one that says `"pending": true`
/// has nothing to publish yet and says why in `message`).
pub fn proofs(text: &str) -> Result<Vec<Proof>> {
    if text.len() > MAX_STEPS_TEXT {
        return Err(Error::new(format!(
            "what is published at once is at most {MAX_STEPS_TEXT} bytes: this is {}",
            text.len()
        )));
    }
    let not_steps = |e: String| {
        Error::new(format!(
            "this is not a proof step (a fact and its witness, as JSON): {e}"
        ))
    };
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| not_steps(e.to_string()))?;
    let steps = match value {
        serde_json::Value::Array(steps) => steps,
        serde_json::Value::Object(mut answer)
            if answer.contains_key("steps") || answer.contains_key("pending") =>
        {
            if answer.get("pending").and_then(|p| p.as_bool()) == Some(true) {
                let why = answer
                    .get("message")
                    .and_then(|m| m.as_str())
                    .unwrap_or("nothing to publish yet");
                return Err(Error::new(format!(
                    "the proof source says it is not ready: {}",
                    why.chars().take(200).collect::<String>()
                )));
            }
            match answer.remove("steps") {
                Some(serde_json::Value::Array(steps)) => steps,
                _ => return Err(not_steps("`steps` is a list".to_string())),
            }
        }
        step => vec![step],
    };
    if steps.is_empty() {
        return Err(Error::new("there is nothing to publish: the proof source gave no step (what it proves may be on the chain already)"));
    }
    if steps.len() > MAX_STEPS {
        return Err(Error::new(format!(
            "at most {MAX_STEPS} steps are published at once: these are {}",
            steps.len()
        )));
    }
    let count = steps.len();
    steps
        .into_iter()
        .enumerate()
        .map(|(n, step)| {
            proof(step).map_err(|e| {
                if count == 1 {
                    e
                } else {
                    Error::new(format!("step {} of {count}: {}", n + 1, e.text()))
                }
            })
        })
        .collect()
}

/// Reads one step (`{"fact", "witness", "block"?, "batch"?, "child"?}`)
/// into the action and the evidence. The fact is read and written back by
/// the code the bridge's service reads it with (`ethrelay-core`), so the
/// claim here is the claim the action will look for. Nothing of the
/// witness is checked here beyond its kind and size: that is
/// the relay's validator (`ethrelay+255`)'s work, on the chain.
fn proof(step: serde_json::Value) -> Result<Proof> {
    use ethrelay_core::Fact;
    // The witness is carried, not read: only its kind is looked at (its
    // content is the relay's validator (`ethrelay+255`)'s to read, and a typed copy of every
    // witness's shape would be most of this module).
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Step {
        fact: Fact,
        witness: serde_json::Value,
        block: Option<String>,
        batch: Option<u64>,
        child: Option<String>,
    }
    let step: Step = serde_json::from_value(step).map_err(|e| {
        Error::new(format!(
            "this is not a proof step (a fact and its witness, as JSON): {e}"
        ))
    })?;
    let kind =
        match &step.fact {
            Fact::Update(_) => "Update",
            Fact::Header(_) => "Header",
            Fact::Receipt(_) => "Receipt",
            Fact::Bootstrap(_) | Fact::Account(_) => return Err(Error::new(
                "this proof sets the bridge up: it is its operator's to publish, not a client's",
            )),
        };
    if step.witness.get("kind").and_then(|k| k.as_str()) != Some(kind)
        || step.witness.get("witness").is_none()
    {
        return Err(Error::new("the witness is not of the fact's kind"));
    }
    let proof = serde_json::to_vec(&step.witness).map_err(|e| Error::new(e.to_string()))?;
    if proof.len() > ethrelay_core::MAX_WITNESS {
        return Err(Error::new(format!(
            "a witness is at most {} bytes: this one is {}",
            ethrelay_core::MAX_WITNESS,
            proof.len()
        )));
    }
    let fact_json = serde_json::to_string(&step.fact).map_err(|e| Error::new(e.to_string()))?;
    if fact_json.len() > MAX_FACT {
        return Err(Error::new(format!(
            "a fact is at most {MAX_FACT} bytes: this one is {}",
            fact_json.len()
        )));
    }
    if proof.len() + fact_json.len() > MAX_STEP {
        return Err(Error::new(format!(
            "a proof step is at most {MAX_STEP} bytes"
        )));
    }
    let claim = step.fact.commitment().to_vec();
    // (The action's arguments take the text; the relay's plugin is handed the same.)
    let fact = fact_json.clone();
    let hash = |text: &str, what: &str| -> Result<String> {
        let hex = text.strip_prefix("0x").unwrap_or(text);
        if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::new(format!(
                "{what} is an Ethereum block's hash: 64 hex digits"
            )));
        }
        Ok(hex.to_ascii_lowercase())
    };
    let carried = format!(
        "a proof of {} bytes, checked by {VERIFY_SERVICE}",
        proof.len()
    );
    let (method, args, text) = match &step.fact {
        Fact::Update(update) => {
            if step.block.is_some() || step.batch.is_some() || step.child.is_some() {
                return Err(Error::new(
                    "a finality update names no block, batch or child",
                ));
            }
            // The service's `relay(fact_json: String, child: Option<String>)`.
            (
                "relay",
                psio::to_pssz(&(fact_json, None::<String>)),
                format!(
                    "Ethereum finality published: slot {} ({carried})",
                    update.finalized_slot
                ),
            )
        }
        Fact::Header(header) => {
            if step.block.is_some() || step.batch.is_some() {
                return Err(Error::new("a block header names no block or batch"));
            }
            let child = step
                .child
                .as_deref()
                .map(|child| hash(child, "the child"))
                .transpose()?;
            (
                "relay",
                psio::to_pssz(&(fact_json, child)),
                format!(
                    "Ethereum block {} published ({carried})",
                    header.block_number
                ),
            )
        }
        _ => {
            if step.child.is_some() {
                return Err(Error::new("a receipt names no child"));
            }
            let block = hash(
                step.block.as_deref().ok_or_else(|| {
                    Error::new("a receipt's proof names the Ethereum block it is in")
                })?,
                "the block",
            )?;
            match step.batch {
                // The service's `complete(batch: u64, block: String, fact_json: String)`.
                Some(batch) => (
                    "complete",
                    psio::to_pssz(&(batch, block, fact_json)),
                    format!("Batch {batch}'s execution on Ethereum published ({carried})"),
                ),
                // The service's `deposit(block: String, fact_json: String)`.
                None => (
                    "deposit",
                    psio::to_pssz(&(block, fact_json)),
                    format!("Deposit proof published ({carried})"),
                ),
            }
        }
    };
    Ok(Proof {
        method,
        args,
        fact,
        claim,
        proof,
        text,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_forty_hex_digits() {
        assert_eq!(
            address("0xAbCDEFabcdefABCDEF0123456789abcdefABCDEF").unwrap(),
            "abcdefabcdefabcdef0123456789abcdefabcdef"
        );
        assert!(address("abcdefabcdefabcdef0123456789abcdefabcdef").is_ok());
        for bad in [
            "",
            "0x",
            "0x123",
            "0xZZcdefabcdefabcdef0123456789abcdefabcdef",
            "abcdefabcdefabcdef0123456789abcdefabcdef00",
        ] {
            assert!(address(bad).is_err(), "{bad}");
        }
    }

    fn bridge() -> queries::Bridge {
        queries::Bridge {
            chain_id: 1337,
            vault: "ab".repeat(20),
            paused: false,
            fee_bps: 10,
            publisher_bps: 5000,
            withdrawal_fee: 1000,
            batch_size: 1,
            treasury: "treasury".to_string(),
            signers: vec![],
            batch: None,
        }
    }

    #[test]
    fn the_selectors_are_the_vaults_functions() {
        assert_eq!(
            ethrelay_core::keccak(b"deposit(uint64)")[..4],
            DEPOSIT_SELECTOR
        );
        assert_eq!(
            ethrelay_core::keccak(b"claimFor(address,address)")[..4],
            CLAIM_SELECTOR
        );
    }

    #[test]
    fn the_deposit_names_the_signed_in_account_and_an_exact_value() {
        let call = deposit_call(&bridge(), "alicesmith", 10_000_000).unwrap();
        assert_eq!(
            (call.chain_id, call.to.as_str()),
            (1337, "ab".repeat(20).as_str())
        );
        assert_eq!(call.value_wei, "100000000000000000");
        let alicesmith = psibase::AccountNumber::from_exact("alicesmith")
            .unwrap()
            .value;
        assert_eq!(call.data.len(), 36);
        assert_eq!(call.data[..4], DEPOSIT_SELECTOR);
        assert_eq!(call.data[4..28], [0; 24]);
        assert_eq!(call.data[28..], alicesmith.to_be_bytes());
        assert!(call.text.contains("0.10000000 ETH") && call.text.contains("alicesmith"));
        // Nobody signed in, nothing, and a stopped bridge: refused.
        assert!(deposit_call(&bridge(), "", 1).is_err());
        assert!(deposit_call(&bridge(), "alicesmith", 0).is_err());
        let stopped = queries::Bridge {
            paused: true,
            ..bridge()
        };
        assert!(deposit_call(&stopped, "alicesmith", 1).is_err());
    }

    #[test]
    fn collecting_and_executing_are_calls_anybody_may_send() {
        let claim = claim_call(&bridge(), &format!("0x{}", "CD".repeat(20))).unwrap();
        assert_eq!(claim.value_wei, "0");
        // (The coin, which is ETH: all zeros; then the recipient.)
        assert_eq!(claim.data.len(), 4 + 32 + 32);
        assert_eq!(claim.data[..4], CLAIM_SELECTOR);
        assert_eq!(claim.data[4..48], [0; 44]);
        assert_eq!(claim.data[48..], [0xcd; 20]);
        assert!(claim_call(&bridge(), "0x12").is_err());

        // (ETH's token is 7 here; 9 is another coin's.)
        let pays = |token: u32, units: u64| queries::Payment {
            token,
            receiver: "cd".repeat(20),
            units,
        };
        let batch = queries::Batch {
            nonce: 4,
            status: 0,
            gathered: 0b011,
            made: 1_700_000_000,
            settled: 0,
            block: String::new(),
            digest: "11".repeat(32),
            payments: vec![pays(7, 300_000), pays(7, 500_000)],
            signatures: vec!["51".repeat(65), "52".repeat(65)],
        };
        let detail = queries::BatchDetail {
            batch: batch.clone(),
            published: vec![true, true, false],
            call: "00ff10".to_string(),
        };
        let call = batch_call(&bridge(), 7, &batch, &detail).unwrap();
        assert_eq!(
            (call.data, call.value_wei.as_str()),
            (vec![0, 0xff, 0x10], "0")
        );
        assert_eq!(call.text, "Execute batch 4: 0.00800000 ETH to 2 recipients");
        let one = queries::Batch {
            payments: vec![pays(7, 800_000)],
            ..batch.clone()
        };
        assert_eq!(
            batch_call(&bridge(), 7, &one, &detail).unwrap().text,
            "Execute batch 4: 0.00800000 ETH to 1 recipient"
        );
        // What it pays of another coin is not in ETH's sum (its units are
        // the coin's own), and is said plainly.
        let mixed = queries::Batch {
            payments: vec![pays(9, 5_000_000), pays(7, 800_000), pays(9, 1)],
            ..batch.clone()
        };
        assert_eq!(
            batch_call(&bridge(), 7, &mixed, &detail).unwrap().text,
            "Execute batch 4: 0.00800000 ETH to 1 recipient, and other coins to 2 recipients"
        );
        let none_of_eth = queries::Batch {
            payments: vec![pays(9, 5_000_000)],
            ..batch.clone()
        };
        assert_eq!(
            batch_call(&bridge(), 7, &none_of_eth, &detail)
                .unwrap()
                .text,
            "Execute batch 4: 0.00000000 ETH to 0 recipients, and other coins to 1 recipient"
        );
        // Not two signatures yet, and settled already: refused.
        let unsigned = queries::BatchDetail {
            call: String::new(),
            ..detail.clone()
        };
        assert!(batch_call(&bridge(), 7, &batch, &unsigned).is_err());
        let settled = queries::Batch {
            status: 1,
            ..batch.clone()
        };
        assert!(batch_call(&bridge(), 7, &settled, &detail).is_err());
    }
}

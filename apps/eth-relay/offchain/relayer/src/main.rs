//! Build/sign a transaction containing independent Ethereum evidence claims.
//! Custody secrets are never used: --key is the relayer's Psibase auth key.

use psibase::*;
use serde::Deserialize;
use std::path::Path;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Bundle {
    actions: Vec<PrettyAction>,
    witnesses: Vec<ethrelay_core::Witness>,
}
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() == 3 && args[1] == "inspect" {
        let data = std::fs::read(&args[2])?;
        anyhow::ensure!(
            data.len() <= ethrelay_core::MAX_WITNESS,
            "Witness size limit"
        );
        let w: ethrelay_core::Witness = serde_json::from_slice(&data)?;
        let f = w.check().map_err(anyhow::Error::msg)?;
        println!(
            "{}",
            serde_json::json!({"fact":f,"claim":ethrelay_core::hex(f.commitment())})
        );
        return Ok(());
    }
    anyhow::ensure!(args.len()>=5,"Usage: eth-relayer inspect witness.json | submit NODE_URL bundle.json AUTH_KEY.pem [AUTH_KEY.pem ...]");
    anyhow::ensure!(args[1] == "submit", "Unknown command");
    let base: url::Url = args[2].parse()?;
    let data = std::fs::read(&args[3])?;
    anyhow::ensure!(data.len() <= 2_000_000, "Bundle size limit");
    let bundle: Bundle = serde_json::from_slice(&data)?;
    anyhow::ensure!(
        !bundle.actions.is_empty() && bundle.actions.len() <= 8 && bundle.witnesses.len() <= 8,
        "Bundle count limit"
    );
    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(10))
        .timeout(std::time::Duration::from_secs(150))
        .build()?;
    let mut schemas = SchemaMap::new();
    for action in &bundle.actions {
        let service: AccountNumber = action.service.into();
        if !schemas.contains_key(&service) {
            // A service deployed as an app folder registers no schema with
            // `packages`: its schema is the folder's server/service.schema.json.
            // ETH_RELAYER_SCHEMAS names such files, `service=path,service=path`.
            let from_file = std::env::var("ETH_RELAYER_SCHEMAS").ok().and_then(|list| {
                list.split(',').find_map(|entry| {
                    let (name, path) = entry.split_once('=')?;
                    (name == service.to_string()).then(|| path.to_string())
                })
            });
            let schema = match from_file {
                Some(path) => serde_json::from_slice(&std::fs::read(&path)?)?,
                None => {
                    as_json(
                        client.get(
                            services::packages::SERVICE
                                .url(&base)?
                                .join(&format!("/schema?service={service}"))?,
                        ),
                    )
                    .await?
                }
            };
            schemas.insert(service, schema);
        }
    }
    let actions = bundle
        .actions
        .into_iter()
        .map(|a| a.into_action(&schemas))
        .collect::<Result<Vec<_>, _>>()?;
    let mut keys = vec![];
    for path in &args[4..] {
        let path = Path::new(path);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let m = std::fs::symlink_metadata(path)?;
            anyhow::ensure!(
                m.is_file() && m.permissions().mode() & 0o077 == 0,
                "Auth key must be a private regular file (0600)"
            );
        }
        keys.push(load_private_key(
            path.to_str()
                .ok_or_else(|| anyhow::anyhow!("Auth key path must be UTF-8"))?,
        )?);
    }
    let mut claims: Vec<_> = keys.iter().map(|k| k.get_claim()).collect();
    let mut extra = vec![];
    for witness in bundle.witnesses {
        let f = witness.check().map_err(anyhow::Error::msg)?;
        claims.push(Claim {
            service: AccountNumber::from_exact(ethrelay_core::VALIDATOR).unwrap(),
            rawData: f.commitment().to_vec().into(),
        });
        let proof = serde_json::to_vec(&witness)?;
        anyhow::ensure!(
            proof.len() <= ethrelay_core::MAX_WITNESS,
            "Evidence size limit"
        );
        extra.push(proof.into());
    }
    // Validate potentially expensive witnesses before starting the TAPOS window.
    // HASH mode (gofractally/psibase#2512): the relayer is software that
    // signs and sends at once. The transaction expires eight seconds after
    // the HEAD BLOCK'S time, read with the reference block in one answer of
    // the node; this computer's clock is not read.
    let trx = Transaction {
        tapos: get_tapos_for_head(&base, client.clone())
            .await?
            .hash_tapos(),
        actions,
        claims,
    };
    let packed = psio::to_pssz(&trx);
    let mut proofs: Vec<Vec<u8>> = keys.iter().map(|k| k.sign(&packed).into()).collect();
    proofs.extend(extra);
    let signed = SignedTransaction {
        transaction: psio::pssz::Nested::unchecked(packed),
        proofs,
        subjectiveData: None,
    };
    let packed = psio::to_pssz(&signed);
    // A node trial-runs a transaction against its LAST HEAD, which can be a
    // block behind one this relayer's own previous transaction was applied
    // in (an update, then the deposit that needs it): such a refusal is of
    // an older block, not of this transaction. So a refused transaction is
    // sent again, twice at most, a block apart (the client's rule in
    // doc/src/specifications/app-architecture/client-plugins.md, until the
    // node says which block a trial ran on).
    let mut attempt = 0;
    let (status, body, reply) = loop {
        let response = client
            .post(
                services::transact::SERVICE
                    .url(&base)?
                    // `wait_for=block`: answered when the transaction is in a
                    // block, or at once with why it cannot be (gofractally/psibase#2419).
                    .join("/push_transaction?wait_for=block")?,
            )
            .header("Content-Type", "application/octet-stream")
            .header("Accept", "application/json")
            .body(packed.clone())
            .send()
            .await?;
        let status = response.status();
        let body = response.text().await?;
        // The reply says an outcome: "ok" when the transaction is in a block.
        let reply =
            serde_json::from_str::<serde_json::Value>(&body).unwrap_or(serde_json::Value::Null);
        let failed =
            !status.is_success() || reply.get("outcome").and_then(|o| o.as_str()) != Some("ok");
        if failed && attempt < 2 {
            attempt += 1;
            tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
            continue;
        }
        break (status, body, reply);
    };
    println!("{body}");
    anyhow::ensure!(status.is_success(), "Transaction rejected: {status}");
    let outcome = reply
        .get("outcome")
        .and_then(|o| o.as_str())
        .unwrap_or("no outcome in the reply");
    anyhow::ensure!(
        outcome == "ok",
        "Transaction not applied ({outcome}): {}",
        reply.get("error").unwrap_or(&serde_json::Value::Null)
    );
    // The block the transaction is in, for whoever reads next from another process.
    if let Some(block) = reply.get("block").and_then(|b| b.get("number")) {
        eprintln!("eth-relayer: applied in block {block}");
    }
    Ok(())
}

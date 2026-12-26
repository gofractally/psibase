//! Build/sign a transaction containing independent Ethereum evidence claims.
//! Custody secrets are never used: --key is the relayer's Psibase auth key.
//!
//! And make the evidence of finality from what Ethereum's nodes answer
//! (`bootstrap`, `update`): from a beacon node, and from Gloas from an
//! execution node as well, which is believed in nothing (`witness.rs`).

mod witness;

use psibase::*;
use serde::Deserialize;
use std::path::Path;

const USAGE: &str = "Usage: eth-relayer inspect witness.json
     | bootstrap NETWORK.json BEACON EXECUTION BLOCK_ROOT
     | update NETWORK.json BEACON EXECUTION EARLIER.json [PERIOD]
     | submit https://NODE bundle.json AUTH_KEY.pem [AUTH_KEY.pem ...]
BEACON and EXECUTION: the address (http:// or https://) of an Ethereum beacon node and of an
execution node, or a file holding what one answered.
NODE: the psibase node, https only; PSIBASE_CA names a network's own certificate authority.";

/// The most bytes of one answer of an Ethereum node that are read. (A
/// light-client update is about 60,000; a block with its transactions'
/// hashes some tens of thousands.)
const MAX_ANSWER: usize = 4_000_000;

fn is_address(source: &str) -> bool {
    source.starts_with("http://") || source.starts_with("https://")
}
async fn answer_of(mut response: reqwest::Response) -> anyhow::Result<serde_json::Value> {
    let status = response.status();
    let mut body = vec![];
    while let Some(chunk) = response.chunk().await? {
        anyhow::ensure!(
            body.len() + chunk.len() <= MAX_ANSWER,
            "An Ethereum node's answer is too long"
        );
        body.extend_from_slice(&chunk);
    }
    anyhow::ensure!(
        status.is_success(),
        "An Ethereum node answered {status}: {}",
        String::from_utf8_lossy(&body[..body.len().min(200)])
    );
    Ok(serde_json::from_slice(&body)?)
}
fn saved(path: &str) -> anyhow::Result<serde_json::Value> {
    let data = std::fs::read(path)?;
    anyhow::ensure!(data.len() <= MAX_ANSWER, "{path} is too long");
    Ok(serde_json::from_slice(&data)?)
}
/// What a beacon node answers `GET <address>/eth/v1/beacon/light_client/<what>`,
/// or what the file holds.
async fn beacon(
    client: &reqwest::Client,
    source: &str,
    what: &str,
) -> anyhow::Result<serde_json::Value> {
    if !is_address(source) {
        return saved(source);
    }
    let url = format!(
        "{}/eth/v1/beacon/light_client/{what}",
        source.trim_end_matches('/')
    );
    answer_of(
        client
            .get(url)
            .header("Accept", "application/json")
            .send()
            .await?,
    )
    .await
}
/// The execution block `hash` as an execution node answers
/// `eth_getBlockByHash` (its `result`), or as the file holds it: one such
/// answer, or a list of them. Nothing of it is believed: `witness::header_of`.
async fn block(
    client: &reqwest::Client,
    source: &str,
    hash: &str,
) -> anyhow::Result<serde_json::Value> {
    let answers = if is_address(source) {
        answer_of(
            client
                .post(source)
                .json(&serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "eth_getBlockByHash",
                    "params": [hash, false],
                }))
                .send()
                .await?,
        )
        .await?
    } else {
        saved(source)?
    };
    let answers = match answers {
        serde_json::Value::Array(answers) => answers,
        one => vec![one],
    };
    answers
        .into_iter()
        .filter_map(|mut answer| answer.get_mut("result").map(serde_json::Value::take))
        .find(|block| {
            block
                .get("hash")
                .and_then(|h| h.as_str())
                .is_some_and(|h| h.eq_ignore_ascii_case(hash))
        })
        .ok_or_else(|| anyhow::anyhow!("The execution node did not answer the block {hash}"))
}
/// The execution block the witness of this light-client header needs, if
/// it needs one (a Gloas header does).
async fn block_for(
    client: &reqwest::Client,
    network: &ethrelay_core::Network,
    header: &serde_json::Value,
    execution: &str,
) -> anyhow::Result<Option<serde_json::Value>> {
    Ok(match witness::built_on(network, header)? {
        Some(hash) => Some(block(client, execution, &hash).await?),
        None => None,
    })
}
/// `bootstrap` and `update`: makes a witness of what the nodes answer,
/// checks it on this computer as the validator will, and prints it with
/// its fact and its claim.
async fn make(args: &[String]) -> anyhow::Result<()> {
    let network: ethrelay_core::Network = serde_json::from_slice(&std::fs::read(&args[2])?)?;
    network.validate().map_err(anyhow::Error::msg)?;
    let (beacon_node, execution) = (&args[3], &args[4]);
    let client = reqwest::Client::builder()
        .user_agent("eth-relayer")
        .connect_timeout(std::time::Duration::from_secs(10))
        .timeout(std::time::Duration::from_secs(60))
        .build()?;
    let made = if args[1] == "bootstrap" {
        let root: ethrelay_core::Hash =
            ethrelay_core::bytes(&args[5]).map_err(anyhow::Error::msg)?;
        let answer = beacon(
            &client,
            beacon_node,
            &format!("bootstrap/0x{}", ethrelay_core::hex(root)),
        )
        .await?;
        let data = witness::data(&answer)?;
        let header = witness::bootstrap_header(data)?;
        let block = block_for(&client, &network, header, execution).await?;
        let made = witness::bootstrap(&network, data, block.as_ref())?;
        // (A file may hold any checkpoint: it is this one only if its
        // header's root is the root asked for.)
        let ethrelay_core::Witness::Bootstrap(b) = &made else {
            unreachable!()
        };
        anyhow::ensure!(
            b.header.root().map_err(anyhow::Error::msg)? == root,
            "The beacon node answered another block than the one asked for"
        );
        made
    } else {
        let earlier: serde_json::Value = serde_json::from_slice(&std::fs::read(&args[5])?)?;
        // (A witness alone, which has a `kind`, or what `bootstrap` or
        // `update` printed: a witness with its fact and its claim.)
        let earlier = match earlier.get("kind") {
            Some(_) => &earlier,
            None => earlier.get("witness").unwrap_or(&earlier),
        };
        let earlier: ethrelay_core::Witness = serde_json::from_value(earlier.clone())?;
        let answer = match args.get(6) {
            Some(period) => {
                let period: u64 = period.parse()?;
                let answers = beacon(
                    &client,
                    beacon_node,
                    &format!("updates?start_period={period}&count=1"),
                )
                .await?;
                // (A node answers a list. A file may hold several periods'.)
                let mut answers = match answers {
                    serde_json::Value::Array(answers) => answers,
                    one => vec![one],
                };
                let at = answers
                    .iter()
                    .position(|answer| {
                        witness::data(answer)
                            .and_then(witness::signature_slot)
                            .is_ok_and(|slot| slot / ethrelay_core::PERIOD == period)
                    })
                    .ok_or_else(|| {
                        anyhow::anyhow!("The beacon node answered no update of period {period}")
                    })?;
                answers.swap_remove(at)
            }
            None => beacon(&client, beacon_node, "finality_update").await?,
        };
        let data = witness::data(&answer)?;
        let signing = witness::committee_of(
            witness::signature_slot(data)? / ethrelay_core::PERIOD,
            &earlier,
        )?;
        let header = witness::update_header(data)?;
        let block = block_for(&client, &network, header, execution).await?;
        witness::update(&network, &signing, data, block.as_ref())?
    };
    let size = serde_json::to_vec(&made)?.len();
    anyhow::ensure!(
        size <= ethrelay_core::MAX_WITNESS,
        "The witness is {size} bytes: more than the validator takes"
    );
    let fact = made.check().map_err(anyhow::Error::msg)?;
    println!(
        "{}",
        serde_json::json!({"witness":made,"fact":fact,"claim":ethrelay_core::hex(fact.commitment())})
    );
    Ok(())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Bundle {
    actions: Vec<PrettyAction>,
    witnesses: Vec<ethrelay_core::Witness>,
}
/// The node's address as it was given: `https://` and nothing else. A node
/// serves nothing over plain HTTP (such a port only answers a redirect), and
/// a signed transaction is not sent in clear to be told so.
fn node_address(text: &str) -> anyhow::Result<url::Url> {
    let base: url::Url = text
        .parse()
        .map_err(|e| anyhow::anyhow!("The node's address is not a URL ({text}): {e}"))?;
    anyhow::ensure!(
        base.scheme() == "https",
        "The node's address must be https:// (this one is {}://): nothing is sent over plain HTTP",
        base.scheme()
    );
    Ok(base)
}

/// The client every request of a run goes through. It speaks https only and
/// follows no redirect: a node that answers one is not the node that was
/// named. `ca`: the network's own certificate authority, as `PSIBASE_CA`
/// names it to every command-line tool here (the directory that holds its
/// `ca.pem`, or a PEM file); it is trusted beside the machine's own.
fn node_client(ca: Option<&Path>) -> anyhow::Result<reqwest::Client> {
    let builder = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(10))
        .timeout(std::time::Duration::from_secs(150))
        .https_only(true)
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            attempt.error("the node answered a redirect: none is followed")
        }));
    let builder = match ca {
        Some(ca) => builder.tls_certs_merge(authority_certificates(ca)?),
        None => builder,
    };
    Ok(builder.build()?)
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
    if (args.len() == 6 && args[1] == "bootstrap")
        || ((6..=7).contains(&args.len()) && args[1] == "update")
    {
        return make(&args).await;
    }
    anyhow::ensure!(args.len() >= 5, "{USAGE}");
    anyhow::ensure!(args[1] == "submit", "Unknown command\n{USAGE}");
    // (Before the bundle or a key is read: nothing of them is for a port in clear.)
    let base = node_address(&args[2])?;
    let data = std::fs::read(&args[3])?;
    anyhow::ensure!(data.len() <= 2_000_000, "Bundle size limit");
    let bundle: Bundle = serde_json::from_slice(&data)?;
    anyhow::ensure!(
        !bundle.actions.is_empty() && bundle.actions.len() <= 8 && bundle.witnesses.len() <= 8,
        "Bundle count limit"
    );
    let ca = std::env::var_os("PSIBASE_CA").filter(|ca| !ca.is_empty());
    let client = node_client(ca.as_deref().map(Path::new))?;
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
    // Each key's claim names the id of the code that checks it: the one
    // stored with the key in the record of an account that sends, else the
    // one the key type's checker account holds now. Read from the node now
    // (doc/consensus/claims-build.md, 3.4).
    let public: Vec<Vec<u8>> = keys.iter().map(|k| k.public_key()).collect();
    let mut senders: Vec<AccountNumber> = vec![];
    for action in &actions {
        if !senders.contains(&action.sender) {
            senders.push(action.sender);
        }
    }
    let mut claims = get_key_claims(&base, &client, &public, &senders).await?;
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
    // Both requests below are asked of the transaction service's own host.
    // The network's bare name answers a read with a redirect to its front
    // page, and no redirect is followed.
    let transact = services::transact::SERVICE.url(&base)?;
    // The head: the block the transaction names and is signed for, by its
    // whole id (gofractally/psibase#3275)
    let head = get_signing_head(&transact, client.clone()).await?;
    let tapos = head.hash_tapos_for(claims.len()).ok_or_else(|| {
        anyhow::anyhow!(
            "the chain's limit does not cover the checks of {} claims",
            claims.len()
        )
    })?;
    let trx = Transaction {
        tapos,
        actions,
        claims,
    };
    let packed = psio::to_pssz(&trx);
    let to_sign = head
        .bytes_to_sign(&packed)
        .ok_or_else(|| anyhow::anyhow!(psibase::NOT_THE_HEADS_BLOCK))?;
    let mut proofs: Vec<Vec<u8>> = keys.iter().map(|k| k.sign(&to_sign).into()).collect();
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
                // `wait_for=block`: answered when the transaction is in a
                // block, or at once with why it cannot be (gofractally/psibase#2419).
                transact.join("/push_transaction?wait_for=block")?,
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

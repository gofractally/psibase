//! A VAULT FOR A WALK WITHOUT A BROWSER: the account's keys from a seed
//! given on the command line, and the checks and records the Files client
//! plugin makes (`packages/user/Ipfs/client-plugin/src/hosts.rs`), from the
//! same functions of this crate. A test tool: it holds a private seed in
//! the clear and is never part of a node, a plugin or a page.
//!
//!   walk_keys <seed hex, 32 bytes> <chain id hex> <account> [app]
//!
//! One JSON command a line on stdin, one JSON answer a line on stdout;
//! bytes are hex. The registry's word (a host's account and key, as read
//! from the chain by whoever drives this) is given with `open`.

use psibase_app_keys as keys;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use xfiles_wire as wire;

fn random() -> [u8; 32] {
    use std::io::Read;
    let mut out = [0u8; 32];
    std::fs::File::open("/dev/urandom")
        .unwrap()
        .read_exact(&mut out)
        .unwrap();
    out
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let seed: [u8; 32] = wire::from_hex(&args[1].to_lowercase())
        .expect("the seed is 32 bytes of hex")
        .try_into()
        .unwrap();
    let chain_id: [u8; 32] = wire::from_hex(&args[2].to_lowercase())
        .expect("the chain id is 32 bytes of hex")
        .try_into()
        .unwrap();
    let user = args[3].clone();
    let app = args.get(4).cloned().unwrap_or_else(|| "ipfs".to_string());
    let account = wire::number_of(&user).unwrap();
    let scope = keys::Scope {
        chain_id,
        account,
        app: wire::number_of(&app).unwrap(),
    };
    let root = |kind| keys::root_private(&seed, &chain_id, account, kind).unwrap();
    let (enc_root, sig_root) = (root(keys::KIND_ENC), root(keys::KIND_SIG));
    let enc_secret = keys::app_private(&enc_root, scope.app).unwrap();
    let sig_secret = keys::app_private(&sig_root, scope.app).unwrap();
    let enc_public = keys::app_public(&enc_root.public().unwrap(), scope.app).unwrap();
    let sig_public = keys::app_public(&sig_root.public().unwrap(), scope.app).unwrap();
    let mut asked: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut verified: BTreeMap<String, (String, Vec<u8>)> = BTreeMap::new();

    let h = |v: &Value| {
        wire::from_hex(&v.as_str().unwrap_or_default().to_lowercase()).unwrap_or_default()
    };
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let line = line.unwrap();
        let c: Value = serde_json::from_str(&line).unwrap();
        let domain = c["domain"].as_str().unwrap_or_default().to_string();
        let checked = |ack: &[u8], at: &(String, Vec<u8>)| -> Result<wire::RootAck, String> {
            let ack: wire::RootAck =
                psio::from_pssz(ack).map_err(|_| "the host's answer is not a root".to_string())?;
            wire::check_stored_root(
                &ack,
                &at.0,
                &domain,
                &user,
                &app,
                &chain_id,
                &sig_public,
                &at.1,
            )
            .map_err(str::to_string)?;
            Ok(ack)
        };
        let answer = match c["do"].as_str().unwrap_or_default() {
            // What `key-roots.set` takes.
            "roots" => {
                json!({ "encRoot": wire::hex(&enc_root.public().unwrap().encode()), "sigRoot": wire::hex(&sig_root.public().unwrap().encode()), "suite": keys::SUITE })
            }
            // The account the node's answer names (the driver then reads that account's row from the chain).
            "claimed" => {
                json!({ "account": psio::from_pssz::<wire::ChallengeAnswer>(&h(&c["answer"])).map(|a| a.signed.account).unwrap_or_default() })
            }
            "hello" => {
                let nonce = random().to_vec();
                asked.insert(domain.clone(), nonce.clone());
                json!({ "body": wire::hex(&psio::to_pssz(&wire::Challenge { nonce, domain })) })
            }
            // `host`, `key`, `domains`: the registry's row for the account the node names, as the chain has it.
            "open" => (|| {
                let no = |why: &str| json!({ "state": "not-verified", "why": why, "host": "", "body": "", "expires": 0 });
                let Some(nonce) = asked.remove(&domain) else {
                    return no("no question is open for this domain: ask again");
                };
                let Ok(answer) = psio::from_pssz::<wire::ChallengeAnswer>(&h(&c["answer"])) else {
                    return no("the node's answer is not one");
                };
                let claimed = answer.signed.account.clone();
                if c["host"].as_str() != Some(claimed.as_str())
                    || !c["domains"]
                        .as_array()
                        .is_some_and(|d| d.iter().any(|d| d.as_str() == Some(domain.as_str())))
                {
                    return no(&format!(
                        "the Hosts registry does not list {domain} for {claimed}"
                    ));
                }
                let key = h(&c["key"]);
                if let Err(why) =
                    wire::check_challenge(&answer, &claimed, &domain, &key, &nonce, now_ms())
                {
                    return no(why);
                }
                let session = wire::Session {
                    host: claimed.clone(),
                    domain: domain.clone(),
                    account: user.clone(),
                    app: app.clone(),
                    expires_ms: now_ms() + 30 * 60 * 1000,
                    host_nonce: answer.signed.host_nonce.clone(),
                };
                let signature = keys::sign_for(
                    &sig_secret,
                    &scope,
                    wire::context::SESSION,
                    &wire::session_digest(&session),
                )
                .unwrap()
                .to_vec();
                verified.insert(domain.clone(), (claimed.clone(), key));
                json!({ "state": "ok", "why": "", "host": claimed, "expires": session.expires_ms, "body": wire::hex(&psio::to_pssz(&wire::SessionRequest { session, signature })) })
            })(),
            "root" => (|| {
                let Some(at) = verified.get(&domain) else {
                    return json!({ "error": "this host has not been verified" });
                };
                let last = h(&c["last"]);
                let (sequence, previous) = if last.is_empty() {
                    (1, vec![0u8; 32])
                } else {
                    match checked(&last, at) {
                        Ok(last) => (
                            last.root.sequence + 1,
                            wire::root_digest(&last.root).to_vec(),
                        ),
                        Err(why) => return json!({ "error": why }),
                    }
                };
                let ids = |of: &Value| -> Vec<Vec<u8>> {
                    of.as_array()
                        .map(|all| all.iter().map(h).collect())
                        .unwrap_or_default()
                };
                let (adopt, release) = (ids(&c["adopt"]), ids(&c["release"]));
                let record = wire::Root {
                    account: user.clone(),
                    app: app.clone(),
                    host: at.0.clone(),
                    domain: domain.clone(),
                    root: h(&c["root"]),
                    sequence,
                    bytes: c["bytes"].as_u64().unwrap(),
                    files: c["files"].as_u64().unwrap() as u32,
                    time_ms: now_ms(),
                    previous,
                    blocks: c["blocks"].as_u64().unwrap_or(0),
                    set: h(&c["set"]),
                    delta: wire::live::delta_digest(&adopt, &release).to_vec(),
                };
                let signature = keys::sign_for(
                    &sig_secret,
                    &scope,
                    wire::context::ROOT,
                    &wire::root_digest(&record),
                )
                .unwrap()
                .to_vec();
                json!({ "body": wire::hex(&psio::to_pssz(&wire::RootOrder { root: record, adopt, release, signature })) })
            })(),
            "seen" => (|| {
                let no = |why: &str| json!({ "state": "not-verified", "why": why, "root": "", "sequence": 0, "bytes": 0, "files": 0, "hostBytes": 0 });
                let Some(at) = verified.get(&domain) else {
                    return no("this host has not been verified");
                };
                let ack = match checked(&h(&c["ack"]), at) {
                    Ok(ack) => ack,
                    Err(why) => return no(&why),
                };
                let sent = h(&c["sent"]);
                if !sent.is_empty() {
                    let Ok(sent) = psio::from_pssz::<wire::RootOrder>(&sent) else {
                        return no("not the update that was sent");
                    };
                    if let Err(why) = wire::check_ack(&ack, &sent, &at.1) {
                        return no(why);
                    }
                }
                json!({ "state": "ok", "why": "", "root": wire::hex(&ack.root.root), "sequence": ack.root.sequence, "bytes": ack.root.bytes, "files": ack.root.files, "hostBytes": ack.host_bytes })
            })(),
            "sealKeys" => {
                let made: Vec<Value> = (0..c["count"].as_u64().unwrap())
                    .map(|_| {
                        let key = random();
                        json!({ "key": wire::hex(&key), "sealed": wire::hex(&keys::seal_to(&enc_public, &scope, wire::context::FILE_KEY, &key, &random()).unwrap()) })
                    })
                    .collect();
                json!(made)
            }
            "openKeys" => {
                let opened: Vec<String> = c["sealed"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|sealed| {
                        let sealed = h(sealed);
                        keys::split_sealed(&sealed)
                            .ok()
                            .and_then(|(eph, boxed)| {
                                keys::box_open(
                                    &keys::decapsulate(
                                        &enc_secret,
                                        &scope,
                                        wire::context::FILE_KEY,
                                        &eph,
                                    )
                                    .ok()?,
                                    wire::context::FILE_KEY,
                                    boxed,
                                )
                                .ok()
                            })
                            .map(|key| wire::hex(&key))
                            .unwrap_or_default()
                    })
                    .collect();
                json!(opened)
            }
            "treeSeal" => {
                let mut files: Vec<wire::TreeFile> = c["files"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|f| wire::TreeFile {
                        path: f["path"].as_str().unwrap().into(),
                        size: f["size"].as_u64().unwrap(),
                        cid: f["cid"].as_str().unwrap().into(),
                        sealed_key: h(&f["sealedKey"]),
                        parts: f["parts"].as_array().unwrap().iter().map(h).collect(),
                        time_ms: f["time"].as_u64().unwrap(),
                    })
                    .collect();
                files.sort_by(|a, b| a.path.cmp(&b.path));
                let tree = wire::Tree {
                    version: wire::VERSION,
                    files,
                };
                match wire::tree_fault(&tree) {
                    Some(fault) => json!({ "error": fault }),
                    None => {
                        json!({ "block": wire::hex(&keys::seal_to(&enc_public, &scope, wire::context::TREE, &psio::to_pssz(&tree), &random()).unwrap()) })
                    }
                }
            }
            "treeOpen" => {
                let block = h(&c["block"]);
                let tree = keys::split_sealed(&block)
                    .ok()
                    .and_then(|(eph, boxed)| {
                        keys::box_open(
                            &keys::decapsulate(&enc_secret, &scope, wire::context::TREE, &eph)
                                .ok()?,
                            wire::context::TREE,
                            boxed,
                        )
                        .ok()
                    })
                    .and_then(|plain| psio::from_pssz::<wire::Tree>(&plain).ok())
                    .filter(|tree| wire::tree_fault(tree).is_none());
                match tree {
                    Some(tree) => {
                        json!({ "files": tree.files.iter().map(|f| json!({ "path": f.path, "size": f.size, "cid": f.cid, "sealedKey": wire::hex(&f.sealed_key), "parts": f.parts.iter().map(|p| wire::hex(p)).collect::<Vec<_>>(), "time": f.time_ms })).collect::<Vec<_>>() })
                    }
                    None => json!({ "files": null }),
                }
            }
            // A STATEMENT of this account's use, checked as the plugin checks one: against the key the chain has for the host.
            "statement" => match (
                verified.get(&domain),
                psio::from_pssz::<wire::SignedStatement>(&h(&c["body"])),
            ) {
                (Some(at), Ok(signed)) => {
                    match wire::check_statement(&signed, &at.0, &domain, &user, &app, &at.1) {
                        Ok(()) => {
                            let s = &signed.statement;
                            json!({ "state": "ok", "owed": s.owed, "digest": wire::hex(&wire::statement_digest(s)), "grace": s.grace, "balance": s.balance, "unlimited": s.unlimited, "period": s.period, "closed": s.closed, "bytes": s.bytes, "blocks": s.blocks, "byteMs": s.byte_ms.to_string(), "bytesIn": s.bytes_in, "bytesOut": s.bytes_out, "publicOut": s.public_out, "relayBytes": s.relay_bytes, "requests": s.requests, "storagePrice": s.storage_price, "netPrice": s.net_price, "charge": s.charge, "rootSequence": s.root_sequence })
                        }
                        Err(why) => json!({ "state": "not-verified", "why": why }),
                    }
                }
                (None, _) => {
                    json!({ "state": "not-verified", "why": "this host has not been verified" })
                }
                (_, Err(_)) => json!({ "state": "not-verified", "why": "not a statement" }),
            },
            // The tag of an account's deposit address for a host (the host's number, as the ledger writes a tag).
            "depositTag" => {
                json!({ "tag": format!("{:032x}", wire::number_of(c["host"].as_str().unwrap_or_default()).unwrap_or(0) as u128) })
            }
            // One request in an envelope (`POST /v1/as`), and what its answer says.
            "envelope" => {
                json!({ "body": wire::hex(&psio::to_pssz(&wire::Enveloped { method: c["method"].as_str().unwrap_or("GET").into(), path: c["path"].as_str().unwrap_or_default().into(), range: c["range"].as_str().unwrap_or_default().into(), ..Default::default() })) })
            }
            "envelopeAnswer" => match wire::from_hex(c["body"].as_str().unwrap_or_default())
                .and_then(|b| psio::from_pssz::<wire::EnvelopedAnswer>(&b).ok())
            {
                Some(a) => {
                    json!({ "status": a.status, "state": a.state, "size": a.size, "body": wire::hex(&a.body) })
                }
                None => json!({ "status": 0 }),
            },
            // The account's signed orders (this stand-in asks nobody: the plugin's presses are tested in the plugin).
            "permitBody" => match verified.get(&domain) {
                None => json!({ "error": "this host has not been verified" }),
                Some(at) => {
                    let permit = wire::Permit {
                        cids: c["cids"]
                            .as_array()
                            .map(|a| a.iter().map(&h).collect())
                            .unwrap_or_default(),
                        read: c["read"].as_u64().unwrap_or(3) as u8,
                        readers: c["readers"]
                            .as_array()
                            .map(|a| {
                                a.iter()
                                    .filter_map(|r| r.as_str().map(str::to_string))
                                    .collect()
                            })
                            .unwrap_or_default(),
                    };
                    let order = wire::PermitOrder {
                        account: user.clone(),
                        app: app.clone(),
                        host: at.0.clone(),
                        domain: domain.clone(),
                        sequence: c["sequence"].as_u64().unwrap_or(0),
                        time_ms: now_ms(),
                        permit,
                    };
                    let signature = keys::sign_for(
                        &sig_secret,
                        &scope,
                        wire::context::PERMIT,
                        &wire::permit_digest(&order),
                    )
                    .unwrap()
                    .to_vec();
                    json!({ "body": wire::hex(&psio::to_pssz(&wire::SignedPermit { order, signature })) })
                }
            },
            "dropBody" => match verified.get(&domain) {
                None => json!({ "error": "this host has not been verified" }),
                Some(at) => {
                    let drop = wire::Drop {
                        account: user.clone(),
                        app: app.clone(),
                        host: at.0.clone(),
                        domain: domain.clone(),
                        sequence: c["sequence"].as_u64().unwrap_or(0),
                        cids: c["cids"]
                            .as_array()
                            .map(|a| a.iter().map(&h).collect())
                            .unwrap_or_default(),
                        time_ms: now_ms(),
                    };
                    let signature = keys::sign_for(
                        &sig_secret,
                        &scope,
                        wire::context::DROP,
                        &wire::drop_digest(&drop),
                    )
                    .unwrap()
                    .to_vec();
                    json!({ "body": wire::hex(&psio::to_pssz(&wire::SignedDrop { drop, signature })) })
                }
            },
            // One page of the host's list of the account's blocks, read (the plugin's `kept_blocks`).
            "keptBlocks" => match psio::from_pssz::<wire::BlockList>(&h(&c["list"])) {
                Err(_) => json!({ "error": "this is not a host's list of blocks" }),
                Ok(page) => json!({
                    "blocks": page.blocks.iter().map(|b| json!({ "cid": wire::hex(&b.cid), "size": b.size, "read": b.read, "readers": b.readers, "storedMs": b.stored_ms, "held": b.held })).collect::<Vec<_>>(),
                    "more": page.more,
                    "nowMs": page.now_ms,
                }),
            },
            // What a relay computes for a user name from the secret it shares with the node.
            "relayPassword" => {
                json!({ "credential": wire::ice_credential(c["secret"].as_str().unwrap_or_default().as_bytes(), c["username"].as_str().unwrap_or_default()), "user": wire::ice_user(c["username"].as_str().unwrap_or_default()) })
            }
            // FOR A TEST OF SOMEBODY IN THE MIDDLE: an answer to `hello` as a node WITHOUT the host's key would
            // make one, naming `account` and signed with a key made here.
            "impostor" => match psio::from_pssz::<wire::Challenge>(&h(&c["hello"])) {
                Ok(asked) => {
                    let signed = wire::ChallengeSigned {
                        account: c["account"].as_str().unwrap_or_default().to_string(),
                        domain: asked.domain,
                        time_ms: now_ms(),
                        nonce: asked.nonce,
                        host_nonce: random()[..16].to_vec(),
                    };
                    let signature =
                        wire::host_sign(&random(), &wire::challenge_digest(&signed)).unwrap();
                    json!({ "body": wire::hex(&psio::to_pssz(&wire::ChallengeAnswer { signed, signature })) })
                }
                Err(_) => json!({ "error": "not a challenge" }),
            },
            other => json!({ "error": format!("no such command: {other}") }),
        };
        let mut out = std::io::stdout().lock();
        writeln!(out, "{answer}").unwrap();
        out.flush().unwrap();
    }
}

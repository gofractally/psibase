//! Generic signature-only daemon. Depends only on cryptography, HTTP,
//! Psibase submission, and the relay's checks of a proof (`proof`).
mod proof;

use proof::{Followed, Handed, No};
use relay_core::{hex, unhex, unhex32, RelayProof};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    node_url: String,
    host: String,
    chain_url: String,
    /// `--proxy` for the psibase command, e.g. `unix:/path/to/node/socket`:
    /// the provider's own node's socket. A node that asks who is asking
    /// answers a command with no session only there.
    #[serde(default)]
    cli_proxy: Option<String>,
    cli: String,
    provider: String,
    key_path: PathBuf,
    auth_key_path: PathBuf,
    deployment: String,
    journal: PathBuf,
    /// THE CHAIN'S ID: the id of its first block, in hex, as a node
    /// prints a block's id. With it a request is signed only when it is
    /// proven to have been asked in a final block of that chain
    /// (`proof`); what the node says of a request is then only a hint of
    /// what to ask a proof for.
    #[serde(default)]
    chain: Option<String>,
    /// WHERE A DAEMON NEW TO THE CHAIN STARTS, on a chain that has changed
    /// its producers: the producers in office, as its provider read them
    /// from its own node and compared with another provider's. Without it
    /// a new daemon follows every change from the chain's first block.
    #[serde(default)]
    start: Option<Start>,
    /// FOR A DEVELOPMENT CHAIN ONLY: sign what the node says was asked,
    /// with no proof. Off unless written; said on every pass.
    #[serde(default)]
    sign_unproven: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Start {
    /// The hash a header names while those producers are in office (hex).
    consensus: String,
    /// How many changes of producers the chain had had by then.
    changes: u32,
    /// The id of the block it was read at (hex): what two providers
    /// compare. The daemon keeps it and checks nothing by it.
    block: String,
}
/// Where a daemon stands on its chain, as its journal keeps it: the
/// producers it has followed to. It only moves forward.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Stands {
    chain: String,
    consensus: String,
    changes: u32,
    /// The block its provider named when it started from a later point.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    started_at: Option<String>,
}
impl Stands {
    fn of(followed: &Followed, started_at: Option<String>) -> Self {
        Stands {
            chain: hex(&followed.chain),
            consensus: hex(&followed.consensus),
            changes: followed.changes,
            started_at,
        }
    }
    fn followed(&self) -> Result<Followed> {
        Ok(Followed {
            chain: unhex32(&self.chain).ok_or("The journal's chain id is not 32 bytes of hex")?,
            consensus: unhex32(&self.consensus)
                .ok_or("The journal's producers are not 32 bytes of hex")?,
            changes: self.changes,
        })
    }
}
#[derive(Serialize, Deserialize)]
struct Secret {
    deployment: String,
    seed: String,
}
#[derive(Default, Serialize, Deserialize)]
struct Journal {
    requests: BTreeMap<u64, Value>,
    /// Where the daemon stands (a daemon that signs on proof).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stands: Option<Stands>,
    /// What a node handed as a proof and was not one: the last
    /// [`REFUSALS_KEPT`], each with its reason and the bytes handed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    refused: Vec<Value>,
}
const REFUSALS_KEPT: usize = 4;

/// WHAT A DAEMON ASKS ITS NODE'S `merkle` QUERY SERVICE. None of an
/// answer is believed: `proof` checks it.
#[derive(Clone, Debug, PartialEq)]
enum Ask {
    /// The chain's line of producers: its first block's header and every
    /// change of producers since.
    Line,
    /// A request's event, the event's path in its block, and the proof
    /// that the block is final, with each change of producers after the
    /// first `changes`.
    Request { id: u64, changes: u32 },
}
impl Ask {
    /// The query, as `merkle` takes it.
    fn query(&self) -> String {
        match self {
            Ask::Line => "query { descent { proof } }".into(),
            Ask::Request { id, changes } => format!(
                "query {{ blockProofs(relay: \"signhash\", keys: [\"{}\"], changesKnown: \
                 {changes}, blocksHeld: []) {{ found {{ value }} proven {{ keys proof }} waiting \
                 {{ why }} checkpoints {{ proof }} checkpointsWaiting {{ why }} }} }}",
                hex(&signing_core::request_key(*id))
            ),
        }
    }
}
/// What a pass does outside itself.
struct World<'a> {
    /// Publishes one action of `signhash` as the provider.
    publish: &'a mut dyn FnMut(&str, Value) -> Result<()>,
    /// Asks the node's `merkle` query service: its answer's `data`.
    ask: &'a mut dyn FnMut(&Ask) -> Result<Value>,
    /// Says a line where the operator sees it.
    say: &'a mut dyn FnMut(String),
}
fn secure_read(path: &Path) -> Result<String> {
    let m = fs::symlink_metadata(path)?;
    if !m.is_file() || m.permissions().mode() & 0o077 != 0 {
        return Err("Custody key/journal must be a private regular file (0600)".into());
    }
    Ok(fs::read_to_string(path)?)
}
fn private_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    Ok(())
}
fn store(path: &Path, journal: &Journal) -> Result<()> {
    let tmp = path.with_extension("new");
    private_write(&tmp, &serde_json::to_vec(journal)?)?;
    fs::rename(&tmp, path)?;
    if let Some(parent) = path.parent() {
        fs::File::open(parent)?.sync_all()?;
    }
    Ok(())
}
fn generate(dir: &Path) -> Result<()> {
    use rand::RngCore;
    fs::create_dir_all(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    let mut deployment = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut deployment);
    let deployment = encode(&deployment);
    for n in 0..3 {
        let mut seed = [0u8; 32];
        rand::rngs::OsRng.fill_bytes(&mut seed);
        private_write(
            &dir.join(format!("signer-{n}.key")),
            &serde_json::to_vec(&Secret {
                deployment: deployment.clone(),
                seed: encode(&seed),
            })?,
        )?;
    }
    println!("{}", json!({"deployment":deployment}));
    Ok(())
}
fn encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn submit(c: &Config, method: &str, data: Value) -> Result<()> {
    secure_read(&c.auth_key_path)?;
    let actions = json!([{"sender":c.provider,"service":"signhash","method":method,"data":data}]);
    let mut command = Command::new(&c.cli);
    command.args(["push", "-a", &c.chain_url]);
    if let Some(proxy) = &c.cli_proxy {
        command.args(["--proxy", proxy]);
    }
    let mut child = command
        .args([
            "--sign",
            c.auth_key_path
                .to_str()
                .ok_or("Invalid authentication key path")?,
            "--console=false",
            "--trace",
            "error",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(serde_json::to_string(&actions)?.as_bytes())?;
    let o = child.wait_with_output()?;
    if !o.status.success() {
        return Err(format!(
            "Psibase submission failed: {}",
            String::from_utf8_lossy(&o.stderr)
        )
        .into());
    }
    Ok(())
}
fn number(v: &Value, k: &str) -> Result<u64> {
    v[k].as_u64()
        .ok_or_else(|| format!("Missing integer {k}").into())
}
/// ONE QUESTION TO THE PROVIDER'S NODE, answered whole: a GET of `path` at
/// `host`, or the POST of a GraphQL `query` to it. `node_url` is
/// `https://…`, or `unix:<path>`: the provider's own node's socket (a node
/// serves nothing over plain HTTP on a port: such a port only redirects to
/// https). Over the socket it is one HTTP/1.0 request, answered whole and
/// closed.
fn asked(c: &Config, host: &str, path: &str, query: Option<&str>) -> Result<String> {
    let mut body = String::new();
    if let Some(socket) = c.node_url.strip_prefix("unix:") {
        let mut stream = std::os::unix::net::UnixStream::connect(socket)?;
        stream.set_read_timeout(Some(Duration::from_secs(15)))?;
        stream.set_write_timeout(Some(Duration::from_secs(15)))?;
        match query {
            None => write!(
                stream,
                "GET {path} HTTP/1.0\r\nHost: {host}\r\nAccept: application/json\r\n\r\n"
            )?,
            Some(query) => write!(
                stream,
                "POST {path} HTTP/1.0\r\nHost: {host}\r\nAccept: application/json\r\n\
                 Content-Type: application/graphql\r\nContent-Length: {}\r\n\r\n{query}",
                query.len()
            )?,
        }
        let mut reply = Vec::new();
        stream.take(4_100_001).read_to_end(&mut reply)?;
        let end = reply
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .ok_or("The node's answer on its socket is not HTTP")?;
        let head = String::from_utf8_lossy(&reply[..end]).to_string();
        let status = head.split_whitespace().nth(1).unwrap_or("");
        if status != "200" {
            return Err(format!("The node answered {path} at {host} with status {status}").into());
        }
        if head
            .to_ascii_lowercase()
            .contains("transfer-encoding: chunked")
        {
            return Err("The node's answer on its socket is chunked".into());
        }
        body = String::from_utf8(reply[end + 4..].to_vec())?;
    } else {
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(15))
            .redirects(0)
            .build();
        let url = format!("{}{path}", c.node_url.trim_end_matches('/'));
        let r = match query {
            None => agent.get(&url).set("Host", host).call()?,
            Some(query) => agent
                .post(&url)
                .set("Host", host)
                .set("Content-Type", "application/graphql")
                .send_string(query)?,
        };
        r.into_reader().take(4_000_001).read_to_string(&mut body)?;
    }
    if body.len() > 4_000_000 {
        return Err("The node's answer exceeds the limit".into());
    }
    Ok(body)
}
/// The signing service's snapshot for this provider, as the node answers it.
fn snapshot(c: &Config) -> Result<String> {
    asked(
        c,
        &c.host,
        &format!("/snapshot?provider={}", c.provider),
        None,
    )
}
/// The host of the node's `merkle` service: `host` is `signhash.<root>`.
fn merkle_host(host: &str) -> Result<String> {
    let (_, root) = host
        .split_once('.')
        .ok_or("host is signhash.<the node's root host>")?;
    Ok(format!("merkle.{root}"))
}
/// What the node's `merkle` query service answers a question: its `data`.
fn merkle(c: &Config, ask: &Ask) -> Result<Value> {
    let body = asked(c, &merkle_host(&c.host)?, "/graphql", Some(&ask.query()))?;
    let reply: Value = serde_json::from_str(&body)?;
    if let Some(error) = reply["errors"].get(0) {
        return Err(format!(
            "The node's merkle service did not answer: {}",
            error["message"].as_str().unwrap_or("it does not say why")
        )
        .into());
    }
    Ok(reply["data"].clone())
}
fn once(c: &Config, secret: &Secret, journal: &mut Journal) -> Result<()> {
    let body = snapshot(c)?;
    pass(
        c,
        &body,
        secret,
        journal,
        &mut World {
            publish: &mut |method, data| submit(c, method, data),
            ask: &mut |ask| merkle(c, ask),
            say: &mut |line| println!("{line}"),
        },
    )
}
/// HOW THIS DAEMON SIGNS, from its configuration: on proof, of the chain
/// whose id is given back; or, on a development chain, on its node's word
/// (`None`). One of the two is written, never both and never neither.
fn proven_chain(c: &Config) -> Result<Option<psibase::Checksum256>> {
    match (&c.chain, c.sign_unproven) {
        (Some(chain), false) => Ok(Some(
            unhex32(chain).ok_or("chain is the chain's id: 32 bytes of hex")?,
        )),
        (None, true) => Ok(None),
        (None, false) => Err("The configuration names the chain's id (chain); or, for a \
                              development chain only, sign_unproven"
            .into()),
        (Some(_), true) => Err(
            "chain and sign_unproven are not written together: a daemon \
                                signs on proof or on its node's word"
                .into(),
        ),
    }
}
/// WHAT IS ASKED TO BE SIGNED: a request's record, read from a proof; or
/// from a row of the node's snapshot or of the journal.
#[derive(Clone, Debug, PartialEq)]
struct Asked {
    id: u64,
    key: u32,
    path: Vec<u32>,
    digest: [u8; 32],
    public: [u8; 33],
}
impl Asked {
    fn of_row(row: &Value) -> Result<Self> {
        Ok(Asked {
            id: number(row, "id")?,
            key: u32::try_from(number(row, "key")?)?,
            path: serde_json::from_value(row["path"].clone())?,
            digest: signing_core::valid_hash(row["hash"].as_str().ok_or("Missing digest")?)?,
            public: signing_core::public_bytes(
                row["public_key"].as_str().ok_or("Missing public key")?,
            )?,
        })
    }
    fn of_record(record: &signing_core::Requested) -> Self {
        Asked {
            id: record.id,
            key: record.key,
            path: record.path.0.clone(),
            digest: record.digest,
            public: record.public_key,
        }
    }
    /// As the journal keeps it; `block`: the id of the block a proof
    /// showed it in.
    fn row(&self, block: Option<&psibase::Checksum256>) -> Value {
        let mut row = json!({"id": self.id, "key": self.key, "path": self.path,
                             "hash": hex(&self.digest), "public_key": hex(&self.public)});
        if let Some(block) = block {
            row["block"] = json!(hex(block));
        }
        row
    }
}
/// Writes down what a node handed that was not a proof, with its reason,
/// before the pass stops.
fn refuse(c: &Config, journal: &mut Journal, mut handed: Value, why: &str) -> Result<()> {
    handed["why"] = json!(why);
    journal.refused.push(handed);
    let over = journal.refused.len().saturating_sub(REFUSALS_KEPT);
    journal.refused.drain(..over);
    store(&c.journal, journal)
}
/// Keeps where the daemon stands, when it moved.
fn stand(c: &Config, journal: &mut Journal, followed: &Followed) -> Result<()> {
    let started_at = journal.stands.as_ref().and_then(|s| s.started_at.clone());
    let stands = Stands::of(followed, started_at);
    if journal.stands.as_ref() != Some(&stands) {
        journal.stands = Some(stands);
        store(&c.journal, journal)?;
    }
    Ok(())
}
/// FOLLOWS THE PRODUCERS along the line the node shows: from the chain's
/// first block (`held`: none), or on from where the daemon stands.
/// `None`: not followed, nothing wrong, and the reason has been said.
fn follow(
    c: &Config,
    chain: &psibase::Checksum256,
    held: Option<&Followed>,
    journal: &mut Journal,
    world: &mut World,
) -> Result<Option<Followed>> {
    let data = (world.ask)(&Ask::Line)?;
    let bytes = data["descent"]["proof"]
        .as_str()
        .and_then(unhex)
        .ok_or("The node's answer has no line of producers in hex")?;
    let Ok(RelayProof::Descent(line)) = psio::from_pssz::<RelayProof>(&bytes) else {
        return Err("The node's answer has a line of producers that cannot be read".into());
    };
    let followed = match held {
        None => proof::first(chain, &line),
        Some(held) => proof::follow(held, &line),
    };
    match followed {
        Ok(followed) => {
            stand(c, journal, &followed)?;
            Ok(Some(followed))
        }
        Err(No::Wrong(why)) => {
            refuse(c, journal, json!({"line": hex(&bytes)}), &why)?;
            Err(
                format!("The node handed a line of producers that is not the chain's: {why}")
                    .into(),
            )
        }
        Err(No::NotYet(why) | No::Never(why) | No::Behind(why)) => {
            (world.say)(format!("The chain's producers are not followed: {why}"));
            Ok(None)
        }
    }
}
/// What the node gave for one request, read from its answer.
struct Given {
    value: Vec<u8>,
    path: relay_core::EventPath,
    block: relay_core::BlockProof,
}
/// Reads it. The inner `Err`: the node gives no proof, and its reason.
fn given(data: &Value, id: u64) -> Result<std::result::Result<Given, String>> {
    let by = &data["blockProofs"];
    let why = |list: &str| {
        by[list][0]["why"]
            .as_str()
            .unwrap_or("it does not say why")
            .to_string()
    };
    let (Some(found), Some(proven)) = (by["found"].get(0), by["proven"].get(0)) else {
        return Ok(Err(why("waiting")));
    };
    let Some(block) = by["checkpoints"].get(0) else {
        return Ok(Err(why("checkpointsWaiting")));
    };
    let bytes = |value: &Value, what: &str| -> Result<Vec<u8>> {
        value
            .as_str()
            .and_then(unhex)
            .ok_or_else(|| format!("The node's answer has no {what} in hex").into())
    };
    let key = signing_core::request_key(id);
    let place = proven["keys"]
        .as_array()
        .and_then(|keys| {
            keys.iter()
                .position(|k| k.as_str().and_then(unhex).as_deref() == Some(&key[..]))
        })
        .ok_or("The node's answer does not name the request among the events it proves")?;
    let Ok(RelayProof::Events(events)) =
        psio::from_pssz::<RelayProof>(&bytes(&proven["proof"], "proof of the event")?)
    else {
        return Err("The node's answer has a proof of the event that cannot be read".into());
    };
    let path = events
        .paths
        .get(place)
        .cloned()
        .ok_or("The node's answer has no path for the request's event")?;
    let Ok(RelayProof::Block(block)) =
        psio::from_pssz::<RelayProof>(&bytes(&block["proof"], "proof of the block")?)
    else {
        return Err("The node's answer has a proof of the block that cannot be read".into());
    };
    Ok(Ok(Given {
        value: bytes(&found["value"], "event")?,
        path,
        block,
    }))
}
/// A REQUEST, SHOWN OR NOT: asks the node for the proof of request `id`
/// from where the daemon stands, and checks it. `None`: nothing is signed,
/// nothing is wrong, and the reason has been said; the request stays
/// waiting on the chain and is asked for again on the next pass. `Err`:
/// what was handed is not a proof; it is in the journal and the pass
/// stops, because that node is believed about nothing else.
fn shown(
    c: &Config,
    id: u64,
    journal: &mut Journal,
    world: &mut World,
) -> Result<Option<proof::Shown>> {
    let mut stands = journal
        .stands
        .as_ref()
        .ok_or("The daemon stands nowhere on its chain")?
        .followed()?;
    let mut followed_first = false;
    loop {
        let data = (world.ask)(&Ask::Request {
            id,
            changes: stands.changes,
        })?;
        let got = match given(&data, id)? {
            Ok(got) => got,
            Err(why) => {
                (world.say)(format!(
                    "Request {id} is not signed: the node gives no proof of it yet ({why})"
                ));
                return Ok(None);
            }
        };
        let handed = Handed {
            value: &got.value,
            path: &got.path,
            block: &got.block,
        };
        match proof::request(&stands, &handed) {
            Ok(shown) => {
                stand(c, journal, &shown.followed)?;
                return Ok(Some(shown));
            }
            // Too far behind for one proof: the producers are followed
            // first, and the request is asked for once more.
            Err(No::Behind(_)) if !followed_first => {
                followed_first = true;
                match follow(c, &stands.chain.clone(), Some(&stands), journal, world)? {
                    Some(further) => stands = further,
                    None => return Ok(None),
                }
            }
            Err(No::Wrong(why)) => {
                refuse(
                    c,
                    journal,
                    json!({
                        "request": id,
                        "value": hex(&got.value),
                        "path": hex(&psio::to_pssz(&got.path)),
                        "block": hex(&psio::to_pssz(&got.block)),
                    }),
                    &why,
                )?;
                return Err(format!(
                    "The node handed a proof of request {id} that is not one: {why}"
                )
                .into());
            }
            Err(No::Never(why) | No::Behind(why) | No::NotYet(why)) => {
                (world.say)(format!("Request {id} is not signed: {why}"));
                return Ok(None);
            }
        }
    }
}
/// One look at what the chain asks of this provider (`body`: the signing
/// service's snapshot), and what is published for it.
///
/// A REQUEST IS SIGNED ONLY WHEN IT IS PROVEN (gofractally/psibase#2732):
/// the daemon has been handed, and has checked itself, that the request's
/// event is in a final block of its chain (`proof`). The snapshot's rows
/// are then only a hint of what to ask a proof for, and what is signed is
/// the record the proof shows. A node that invents a request gets no
/// signature: it has no proof to hand. (With `sign_unproven`, for a
/// development chain, a row is signed on the node's word, as it was
/// before.)
///
/// WHAT KEEPS THIS PROVIDER FROM SIGNING ANOTHER'S REQUESTS IS THE KEY, not
/// the name on a row: each key is derived here from this provider's own
/// secret, a key row whose published key differs is refused, and so is a
/// request whose key is not the one derived for it (the tests below). (A
/// key row that says no key was published yet is answered with this
/// provider's own public key for it; the chain takes that from the key's
/// provider only.)
fn pass(
    c: &Config,
    body: &str,
    secret: &Secret,
    journal: &mut Journal,
    world: &mut World,
) -> Result<()> {
    let s: Value = serde_json::from_str(body)?;
    if s["config"]["deployment"] != c.deployment {
        return Err("Signing deployment identity mismatch".into());
    }
    if number(&s, "commit_num")? > number(&s, "block_num")? {
        return Err("The node's snapshot names a final block after its head".into());
    }
    let chain = proven_chain(c)?;
    match &chain {
        None => (world.say)(
            "DEVELOPMENT SETTING sign_unproven: this daemon signs what its node says was \
             asked, with no proof. Never where a key holds anything real."
                .into(),
        ),
        Some(chain) => {
            // Where the daemon stands: kept from an earlier pass; or, new
            // to the chain, the point its provider named, or the end of
            // the line followed from the chain's first block.
            if journal.stands.is_none() {
                match &c.start {
                    Some(start) => {
                        let consensus = unhex32(&start.consensus)
                            .ok_or("start.consensus is 32 bytes of hex")?;
                        journal.stands = Some(Stands::of(
                            &Followed {
                                chain: *chain,
                                consensus,
                                changes: start.changes,
                            },
                            Some(start.block.clone()),
                        ));
                    }
                    None => {
                        if follow(c, chain, None, journal, world)?.is_none() {
                            return Ok(());
                        }
                    }
                }
            }
            if journal.stands.as_ref().map(|stands| stands.chain.as_str()) != Some(&hex(chain)) {
                return Err("The journal is of another chain than the configuration names".into());
            }
        }
    }
    let keys = s["keys"].as_array().ok_or("Missing signing keys")?;
    for k in keys {
        // A CORRELATION CHECK, not a guard. The query service finds rows by
        // the provider's number and writes each in the spelling the question
        // used, so a row spelled otherwise is not an answer to this
        // daemon's question (or the service is older than that). What
        // makes a key this provider's is the guard below.
        if k["provider"] != c.provider {
            return Err("Snapshot key row is not of the provider asked for".into());
        }
        if number(k, "requested_block")? > number(&s, "commit_num")? {
            continue;
        }
        let id = u32::try_from(number(k, "id")?)?;
        let public = signing_core::public_key(&secret.seed, id)?;
        if k["public_root"] == "" {
            (world.publish)("publishKey", json!({"key":id,"public_root":public}))?;
            (world.say)(format!("Published public key {id}"));
        } else if k["public_root"] != public {
            // THE GUARD for a key: it is this provider's only if it is the
            // one derived from this provider's secret.
            return Err("Published public key differs from local custody key".into());
        }
    }
    for request in s["requests"].as_array().ok_or("Missing signing requests")? {
        if number(request, "requested_block")? > number(&s, "commit_num")? {
            continue;
        }
        // The same correlation check for a request (see the keys above);
        // the guard is the derived key, below.
        if request["provider"] != c.provider {
            return Err("Snapshot request row is not of the provider asked for".into());
        }
        // WHAT IS SIGNED: the record a proof shows; or, on a development
        // chain, the row.
        let (asked, block) = match chain {
            None => {
                let asked = Asked::of_row(request)?;
                let k = keys
                    .iter()
                    .find(|k| k["id"] == asked.key)
                    .ok_or("Unknown requested key")?;
                if k["public_root"] == "" {
                    return Err("Signing request under a key that is not published".into());
                }
                if k["public_root"] != signing_core::public_key(&secret.seed, asked.key)? {
                    return Err("Requested public key differs from derived key".into());
                }
                (asked, None)
            }
            Some(_) => match shown(c, number(request, "id")?, journal, world)? {
                None => continue,
                Some(shown) => (Asked::of_record(&shown.request), Some(shown.block)),
            },
        };
        // THE GUARD for a request: it is signed only for the key derived
        // here, whatever a row says of its provider.
        let root = signing_core::public_key(&secret.seed, asked.key)?;
        if signing_core::public_bytes(&signing_core::child_public(&root, &asked.path)?)?
            != asked.public
        {
            return Err("Requested public key differs from derived key".into());
        }
        if let Some(old) = journal.requests.get(&asked.id) {
            if Asked::of_row(old)? != asked {
                return Err("Finalized signing request changed".into());
            }
        }
        journal.requests.insert(asked.id, asked.row(block.as_ref()));
        store(&c.journal, journal)?;
        let signature =
            signing_core::sign(&secret.seed, asked.key, &asked.path, &hex(&asked.digest))?;
        (world.publish)(
            "publishSig",
            json!({"request": asked.id, "signature": signature}),
        )?;
        (world.say)(format!(
            "Published signature for request {}, key {}",
            asked.id, asked.key
        ));
    }
    Ok(())
}
fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() != 3 {
        return Err("Usage: signing-daemon generate DIR | once CONFIG | watch CONFIG".into());
    }
    if args[1] == "generate" {
        return generate(Path::new(&args[2]));
    }
    if args[1] != "once" && args[1] != "watch" {
        return Err("Unknown signing command".into());
    }
    let c: Config = serde_json::from_str(&fs::read_to_string(&args[2])?)?;
    if !c
        .provider
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return Err("Invalid provider name".into());
    }
    // A node is asked over https, or on its own socket (`unix:<path>`):
    // it serves nothing over plain HTTP on a port.
    if !c.node_url.starts_with("unix:/") && !c.node_url.starts_with("https://") {
        return Err("node_url is https://…, or unix:<path> for the node's own socket".into());
    }
    let secret: Secret = serde_json::from_str(&secure_read(&c.key_path)?)?;
    if secret.deployment != c.deployment {
        return Err("Secret belongs to another signing deployment".into());
    }
    // On proof, or on a development chain on its node's word: said wrong,
    // the daemon does not start.
    proven_chain(&c)?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .mode(0o600)
        .open(c.journal.with_extension("lock"))?;
    fs2::FileExt::try_lock_exclusive(&lock)?;
    let mut journal: Journal = if c.journal.exists() {
        serde_json::from_str(&secure_read(&c.journal)?)?
    } else {
        Journal::default()
    };
    loop {
        if args[1] == "once" {
            once(&c, &secret, &mut journal)?;
            return Ok(());
        }
        if let Err(e) = once(&c, &secret, &mut journal) {
            eprintln!("Signing cycle withheld: {e}");
        }
        std::thread::sleep(Duration::from_secs(3));
    }
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    const MINE: &str = "1111111111111111111111111111111111111111111111111111111111111111";
    const ANOTHERS: &str = "2222222222222222222222222222222222222222222222222222222222222222";
    const DIGEST: &str = "abababababababababababababababababababababababababababababababab";
    const PATH: [u32; 2] = [0, 7];

    /// A provider `sigone` with the secret MINE and an empty journal in a
    /// directory of this test's own, signing on its node's word (the
    /// development setting; `proving` makes it sign on proof).
    fn provider() -> (Config, Secret, Journal) {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "signing-daemon-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let c = Config {
            node_url: "unix:/nowhere".into(),
            host: "signhash.example".into(),
            chain_url: "http://example/".into(),
            cli_proxy: None,
            cli: "/nowhere/psibase".into(),
            provider: "sigone".into(),
            key_path: dir.join("signer.key"),
            auth_key_path: dir.join("account.key"),
            deployment: "d".into(),
            journal: dir.join("journal.json"),
            chain: None,
            start: None,
            sign_unproven: true,
        };
        let secret = Secret {
            deployment: "d".into(),
            seed: MINE.into(),
        };
        (c, secret, Journal::default())
    }
    /// The service's snapshot for `sigone`: key 1, whose published key is
    /// derived from `key_seed`, and one final request for a signature of
    /// DIGEST under the key derived from `request_seed`.
    fn snapshot_of(key_seed: &str, request_seed: &str) -> String {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let root = signing_core::public_key(key_seed, 1).unwrap();
        let asked =
            signing_core::child_public(&signing_core::public_key(request_seed, 1).unwrap(), &PATH)
                .unwrap();
        json!({
            "config": {"deployment": "d"},
            "keys": [{"id": 1, "provider": "sigone", "owner": "btc", "public_root": root, "requested_block": 5}],
            "requests": [{"id": 9, "key": 1, "provider": "sigone", "path": PATH, "hash": DIGEST,
                          "public_key": asked, "requested_block": 6, "signature": ""}],
            "block_num": 12, "commit_num": 10, "now": now,
        })
        .to_string()
    }
    /// One pass, and everything it did outside itself.
    struct Ran {
        ended: Result<()>,
        published: Vec<(String, Value)>,
        said: Vec<String>,
        asked: Vec<Ask>,
        journal: Journal,
        c: Config,
    }
    fn pass_of(
        c: Config,
        secret: &Secret,
        mut journal: Journal,
        body: &str,
        node: &mut dyn FnMut(&Ask) -> Result<Value>,
    ) -> Ran {
        let (mut published, mut said, mut asked) = (vec![], vec![], vec![]);
        let ended = pass(
            &c,
            body,
            secret,
            &mut journal,
            &mut World {
                publish: &mut |method, data| {
                    published.push((method.to_string(), data));
                    Ok(())
                },
                ask: &mut |ask| {
                    asked.push(ask.clone());
                    node(ask)
                },
                say: &mut |line| said.push(line),
            },
        );
        Ran {
            ended,
            published,
            said,
            asked,
            journal,
            c,
        }
    }
    /// One pass over `body` of a daemon that signs on its node's word: how
    /// it ended, and what it published. It asks for no proof.
    fn passed(body: &str) -> (Result<()>, Vec<(String, Value)>, Journal, Config) {
        let (c, secret, journal) = provider();
        let ran = pass_of(c, &secret, journal, body, &mut |ask| {
            panic!("a daemon that signs on its node's word asked for {ask:?}")
        });
        (ran.ended, ran.published, ran.journal, ran.c)
    }

    /// The control for the two refusals below: the same snapshot with this
    /// provider's own keys IS signed, and the signature is that key's.
    #[test]
    fn a_request_under_this_providers_own_key_is_signed() {
        let (ended, published, journal, c) = passed(&snapshot_of(MINE, MINE));
        ended.unwrap();
        assert_eq!(published.len(), 1);
        let (method, data) = &published[0];
        assert_eq!(method, "publishSig");
        assert_eq!(data["request"], 9);
        let public =
            signing_core::child_public(&signing_core::public_key(MINE, 1).unwrap(), &PATH).unwrap();
        signing_core::verify(&public, DIGEST, data["signature"].as_str().unwrap()).unwrap();
        // The journal was written before the signature left.
        assert!(journal.requests.contains_key(&9) && c.journal.exists());
    }

    // THE FAULT THESE CATCH: the name on a row is taken for whose it is. The
    // service writes back the name it was asked by, so the name says
    // nothing of whose a row is: a node that answers wrongly hands this
    // provider rows that say `sigone` and are another provider's. Nothing may be signed for them, nothing
    // journalled, nothing published. Tried by taking the checks out of
    // `pass`: without the request's key check the two request tests find
    // a signature published; without the key row's check its test fails
    // (the request's check still refuses, with its own words); without
    // both, all three find a signature published.
    #[test]
    fn a_key_row_with_this_providers_name_and_anothers_key_is_refused_and_nothing_is_signed() {
        let (ended, published, journal, c) = passed(&snapshot_of(ANOTHERS, ANOTHERS));
        assert_eq!(
            ended.unwrap_err().to_string(),
            "Published public key differs from local custody key"
        );
        assert!(published.is_empty(), "published: {published:?}");
        assert!(journal.requests.is_empty() && !c.journal.exists());
    }
    #[test]
    fn a_request_with_this_providers_name_under_anothers_key_is_refused_and_nothing_is_signed() {
        // The key row is this provider's own; the request names a key that
        // was derived from another secret.
        let (ended, published, journal, c) = passed(&snapshot_of(MINE, ANOTHERS));
        assert_eq!(
            ended.unwrap_err().to_string(),
            "Requested public key differs from derived key"
        );
        assert!(published.is_empty(), "published: {published:?}");
        assert!(journal.requests.is_empty() && !c.journal.exists());
    }
    /// A request is refused on its key even where the pass over the keys
    /// did not look at its key's row (the row is not final yet).
    #[test]
    fn a_request_whose_key_row_is_anothers_and_not_final_is_refused() {
        let mut s: Value = serde_json::from_str(&snapshot_of(ANOTHERS, MINE)).unwrap();
        s["keys"][0]["requested_block"] = json!(11);
        let (ended, published, journal, _) = passed(&s.to_string());
        assert_eq!(
            ended.unwrap_err().to_string(),
            "Requested public key differs from derived key"
        );
        assert!(published.is_empty() && journal.requests.is_empty());
    }
    /// What the name on a row still does. It is a correlation check and no
    /// guard (the guards are the key checks above): a row that is not
    /// spelled as the daemon asked is not an answer to its question, and
    /// stops the pass.
    #[test]
    fn a_row_not_spelled_as_asked_stops_the_pass() {
        let mut s: Value = serde_json::from_str(&snapshot_of(MINE, MINE)).unwrap();
        s["requests"][0]["provider"] = json!("sigtwo");
        let (ended, published, _, _) = passed(&s.to_string());
        assert_eq!(
            ended.unwrap_err().to_string(),
            "Snapshot request row is not of the provider asked for"
        );
        assert!(published.is_empty());
        let mut s: Value = serde_json::from_str(&snapshot_of(MINE, MINE)).unwrap();
        s["keys"][0]["provider"] = json!("#abogzjnifc7ta");
        let (ended, published, _, _) = passed(&s.to_string());
        assert_eq!(
            ended.unwrap_err().to_string(),
            "Snapshot key row is not of the provider asked for"
        );
        assert!(published.is_empty());
    }

    // ------------------------------------------------------------------
    // A DAEMON THAT SIGNS ON PROOF (gofractally/psibase#2732). Its node is
    // played from the chain `proof`'s tests make by hand, with one request
    // said in block 14 unless a test says otherwise.
    use crate::proof::tests::{plan, who, Chain, Curve, Plan};

    /// Request 9 as the signing service says it: a signature of `digest`
    /// under child PATH of key 1, the key derived from `seed`.
    fn record(seed: &str, digest: u8) -> signing_core::Requested {
        let root = signing_core::public_key(seed, 1).unwrap();
        signing_core::Requested {
            id: 9,
            key: 1,
            provider: psibase::account!("sigone").value,
            path: psio::pssz::BoundedList(PATH.to_vec()),
            digest: [digest; 32],
            public_key: signing_core::public_bytes(
                &signing_core::child_public(&root, &PATH).unwrap(),
            )
            .unwrap(),
        }
    }
    /// `plan`'s chain with `record` said in block `block`, alone there.
    fn saying(mut plan: Plan, block: u32, record: &signing_core::Requested) -> Chain {
        plan.events.insert(
            block,
            vec![merkle_core::Leaf {
                emitter: proof::EMITTER,
                key: signing_core::request_key(record.id).to_vec(),
                value: record.packed(),
            }],
        );
        plan.chain()
    }
    /// The chain of most tests: this provider's request for DIGEST, said
    /// in block 14.
    fn chain() -> Chain {
        saying(plan(Curve::K1), 14, &record(MINE, 0xab))
    }
    /// What `merkle+1` answers about the request said in block `event`,
    /// final by the commits of block `confirmed`, to a daemon that has
    /// followed `known` changes of producers.
    fn proofs(chain: &Chain, event: u32, confirmed: u32, known: u32) -> Value {
        let leaf = &chain.events[&event][0];
        let events = RelayProof::Events(relay_core::EventsProof {
            block: event,
            siblings: vec![],
            partitionRoots: vec![],
            paths: vec![chain.path(event, 0)],
        });
        let block = RelayProof::Block(chain.block(event, confirmed, known as usize));
        json!({"blockProofs": {
            "found": [{"value": hex(&leaf.value)}],
            "proven": [{"keys": [hex(&leaf.key)], "proof": hex(&psio::to_pssz(&events))}],
            "waiting": [],
            "checkpoints": [{"proof": hex(&psio::to_pssz(&block))}],
            "checkpointsWaiting": [],
        }})
    }
    fn line(chain: &Chain) -> Value {
        json!({"descent": {"proof": hex(&psio::to_pssz(&RelayProof::Descent(chain.descent())))}})
    }
    /// A node of `chain` that answers truly.
    fn node(chain: &Chain) -> impl FnMut(&Ask) -> Result<Value> + '_ {
        move |ask| {
            Ok(match ask {
                Ask::Line => line(chain),
                Ask::Request { changes, .. } => proofs(chain, 14, 15, *changes),
            })
        }
    }
    /// `provider()`, signing on proof of `chain`.
    fn proving(chain: &Chain) -> (Config, Secret, Journal) {
        let (mut c, secret, journal) = provider();
        c.sign_unproven = false;
        c.chain = Some(hex(&chain.id(2)));
        (c, secret, journal)
    }
    /// The one signature a pass published, checked against the key derived
    /// from MINE for a digest of this byte.
    fn signed_for(ran: &Ran, digest: u8) {
        assert_eq!(ran.published.len(), 1, "published: {:?}", ran.published);
        let (method, data) = &ran.published[0];
        assert_eq!(
            (method.as_str(), &data["request"]),
            ("publishSig", &json!(9))
        );
        let public =
            signing_core::child_public(&signing_core::public_key(MINE, 1).unwrap(), &PATH).unwrap();
        signing_core::verify(
            &public,
            &hex(&[digest; 32]),
            data["signature"].as_str().unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn a_proven_request_is_signed_and_the_daemon_stands_where_the_proof_ends() {
        let chain = chain();
        let (c, secret, journal) = proving(&chain);
        let ran = pass_of(
            c,
            &secret,
            journal,
            &snapshot_of(MINE, MINE),
            &mut node(&chain),
        );
        ran.ended.as_ref().unwrap();
        // New to the chain: it follows the producers from the first block,
        // and asks for the request from where that took it.
        assert_eq!(ran.asked, [Ask::Line, Ask::Request { id: 9, changes: 2 }]);
        signed_for(&ran, 0xab);
        assert_eq!(ran.journal.stands, Some(Stands::of(&chain.stands(2), None)));
        // The journal holds the request with the block it was shown in,
        // and was written before the signature left.
        assert_eq!(ran.journal.requests[&9]["block"], hex(&chain.id(14)));
        let kept: Journal = serde_json::from_str(&secure_read(&ran.c.journal).unwrap()).unwrap();
        assert_eq!(kept.requests, ran.journal.requests);
        assert_eq!(kept.stands, ran.journal.stands);
        // The next pass asks for no line: it stands somewhere.
        let again = pass_of(
            ran.c,
            &secret,
            kept,
            &snapshot_of(MINE, MINE),
            &mut node(&chain),
        );
        again.ended.as_ref().unwrap();
        assert_eq!(again.asked, [Ask::Request { id: 9, changes: 2 }]);
        signed_for(&again, 0xab);
    }

    /// THE FAULT OF THE ISSUE: a provider's node says a request waits that
    /// nobody made. It has no proof to hand, so it gets no signature,
    /// whatever it hands instead.
    #[test]
    fn a_request_the_node_invents_is_not_signed() {
        let honest = chain();
        let standing = || {
            let (c, secret, mut journal) = proving(&honest);
            journal.stands = Some(Stands::of(&honest.stands(2), None));
            (c, secret, journal)
        };
        // It says there is no proof yet: nothing is signed, nothing is
        // wrong, and the reason is said.
        let (c, secret, journal) = standing();
        let ran = pass_of(c, &secret, journal, &snapshot_of(MINE, MINE), &mut |_| {
            Ok(
                json!({"blockProofs": {"found": [], "proven": [], "checkpoints": [],
                "waiting": [{"why": "there is no event under this emitter and key yet"}],
                "checkpointsWaiting": []}}),
            )
        });
        ran.ended.as_ref().unwrap();
        assert!(ran.published.is_empty() && ran.journal.requests.is_empty());
        assert_eq!(
            ran.said,
            [
                "Request 9 is not signed: the node gives no proof of it yet (there is no event \
              under this emitter and key yet)"
            ]
        );
        // The event is there and the node holds no commits for its block.
        let (c, secret, journal) = standing();
        let ran = pass_of(c, &secret, journal, &snapshot_of(MINE, MINE), &mut |_| {
            let mut given = proofs(&honest, 14, 15, 2);
            given["blockProofs"]["checkpoints"] = json!([]);
            given["blockProofs"]["checkpointsWaiting"] =
                json!([{"why": "this node does not hold the producers' commits"}]);
            Ok(given)
        });
        ran.ended.as_ref().unwrap();
        assert!(ran.published.is_empty() && ran.journal.requests.is_empty());
        assert_eq!(
            ran.said,
            [
                "Request 9 is not signed: the node gives no proof of it yet (this node does not \
              hold the producers' commits)"
            ]
        );

        // It hands commits it signed itself: wrong. The pass stops, and
        // what it handed is in the journal with the reason.
        let forged = {
            let mut plan = plan(Curve::K1);
            plan.forged = 100;
            saying(plan, 14, &record(MINE, 0xab))
        };
        let (c, secret, journal) = standing();
        let ran = pass_of(c, &secret, journal, &snapshot_of(MINE, MINE), &mut |_| {
            Ok(proofs(&forged, 14, 15, 2))
        });
        assert_eq!(
            ran.ended.as_ref().unwrap_err().to_string(),
            "The node handed a proof of request 9 that is not one: a producer's signature in \
             the proof is not that producer's"
        );
        assert!(ran.published.is_empty() && ran.journal.requests.is_empty());
        assert_eq!(ran.journal.refused.len(), 1);
        let refused = &ran.journal.refused[0];
        assert_eq!(refused["request"], 9);
        assert_eq!(
            refused["why"],
            "a producer's signature in the proof is not that producer's"
        );
        assert_eq!(refused["value"], hex(&record(MINE, 0xab).packed()));
        assert_eq!(
            refused["block"],
            hex(&psio::to_pssz(&forged.block(14, 15, 2)))
        );
        let kept: Journal = serde_json::from_str(&secure_read(&ran.c.journal).unwrap()).unwrap();
        assert_eq!(kept.refused, ran.journal.refused);

        // It hands a real block's proof with a request the block does not
        // hold (another digest under the same id): wrong.
        let (c, secret, journal) = standing();
        let ran = pass_of(c, &secret, journal, &snapshot_of(MINE, MINE), &mut |_| {
            let mut given = proofs(&honest, 14, 15, 2);
            given["blockProofs"]["found"][0]["value"] = json!(hex(&record(MINE, 0xcd).packed()));
            Ok(given)
        });
        assert_eq!(
            ran.ended.as_ref().unwrap_err().to_string(),
            "The node handed a proof of request 9 that is not one: a leaf claimed is not under \
             its partition's root by its path"
        );
        assert!(ran.published.is_empty() && ran.journal.requests.is_empty());
        assert_eq!(ran.journal.refused.len(), 1);
    }

    /// Where a daemon has followed to is kept at once, whether or not the
    /// pass then signs anything.
    #[test]
    fn where_a_daemon_stands_is_kept_as_soon_as_it_has_followed() {
        let chain = chain();
        let (c, secret, journal) = proving(&chain);
        let ran = pass_of(c, &secret, journal, &snapshot_of(MINE, MINE), &mut |ask| {
            Ok(match ask {
                Ask::Line => line(&chain),
                Ask::Request { .. } => json!({"blockProofs": {"found": [], "proven": [],
                    "checkpoints": [], "checkpointsWaiting": [],
                    "waiting": [{"why": "the event is not kept on this node"}]}}),
            })
        });
        ran.ended.as_ref().unwrap();
        assert!(ran.published.is_empty());
        let kept: Journal = serde_json::from_str(&secure_read(&ran.c.journal).unwrap()).unwrap();
        assert_eq!(kept.stands, Some(Stands::of(&chain.stands(2), None)));
    }

    /// The node's rows are a hint of what to ask a proof for. What is
    /// signed is the record the proof shows.
    #[test]
    fn what_is_signed_is_the_record_proven_not_the_row() {
        let chain = saying(plan(Curve::K1), 14, &record(MINE, 0xcd));
        let (c, secret, journal) = proving(&chain);
        // The row says DIGEST (ab…); the chain said cd….
        let ran = pass_of(
            c,
            &secret,
            journal,
            &snapshot_of(MINE, MINE),
            &mut node(&chain),
        );
        ran.ended.as_ref().unwrap();
        signed_for(&ran, 0xcd);
        assert_eq!(ran.journal.requests[&9]["hash"], hex(&[0xcd; 32]));
    }

    /// A request that is proven and is under another's key: the guard is
    /// the key derived here, as it is for a row.
    #[test]
    fn a_proven_request_under_anothers_key_is_refused() {
        let chain = saying(plan(Curve::K1), 14, &record(ANOTHERS, 0xab));
        let (c, secret, journal) = proving(&chain);
        let ran = pass_of(
            c,
            &secret,
            journal,
            &snapshot_of(MINE, MINE),
            &mut node(&chain),
        );
        assert_eq!(
            ran.ended.as_ref().unwrap_err().to_string(),
            "Requested public key differs from derived key"
        );
        assert!(ran.published.is_empty() && ran.journal.requests.is_empty());
    }

    /// A daemon new to a chain that has changed its producers starts from
    /// the point its provider names, and follows no older set.
    #[test]
    fn a_new_daemon_starts_from_the_point_its_provider_names() {
        let chain = chain();
        for known in [1, 2] {
            let (mut c, secret, journal) = proving(&chain);
            let stands = chain.stands(known);
            c.start = Some(Start {
                consensus: hex(&stands.consensus),
                changes: stands.changes,
                block: hex(&chain.id(8)),
            });
            let ran = pass_of(
                c,
                &secret,
                journal,
                &snapshot_of(MINE, MINE),
                &mut node(&chain),
            );
            ran.ended.as_ref().unwrap();
            assert_eq!(
                ran.asked,
                [Ask::Request {
                    id: 9,
                    changes: known as u32
                }]
            );
            signed_for(&ran, 0xab);
            // Taken forward by the proof, and still saying where it began.
            assert_eq!(
                ran.journal.stands,
                Some(Stands::of(&chain.stands(2), Some(hex(&chain.id(8)))))
            );
        }
        // A point that is not on the chain's line: no proof leads from it.
        let (mut c, secret, journal) = proving(&chain);
        c.start = Some(Start {
            consensus: hex(&[9; 32]),
            changes: 2,
            block: hex(&chain.id(8)),
        });
        let ran = pass_of(
            c,
            &secret,
            journal,
            &snapshot_of(MINE, MINE),
            &mut node(&chain),
        );
        assert_eq!(
            ran.ended.as_ref().unwrap_err().to_string(),
            "The node handed a proof of request 9 that is not one: the producer changes do not \
             lead to the consensus the claim names"
        );
        assert!(ran.published.is_empty());
        // A point that is not written as one.
        let (mut c, secret, journal) = proving(&chain);
        c.start = Some(Start {
            consensus: "09".into(),
            changes: 2,
            block: hex(&chain.id(8)),
        });
        let ran = pass_of(
            c,
            &secret,
            journal,
            &snapshot_of(MINE, MINE),
            &mut node(&chain),
        );
        assert_eq!(
            ran.ended.as_ref().unwrap_err().to_string(),
            "start.consensus is 32 bytes of hex"
        );
        assert!(ran.asked.is_empty() && ran.published.is_empty());
    }

    /// A CHAIN STARTED WITH NO BLOCK KEY has a first producer that signs
    /// nothing, so no proof leads from its first block. A daemon new to it
    /// signs nothing, says why and calls nothing wrong; started from a
    /// point its provider names, after producers with keys took office,
    /// it signs.
    #[test]
    fn a_chain_started_with_no_block_key_is_followed_only_from_a_later_point() {
        let mut unsigned = plan(Curve::K1);
        unsigned.first = vec![who("prod", Curve::NoKey, 1)];
        let chain = saying(unsigned, 14, &record(MINE, 0xab));
        let (c, secret, journal) = proving(&chain);
        let ran = pass_of(
            c,
            &secret,
            journal,
            &snapshot_of(MINE, MINE),
            &mut node(&chain),
        );
        ran.ended.as_ref().unwrap();
        assert_eq!(ran.asked, [Ask::Line]);
        assert!(ran.published.is_empty() && ran.journal.requests.is_empty());
        assert!(ran.journal.stands.is_none() && ran.journal.refused.is_empty());
        assert_eq!(ran.said.len(), 1, "{:?}", ran.said);
        assert!(
            ran.said[0].starts_with(
                "The chain's producers are not followed: the chain has producers with no key"
            ) && ran.said[0].ends_with("names a later point to start from"),
            "{}",
            ran.said[0]
        );

        let (mut c, secret, journal) = proving(&chain);
        c.start = Some(Start {
            consensus: hex(&chain.stands(1).consensus),
            changes: 1,
            block: hex(&chain.id(8)),
        });
        let ran = pass_of(
            c,
            &secret,
            journal,
            &snapshot_of(MINE, MINE),
            &mut node(&chain),
        );
        ran.ended.as_ref().unwrap();
        signed_for(&ran, 0xab);
    }

    /// A daemon too far behind for one proof follows the producers along
    /// the chain's line, then asks for the request again.
    #[test]
    fn a_daemon_far_behind_follows_the_producers_and_asks_again() {
        let mut plan = plan(Curve::K1);
        let many: Vec<_> = (0..131u8)
            .map(|n| who(&format!("p{n}"), Curve::K1, n + 2))
            .collect();
        plan.four = many[..130].to_vec();
        plan.five = many[1..].to_vec();
        let chain = saying(plan, 14, &record(MINE, 0xab));
        let (c, secret, mut journal) = proving(&chain);
        journal.stands = Some(Stands::of(&chain.stands(0), None));
        let ran = pass_of(
            c,
            &secret,
            journal,
            &snapshot_of(MINE, MINE),
            &mut node(&chain),
        );
        ran.ended.as_ref().unwrap();
        assert_eq!(
            ran.asked,
            [
                Ask::Request { id: 9, changes: 0 },
                Ask::Line,
                Ask::Request { id: 9, changes: 2 }
            ]
        );
        signed_for(&ran, 0xab);
        assert_eq!(ran.journal.stands, Some(Stands::of(&chain.stands(2), None)));
    }

    /// A request that can never be shown to this daemon is said on every
    /// pass and is not called wrong: the pass goes on.
    #[test]
    fn a_request_no_proof_can_show_is_said_and_the_pass_goes_on() {
        // Said in block 3, while the chain's first producers, who do not
        // commit blocks, were in office.
        let chain = saying(plan(Curve::K1), 3, &record(MINE, 0xab));
        let (c, secret, mut journal) = proving(&chain);
        journal.stands = Some(Stands::of(&chain.stands(0), None));
        let ran = pass_of(c, &secret, journal, &snapshot_of(MINE, MINE), &mut |_| {
            Ok(proofs(&chain, 3, 4, 0))
        });
        ran.ended.as_ref().unwrap();
        assert!(ran.published.is_empty() && ran.journal.requests.is_empty());
        assert!(ran.journal.refused.is_empty());
        assert_eq!(
            ran.said,
            [
                "Request 9 is not signed: the chain is crash-tolerant: it gives no proof that a \
              block is irreversible"
            ]
        );
    }

    /// A line of producers that is not the chain's is wrong: a daemon new
    /// to the chain stands nowhere, and the pass stops.
    #[test]
    fn a_line_that_is_not_the_chains_is_refused_and_kept() {
        let honest = chain();
        let forged = {
            let mut plan = plan(Curve::K1);
            plan.forged = 100;
            saying(plan, 14, &record(MINE, 0xab))
        };
        let (c, secret, journal) = proving(&honest);
        let ran = pass_of(
            c,
            &secret,
            journal,
            &snapshot_of(MINE, MINE),
            &mut node(&forged),
        );
        assert_eq!(
            ran.ended.as_ref().unwrap_err().to_string(),
            "The node handed a line of producers that is not the chain's: a producer's \
             signature in the proof is not that producer's"
        );
        assert_eq!(ran.asked, [Ask::Line]);
        assert!(ran.published.is_empty() && ran.journal.stands.is_none());
        assert_eq!(
            ran.journal.refused[0]["line"],
            hex(&psio::to_pssz(&RelayProof::Descent(forged.descent())))
        );
        // A node that is of another chain altogether.
        let (mut c, secret, journal) = proving(&honest);
        c.chain = Some(hex(&[7; 32]));
        let ran = pass_of(
            c,
            &secret,
            journal,
            &snapshot_of(MINE, MINE),
            &mut node(&honest),
        );
        assert_eq!(
            ran.ended.as_ref().unwrap_err().to_string(),
            "The node handed a line of producers that is not the chain's: the header given is \
             not the chain's first block: its id is not the chain id"
        );
        // And a journal kept on another chain than the configuration names.
        let (c, secret, mut journal) = proving(&honest);
        journal.stands = Some(Stands {
            chain: hex(&[7; 32]),
            ..Stands::of(&honest.stands(2), None)
        });
        let ran = pass_of(
            c,
            &secret,
            journal,
            &snapshot_of(MINE, MINE),
            &mut node(&honest),
        );
        assert_eq!(
            ran.ended.as_ref().unwrap_err().to_string(),
            "The journal is of another chain than the configuration names"
        );
        assert!(ran.asked.is_empty() && ran.published.is_empty());
    }

    /// The journal keeps the last few things a node handed that were not
    /// proofs, and no more.
    #[test]
    fn the_journal_keeps_the_last_four_refusals() {
        let honest = chain();
        let (c, secret, mut journal) = proving(&honest);
        journal.stands = Some(Stands::of(&honest.stands(2), None));
        let mut c = Some(c);
        for n in 0..6u8 {
            let ran = pass_of(
                c.take().unwrap(),
                &secret,
                journal,
                &snapshot_of(MINE, MINE),
                &mut |_| {
                    let mut given = proofs(&honest, 14, 15, 2);
                    given["blockProofs"]["found"][0]["value"] =
                        json!(hex(&record(MINE, n).packed()));
                    Ok(given)
                },
            );
            assert!(ran.ended.is_err());
            journal = ran.journal;
            c = Some(ran.c);
        }
        let values: Vec<_> = journal
            .refused
            .iter()
            .map(|refused| refused["value"].clone())
            .collect();
        assert_eq!(
            values,
            (2..6u8)
                .map(|n| json!(hex(&record(MINE, n).packed())))
                .collect::<Vec<_>>()
        );
    }

    /// An answer that cannot be read is no proof of anything: the pass
    /// stops with nothing signed.
    #[test]
    fn an_answer_that_cannot_be_read_stops_the_pass() {
        let chain = chain();
        let ended = |change: &dyn Fn(&mut Value)| {
            let (c, secret, mut journal) = proving(&chain);
            journal.stands = Some(Stands::of(&chain.stands(2), None));
            let ran = pass_of(c, &secret, journal, &snapshot_of(MINE, MINE), &mut |_| {
                let mut given = proofs(&chain, 14, 15, 2);
                change(&mut given["blockProofs"]);
                Ok(given)
            });
            assert!(ran.published.is_empty() && ran.journal.requests.is_empty());
            ran.ended.unwrap_err().to_string()
        };
        assert_eq!(
            ended(&|by| by["found"][0]["value"] = json!("zz")),
            "The node's answer has no event in hex"
        );
        assert_eq!(
            ended(&|by| by["proven"][0]["keys"] = json!(["0100000000000000ff"])),
            "The node's answer does not name the request among the events it proves"
        );
        assert_eq!(
            ended(&|by| by["proven"][0]["proof"] = by["checkpoints"][0]["proof"].clone()),
            "The node's answer has a proof of the event that cannot be read"
        );
        assert_eq!(
            ended(&|by| by["checkpoints"][0]["proof"] = by["proven"][0]["proof"].clone()),
            "The node's answer has a proof of the block that cannot be read"
        );
    }

    /// The questions, as the node's `merkle` query service takes them.
    #[test]
    fn the_questions_a_daemon_asks_its_node() {
        assert_eq!(Ask::Line.query(), "query { descent { proof } }");
        assert_eq!(
            Ask::Request { id: 9, changes: 2 }.query(),
            "query { blockProofs(relay: \"signhash\", keys: [\"010000000000000009\"], \
             changesKnown: 2, blocksHeld: []) { found { value } proven { keys proof } waiting \
             { why } checkpoints { proof } checkpointsWaiting { why } } }"
        );
        assert_eq!(
            merkle_host("signhash.psibase.example").unwrap(),
            "merkle.psibase.example"
        );
    }

    /// One way of signing is written, never both and never neither.
    #[test]
    fn a_configuration_names_the_chain_or_the_development_setting() {
        let (mut c, _, _) = provider();
        assert_eq!(proven_chain(&c).unwrap(), None);
        c.chain = Some(hex(&[7; 32]));
        assert_eq!(
            proven_chain(&c).unwrap_err().to_string(),
            "chain and sign_unproven are not written together: a daemon signs on proof or on \
             its node's word"
        );
        c.sign_unproven = false;
        assert_eq!(proven_chain(&c).unwrap(), Some([7; 32]));
        c.chain = Some("07".into());
        assert_eq!(
            proven_chain(&c).unwrap_err().to_string(),
            "chain is the chain's id: 32 bytes of hex"
        );
        c.chain = None;
        assert_eq!(
            proven_chain(&c).unwrap_err().to_string(),
            "The configuration names the chain's id (chain); or, for a development chain only, \
             sign_unproven"
        );
    }

    /// The development setting is said on every pass.
    #[test]
    fn signing_on_the_nodes_word_is_said_on_every_pass() {
        let (c, secret, journal) = provider();
        let ran = pass_of(c, &secret, journal, &snapshot_of(MINE, MINE), &mut |ask| {
            panic!("asked for {ask:?}")
        });
        ran.ended.as_ref().unwrap();
        assert_eq!(
            ran.said,
            [
                "DEVELOPMENT SETTING sign_unproven: this daemon signs what its node says was \
                 asked, with no proof. Never where a key holds anything real.",
                "Published signature for request 9, key 1"
            ]
        );
    }

    /// A request the journal holds is signed again only as it was: by
    /// what is signed, however a row words the rest.
    #[test]
    fn a_request_that_changed_since_it_was_journalled_is_refused() {
        let row = |hash: &str| {
            let mut s: Value = serde_json::from_str(&snapshot_of(MINE, MINE)).unwrap();
            s["requests"][0]["hash"] = json!(hash);
            s["requests"][0].clone()
        };
        // Journalled as the row it was (a journal of before): the same
        // request is signed again.
        let (c, secret, mut journal) = provider();
        journal.requests.insert(9, row(DIGEST));
        let ran = pass_of(c, &secret, journal, &snapshot_of(MINE, MINE), &mut |ask| {
            panic!("asked for {ask:?}")
        });
        ran.ended.as_ref().unwrap();
        signed_for(&ran, 0xab);
        // Journalled for another digest: refused.
        let (c, secret, mut journal) = provider();
        journal.requests.insert(9, row(&hex(&[0xcd; 32])));
        let ran = pass_of(c, &secret, journal, &snapshot_of(MINE, MINE), &mut |ask| {
            panic!("asked for {ask:?}")
        });
        assert_eq!(
            ran.ended.as_ref().unwrap_err().to_string(),
            "Finalized signing request changed"
        );
        assert!(ran.published.is_empty());
    }

    #[test]
    fn a_snapshot_whose_final_block_is_after_its_head_is_refused() {
        let mut s: Value = serde_json::from_str(&snapshot_of(MINE, MINE)).unwrap();
        s["commit_num"] = json!(13);
        let (ended, published, _, _) = passed(&s.to_string());
        assert_eq!(
            ended.unwrap_err().to_string(),
            "The node's snapshot names a final block after its head"
        );
        assert!(published.is_empty());
    }
}

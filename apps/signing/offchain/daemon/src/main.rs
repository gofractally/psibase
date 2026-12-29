//! Generic signature-only daemon. Depends only on cryptography, HTTP and Psibase submission.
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
    /// Seconds between two looks at the chain under `watch`; 3 if not given.
    #[serde(default)]
    poll_seconds: Option<u64>,
    /// THE KEY OWNERS THIS PROVIDER TELLS of each signature it publishes
    /// under their keys: the owner's action `sigPublished(request)`, sent
    /// by this provider after `publishSig` in the same transaction. None
    /// if not given. An owner's action runs at this provider's cost, and
    /// anybody can be a key's owner: so only the owners named here are
    /// told, and no other owner has anything of its own run.
    #[serde(default)]
    tell: Vec<String>,
}
/// One action of a transaction this provider sends: the service, its
/// method, and the arguments.
type Action = (String, &'static str, Value);
impl Config {
    /// How long `watch` waits between two looks at the chain: at least a
    /// second.
    fn pause(&self) -> Duration {
        Duration::from_secs(self.poll_seconds.unwrap_or(3).max(1))
    }
}
/// Requests whose signature the chain refused, and for how many looks each
/// is left alone before it is offered again: 1 after its first refusal,
/// then 2, 4, and so on to 64. A refusal is one request's: the others are
/// signed and published all the same.
///
/// And the owners that were not told of a signature that is published: a
/// telling sent in a transaction of its own that the chain refused. The
/// request is not shown to this provider again, so the telling is kept
/// here and sent again, as seldom as a refused signature is offered again,
/// and given up at its eighth refusal (some seven minutes of looks every
/// three seconds): whoever waits for the payment then collects the
/// signatures with a press. Kept in memory only: a daemon that is started
/// again tells nobody of what it published before.
#[derive(Default)]
struct Refused {
    /// By request: how often it was refused, and for how many more looks
    /// it is left alone.
    requests: BTreeMap<u64, (u32, u32)>,
    /// By request: the telling its owner did not take, how often it was
    /// refused, and for how many more looks it is left alone.
    untold: BTreeMap<u64, (Action, u32, u32)>,
}
impl Refused {
    /// Whether `id` is left alone this look.
    fn waits(&mut self, id: u64) -> bool {
        match self.requests.get_mut(&id) {
            Some((_, left)) if *left > 0 => {
                *left -= 1;
                true
            }
            _ => false,
        }
    }
    fn refused(&mut self, id: u64) {
        let times = self.requests.get(&id).map_or(0, |(times, _)| *times) + 1;
        self.requests
            .insert(id, (times, 1u32 << (times - 1).min(6)));
    }
    /// The owner did not take `telling` of request `id`, sent alone:
    /// whether it is kept to be sent again (not at its eighth refusal).
    fn not_told(&mut self, id: u64, telling: &Action) -> bool {
        let times = self.untold.get(&id).map_or(0, |(_, times, _)| *times) + 1;
        if times >= 8 {
            self.untold.remove(&id);
            return false;
        }
        self.untold
            .insert(id, (telling.clone(), times, 1u32 << (times - 1)));
        true
    }
    /// The tellings to send again this look.
    fn to_tell(&mut self) -> Vec<(u64, Action)> {
        let mut due = vec![];
        for (id, (telling, _, left)) in self.untold.iter_mut() {
            if *left > 0 {
                *left -= 1;
            } else {
                due.push((*id, telling.clone()));
            }
        }
        due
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
/// One transaction of `actions`, each sent by this provider.
fn submit(c: &Config, actions: &[Action]) -> Result<()> {
    secure_read(&c.auth_key_path)?;
    let actions: Vec<Value> = actions
        .iter()
        .map(|(service, method, data)| {
            json!({"sender":c.provider,"service":service,"method":method,"data":data})
        })
        .collect();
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
/// The signing service's snapshot for this provider, as the node answers it.
/// `node_url` is `https://…`, or `unix:<path>`: the provider's own node's
/// socket (a node serves nothing over plain HTTP on a port: such a port
/// only redirects to https). Over the socket it is one HTTP/1.0 request,
/// answered whole and closed.
fn snapshot(c: &Config) -> Result<String> {
    let mut body = String::new();
    if let Some(path) = c.node_url.strip_prefix("unix:") {
        let mut stream = std::os::unix::net::UnixStream::connect(path)?;
        stream.set_read_timeout(Some(Duration::from_secs(15)))?;
        stream.set_write_timeout(Some(Duration::from_secs(15)))?;
        write!(
            stream,
            "GET /snapshot?provider={} HTTP/1.0\r\nHost: {}\r\nAccept: application/json\r\n\r\n",
            c.provider, c.host
        )?;
        let mut reply = Vec::new();
        stream.take(4_100_001).read_to_end(&mut reply)?;
        let end = reply
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .ok_or("The node's answer on its socket is not HTTP")?;
        let head = String::from_utf8_lossy(&reply[..end]).to_string();
        let status = head.split_whitespace().nth(1).unwrap_or("");
        if status != "200" {
            return Err(format!("The node answered the snapshot with status {status}").into());
        }
        if head
            .to_ascii_lowercase()
            .contains("transfer-encoding: chunked")
        {
            return Err("The node's answer on its socket is chunked".into());
        }
        body = String::from_utf8(reply[end + 4..].to_vec())?;
    } else {
        let r = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(15))
            .redirects(0)
            .build()
            .get(&format!(
                "{}/snapshot?provider={}",
                c.node_url.trim_end_matches('/'),
                c.provider
            ))
            .set("Host", &c.host)
            .call()?;
        r.into_reader().take(4_000_001).read_to_string(&mut body)?;
    }
    if body.len() > 4_000_000 {
        return Err("Signing snapshot exceeds limit".into());
    }
    Ok(body)
}
fn once(c: &Config, secret: &Secret, journal: &mut Journal, refused: &mut Refused) -> Result<()> {
    let body = snapshot(c)?;
    pass(c, &body, secret, journal, refused, &mut |actions| {
        submit(c, actions)
    })
}
/// One look at what the chain asks of this provider (`body`: the signing
/// service's snapshot), and what is published for it through `publish`
/// (one transaction of the actions it is given).
///
/// WHAT KEEPS THIS PROVIDER FROM SIGNING ANOTHER'S ROWS IS THE KEY, not the
/// name on a row: each key is derived here from this provider's own
/// secret, a key row whose published key differs is refused, and so is a
/// request whose key is not the one derived for it. So a row that is
/// another provider's has nothing signed for it, whatever name it carries
/// (the tests below). (A key row that says no key was published yet is
/// answered with this provider's own public key for it; the chain takes
/// that from the key's provider only.)
///
/// WHAT NOTHING HERE KEEPS A NODE FROM: inventing a request under this
/// provider's OWN key. The daemon believes its node about what was asked
/// and that it is final; that is why a provider asks a node it trusts
/// (README, "Security boundary").
fn pass(
    c: &Config,
    body: &str,
    secret: &Secret,
    journal: &mut Journal,
    refused: &mut Refused,
    publish: &mut dyn FnMut(&[Action]) -> Result<()>,
) -> Result<()> {
    const SIGNING: &str = "signhash";
    let s: Value = serde_json::from_str(body)?;
    if s["config"]["deployment"] != c.deployment {
        return Err("Signing deployment identity mismatch".into());
    }
    let local = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs();
    if number(&s, "now")?.abs_diff(local) > 120
        || number(&s, "commit_num")? > number(&s, "block_num")?
    {
        return Err("Stale or invalid Psibase finality state".into());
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
            publish(&[(
                SIGNING.into(),
                "publishKey",
                json!({"key":id,"public_root":public}),
            )])?;
            println!("Published public key {id}");
        } else if k["public_root"] != public {
            // THE GUARD for a key: it is this provider's only if it is the
            // one derived from this provider's secret.
            return Err("Published public key differs from local custody key".into());
        }
    }
    // OWNERS NOT TOLD YET of a signature that is published are told
    // again (`Refused`), each in a transaction of its own.
    for (id, telling) in refused.to_tell() {
        let owner = &telling.0;
        match publish(std::slice::from_ref(&telling)) {
            Ok(()) => {
                refused.untold.remove(&id);
                println!("Told {owner} of request {id}");
            }
            Err(e) if refused.not_told(id, &telling) => {
                eprintln!("{owner} was not told of request {id}: {e}");
            }
            Err(e) => {
                eprintln!("{owner} was not told of request {id}, and is told no more: {e}");
            }
        }
    }
    let mut first_refusal = None;
    let requests = s["requests"].as_array().ok_or("Missing signing requests")?;
    // (A refused request that waits no longer is forgotten.)
    refused
        .requests
        .retain(|id, _| requests.iter().any(|request| request["id"] == *id));
    for request in requests {
        if number(request, "requested_block")? > number(&s, "commit_num")? {
            continue;
        }
        let id = number(request, "id")?;
        if refused.waits(id) {
            continue;
        }
        let key = u32::try_from(number(request, "key")?)?;
        let k = keys
            .iter()
            .find(|k| k["id"] == key)
            .ok_or("Unknown requested key")?;
        // The same correlation check for a request (see the keys above);
        // the guard is the derived key, below.
        if request["provider"] != c.provider {
            return Err("Snapshot request row is not of the provider asked for".into());
        }
        if k["public_root"] == "" {
            return Err("Signing request under a key that is not published".into());
        }
        let path: Vec<u32> = serde_json::from_value(request["path"].clone())?;
        let hash = request["hash"].as_str().ok_or("Missing digest")?;
        let root = signing_core::public_key(&secret.seed, key)?;
        // THE GUARD for a request: it is signed only for the key derived
        // here, whatever the row says of its provider.
        if k["public_root"] != root
            || signing_core::child_public(&root, &path)? != request["public_key"]
        {
            return Err("Requested public key differs from derived key".into());
        }
        if let Some(old) = journal.requests.get(&id) {
            if old != request {
                return Err("Finalized signing request changed".into());
            }
        }
        journal.requests.insert(id, request.clone());
        store(&c.journal, journal)?;
        let signature = signing_core::sign(&secret.seed, key, &path, hash)?;
        let publication: Action = (
            SIGNING.into(),
            "publishSig",
            json!({"request":id,"signature":signature}),
        );
        // THE KEY'S OWNER IS TOLD, where this provider names it (`tell`):
        // its `sigPublished(request)` follows the publication in the same
        // transaction, so the owner finds the signature published.
        let telling: Option<Action> = k["owner"]
            .as_str()
            .filter(|owner| c.tell.iter().any(|told| told == owner))
            .map(|owner| (owner.to_string(), "sigPublished", json!({"request":id})));
        let mut sent = match &telling {
            Some(telling) => publish(&[publication.clone(), telling.clone()]),
            None => publish(std::slice::from_ref(&publication)),
        };
        // A TELLING NEVER HOLDS A SIGNATURE BACK: a transaction the chain
        // refuses with the owner told is sent again as the publication
        // alone. (Which of the two it refused is not asked: where it was
        // the publication, this one is refused too.)
        //
        // AND THE OWNER IS THEN TOLD ALL THE SAME, in a transaction of its
        // own, whatever became of the publication: a request whose
        // signature is published is not shown to this provider again, so
        // nothing later would tell. (Taken alone: the owner finds it
        // published. Refused because somebody published this signature
        // first, which anybody who has seen it may: the owner finds that
        // one. The two refusals cannot be told apart here, so the owner
        // is told after both.) A TELLING THE CHAIN REFUSES ALONE IS KEPT
        // and sent again at later looks (`Refused`).
        if let (Err(e), Some(telling)) = (&sent, &telling) {
            let owner = &telling.0;
            eprintln!("Request {id} was not taken with {owner} told ({e}): published alone");
            sent = publish(std::slice::from_ref(&publication));
            match publish(std::slice::from_ref(telling)) {
                Ok(()) => {
                    refused.untold.remove(&id);
                }
                Err(e) => {
                    refused.not_told(id, telling);
                    eprintln!("{owner} was not told of request {id}: {e}");
                }
            }
        } else if telling.is_some() && sent.is_ok() {
            // (Taken with the owner told: a telling kept from an earlier
            // look, where the publication was refused, is not sent again.)
            refused.untold.remove(&id);
        }
        // A refusal is this request's alone: the others are still signed.
        if let Err(e) = sent {
            eprintln!("Signature for request {id} was not taken: {e}");
            refused.refused(id);
            first_refusal.get_or_insert(format!("request {id}: {e}"));
            continue;
        }
        refused.requests.remove(&id);
        println!("Published signature for request {id}, key {key}");
    }
    match first_refusal {
        Some(e) => Err(e.into()),
        None => Ok(()),
    }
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
    let mut refused = Refused::default();
    loop {
        if args[1] == "once" {
            once(&c, &secret, &mut journal, &mut refused)?;
            return Ok(());
        }
        if let Err(e) = once(&c, &secret, &mut journal, &mut refused) {
            eprintln!("Signing cycle withheld: {e}");
        }
        std::thread::sleep(c.pause());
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
    /// directory of this test's own.
    fn provider() -> (Config, Secret, Journal, Refused) {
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
            poll_seconds: None,
            tell: vec![],
        };
        let secret = Secret {
            deployment: "d".into(),
            seed: MINE.into(),
        };
        (c, secret, Journal::default(), Refused::default())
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
    /// One pass over `body`: how it ended, and what it published: each a
    /// transaction of one action, at the signing app.
    fn passed(body: &str) -> (Result<()>, Vec<(String, Value)>, Journal, Config) {
        let (c, secret, mut journal, mut refused) = provider();
        let mut published = vec![];
        let ended = pass(
            &c,
            body,
            &secret,
            &mut journal,
            &mut refused,
            &mut |actions| {
                let [(service, method, data)] = actions else {
                    panic!("a transaction of {} actions", actions.len());
                };
                assert_eq!(service, "signhash");
                published.push((method.to_string(), data.clone()));
                Ok(())
            },
        );
        (ended, published, journal, c)
    }
    /// One pass over `body` by a provider that tells the owners `tell`, at
    /// a chain that takes a transaction or not as `takes` says: how it
    /// ended, the transactions it sent (each action's service and method),
    /// and what it keeps of refusals.
    fn told(
        tell: &[&str],
        body: &str,
        takes: &dyn Fn(&[Action]) -> bool,
    ) -> (Result<()>, Vec<Vec<Action>>, Refused) {
        let (mut c, secret, mut journal, mut refused) = provider();
        c.tell = tell.iter().map(|owner| owner.to_string()).collect();
        let mut sent = vec![];
        let ended = pass(
            &c,
            body,
            &secret,
            &mut journal,
            &mut refused,
            &mut |actions| {
                sent.push(actions.to_vec());
                match takes(actions) {
                    true => Ok(()),
                    false => Err("refused".into()),
                }
            },
        );
        (ended, sent, refused)
    }
    /// Each transaction's actions, as service and method.
    fn names(sent: &[Vec<Action>]) -> Vec<Vec<(&str, &str)>> {
        sent.iter()
            .map(|actions| {
                actions
                    .iter()
                    .map(|(service, method, _)| (service.as_str(), *method))
                    .collect()
            })
            .collect()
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

    /// The service's snapshot for `sigone` with two final requests under
    /// its own key: 9 and 10.
    fn two_requests() -> String {
        let mut s: Value = serde_json::from_str(&snapshot_of(MINE, MINE)).unwrap();
        let mut second = s["requests"][0].clone();
        second["id"] = json!(10);
        s["requests"].as_array_mut().unwrap().push(second);
        s.to_string()
    }
    /// A SIGNATURE THE CHAIN REFUSES IS ONE REQUEST'S ALONE, AND IS OFFERED
    /// AGAIN LESS AND LESS OFTEN. The look goes on to the other requests,
    /// and ends with the first refusal as its error (what `once` answers).
    /// The refused request is left alone for 1 look, then for 2, 4, and so
    /// on to 64, and for 64 from then on. Once it is taken it is
    /// forgotten: a later refusal waits 1 look again. So is one that waits
    /// no longer (somebody else published it).
    ///
    /// The faults this catches: one refusal stopping every signature
    /// after it in the same look, for ever; a refused signature sent again
    /// at every look (a transaction every three seconds, each refused); a
    /// wait that does not grow, or grows past 64 looks; a look that ends
    /// as if nothing had been refused; a refusal kept of a request that
    /// is gone.
    #[test]
    fn a_refused_signature_stops_no_other_and_is_offered_again_less_and_less_often() {
        let (c, secret, mut journal, mut refused) = provider();
        let body = two_requests();
        // One look: which requests' signatures it offered the chain, and
        // how it ended. The chain refuses request 9's while `refusing`.
        let look = |refusing: bool, journal: &mut Journal, refused: &mut Refused| {
            let mut offered = vec![];
            let ended = pass(&c, &body, &secret, journal, refused, &mut |actions| {
                let [(_, "publishSig", data)] = actions else {
                    panic!("not one publication: {actions:?}");
                };
                let id = data["request"].as_u64().unwrap();
                offered.push(id);
                match refusing && id == 9 {
                    true => Err("the chain said no".into()),
                    false => Ok(()),
                }
            });
            (offered, ended.map_err(|e| e.to_string()))
        };
        // THE FIRST LOOK: 9 is refused, 10 is offered all the same, and the
        // look ends with the refusal.
        let (offered, ended) = look(true, &mut journal, &mut refused);
        assert_eq!(offered, [9, 10]);
        assert_eq!(ended.unwrap_err(), "request 9: the chain said no");
        // LEFT ALONE FOR 1, 2, 4 ... 64 LOOKS, and 64 from then on. (The
        // other request, which this test's chain never takes off the
        // snapshot, is offered at every look.)
        let mut left_alone = vec![];
        for _ in 0..8 {
            let mut looks = 0;
            loop {
                let (offered, ended) = look(true, &mut journal, &mut refused);
                if offered == [9, 10] {
                    assert_eq!(ended.unwrap_err(), "request 9: the chain said no");
                    break;
                }
                assert_eq!(offered, [10]);
                ended.unwrap();
                looks += 1;
            }
            left_alone.push(looks);
        }
        assert_eq!(left_alone, [1, 2, 4, 8, 16, 32, 64, 64]);
        // TAKEN AT LAST, it is forgotten.
        for _ in 0..64 {
            assert_eq!(look(false, &mut journal, &mut refused).0, [10]);
        }
        let (offered, ended) = look(false, &mut journal, &mut refused);
        assert_eq!(offered, [9, 10]);
        ended.unwrap();
        assert!(refused.requests.is_empty());
        // A later refusal waits one look again.
        assert_eq!(look(true, &mut journal, &mut refused).0, [9, 10]);
        assert_eq!(look(true, &mut journal, &mut refused).0, [10]);
        assert_eq!(look(true, &mut journal, &mut refused).0, [9, 10]);
        // A REFUSED REQUEST THAT WAITS NO LONGER IS FORGOTTEN: the chain
        // asks for 10 alone now.
        assert!(refused.requests.contains_key(&9));
        let mut alone: Value = serde_json::from_str(&body).unwrap();
        alone["requests"].as_array_mut().unwrap().remove(0);
        let ended = pass(
            &c,
            &alone.to_string(),
            &secret,
            &mut journal,
            &mut refused,
            &mut |_| Ok(()),
        );
        ended.unwrap();
        assert!(refused.requests.is_empty());
    }
    /// THE KEY'S OWNER IS TOLD ONLY WHERE THIS PROVIDER NAMES IT, and then
    /// in the transaction that publishes the signature, after the
    /// publication: its `sigPublished` with the request's number. (The
    /// snapshot's key is `btc`'s.)
    ///
    /// The faults this catches: an owner told that the provider did not
    /// name (anybody can be a key's owner, and its action runs at the
    /// provider's cost); a named owner not told (its payments would wait
    /// for somebody to collect the signatures by hand); the owner told in
    /// a transaction of its own, or before the publication (it would not
    /// find the signature published); another request's number.
    #[test]
    fn an_owner_this_provider_names_is_told_in_the_transaction_that_publishes() {
        let body = snapshot_of(MINE, MINE);
        for tell in [&[][..], &["other"], &["bt"], &["btcx"]] {
            let (ended, sent, _) = told(tell, &body, &|_| true);
            ended.unwrap();
            assert_eq!(names(&sent), [[("signhash", "publishSig")]], "{tell:?}");
        }
        let (ended, sent, _) = told(&["other", "btc"], &body, &|_| true);
        ended.unwrap();
        assert_eq!(
            names(&sent),
            [[("signhash", "publishSig"), ("btc", "sigPublished")]]
        );
        assert_eq!(sent[0][0].2["request"], 9);
        assert_eq!(sent[0][1].2, json!({"request": 9}));
        // (A key is published to the signing app and nobody is told.)
        let mut unpublished: Value = serde_json::from_str(&body).unwrap();
        unpublished["keys"][0]["public_root"] = json!("");
        unpublished["requests"] = json!([]);
        let (ended, sent, _) = told(&["btc"], &unpublished.to_string(), &|_| true);
        ended.unwrap();
        assert_eq!(names(&sent), [[("signhash", "publishKey")]]);
    }
    /// A TELLING NEVER HOLDS A SIGNATURE BACK, AND IS NOT LOST WITH IT. A
    /// transaction the chain refuses with the owner told is sent again at
    /// once as the publication alone, the same signature, and then the
    /// owner is told in a transaction of its own: a published request is
    /// not shown to the provider again, so nothing later would tell.
    /// Taken so, nothing is kept against the request, whatever the owner
    /// did with its telling (a telling it refused is kept, to be sent
    /// again: the test after this one). Where the chain refuses the
    /// publication alone too it is ONE refusal of the request's: it is
    /// left alone for one look, as any refused signature; the owner is
    /// told all the same (somebody else may have published that signature
    /// first).
    ///
    /// The faults this catches: an owner whose action aborts (or costs
    /// more than a transaction may) keeping its signatures from being
    /// published at all; the publication sent a second time where the
    /// first was taken; a refusal counted twice; an owner never told of a
    /// signature that was published alone (with two signers up, its
    /// payment would wait for somebody to collect the signatures by
    /// hand); a telling's refusal counted against the request.
    #[test]
    fn a_transaction_refused_with_the_owner_told_is_sent_again_apart_the_publication_first() {
        let body = snapshot_of(MINE, MINE);
        let both = [("signhash", "publishSig"), ("btc", "sigPublished")];
        let alone = [("signhash", "publishSig")];
        let telling = [("btc", "sigPublished")];
        let apart = [both.to_vec(), alone.to_vec(), telling.to_vec()];
        // (What is kept of a telling: how often it was refused, and for
        // how many looks it is left alone.)
        let kept = |refused: &Refused| -> Vec<(u64, u32, u32)> {
            refused
                .untold
                .iter()
                .map(|(id, (_, times, left))| (*id, *times, *left))
                .collect()
        };
        // The chain takes no transaction of two actions.
        let (ended, sent, refused) = told(&["btc"], &body, &|actions| actions.len() == 1);
        ended.unwrap();
        assert_eq!(names(&sent), apart);
        assert_eq!(sent[0][0], sent[1][0]);
        assert_eq!(sent[0][1], sent[2][0]);
        assert!(refused.requests.is_empty());
        assert!(refused.untold.is_empty());
        // The chain takes nothing that tells: the signature is published,
        // and nothing is kept against the request. The telling is kept,
        // to be sent again after one look.
        let (ended, sent, refused) = told(&["btc"], &body, &|actions| {
            actions.iter().all(|(_, method, _)| *method == "publishSig")
        });
        ended.unwrap();
        assert_eq!(names(&sent), apart);
        assert!(refused.requests.is_empty());
        assert_eq!(kept(&refused), [(9, 1, 1)]);
        assert_eq!(refused.untold[&9].0, sent[2][0]);
        // The chain takes no publication (somebody published the signature
        // first) and takes the telling: one refusal of the request's.
        let (ended, sent, refused) = told(&["btc"], &body, &|actions| {
            actions
                .iter()
                .all(|(_, method, _)| *method == "sigPublished")
        });
        assert_eq!(ended.unwrap_err().to_string(), "request 9: refused");
        assert_eq!(names(&sent), apart);
        assert_eq!(refused.requests.get(&9), Some(&(1, 1)));
        assert!(refused.untold.is_empty());
        // The chain takes none of the three.
        let (ended, sent, refused) = told(&["btc"], &body, &|_| false);
        assert_eq!(ended.unwrap_err().to_string(), "request 9: refused");
        assert_eq!(names(&sent), apart);
        assert_eq!(refused.requests.get(&9), Some(&(1, 1)));
        assert_eq!(kept(&refused), [(9, 1, 1)]);
        // (Taken with the owner told: sent once.)
        let (ended, sent, _) = told(&["btc"], &body, &|_| true);
        ended.unwrap();
        assert_eq!(names(&sent), [both.to_vec()]);
        // (A provider that names no owner tells nobody, refused or not.)
        let (ended, sent, _) = told(&[], &body, &|_| false);
        assert_eq!(ended.unwrap_err().to_string(), "request 9: refused");
        assert_eq!(names(&sent), [alone.to_vec()]);
    }
    /// AN OWNER THAT DID NOT TAKE ITS TELLING IS TOLD AGAIN. The signature
    /// is published and the request is shown to the provider no more, so
    /// the telling the chain refused alone is kept and sent again, in a
    /// transaction of its own: after 1 look, then 2, 4 and so on to 64,
    /// and no more after its eighth refusal. Taken, it is sent no more.
    /// And where the PUBLICATION was refused too, the request is offered
    /// again: taken then with the owner told, the kept telling is dropped.
    ///
    /// The faults this catches: a telling refused once and never sent
    /// again (with two signers up, the payment waits for somebody to
    /// collect the signatures by hand); a telling sent at every look, or
    /// for ever, to an owner that refuses it (a refused transaction every
    /// three seconds, at the provider's cost); a telling sent again after
    /// the owner took it, alone or with the publication.
    #[test]
    fn an_owner_not_told_is_told_again_less_and_less_often_and_no_more_after_eight_refusals() {
        let (mut c, secret, mut journal, _) = provider();
        c.tell = vec!["btc".into()];
        let body = snapshot_of(MINE, MINE);
        // (Its signature published, the request is shown no more.)
        let mut shown_no_more: Value = serde_json::from_str(&body).unwrap();
        shown_no_more["requests"] = json!([]);
        let shown_no_more = shown_no_more.to_string();
        // One look: the transactions it sent, at a chain that takes a
        // transaction or not as `takes` says.
        let look = |body: &str,
                    takes: &dyn Fn(&[Action]) -> bool,
                    journal: &mut Journal,
                    refused: &mut Refused| {
            let mut sent = vec![];
            let _ = pass(&c, body, &secret, journal, refused, &mut |actions| {
                sent.push(actions.to_vec());
                match takes(actions) {
                    true => Ok(()),
                    false => Err("refused".into()),
                }
            });
            sent
        };
        let publications =
            |actions: &[Action]| actions.iter().all(|(_, method, _)| *method == "publishSig");
        let telling: Action = ("btc".into(), "sigPublished", json!({"request": 9}));
        let told_alone = [vec![telling.clone()]];

        // PUBLISHED ALONE, AND THE OWNER TAKES NO TELLING: its first
        // refusal. Seven more follow, after 1, 2, 4 ... 64 looks.
        let mut refused = Refused::default();
        let sent = look(&body, &publications, &mut journal, &mut refused);
        assert_eq!(sent.len(), 3);
        assert_eq!(sent[2], told_alone[0]);
        let mut left_alone = vec![];
        for _ in 0..7 {
            let mut looks = 0;
            loop {
                let sent = look(&shown_no_more, &publications, &mut journal, &mut refused);
                if !sent.is_empty() {
                    assert_eq!(sent, told_alone);
                    break;
                }
                looks += 1;
                assert!(looks <= 64, "the telling is not sent again");
            }
            left_alone.push(looks);
        }
        assert_eq!(left_alone, [1, 2, 4, 8, 16, 32, 64]);
        // THE EIGHTH REFUSAL WAS ITS LAST: the owner is told no more, even
        // where it would take the telling now.
        assert!(refused.untold.is_empty());
        for _ in 0..130 {
            assert!(look(&shown_no_more, &|_| true, &mut journal, &mut refused).is_empty());
        }

        // TAKEN AT THE NEXT TELLING, it is sent no more.
        let mut refused = Refused::default();
        assert_eq!(
            look(&body, &publications, &mut journal, &mut refused).len(),
            3
        );
        assert!(look(&shown_no_more, &|_| true, &mut journal, &mut refused).is_empty());
        assert_eq!(
            look(&shown_no_more, &|_| true, &mut journal, &mut refused),
            told_alone
        );
        assert!(refused.untold.is_empty());
        for _ in 0..4 {
            assert!(look(&shown_no_more, &|_| true, &mut journal, &mut refused).is_empty());
        }

        // THE PUBLICATION WAS REFUSED TOO: the request is offered again.
        // Taken with the owner told, the telling kept from before is
        // dropped. (Two looks on, both are due: the chain refuses the
        // telling alone once more, and takes the two together.)
        let mut refused = Refused::default();
        assert_eq!(look(&body, &|_| false, &mut journal, &mut refused).len(), 3);
        assert!(look(&body, &|_| false, &mut journal, &mut refused).is_empty());
        let sent = look(
            &body,
            &|actions| actions.len() == 2,
            &mut journal,
            &mut refused,
        );
        assert_eq!(
            names(&sent),
            [
                vec![("btc", "sigPublished")],
                vec![("signhash", "publishSig"), ("btc", "sigPublished")]
            ]
        );
        assert!(refused.untold.is_empty());
        assert!(refused.requests.is_empty());

        // AND TAKEN ALONE AFTER THE PUBLICATION, at a look where the kept
        // telling is not due, it is dropped the same. (Refused three times
        // by then, it waits four looks; the request, refused twice, is
        // offered again after two.)
        let mut refused = Refused::default();
        assert_eq!(look(&body, &|_| false, &mut journal, &mut refused).len(), 3);
        assert!(look(&body, &|_| false, &mut journal, &mut refused).is_empty());
        assert_eq!(look(&body, &|_| false, &mut journal, &mut refused).len(), 4);
        for _ in 0..2 {
            assert!(look(&body, &|_| false, &mut journal, &mut refused).is_empty());
        }
        let sent = look(
            &body,
            &|actions| actions.len() == 1,
            &mut journal,
            &mut refused,
        );
        assert_eq!(
            names(&sent),
            [
                vec![("signhash", "publishSig"), ("btc", "sigPublished")],
                vec![("signhash", "publishSig")],
                vec![("btc", "sigPublished")]
            ]
        );
        assert!(refused.untold.is_empty());
        assert!(refused.requests.is_empty());
        for _ in 0..8 {
            assert!(look(&shown_no_more, &|_| true, &mut journal, &mut refused).is_empty());
        }
    }
    /// `watch` looks every three seconds unless the provider says
    /// otherwise, and never without a pause.
    #[test]
    fn watch_pauses_three_seconds_unless_told_and_never_less_than_one() {
        let (mut c, ..) = provider();
        assert_eq!(c.pause(), Duration::from_secs(3));
        c.poll_seconds = Some(10);
        assert_eq!(c.pause(), Duration::from_secs(10));
        c.poll_seconds = Some(0);
        assert_eq!(c.pause(), Duration::from_secs(1));
    }
}

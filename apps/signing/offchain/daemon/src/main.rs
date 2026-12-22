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
}
/// Requests whose signature the chain refused, and for how many cycles
/// each is left alone before it is offered again (doubling, to 64). A
/// refusal is one request's: where its key's owner is told of a signature
/// and aborts, that owner's signatures wait, and nobody else's.
#[derive(Default)]
struct Refused {
    requests: BTreeMap<u64, (u32, u32)>,
}
impl Refused {
    /// Whether `id` is left alone this cycle.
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
        self.requests.insert(id, (times, 1u32 << times.min(6)));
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
    pass(c, &body, secret, journal, refused, &mut |method, data| {
        submit(c, method, data)
    })
}
/// One look at what the chain asks of this provider (`body`: the signing
/// service's snapshot), and what is published for it through `publish`.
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
    publish: &mut dyn FnMut(&str, Value) -> Result<()>,
) -> Result<()> {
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
            publish("publishKey", json!({"key":id,"public_root":public}))?;
            println!("Published public key {id}");
        } else if k["public_root"] != public {
            // THE GUARD for a key: it is this provider's only if it is the
            // one derived from this provider's secret.
            return Err("Published public key differs from local custody key".into());
        }
    }
    let mut first_refusal = None;
    for request in s["requests"].as_array().ok_or("Missing signing requests")? {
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
        // A refusal is this request's alone: the others are still signed.
        if let Err(e) = publish("publishSig", json!({"request":id,"signature":signature})) {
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
        std::thread::sleep(Duration::from_secs(c.poll_seconds.unwrap_or(3).max(1)));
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
    /// One pass over `body`: how it ended, and what it published.
    fn passed(body: &str) -> (Result<()>, Vec<(String, Value)>, Journal, Config) {
        let (c, secret, mut journal, mut refused) = provider();
        let mut published = vec![];
        let ended = pass(
            &c,
            body,
            &secret,
            &mut journal,
            &mut refused,
            &mut |method, data| {
                published.push((method.to_string(), data));
                Ok(())
            },
        );
        (ended, published, journal, c)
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
}

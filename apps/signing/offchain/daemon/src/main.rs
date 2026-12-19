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
    let s: Value = serde_json::from_str(&body)?;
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
        if k["provider"] != c.provider {
            return Err("Signing provider mismatch".into());
        }
        if number(k, "requested_block")? > number(&s, "commit_num")? {
            continue;
        }
        let id = u32::try_from(number(k, "id")?)?;
        let public = signing_core::public_key(&secret.seed, id)?;
        if k["public_root"] == "" {
            submit(c, "publishKey", json!({"key":id,"public_root":public}))?;
            println!("Published public key {id}");
        } else if k["public_root"] != public {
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
        if request["provider"] != c.provider || k["public_root"] == "" {
            return Err("Signing request provider/key mismatch".into());
        }
        let path: Vec<u32> = serde_json::from_value(request["path"].clone())?;
        let hash = request["hash"].as_str().ok_or("Missing digest")?;
        let root = signing_core::public_key(&secret.seed, key)?;
        if signing_core::child_public(&root, &path)? != request["public_key"] {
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
        if let Err(e) = submit(c, "publishSig", json!({"request":id,"signature":signature})) {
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

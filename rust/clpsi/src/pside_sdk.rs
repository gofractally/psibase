//! Network discovery selects a complete, reviewed toolchain. A network can
//! identify its compiler profiles. It cannot authorize code on this machine.
mod install;
use crate::{
    config::{Home, Session},
    node::Node,
    pside_store,
    pside_verify::validate_origin,
    NodeOptions,
};
use anyhow::{bail, ensure, Context, Result};
use clap::Parser;
use futures_util::future::try_join_all;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

const PROFILES: [&str; 5] = ["web", "cpp", "rust", "cargo", "self"];
type Profiles = BTreeMap<String, String>;

#[derive(Deserialize)]
struct Release {
    version: String,
    packs: String,
    profiles: Profiles,
    targets: BTreeMap<String, install::Target>,
}
fn releases() -> Vec<Release> {
    serde_json::from_str(include_str!("pside_sdk/releases.json"))
        .expect("invalid bundled PsiSDK catalog")
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Binding {
    origin: String,
    chain: String,
    profiles: Profiles,
}
#[derive(Deserialize)]
struct Lock {
    format: u32,
    profile: String,
    algorithm: String,
    sdk: String,
}
fn hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|x| x.is_ascii_hexdigit())
}
fn lock(bytes: &[u8]) -> Result<(String, String)> {
    let l: Lock = serde_json::from_slice(bytes).context("expected a PsiDE SDK lock")?;
    let name = l
        .profile
        .strip_prefix("pside-")
        .context("invalid profile name")?;
    ensure!(
        l.format == 1
            && l.algorithm == "sha256-file-list-v1"
            && PROFILES.contains(&name)
            && hex(&l.sdk)
            && l.sdk == l.sdk.to_ascii_lowercase(),
        "invalid PsiDE SDK profile"
    );
    Ok((name.to_owned(), l.sdk))
}
fn resolve(
    binding: Option<&Binding>,
    project: Option<&(String, String)>,
    version: Option<&str>,
) -> Result<Release> {
    let catalog = releases();
    if let Some(version) = version {
        ensure!(
            catalog.iter().any(|r| r.version == version),
            "unknown native SDK version. See 'clpsi pside sdk list'"
        );
    }
    let mut supported = catalog
        .into_iter()
        .filter(|r| version.is_none_or(|v| v == r.version))
        .filter(|r| binding.is_none_or(|b| b.profiles == r.profiles))
        .peekable();
    if supported.peek().is_none() {
        let b = binding.context("no compatible SDK in the release catalog")?;
        bail!("{} advertises an unsupported SDK (cargo {}). Update clpsi to a version that reviews these locks or use a compatible network. No tool was selected.",b.origin,b.profiles.get("cargo").map_or("missing",String::as_str));
    }
    if let Some((name, id)) = project {
        return supported.find(|r|r.profiles.get(name)==Some(id)).with_context(||format!("pside.lock requests {name} {id}, which does not match the selected SDK. The project lock was left unchanged"));
    }
    Ok(supported.next().unwrap())
}

fn private(dir: &Path) -> Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let meta = dir.symlink_metadata()?;
    // SAFETY: geteuid reads the current process's effective user ID.
    ensure!(
        meta.is_dir() && meta.uid() == unsafe { libc::geteuid() } && meta.mode() & 0o077 == 0,
        "choose a private directory owned by you: {}",
        dir.display()
    );
    Ok(())
}

fn small(path: &Path) -> Result<Option<Vec<u8>>> {
    let f = match fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    ensure!(
        f.metadata()?.is_file(),
        "expected a regular file at {}",
        path.display()
    );
    let mut v = Vec::new();
    f.take(16385).read_to_end(&mut v)?;
    ensure!(v.len() <= 16384, "oversized SDK metadata");
    Ok(Some(v))
}
fn save(path: &Path, value: &impl Serialize) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    tmp.write_all(&serde_json::to_vec(value)?)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}
async fn read(node: &Node, service: &str, path: &str) -> Result<Vec<u8>> {
    let r = node
        .sdk_client()
        .get(node.url(service, path)?)
        .header("Cache-Control", "no-cache")
        .header("Accept-Encoding", "br, gzip")
        .send()
        .await?;
    pside_store::body(r, 4096).await
}
async fn discover(node: &Node) -> Result<Binding> {
    let profiles = try_join_all(PROFILES.into_iter().map(|name| async move {
        let key = format!("/sdk/{name}.lock");
        let file = read(node, "pside", &key)
            .await
            .with_context(|| format!("reading @pside{key}"))?;
        let pair = lock(&file).with_context(|| format!("checking @pside{key}"))?;
        ensure!(pair.0 == name, "wrong SDK profile at {key}");
        Ok::<_, anyhow::Error>(pair)
    }));
    let (profiles, body) = tokio::try_join!(profiles, read(node, "transact", "/common/chainid"))?;
    let chain: String = serde_json::from_slice(&body)?;
    ensure!(hex(&chain), "invalid network chain ID");
    Ok(Binding {
        origin: node.api.to_string(),
        chain: chain.to_ascii_lowercase(),
        profiles: profiles.into_iter().collect(),
    })
}

#[derive(clap::Args, Default)]
pub(super) struct Selection {
    /// Network origin. Equivalent to putting -a URL before pside.
    #[arg(long)]
    network: Option<String>,
    /// No network access. Use a previously checked chain selection and installed tools.
    #[arg(long)]
    offline: bool,
    /// Select a specific reviewed runner for this command. Chain and project locks must still match.
    #[arg(long)]
    sdk_version: Option<String>,
    /// Absolute path of an installed native PsiSDK to use instead of the managed copy.
    #[arg(long, env = "CLPSI_PSIDE_SDK")]
    sdk: Option<PathBuf>,
}
pub(super) struct Selected {
    pub kit: install::Kit,
    pub node: Option<Node>,
    binding: Option<Binding>,
    version: String,
}

impl Selection {
    pub fn require_network(&self) -> Result<()> {
        ensure!(
            !self.offline,
            "use a downloaded ZIP or directory when offline"
        );
        Ok(())
    }
    pub async fn select(
        &self,
        opt: &NodeOptions,
        source: Option<&Path>,
        action: &str,
    ) -> Result<Selected> {
        let home = Home::locate()?;
        let root = home.path("sdk");
        ensure!(
            root.is_absolute(),
            "CLPSI_HOME must be an absolute directory"
        );
        ensure!(
            opt.api.is_none() || self.network.is_none(),
            "choose either -a or --network"
        );
        ensure!(
            self.sdk.as_ref().is_none_or(|p| p.is_absolute()),
            "choose an absolute path for --sdk"
        );
        private(&root)?;
        let session = Session::load(&home);
        let default = root.join("default.json");
        let remembered: Option<String> = small(&default)?
            .map(|b| serde_json::from_slice(&b))
            .transpose()?;
        // An explicit installation supports travel and isolated CI. It should
        // never contact an unrelated network from a wallet session.
        let inherit = self.sdk.is_none() || matches!(action, "use" | "remote");
        let network = opt
            .api
            .as_ref()
            .or(self.network.as_ref())
            .or(remembered.as_ref().filter(|_| inherit))
            .or(session.api.as_ref().filter(|_| inherit));
        let mut node = None;
        let mut binding = None;
        let mut cache = None;
        if let Some(raw) = network {
            validate_origin(raw)?;
            let origin = url::Url::parse(raw)?.to_string();
            let same = session
                .api
                .as_ref()
                .is_some_and(|s| url::Url::parse(s).is_ok_and(|u| u.as_str() == origin));
            let path = root.join(format!(
                "network-{:x}.json",
                Sha256::digest(origin.as_bytes())
            ));
            let old: Option<Binding> = small(&path)?
                .map(|b| serde_json::from_slice(&b))
                .transpose()?;
            let info = if self.offline {
                old.context("no cached SDK selection for this network. Connect once first")?
            } else {
                let issuer = std::env::var("CLPSI_PSIDE_CA").ok();
                let ca = opt
                    .ca
                    .as_ref()
                    .or(issuer.as_ref())
                    .or_else(|| session.ca.as_ref().filter(|_| same));
                let proxy = opt
                    .proxy
                    .as_ref()
                    .or_else(|| session.proxy.as_ref().filter(|_| same));
                let client = Node::for_sdk(
                    &origin,
                    proxy.map(String::as_str),
                    ca.map(String::as_str),
                    opt.local,
                )?;
                let info=discover(&client).await.with_context(||format!("checking the PsiDE SDK on {origin}. For a previously checked chain, use --offline"))?;
                if let Some(previous) = old {
                    ensure!(previous.chain==info.chain || action=="use","chain ID changed for {origin}. Check the network before explicitly selecting it with 'pside sdk use'");
                }
                node = Some(client);
                info
            };
            ensure!(
                info.origin == origin && hex(&info.chain),
                "invalid cached SDK selection"
            );
            if let Some(id) = session.chain.as_ref().filter(|_| same) {
                ensure!(
                    id.eq_ignore_ascii_case(&info.chain),
                    "chain ID differs from the saved clpsi session"
                );
            }
            binding = Some(info);
            cache = Some(path);
        }
        ensure!(
            action != "use" || (binding.is_some() && !self.offline),
            "supply an online network for 'pside sdk use'"
        );
        ensure!(
            action != "remote" || node.is_some(),
            "supply -a https://network or --network to verify @account"
        );
        ensure!(
            action != "repair" || (!self.offline && self.sdk.is_none()),
            "repair requires an online managed SDK"
        );
        let project = source
            .map(|s| small(&s.join("pside.lock")))
            .transpose()?
            .flatten()
            .map(|bytes| lock(&bytes))
            .transpose()?;
        let release = resolve(
            binding.as_ref(),
            project.as_ref(),
            self.sdk_version.as_deref(),
        )?;
        let kit = release
            .kit(&root, self.sdk.as_deref(), self.offline, action == "repair")
            .await?;
        if matches!(action, "use" | "status" | "repair" | "install") {
            kit.doctor()?;
        }
        if let (Some(b), Some(path)) = (&binding, cache) {
            if !self.offline {
                save(&path, b)?;
            }
            if action == "use" {
                save(&default, &b.origin)?;
            }
        }
        Ok(Selected {
            kit,
            node,
            binding,
            version: release.version,
        })
    }
}

#[derive(Parser)]
#[command(
    name = "clpsi pside sdk",
    about = "Install, check or select a reviewed native SDK. No account login required."
)]
struct Management {
    /// Use remembers this development origin separately from the wallet. Repair reinstalls the matching release.
    #[arg(default_value="install",value_parser=["install","status","use","repair","list","reset"])]
    action: String,
    #[command(flatten)]
    selection: Selection,
    #[arg(long,default_value="text",value_parser=["text","json"])]
    report: String,
}
pub(super) async fn manage(opt: &NodeOptions, words: &[String]) -> Result<()> {
    let args = Management::parse_from(
        std::iter::once("clpsi pside sdk").chain(words.iter().map(String::as_str)),
    );
    let home = Home::locate()?;
    if args.action == "reset" {
        match fs::remove_file(home.path("sdk/default.json")) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => return Ok(()),
        }
    }
    if args.action == "list" {
        let mut rows = Vec::new();
        for r in releases() {
            for (target, pin) in &r.targets {
                let p = home.path("sdk").join(r.key(target, pin));
                let installed = p.join("psidk").is_file();
                if args.report == "text" {
                    println!(
                        "{}  {target}  {}",
                        r.version,
                        if installed { "installed" } else { "available" }
                    );
                }
                rows.push(serde_json::json!({"version":r.version,"packs":r.packs,"target":target,"installed":installed,"path":p}));
            }
        }
        if args.report == "json" {
            println!("{}", serde_json::to_string_pretty(&rows)?);
        }
        return Ok(());
    }
    let sel = args.selection.select(opt, None, &args.action).await?;
    if args.report == "json" {
        println!(
            "{}",
            serde_json::json!({"version":sel.version,"path":sel.kit.dir,"network":sel.binding,"offline":args.selection.offline})
        );
    } else {
        if let Some(b) = sel.binding {
            println!("{}  chain {}", b.origin, b.chain);
        }
        println!("Verified PsiSDK {}  {}", sel.version, sel.kit.dir.display());
    }
    Ok(())
}

#[derive(Parser)]
#[command(
    name = "clpsi pside new",
    about = "Create an SDK-pinned app from a template or example"
)]
struct New {
    dir: PathBuf,
    #[arg(long, conflicts_with="example",requires="account",value_parser=["react","rust","cpp","funding"])]
    template: Option<String>,
    #[arg(long, conflicts_with = "example")]
    account: Option<String>,
    #[arg(long,required_unless_present="account",value_parser=["tickets","gate","headcount","oneseat"])]
    example: Option<String>,
    #[arg(long,requires="example",value_parser=["rust","cpp"])]
    implementation: Option<String>,
    #[command(flatten)]
    selection: Selection,
}
#[derive(Parser)]
#[command(
    name = "clpsi pside lock",
    about = "Pin an existing project without replacing a different SDK lock"
)]
struct LockArgs {
    dir: PathBuf,
    #[command(flatten)]
    selection: Selection,
}
pub(super) async fn project(opt: &NodeOptions, op: &str, words: &[String]) -> Result<()> {
    let argv = std::iter::once(op).chain(words.iter().map(String::as_str));
    if op == "new" {
        let a = New::parse_from(argv);
        let kit = a.selection.select(opt, None, op).await?;
        let mut cmd = kit.kit.cmd(op);
        cmd.arg(std::path::absolute(&a.dir)?);
        for (k, v) in [
            ("--account", a.account),
            ("--template", a.template),
            ("--example", a.example),
            ("--implementation", a.implementation),
        ] {
            if let Some(v) = v {
                cmd.arg(k).arg(v);
            }
        }
        // Keep the installation leased while reading the template.
        ensure!(cmd.status()?.success(), "project creation failed");
    } else {
        let a = LockArgs::parse_from(argv);
        let kit = a.selection.select(opt, Some(&a.dir), op).await?;
        let mut cmd = kit.kit.cmd(op);
        cmd.arg(std::path::absolute(&a.dir)?);
        ensure!(cmd.status()?.success(), "project lock failed");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_known_complete_lock_sets_can_select_a_binary() {
        let catalog = releases();
        for r in &catalog {
            assert_eq!(r.profiles.len(), PROFILES.len());
            let mut info = Binding {
                origin: "https://net.example/".into(),
                chain: "1".repeat(64),
                profiles: r.profiles.clone(),
            };
            for name in PROFILES {
                let id = &r.profiles[name];
                let body = serde_json::json!({"format":1,"profile":format!("pside-{name}"),"algorithm":"sha256-file-list-v1","sdk":id});
                let l = lock(&serde_json::to_vec(&body).unwrap()).unwrap();
                assert_eq!(
                    resolve(Some(&info), Some(&l), Some(&r.version))
                        .unwrap()
                        .version,
                    r.version
                );
                assert!(resolve(Some(&info), Some(&(name.into(), "a".repeat(64))), None).is_err());
            }
            info.profiles.remove("self");
            assert!(resolve(Some(&info), None, None).is_err());
            info.profiles.insert("self".into(), "b".repeat(64));
            assert!(resolve(Some(&info), None, None).is_err());
        }
        assert!(resolve(None, None, Some("../../tmp")).is_err());
        assert!(lock(br#"{"format":1,"profile":"pside-cpp","algorithm":"sha256-file-list-v1","sdk":"https://evil.example/binary"}"#).is_err());
    }

    #[tokio::test]
    async fn discovery_reads_only_public_profile_data() {
        let (server,seen,requests)=crate::node::tests::node_playing(|line,_| {
            let path=line.split_whitespace().nth(1).unwrap();
            if path=="/common/chainid"{
                return ("200 OK",String::new(),format!("\"{}\"","AB".repeat(32)).into_bytes());
            }
            let name=path.strip_prefix("/sdk/").unwrap().strip_suffix(".lock").unwrap();
            let sdk=releases()[0].profiles[name].clone();
            let lock=serde_json::json!({"format":1,"profile":format!("pside-{name}"),"algorithm":"sha256-file-list-v1","sdk":sdk,"url":"https://unused.example"});
            ("200 OK","Content-Encoding: br\r\n".into(),psibase::files_format::compress::compress(&serde_json::to_vec(&lock).unwrap(),2))
        }).await;
        let mut node = Node::for_sdk(server.api.as_str(), None, None, false).unwrap();
        node.token = Some("secret".into());
        let b = discover(&node).await.unwrap();
        assert_eq!(b.chain, "ab".repeat(32));
        assert_eq!(b.profiles, releases()[0].profiles);
        assert_eq!(seen.lock().unwrap().len(), 6);
        for req in requests.lock().unwrap().iter() {
            assert!(!String::from_utf8_lossy(req).contains("secret"));
        }
    }
    #[tokio::test]
    async fn discovery_rejects_redirects_and_oversized_profiles() {
        for redirect in [true, false] {
            let (server, _, _) = crate::node::tests::node_playing(move |_, _| {
                if redirect {
                    ("302 Found", "Location: /unexpected\r\n".into(), vec![])
                } else {
                    ("200 OK", String::new(), vec![1; 4097])
                }
            })
            .await;
            let node = Node::for_sdk(server.api.as_str(), None, None, false).unwrap();
            assert!(read(&node, "pside", "/sdk/web.lock").await.is_err());
        }
    }
}

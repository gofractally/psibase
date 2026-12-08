//! On a simulated chain: a package that keeps its site in Files
//! (`site-store = "files"`, gofractally/psibase#2443) is installed and
//! upgraded with the actions `psibase install` sends
//! (`psibase::package_actions`, with an uploader), one transaction to a
//! block, and AFTER EVERY TRANSACTION a reader looks at the app: the code
//! its account runs (the chain's code row) and the page its address
//! answers with. The pair is always the old code with the old pages or the
//! new code with the new pages. Then the same upgrade is sent with the
//! switch split from the code, to show that this test sees the mix it
//! says does not happen.

use super::*;
use psibase::services::{packages, producers, setcode};
use psibase::{Action, CodeRow, Meta, PackageList, PackageManifest, PackageOrigin, PackageRef, PackagedService, SchemaMap, SignedTransaction, StagedUpload, Transaction, TransactionBuilder};
use std::collections::HashSet;
use std::io::{Cursor, Read, Write};

const HOST: &str = "psibase.io";
const VERSION: &str = "Psibase-Site-Version";
const APP: &str = "site-app";

/// The test app's service (`test-site/app`), as its package carries it:
/// the wasm and its `service/site-app.json`.
fn app_service() -> (Vec<u8>, String) {
    let mut dirs: Vec<String> = std::env::var("CARGO_PSIBASE_PACKAGE_PATH").map(|paths| paths.split(':').map(str::to_string).collect()).unwrap_or_default();
    if let Ok(data) = std::env::var("PSIBASE_DATADIR") {
        dirs.push(format!("{data}/packages"));
    }
    for dir in dirs {
        // (The test runner names its packages by their index file.)
        let dir = match dir.rsplit_once('/') {
            Some((parent, name)) if name.ends_with(".json") => parent.to_string(),
            _ => dir,
        };
        let Ok(file) = std::fs::File::open(format!("{dir}/IpfsSiteTest.psi")) else { continue };
        let mut archive = zip::ZipArchive::new(std::io::BufReader::new(file)).unwrap();
        let mut wasm = Vec::new();
        archive.by_name("service/site-app.wasm").unwrap().read_to_end(&mut wasm).unwrap();
        let mut info = String::new();
        archive.by_name("service/site-app.json").unwrap().read_to_string(&mut info).unwrap();
        return (wasm, info);
    }
    panic!("IpfsSiteTest.psi is in no package directory");
}

/// The same module with one more custom section: other code (another
/// hash in the chain's code row) that does the same.
fn other_build(wasm: &[u8], mark: &[u8]) -> Vec<u8> {
    let mut out = wasm.to_vec();
    let name = b"build";
    out.push(0);
    out.push((1 + name.len() + mark.len()) as u8);
    out.push(name.len() as u8);
    out.extend_from_slice(name);
    out.extend_from_slice(mark);
    out
}

/// A package as `cargo psibase package` writes it for a service that says
/// `site-store = "files"`: the site's files are under `site/<account>/`.
fn package(version: &str, wasm: &[u8], info: &str, site: &[(&str, &[u8])]) -> PackagedService<Cursor<Vec<u8>>> {
    let meta = Meta {
        name: "AtomicSite".into(),
        version: version.into(),
        scope: "network".into(),
        description: "a test app whose site is kept in Files".into(),
        depends: ["Accounts", "HttpServer", "Ipfs", "Transact"].iter().map(|name| PackageRef { name: name.to_string(), version: "*".into() }).collect(),
        accounts: vec![account!("site-app")],
        services: vec![account!("site-app")],
        exports: Vec::new(),
    };
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    out.start_file("meta.json", options).unwrap();
    out.write_all(psio::to_ijson(&meta).as_bytes()).unwrap();
    out.start_file("service/site-app.wasm", options).unwrap();
    out.write_all(wasm).unwrap();
    out.start_file("service/site-app.json", options).unwrap();
    out.write_all(info.as_bytes()).unwrap();
    for (path, bytes) in site {
        out.start_file(format!("site/{APP}/{path}"), options).unwrap();
        out.write_all(bytes).unwrap();
    }
    PackagedService::new(Cursor::new(out.finish().unwrap().into_inner())).unwrap()
}

/// What a reader of the chain's head sees of the app.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Seen {
    /// The hash of the code its account runs; none: no code.
    code: Option<[u8; 32]>,
    /// Its front page; none: there is none (404).
    page: Option<String>,
    /// The site's version, as the reply says it.
    version: String,
    /// The version another file of the site is of, asked next.
    script_version: String,
}

fn look(chain: &Chain) -> Seen {
    let code = chain.kv_get::<CodeRow, _>(CodeRow::DB, &psibase::code_key(account!("site-app"))).unwrap().filter(|row| row.codeHash != [0u8; 32]).map(|row| row.codeHash);
    let ask = |target: &str| {
        chain
            .http(&HttpRequest { host: format!("{APP}.{HOST}"), method: "GET".into(), target: target.into(), contentType: "".into(), body: Vec::new().into(), headers: Vec::new() })
            .unwrap()
    };
    let reply = ask("/");
    let script = ask("/js/app.js");
    Seen { code, page: (reply.status == 200).then(|| body(&reply)), version: header(&reply, VERSION), script_version: header(&script, VERSION) }
}

/// Which content ids the chain's file store has, asked as `psibase
/// install` asks (`have`).
fn stored(chain: &Chain, handles: &[psibase::files_format::Cid]) -> HashSet<psibase::files_format::Cid> {
    #[derive(serde::Deserialize)]
    struct Have {
        have: Vec<bool>,
    }
    let list: Vec<String> = handles.iter().map(|cid| format!("\"{cid}\"")).collect();
    #[derive(serde::Deserialize)]
    struct Answer {
        data: Have,
    }
    let answer: Answer = chain.graphql(IPFS, &format!("query {{ have(handles: [{}]) }}", list.join(","))).unwrap();
    handles.iter().zip(answer.data.have).filter(|(_, has)| *has).map(|(cid, _)| *cid).collect()
}

fn installed(chain: &Chain) -> PackageList {
    let mut list = PackageList::new();
    for row in &chain.open::<packages::InstalledPackage, packages::InstalledPackageTable>().get_index_pk() {
        list.insert_installed(row);
    }
    list
}

/// One transaction of these actions, in a block of its own.
fn send(chain: &Chain, actions: Vec<Action>) {
    let mut trx = Transaction { tapos: Default::default(), actions, claims: vec![] };
    chain.fill_tapos(&mut trx, 2);
    let trace = chain.push(&SignedTransaction { transaction: psio::pssz::Nested::new(&trx).unwrap(), proofs: Default::default(), subjectiveData: None });
    if let Some(error) = trace.error_text() {
        panic!("a transaction of the install failed: {error}");
    }
    chain.finish_block();
}

/// The transactions of an install, as `psibase install` builds them.
struct Install {
    /// The uploads: chunks (and the staged code), in any order.
    uploads: Vec<Vec<Action>>,
    /// The file trees and folders, in order.
    structure: Vec<Vec<Action>>,
    /// The transactions that install the package.
    main: Vec<Vec<Action>>,
    manifest: PackageManifest,
    chunks_sent: usize,
}

fn plan(chain: &Chain, package: &mut PackagedService<Cursor<Vec<u8>>>, old: Option<&PackageManifest>, id: u64) -> Install {
    const LIMIT: usize = 1024 * 1024;
    let sender = producers::ROOT;
    let plans = package.site_plans().unwrap();
    let handles: Vec<psibase::files_format::Cid> = plans.iter().flat_map(|plan| plan.handles()).collect();
    let have = stored(chain, &handles);
    let chunks_sent = plans.iter().map(|plan| plan.upload_size(&have).chunks_sent).sum();
    package.set_stored(have);

    let mut list = installed(chain);
    list.remove_all_versions(package.name());
    list.insert(package.meta().clone(), PackageOrigin::Installed { owner: sender });
    let mut schemas = SchemaMap::new();
    package.get_all_schemas(&mut schemas);
    let mut uploader = StagedUpload::new(id, sender);
    let groups = psibase::package_actions(package, old.map(|manifest| (manifest, "AtomicSite")), Some(&mut uploader), sender, 4, &schemas, &list).unwrap();

    let transactions = |groups: Vec<Vec<Action>>| {
        let mut builder = TransactionBuilder::new(LIMIT, |actions: Vec<Action>| Ok(actions));
        builder.set_label(String::new());
        builder.push_all(groups).unwrap();
        builder.finish().unwrap().into_iter().flat_map(|(_, transactions, _)| transactions).collect::<Vec<_>>()
    };
    Install {
        uploads: transactions(std::mem::take(&mut uploader.actions).into_iter().map(|action| vec![action]).collect()),
        structure: transactions(std::mem::take(&mut uploader.structure).into_iter().map(|action| vec![action]).collect()),
        main: transactions(groups),
        manifest: package.manifest(),
        chunks_sent,
    }
}

fn has(actions: &[Action], service: AccountNumber, method: &str) -> bool {
    actions.iter().any(|action| action.service == service && action.method == MethodNumber::from(method))
}

fn big(seed: u8) -> Vec<u8> {
    let mut bytes = core::pattern(2 * CHUNK + 300);
    bytes[CHUNK + 7] ^= seed;
    bytes
}

#[psibase::test_case(packages("Ipfs", "Packages", "SetCode", "AuthDelegate"))]
fn the_pages_and_the_code_of_an_app_change_in_one_transaction_a_reader_never_sees_one_without_the_other(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let (wasm1, info) = app_service();
    let wasm2 = other_build(&wasm1, b"two");
    let wasm3 = other_build(&wasm1, b"three");
    let hash = |wasm: &[u8]| core::sha256(wasm);
    let (big1, big2) = (big(0), big(1));
    let site1: Vec<(&str, &[u8])> = vec![("index.html", b"<p>pages 1</p>"), ("js/app.js", b"one()"), ("media/big.bin", &big1), ("same.txt", b"never changes")];
    let site2: Vec<(&str, &[u8])> = vec![("index.html", b"<p>pages 2</p>"), ("js/app.js", b"two()"), ("media/big.bin", &big2), ("same.txt", b"never changes")];
    let site3: Vec<(&str, &[u8])> = vec![("index.html", b"<p>pages 3</p>"), ("js/app.js", b"three()"), ("media/big.bin", &big2), ("same.txt", b"never changes")];

    // Nothing is installed: no code, no page.
    let nothing = look(&chain);
    assert_eq!((nothing.code, nothing.page.clone()), (None, None));

    // ---- The first install. ----
    let mut v1 = package("1.0.0", &wasm1, &info, &site1);
    let id1 = v1.site_plans().unwrap()[0].id.to_string();
    let install = plan(&chain, &mut v1, None, 1);
    assert_eq!(install.chunks_sent, 6, "three small files and a file of three chunks");
    assert_eq!(install.main.len(), 1, "the package is installed by ONE transaction");
    let main = &install.main[0];
    assert!(has(main, setcode::SERVICE, "setCodeStaged") && has(main, IPFS, "setPath") && has(main, packages::SERVICE, "postinstall"), "that transaction sets the code, switches the site and records the install");
    assert!(!has(main, IPFS, "putChunks") && !has(main, IPFS, "putFolder") && !has(main, IPFS, "mkNode"), "and uploads nothing");
    for actions in install.uploads.into_iter().chain(install.structure) {
        send(&chain, actions);
        assert_eq!(look(&chain), nothing, "what is uploaded is inert: nothing names it");
    }
    send(&chain, install.main.into_iter().next().unwrap());
    let one = look(&chain);
    assert_eq!(one, Seen { code: Some(hash(&wasm1)), page: Some("<p>pages 1</p>".into()), version: id1.clone(), script_version: id1.clone() });
    let manifest1 = install.manifest;
    assert_eq!(manifest1.site_accounts(), vec![account!("site-app")]);
    assert!(manifest1.data.is_empty(), "nothing of it is in `sites`");

    // ---- The upgrade: other code, other pages. ----
    let mut v2 = package("2.0.0", &wasm2, &info, &site2);
    let id2 = v2.site_plans().unwrap()[0].id.to_string();
    assert_ne!(id2, id1);
    let upgrade = plan(&chain, &mut v2, Some(&manifest1), 2);
    // Only what changed is uploaded: the page, the script, and the one megabyte of the big file that differs.
    assert_eq!(upgrade.chunks_sent, 3, "index.html, js/app.js and one chunk of media/big.bin; not the other two chunks, nor same.txt");
    assert_eq!(upgrade.main.len(), 1, "the upgrade is ONE transaction");
    let two = Seen { code: Some(hash(&wasm2)), page: Some("<p>pages 2</p>".into()), version: id2.clone(), script_version: id2.clone() };
    let mut looks = 0;
    for actions in upgrade.uploads.into_iter().chain(upgrade.structure) {
        send(&chain, actions);
        // The new pages are all on the chain before the switch, and the reader still has the old pair, whole.
        assert_eq!(look(&chain), one, "before the switch: the old code with the old pages");
        looks += 1;
    }
    assert!(looks >= 3, "the upload took several transactions ({looks}), each looked at");
    send(&chain, upgrade.main.into_iter().next().unwrap());
    assert_eq!(look(&chain), two, "after the switch: the new code with the new pages");
    let reply = chain.get(account!("site-app"), "/media/big.bin")?;
    assert_eq!((reply.status, header(&reply, "ETag")), (200, format!("\"{}\"", core::handle_of(&big2))), "the file of three chunks is the new one");
    let manifest2 = v2.manifest();

    // ---- The same package again (`--reinstall`): nothing is uploaded. ----
    let mut again = package("2.0.0", &wasm2, &info, &site2);
    let reinstall = plan(&chain, &mut again, Some(&manifest2), 3);
    assert_eq!((reinstall.chunks_sent, reinstall.structure.len()), (0, 0), "the chain has every chunk, file tree and folder of it");
    assert!(reinstall.uploads.iter().flatten().all(|action| action.service != IPFS), "no chunk is sent (the code is staged, as for any package)");
    for actions in reinstall.uploads.into_iter().chain(reinstall.main) {
        send(&chain, actions);
        assert_eq!(look(&chain), two);
    }

    // ---- What this test would see if the switch were NOT in the code's transaction. ----
    // The same kind of upgrade, with the one transaction cut in two: the code first, the site after.
    let mut v3 = package("3.0.0", &wasm3, &info, &site3);
    let id3 = v3.site_plans().unwrap()[0].id.to_string();
    let split = plan(&chain, &mut v3, Some(&manifest2), 4);
    for actions in split.uploads.into_iter().chain(split.structure) {
        send(&chain, actions);
        assert_eq!(look(&chain), two);
    }
    let main = split.main.into_iter().next().unwrap();
    let (switch, rest): (Vec<Action>, Vec<Action>) = main.into_iter().partition(|action| action.service == IPFS);
    send(&chain, rest);
    let mixed = look(&chain);
    assert_eq!((mixed.code, mixed.page.as_deref(), mixed.version.as_str()), (Some(hash(&wasm3)), Some("<p>pages 2</p>"), id2.as_str()), "cut in two, a reader sees the new code with the old pages: the mix");
    send(&chain, switch);
    assert_eq!(look(&chain), Seen { code: Some(hash(&wasm3)), page: Some("<p>pages 3</p>".into()), version: id3.clone(), script_version: id3 });

    // The installer holds nothing afterwards: the app's files hold the site.
    assert_eq!(chain.open::<Hold, HoldTable>().get_index_pk().iter().filter(|hold| hold.account == producers::ROOT).count(), 0, "the uploader let go of what it uploaded");
    assert_eq!(site_folder(&chain).to_string(), look(&chain).version);
    everything_named_is_whole(&chain, "after three installs");
    every_count_is_exact(&chain, "after three installs");
    Ok(())
}

fn site_folder(chain: &Chain) -> Cid {
    entry_at(chain, account!("site-app"), "site").unwrap().cid
}

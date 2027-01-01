//! On a simulated chain: a package that keeps its site in Files
//! (`site-store = "files"`, gofractally/psibase#2443) is installed and
//! upgraded with the actions `psibase install` sends
//! (`psibase::package_actions`, with an uploader), one transaction to a
//! block, and AFTER EVERY TRANSACTION a reader looks at the app: the code
//! its account runs (the chain's code row) and the page its address
//! answers with. The pair is always the old code with the old pages or the
//! new code with the new pages. Then the same upgrade is sent with the
//! switch split from the code, to show that this test sees the mix it
//! says does not happen, and with THE SWITCH ITSELF cut in three (its
//! path, the app's code entry, the file store's follow:
//! gofractally/psibase#3374), to show that none of them publishes alone.

use super::*;
use psibase::services::{packages, producers, setcode};
use psibase::{
    Action, CodeRow, Meta, PackageList, PackageManifest, PackageOrigin, PackageRef,
    PackagedService, SchemaMap, SignedTransaction, StagedUpload, Transaction, TransactionBuilder,
};
use std::collections::HashSet;
use std::io::{Cursor, Read, Write};

const HOST: &str = "psibase.io";
const VERSION: &str = "Psibase-Site-Version";
const APP: &str = "site-app";

/// The test app's service (`test-site/app`), as its package carries it:
/// the wasm and its `service/site-app.json`.
fn app_service() -> (Vec<u8>, String) {
    let mut dirs: Vec<String> = std::env::var("CARGO_PSIBASE_PACKAGE_PATH")
        .map(|paths| paths.split(':').map(str::to_string).collect())
        .unwrap_or_default();
    if let Ok(data) = std::env::var("PSIBASE_DATADIR") {
        dirs.push(format!("{data}/packages"));
    }
    for dir in dirs {
        // (The test runner names its packages by their index file.)
        let dir = match dir.rsplit_once('/') {
            Some((parent, name)) if name.ends_with(".json") => parent.to_string(),
            _ => dir,
        };
        let Ok(file) = std::fs::File::open(format!("{dir}/IpfsSiteTest.psi")) else {
            continue;
        };
        let mut archive = zip::ZipArchive::new(std::io::BufReader::new(file)).unwrap();
        let mut wasm = Vec::new();
        archive
            .by_name("service/site-app.wasm")
            .unwrap()
            .read_to_end(&mut wasm)
            .unwrap();
        let mut info = String::new();
        archive
            .by_name("service/site-app.json")
            .unwrap()
            .read_to_string(&mut info)
            .unwrap();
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
fn package(
    version: &str,
    wasm: &[u8],
    info: &str,
    site: &[(&str, &[u8])],
) -> PackagedService<Cursor<Vec<u8>>> {
    package_as(version, wasm, info, site, false)
}

/// `compressed`: each file of the site is carried as `cargo psibase
/// package` carries it: compressed (Brotli, best quality) and named
/// `<name>.br` where that saves 5%, as it is otherwise.
fn package_as(
    version: &str,
    wasm: &[u8],
    info: &str,
    site: &[(&str, &[u8])],
    compressed: bool,
) -> PackagedService<Cursor<Vec<u8>>> {
    use crate::core::compress;
    let meta = Meta {
        name: "AtomicSite".into(),
        version: version.into(),
        scope: "network".into(),
        description: "a test app whose site is kept in Files".into(),
        depends: ["Accounts", "HttpServer", "Ipfs", "Transact"]
            .iter()
            .map(|name| PackageRef {
                name: name.to_string(),
                version: "*".into(),
            })
            .collect(),
        accounts: vec![account!("site-app")],
        services: vec![account!("site-app")],
        exports: Vec::new(),
    };
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    out.start_file("meta.json", options).unwrap();
    out.write_all(psio::to_ijson(&meta).as_bytes()).unwrap();
    out.start_file("service/site-app.wasm", options).unwrap();
    out.write_all(wasm).unwrap();
    out.start_file("service/site-app.json", options).unwrap();
    out.write_all(info.as_bytes()).unwrap();
    for (path, bytes) in site {
        match compress::stored_form(path, bytes, compress::BEST).filter(|_| compressed) {
            Some(stored) => {
                out.start_file(format!("site/{APP}/{path}{}", core::BR_ENDING), options)
                    .unwrap();
                out.write_all(&stored).unwrap();
            }
            None => {
                out.start_file(format!("site/{APP}/{path}"), options)
                    .unwrap();
                out.write_all(bytes).unwrap();
            }
        }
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
    let code = chain
        .kv_get::<CodeRow, _>(CodeRow::DB, &psibase::code_key(account!("site-app")))
        .unwrap()
        .filter(|row| row.codeHash != [0u8; 32])
        .map(|row| row.codeHash);
    let ask = |target: &str| {
        chain
            .http(&HttpRequest {
                host: format!("{APP}.{HOST}"),
                method: "GET".into(),
                target: target.into(),
                contentType: "".into(),
                body: Vec::new().into(),
                headers: Vec::new(),
            })
            .unwrap()
    };
    let reply = ask("/");
    let script = ask("/js/app.js");
    Seen {
        code: code.map(Into::into),
        page: (reply.status == 200).then(|| body(&reply)),
        version: header(&reply, VERSION),
        script_version: header(&script, VERSION),
    }
}

/// Which content ids the chain's file store has, asked as `psibase
/// install` asks (`have`).
fn stored(
    chain: &Chain,
    handles: &[psibase::files_format::Cid],
) -> HashSet<psibase::files_format::Cid> {
    #[derive(serde::Deserialize)]
    struct Have {
        have: Vec<bool>,
    }
    let list: Vec<String> = handles.iter().map(|cid| format!("\"{cid}\"")).collect();
    #[derive(serde::Deserialize)]
    struct Answer {
        data: Have,
    }
    let answer: Answer = chain
        .graphql(
            IPFS,
            &format!("query {{ have(handles: [{}]) }}", list.join(",")),
        )
        .unwrap();
    handles
        .iter()
        .zip(answer.data.have)
        .filter(|(_, has)| *has)
        .map(|(cid, _)| *cid)
        .collect()
}

fn installed(chain: &Chain) -> PackageList {
    let mut list = PackageList::new();
    for row in &chain
        .open::<packages::InstalledPackage, packages::InstalledPackageTable>()
        .get_index_pk()
    {
        list.insert_installed(row);
    }
    list
}

/// One transaction of these actions, in a block of its own.
pub(super) fn send(chain: &Chain, actions: Vec<Action>) {
    let mut trx = Transaction {
        tapos: Default::default(),
        actions,
        claims: vec![],
    };
    chain.fill_tapos(&mut trx, 2);
    let trace = chain.push(&SignedTransaction {
        transaction: psio::pssz::Nested::new(&trx).unwrap(),
        proofs: Default::default(),
        subjectiveData: None,
    });
    if let Some(error) = trace.error_text() {
        panic!("a transaction of the install failed: {error}");
    }
    chain.finish_block();
}

/// The transactions of an install, as `psibase install` builds them.
pub(super) struct Install {
    /// The uploads: chunks (and the staged code), in any order.
    pub(super) uploads: Vec<Vec<Action>>,
    /// The file trees and folders, in order.
    pub(super) structure: Vec<Vec<Action>>,
    /// The transactions that install the package.
    pub(super) main: Vec<Vec<Action>>,
    manifest: PackageManifest,
    chunks_sent: usize,
}

fn plan(
    chain: &Chain,
    package: &mut PackagedService<Cursor<Vec<u8>>>,
    old: Option<&PackageManifest>,
    id: u64,
) -> Install {
    plan_with(chain, package, old, id, SchemaMap::new())
}

/// `schemas`: those of the services of OTHER packages that this one's
/// scripts send actions to (`psibase install` asks the chain for them).
pub(super) fn plan_with(
    chain: &Chain,
    package: &mut PackagedService<Cursor<Vec<u8>>>,
    old: Option<&PackageManifest>,
    id: u64,
    mut schemas: SchemaMap,
) -> Install {
    const LIMIT: usize = 1024 * 1024;
    let sender = producers::ROOT;
    let plans = package.site_plans().unwrap();
    let handles: Vec<psibase::files_format::Cid> =
        plans.iter().flat_map(|plan| plan.handles()).collect();
    let have = stored(chain, &handles);
    let chunks_sent = plans
        .iter()
        .map(|plan| plan.upload_size(&have).chunks_sent)
        .sum();
    package.set_stored(have);

    let mut list = installed(chain);
    list.remove_all_versions(package.name());
    list.insert(
        package.meta().clone(),
        PackageOrigin::Installed { owner: sender },
    );
    package.get_all_schemas(&mut schemas);
    let mut uploader = StagedUpload::new(id, sender);
    let groups = psibase::package_actions(
        package,
        old.map(|manifest| (manifest, "AtomicSite")),
        Some(&mut uploader),
        sender,
        4,
        &schemas,
        &list,
    )
    .unwrap();

    let transactions = |groups: Vec<Vec<Action>>| {
        let mut builder = TransactionBuilder::new(LIMIT, |actions: Vec<Action>| Ok(actions));
        builder.set_label(String::new());
        builder.push_all(groups).unwrap();
        builder
            .finish()
            .unwrap()
            .into_iter()
            .flat_map(|(_, transactions, _)| transactions)
            .collect::<Vec<_>>()
    };
    Install {
        uploads: transactions(
            std::mem::take(&mut uploader.actions)
                .into_iter()
                .map(|action| vec![action])
                .collect(),
        ),
        structure: transactions(
            std::mem::take(&mut uploader.structure)
                .into_iter()
                .map(|action| vec![action])
                .collect(),
        ),
        main: transactions(groups),
        manifest: package.manifest(),
        chunks_sent,
    }
}

fn has(actions: &[Action], service: AccountNumber, method: &str) -> bool {
    actions
        .iter()
        .any(|action| action.service == service && action.method == MethodNumber::from(method))
}

/// THE SWITCH is in `main`, whole and in its order: the path
/// (`ipfs.setPath`), then the app's OWN code entry (`setcode.setEntry`
/// sent by the app's account), then the file store's follow
/// (`ipfs.followEntry`).
fn has_the_switch(main: &[Action]) -> bool {
    let at = |service: AccountNumber, method: &str| {
        main.iter().position(|action| {
            action.sender == account!("site-app")
                && action.service == service
                && action.method == MethodNumber::from(method)
        })
    };
    match (
        at(IPFS, "setPath"),
        at(setcode::SERVICE, "setEntry"),
        at(IPFS, "followEntry"),
    ) {
        (Some(path), Some(entry), Some(follow)) => path < entry && entry < follow,
        _ => false,
    }
}

/// Is this action one of the switch? (Its path, the uploader's hold let
/// go, the code entry, the store's follow.)
fn of_the_switch(action: &Action) -> bool {
    action.service == IPFS
        || (action.service == setcode::SERVICE && action.method == MethodNumber::from("setEntry"))
}

/// THE HASH THE CHAIN'S CODE ROW HAS FOR THE APP once this install is
/// applied: of the code the install STAGES for the app's account. That is
/// the module as the package's compressor made it (`psibase::package_actions`
/// compresses a package's modules). It is not the hash of the module, and
/// not of the stream `deploy` sends of a module
/// (`psibase::code_not_compressed`), which no install of a package sends.
///
/// The hash is read from the plan, which carries the code, and the code is
/// not made a second time here: no bytes of any compressor are expected by
/// this test. What is held: the plan stages one code, for the app; that
/// code is `wasm` (it inflates to it, at the length stated for it); and the
/// transaction that sets the app's code names the same hash.
fn code_hash(install: &Install, wasm: &[u8]) -> [u8; 32] {
    let of = |actions: &[Vec<Action>], method: &str| -> Vec<Action> {
        actions
            .iter()
            .flatten()
            .filter(|action| {
                action.service == setcode::SERVICE && action.method == MethodNumber::from(method)
            })
            .cloned()
            .collect()
    };
    let staged = of(&install.uploads, "stageCode");
    assert_eq!(staged.len(), 1, "the package has one service");
    let staged = psio::from_pssz::<setcode::action_structs::stageCode>(&staged[0].rawData).unwrap();
    assert_eq!(staged.service, account!("site-app"));
    assert_eq!(
        psibase::stored_module(&staged.code, staged.inflatedSize).as_deref(),
        Ok(wasm),
        "the code the install stages is the package's module"
    );
    let hash = core::sha256(&staged.code);
    let set = of(&install.main, "setCodeStaged");
    assert_eq!(set.len(), 1);
    assert_eq!(
        (
            set[0].sender,
            psio::from_pssz::<setcode::action_structs::setCodeStaged>(&set[0].rawData)
                .unwrap()
                .codeHash
        ),
        (account!("site-app"), hash.into()),
        "the transaction that sets the app's code names the code that was staged"
    );
    hash
}

fn big(seed: u8) -> Vec<u8> {
    let mut bytes = core::pattern(2 * CHUNK + 300);
    bytes[CHUNK + 7] ^= seed;
    bytes
}

#[psibase::test_case(packages("Ipfs", "Packages", "SetCode", "AuthDelegate"))]
fn the_pages_and_the_code_of_an_app_change_in_one_transaction_a_reader_never_sees_one_without_the_other(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (wasm1, info) = app_service();
    let wasm2 = other_build(&wasm1, b"two");
    let wasm3 = other_build(&wasm1, b"three");
    let (big1, big2) = (big(0), big(1));
    let site1: Vec<(&str, &[u8])> = vec![
        ("index.html", b"<p>pages 1</p>"),
        ("js/app.js", b"one()"),
        ("media/big.bin", &big1),
        ("same.txt", b"never changes"),
    ];
    let site2: Vec<(&str, &[u8])> = vec![
        ("index.html", b"<p>pages 2</p>"),
        ("js/app.js", b"two()"),
        ("media/big.bin", &big2),
        ("same.txt", b"never changes"),
    ];
    let site3: Vec<(&str, &[u8])> = vec![
        ("index.html", b"<p>pages 3</p>"),
        ("js/app.js", b"three()"),
        ("media/big.bin", &big2),
        ("same.txt", b"never changes"),
    ];

    // Nothing is installed: no code, no page.
    let nothing = look(&chain);
    assert_eq!((nothing.code, nothing.page.clone()), (None, None));

    // ---- The first install. ----
    let mut v1 = package("1.0.0", &wasm1, &info, &site1);
    let id1 = v1.site_plans().unwrap()[0].id.to_string();
    let install = plan(&chain, &mut v1, None, 1);
    let code1 = code_hash(&install, &wasm1);
    assert_eq!(
        install.chunks_sent, 6,
        "three small files and a file of three chunks"
    );
    assert_eq!(
        install.main.len(),
        1,
        "the package is installed by ONE transaction"
    );
    let main = &install.main[0];
    assert!(
        has(main, setcode::SERVICE, "setCodeStaged")
            && has_the_switch(main)
            && has(main, packages::SERVICE, "postinstall"),
        "that transaction sets the code, switches the site and records the install"
    );
    assert!(
        !has(main, IPFS, "putChunks")
            && !has(main, IPFS, "putFolder")
            && !has(main, IPFS, "mkNode"),
        "and uploads nothing"
    );
    for actions in install.uploads.into_iter().chain(install.structure) {
        send(&chain, actions);
        assert_eq!(
            look(&chain),
            nothing,
            "what is uploaded is inert: nothing names it"
        );
    }
    send(&chain, install.main.into_iter().next().unwrap());
    let one = look(&chain);
    assert_eq!(
        one,
        Seen {
            code: Some(code1),
            page: Some("<p>pages 1</p>".into()),
            version: id1.clone(),
            script_version: id1.clone()
        }
    );
    // WHAT THE INSTALL PUBLISHED IS WHAT THE STORE SERVES: the app's
    // code entry names the folder by the digest of its id, so the entry's
    // hash read as a content id is, in text, the very id the store gave
    // the folder, holds as published and answers under.
    let entry = site_entry(&chain, account!("site-app")).expect("the install set the entry");
    assert_eq!(entry.to_string(), id1);
    assert_eq!(entry, site_folder(&chain));
    assert_eq!(published(&chain, account!("site-app")), Some(entry));
    assert_eq!(one.version, entry.to_string());
    let manifest1 = install.manifest;
    assert_eq!(manifest1.site_accounts(), vec![account!("site-app")]);
    assert!(manifest1.data.is_empty(), "nothing of it is in `sites`");

    // ---- The upgrade: other code, other pages. ----
    let mut v2 = package("2.0.0", &wasm2, &info, &site2);
    let id2 = v2.site_plans().unwrap()[0].id.to_string();
    assert_ne!(id2, id1);
    let upgrade = plan(&chain, &mut v2, Some(&manifest1), 2);
    let code2 = code_hash(&upgrade, &wasm2);
    assert_ne!(code2, code1);
    // Only what changed is uploaded: the page, the script, and the one megabyte of the big file that differs.
    assert_eq!(upgrade.chunks_sent, 3, "index.html, js/app.js and one chunk of media/big.bin; not the other two chunks, nor same.txt");
    assert_eq!(upgrade.main.len(), 1, "the upgrade is ONE transaction");
    let two = Seen {
        code: Some(code2),
        page: Some("<p>pages 2</p>".into()),
        version: id2.clone(),
        script_version: id2.clone(),
    };
    let mut looks = 0;
    for actions in upgrade.uploads.into_iter().chain(upgrade.structure) {
        send(&chain, actions);
        // The new pages are all on the chain before the switch, and the reader still has the old pair, whole.
        assert_eq!(
            look(&chain),
            one,
            "before the switch: the old code with the old pages"
        );
        looks += 1;
    }
    assert!(
        looks >= 3,
        "the upload took several transactions ({looks}), each looked at"
    );
    send(&chain, upgrade.main.into_iter().next().unwrap());
    assert_eq!(
        look(&chain),
        two,
        "after the switch: the new code with the new pages"
    );
    let reply = chain.get(account!("site-app"), "/media/big.bin")?;
    assert_eq!(
        (reply.status, header(&reply, "ETag")),
        (200, format!("\"{}\"", core::handle_of(&big2))),
        "the file of three chunks is the new one"
    );
    let manifest2 = v2.manifest();

    // ---- The same package again (`--reinstall`): nothing is uploaded. ----
    let mut again = package("2.0.0", &wasm2, &info, &site2);
    let reinstall = plan(&chain, &mut again, Some(&manifest2), 3);
    assert_eq!(
        code_hash(&reinstall, &wasm2),
        code2,
        "the same package, planned again in this run, stages the same code"
    );
    assert_eq!(
        (reinstall.chunks_sent, reinstall.structure.len()),
        (0, 0),
        "the chain has every chunk, file tree and folder of it"
    );
    assert!(
        reinstall
            .uploads
            .iter()
            .flatten()
            .all(|action| action.service != IPFS),
        "no chunk is sent (the code is staged, as for any package)"
    );
    for actions in reinstall.uploads.into_iter().chain(reinstall.main) {
        send(&chain, actions);
        assert_eq!(look(&chain), two);
    }

    // ---- What this test would see if the switch were NOT in the code's transaction. ----
    // The same kind of upgrade, with the one transaction cut in two: the code first, the site after.
    let mut v3 = package("3.0.0", &wasm3, &info, &site3);
    let id3 = v3.site_plans().unwrap()[0].id.to_string();
    let split = plan(&chain, &mut v3, Some(&manifest2), 4);
    let code3 = code_hash(&split, &wasm3);
    for actions in split.uploads.into_iter().chain(split.structure) {
        send(&chain, actions);
        assert_eq!(look(&chain), two);
    }
    let main = split.main.into_iter().next().unwrap();
    assert!(has_the_switch(&main));
    let (switch, rest): (Vec<Action>, Vec<Action>) = main.into_iter().partition(of_the_switch);
    send(&chain, rest);
    let mixed = look(&chain);
    assert_eq!(
        (mixed.code, mixed.page.as_deref(), mixed.version.as_str()),
        (Some(code3), Some("<p>pages 2</p>"), id2.as_str()),
        "cut in two, a reader sees the new code with the old pages: the mix"
    );

    // ---- And what it would see if THE SWITCH ITSELF were cut. ----
    // Its three publish nothing apart. The path first (with the
    // uploader's hold let go): the account's files have the new folder at
    // `/site`, and the reader still has the old pages, whole. The path is
    // where a folder is kept, not what is served.
    let (path, publish): (Vec<Action>, Vec<Action>) = switch.into_iter().partition(|action| {
        action.service == IPFS && action.method != MethodNumber::from("followEntry")
    });
    send(&chain, path);
    assert_eq!(site_folder(&chain).to_string(), id3);
    let kept = look(&chain);
    assert_eq!(
        (kept.page.as_deref(), kept.version.as_str()),
        (Some("<p>pages 2</p>"), id2.as_str()),
        "the path alone publishes nothing"
    );
    // Then the entry, without the store's follow: the entry names the new
    // folder and the store still holds the old one as published, so there
    // are NO pages, and the answer says so: not the old folder, which the
    // entry no longer names, and not the new one by way of the path.
    let (entry, follow): (Vec<Action>, Vec<Action>) = publish
        .into_iter()
        .partition(|action| action.service == setcode::SERVICE);
    assert_eq!((entry.len(), follow.len()), (1, 1));
    send(&chain, entry);
    assert_eq!(
        site_entry(&chain, account!("site-app")).map(|id| id.to_string()),
        Some(id3.clone())
    );
    assert_eq!(
        published(&chain, account!("site-app")).map(|id| id.to_string()),
        Some(id2.clone())
    );
    let nothing_published = chain.get(account!("site-app"), "/")?;
    assert_eq!(
        (
            nothing_published.status,
            body(&nothing_published),
            header(&nothing_published, VERSION)
        ),
        (
            404,
            format!("{}: {}", crate::NOT_PUBLISHED, crate::ENTRY_FOLDER_NOT_HELD),
            String::new()
        ),
        "the entry without the follow: nothing is published"
    );
    // The follow: the new pages.
    send(&chain, follow);
    assert_eq!(
        look(&chain),
        Seen {
            code: Some(code3),
            page: Some("<p>pages 3</p>".into()),
            version: id3.clone(),
            script_version: id3
        }
    );

    // The installer holds nothing afterwards: the app's files hold the site.
    assert_eq!(
        chain
            .open::<Hold, HoldTable>()
            .get_index_pk()
            .iter()
            .filter(|hold| hold.account == producers::ROOT)
            .count(),
        0,
        "the uploader let go of what it uploaded"
    );
    assert_eq!(site_folder(&chain).to_string(), look(&chain).version);
    everything_named_is_whole(&chain, "after three installs");
    every_count_is_exact(&chain, "after three installs");
    Ok(())
}

/// What a browser sees of the app: a reader that takes Brotli and decodes
/// what it is sent. (status, the page's own bytes, the encoding it came in,
/// the site's version.)
fn browse(chain: &Chain, target: &str) -> (u16, Vec<u8>, String, String) {
    let reply = chain
        .http(&HttpRequest {
            host: format!("{APP}.{HOST}"),
            method: "GET".into(),
            target: target.into(),
            contentType: "".into(),
            body: Vec::new().into(),
            headers: vec![HttpHeader::new("Accept-Encoding", "gzip, deflate, br")],
        })
        .unwrap();
    let encoding = header(&reply, "Content-Encoding");
    let page = if encoding == "br" {
        core::compress::decompress(&reply.body, usize::MAX)
            .expect("what is sent as Brotli is a Brotli stream")
    } else {
        reply.body.to_vec()
    };
    (reply.status, page, encoding, header(&reply, VERSION))
}

/// The same install and upgrade with the site CARRIED COMPRESSED
/// (gofractally/psibase#2430): what is uploaded is the compressed bytes,
/// the pages a browser decodes are the package's pages, the switch is
/// still one transaction with the code, and the same package installed
/// again uploads nothing.
#[psibase::test_case(packages("Ipfs", "Packages", "SetCode", "AuthDelegate"))]
fn a_site_carried_compressed_is_installed_served_and_upgraded_in_one_transaction_and_reinstalled_without_an_upload(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    let (wasm1, info) = app_service();
    let wasm2 = other_build(&wasm1, b"two");
    let text = |mark: &str, lines: u32| -> Vec<u8> {
        (0..lines)
            .flat_map(|i| {
                format!(
                    "export const {mark}{i} = compute({}, \"{mark}\");\n",
                    i.wrapping_mul(2654435761) % 977
                )
                .into_bytes()
            })
            .collect()
    };
    let (page1, page2) = (
        format!(
            "<!doctype html><title>one</title>{}",
            "<p>pages 1, said again</p>".repeat(80)
        )
        .into_bytes(),
        format!(
            "<!doctype html><title>two</title>{}",
            "<p>pages 2, said again</p>".repeat(80)
        )
        .into_bytes(),
    );
    let (app1, app2, same) = (text("one", 4000), text("two", 4000), text("same", 3000));
    let picture = b"\x89PNG\r\n\x1a\n not really a picture".to_vec();
    let site1: Vec<(&str, &[u8])> = vec![
        ("index.html", &page1),
        ("js/app.js", &app1),
        ("js/same.js", &same),
        ("logo.png", &picture),
    ];
    let site2: Vec<(&str, &[u8])> = vec![
        ("index.html", &page2),
        ("js/app.js", &app2),
        ("js/same.js", &same),
        ("logo.png", &picture),
    ];

    // ---- The first install. ----
    let mut v1 = package_as("1.0.0", &wasm1, &info, &site1, true);
    let plan1 = v1.site_plans().unwrap().remove(0);
    let raw1: u64 = site1.iter().map(|(_, bytes)| bytes.len() as u64).sum();
    assert_eq!(
        (plan1.files, plan1.compressed),
        (4, 3),
        "the page and both scripts; not the picture"
    );
    assert!(
        plan1.bytes * 4 < raw1,
        "{} bytes stored of {raw1}",
        plan1.bytes
    );
    let id1 = plan1.id.to_string();
    let install = plan(&chain, &mut v1, None, 1);
    let code1 = code_hash(&install, &wasm1);
    assert_eq!(install.chunks_sent, 4);
    assert_eq!(
        install.main.len(),
        1,
        "the package is installed by ONE transaction"
    );
    for actions in install.uploads.into_iter().chain(install.structure) {
        send(&chain, actions);
        assert_eq!(
            browse(&chain, "/").0,
            404,
            "what is uploaded is inert: nothing names it"
        );
    }
    send(&chain, install.main.into_iter().next().unwrap());
    // What the chain holds is the compressed bytes; what a browser has, decoding them, is the package's pages.
    assert!(
        chunk(
            &chain,
            &core::compress::compress(&app1, core::compress::BEST)
        )
        .is_some()
            && chunk(&chain, &app1).is_none()
    );
    assert_eq!(
        browse(&chain, "/"),
        (200, page1.clone(), "br".to_string(), id1.clone())
    );
    assert_eq!(
        browse(&chain, "/js/app.js"),
        (200, app1.clone(), "br".to_string(), id1.clone())
    );
    assert_eq!(
        browse(&chain, "/logo.png"),
        (200, picture.clone(), String::new(), id1.clone())
    );
    let entry = entry_at(&chain, account!("site-app"), "site/js/app.js").unwrap();
    assert_eq!(
        (entry.encoding, entry.cid),
        (
            core::BR,
            core::handle_of(&core::compress::compress(&app1, core::compress::BEST))
        )
    );
    // The manifest names the site's files by the names they are served under.
    let manifest1 = install.manifest;
    let mut names: Vec<String> = manifest1
        .files
        .iter()
        .flatten()
        .map(|file| file.filename.clone())
        .collect();
    names.sort();
    assert_eq!(
        names,
        vec!["/index.html", "/js/app.js", "/js/same.js", "/logo.png"]
    );
    assert_eq!(code_of(&chain), Some(code1));

    // ---- The upgrade: only what changed is uploaded, and the switch is one transaction with the code. ----
    let mut v2 = package_as("2.0.0", &wasm2, &info, &site2, true);
    let id2 = v2.site_plans().unwrap()[0].id.to_string();
    let upgrade = plan(&chain, &mut v2, Some(&manifest1), 2);
    let code2 = code_hash(&upgrade, &wasm2);
    assert_ne!(code2, code1);
    assert_eq!(
        upgrade.chunks_sent, 2,
        "the page and the script that changed; not the script that did not, nor the picture"
    );
    assert_eq!(upgrade.main.len(), 1);
    for actions in upgrade.uploads.into_iter().chain(upgrade.structure) {
        send(&chain, actions);
        assert_eq!(
            (
                code_of(&chain),
                browse(&chain, "/"),
                browse(&chain, "/js/app.js").1 == app1
            ),
            (
                Some(code1),
                (200, page1.clone(), "br".to_string(), id1.clone()),
                true
            ),
            "before the switch: the old code with the old pages"
        );
    }
    send(&chain, upgrade.main.into_iter().next().unwrap());
    assert_eq!(
        (
            code_of(&chain),
            browse(&chain, "/"),
            browse(&chain, "/js/app.js").1 == app2
        ),
        (
            Some(code2),
            (200, page2.clone(), "br".to_string(), id2.clone()),
            true
        ),
        "after the switch: the new code with the new pages"
    );
    let manifest2 = v2.manifest();

    // ---- The same package again: the compressed bytes are the package's, so every id is the same and nothing is uploaded. ----
    let mut again = package_as("2.0.0", &wasm2, &info, &site2, true);
    assert_eq!(
        again.site_plans().unwrap()[0].id.to_string(),
        id2,
        "built again, the package compresses to the same bytes"
    );
    let reinstall = plan(&chain, &mut again, Some(&manifest2), 3);
    assert_eq!((reinstall.chunks_sent, reinstall.structure.len()), (0, 0));
    assert!(reinstall
        .uploads
        .iter()
        .flatten()
        .all(|action| action.service != IPFS));
    for actions in reinstall.uploads.into_iter().chain(reinstall.main) {
        send(&chain, actions);
        assert_eq!(browse(&chain, "/").3, id2);
    }
    everything_named_is_whole(
        &chain,
        "after a compressed site was installed, upgraded and installed again",
    );
    every_count_is_exact(
        &chain,
        "after a compressed site was installed, upgraded and installed again",
    );
    Ok(())
}

fn code_of(chain: &Chain) -> Option<[u8; 32]> {
    chain
        .kv_get::<CodeRow, _>(CodeRow::DB, &psibase::code_key(account!("site-app")))
        .unwrap()
        .filter(|row| row.codeHash != [0u8; 32])
        .map(|row| row.codeHash.into())
}

fn site_folder(chain: &Chain) -> Cid {
    entry_at(chain, account!("site-app"), "site").unwrap().cid
}

/// THE PRODUCER'S OWN KEY, AND NO OTHER, UPGRADES A PACKAGE, IN ONE
/// TRANSACTION, on a chain booted as a production chain is
/// (`ProducerAccount::HeldByNode`: the producer's account on
/// auth-delegate, owned by `fndrkey`, which is on auth-sig with the key
/// the node holds).
///
/// First the hand-over: the producer's account takes a key of its own, in
/// one transaction signed with the bootstrap key. From then on every
/// transaction here carries the signature of that new key ONLY. A package
/// with a site kept in Files is installed, then upgraded, with the
/// actions `psibase install` builds: the uploads (chunks, staged code,
/// file trees: inert, nothing names them), then ONE transaction that sets
/// the account's code (`setcode.setCodeStaged`), switches the site (its
/// path in the file store, the app's own code entry, the store's follow)
/// and records the install
/// (`packages.postinstall`). That one transaction is refused with the
/// bootstrap key and with no key, and taken with the producer's own; a
/// reader sees the old code with the old pages before it and the new code
/// with the new pages after it.
///
/// (The faults: an authority for upgrades that is the node's key and not
/// the producer's account's; an upgrade the producer's account cannot
/// send for a package's account, which `root` owns; a switch of the code
/// in one transaction and of the pages in another.)
#[psibase::test_case(packages("Ipfs", "Packages", "SetCode", "AuthDelegate"))]
fn after_the_hand_over_the_producers_own_key_alone_upgrades_a_package_in_one_transaction(
    _chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    use psibase::services::auth_sig;
    use relay_testing::{Key, TestChain, PRODUCER};
    let net = TestChain::boot(11, &["Ipfs", "Packages", "SetCode", "AuthDelegate"]);
    let chain = &net.chain;
    let held = &net.account_key;
    let own = Key::account(81);
    let own_key = psibase::AnyPublicKey { key: own.at_rest() };
    net.push_signed(
        vec![
            psibase::set_key_action(PRODUCER, &own_key),
            psibase::set_auth_service_action(PRODUCER, auth_sig::SERVICE),
        ],
        &[held],
    )
    .ok()?;
    chain.start_block();

    // One transaction of these actions with the signatures of `keys`
    // alone, in a block of its own: why it was refused, if it was.
    let signed = |actions: Vec<Action>, keys: &[&Key]| -> Option<String> {
        let trace = net.push_signed(actions, keys);
        chain.start_block();
        trace.error_text()
    };

    let (wasm1, info) = app_service();
    let wasm2 = other_build(&wasm1, b"two");
    let site1: Vec<(&str, &[u8])> =
        vec![("index.html", b"<p>pages 1</p>"), ("js/app.js", b"one()")];
    let site2: Vec<(&str, &[u8])> =
        vec![("index.html", b"<p>pages 2</p>"), ("js/app.js", b"two()")];

    // ---- The install, every transaction signed by the producer's own key. ----
    let mut v1 = package("1.0.0", &wasm1, &info, &site1);
    let id1 = v1.site_plans().unwrap()[0].id.to_string();
    let install = plan(chain, &mut v1, None, 1);
    let code1 = code_hash(&install, &wasm1);
    assert_eq!(install.main.len(), 1);
    for actions in install
        .uploads
        .into_iter()
        .chain(install.structure)
        .chain(install.main)
    {
        assert_eq!(signed(actions, &[&own]), None);
    }
    let one = Seen {
        code: Some(code1),
        page: Some("<p>pages 1</p>".into()),
        version: id1.clone(),
        script_version: id1,
    };
    assert_eq!(look(chain), one);

    // ---- The upgrade. ----
    let mut v2 = package("2.0.0", &wasm2, &info, &site2);
    let id2 = v2.site_plans().unwrap()[0].id.to_string();
    let upgrade = plan(chain, &mut v2, Some(&install.manifest), 2);
    let code2 = code_hash(&upgrade, &wasm2);
    assert_ne!(code2, code1);
    for actions in upgrade.uploads.into_iter().chain(upgrade.structure) {
        assert_eq!(signed(actions, &[&own]), None);
        assert_eq!(look(chain), one, "what is uploaded is inert");
    }
    assert_eq!(upgrade.main.len(), 1, "the upgrade is ONE transaction");
    let main = upgrade.main.into_iter().next().unwrap();
    assert!(
        has(&main, setcode::SERVICE, "setCodeStaged")
            && has_the_switch(&main)
            && has(&main, packages::SERVICE, "postinstall"),
        "that transaction sets the code, switches the site and records the install"
    );
    // Not the bootstrap key, and not nobody.
    for keys in [&[held][..], &[][..]] {
        let refused = signed(main.clone(), keys).expect("the upgrade was taken");
        assert!(refused.contains("Authorization for"), "{refused}");
        assert_eq!(look(chain), one, "a refused upgrade changes nothing");
    }
    assert_eq!(signed(main, &[&own]), None);
    assert_eq!(
        look(chain),
        Seen {
            code: Some(code2),
            page: Some("<p>pages 2</p>".into()),
            version: id2.clone(),
            script_version: id2,
        },
        "after the one transaction: the new code with the new pages"
    );
    Ok(())
}

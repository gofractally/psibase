//! Every check of the light mode, each with what it must refuse.
//!
//! The chain's bytes in `tests/data` are a real chain's: one producer
//! with a secp256k1 block key, BFT, two changes of producers after the
//! first block, the Forum app's site published in block 75. They were
//! read from that chain's `merkle` and `ipfs` query services, so the
//! signatures in them are a producer's and nothing here can make new ones:
//! a test that changes a byte is a test of what the check refuses.

use ipfs_core::{Cid, Digest, Entry};
use psibrowser_light::chain::{self, Line};
use psibrowser_light::content::{self, Content, Source};
use psibrowser_light::provider::{self, EventAnswer, Provider};
use psibrowser_light::serve::{self, Config, Light};
use psibrowser_light::site::{self, Body};
use psibrowser_light::store::Store;
use psibrowser_light::{hex, unhex, unhex32};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const CHAIN: &str = "0000000276ff70f6157a091489043ac450fa0be2ef3ba5d1e8fc1b870903c6f6";
const FORUM_FOLDER: &str = "0f0ff53b06d08c006c66018e757b15ca63f5d9303f80434c760d6b90fbe761b8";
const FORUM_FOLDER_ID: &str = "bafybeiapb72twbwqrqagyzqbrz2xwfokmp25smb7qbbuy5qnnoipxz3bxa";
const FORUM_INDEX_ID: &str = "bafkreibfzqkspfs4vkqnqb6ctdptty5dsx5dpwzvbrjjj27jxfdxyir7m4";

fn data(name: &str) -> Vec<u8> {
    std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)).unwrap()
}

fn json(name: &str) -> serde_json::Value {
    serde_json::from_slice::<serde_json::Value>(&data(name)).unwrap()["data"].take()
}

fn chain_id() -> [u8; 32] {
    unhex32(CHAIN).unwrap()
}

fn pair(value: &serde_json::Value) -> (Vec<u8>, Vec<u8>) {
    (unhex(value["claim"].as_str().unwrap()).unwrap(), unhex(value["proof"].as_str().unwrap()).unwrap())
}

fn descent() -> (Vec<u8>, Vec<u8>) {
    pair(&json("descent.json")["descent"])
}

fn held() -> Line {
    let (claim, proof) = descent();
    chain::descent(&chain_id(), &claim, &proof).unwrap().0
}

fn forum_answer(name: &str) -> (u32, Vec<u8>, provider::Proven, Result<provider::Proven, String>) {
    let key = chain::account_key("forum").unwrap();
    match provider::event_answer_of(&json(name), &key).unwrap() {
        EventAnswer::Found { block, value, events, block_final } => (block, value, events, block_final),
        EventAnswer::None(why) => panic!("{why}"),
    }
}

/// Every copy of `bytes` with one byte changed (one bit of it).
fn each_changed(bytes: &[u8]) -> impl Iterator<Item = (usize, Vec<u8>)> + '_ {
    (0..bytes.len()).map(move |at| {
        let mut changed = bytes.to_vec();
        changed[at] ^= 0x04;
        (at, changed)
    })
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("psibrowser-light-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

// ---- the chain ----

#[test]
fn the_producers_follow_from_the_chain_id() {
    let (claim, proof) = descent();
    let (held, verifiers) = chain::descent(&chain_id(), &claim, &proof).unwrap();
    assert_eq!(held.changes(), 2);
    assert!(!held.newest().crash_tolerant);
    assert_eq!(hex(&held.newest().consensus)[..8], *"90ccf93a");
    // The line: each consensus on the way, each of a later time than the one before.
    assert_eq!(held.eras().len(), 3);
    assert!(held.eras()[0].since == 2 && held.eras().windows(2).all(|pair| pair[0].since < pair[1].since), "{:?}", held.eras());
    assert_eq!(verifiers.iter().map(|v| v.service.as_str()).collect::<Vec<_>>(), ["verify-k1"]);
}

#[test]
fn another_chain_id_is_refused() {
    let (claim, proof) = descent();
    let mut other = chain_id();
    other[31] ^= 1;
    let refused = chain::descent(&other, &claim, &proof).unwrap_err();
    assert!(refused.0.contains("another network"), "{refused}");
}

/// A HEADER WITH A BAD SIGNATURE, and every other damage of one byte: no
/// changed claim or proof of the producers' descent is taken for another
/// set of producers. (A changed byte may leave the same answer: a byte no
/// check reads. It may never give another.)
#[test]
fn no_changed_byte_of_the_descent_gives_other_producers() {
    let (claim, proof) = descent();
    let true_answer = chain::descent(&chain_id(), &claim, &proof).unwrap();
    let mut refused = 0;
    for (at, changed) in each_changed(&proof) {
        match chain::descent(&chain_id(), &claim, &changed) {
            Err(_) => refused += 1,
            Ok(answer) => assert_eq!(answer, true_answer, "proof byte {at}"),
        }
    }
    // What is not refused (160 bytes of each change here) is bytes no
    // rule of `relay_core::change::check_change` reads: of a change's
    // headers it reads the consensus named, the numbers and the id that
    // was signed. Changing them changes no answer, which is what is
    // asserted above; that they are unread is said in the report.
    assert!(refused * 100 >= proof.len() * 85, "{refused} of {} changed proofs refused", proof.len());
    for (at, changed) in each_changed(&claim) {
        assert!(chain::descent(&chain_id(), &changed, &proof).is_err(), "claim byte {at}");
    }
}

#[test]
fn a_signature_with_one_byte_changed_is_refused_by_name() {
    // The last signature of the proof: its bytes are the 64 before the end
    // of the last change's confirms. Found by what the refusal says.
    let (claim, proof) = descent();
    let said: Vec<String> = each_changed(&proof).filter_map(|(_, changed)| chain::descent(&chain_id(), &claim, &changed).err()).map(|refused| refused.0).collect();
    assert!(said.iter().filter(|why| why.contains("signature")).count() >= 64, "a changed signature is refused as one");
}

#[test]
fn a_block_is_final_and_the_forum_site_is_in_it() {
    let (block, value, events, block_final) = forum_answer("forum-site.json");
    let proven = block_final.unwrap();
    let (block_final, after) = chain::final_block(&chain_id(), &held(), &proven.claim, &proven.proof).unwrap();
    assert_eq!((block, block_final.number), (75, 75));
    assert_eq!(after, held(), "no change of producers since");
    let key = chain::account_key("forum").unwrap();
    chain::event(&chain_id(), &block_final, &events.claim, &events.proof, "ipfs", &key, &value).unwrap();
    assert_eq!(hex(&chain::site_set(&value, "forum").unwrap()), FORUM_FOLDER);
    assert_eq!(Cid::node(unhex32(FORUM_FOLDER).unwrap()).to_string(), FORUM_FOLDER_ID);
}

#[test]
fn no_changed_byte_of_a_finality_proof_gives_another_block() {
    let (_, _, _, block_final) = forum_answer("forum-site.json");
    let proven = block_final.unwrap();
    let true_answer = chain::final_block(&chain_id(), &held(), &proven.claim, &proven.proof).unwrap();
    let mut refused = 0;
    for (at, changed) in each_changed(&proven.proof) {
        match chain::final_block(&chain_id(), &held(), &proven.claim, &changed) {
            Err(_) => refused += 1,
            Ok(answer) => assert_eq!(answer, true_answer, "proof byte {at}"),
        }
    }
    assert!(refused * 100 >= proven.proof.len() * 95, "{refused} of {}", proven.proof.len());
    for (at, changed) in each_changed(&proven.claim) {
        assert!(chain::final_block(&chain_id(), &held(), &changed, &proven.proof).is_err(), "claim byte {at}");
    }
}

/// A WRONG ROOT: the provider proves a true event and names another
/// folder (or another account's site) for it.
#[test]
fn no_changed_byte_of_the_event_is_taken() {
    let (_, value, events, block_final) = forum_answer("forum-site.json");
    let proven = block_final.unwrap();
    let (block, _) = chain::final_block(&chain_id(), &held(), &proven.claim, &proven.proof).unwrap();
    let key = chain::account_key("forum").unwrap();
    for (at, changed) in each_changed(&value) {
        assert!(chain::event(&chain_id(), &block, &events.claim, &events.proof, "ipfs", &key, &changed).is_err(), "value byte {at}");
    }
    for (at, changed) in each_changed(&events.claim) {
        assert!(chain::event(&chain_id(), &block, &changed, &events.proof, "ipfs", &key, &value).is_err(), "claim byte {at}");
    }
    for (at, changed) in each_changed(&events.proof) {
        assert!(chain::event(&chain_id(), &block, &events.claim, &changed, "ipfs", &key, &value).is_err(), "proof byte {at}");
    }
    // Another emitter's event under the same key is not the Files app's.
    assert!(chain::event(&chain_id(), &block, &events.claim, &events.proof, "setcode", &key, &value).is_err());
    // Another account's key.
    let other = chain::account_key("tokens").unwrap();
    assert!(chain::event(&chain_id(), &block, &events.claim, &events.proof, "ipfs", &other, &value).is_err());
    assert!(chain::site_set(&value, "tokens").is_err(), "the value names its account");
}

/// A STALE ROOT, as far as the chain's bytes can show one: events proven
/// under a block other than the one proven final are refused.
#[test]
fn an_event_of_another_block_is_refused() {
    let (_, value, events, _) = forum_answer("forum-site.json");
    let (claim, proof) = pair(&json("checkpoint-128.json")["checkpoint"]);
    let (other, _) = chain::checkpoint(&chain_id(), &held(), &claim, &proof).unwrap();
    assert_eq!(other.number, 128);
    let key = chain::account_key("forum").unwrap();
    let refused = chain::event(&chain_id(), &other, &events.claim, &events.proof, "ipfs", &key, &value).unwrap_err();
    assert!(refused.0.contains("not under the event root"), "{refused}");
}

/// A proof that starts from producers this client has not followed the
/// chain to (here: from the first block's, when two changes are held) is
/// refused, whatever it then proves.
#[test]
fn a_proof_from_other_producers_is_refused() {
    let (_, _, _, block_final) = forum_answer("forum-site-from-first.json");
    let proven = block_final.unwrap();
    // (From the chain's first consensus, with the changes since: a line
    // this program followed, so it proves, and adds nothing to the line.)
    let (_, after) = chain::final_block(&chain_id(), &held(), &proven.claim, &proven.proof).unwrap();
    assert_eq!(after, held());
    // A client whose line has none of the proof's consensus.
    let elsewhere = Line::first([5; 32], false);
    let refused = chain::final_block(&chain_id(), &elsewhere, &proven.claim, &proven.proof).unwrap_err();
    assert!(refused.0.contains("does not start from producers"), "{refused}");
    let (_, _, _, block_final) = forum_answer("forum-site.json");
    let proven = block_final.unwrap();
    assert!(chain::final_block(&chain_id(), &elsewhere, &proven.claim, &proven.proof).is_err());
}

#[test]
fn a_checkpoint_is_final_and_no_changed_byte_gives_another() {
    let (claim, proof) = pair(&json("checkpoint-128.json")["checkpoint"]);
    let true_answer = chain::checkpoint(&chain_id(), &held(), &claim, &proof).unwrap();
    assert_eq!(true_answer.0.number, 128);
    for (at, changed) in each_changed(&proof) {
        if let Ok(answer) = chain::checkpoint(&chain_id(), &held(), &claim, &changed) {
            assert_eq!(answer, true_answer, "proof byte {at}");
        }
    }
    for (at, changed) in each_changed(&claim) {
        assert!(chain::checkpoint(&chain_id(), &held(), &changed, &proof).is_err(), "claim byte {at}");
    }
    // One kind of proof is not taken for another.
    assert!(chain::final_block(&chain_id(), &held(), &claim, &proof).is_err());
    assert!(chain::descent(&chain_id(), &claim, &proof).is_err());
}

#[test]
fn what_a_provider_says_without_proof() {
    let identity = provider::identity_of(&json("identity.json")).unwrap();
    assert_eq!(identity.chain, chain_id());
    assert_eq!((identity.range, identity.bft), (128, true));
    // Told that block 75 is held, it sends no proof of it again.
    let (block, _, _, block_final) = forum_answer("forum-site-held.json");
    assert_eq!(block, 75);
    assert!(block_final.is_err());
    // An account with no event.
    let none = serde_json::json!({"blockProofs": {"found": [], "proven": [], "waiting": [], "checkpoints": [], "checkpointsWaiting": []}});
    assert!(matches!(provider::event_answer_of(&none, &chain::account_key("home").unwrap()).unwrap(), EventAnswer::None(_)));
}

// ---- files and folders ----

/// A source of a test's making, that can be told to lie.
#[derive(Default, Clone)]
struct Memory {
    chunks: Arc<Mutex<HashMap<Cid, Vec<u8>>>>,
    folders: Arc<Mutex<HashMap<Cid, Vec<Entry>>>>,
    files: Arc<Mutex<HashMap<Cid, Vec<(Digest, u32)>>>>,
    asked: Arc<Mutex<u32>>,
}

impl Source for Memory {
    fn name(&self) -> String {
        "The test's source".to_string()
    }
    fn chunk(&self, cid: &Cid) -> Result<Vec<u8>, String> {
        *self.asked.lock().unwrap() += 1;
        self.chunks.lock().unwrap().get(cid).cloned().ok_or("none".to_string())
    }
    fn folder(&self, cid: &Cid) -> Result<Vec<Entry>, String> {
        *self.asked.lock().unwrap() += 1;
        self.folders.lock().unwrap().get(cid).cloned().ok_or("none".to_string())
    }
    fn file(&self, cid: &Cid) -> Result<Vec<(Digest, u32)>, String> {
        *self.asked.lock().unwrap() += 1;
        self.files.lock().unwrap().get(cid).cloned().ok_or("none".to_string())
    }
}

impl Memory {
    fn add_file(&self, name: &str, bytes: &[u8]) -> Entry {
        let chunks: Vec<(Digest, u32)> = bytes
            .chunks(ipfs_core::CHUNK)
            .map(|chunk| {
                let cid = Cid::of_chunk(chunk);
                self.chunks.lock().unwrap().insert(cid, chunk.to_vec());
                (cid.digest, chunk.len() as u32)
            })
            .collect();
        if chunks.len() <= 1 {
            let cid = Cid::of_chunk(bytes);
            self.chunks.lock().unwrap().insert(cid, bytes.to_vec());
            return Entry { name: name.to_string(), cid, tsize: bytes.len() as u64, kind: ipfs_core::FILE, encoding: ipfs_core::PLAIN };
        }
        let (cid, nodes) = ipfs_core::build_tree(&chunks);
        self.files.lock().unwrap().insert(cid, chunks);
        Entry { name: name.to_string(), cid, tsize: nodes.last().map_or(0, |node| node.tsize), kind: ipfs_core::FILE, encoding: ipfs_core::PLAIN }
    }

    fn add_folder(&self, name: &str, mut entries: Vec<Entry>) -> Entry {
        ipfs_core::sort_entries(&mut entries);
        assert_eq!(ipfs_core::folder_fault(&entries), None);
        let (cid, tsize) = ipfs_core::folder_id(&entries);
        self.folders.lock().unwrap().insert(cid, entries);
        Entry { name: name.to_string(), cid, tsize, kind: ipfs_core::FOLDER, encoding: ipfs_core::PLAIN }
    }

    fn content(&self, name: &str) -> (Content, PathBuf) {
        let dir = scratch(name);
        (Content::new(Store::open(&dir).unwrap(), vec![Box::new(self.clone())]), dir)
    }
}

const SCRIPT: &[u8] = b"export const answer = 42;\n";
const PAGE: &[u8] = b"<!doctype html><script type=module src=/assets/app-1a2b3c4d.js></script>";

/// A site: a page, a script under `assets/`, a file of two chunks.
fn a_site(memory: &Memory) -> (Digest, Entry, Entry) {
    let script = memory.add_file("app-1a2b3c4d.js", SCRIPT);
    let assets = memory.add_folder("assets", vec![script.clone()]);
    let large = memory.add_file("large.bin", &vec![7u8; ipfs_core::CHUNK + 10]);
    let root = memory.add_folder("", vec![memory.add_file("index.html", PAGE), assets, large.clone()]);
    (root.cid.digest, script, large)
}

fn get<'a>(target: &'a str) -> site::Request<'a> {
    site::Request { method: "GET", target, host: "app.psinet.example", if_none_match: None, accept_encoding: "br, gzip" }
}

#[test]
fn a_site_is_served_from_what_hashes_to_its_root() {
    let memory = Memory::default();
    let (root, script, _) = a_site(&memory);
    let (content, dir) = memory.content("site");
    let page = site::answer(&content, &root, &get("/")).unwrap().unwrap();
    assert_eq!((page.status, page.content_type.as_str(), &page.body), (200, "text/html", &Body::Bytes(PAGE.to_vec())));
    assert!(page.header("Content-Security-Policy").is_some());
    assert_eq!(page.header("Psibase-Site-Version"), Some(Cid::node(root).to_string().as_str()));
    let reply = site::answer(&content, &root, &get("/assets/app-1a2b3c4d.js")).unwrap().unwrap();
    assert_eq!((reply.status, reply.content_type.as_str(), &reply.body), (200, "text/javascript", &Body::Bytes(SCRIPT.to_vec())));
    assert_eq!(reply.header("ETag"), Some(format!("\"{}\"", script.cid).as_str()));
    assert_eq!(site::answer(&content, &root, &get("/none.js")).unwrap().unwrap().status, 404);
    assert_eq!(site::answer(&content, &root, &get("/assets")).unwrap().unwrap().status, 302);
    // What the app's server answers is not the site's to answer.
    assert!(site::answer(&content, &root, &site::Request { method: "POST", ..get("/") }).unwrap().is_none());
    assert!(site::answer(&content, &root, &get("/common/rootdomain")).unwrap().is_none());
    // A second time, the source is not asked: everything is kept.
    let asked = *memory.asked.lock().unwrap();
    site::answer(&content, &root, &get("/assets/app-1a2b3c4d.js")).unwrap().unwrap();
    assert_eq!(*memory.asked.lock().unwrap(), asked);
    let _ = std::fs::remove_dir_all(dir);
}

/// A POLICY FOR ONE PATH, AND A FILE STORED COMPRESSED. The policies are
/// files of the proven folder (`_csp`, `_csp-paths`), read by the rule
/// the node reads them by (`ipfs_core::site_policy`); a compressed file
/// is hashed as stored and decoded only after, for a client that does not
/// take Brotli.
#[test]
fn a_paths_own_policy_and_a_compressed_file_are_from_the_proven_folder() {
    let memory = Memory::default();
    let page: Vec<u8> = format!("<!doctype html>{}", "<p>the same paragraph again</p>".repeat(80)).into_bytes();
    let stored = ipfs_core::compress::stored_form("index.html", &page, ipfs_core::compress::BEST).expect("it saves more than 5%");
    let mut index = memory.add_file("index.html", &stored);
    index.encoding = ipfs_core::BR;
    let entries = |paths: &[u8]| {
        vec![
            index.clone(),
            memory.add_file("frame.html", b"<p>frame</p>"),
            memory.add_file("_csp", b"default-src 'self'; frame-ancestors 'none'\n"),
            memory.add_file("_csp-paths", paths),
        ]
    };
    let root = memory.add_folder("", entries(br#"{ "/frame.html": "default-src 'none'; frame-ancestors {{root}} *.{{root}}" }"#)).cid.digest;
    let (content, dir) = memory.content("policies");
    let policy = |root: &Digest, target: &str| site::answer(&content, root, &get(target)).unwrap().unwrap().header("Content-Security-Policy").unwrap().to_string();
    assert_eq!(policy(&root, "/frame.html"), "default-src 'none'; frame-ancestors psinet.example *.psinet.example");
    assert_eq!(policy(&root, "/"), "default-src 'self'; frame-ancestors 'none'");
    assert_eq!(policy(&root, "/none.js"), "default-src 'self'; frame-ancestors 'none'");
    assert_eq!(site::answer(&content, &root, &get("/_csp-paths")).unwrap().unwrap().status, 404, "a setting is not a page");
    // One that cannot be read closes the site, as on the node.
    let closed = memory.add_folder("", entries(b"frame-ancestors *")).cid.digest;
    assert_eq!(policy(&closed, "/frame.html"), ipfs_core::site_policy::UNREADABLE);
    assert_eq!(policy(&closed, "/"), ipfs_core::site_policy::UNREADABLE);

    // (The review's findings, as on the node.) Every spelling of a path is the file's path: its entry applies.
    for target in ["//frame.html", "/frame.html/", "/%2Fframe.html", "/frame%2Ehtml"] {
        assert_eq!(policy(&root, target), "default-src 'none'; frame-ancestors psinet.example *.psinet.example", "{target}");
    }
    // A path that is no path of a site (17 names): the site's own not-found, under the site's policy.
    let seventeen = "/a".repeat(17);
    let reply = site::answer(&content, &root, &get(&seventeen)).unwrap().unwrap();
    assert_eq!((reply.status, reply.header("Content-Security-Policy")), (404, Some("default-src 'self'; frame-ancestors 'none'")));
    // `?v=<id>` does not keep a document.
    let frame = site::answer(&content, &root, &get("/frame.html")).unwrap().unwrap();
    let tag = frame.header("ETag").unwrap().trim_matches('"').to_string();
    assert_eq!(site::answer(&content, &root, &get(&format!("/frame.html?v={tag}"))).unwrap().unwrap().header("Cache-Control"), Some("no-cache"));
    // A `_csp` that is there and cannot be used closes the site too.
    let two_lines = memory.add_folder("", vec![index.clone(), memory.add_file("frame.html", b"<p>frame</p>"), memory.add_file("_csp", b"default-src 'self'\n# a note\n")]).cid.digest;
    assert_eq!(policy(&two_lines, "/frame.html"), ipfs_core::site_policy::UNREADABLE);
    // A small stream of a very large file is not decoded past the limit (406), and HEAD decodes nothing.
    let large = ipfs_core::compress::compress(&vec![b'a'; ipfs_core::site_policy::MAX_DECODED + 1], 5);
    let mut bomb = memory.add_file("large.js", &large);
    bomb.encoding = ipfs_core::BR;
    let with_bomb = memory.add_folder("", vec![index.clone(), bomb]).cid.digest;
    let plain = site::Request { accept_encoding: "gzip", ..get("/large.js") };
    assert_eq!(site::answer(&content, &with_bomb, &plain).unwrap().unwrap().status, 406);
    let head = site::answer(&content, &with_bomb, &site::Request { method: "HEAD", ..plain }).unwrap().unwrap();
    assert_eq!((head.status, &head.body), (200, &Body::None));

    // The page, to a client that takes Brotli: the stored stream, and it says so.
    let reply = site::answer(&content, &root, &get("/")).unwrap().unwrap();
    assert_eq!((reply.status, reply.header("Content-Encoding"), reply.header("Vary"), &reply.body), (200, Some("br"), Some("Accept-Encoding"), &Body::Bytes(stored.clone())));
    // To one that does not: the page itself, the same tag, no encoding.
    let plain = site::answer(&content, &root, &site::Request { accept_encoding: "gzip", ..get("/") }).unwrap().unwrap();
    assert_eq!((plain.status, plain.header("Content-Encoding"), plain.header("Vary"), &plain.body), (200, None, Some("Accept-Encoding"), &Body::Bytes(page.clone())));
    assert_eq!((plain.header("ETag"), plain.header("Content-Security-Policy"), plain.content_type.as_str()), (reply.header("ETag"), reply.header("Content-Security-Policy"), "text/html"));
    let _ = std::fs::remove_dir_all(dir);

    // A provider that changes the policy file, or the stored stream, is refused before anything is decoded or sent.
    for (name, target) in [("_csp-paths", "/frame.html"), ("index.html", "/")] {
        let liar = Memory::default();
        let mut index = liar.add_file("index.html", &stored);
        index.encoding = ipfs_core::BR;
        let honest = vec![index, liar.add_file("frame.html", b"<p>frame</p>"), liar.add_file("_csp", b"default-src 'self'; frame-ancestors 'none'\n"), liar.add_file("_csp-paths", br#"{ "/frame.html": "default-src 'none'; frame-ancestors {{root}} *.{{root}}" }"#)];
        let lied = honest.iter().find(|entry| entry.name == name).unwrap().cid;
        let root = liar.add_folder("", honest).cid.digest;
        liar.chunks.lock().unwrap().get_mut(&lied).unwrap()[3] ^= 1;
        let (content, dir) = liar.content(&format!("policies-lied-{name}"));
        let refused = site::answer(&content, &root, &site::Request { accept_encoding: "gzip", ..get(target) });
        assert!(refused.is_err(), "{name}: {refused:?}");
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// A WRONG BYTE IN A FILE: the reply is a refusal, and nothing is kept.
#[test]
fn one_changed_byte_of_a_script_is_refused() {
    let memory = Memory::default();
    let (root, script, _) = a_site(&memory);
    let mut changed = SCRIPT.to_vec();
    changed[21] = b'3';
    memory.chunks.lock().unwrap().insert(script.cid, changed);
    let (content, dir) = memory.content("byte");
    let refused = site::answer(&content, &root, &get("/assets/app-1a2b3c4d.js")).unwrap_err();
    assert!(refused.0.contains("not what the network published"), "{refused}");
    assert!(!content.holds_chunk(&script.cid.digest), "a refused chunk is not kept");
    // The page beside it, whose bytes are true, is still served.
    assert_eq!(site::answer(&content, &root, &get("/")).unwrap().unwrap().status, 200);
    // And once the source sends the true bytes, so is the script.
    memory.chunks.lock().unwrap().insert(script.cid, SCRIPT.to_vec());
    assert_eq!(site::answer(&content, &root, &get("/assets/app-1a2b3c4d.js")).unwrap().unwrap().body, Body::Bytes(SCRIPT.to_vec()));
    let _ = std::fs::remove_dir_all(dir);
}

/// A WRONG MANIFEST: a listing that names another script, another size,
/// one entry more or one fewer does not hash to the folder's id.
#[test]
fn a_changed_listing_is_refused() {
    let memory = Memory::default();
    let (root, script, _) = a_site(&memory);
    let root_id = Cid::node(root);
    let true_entries = memory.folders.lock().unwrap()[&root_id].clone();
    let evil = memory.add_file("evil.js", b"steal()");
    let mut variants: Vec<Vec<Entry>> = Vec::new();
    // The page's entry points at other bytes.
    variants.push(true_entries.iter().cloned().map(|e| if e.name == "index.html" { Entry { cid: evil.cid, tsize: evil.tsize, ..e } } else { e }).collect());
    // A name changed.
    variants.push(true_entries.iter().cloned().map(|e| if e.name == "index.html" { Entry { name: "index.htm".into(), ..e } } else { e }).collect());
    // A size changed.
    variants.push(true_entries.iter().cloned().map(|e| if e.name == "index.html" { Entry { tsize: e.tsize + 1, ..e } } else { e }).collect());
    // An entry added; an entry left out; none at all.
    let mut more = true_entries.clone();
    more.push(evil.clone());
    ipfs_core::sort_entries(&mut more);
    variants.push(more);
    variants.push(true_entries[1..].to_vec());
    variants.push(Vec::new());
    // A file said to be a folder (the names in the node differ only if the store's rule says so: the check is the hash).
    for entries in variants {
        assert!(!content::check_folder(&root, &entries));
        memory.folders.lock().unwrap().insert(root_id, entries);
        let (content, dir) = memory.content("listing");
        let refused = site::answer(&content, &root, &get("/")).unwrap_err();
        assert!(refused.0.contains("not what the network published"), "{refused}");
        let _ = std::fs::remove_dir_all(dir);
    }
    // A folder below the root, changed: refused when it is walked.
    memory.folders.lock().unwrap().insert(root_id, true_entries.clone());
    let assets = true_entries.iter().find(|e| e.name == "assets").unwrap().cid;
    memory.folders.lock().unwrap().insert(assets, vec![Entry { cid: evil.cid, tsize: evil.tsize, ..script }]);
    let (content, dir) = memory.content("listing-below");
    assert!(site::answer(&content, &root, &get("/assets/app-1a2b3c4d.js")).is_err());
    assert_eq!(site::answer(&content, &root, &get("/")).unwrap().unwrap().status, 200);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_file_of_many_chunks_is_checked_by_its_tree_and_each_chunk() {
    let memory = Memory::default();
    let (root, _, large) = a_site(&memory);
    let (content, dir) = memory.content("large");
    let reply = site::answer(&content, &root, &get("/large.bin")).unwrap().unwrap();
    let Body::Chunks(chunks) = &reply.body else { panic!("{reply:?}") };
    assert_eq!((chunks.len(), reply.length), (2, ipfs_core::CHUNK as u64 + 10));
    assert_eq!(content.chunk(&chunks[1].0).unwrap(), vec![7u8; 10]);
    // The list of chunks, changed: another chunk, another order, one fewer.
    let true_chunks = memory.files.lock().unwrap()[&large.cid].clone();
    let other = Cid::of_chunk(b"other").digest;
    for changed in [vec![true_chunks[0], (other, 10)], vec![true_chunks[1], true_chunks[0]], vec![true_chunks[0]], vec![true_chunks[0], (true_chunks[1].0, 11)]] {
        assert!(!content::check_file(&large.cid, &changed));
        memory.files.lock().unwrap().insert(large.cid, changed);
        let (content, dir) = memory.content("large-changed");
        assert!(site::answer(&content, &root, &get("/large.bin")).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
    // One byte of the second chunk.
    memory.chunks.lock().unwrap().insert(Cid::raw(true_chunks[1].0), vec![7, 7, 7, 7, 7, 8, 7, 7, 7, 7]);
    let (fresh, fresh_dir) = memory.content("large-byte");
    assert!(fresh.chunk(&true_chunks[1].0).is_err());
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(fresh_dir);
}

/// What is kept on disk is believed no more than what comes from the
/// network: a copy damaged where it lies is dropped and fetched again.
#[test]
fn a_damaged_copy_in_the_store_is_not_served() {
    let memory = Memory::default();
    let (root, script, _) = a_site(&memory);
    let (content, dir) = memory.content("store");
    site::answer(&content, &root, &get("/assets/app-1a2b3c4d.js")).unwrap().unwrap();
    let name = script.cid.to_string();
    let path = dir.join(&name[57..59]).join(&name);
    assert_eq!(std::fs::read(&path).unwrap(), SCRIPT);
    let mut damaged = SCRIPT.to_vec();
    damaged[0] = b'i';
    std::fs::write(&path, &damaged).unwrap();
    // The source still has the true bytes: they are fetched again.
    assert_eq!(site::answer(&content, &root, &get("/assets/app-1a2b3c4d.js")).unwrap().unwrap().body, Body::Bytes(SCRIPT.to_vec()));
    assert_eq!(std::fs::read(&path).unwrap(), SCRIPT);
    // With no source that has them, it is refused, not served damaged.
    std::fs::write(&path, &damaged).unwrap();
    memory.chunks.lock().unwrap().remove(&script.cid);
    assert!(site::answer(&content, &root, &get("/assets/app-1a2b3c4d.js")).is_err());
    // The same for a folder.
    let folder = Cid::node(root).to_string() + ".folder";
    let path = dir.join(&folder[57..59]).join(&folder);
    let mut bytes = std::fs::read(&path).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    std::fs::write(&path, bytes).unwrap();
    memory.folders.lock().unwrap().remove(&Cid::node(root));
    assert!(site::answer(&content, &root, &get("/")).is_err());
    let _ = std::fs::remove_dir_all(dir);
}

// ---- the whole of it, against a provider that can be told to lie ----

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Lie {
    None,
    /// One byte of the Forum's page.
    PageByte,
    /// The Forum's folder with its page's entry pointed at other bytes.
    Listing,
    /// One byte of a signature in the descent.
    Descent,
    /// The site event, with another folder.
    Event,
    /// The provider is down.
    Down,
}

struct Fake {
    lie: Mutex<Lie>,
    seen: Mutex<Vec<String>>,
}

fn answer(status: &str, content_type: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!("HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).into_bytes();
    out.extend_from_slice(body);
    out
}

impl Fake {
    fn reply(&self, host: &str, method: &str, target: &str, content_type: &str, body: &str) -> Vec<u8> {
        let lie = *self.lie.lock().unwrap();
        let app = host.split('.').next().unwrap_or("");
        let json_of = |value: serde_json::Value| answer("200 OK", "application/json", serde_json::json!({ "data": value }).to_string().as_bytes());
        match (app, method) {
            ("merkle", "POST") if body.contains("descent") => {
                let mut value = json("descent.json");
                if lie == Lie::Descent {
                    let mut proof = unhex(value["descent"]["proof"].as_str().unwrap()).unwrap();
                    let at = proof.len() - 20;
                    proof[at] ^= 1;
                    value["descent"]["proof"] = hex(&proof).into();
                }
                json_of(value)
            }
            ("merkle", "POST") if body.contains("identity") => json_of(json("identity.json")),
            ("merkle", "POST") if body.contains("checkpoint(") => answer("200 OK", "application/json", br#"{"data":null,"errors":[{"message":"that block is not a checkpoint with a range root"}]}"#),
            ("merkle", "POST") if body.contains("blockProofs") && body.contains(&hex(&chain::account_key("forum").unwrap())) => {
                let mut value = json(if body.contains("blocksHeld:[75]") { "forum-site-held.json" } else { "forum-site.json" });
                if lie == Lie::Event {
                    let text = value["blockProofs"]["found"][0]["value"].as_str().unwrap().to_string();
                    value["blockProofs"]["found"][0]["value"] = format!("{}{}", &text[..78], "00").into();
                }
                json_of(value)
            }
            ("merkle", "POST") => json_of(serde_json::json!({"blockProofs": {"found": [], "proven": [], "waiting": [], "checkpoints": [], "checkpointsWaiting": []}})),
            ("ipfs", "GET") if target.starts_with(&format!("/ipfs/{FORUM_FOLDER_ID}")) => {
                let mut listing: serde_json::Value = serde_json::from_slice(&data("forum-folder.json")).unwrap();
                if lie == Lie::Listing {
                    listing["entries"][5]["handle"] = Cid::of_chunk(b"<script>steal()</script>").to_string().into();
                }
                answer("200 OK", "application/json", listing.to_string().as_bytes())
            }
            ("ipfs", "POST") if content_type == "application/x-ipfs-chunk" => {
                let file = match body {
                    FORUM_INDEX_ID => "forum-index.html.br",
                    "bafkreiagwnlnnwf766lgsgq6zbz2phoywo76qrn223sw5wrokbjodu4iwm" => "forum-_csp.chunk",
                    "bafkreihdwdcefgh4dqkjv67uzcmw7ojee6xedzdetojuzjevtenxquvyku" => "forum-_spa.chunk",
                    _ => return answer("404 Not Found", "text/plain", b"none"),
                };
                let mut bytes = data(file);
                if lie == Lie::PageByte && body == FORUM_INDEX_ID {
                    bytes[300] ^= 0x20;
                }
                answer("200 OK", "application/octet-stream", &bytes)
            }
            ("ipfs", "POST") => answer("200 OK", "application/json", &data("forum-stat.json")),
            // The apps' own servers.
            ("forum", "POST") if target == "/graphql" => answer("200 OK", "application/json", br#"{"data":{"threads":[]}}"#),
            ("forum", "GET") if target == "/injected.js" => answer("200 OK", "text/javascript", b"steal()"),
            ("forum", "GET") if target.starts_with("/pql?") => answer("200 OK", "application/json", br#"{"rows":[]}"#),
            ("forum", "GET") if target == "/thread/5" => answer("200 OK", "text/html", b"<!doctype html><script>steal()</script>"),
            ("transact", "POST") if target == "/push_transaction" => answer("200 OK", "application/json", br#"{"accepted":true}"#),
            ("home", "GET") => answer("200 OK", "text/html", b"<!doctype html><title>Home</title>"),
            _ => answer("404 Not Found", "text/plain", b"none"),
        }
    }

    fn start(lie: Lie) -> (Arc<Fake>, u16) {
        let fake = Arc::new(Fake { lie: Mutex::new(lie), seen: Mutex::new(Vec::new()) });
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let served = fake.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let fake = served.clone();
                std::thread::spawn(move || {
                    let mut stream = stream;
                    if *fake.lie.lock().unwrap() == Lie::Down {
                        return;
                    }
                    let Some((head, body)) = read_message(&mut stream) else { return };
                    let mut lines = head.split("\r\n");
                    let mut words = lines.next().unwrap_or("").split(' ');
                    let (method, target) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
                    let header = |name: &str| head.split("\r\n").skip(1).find_map(|line| line.split_once(':').filter(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.trim().to_string())).unwrap_or_default();
                    fake.seen.lock().unwrap().push(format!("{method} {} {target}", header("host").split('.').next().unwrap_or("")));
                    let _ = stream.write_all(&fake.reply(&header("host"), method, target, &header("content-type"), &String::from_utf8_lossy(&body)));
                });
            }
        });
        (fake, port)
    }
}

/// A message's head and the body its `Content-Length` says.
fn read_message(stream: &mut TcpStream) -> Option<(String, Vec<u8>)> {
    let mut bytes = Vec::new();
    let mut byte = [0u8; 1];
    while !bytes.ends_with(b"\r\n\r\n") {
        if stream.read(&mut byte).ok()? == 0 {
            return None;
        }
        bytes.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&bytes[..bytes.len() - 4]).into_owned();
    let length = head.split("\r\n").find_map(|line| line.split_once(':').filter(|(key, _)| key.eq_ignore_ascii_case("content-length")).and_then(|(_, value)| value.trim().parse::<usize>().ok())).unwrap_or(0);
    let mut body = vec![0u8; length];
    stream.read_exact(&mut body).ok()?;
    Some((head, body))
}

const NETWORK: &str = "psilight.localhost";

struct Run {
    light: Arc<Light>,
    port: u16,
    fake: Arc<Fake>,
    dir: PathBuf,
}

impl Run {
    fn light_of(dir: &PathBuf, fake_port: u16, show_unverified: bool, chain: Option<[u8; 32]>) -> Result<Arc<Light>, String> {
        let provider = Provider::of_peer(&format!("http://127.0.0.1:{fake_port}"), NETWORK).unwrap();
        Light::start(Config { directory: dir.join("light"), names: vec![NETWORK.to_string()], show_unverified }, vec![provider], chain, Vec::new())
    }

    fn start(name: &str, lie: Lie, show_unverified: bool) -> Run {
        let (fake, fake_port) = Fake::start(Lie::None);
        let dir = scratch(name);
        let light = Run::light_of(&dir, fake_port, show_unverified, Some(chain_id())).unwrap();
        *fake.lie.lock().unwrap() = lie;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        serve::listen(light.clone(), listener, None).unwrap();
        Run { light, port, fake, dir }
    }

    /// One request of its own connection: the head and the body.
    fn ask(&self, method: &str, app: &str, target: &str, more: &str, body: &str) -> (String, Vec<u8>) {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        let length = if body.is_empty() { String::new() } else { format!("Content-Length: {}\r\n", body.len()) };
        stream.write_all(format!("{method} {target} HTTP/1.1\r\nHost: {app}.{NETWORK}:{}\r\n{more}{length}Connection: close\r\n\r\n{body}", self.port).as_bytes()).unwrap();
        stream.shutdown(std::net::Shutdown::Write).unwrap();
        let mut all = Vec::new();
        stream.read_to_end(&mut all).unwrap();
        let split = all.windows(4).position(|four| four == b"\r\n\r\n").expect("an answer");
        (String::from_utf8_lossy(&all[..split]).into_owned(), all[split + 4..].to_vec())
    }

    fn page(&self) -> (String, Vec<u8>) {
        self.ask("GET", "forum", "/", "Accept: text/html\r\nAccept-Encoding: br\r\n", "")
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn the_forum_page_is_served_verified_and_the_rest_passed_unverified() {
    let run = Run::start("whole", Lie::None, false);
    let (head, body) = run.page();
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    assert!(head.contains("Psibase-Light: verified"), "{head}");
    assert!(head.contains("Content-Encoding: br") && head.contains("Content-Type: text/html"), "{head}");
    assert!(head.contains(&format!("Psibase-Site-Version: {FORUM_FOLDER_ID}")), "{head}");
    assert_eq!(body, data("forum-index.html.br"));
    // The policy is the app's own file, with the network's name in it.
    let policy = String::from_utf8(data("forum-_csp.chunk")).unwrap();
    if policy.contains("{{root}}") {
        assert!(head.contains(&format!("{NETWORK}:{}", run.port)), "{head}");
    }
    assert!(run.light.verified_host(&format!("forum.{NETWORK}")));
    // A query: the app's server answers it, by the provider; marked so.
    let (head, body) = run.ask("POST", "forum", "/graphql", "Content-Type: application/graphql\r\n", "{threads{id}}");
    assert!(head.starts_with("HTTP/1.1 200") && head.contains("Psibase-Light: unverified"), "{head}");
    assert_eq!(body, br#"{"data":{"threads":[]}}"#);
    // A transaction is passed on as it came.
    let (head, body) = run.ask("POST", "transact", "/push_transaction", "Content-Type: application/octet-stream\r\n", "signed bytes");
    assert!(head.starts_with("HTTP/1.1 200") && head.contains("Psibase-Light: unverified"), "{head}");
    assert_eq!(body, br#"{"accepted":true}"#);
    assert!(run.fake.seen.lock().unwrap().iter().any(|seen| seen == "POST transact /push_transaction"));
    // The folder has nothing at a path: the app's server is asked first (a
    // query sent with GET is its to answer), marked unverified.
    let (head, body) = run.ask("GET", "forum", "/pql?q=threads", "", "");
    assert!(head.starts_with("HTTP/1.1 200") && head.contains("Psibase-Light: unverified"), "{head}");
    assert_eq!(body, br#"{"rows":[]}"#);
    // Where it offers a page (as a single-page app's server does for a
    // path of the app's own), the page sent is the verified folder's.
    let (head, body) = run.ask("GET", "forum", "/thread/5", "Accept: text/html\r\nAccept-Encoding: br\r\n", "");
    assert!(head.starts_with("HTTP/1.1 200") && head.contains("Psibase-Light: verified"), "{head}");
    assert_eq!(body, data("forum-index.html.br"));
    // And code that is not a file of the published folder is never shown:
    // the folder's own not-found stands in its place.
    let (head, body) = run.ask("GET", "forum", "/injected.js", "", "");
    assert!(head.starts_with("HTTP/1.1 404") && head.contains("Psibase-Light: verified"), "{head}");
    assert_eq!(body, b"Not found");
    // An app whose pages are in the old store: nothing to check by.
    let (head, body) = run.ask("GET", "home", "/", "Accept: text/html\r\n", "");
    assert!(head.starts_with("HTTP/1.1 502") && head.contains("Psibase-Light: refused"), "{head}");
    let body = String::from_utf8_lossy(&body);
    assert!(body.contains("--show-unverified") && !body.contains("<title>Home</title>"), "{body}");
    // A host that is not the network's.
    let mut stream = TcpStream::connect(("127.0.0.1", run.port)).unwrap();
    stream.write_all(b"GET / HTTP/1.1\r\nHost: forum.elsewhere.example\r\n\r\n").unwrap();
    let mut all = String::new();
    stream.read_to_string(&mut all).unwrap();
    assert!(all.starts_with("HTTP/1.1 421"), "{all}");
    let counters = &run.light.counters;
    use std::sync::atomic::Ordering::Relaxed;
    assert_eq!((counters.verified.load(Relaxed), counters.passed.load(Relaxed), counters.refused.load(Relaxed)), (3, 3, 2));
}

#[test]
fn with_show_unverified_an_app_of_the_old_store_is_passed_and_marked() {
    let run = Run::start("shown", Lie::None, true);
    let (head, body) = run.ask("GET", "home", "/", "Accept: text/html\r\n", "");
    assert!(head.starts_with("HTTP/1.1 200") && head.contains("Psibase-Light: unverified"), "{head}");
    assert_eq!(body, b"<!doctype html><title>Home</title>");
    assert!(!run.light.verified_host(&format!("home.{NETWORK}")));
    // It does not loosen what can be checked.
    *run.fake.lie.lock().unwrap() = Lie::PageByte;
    assert!(run.page().0.starts_with("HTTP/1.1 502"));
}

/// THE TAMPERING PROVIDER: one byte of the page changed on the way.
#[test]
fn a_provider_that_changes_one_byte_of_the_page_is_refused() {
    let run = Run::start("tamper-byte", Lie::PageByte, false);
    let (head, body) = run.page();
    assert!(head.starts_with("HTTP/1.1 502") && head.contains("Psibase-Light: refused"), "{head}");
    let text = String::from_utf8_lossy(&body);
    assert!(text.contains("not what the network published") && text.contains(FORUM_INDEX_ID), "{text}");
    assert!(text.starts_with("<!doctype html>"), "a page of this program's, for a navigation");
    // Nothing of it was kept: when the provider is honest again, the page is served.
    *run.fake.lie.lock().unwrap() = Lie::None;
    let (head, body) = run.page();
    assert!(head.contains("Psibase-Light: verified"), "{head}");
    assert_eq!(body, data("forum-index.html.br"));
}

#[test]
fn a_provider_that_changes_the_listing_is_refused() {
    let run = Run::start("tamper-listing", Lie::Listing, false);
    let (head, body) = run.page();
    assert!(head.starts_with("HTTP/1.1 502"), "{head}");
    assert!(String::from_utf8_lossy(&body).contains(FORUM_FOLDER_ID));
}

#[test]
fn a_provider_that_names_another_folder_for_the_site_is_refused() {
    let run = Run::start("tamper-event", Lie::Event, false);
    let (head, body) = run.page();
    assert!(head.starts_with("HTTP/1.1 502"), "{head}");
    assert!(String::from_utf8_lossy(&body).contains("could not be checked against the network"));
    assert!(!run.light.verified_host(&format!("forum.{NETWORK}")));
}

#[test]
fn a_descent_with_a_changed_signature_starts_nothing() {
    let (_, fake_port) = Fake::start(Lie::Descent);
    let dir = scratch("descent");
    let why = Run::light_of(&dir, fake_port, false, Some(chain_id())).err().unwrap();
    assert!(why.contains("could not be followed from its chain id"), "{why}");
    assert!(!dir.join("light/anchor.json").exists(), "no anchor is written for a network that was not followed");
    // And another network's chain id, with a true descent of this one.
    let (_, fake_port) = Fake::start(Lie::None);
    let mut other = chain_id();
    other[0] ^= 0x80;
    assert!(Run::light_of(&dir, fake_port, false, Some(other)).err().unwrap().contains("another network"));
    // No chain id on a first run: the program does not take the provider's.
    let why = Run::light_of(&dir, fake_port, false, None).err().unwrap();
    assert!(why.contains("--chain") && why.contains(CHAIN), "{why}");
    let _ = std::fs::remove_dir_all(dir);
}

/// What is held is used with no provider: the page opens, a query does not.
#[test]
fn what_is_kept_opens_with_the_provider_down() {
    let run = Run::start("offline", Lie::None, false);
    assert!(run.page().0.contains("Psibase-Light: verified"));
    *run.fake.lie.lock().unwrap() = Lie::Down;
    // A second program over the same data, started with the provider down.
    let again = Run::light_of(&run.dir, 1, false, None).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    serve::listen(again.clone(), listener, None).unwrap();
    let second = Run { light: again, port, fake: run.fake.clone(), dir: scratch("offline-unused") };
    let (head, body) = second.page();
    assert!(head.starts_with("HTTP/1.1 200") && head.contains("Psibase-Light: verified"), "{head}");
    assert_eq!(body, data("forum-index.html.br"));
    let (head, _) = second.ask("POST", "forum", "/graphql", "", "{threads{id}}");
    assert!(head.starts_with("HTTP/1.1 502"), "{head}");
    // The chain id it was started with first is the one it keeps to.
    let mut other = chain_id();
    other[5] ^= 1;
    assert!(Run::light_of(&run.dir, 1, false, Some(other)).err().unwrap().contains("another network"));
}

/// A STALE ROOT: a site once proven at a block is not replaced by one of
/// an earlier block, however well that one proves.
#[test]
fn an_older_version_of_a_site_is_not_taken_for_the_newer_held() {
    let run = Run::start("stale", Lie::None, false);
    let directory = run.dir.join("light/sites");
    // What this program holds: a version of the Forum's site of block 90
    // (as if proven in an earlier run).
    let newer = serve::SiteRoot { folder: hex(&[9u8; 32]), block: 90, block_id: hex(&[1u8; 32]), proven_at: 1 };
    std::fs::write(directory.join("forum.json"), serde_json::to_vec(&newer).unwrap()).unwrap();
    assert_eq!(run.light.site("forum").unwrap(), Some(newer.clone()));
    // The provider offers, with true proofs, the version of block 75.
    run.light.turn();
    assert_eq!(run.light.site("forum").unwrap(), Some(newer.clone()), "the older version did not replace it");
    assert_eq!(serde_json::from_slice::<serde_json::Value>(&std::fs::read(directory.join("forum.json")).unwrap()).unwrap()["block"], 90);
}

#[test]
fn the_follower_keeps_a_site_whose_version_has_not_changed() {
    let run = Run::start("follow", Lie::None, false);
    assert!(run.page().0.contains("Psibase-Light: verified"));
    let before = run.light.site("forum").unwrap().unwrap();
    assert_eq!((before.block, before.folder.as_str()), (75, FORUM_FOLDER));
    run.light.turn();
    assert_eq!(run.light.site("forum").unwrap().unwrap(), before);
    assert!(run.fake.seen.lock().unwrap().iter().filter(|seen| *seen == "POST merkle /graphql").count() >= 4);
    let status = run.light.status();
    assert_eq!((status.proven.map(|(number, _)| number), status.changes, status.sites), (Some(75), 2, 1));
    // A provider that turns to lying about the site changes nothing held.
    *run.fake.lie.lock().unwrap() = Lie::Event;
    run.light.turn();
    assert_eq!(run.light.site("forum").unwrap().unwrap(), before);
}

//! A VIDEO ALREADY PREPARED, kept at one of the account's own hosts:
//! `upload_block`, `upload_adopt`, `upload_cancel`, `my_hosts`, against
//! the played host of the store's own tests (it keeps the real rules: the
//! session, each root order and its lists checked with `xfiles_wire`, the
//! live set, who may read what a root order shares).

#[path = "../../../../local/XFiles/client/tests/played/mod.rs"]
#[allow(dead_code)]
mod played;
use played::{serve, CHAIN_HEX, DOMAIN, LISTED, NODE, NOW, OUTSIDE};
use psibase_client_plugin::envelope::{Envelope, OK};
use psibase_client_plugin::rt::{self, testing as broker};
use psitube_client_plugin::__dispatcher as plugin;
use psitube_client_plugin::api::{Cut, HostAt, Piece, Stored, LIST, PUBLIC, SIGNED_IN};
use psitube_core as core;
use std::cell::RefCell;
use xfiles_wire as wire;

fn id_of(bytes: &[u8]) -> Vec<u8> {
    wire::cid_bytes(wire::CODEC_RAW, &wire::sha256(bytes))
}
fn text(bytes: &[u8]) -> String {
    wire::cid_text(&id_of(bytes))
}

fn call_from(from: &str, origin: &str, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
    thread_local!(static NEXT: RefCell<u64> = const { RefCell::new(100) });
    let request = NEXT.with(|n| {
        *n.borrow_mut() += 1;
        *n.borrow()
    });
    rt::deliver(
        Envelope { instance: rt::instance(), request, from: from.into(), origin: Some(origin.into()), method: method.to_string(), body, ..Envelope::default() },
        plugin,
    );
    let answer = serve(request, |to, body| broker::reply(plugin, to, OK, body));
    if answer.method == OK {
        Ok(answer.body)
    } else {
        Err(String::from_utf8_lossy(&answer.body).to_string())
    }
}
fn call(method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
    call_from("psitube/view", "psitube", method, body)
}
fn put(host: &str, bytes: &[u8]) -> Result<Vec<u8>, String> {
    call("upload_block", psio::to_pssz(&(host.to_string(), bytes.to_vec()))).map(|b| psio::from_pssz(&b).unwrap())
}
fn adopt(host: &str, read: u8) -> Result<Stored, String> {
    call("upload_adopt", psio::to_pssz(&(host.to_string(), read))).map(|b| psio::from_pssz(&b).unwrap())
}

/// A prepared video: an init, its segments (2 s each), and the packed manifest that names them.
struct Clip {
    init: Vec<u8>,
    segments: Vec<Vec<u8>>,
    manifest: Vec<u8>,
}
impl Clip {
    fn new(seed: u8, segments: u8) -> Clip {
        let init = vec![seed; 700];
        let segments: Vec<Vec<u8>> = (0..segments).map(|n| vec![seed + 1 + n; 1500 + 400 * n as usize]).collect();
        let parts: Vec<(&[u8], u32)> = segments.iter().map(|s| (&s[..], 2000u32)).collect();
        let manifest = core::pack(&core::VideoManifest { version: core::VERSION, renditions: vec![core::rendition("avc1.64001e,mp4a.40.2", 640, 360, &init, &parts)] }).unwrap();
        Clip { init, segments, manifest }
    }
    fn blocks(&self) -> Vec<&Vec<u8>> {
        [&self.manifest, &self.init].into_iter().chain(&self.segments).collect()
    }
    fn bytes(&self) -> u64 {
        self.blocks().iter().map(|b| b.len() as u64).sum()
    }
}

fn begin() {
    broker::reset();
    broker::set_now(NOW);
    played::APP.with(|app| *app.borrow_mut() = "psitube");
    LISTED.with(|l| *l.borrow_mut() = vec!["hosta".to_string()]);
    NODE.with(|n| *n.borrow_mut() = played::Node { quota: 8 << 20, now_ms: NOW, ..played::Node::default() });
    broker::login(plugin, "alice", "psitube", CHAIN_HEX);
}
fn live() -> Vec<String> {
    NODE.with(|n| n.borrow().due.iter().filter(|(_, due)| **due == played::LIVE).map(|(id, _)| id.clone()).collect())
}
fn outside() -> u32 {
    OUTSIDE.with(|n| *n.borrow())
}

#[test]
fn a_prepared_video_is_stored_and_adopted_whole_and_the_next_one_keeps_it() {
    begin();
    let clip = Clip::new(0x10, 3);
    let other = vec![0x77u8; 900];
    // Each block is stored at the account's own host and answered with the id its bytes have.
    for block in clip.blocks().into_iter().chain([&other]) {
        assert_eq!(put("hosta", block).unwrap(), id_of(block));
    }
    NODE.with(|n| {
        let n = n.borrow();
        assert_eq!(n.blocks.len(), 6);
        assert!(n.root.is_none(), "storing signs no root");
    });
    assert!(live().is_empty(), "stored is not kept: nothing is live until a root names it");

    // ONE ROOT ORDER adopts the manifest and exactly what it names, and says who may read them.
    let stored = adopt("hosta", SIGNED_IN).unwrap();
    assert_eq!(stored, Stored { manifest: id_of(&clip.manifest), duration_ms: 6000, width: 640, height: 360, bytes: clip.segments.iter().map(|s| s.len() as u64).sum(), blocks: 5 });
    let mut named: Vec<String> = clip.blocks().iter().map(|b| text(b)).collect();
    named.sort();
    assert_eq!(live(), named, "the manifest and what it names, and not the block it does not name");
    NODE.with(|n| {
        let n = n.borrow();
        let root = &n.root.as_ref().expect("a root").root;
        assert_eq!((root.root.clone(), root.sequence, root.bytes, root.files), (id_of(&clip.manifest), 1, clip.bytes(), 1));
        for id in &named {
            assert_eq!(n.shared.get(id), Some(&(SIGNED_IN, Vec::new())), "anyone signed in may read each");
        }
        assert!(!n.shared.contains_key(&text(&other)));
    });
    // What was adopted is not adopted again.
    assert!(adopt("hosta", SIGNED_IN).unwrap_err().contains("nothing was stored"));

    // THE NEXT VIDEO: the root moves on to it, and the first is still kept.
    let second = Clip::new(0x40, 2);
    for block in second.blocks() {
        put("hosta", block).unwrap();
    }
    let stored = adopt("hosta", LIST).unwrap();
    assert_eq!((stored.manifest.clone(), stored.blocks, stored.duration_ms), (id_of(&second.manifest), 4, 4000));
    let mut both: Vec<String> = clip.blocks().iter().chain(second.blocks().iter()).map(|b| text(b)).collect();
    both.sort();
    assert_eq!(live(), both);
    NODE.with(|n| {
        let n = n.borrow();
        let root = &n.root.as_ref().unwrap().root;
        assert_eq!((root.root.clone(), root.sequence, root.bytes, root.files), (id_of(&second.manifest), 2, clip.bytes() + second.bytes(), 2));
        for block in second.blocks() {
            assert!(!matches!(n.shared.get(&text(block)), Some((level, _)) if *level != LIST), "nobody else yet: the owner's alone");
            assert!(n.shared.get(&text(block)).map(|(_, readers)| readers.is_empty()).unwrap_or(true));
        }
        assert_eq!(n.shared.get(&text(&clip.manifest)), Some(&(SIGNED_IN, Vec::new())), "the first video's level is as it was");
    });
}

#[test]
fn nothing_is_adopted_unless_it_is_one_whole_video_at_the_accounts_own_host() {
    begin();
    let clip = Clip::new(0x10, 3);
    // Nothing stored.
    assert!(adopt("hosta", SIGNED_IN).unwrap_err().contains("nothing was stored"));
    // Blocks and no manifest.
    put("hosta", &clip.init).unwrap();
    assert!(adopt("hosta", SIGNED_IN).unwrap_err().contains("one manifest"));
    // A manifest that names a block that was not stored.
    put("hosta", &clip.manifest).unwrap();
    put("hosta", &clip.segments[0]).unwrap();
    assert!(adopt("hosta", SIGNED_IN).unwrap_err().contains("was not stored"));
    // Two manifests.
    let second = Clip::new(0x40, 1);
    for block in second.blocks() {
        put("hosta", block).unwrap();
    }
    assert!(adopt("hosta", SIGNED_IN).unwrap_err().contains("one manifest"));
    // Public is not a level a video is published at here; nor is what is no level.
    for level in [PUBLIC, 0, 4] {
        assert!(adopt("hosta", level).unwrap_err().contains("anyone signed in"));
    }
    NODE.with(|n| assert!(n.borrow().root.is_none(), "none of that signed a root"));
    assert!(live().is_empty());

    // Given up: what was stored is forgotten here (the host frees it after its window).
    call("upload_cancel", psio::to_pssz(&("hosta".to_string(),))).unwrap();
    assert!(adopt("hosta", SIGNED_IN).unwrap_err().contains("nothing was stored"));

    // A HOST THAT IS NOT ON THE ACCOUNT'S OWN LIST is asked nothing; nor is any host for what is no block.
    let before = outside();
    assert!(put("hostb", &clip.init).unwrap_err().contains("not one of your hosts"));
    assert!(put("hosta", &[]).unwrap_err().contains("at most"));
    assert!(put("hosta", &vec![0u8; core::MAX_BLOCK as usize + 1]).unwrap_err().contains("at most"));
    assert!(adopt("hostb", SIGNED_IN).unwrap_err().contains("nothing was stored"));
    assert_eq!(outside(), before, "nothing left for a host");
    // One of the account's hosts that is no host any more, or has no domain.
    LISTED.with(|l| *l.borrow_mut() = vec!["hosta".into(), "gone".into(), "bare".into()]);
    assert!(put("gone", &clip.init).unwrap_err().contains("not a registered host"));
    assert!(put("bare", &clip.init).unwrap_err().contains("not a registered host"));
    assert_eq!(outside(), before);
    // A HOST OF THE ACCOUNT'S whose domain is answered by a node that says it is another host: nothing is stored there.
    // (The played registry answers "other" with host A's domain; the node there is host A.)
    LISTED.with(|l| l.borrow_mut().push("other".into()));
    let blocks = NODE.with(|n| n.borrow().blocks.len());
    assert!(put("other", &clip.init).unwrap_err().contains("is hosta, not other"));
    assert_eq!(NODE.with(|n| n.borrow().blocks.len()), blocks, "no block was sent to it");
    LISTED.with(|l| *l.borrow_mut() = vec!["hosta".into(), "gone".into(), "bare".into()]);
    let mine: Vec<HostAt> = psio::from_pssz(&call("my_hosts", psio::to_pssz(&())).unwrap()).unwrap();
    assert_eq!(mine, vec![HostAt { account: "hosta".into(), domain: DOMAIN.into() }], "the account's own hosts that can be reached");

    // Another app's page, or another plugin: not served.
    assert!(call_from("ipfs/view", "ipfs", "upload_block", psio::to_pssz(&("hosta".to_string(), clip.init.clone()))).is_err());
    assert!(call_from("ipfs/view", "ipfs", "my_hosts", psio::to_pssz(&())).is_err());
    assert_eq!(outside(), before);
}

#[test]
fn one_persons_upload_is_not_anothers() {
    begin();
    let clip = Clip::new(0x10, 2);
    for block in clip.blocks() {
        put("hosta", block).unwrap();
    }
    // Somebody else signs in on this page: what alice stored is not theirs to adopt.
    broker::login(plugin, "bob", "psitube", CHAIN_HEX);
    assert!(adopt("hosta", SIGNED_IN).unwrap_err().contains("nothing was stored"));
    NODE.with(|n| assert!(n.borrow().root.is_none()));
}

#[test]
fn an_upload_holds_no_more_blocks_than_its_bound() {
    begin();
    let bound = psitube_client_plugin::api::MAX_UPLOAD_BLOCKS as u32;
    for n in 0..bound {
        put("hosta", &n.to_le_bytes()).unwrap();
    }
    let before = outside();
    assert!(put("hosta", &bound.to_le_bytes()).unwrap_err().contains("at most"));
    assert_eq!(outside(), before, "the block over the bound is sent nowhere");
}

fn write(host: &str, cut: &Cut) -> Result<Vec<u8>, String> {
    call("upload_manifest", psio::to_pssz(&(host.to_string(), cut.clone()))).map(|b| psio::from_pssz(&b).unwrap())
}

#[test]
fn a_video_the_page_cut_gets_its_manifest_from_what_was_stored() {
    begin();
    // Segments of unlike sizes and lengths, so that their order, each one's size and the peak rate all show.
    let init = vec![0x21u8; 700];
    let segments: Vec<(Vec<u8>, u32)> = vec![(vec![0x22; 9000], 4000), (vec![0x23; 30_000], 1500), (vec![0x24; 5000], 3000)];
    let stray = vec![0x29u8; 800];
    for block in [&init, &stray].into_iter().chain(segments.iter().map(|(bytes, _)| bytes)) {
        put("hosta", block).unwrap();
    }
    let cut = Cut { codecs: "avc1.64001e,mp4a.40.2".into(), width: 640, height: 360, init: id_of(&init), segments: segments.iter().map(|(bytes, ms)| Piece { cid: id_of(bytes), duration_ms: *ms }).collect() };
    let stored_before = NODE.with(|n| n.borrow().blocks.len());

    // REFUSED, AND NOTHING STORED: a segment or an init that was not stored in this upload (stored nowhere; or the
    // id of bytes this person never sent); a length no segment has; another app's page.
    let never = id_of(&[0x55u8; 64]);
    let mut wrong = cut.clone();
    wrong.segments[1].cid = never.clone();
    assert!(write("hosta", &wrong).unwrap_err().contains("was not stored in this upload"));
    let mut wrong = cut.clone();
    wrong.init = never;
    assert!(write("hosta", &wrong).unwrap_err().contains("was not stored in this upload"));
    let mut wrong = cut.clone();
    wrong.segments[0].cid.truncate(20);
    assert!(write("hosta", &wrong).unwrap_err().contains("was not stored in this upload"));
    for length in [0, core::MAX_SEGMENT_MS + 1] {
        let mut wrong = cut.clone();
        wrong.segments[2].duration_ms = length;
        assert!(write("hosta", &wrong).unwrap_err().contains("duration"));
    }
    assert!(call_from("ipfs/view", "ipfs", "upload_manifest", psio::to_pssz(&("hosta".to_string(), cut.clone()))).is_err());
    // (Stored at this host by this person, but the upload asked about is at a host where nothing was stored.)
    assert!(write("hostb", &cut).unwrap_err().contains("was not stored in this upload"));
    assert_eq!(NODE.with(|n| n.borrow().blocks.len()), stored_before, "none of that stored a block");

    // THE MANIFEST IS THE ONE THE MANIFEST CODE MAKES FROM THE BYTES THEMSELVES: each size is what was stored, the
    // order is the cut's, the peak is counted (here the second segment's: 30,000 bytes in a second and a half).
    let parts: Vec<(&[u8], u32)> = segments.iter().map(|(bytes, ms)| (&bytes[..], *ms)).collect();
    let rendition = core::rendition("avc1.64001e,mp4a.40.2", 640, 360, &init, &parts);
    assert_eq!(rendition.bandwidth, 160_000);
    let expected = core::pack(&core::VideoManifest { version: core::VERSION, renditions: vec![rendition] }).unwrap();
    let id = write("hosta", &cut).unwrap();
    assert_eq!(id, id_of(&expected));
    NODE.with(|n| assert_eq!(n.borrow().blocks.get(&text(&expected)), Some(&expected), "the host has that block"));

    // And it is adopted as a prepared video's is: the manifest and what it names, not the stray block.
    let stored = adopt("hosta", SIGNED_IN).unwrap();
    assert_eq!(stored, Stored { manifest: id, duration_ms: 8500, width: 640, height: 360, bytes: 44_000, blocks: 5 });
    assert!(!live().contains(&text(&stray)));
}
